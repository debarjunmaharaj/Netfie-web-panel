use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const DEFAULT_ROOT: &str = r"C:\Netfie";
pub const HOSTS_PATH: &str = r"C:\Windows\System32\drivers\etc\hosts";
pub const HOSTS_BEGIN: &str = "# BEGIN NETFIE";
pub const HOSTS_END: &str = "# END NETFIE";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanelError {
    pub code: String,
    pub message: String,
    pub cause: String,
    pub fix: String,
}

impl PanelError {
    pub fn new(code: &str, message: impl Into<String>, cause: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
            cause: cause.into(),
            fix: fix.into(),
        }
    }

    pub fn to_string_msg(&self) -> String {
        format!("[{}] {} — {}", self.code, self.message, self.fix)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapConfig {
    pub root_dir: String,
    pub first_run_done: bool,
}

pub fn bootstrap_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_ROOT))
        .join("Netfie")
        .join("bootstrap.json")
}

pub fn load_bootstrap() -> BootstrapConfig {
    let p = bootstrap_path();
    if let Ok(raw) = fs::read_to_string(&p) {
        if let Ok(cfg) = serde_json::from_str::<BootstrapConfig>(&raw) {
            return cfg;
        }
    }
    BootstrapConfig {
        root_dir: DEFAULT_ROOT.to_string(),
        first_run_done: false,
    }
}

pub fn save_bootstrap(cfg: &BootstrapConfig) -> Result<(), String> {
    let p = bootstrap_path();
    if let Some(parent) = p.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
    }
    atomic_write(&p, &serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?)
}

pub fn ensure_layout(root: &Path) -> Result<(), String> {
    let dirs_to_make = [
        root.join("bin").join("nginx"),
        root.join("bin").join("php"),
        root.join("bin").join("mariadb"),
        root.join("conf").join("nginx").join("sites-enabled"),
        root.join("conf").join("php"),
        root.join("conf").join("mariadb"),
        root.join("conf").join("custom"),
        root.join("data"),
        root.join("logs").join("nginx"),
        root.join("logs").join("php"),
        root.join("logs").join("mariadb"),
        root.join("ssl").join("sites"),
        root.join("backups"),
        root.join("www").join("localhost"),
    ];
    for d in &dirs_to_make {
        fs::create_dir_all(d).map_err(|e| format!("Cannot create {}: {e}", d.display()))?;
    }

    // Starter localhost dashboard page
    let index_path = root.join("www").join("localhost").join("index.html");
    if !index_path.exists() {
        let html = "<!DOCTYPE html><html><head><meta charset='utf-8'><title>Netfie Localhost</title><style>body{font-family:'Segoe UI',sans-serif;background:#f6f7fb;color:#141621;display:grid;place-items:center;height:100vh;margin:0}main{background:#fff;padding:32px 40px;border-radius:14px;border:1px solid #e6e8f0;max-width:520px}h1{margin:0 0 8px;color:#6344f5}code{background:#f1f3f9;padding:2px 6px;border-radius:5px}</style></head><body><main><h1>Netfie Web Panel Ready</h1><p>Your local server root is <code>C:\\Netfie\\www\\localhost</code>.</p><p>Create a <code>.test</code> site or edit files in the Netfie File Manager.</p></main></body></html>";
        let _ = fs::write(&index_path, html);
    }

    let info_php = root.join("www").join("localhost").join("index.php");
    if !info_php.exists() {
        let _ = fs::write(&info_php, "<?php\n// Netfie Web Panel Default Entry\nphpinfo();\n");
    }

    Ok(())
}

pub fn atomic_write(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Create dir failed: {e}"))?;
    }
    let tmp = path.with_extension("netfie.tmp");
    fs::write(&tmp, content).map_err(|e| format!("Write temp failed ({}): {e}", tmp.display()))?;
    if path.exists() {
        let bak = path.with_extension("netfie.bak");
        let _ = fs::copy(path, &bak);
    }
    fs::rename(&tmp, path).map_err(|e| format!("Atomic rename failed ({}): {e}", path.display()))
}

pub fn now_label() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let s = secs % 60;
    let m = (secs / 60) % 60;
    let h = (secs / 3600) % 24;
    format!("{h:02}:{m:02}:{s:02} UTC")
}

pub fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn validate_domain(domain: &str) -> Result<String, String> {
    let d = domain.trim().to_lowercase();
    if d.is_empty() || d.len() > 253 {
        return Err("Domain must be between 1 and 253 characters.".into());
    }
    if !d.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err("Domain may only contain ASCII letters, digits, dots, and hyphens.".into());
    }
    if d.starts_with('-') || d.ends_with('-') || d.starts_with('.') || d.ends_with('.') || d.contains("..") {
        return Err("Invalid domain format.".into());
    }
    Ok(d)
}

pub fn validate_identifier(name: &str, label: &str) -> Result<String, String> {
    let n = name.trim();
    if n.is_empty() || n.len() > 64 {
        return Err(format!("{label} must be between 1 and 64 characters."));
    }
    if !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(format!("{label} may only contain letters, digits, underscores, and hyphens."));
    }
    Ok(n.to_string())
}

pub fn resolve_sandboxed(root: &Path, rel: &str) -> Result<PathBuf, String> {
    let cleaned = rel.trim().replace('/', "\\");
    let rel_path = Path::new(&cleaned);
    for comp in rel_path.components() {
        match comp {
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => {
                return Err("Path traversal or absolute path is not allowed.".into());
            }
            _ => {}
        }
    }
    let root_canon = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let candidate = root_canon.join(rel_path);
    if candidate.exists() {
        let cand_canon = fs::canonicalize(&candidate).map_err(|e| format!("Invalid path: {e}"))?;
        if !cand_canon.starts_with(&root_canon) {
            return Err("Access denied: path escapes the project root.".into());
        }
        Ok(cand_canon)
    } else {
        Ok(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_domains() {
        assert_eq!(validate_domain("MyApp.TEST").unwrap(), "myapp.test");
        assert!(validate_domain("../bad").is_err());
        assert!(validate_domain("bad domain.test").is_err());
        assert!(validate_domain("a..b.test").is_err());
    }

    #[test]
    fn validates_identifiers() {
        assert_eq!(validate_identifier("shop_db_1", "DB").unwrap(), "shop_db_1");
        assert!(validate_identifier("db; DROP TABLE x", "DB").is_err());
    }

    #[test]
    fn blocks_path_traversal() {
        let root = Path::new(r"C:\Netfie\www");
        assert!(resolve_sandboxed(root, r"..\conf\nginx.conf").is_err());
        assert!(resolve_sandboxed(root, r"C:\Windows\System32").is_err());
    }
}
