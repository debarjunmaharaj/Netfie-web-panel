use crate::core::{atomic_write, HOSTS_BEGIN, HOSTS_END, HOSTS_PATH};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn nginx_exe(root: &Path) -> PathBuf {
    root.join("bin").join("nginx").join("nginx.exe")
}

pub fn nginx_conf_path(root: &Path) -> PathBuf {
    root.join("conf").join("nginx").join("nginx.conf")
}

pub fn ensure_nginx_main_conf(root: &Path, http_port: u16, https_port: u16) -> Result<PathBuf, String> {
    let conf = nginx_conf_path(root);
    let root_fwd = root.to_string_lossy().replace('\\', "/");
    let php_port = 9000u16;
    let content = format!(
        r#"worker_processes  1;
error_log  "{root_fwd}/logs/nginx/error.log";
pid        "{root_fwd}/logs/nginx/nginx.pid";

events {{
    worker_connections  1024;
}}

http {{
    include       mime.types;
    default_type  application/octet-stream;
    access_log    "{root_fwd}/logs/nginx/access.log";
    sendfile      on;
    keepalive_timeout  65;
    client_max_body_size 128M;

    server {{
        listen       {http_port};
        server_name  localhost;
        root         "{root_fwd}/www/localhost";
        index        index.php index.html index.htm;

        location / {{
            try_files $uri $uri/ /index.php?$query_string;
        }}

        location ~ \.php$ {{
            fastcgi_pass   127.0.0.1:{php_port};
            fastcgi_index  index.php;
            fastcgi_param  SCRIPT_FILENAME $document_root$fastcgi_script_name;
            include        fastcgi_params;
        }}
    }}

    include "{root_fwd}/conf/nginx/sites-enabled/*.conf";
}}
"#
    );
    // Keep https_port referenced cleanly for future TLS vhosts
    let _ = https_port;
    atomic_write(&conf, &content)?;
    Ok(conf)
}

pub fn write_vhost(
    root: &Path,
    domain: &str,
    site_root: &str,
    http_port: u16,
    php_port: Option<u16>,
    preset: &str,
) -> Result<PathBuf, String> {
    let vhost_dir = root.join("conf").join("nginx").join("sites-enabled");
    fs::create_dir_all(&vhost_dir).map_err(|e| e.to_string())?;
    let site_root_fwd = site_root.replace('\\', "/");
    let try_files = match preset {
        "laravel" | "wordpress" => "try_files $uri $uri/ /index.php?$query_string;",
        _ => "try_files $uri $uri/ =404;",
    };
    let php_block = if let Some(port) = php_port {
        format!(
            r#"
    location ~ \.php$ {{
        fastcgi_pass   127.0.0.1:{port};
        fastcgi_index  index.php;
        fastcgi_param  SCRIPT_FILENAME $document_root$fastcgi_script_name;
        include        fastcgi_params;
    }}
"#
        )
    } else {
        String::new()
    };

    let content = format!(
        r#"server {{
    listen       {http_port};
    server_name  {domain};
    root         "{site_root_fwd}";
    index        index.php index.html index.htm;

    location / {{
        {try_files}
    }}
{php_block}}}
"#
    );

    let dest = vhost_dir.join(format!("{domain}.conf"));
    atomic_write(&dest, &content)?;
    Ok(dest)
}

pub fn remove_vhost(root: &Path, domain: &str) {
    let dest = root
        .join("conf")
        .join("nginx")
        .join("sites-enabled")
        .join(format!("{domain}.conf"));
    let _ = fs::remove_file(dest);
}

pub fn test_nginx_config(root: &Path) -> Result<String, String> {
    let exe = nginx_exe(root);
    if !exe.exists() {
        return Err("Nginx binary not installed in C:\\Netfie\\bin\\nginx\\nginx.exe".into());
    }
    let conf = nginx_conf_path(root);
    let out = Command::new(&exe)
        .args(["-p", &root.to_string_lossy(), "-c", &conf.to_string_lossy(), "-t"])
        .output()
        .map_err(|e| format!("Failed to run nginx -t: {e}"))?;
    let msg = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .trim()
    .to_string();
    if out.status.success() {
        Ok(msg)
    } else {
        Err(msg)
    }
}

pub fn build_hosts_block(domains: &[String]) -> String {
    let mut lines = vec![HOSTS_BEGIN.to_string()];
    for d in domains {
        lines.push(format!("127.0.0.1 {d}"));
    }
    lines.push(HOSTS_END.to_string());
    lines.join("\r\n")
}

pub fn merge_hosts_content(existing: &str, domains: &[String]) -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut inside = false;
    for line in existing.lines() {
        let t = line.trim();
        if t == HOSTS_BEGIN {
            inside = true;
            continue;
        }
        if t == HOSTS_END {
            inside = false;
            continue;
        }
        if !inside {
            kept.push(line);
        }
    }
    let mut out = kept.join("\r\n");
    if !out.ends_with("\r\n") && !out.is_empty() {
        out.push_str("\r\n");
    }
    if !domains.is_empty() {
        out.push_str("\r\n");
        out.push_str(&build_hosts_block(domains));
        out.push_str("\r\n");
    }
    out
}

pub fn sync_hosts_file(root: &Path, domains: &[String]) -> Result<String, String> {
    let hosts_path = Path::new(HOSTS_PATH);
    let existing = fs::read_to_string(hosts_path)
        .map_err(|e| format!("Cannot read Windows hosts file: {e}"))?;
    let backup_path = root.join("conf").join("hosts.bak");
    let _ = fs::write(&backup_path, &existing);

    let merged = merge_hosts_content(&existing, domains);
    fs::write(hosts_path, merged).map_err(|e| {
        format!(
            "Permission denied updating {} ({e}). Run Netfie Web Panel as Administrator to sync hosts automatically.",
            HOSTS_PATH
        )
    })?;
    Ok(format!("Synced {} domain(s) to Windows hosts file.", domains.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_hosts_without_touching_other_lines() {
        let orig = "127.0.0.1 localhost\r\n# BEGIN NETFIE\r\n127.0.0.1 old.test\r\n# END NETFIE\r\n10.0.0.1 corp.local";
        let merged = merge_hosts_content(orig, &["app.test".into(), "api.test".into()]);
        assert!(merged.contains("127.0.0.1 localhost"));
        assert!(merged.contains("10.0.0.1 corp.local"));
        assert!(!merged.contains("old.test"));
        assert!(merged.contains("127.0.0.1 app.test"));
        assert!(merged.contains("127.0.0.1 api.test"));
    }
}
