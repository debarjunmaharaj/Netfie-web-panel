use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use winreg::enums::*;
use winreg::RegKey;

const RUN_KEY_NAME: &str = "NetfieWebPanel";

pub fn open_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(|e| format!("Cannot open Explorer: {e}"))?;
    Ok(())
}

pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are allowed.".into());
    }
    Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn()
        .map_err(|e| format!("Cannot open browser: {e}"))?;
    Ok(())
}

pub fn open_config_file(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Config file does not exist yet: {}", path.display()));
    }
    Command::new("notepad.exe")
        .arg(path)
        .spawn()
        .map_err(|e| format!("Cannot open config in Notepad: {e}"))?;
    Ok(())
}

pub fn open_shell_with_stack(root: &Path, php_version: &str) -> Result<(), String> {
    let www = root.join("www");
    let php_dir = root.join("bin").join("php").join(php_version);
    let mariadb_bin = root.join("bin").join("mariadb").join("bin");
    let nginx_dir = root.join("bin").join("nginx");
    let init = format!(
        "Set-Location '{}'; $env:Path = '{};{};{};' + $env:Path; Write-Host 'Netfie Shell Ready (PHP {})' -ForegroundColor Cyan",
        www.display(),
        php_dir.display(),
        mariadb_bin.display(),
        nginx_dir.display(),
        php_version
    );
    Command::new("cmd")
        .args(["/C", "start", "powershell.exe", "-NoExit", "-Command", &init])
        .spawn()
        .map_err(|e| format!("Cannot launch PowerShell: {e}"))?;
    Ok(())
}

pub fn set_autostart(enabled: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .map_err(|e| format!("Cannot access Run registry key: {e}"))?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        key.set_value(RUN_KEY_NAME, &format!("\"{}\"", exe.display()))
            .map_err(|e| format!("Failed to enable autostart: {e}"))?;
    } else {
        let _ = key.delete_value(RUN_KEY_NAME);
    }
    Ok(())
}

pub fn tail_log_file(path: &Path, max_lines: usize) -> Vec<String> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
    if lines.len() > max_lines {
        lines[lines.len() - max_lines..].to_vec()
    } else {
        lines
    }
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let data = fs::read(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&data);
    let digest = hasher.finalize();
    Ok(digest.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

pub fn download_and_extract_zip(url: &str, dest_dir: &Path, expected_sha256: Option<&str>) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("Only HTTPS download URLs are permitted.".into());
    }
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let tmp_zip: PathBuf = dest_dir.join("_netfie_download.zip");

    let dl = Command::new("curl.exe")
        .args(["-fSL", "--retry", "2", "-o", &tmp_zip.to_string_lossy(), url])
        .output()
        .map_err(|e| format!("Failed to run curl.exe: {e}"))?;
    if !dl.status.success() {
        return Err(format!(
            "Download failed: {}",
            String::from_utf8_lossy(&dl.stderr).trim()
        ));
    }

    if let Some(expected) = expected_sha256 {
        if !expected.trim().is_empty() {
            let actual = sha256_file(&tmp_zip)?;
            if !actual.eq_ignore_ascii_case(expected.trim()) {
                let _ = fs::remove_file(&tmp_zip);
                return Err(format!(
                    "SHA-256 mismatch! Expected {}, got {}",
                    expected.trim(),
                    actual
                ));
            }
        }
    }

    let z = tmp_zip.to_string_lossy().replace('\'', "''");
    let d = dest_dir.to_string_lossy().replace('\'', "''");
    let ps = format!("Expand-Archive -Path '{z}' -DestinationPath '{d}' -Force");
    let ex = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to extract archive: {e}"))?;
    let _ = fs::remove_file(&tmp_zip);

    if ex.status.success() {
        Ok(format!("Installed runtime into {}", dest_dir.display()))
    } else {
        Err(format!(
            "Extraction failed: {}",
            String::from_utf8_lossy(&ex.stderr).trim()
        ))
    }
}
