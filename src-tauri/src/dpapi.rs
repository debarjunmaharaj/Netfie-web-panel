//! Windows DPAPI secret encryption helper (`CurrentUser` scope).
//! Stores secrets encrypted at rest without external crypto crates.

use std::fs;
use std::path::Path;
use std::process::Command;

pub fn protect_to_file(secret: &str, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let escaped = secret.replace('\'', "''");
    let dest_esc = dest.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "Add-Type -AssemblyName System.Security; \
         $bytes = [System.Text.Encoding]::UTF8.GetBytes('{escaped}'); \
         $enc = [System.Security.Cryptography.ProtectedData]::Protect($bytes, $null, 'CurrentUser'); \
         [System.IO.File]::WriteAllBytes('{dest_esc}', $enc)"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("DPAPI protect failed: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn unprotect_from_file(src: &Path) -> Result<String, String> {
    if !src.exists() {
        return Err(format!("Secret file not found: {}", src.display()));
    }
    let src_esc = src.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "Add-Type -AssemblyName System.Security; \
         $enc = [System.IO.File]::ReadAllBytes('{src_esc}'); \
         $dec = [System.Security.Cryptography.ProtectedData]::Unprotect($enc, $null, 'CurrentUser'); \
         [System.Text.Encoding]::UTF8.GetString($dec)"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("DPAPI unprotect failed: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn ensure_db_root_secret(root: &Path) -> Result<String, String> {
    let secret_path = root.join("data").join("mariadb_root.dpapi");
    if secret_path.exists() {
        return unprotect_from_file(&secret_path);
    }
    // Generate a 24-char pseudo-random password using system entropy
    let ps = "-join ((48..57)+(65..90)+(97..122) | Get-Random -Count 24 | ForEach-Object {[char]$_})";
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", ps])
        .output()
        .map_err(|e| e.to_string())?;
    let password = String::from_utf8_lossy(&out.stdout).trim().to_string();
    protect_to_file(&password, &secret_path)?;
    Ok(password)
}
