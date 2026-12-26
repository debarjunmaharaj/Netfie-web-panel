use crate::core::resolve_sandboxed;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub kind: String,
    pub size: String,
    pub size_bytes: u64,
    pub modified: String,
}

pub fn list_dir(www_root: &Path, rel_dir: &str) -> Result<Vec<FsEntry>, String> {
    fs::create_dir_all(www_root).map_err(|e| e.to_string())?;
    let target = resolve_sandboxed(www_root, rel_dir)?;
    if !target.exists() {
        return Err(format!("Directory does not exist: {}", target.display()));
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(&target).map_err(|e| e.to_string())?.flatten() {
        let path = item.path();
        let meta = match item.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let name = item.file_name().to_string_lossy().to_string();
        let rel_path = if rel_dir.trim().is_empty() {
            name.clone()
        } else {
            format!("{}/{}", rel_dir.trim_matches(&['/', '\\'][..]), name)
        };
        let size_bytes = if is_dir { 0 } else { meta.len() };
        let size = if is_dir {
            "—".to_string()
        } else if size_bytes < 1024 {
            format!("{size_bytes} B")
        } else if size_bytes < 1024 * 1024 {
            format!("{:.1} KB", size_bytes as f64 / 1024.0)
        } else {
            format!("{:.2} MB", size_bytes as f64 / (1024.0 * 1024.0))
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| {
                let secs = d.as_secs();
                format!("{}d ago", secs / 86400 % 365)
            })
            .unwrap_or_else(|| "—".into());
        let kind = if is_dir {
            "Folder".to_string()
        } else {
            path.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_uppercase())
                .unwrap_or_else(|| "File".into())
        };
        entries.push(FsEntry {
            name,
            rel_path,
            is_dir,
            kind,
            size,
            size_bytes,
            modified,
        });
    }
    entries.sort_by(|a, b| match (a.is_dir, b.is_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });
    Ok(entries)
}

pub fn read_file(www_root: &Path, rel_path: &str) -> Result<String, String> {
    let target = resolve_sandboxed(www_root, rel_path)?;
    if !target.is_file() {
        return Err("Not a file.".into());
    }
    let meta = fs::metadata(&target).map_err(|e| e.to_string())?;
    if meta.len() > 5 * 1024 * 1024 {
        return Err("File exceeds 5 MB editor limit.".into());
    }
    fs::read_to_string(&target).map_err(|e| format!("Cannot read file (may be binary): {e}"))
}

pub fn write_file(www_root: &Path, rel_path: &str, content: &str) -> Result<(), String> {
    if content.len() > 5 * 1024 * 1024 {
        return Err("File exceeds 5 MB editor limit.".into());
    }
    let target = resolve_sandboxed(www_root, rel_path)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&target, content).map_err(|e| e.to_string())
}

pub fn create_folder(www_root: &Path, rel_path: &str) -> Result<(), String> {
    let target = resolve_sandboxed(www_root, rel_path)?;
    fs::create_dir_all(&target).map_err(|e| e.to_string())
}

pub fn rename_entry(www_root: &Path, old_rel: &str, new_name: &str) -> Result<(), String> {
    if new_name.contains('/') || new_name.contains('\\') || new_name.contains("..") || new_name.trim().is_empty() {
        return Err("Invalid new name.".into());
    }
    let old_path = resolve_sandboxed(www_root, old_rel)?;
    let parent = old_path.parent().ok_or("Invalid parent directory.")?;
    let new_path = parent.join(new_name.trim());
    fs::rename(&old_path, &new_path).map_err(|e| e.to_string())
}

pub fn delete_entry(www_root: &Path, rel_path: &str) -> Result<(), String> {
    if rel_path.trim().is_empty() {
        return Err("Refusing to delete the root www directory.".into());
    }
    let target = resolve_sandboxed(www_root, rel_path)?;
    if !target.exists() {
        return Err("File or folder not found.".into());
    }
    // Send to Windows Recycle Bin safely instead of permanent delete
    let escaped = target.to_string_lossy().replace('\'', "''");
    let ps = if target.is_dir() {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; \
             [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory('{escaped}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    } else {
        format!(
            "Add-Type -AssemblyName Microsoft.VisualBasic; \
             [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile('{escaped}', 'OnlyErrorDialogs', 'SendToRecycleBin')"
        )
    };
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to move item to Recycle Bin: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn unzip_to_directory(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    if !zip_path.exists() {
        return Err(format!("Backup archive not found: {}", zip_path.display()));
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let z = zip_path.to_string_lossy().replace('\'', "''");
    let d = dest_dir.to_string_lossy().replace('\'', "''");
    let ps = format!("Expand-Archive -Path '{z}' -DestinationPath '{d}' -Force");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to restore backup archive: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn zip_directory(www_root: &Path, rel_dir: &str, dest_zip: &Path) -> Result<(), String> {
    let target = resolve_sandboxed(www_root, rel_dir)?;
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let src = target.to_string_lossy().replace('\'', "''");
    let dst = dest_zip.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "Compress-Archive -Path '{src}\\*' -DestinationPath '{dst}' -Force"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
