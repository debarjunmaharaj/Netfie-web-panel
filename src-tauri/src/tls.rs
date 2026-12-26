//! Per-machine Local Root CA & site certificate manager (Windows Trusted Root store).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TlsStatus {
    pub ca_exists: bool,
    pub ca_path: String,
    pub ca_trusted: bool,
    pub site_certs: Vec<String>,
}

pub fn ca_cert_path(root: &Path) -> PathBuf {
    root.join("ssl").join("netfie-root-ca.cer")
}

pub fn site_cert_dir(root: &Path) -> PathBuf {
    root.join("ssl").join("sites")
}

pub fn get_tls_status(root: &Path) -> TlsStatus {
    let ca = ca_cert_path(root);
    let mut site_certs = Vec::new();
    if let Ok(entries) = fs::read_dir(site_cert_dir(root)) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".cer") || name.ends_with(".crt") {
                site_certs.push(name);
            }
        }
    }
    let ca_trusted = Command::new("certutil")
        .args(["-user", "-store", "Root", "Netfie Local Root CA"])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);

    TlsStatus {
        ca_exists: ca.exists(),
        ca_path: ca.to_string_lossy().to_string(),
        ca_trusted,
        site_certs,
    }
}

pub fn generate_root_ca(root: &Path) -> Result<String, String> {
    let dir = root.join("ssl");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ca_path = ca_cert_path(root);
    let ca_esc = ca_path.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Netfie Local Root CA' \
         -KeyUsage CertSign,CRLSign,DigitalSignature -KeyAlgorithm RSA -KeyLength 2048 \
         -CertStoreLocation 'Cert:\\CurrentUser\\My' -NotAfter (Get-Date).AddYears(10) \
         -TextExtension @('2.5.29.19={{critical}}{{text}}ca=1'); \
         Export-Certificate -Cert $cert -FilePath '{ca_esc}' -Force | Out-Null; \
         $cert.Thumbprint"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to generate Root CA: {e}"))?;
    if out.status.success() {
        let _ = fs::write(dir.join("ca.thumbprint"), &out.stdout);
        Ok(format!("Generated Netfie Local Root CA at {}", ca_path.display()))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn trust_root_ca(root: &Path) -> Result<String, String> {
    let ca = ca_cert_path(root);
    if !ca.exists() {
        generate_root_ca(root)?;
    }
    let out = Command::new("certutil")
        .args(["-user", "-addstore", "Root", &ca.to_string_lossy()])
        .output()
        .map_err(|e| format!("certutil failed: {e}"))?;
    if out.status.success() {
        Ok("Netfie Local Root CA installed in Windows CurrentUser Trusted Root store.".into())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn untrust_root_ca() -> Result<String, String> {
    let out = Command::new("certutil")
        .args(["-user", "-delstore", "Root", "Netfie Local Root CA"])
        .output()
        .map_err(|e| format!("certutil failed: {e}"))?;
    if out.status.success() {
        Ok("Removed Netfie Local Root CA from Windows Trusted Root store.".into())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn generate_site_cert(root: &Path, domain: &str) -> Result<String, String> {
    let sdir = site_cert_dir(root);
    fs::create_dir_all(&sdir).map_err(|e| e.to_string())?;
    let cert_path = sdir.join(format!("{domain}.cer"));
    let cert_esc = cert_path.to_string_lossy().replace('\'', "''");
    let ps = format!(
        "$cert = New-SelfSignedCertificate -DnsName '{domain}','localhost' \
         -CertStoreLocation 'Cert:\\CurrentUser\\My' -NotAfter (Get-Date).AddDays(825); \
         Export-Certificate -Cert $cert -FilePath '{cert_esc}' -Force | Out-Null; \
         $cert.Thumbprint"
    );
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps])
        .output()
        .map_err(|e| format!("Failed to generate site cert: {e}"))?;
    if out.status.success() {
        Ok(format!("Issued local TLS cert for {domain}"))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
