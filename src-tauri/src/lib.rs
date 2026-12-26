mod core;
mod database;
mod dpapi;
mod files;
mod job;
mod mail;
mod php;
mod ports;
mod runtime;
mod scheduler;
mod system;
mod tls;
mod web;

use crate::core::{
    atomic_write, ensure_layout, load_bootstrap, now_label, save_bootstrap, validate_domain,
    validate_identifier, BootstrapConfig,
};
use crate::files::FsEntry;
use crate::mail::{start_smtp_sink, MailEntry, MailServerHandle};
use crate::php::{PhpExtension, PhpIniDirectives};
use crate::ports::{scan_standard_ports, PortStatus};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use sysinfo::{Disks, Pid, System};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, State, WindowEvent};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ServiceState {
    Stopped,
    Starting,
    Running,
    Stopping,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceInfo {
    pub id: String,
    pub name: String,
    pub port: String,
    pub pid: Option<u32>,
    pub ram_mb: u64,
    pub state: ServiceState,
    pub cls: String,
    pub installed: bool,
    pub binary_path: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteInfo {
    pub id: u64,
    pub domain: String,
    pub root_path: String,
    pub php_version: String,
    pub preset: String,
    pub ssl: bool,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseInfo {
    pub name: String,
    pub tables: u32,
    pub size: String,
    pub user: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronJob {
    pub id: u64,
    pub schedule: String,
    pub command: String,
    pub last_run: String,
    pub last_status: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupInfo {
    pub id: u64,
    pub label: String,
    pub path: String,
    pub size_kb: u64,
    pub sha256: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityItem {
    pub text: String,
    pub time: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLine {
    pub time: String,
    pub message: String,
    pub level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub root_dir: String,
    pub first_run_done: bool,
    pub start_with_windows: bool,
    pub hosts_sync: bool,
    pub web_server: String,
    pub global_php: String,
    pub db_engine: String,
    pub http_port: u16,
    pub https_port: u16,
    pub db_port: u16,
    pub php_port: u16,
    pub smtp_port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub installed: bool,
    pub install_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SystemMetrics {
    pub cpu_percent: f32,
    pub host_ram_used_mb: u64,
    pub host_ram_total_mb: u64,
    pub disk_free_gb: u64,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedStore {
    next_id: u64,
    sites: Vec<SiteInfo>,
    databases: Vec<DatabaseInfo>,
    cron_jobs: Vec<CronJob>,
    backups: Vec<BackupInfo>,
    settings: AppSettings,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppSnapshot {
    pub services: Vec<ServiceInfo>,
    pub sites: Vec<SiteInfo>,
    pub databases: Vec<DatabaseInfo>,
    pub cron_jobs: Vec<CronJob>,
    pub backups: Vec<BackupInfo>,
    pub emails: Vec<MailEntry>,
    pub php_versions: Vec<String>,
    pub php_extensions: Vec<PhpExtension>,
    pub php_directives: PhpIniDirectives,
    pub activities: Vec<ActivityItem>,
    pub logs: Vec<LogLine>,
    pub ports: Vec<PortStatus>,
    pub runtimes: Vec<RuntimeInfo>,
    pub settings: AppSettings,
    pub metrics: SystemMetrics,
}

pub struct AppState {
    started_at: Instant,
    sys: Mutex<System>,
    job: Option<job::JobObject>,
    children: Mutex<HashMap<String, Child>>,
    mail_server: Mutex<Option<MailServerHandle>>,
    inbox: Arc<Mutex<Vec<MailEntry>>>,
    next_mail_id: Arc<Mutex<u64>>,
    inner: Mutex<InnerState>,
}

struct InnerState {
    store: PersistedStore,
    activities: Vec<ActivityItem>,
    logs: Vec<LogLine>,
    service_errors: HashMap<String, String>,
    mail_running: bool,
}

fn state_file_path(root: &Path) -> PathBuf {
    root.join("data").join("netfie-state.json")
}

fn load_store(bootstrap: &BootstrapConfig) -> PersistedStore {
    let root = PathBuf::from(&bootstrap.root_dir);
    let path = state_file_path(&root);
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(store) = serde_json::from_str::<PersistedStore>(&raw) {
            return store;
        }
    }
    PersistedStore {
        next_id: 2,
        sites: vec![SiteInfo {
            id: 1,
            domain: "localhost".into(),
            root_path: root.join("www").join("localhost").to_string_lossy().to_string(),
            php_version: "8.4".into(),
            preset: "plain".into(),
            ssl: false,
            status: "active".into(),
        }],
        databases: Vec::new(),
        cron_jobs: Vec::new(),
        backups: Vec::new(),
        settings: AppSettings {
            root_dir: bootstrap.root_dir.clone(),
            first_run_done: bootstrap.first_run_done,
            start_with_windows: false,
            hosts_sync: true,
            web_server: "Nginx 1.26".into(),
            global_php: "8.4".into(),
            db_engine: "MariaDB 11.3".into(),
            http_port: 80,
            https_port: 443,
            db_port: 3306,
            php_port: 9000,
            smtp_port: 1025,
        },
    }
}

fn save_store(store: &PersistedStore) {
    let root = PathBuf::from(&store.settings.root_dir);
    let path = state_file_path(&root);
    if let Ok(json) = serde_json::to_string_pretty(store) {
        let _ = atomic_write(&path, &json);
    }
}

impl AppState {
    pub fn new() -> Self {
        let bootstrap = load_bootstrap();
        let root = PathBuf::from(&bootstrap.root_dir);
        let _ = ensure_layout(&root);
        let store = load_store(&bootstrap);
        save_store(&store);

        let mut sys = System::new_all();
        sys.refresh_cpu_all();
        sys.refresh_memory();

        let mut logs = vec![
            LogLine {
                time: now_label(),
                message: format!("Netfie Web Panel v1.0.0 ready (root: {})", bootstrap.root_dir),
                level: "ok".into(),
            },
            LogLine {
                time: now_label(),
                message: "Built-in SMTP Mail Catcher ready on 127.0.0.1:1025".into(),
                level: "ok".into(),
            },
        ];
        if !web::nginx_exe(&root).exists() {
            logs.push(LogLine {
                time: now_label(),
                message: "Nginx not installed yet — place binaries in C:\\Netfie\\bin\\nginx or use Setup Wizard.".into(),
                level: "warn".into(),
            });
        }

        Self {
            started_at: Instant::now(),
            sys: Mutex::new(sys),
            job: job::JobObject::new(),
            children: Mutex::new(HashMap::new()),
            mail_server: Mutex::new(None),
            inbox: Arc::new(Mutex::new(Vec::new())),
            next_mail_id: Arc::new(Mutex::new(1)),
            inner: Mutex::new(InnerState {
                store,
                activities: vec![ActivityItem {
                    text: "Netfie workspace initialized on disk".into(),
                    time: now_label(),
                    color: "#12a150".into(),
                }],
                logs,
                service_errors: HashMap::new(),
                mail_running: false,
            }),
        }
    }

    pub fn shutdown_all(&self) {
        if let Ok(mut children) = self.children.lock() {
            for (id, mut child) in children.drain() {
                if id == "web" {
                    let root = PathBuf::from(&self.inner.lock().unwrap().store.settings.root_dir);
                    let _ = Command::new(web::nginx_exe(&root))
                        .args(["-p", &root.to_string_lossy(), "-s", "quit"])
                        .status();
                } else if id == "db" {
                    let root = PathBuf::from(&self.inner.lock().unwrap().store.settings.root_dir);
                    let _ = Command::new(database::mariadb_admin_exe(&root))
                        .args(["-h", "127.0.0.1", "-u", "root", "shutdown"])
                        .status();
                }
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let Ok(mut ms) = self.mail_server.lock() {
            if let Some(mut handle) = ms.take() {
                handle.stop();
            }
        }
        if let Ok(mut inner) = self.inner.lock() {
            inner.mail_running = false;
        }
    }
}

fn push_log(inner: &mut InnerState, msg: impl Into<String>, level: &str) {
    inner.logs.push(LogLine {
        time: now_label(),
        message: msg.into(),
        level: level.into(),
    });
    if inner.logs.len() > 250 {
        inner.logs.remove(0);
    }
}

fn push_activity(inner: &mut InnerState, text: impl Into<String>, color: &str) {
    inner.activities.insert(
        0,
        ActivityItem {
            text: text.into(),
            time: now_label(),
            color: color.into(),
        },
    );
    if inner.activities.len() > 10 {
        inner.activities.truncate(10);
    }
}

fn proc_ram_mb(sys: &System, pid: u32) -> u64 {
    sys.process(Pid::from_u32(pid))
        .map(|p| p.memory() / (1024 * 1024))
        .unwrap_or(0)
}

fn build_snapshot(state: &AppState) -> AppSnapshot {
    let mut sys = state.sys.lock().unwrap();
    sys.refresh_cpu_all();
    sys.refresh_memory();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

    let cpu = sys.global_cpu_usage();
    let host_ram_used_mb = sys.used_memory() / (1024 * 1024);
    let host_ram_total_mb = sys.total_memory() / (1024 * 1024);
    let disks = Disks::new_with_refreshed_list();
    let disk_free_gb = disks
        .list()
        .iter()
        .find(|d| d.mount_point().to_string_lossy().starts_with('C'))
        .or_else(|| disks.list().first())
        .map(|d| d.available_space() / (1024 * 1024 * 1024))
        .unwrap_or(0);

    // Reap exited child processes
    let mut running_pids: HashMap<String, u32> = HashMap::new();
    {
        let mut children = state.children.lock().unwrap();
        let mut dead = Vec::new();
        for (id, child) in children.iter_mut() {
            match child.try_wait() {
                Ok(None) => {
                    running_pids.insert(id.clone(), child.id());
                }
                _ => dead.push(id.clone()),
            }
        }
        for id in dead {
            children.remove(&id);
        }
    }

    let inner = state.inner.lock().unwrap();
    let st = &inner.store.settings;
    let root = PathBuf::from(&st.root_dir);

    let nginx_bin = web::nginx_exe(&root);
    let db_bin = database::mariadbd_exe(&root);
    let php_versions = php::list_installed_versions(&root);
    let active_php = if php_versions.contains(&st.global_php) {
        st.global_php.clone()
    } else {
        php_versions.first().cloned().unwrap_or_else(|| st.global_php.clone())
    };
    let php_bin = php::php_cgi_exe(&root, &active_php);

    let make_svc = |id: &str, name: String, port: String, cls: &str, installed: bool, bin: &Path| {
        let pid = running_pids.get(id).copied();
        let err = inner.service_errors.get(id).cloned();
        let st_val = if pid.is_some() {
            ServiceState::Running
        } else if err.is_some() {
            ServiceState::Failed
        } else {
            ServiceState::Stopped
        };
        ServiceInfo {
            id: id.into(),
            name,
            port,
            pid,
            ram_mb: pid.map(|p| proc_ram_mb(&sys, p)).unwrap_or(0),
            state: st_val,
            cls: cls.into(),
            installed,
            binary_path: bin.to_string_lossy().to_string(),
            error: err,
        }
    };

    let mail_svc = ServiceInfo {
        id: "mail".into(),
        name: "Mail Catcher".into(),
        port: st.smtp_port.to_string(),
        pid: if inner.mail_running { Some(std::process::id()) } else { None },
        ram_mb: 0,
        state: if inner.mail_running { ServiceState::Running } else { ServiceState::Stopped },
        cls: "on-yellow".into(),
        installed: true,
        binary_path: "Built-in SMTP Sink".into(),
        error: inner.service_errors.get("mail").cloned(),
    };

    let services = vec![
        make_svc("web", st.web_server.clone(), format!("{}, {}", st.http_port, st.https_port), "on-purple", nginx_bin.exists(), &nginx_bin),
        make_svc("db", st.db_engine.clone(), st.db_port.to_string(), "on-orange", db_bin.exists(), &db_bin),
        make_svc("php", format!("PHP FastCGI {active_php}"), st.php_port.to_string(), "on-teal", php_bin.exists(), &php_bin),
        mail_svc,
    ];

    let ports = scan_standard_ports(&[
        (st.http_port, "HTTP"),
        (st.https_port, "HTTPS"),
        (st.db_port, "SQL"),
        (st.php_port, "PHP"),
        (st.smtp_port, "SMTP"),
    ]);

    let runtimes = vec![
        RuntimeInfo {
            id: "nginx".into(),
            name: "Nginx Web Server".into(),
            version: "1.26.x".into(),
            installed: nginx_bin.exists(),
            install_dir: root.join("bin").join("nginx").to_string_lossy().to_string(),
        },
        RuntimeInfo {
            id: "php-8.4".into(),
            name: "PHP FastCGI (NTS)".into(),
            version: active_php.clone(),
            installed: php_bin.exists(),
            install_dir: root.join("bin").join("php").join(&active_php).to_string_lossy().to_string(),
        },
        RuntimeInfo {
            id: "mariadb".into(),
            name: "MariaDB Server".into(),
            version: "11.3.x".into(),
            installed: db_bin.exists(),
            install_dir: root.join("bin").join("mariadb").to_string_lossy().to_string(),
        },
        RuntimeInfo {
            id: "mail".into(),
            name: "SMTP Mail Catcher".into(),
            version: "Built-in".into(),
            installed: true,
            install_dir: "Embedded in Netfie".into(),
        },
    ];

    let emails = state.inbox.lock().unwrap().clone();
    let php_extensions = php::list_extensions(&root, &active_php);
    let php_directives = php::read_directives(&root, &active_php);

    AppSnapshot {
        services,
        sites: inner.store.sites.clone(),
        databases: inner.store.databases.clone(),
        cron_jobs: inner.store.cron_jobs.clone(),
        backups: inner.store.backups.clone(),
        emails,
        php_versions,
        php_extensions,
        php_directives,
        activities: inner.activities.clone(),
        logs: inner.logs.clone(),
        ports,
        runtimes,
        settings: inner.store.settings.clone(),
        metrics: SystemMetrics {
            cpu_percent: cpu,
            host_ram_used_mb,
            host_ram_total_mb,
            disk_free_gb,
            uptime_secs: state.started_at.elapsed().as_secs(),
        },
    }
}

fn start_service_inner(id: &str, state: &AppState) -> Result<(), String> {
    let (root, st) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.clone())
    };
    let _ = ensure_layout(&root);

    match id {
        "mail" => {
            let mut ms = state.mail_server.lock().unwrap();
            if ms.is_some() {
                return Ok(());
            }
            let handle = start_smtp_sink(
                st.smtp_port,
                state.inbox.clone(),
                state.next_mail_id.clone(),
                Arc::new(|_| {}),
            )?;
            *ms = Some(handle);
            let mut inner = state.inner.lock().unwrap();
            inner.mail_running = true;
            inner.service_errors.remove("mail");
            push_activity(&mut inner, format!("Mail Catcher listening on 127.0.0.1:{}", st.smtp_port), "#eab308");
            push_log(&mut inner, format!("[mail] SMTP sink started on 127.0.0.1:{}", st.smtp_port), "ok");
            Ok(())
        }
        "web" => {
            let exe = web::nginx_exe(&root);
            if !exe.exists() {
                let msg = format!("Nginx is not installed yet. Install it in Setup / Runtimes or place nginx.exe in {}", exe.display());
                state.inner.lock().unwrap().service_errors.insert("web".into(), msg.clone());
                return Err(msg);
            }
            let conf = web::ensure_nginx_main_conf(&root, st.http_port, st.https_port)?;
            let child = Command::new(&exe)
                .args(["-p", &root.to_string_lossy(), "-c", &conf.to_string_lossy()])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Failed to start Nginx: {e}"))?;
            let pid = child.id();
            if let Some(ref j) = state.job {
                j.assign_pid(pid);
            }
            state.children.lock().unwrap().insert("web".into(), child);
            let mut inner = state.inner.lock().unwrap();
            inner.service_errors.remove("web");
            push_activity(&mut inner, format!("Nginx started (PID {pid})"), "#6344f5");
            push_log(&mut inner, format!("[nginx] Started PID {pid} on port {}", st.http_port), "ok");
            Ok(())
        }
        "php" => {
            let exe = php::php_cgi_exe(&root, &st.global_php);
            if !exe.exists() {
                let msg = format!("PHP {} is not installed yet. Place php-cgi.exe in {} or install via Runtimes.", st.global_php, exe.display());
                state.inner.lock().unwrap().service_errors.insert("php".into(), msg.clone());
                return Err(msg);
            }
            let child = Command::new(&exe)
                .args(["-b", &format!("127.0.0.1:{}", st.php_port)])
                .env("PHP_FCGI_MAX_REQUESTS", "500")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Failed to start PHP FastCGI: {e}"))?;
            let pid = child.id();
            if let Some(ref j) = state.job {
                j.assign_pid(pid);
            }
            state.children.lock().unwrap().insert("php".into(), child);
            let mut inner = state.inner.lock().unwrap();
            inner.service_errors.remove("php");
            push_activity(&mut inner, format!("PHP FastCGI {} started (PID {pid})", st.global_php), "#10acc2");
            push_log(&mut inner, format!("[php] FastCGI {} listening on 127.0.0.1:{} (PID {pid})", st.global_php, st.php_port), "ok");
            Ok(())
        }
        "db" => {
            let exe = database::mariadbd_exe(&root);
            if !exe.exists() {
                let msg = format!("MariaDB is not installed yet. Place binaries in C:\\Netfie\\bin\\mariadb\\ or install via Runtimes.");
                state.inner.lock().unwrap().service_errors.insert("db".into(), msg.clone());
                return Err(msg);
            }
            database::ensure_data_initialized(&root)?;
            let ini = database::ensure_my_ini(&root, st.db_port)?;
            let child = Command::new(&exe)
                .arg(format!("--defaults-file={}", ini.display()))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| format!("Failed to start MariaDB: {e}"))?;
            let pid = child.id();
            if let Some(ref j) = state.job {
                j.assign_pid(pid);
            }
            state.children.lock().unwrap().insert("db".into(), child);
            let mut inner = state.inner.lock().unwrap();
            inner.service_errors.remove("db");
            push_activity(&mut inner, format!("MariaDB started (PID {pid})"), "#ff7e3e");
            push_log(&mut inner, format!("[mariadb] Started PID {pid} on 127.0.0.1:{}", st.db_port), "ok");
            Ok(())
        }
        other => Err(format!("Unknown service: {other}")),
    }
}

fn stop_service_inner(id: &str, state: &AppState) {
    if id == "mail" {
        if let Some(mut h) = state.mail_server.lock().unwrap().take() {
            h.stop();
        }
        let mut inner = state.inner.lock().unwrap();
        inner.mail_running = false;
        push_activity(&mut inner, "Mail Catcher stopped", "#e53935");
        push_log(&mut inner, "[mail] SMTP sink stopped", "warn");
        return;
    }

    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    if let Some(mut child) = state.children.lock().unwrap().remove(id) {
        if id == "web" {
            let _ = Command::new(web::nginx_exe(&root))
                .args(["-p", &root.to_string_lossy(), "-s", "quit"])
                .status();
        } else if id == "db" {
            let _ = Command::new(database::mariadb_admin_exe(&root))
                .args(["-h", "127.0.0.1", "-u", "root", "shutdown"])
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    let mut inner = state.inner.lock().unwrap();
    push_activity(&mut inner, format!("Service '{id}' stopped"), "#e53935");
    push_log(&mut inner, format!("[supervisor] '{id}' stopped"), "warn");
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> AppSnapshot {
    build_snapshot(&state)
}

#[tauri::command]
fn toggle_service(id: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let is_running = if id == "mail" {
        state.inner.lock().unwrap().mail_running
    } else {
        state.children.lock().unwrap().contains_key(&id)
    };
    if is_running {
        stop_service_inner(&id, &state);
    } else {
        start_service_inner(&id, &state)?;
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn restart_service(id: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    stop_service_inner(&id, &state);
    start_service_inner(&id, &state)?;
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn set_all_services(running: bool, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    if running {
        let mut errs = Vec::new();
        for id in ["db", "php", "web", "mail"] {
            if let Err(e) = start_service_inner(id, &state) {
                errs.push(e);
            }
        }
        if !errs.is_empty() && errs.len() == 4 {
            return Err(errs.join("\n"));
        }
    } else {
        for id in ["web", "php", "db", "mail"] {
            stop_service_inner(id, &state);
        }
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn complete_first_run(root_dir: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let clean = root_dir.trim();
    if clean.is_empty() {
        return Err("Install folder cannot be empty.".into());
    }
    let root = PathBuf::from(clean);
    ensure_layout(&root)?;
    save_bootstrap(&BootstrapConfig {
        root_dir: clean.to_string(),
        first_run_done: true,
    })?;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.store.settings.root_dir = clean.to_string();
        inner.store.settings.first_run_done = true;
        save_store(&inner.store);
        push_log(&mut inner, format!("[setup] Workspace initialized at {clean}"), "ok");
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn create_site(domain: String, php_version: String, preset: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let valid_domain = validate_domain(&domain)?;
    let slug = valid_domain.split('.').next().unwrap_or("site").to_string();
    let (root, http_port, php_port, hosts_sync) = {
        let inner = state.inner.lock().unwrap();
        if inner.store.sites.iter().any(|s| s.domain == valid_domain) {
            return Err(format!("Domain '{valid_domain}' already exists."));
        }
        let s = &inner.store.settings;
        (PathBuf::from(&s.root_dir), s.http_port, s.php_port, s.hosts_sync)
    };
    let site_root = root.join("www").join(&slug);
    fs::create_dir_all(&site_root).map_err(|e| e.to_string())?;
    let index_file = site_root.join("index.php");
    if !index_file.exists() {
        let _ = fs::write(
            &index_file,
            format!("<?php\necho '<h1>Welcome to {valid_domain}</h1><p>Served by Netfie Web Panel (PHP ' . PHP_VERSION . ')</p>';\n"),
        );
    }

    let site_root_str = site_root.to_string_lossy().to_string();
    let use_php = if php_version.eq_ignore_ascii_case("static") {
        None
    } else {
        Some(php_port_for_version(&root, php_port, &php_version))
    };
    let _ = web::write_vhost(&root, &valid_domain, &site_root_str, http_port, use_php, &preset)?;

    let all_domains: Vec<String> = {
        let mut inner = state.inner.lock().unwrap();
        let id = inner.store.next_id;
        inner.store.next_id += 1;
        inner.store.sites.insert(
            0,
            SiteInfo {
                id,
                domain: valid_domain.clone(),
                root_path: site_root_str,
                php_version,
                preset,
                ssl: false,
                status: "active".into(),
            },
        );
        save_store(&inner.store);
        push_activity(&mut inner, format!("Created vhost {valid_domain}"), "#6344f5");
        push_log(&mut inner, format!("[vhost] Created {valid_domain} + Nginx config"), "ok");
        inner.store.sites.iter().map(|s| s.domain.clone()).filter(|d| d != "localhost").collect()
    };

    if hosts_sync && !all_domains.is_empty() {
        if let Err(e) = web::sync_hosts_file(&root, &all_domains) {
            let mut inner = state.inner.lock().unwrap();
            push_log(&mut inner, format!("[hosts] {e}"), "warn");
        }
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn delete_site(id: u64, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let (root, domain) = {
        let mut inner = state.inner.lock().unwrap();
        let idx = inner.store.sites.iter().position(|s| s.id == id).ok_or("Site not found.")?;
        let removed = inner.store.sites.remove(idx);
        save_store(&inner.store);
        push_activity(&mut inner, format!("Removed vhost {}", removed.domain), "#e53935");
        push_log(&mut inner, format!("[vhost] Removed {}", removed.domain), "warn");
        (PathBuf::from(&inner.store.settings.root_dir), removed.domain)
    };
    web::remove_vhost(&root, &domain);
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn sync_hosts(state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let (root, domains) = {
        let inner = state.inner.lock().unwrap();
        let d = inner
            .store
            .sites
            .iter()
            .map(|s| s.domain.clone())
            .filter(|d| d != "localhost")
            .collect::<Vec<_>>();
        (PathBuf::from(&inner.store.settings.root_dir), d)
    };
    let msg = web::sync_hosts_file(&root, &domains)?;
    push_log(&mut state.inner.lock().unwrap(), format!("[hosts] {msg}"), "ok");
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn create_database(name: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let valid = validate_identifier(&name, "Database name")?;
    let (root, db_port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    if database::mariadbd_exe(&root).exists() {
        database::run_sql_cli(&root, db_port, &format!("CREATE DATABASE IF NOT EXISTS `{valid}`;"))?;
    }
    {
        let mut inner = state.inner.lock().unwrap();
        if !inner.store.databases.iter().any(|d| d.name == valid) {
            inner.store.databases.insert(
                0,
                DatabaseInfo {
                    name: valid.clone(),
                    tables: 0,
                    size: "0.0 MB".into(),
                    user: format!("{valid}_user@127.0.0.1"),
                },
            );
            save_store(&inner.store);
        }
        push_log(&mut inner, format!("[db] Created database '{valid}'"), "ok");
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn drop_database(name: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let valid = validate_identifier(&name, "Database name")?;
    let (root, db_port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    if database::mariadbd_exe(&root).exists() {
        database::run_sql_cli(&root, db_port, &format!("DROP DATABASE IF EXISTS `{valid}`;"))?;
    }
    {
        let mut inner = state.inner.lock().unwrap();
        inner.store.databases.retain(|d| d.name != valid);
        save_store(&inner.store);
        push_log(&mut inner, format!("[db] Dropped database '{valid}'"), "warn");
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn run_sql(sql: String, state: State<'_, AppState>) -> Result<String, String> {
    let (root, db_port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    database::run_sql_cli(&root, db_port, &sql)
}

#[tauri::command]
fn export_database(name: String, state: State<'_, AppState>) -> Result<String, String> {
    let valid = validate_identifier(&name, "Database name")?;
    let (root, db_port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    let dest = root.join("backups").join(format!("{valid}-{}.sql", core::unix_secs()));
    database::export_db_sql(&root, db_port, &valid, &dest)?;
    Ok(dest.to_string_lossy().to_string())
}

// Real filesystem manager commands
#[tauri::command]
fn fs_list(rel_dir: String, state: State<'_, AppState>) -> Result<Vec<FsEntry>, String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::list_dir(&www, &rel_dir)
}

#[tauri::command]
fn fs_read(rel_path: String, state: State<'_, AppState>) -> Result<String, String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::read_file(&www, &rel_path)
}

#[tauri::command]
fn fs_write(rel_path: String, content: String, state: State<'_, AppState>) -> Result<(), String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::write_file(&www, &rel_path, &content)?;
    push_log(&mut state.inner.lock().unwrap(), format!("[files] Saved {rel_path}"), "ok");
    Ok(())
}

#[tauri::command]
fn fs_mkdir(rel_path: String, state: State<'_, AppState>) -> Result<(), String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::create_folder(&www, &rel_path)
}

#[tauri::command]
fn fs_rename(old_rel: String, new_name: String, state: State<'_, AppState>) -> Result<(), String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::rename_entry(&www, &old_rel, &new_name)
}

#[tauri::command]
fn fs_delete(rel_path: String, state: State<'_, AppState>) -> Result<(), String> {
    let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
    files::delete_entry(&www, &rel_path)
}

#[tauri::command]
fn create_backup(rel_dir: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    let label = if rel_dir.trim().is_empty() { "www".into() } else { rel_dir.replace(['/', '\\'], "_") };
    let zip_path = root.join("backups").join(format!("{label}-{}.zip", core::unix_secs()));
    files::zip_directory(&root.join("www"), &rel_dir, &zip_path)?;
    let size_kb = fs::metadata(&zip_path).map(|m| m.len() / 1024).unwrap_or(0);
    let sha = system::sha256_file(&zip_path).unwrap_or_default();
    {
        let mut inner = state.inner.lock().unwrap();
        let id = inner.store.next_id;
        inner.store.next_id += 1;
        inner.store.backups.insert(
            0,
            BackupInfo {
                id,
                label,
                path: zip_path.to_string_lossy().to_string(),
                size_kb,
                sha256: sha,
                created_at: now_label(),
            },
        );
        save_store(&inner.store);
        push_log(&mut inner, format!("[backup] Created {} ({} KB)", zip_path.display(), size_kb), "ok");
    }
    Ok(build_snapshot(&state))
}

// Real PHP INI commands
#[tauri::command]
fn toggle_php_extension(name: String, enabled: bool, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let (root, ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    php::toggle_extension_in_ini(&root, &ver, &name, enabled)?;
    push_log(&mut state.inner.lock().unwrap(), format!("[php] php_{name}.dll -> {}", if enabled { "enabled" } else { "disabled" }), "ok");
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn set_php_directive(key: String, value: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let (root, ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    php::set_directive(&root, &ver, &key, &value)?;
    push_log(&mut state.inner.lock().unwrap(), format!("[php] {key} = {value}"), "ok");
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn read_php_ini(state: State<'_, AppState>) -> Result<String, String> {
    let (root, ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    php::read_raw_ini(&root, &ver)
}

#[tauri::command]
fn save_php_ini(content: String, state: State<'_, AppState>) -> Result<(), String> {
    let (root, ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    php::save_raw_ini(&root, &ver, &content)
}

// Cron commands (real execution!)
#[tauri::command]
fn add_cron(schedule: String, command: String, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    if command.trim().is_empty() {
        return Err("Cron command cannot be empty.".into());
    }
    let mut inner = state.inner.lock().unwrap();
    let id = inner.store.next_id;
    inner.store.next_id += 1;
    inner.store.cron_jobs.push(CronJob {
        id,
        schedule: schedule.trim().to_string(),
        command: command.trim().to_string(),
        last_run: "Never".into(),
        last_status: "—".into(),
        enabled: true,
    });
    save_store(&inner.store);
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn run_cron(id: u64, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let (cmd, root, php_ver) = {
        let inner = state.inner.lock().unwrap();
        let job = inner.store.cron_jobs.iter().find(|j| j.id == id).ok_or("Cron job not found.")?;
        (
            job.command.clone(),
            PathBuf::from(&inner.store.settings.root_dir),
            inner.store.settings.global_php.clone(),
        )
    };
    let path_env = format!(
        "{};{};{}",
        root.join("bin").join("php").join(&php_ver).display(),
        root.join("bin").join("mariadb").join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = Command::new("cmd")
        .args(["/C", &cmd])
        .current_dir(root.join("www"))
        .env("PATH", path_env)
        .output()
        .map_err(|e| format!("Failed to run cron command: {e}"))?;
    let status = if out.status.success() { "exit 0" } else { "failed" };
    {
        let mut inner = state.inner.lock().unwrap();
        if let Some(j) = inner.store.cron_jobs.iter_mut().find(|j| j.id == id) {
            j.last_run = now_label();
            j.last_status = status.into();
        }
        save_store(&inner.store);
        push_log(&mut inner, format!("[cron] '{cmd}' -> {status}"), if out.status.success() { "ok" } else { "err" });
    }
    Ok(build_snapshot(&state))
}

// System & XAMPP-style helper commands
#[tauri::command]
fn open_explorer(target: String, state: State<'_, AppState>) -> Result<(), String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    let path = match target.as_str() {
        "root" => root,
        "www" => root.join("www"),
        "backups" => root.join("backups"),
        "logs" => root.join("logs"),
        "conf" => root.join("conf"),
        other => PathBuf::from(other),
    };
    system::open_in_explorer(&path)
}

#[tauri::command]
fn open_service_config(id: String, state: State<'_, AppState>) -> Result<(), String> {
    let (root, php_ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    let path = match id.as_str() {
        "web" => {
            let _ = web::ensure_nginx_main_conf(&root, 80, 443);
            web::nginx_conf_path(&root)
        }
        "db" => {
            let _ = database::ensure_my_ini(&root, 3306);
            database::my_ini_path(&root)
        }
        "php" => php::php_ini_path(&root, &php_ver),
        _ => return Err("No config file for this service.".into()),
    };
    system::open_config_file(&path)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    system::open_url(&url)
}

#[tauri::command]
fn open_shell(state: State<'_, AppState>) -> Result<(), String> {
    let (root, php_ver) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.global_php.clone())
    };
    system::open_shell_with_stack(&root, &php_ver)
}

#[tauri::command]
fn update_settings(start_with_windows: bool, hosts_sync: bool, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    system::set_autostart(start_with_windows)?;
    {
        let mut inner = state.inner.lock().unwrap();
        inner.store.settings.start_with_windows = start_with_windows;
        inner.store.settings.hosts_sync = hosts_sync;
        save_store(&inner.store);
    }
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn set_runtime(web_server: Option<String>, global_php: Option<String>, db_engine: Option<String>, state: State<'_, AppState>) -> AppSnapshot {
    {
        let mut inner = state.inner.lock().unwrap();
        if let Some(ws) = web_server {
            inner.store.settings.web_server = ws;
        }
        if let Some(php_v) = global_php {
            inner.store.settings.global_php = php_v;
        }
        if let Some(db) = db_engine {
            inner.store.settings.db_engine = db;
        }
        save_store(&inner.store);
    }
    build_snapshot(&state)
}

#[tauri::command]
fn install_runtime(id: String, url: String, sha256: Option<String>, state: State<'_, AppState>) -> Result<AppSnapshot, String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    let dest = match id.as_str() {
        "nginx" => root.join("bin").join("nginx"),
        "mariadb" => root.join("bin").join("mariadb"),
        other if other.starts_with("php-") => root.join("bin").join("php").join(other.trim_start_matches("php-")),
        _ => return Err("Unknown runtime ID.".into()),
    };
    let msg = system::download_and_extract_zip(&url, &dest, sha256.as_deref())?;
    push_log(&mut state.inner.lock().unwrap(), format!("[runtime] {msg}"), "ok");
    Ok(build_snapshot(&state))
}

#[tauri::command]
fn read_log_tail(source: String, state: State<'_, AppState>) -> Vec<String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    let path = match source.as_str() {
        "nginx-error" => root.join("logs").join("nginx").join("error.log"),
        "nginx-access" => root.join("logs").join("nginx").join("access.log"),
        "php-error" => root.join("logs").join("php").join("error.log"),
        "mariadb-error" => root.join("logs").join("mariadb").join("error.log"),
        _ => return Vec::new(),
    };
    system::tail_log_file(&path, 200)
}

#[tauri::command]
fn scan_ports(state: State<'_, AppState>) -> AppSnapshot {
    let snap = build_snapshot(&state);
    let busy: Vec<String> = snap
        .ports
        .iter()
        .filter(|p| p.in_use)
        .map(|p| {
            format!(
                ":{} ({} PID {})",
                p.port,
                p.process_name.clone().unwrap_or_else(|| "unknown".into()),
                p.pid.map(|v| v.to_string()).unwrap_or_else(|| "?".into())
            )
        })
        .collect();
    let msg = if busy.is_empty() {
        "Port scan: all standard ports are free.".into()
    } else {
        format!("Ports in use: {}", busy.join(", "))
    };
    push_log(&mut state.inner.lock().unwrap(), format!("[ports] {msg}"), if busy.is_empty() { "ok" } else { "warn" });
    build_snapshot(&state)
}

#[tauri::command]
fn clear_emails(state: State<'_, AppState>) -> AppSnapshot {
    state.inbox.lock().unwrap().clear();
    push_log(&mut state.inner.lock().unwrap(), "[mail] Inbox cleared", "ok");
    build_snapshot(&state)
}

#[tauri::command]
fn test_nginx(state: State<'_, AppState>) -> Result<String, String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    web::test_nginx_config(&root)
}

fn php_port_for_version(root: &Path, base_port: u16, version: &str) -> u16 {
    let versions = php::list_installed_versions(root);
    if let Some(idx) = versions.iter().position(|v| v == version) {
        base_port + idx as u16
    } else {
        base_port
    }
}

#[tauri::command]
fn get_runtime_manifest() -> Vec<runtime::RuntimeManifestEntry> {
    runtime::builtin_manifest()
}

#[tauri::command]
fn get_tls_status(state: State<'_, AppState>) -> tls::TlsStatus {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    tls::get_tls_status(&root)
}

#[tauri::command]
fn trust_root_ca(state: State<'_, AppState>) -> Result<String, String> {
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    tls::trust_root_ca(&root)
}

#[tauri::command]
fn untrust_root_ca() -> Result<String, String> {
    tls::untrust_root_ca()
}

#[tauri::command]
fn issue_site_cert(domain: String, state: State<'_, AppState>) -> Result<String, String> {
    let valid = validate_domain(&domain)?;
    let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
    tls::generate_site_cert(&root, &valid)
}

#[tauri::command]
fn db_list_tables(db_name: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let valid = validate_identifier(&db_name, "Database name")?;
    let (root, port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    database::list_tables(&root, port, &valid)
}

#[tauri::command]
fn db_describe_table(db_name: String, table: String, state: State<'_, AppState>) -> Result<String, String> {
    let valid_db = validate_identifier(&db_name, "Database name")?;
    let valid_tbl = validate_identifier(&table, "Table name")?;
    let (root, port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    database::describe_table(&root, port, &valid_db, &valid_tbl)
}

#[tauri::command]
fn import_database(name: String, sql_path: String, state: State<'_, AppState>) -> Result<String, String> {
    let valid = validate_identifier(&name, "Database name")?;
    let (root, port) = {
        let inner = state.inner.lock().unwrap();
        (PathBuf::from(&inner.store.settings.root_dir), inner.store.settings.db_port)
    };
    database::import_db_sql(&root, port, &valid, Path::new(&sql_path))
}

#[tauri::command]
fn restore_backup(id: u64, state: State<'_, AppState>) -> Result<String, String> {
    let (root, backup) = {
        let inner = state.inner.lock().unwrap();
        let b = inner
            .store
            .backups
            .iter()
            .find(|b| b.id == id)
            .cloned()
            .ok_or("Backup not found.")?;
        (PathBuf::from(&inner.store.settings.root_dir), b)
    };
    let zip_path = PathBuf::from(&backup.path);
    let actual_sha = system::sha256_file(&zip_path)?;
    if !backup.sha256.is_empty() && !actual_sha.eq_ignore_ascii_case(&backup.sha256) {
        return Err("Backup checksum verification failed (SHA-256 mismatch). Restore aborted.".into());
    }
    // Safety snapshot before overwriting www
    let safety = root.join("backups").join(format!("pre-restore-{}.zip", core::unix_secs()));
    let _ = files::zip_directory(&root.join("www"), "", &safety);
    files::unzip_to_directory(&zip_path, &root.join("www"))?;
    push_log(
        &mut state.inner.lock().unwrap(),
        format!("[backup] Restored {} (safety snapshot saved)", backup.label),
        "ok",
    );
    Ok(format!("Restored {} (SHA-256 verified)", backup.label))
}

#[tauri::command]
fn run_cli(cmd: String, state: State<'_, AppState>) -> String {
    let trimmed = cmd.trim();
    let reply = match trimmed {
        "help" => "Commands: status, php -v, nginx -t, hosts, ls, clear".into(),
        "status" => {
            let snap = build_snapshot(&state);
            snap.services
                .iter()
                .map(|s| format!("{}:{:?}", s.name, s.state))
                .collect::<Vec<_>>()
                .join(" | ")
        }
        "nginx -t" => {
            let root = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir);
            web::test_nginx_config(&root).unwrap_or_else(|e| e)
        }
        "php -v" => {
            let inner = state.inner.lock().unwrap();
            let exe = PathBuf::from(&inner.store.settings.root_dir)
                .join("bin")
                .join("php")
                .join(&inner.store.settings.global_php)
                .join("php.exe");
            if exe.exists() {
                Command::new(exe)
                    .arg("-v")
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("PHP").to_string())
                    .unwrap_or_else(|e| e.to_string())
            } else {
                format!("PHP {} not installed yet in C:\\Netfie\\bin\\php\\", inner.store.settings.global_php)
            }
        }
        "ls" => {
            let www = PathBuf::from(&state.inner.lock().unwrap().store.settings.root_dir).join("www");
            files::list_dir(&www, "")
                .map(|list| list.into_iter().map(|e| e.name).collect::<Vec<_>>().join("  "))
                .unwrap_or_default()
        }
        "clear" => {
            state.inner.lock().unwrap().logs.clear();
            return "__CLEAR__".into();
        }
        other => format!("Unknown command '{other}'. Use 'Open Shell' for full PowerShell."),
    };
    let mut inner = state.inner.lock().unwrap();
    push_log(&mut inner, format!("$ {trimmed}"), "warn");
    push_log(&mut inner, &reply, "ok");
    reply
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app_state = AppState::new();
    // Auto-start built-in SMTP Mail Catcher on launch (no external binary needed)
    let _ = start_service_inner("mail", &app_state);

    tauri::Builder::default()
        .manage(app_state)
        .setup(|app| {
            // System Tray Icon (XAMPP style)
            let open_i = MenuItem::with_id(app, "open", "Open Netfie Dashboard", true, None::<&str>)?;
            let start_i = MenuItem::with_id(app, "start_all", "Start All Services", true, None::<&str>)?;
            let stop_i = MenuItem::with_id(app, "stop_all", "Stop All Services", true, None::<&str>)?;
            let www_i = MenuItem::with_id(app, "open_www", "Open www Folder", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Quit Netfie", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &start_i, &stop_i, &www_i, &quit_i])?;

            if let Some(icon) = app.default_window_icon() {
                let _ = TrayIconBuilder::new()
                    .icon(icon.clone())
                    .menu(&menu)
                    .tooltip("Netfie Web Panel")
                    .on_menu_event(|app, event| match event.id.as_ref() {
                        "open" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "start_all" => {
                            let st = app.state::<AppState>();
                            for id in ["db", "php", "web", "mail"] {
                                let _ = start_service_inner(id, &st);
                            }
                        }
                        "stop_all" => {
                            let st = app.state::<AppState>();
                            st.shutdown_all();
                        }
                        "open_www" => {
                            let st = app.state::<AppState>();
                            let root = PathBuf::from(&st.inner.lock().unwrap().store.settings.root_dir);
                            let _ = system::open_in_explorer(&root.join("www"));
                        }
                        "quit" => {
                            let st = app.state::<AppState>();
                            st.shutdown_all();
                            app.exit(0);
                        }
                        _ => {}
                    })
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                            if let Some(w) = tray.app_handle().get_webview_window("main") {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                    })
                    .build(app);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            toggle_service,
            restart_service,
            set_all_services,
            complete_first_run,
            create_site,
            delete_site,
            sync_hosts,
            create_database,
            drop_database,
            run_sql,
            export_database,
            fs_list,
            fs_read,
            fs_write,
            fs_mkdir,
            fs_rename,
            fs_delete,
            create_backup,
            toggle_php_extension,
            set_php_directive,
            read_php_ini,
            save_php_ini,
            add_cron,
            run_cron,
            open_explorer,
            open_service_config,
            open_url,
            open_shell,
            update_settings,
            set_runtime,
            install_runtime,
            read_log_tail,
            scan_ports,
            clear_emails,
            test_nginx,
            get_runtime_manifest,
            get_tls_status,
            trust_root_ca,
            untrust_root_ca,
            issue_site_cert,
            db_list_tables,
            db_describe_table,
            import_database,
            restore_backup,
            run_cli
        ])
        .run(tauri::generate_context!())
        .expect("error while running Netfie Web Panel");
}
