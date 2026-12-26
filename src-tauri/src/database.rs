use crate::core::atomic_write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn mariadb_bin_dir(root: &Path) -> PathBuf {
    root.join("bin").join("mariadb").join("bin")
}

pub fn mariadbd_exe(root: &Path) -> PathBuf {
    mariadb_bin_dir(root).join("mariadbd.exe")
}

pub fn mariadb_cli(root: &Path) -> PathBuf {
    let m = mariadb_bin_dir(root).join("mariadb.exe");
    if m.exists() {
        m
    } else {
        mariadb_bin_dir(root).join("mysql.exe")
    }
}

pub fn mariadb_dump_exe(root: &Path) -> PathBuf {
    let m = mariadb_bin_dir(root).join("mariadb-dump.exe");
    if m.exists() {
        m
    } else {
        mariadb_bin_dir(root).join("mysqldump.exe")
    }
}

pub fn mariadb_admin_exe(root: &Path) -> PathBuf {
    let m = mariadb_bin_dir(root).join("mariadb-admin.exe");
    if m.exists() {
        m
    } else {
        mariadb_bin_dir(root).join("mysqladmin.exe")
    }
}

pub fn my_ini_path(root: &Path) -> PathBuf {
    root.join("conf").join("mariadb").join("my.ini")
}

pub fn ensure_my_ini(root: &Path, port: u16) -> Result<PathBuf, String> {
    let ini = my_ini_path(root);
    let data_dir = root.join("data").join("mariadb");
    fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let data_fwd = data_dir.to_string_lossy().replace('\\', "/");
    let log_fwd = root
        .join("logs")
        .join("mariadb")
        .join("error.log")
        .to_string_lossy()
        .replace('\\', "/");

    let content = format!(
        r#"[mysqld]
bind-address = 127.0.0.1
port = {port}
datadir = "{data_fwd}"
log_error = "{log_fwd}"
character-set-server = utf8mb4
collation-server = utf8mb4_unicode_ci
default-storage-engine = InnoDB

[client]
port = {port}
default-character-set = utf8mb4
"#
    );
    atomic_write(&ini, &content)?;
    Ok(ini)
}

pub fn ensure_data_initialized(root: &Path) -> Result<(), String> {
    let data_dir = root.join("data").join("mariadb");
    if data_dir.join("mysql").exists() {
        return Ok(());
    }
    let install_db = mariadb_bin_dir(root).join("mariadb-install-db.exe");
    let alt_install = mariadb_bin_dir(root).join("mysql_install_db.exe");
    let exe = if install_db.exists() { install_db } else { alt_install };
    if !exe.exists() {
        return Err("MariaDB installer binary not found in C:\\Netfie\\bin\\mariadb\\bin\\.".into());
    }
    fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;
    let out = Command::new(&exe)
        .arg(format!("--datadir={}", data_dir.display()))
        .output()
        .map_err(|e| format!("Failed to initialize MariaDB data dir: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn run_sql_cli(root: &Path, port: u16, sql: &str) -> Result<String, String> {
    let cli = mariadb_cli(root);
    if !cli.exists() {
        return Err("MariaDB client is not installed yet. Install MariaDB from the Setup Wizard / Runtimes page.".into());
    }
    let out = Command::new(&cli)
        .args(["-h", "127.0.0.1", "-P", &port.to_string(), "-u", "root", "--batch", "-e", sql])
        .output()
        .map_err(|e| format!("Failed to execute SQL: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn export_db_sql(root: &Path, port: u16, db_name: &str, dest_file: &Path) -> Result<(), String> {
    let dump = mariadb_dump_exe(root);
    if !dump.exists() {
        return Err("mariadb-dump.exe not found. Install MariaDB first.".into());
    }
    if let Some(parent) = dest_file.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let out = Command::new(&dump)
        .args([
            "-h",
            "127.0.0.1",
            "-P",
            &port.to_string(),
            "-u",
            "root",
            "--single-transaction",
            db_name,
        ])
        .output()
        .map_err(|e| format!("Failed to run mariadb-dump: {e}"))?;
    if out.status.success() {
        fs::write(dest_file, &out.stdout).map_err(|e| e.to_string())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

pub fn list_tables(root: &Path, port: u16, db_name: &str) -> Result<Vec<String>, String> {
    let out = run_sql_cli(root, port, &format!("SHOW TABLES FROM `{db_name}`;"))?;
    Ok(out
        .lines()
        .skip(1)
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect())
}

pub fn describe_table(root: &Path, port: u16, db_name: &str, table: &str) -> Result<String, String> {
    run_sql_cli(root, port, &format!("DESCRIBE `{db_name}`.`{table}`;"))
}

pub fn import_db_sql(root: &Path, port: u16, db_name: &str, sql_file: &Path) -> Result<String, String> {
    if !sql_file.exists() {
        return Err(format!("SQL file not found: {}", sql_file.display()));
    }
    let sql = fs::read_to_string(sql_file).map_err(|e| format!("Cannot read SQL file: {e}"))?;
    let cli = mariadb_cli(root);
    if !cli.exists() {
        return Err("MariaDB client not installed yet.".into());
    }
    let mut child = Command::new(&cli)
        .args(["-h", "127.0.0.1", "-P", &port.to_string(), "-u", "root", db_name])
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to start mariadb.exe: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        stdin.write_all(sql.as_bytes()).map_err(|e| e.to_string())?;
    }
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(format!("Imported {} into {db_name}", sql_file.display()))
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}
