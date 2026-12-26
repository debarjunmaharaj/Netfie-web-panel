//! Built-in runtime manifest with one-click defaults for Windows x64.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeManifestEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub url: String,
    pub sha256: Option<String>,
    pub notes: String,
}

pub fn builtin_manifest() -> Vec<RuntimeManifestEntry> {
    vec![
        RuntimeManifestEntry {
            id: "nginx".into(),
            name: "Nginx Web Server".into(),
            version: "1.26.3".into(),
            url: "https://nginx.org/download/nginx-1.26.3.zip".into(),
            sha256: None,
            notes: "Lightweight Windows x64 reverse proxy & FastCGI web server.".into(),
        },
        RuntimeManifestEntry {
            id: "php-8.4".into(),
            name: "PHP 8.4 NTS (FastCGI)".into(),
            version: "8.4.x".into(),
            url: "https://windows.php.net/downloads/releases/php-8.4-nts-Win32-vs17-x64.zip".into(),
            sha256: None,
            notes: "Recommended PHP Non-Thread-Safe build for Windows FastCGI.".into(),
        },
        RuntimeManifestEntry {
            id: "php-8.3".into(),
            name: "PHP 8.3 NTS (FastCGI)".into(),
            version: "8.3.x".into(),
            url: "https://windows.php.net/downloads/releases/php-8.3-nts-Win32-vs16-x64.zip".into(),
            sha256: None,
            notes: "Stable PHP 8.3 Non-Thread-Safe build.".into(),
        },
        RuntimeManifestEntry {
            id: "mariadb".into(),
            name: "MariaDB Server".into(),
            version: "11.3.2".into(),
            url: "https://archive.mariadb.org/mariadb-11.3.2/winx64-packages/mariadb-11.3.2-winx64.zip".into(),
            sha256: None,
            notes: "Drop-in MySQL-compatible local database server.".into(),
        },
    ]
}
