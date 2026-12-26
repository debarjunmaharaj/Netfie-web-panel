use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhpExtension {
    pub name: String,
    pub enabled: bool,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhpIniDirectives {
    pub memory_limit: String,
    pub upload_max_filesize: String,
    pub post_max_size: String,
    pub max_execution_time: String,
    pub opcache_enable: String,
}

pub fn php_dir(root: &Path, version: &str) -> PathBuf {
    root.join("bin").join("php").join(version)
}

pub fn php_cgi_exe(root: &Path, version: &str) -> PathBuf {
    php_dir(root, version).join("php-cgi.exe")
}

pub fn php_ini_path(root: &Path, version: &str) -> PathBuf {
    let in_bin = php_dir(root, version).join("php.ini");
    if in_bin.exists() {
        in_bin
    } else {
        root.join("conf").join("php").join(format!("php-{version}.ini"))
    }
}

pub fn list_installed_versions(root: &Path) -> Vec<String> {
    let base = root.join("bin").join("php");
    let mut versions = Vec::new();
    if let Ok(entries) = fs::read_dir(base) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() && p.join("php-cgi.exe").exists() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    versions.push(name.to_string());
                }
            }
        }
    }
    versions.sort_by(|a, b| b.cmp(a));
    versions
}

pub fn list_extensions(root: &Path, version: &str) -> Vec<PhpExtension> {
    let ext_dir = php_dir(root, version).join("ext");
    let ini_content = fs::read_to_string(php_ini_path(root, version)).unwrap_or_default();
    let mut results = Vec::new();

    if ext_dir.exists() {
        if let Ok(entries) = fs::read_dir(&ext_dir) {
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                if fname.starts_with("php_") && fname.ends_with(".dll") {
                    let ext_name = fname
                        .trim_start_matches("php_")
                        .trim_end_matches(".dll")
                        .to_string();
                    let enabled = is_ext_enabled(&ini_content, &ext_name);
                    results.push(PhpExtension {
                        name: ext_name,
                        enabled,
                        available: true,
                    });
                }
            }
        }
        results.sort_by(|a, b| a.name.cmp(&b.name));
    }
    results
}

fn is_ext_enabled(ini: &str, name: &str) -> bool {
    let target = format!("extension={name}").to_lowercase();
    let target_dll = format!("extension=php_{name}.dll").to_lowercase();
    let zend = format!("zend_extension={name}").to_lowercase();
    for line in ini.lines() {
        let t = line.trim().to_lowercase();
        if t.starts_with(';') {
            continue;
        }
        if t == target || t == target_dll || t == zend {
            return true;
        }
    }
    false
}

pub fn toggle_extension_in_ini(root: &Path, version: &str, name: &str, enabled: bool) -> Result<(), String> {
    let ini_path = php_ini_path(root, version);
    if !ini_path.exists() {
        return Err(format!("php.ini not found for PHP {version} at {}", ini_path.display()));
    }
    let content = fs::read_to_string(&ini_path).map_err(|e| e.to_string())?;
    let bak = ini_path.with_extension("ini.bak");
    let _ = fs::copy(&ini_path, &bak);

    let updated = set_extension_line(&content, name, enabled);
    fs::write(&ini_path, updated).map_err(|e| e.to_string())
}

fn set_extension_line(ini: &str, name: &str, enabled: bool) -> String {
    let lower_name = name.to_lowercase();
    let mut found = false;
    let mut lines: Vec<String> = ini
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            let uncommented = trimmed.trim_start_matches(';').trim().to_lowercase();
            let is_match = uncommented == format!("extension={lower_name}")
                || uncommented == format!("extension=php_{lower_name}.dll")
                || uncommented == format!("zend_extension={lower_name}");
            if is_match {
                found = true;
                let directive = if uncommented.starts_with("zend_extension=") {
                    format!("zend_extension={name}")
                } else {
                    format!("extension={name}")
                };
                if enabled {
                    directive
                } else {
                    format!(";{directive}")
                }
            } else {
                line.to_string()
            }
        })
        .collect();

    if !found && enabled {
        lines.push(format!("extension={name}"));
    }
    lines.join("\r\n") + "\r\n"
}

pub fn read_directives(root: &Path, version: &str) -> PhpIniDirectives {
    let ini = fs::read_to_string(php_ini_path(root, version)).unwrap_or_default();
    PhpIniDirectives {
        memory_limit: get_directive(&ini, "memory_limit").unwrap_or_else(|| "512M".into()),
        upload_max_filesize: get_directive(&ini, "upload_max_filesize").unwrap_or_else(|| "128M".into()),
        post_max_size: get_directive(&ini, "post_max_size").unwrap_or_else(|| "128M".into()),
        max_execution_time: get_directive(&ini, "max_execution_time").unwrap_or_else(|| "120".into()),
        opcache_enable: get_directive(&ini, "opcache.enable").unwrap_or_else(|| "1".into()),
    }
}

fn get_directive(ini: &str, key: &str) -> Option<String> {
    let prefix = format!("{}=", key.to_lowercase());
    for line in ini.lines() {
        let t = line.trim();
        if t.starts_with(';') || t.is_empty() {
            continue;
        }
        let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        if compact.to_lowercase().starts_with(&prefix) {
            return t.split_once('=').map(|(_, v)| v.trim().to_string());
        }
    }
    None
}

pub fn set_directive(root: &Path, version: &str, key: &str, value: &str) -> Result<(), String> {
    let allowed = [
        "memory_limit",
        "upload_max_filesize",
        "post_max_size",
        "max_execution_time",
        "opcache.enable",
    ];
    if !allowed.contains(&key) {
        return Err(format!("Directive '{key}' is not in the allow-list."));
    }
    if value.contains('\n') || value.contains('\r') || value.len() > 32 {
        return Err("Invalid directive value.".into());
    }
    let ini_path = php_ini_path(root, version);
    if !ini_path.exists() {
        return Err(format!("php.ini not found for PHP {version}."));
    }
    let content = fs::read_to_string(&ini_path).map_err(|e| e.to_string())?;
    let bak = ini_path.with_extension("ini.bak");
    let _ = fs::copy(&ini_path, &bak);

    let key_low = key.to_lowercase();
    let mut found = false;
    let mut lines: Vec<String> = content
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            let uncommented = trimmed.trim_start_matches(';').trim();
            let compact: String = uncommented.chars().filter(|c| !c.is_whitespace()).collect();
            if compact.to_lowercase().starts_with(&format!("{key_low}=")) {
                found = true;
                format!("{key} = {value}")
            } else {
                line.to_string()
            }
        })
        .collect();

    if !found {
        lines.push(format!("{key} = {value}"));
    }
    fs::write(&ini_path, lines.join("\r\n") + "\r\n").map_err(|e| e.to_string())
}

pub fn read_raw_ini(root: &Path, version: &str) -> Result<String, String> {
    let p = php_ini_path(root, version);
    fs::read_to_string(&p).map_err(|e| format!("Cannot read {}: {e}", p.display()))
}

pub fn save_raw_ini(root: &Path, version: &str, content: &str) -> Result<(), String> {
    let p = php_ini_path(root, version);
    if p.exists() {
        let _ = fs::copy(&p, p.with_extension("ini.bak"));
    }
    fs::write(&p, content).map_err(|e| format!("Cannot save {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_extension_preserving_comments() {
        let ini = "; PHP config\r\n;extension=curl\r\nextension=mbstring\r\n";
        let out = set_extension_line(ini, "curl", true);
        assert!(out.contains("; PHP config"));
        assert!(out.contains("\r\nextension=curl\r\n"));
        let out2 = set_extension_line(&out, "mbstring", false);
        assert!(out2.contains(";extension=mbstring"));
    }
}
