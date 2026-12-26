# Netfie Web Panel: Design Document

| Field | Value |
|---|---|
| Product | Netfie Web Panel (`netfie-web-panel`) |
| Platform | Windows 10 22H2 and Windows 11, x64 |
| Language | Rust (core and backend), TypeScript (UI) |
| Status | Draft 1.0, 26 December 2026 |
| UI reference | `cpanel.html` ("LightPanel" mockup) |

---

## 1. Overview

Netfie Web Panel is a native Windows desktop app that installs, runs and manages a local web stack (web server, PHP, database, mail catcher) from one cPanel-style dashboard.

### 1.1 Assumption
This design targets a **local development server on one PC**, as the mockup does. It is not a public multi-tenant hosting panel. That would need user accounts, quotas, public DNS, mail delivery and a much larger security model (see §17).

### 1.2 Target users
- PHP, Laravel and WordPress developers
- Students and freelancers
- Small teams that need repeatable local environments

### 1.3 Goals
1. One-click start and stop of the whole stack.
2. Create a local site with a domain and HTTPS in under 10 seconds.
3. Switch PHP version per site.
4. Manage databases and files without extra tools.
5. Never silently damage user data or Windows settings.

### 1.4 Non-goals for v1
Public hosting, reseller accounts, real email delivery, Docker orchestration, macOS and Linux.

### 1.5 Performance targets (to be measured, not yet verified)
| Metric | Target |
|---|---|
| Installer size, without runtimes | under 20 MB |
| UI cold start | under 1.5 s |
| Agent idle RAM | under 20 MB |
| UI RAM including WebView2 | under 200 MB |
| Idle CPU | under 1% |

---

## 2. Technology Stack

| Layer | Choice | Reason |
|---|---|---|
| Desktop shell | Tauri 2 (WebView2) | Reuses the HTML/CSS design, small binary |
| UI | Svelte + TypeScript + Vite | Light runtime, simple state |
| Async runtime | tokio | Processes, pipes, timers, networking |
| Serialization | serde, serde_json, toml | IPC and config |
| App database | SQLite via rusqlite | Single file, no server |
| Windows APIs | `windows` and `windows-service` crates | Services, Job Objects, ACLs, DPAPI |
| Certificates | rcgen | Local CA and site certificates |
| MySQL client | sqlx | Async queries |
| Templates | minijinja | vhost, php.ini, my.ini generation |
| Terminal | portable-pty (ConPTY) + xterm.js | Real interactive shell |
| Editor | CodeMirror 6 | Syntax highlighting |
| File watching | notify | Live file list and config reload |
| Metrics | sysinfo | CPU, RAM, disk |
| Logging | tracing, tracing-appender | Structured, rotating logs |
| Errors | thiserror, anyhow | Typed library errors |
| Installer | Tauri bundler (NSIS) | Registers the agent service |

Alternatives considered: **Slint** and **egui** avoid WebView2 and use less RAM, but the mockup would have to be rebuilt.

---

## 3. Architecture

```mermaid
flowchart LR
    UI["netfie-ui (Tauri)<br/>normal user"] -- named pipe --> AG["netfie-agent<br/>Windows service"]
    AG --> WEB["Nginx / Apache"]
    AG --> PHP["php-cgi pools"]
    AG --> DB["MariaDB / MySQL"]
    AG --> MAIL["Mail catcher"]
    AG --> CRON["Scheduler"]
    AG --> SYS["hosts file, certificates"]
    AG --> STORE["SQLite + config files"]
```

### 3.1 Processes
- **netfie-ui**: the window and tray icon. Runs without administrator rights. Holds no authority of its own.
- **netfie-agent**: Windows service that owns state, child processes, scheduling and privileged changes. Sites and cron jobs keep working when the window is closed.

### 3.2 Least privilege
The agent performs privileged work, but child processes (web server, PHP, database, cron commands, terminal) **must not run as SYSTEM**. The agent starts them under a restricted service account or the signed-in user's token. Otherwise any PHP script bug becomes full control of the PC.

### 3.3 Cargo workspace
```
netfie-web-panel/
├── Cargo.toml
├── crates/
│   ├── netfie-core/       # models, config, validation
│   ├── netfie-ipc/        # request, response and event types
│   ├── netfie-agent/      # service entry point
│   ├── netfie-process/    # supervisor, Job Objects, ports
│   ├── netfie-web/        # vhost generation
│   ├── netfie-php/        # versions, ini, extensions
│   ├── netfie-db/         # database management
│   ├── netfie-tls/        # local CA
│   ├── netfie-hosts/      # hosts file editing
│   ├── netfie-files/      # sandboxed file operations
│   ├── netfie-mail/       # SMTP sink
│   ├── netfie-scheduler/  # cron
│   ├── netfie-backup/     # snapshots, restore
│   └── netfie-runtime/    # download, verify, install
├── app/
│   ├── src-tauri/         # Tauri commands (thin IPC proxy)
│   └── src/               # Svelte UI
├── templates/             # nginx, apache, php.ini, my.ini
└── installer/
```

### 3.4 Disk layout
```
C:\Netfie\
├── bin\        nginx\  apache\  php\8.5\  mariadb\
├── conf\       generated configs (do not edit), custom\ for overrides
├── data\       database files, netfie.db
├── logs\
├── ssl\
├── backups\
└── www\        default project root
```
`bin` and `conf` are writable only by the agent and administrators. `www` is writable by the user.

---

## 4. UI / UX Design

### 4.1 Window shell
```
┌──────────────────────────────────────────────────────────────┐
│ Title bar 42px: logo, version, search (Ctrl+K), actions      │
├──────────┬───────────────────────────────────┬───────────────┤
│ Sidebar  │ Workspace (scrolls)               │ Right rail    │
│ 210px    │                                   │ 276px         │
├──────────┴───────────────────────────────────┴───────────────┤
│ Status bar 26px: engine, IP, PHP, uptime, path               │
└──────────────────────────────────────────────────────────────┘
```
Below 1100px wide, the right rail becomes a drawer. Below 850px, the sidebar shows icons only. Minimum window: 800 × 600.

### 4.2 Design tokens (taken from the mockup)
| Token | Value |
|---|---|
| `--bg-app` | `#f6f7fb` |
| `--bg-panel` | `#ffffff` |
| `--bg-muted` | `#f1f3f9` |
| `--border` / strong | `#e6e8f0` / `#d5d9e6` |
| `--text-primary` | `#141621` |
| `--text-secondary` | `#5c6278` |
| `--text-muted` | `#8b91a7` |
| `--purple` | `#6344f5` |
| `--purple-grad` | `linear-gradient(135deg,#6d4eff,#5535e8)` |
| `--orange` | `#ff7e3e` |
| `--teal` | `#10acc2` |
| `--yellow` | `#eab308` |
| `--green` | `#12a150` |
| `--red` | `#e53935` |

- Fonts: Segoe UI for text, Cascadia Code or Consolas for code. Base size 13px.
- Radius: 8px controls, 11px cards, 14px banner.
- Accessibility: muted gray on white is low contrast for small text, so use it only for decoration and use `--text-secondary` for information. Never show status by color alone.
- Dark theme: planned for v1.1 through the same tokens.

### 4.3 Navigation
| Group | Item | Badge |
|---|---|---|
| Server | Dashboard | |
| Server | Domains & VHosts | site count |
| Server | Databases & SQL | |
| Server | File Manager | |
| Panel suite | MultiPHP & INI | |
| Panel suite | SSL & Security | |
| Panel suite | Mail Catcher | unread count |
| Panel suite | Cron & Backups | |
| Panel suite | Logs & Terminal | |
| Panel suite | Settings | |

The mockup labels one item "Mail Catcher & FTP". FTP is left out of v1 because local files are directly accessible.

The sidebar footer has **Start All / Stop All**, the active service count and total RAM.

### 4.4 Dashboard
1. **Banner**: stack status, address, boot time, PHP version, CA trust state, root path, buttons for SQL Studio and Open Root.
2. **Core services**: one card each for web, database, PHP and mail, with toggle, port, PID, RAM, Restart and Logs.
3. **Telemetry**: request rate, average latency, CPU, stack RAM, disk I/O, free disk. Sample every 2 s and pause when the window is hidden. Request data comes from tailing a JSON access log.
4. **Quick access**: Domains, SQL Studio, File Manager, MultiPHP, SSL, Mail, Cron, Backups, Terminal.
5. **Active sites**: list with open, folder and settings actions.
6. **Right rail**: web server, global PHP, DB engine, bound ports, live events.

### 4.5 Service states
`Stopped → Starting → Running → Stopping → Stopped`, plus `Failed` and `Degraded`.
Toggles are disabled while a change is in progress. A failed card shows the reason and a fix, for example "Port 80 is used by process X (PID 4)".

### 4.6 UX rules
- Every destructive action names what will be lost and asks for confirmation.
- Database drop requires typing the database name.
- Long tasks show progress and can be cancelled where safe.
- `Ctrl+K` command palette, `Ctrl+Enter` run query, `Ctrl+S` save file.
- Closing the window minimizes to tray. A first-time notice explains this.

### 4.7 First run
1. Choose install folder.
2. Choose web server, PHP version and database.
3. Download and verify runtimes.
4. Explain and ask permission to install the local CA.
5. Scan ports and resolve conflicts.
6. Create a sample site and open it.

---

## 5. Module Specifications

### 5.1 Service supervisor
- Put each service's processes in a Windows **Job Object** so no orphans remain.
- Start order: database, PHP pools, web server, mail.
- Health checks: TCP connect, then a protocol check (HTTP status, DB ping).
- Restart with backoff (1, 2, 4, 8 s). Mark `Failed` after 5 tries in 2 minutes.
- Stop gracefully first (`nginx -s quit`, DB shutdown command), force after a timeout.

### 5.2 Domains and virtual hosts
- Fields: domain, document root, PHP version, HTTPS, web server, rewrite preset (plain, Laravel, WordPress).
- Default suffix is `.test`. Avoid `.local` (used by mDNS). `.dev` works only over HTTPS in browsers.
- Apply pipeline: validate → render config to temp file → `nginx -t` → atomic swap → update hosts → reload. Roll back on any failure.
- Hosts entries live between `# BEGIN NETFIE` and `# END NETFIE`. Never touch other lines. Back up before writing.
- The hosts file does not support wildcards. Wildcard subdomains need a local DNS resolver (v2).

### 5.3 PHP manager
- **PHP-FPM is not available on Windows.** The mockup's "PHP-FPM" becomes a pool of `php-cgi.exe` FastCGI processes, supervised by Netfie, on ports 9000 and up, balanced by an Nginx upstream.
- Use Non Thread Safe builds for FastCGI. Apache connects through FastCGI too.
- As of December 2026, offer 8.6, 8.5, 8.4 and 8.3. PHP 8.2 reaches end of life on 31 December 2026. Versions 8.1 and 7.4 are already unsupported: allow them only as opt-in "legacy" installs with a warning.
- Ship security updates through the runtime manifest.
- Extension toggles and ini directives are edited per version. Validate values, then restart only that pool.
- Show an extension only if a matching DLL exists for that version.

### 5.4 Database studio
- MariaDB by default, MySQL optional. Each engine has its own data folder.
- Bind to `127.0.0.1`. Generate a random root password and store it encrypted with DPAPI.
- Create a separate user per database.
- Features: list, create, drop, table browser, SQL runner, import and export `.sql` / `.sql.gz`.
- Paginate results (500 rows), allow query cancel, warn on `DROP`, `TRUNCATE`, and `DELETE` or `UPDATE` without `WHERE`.
- Stream large imports; do not load whole files into memory.

### 5.5 File manager
- Limited to registered project roots.
- Resolve every path and reject anything that escapes a root, including `..`, junctions and symlinks.
- Browse, create, rename, delete to Recycle Bin, zip, unzip, edit.
- Block zip entries that extract outside the target folder.
- Detect external changes before saving. Editor limit 5 MB.
- Operations run as the user, never as SYSTEM.

### 5.6 SSL and security
- Generate a per-machine root CA with rcgen. Never ship a shared CA.
- Restrict the CA with name constraints to local suffixes. Protect its private key with DPAPI and ACLs.
- Site certificates last 825 days or less and renew automatically.
- Uninstall removes the CA from the Windows store.
- Port scanner checks 80, 443, 3306, 9000+, 1025 and shows the owning process (IIS and others). It never kills a process without consent.
- LAN sharing is off by default. Turning it on binds only the chosen site and shows a firewall warning. Database and mail stay local.

### 5.7 Mail catcher
- Built-in SMTP sink on `127.0.0.1:1025`. It never relays mail.
- Store messages in SQLite, keep the latest 500.
- Render HTML in a sandboxed frame with scripts and remote content blocked.

### 5.8 Cron and backups
- Scheduler runs in the agent. Five-field cron expressions, local time.
- Per job: working folder, PHP version, timeout, overlap policy, output log, Run Now.
- Snapshot = project files + `mariadb-dump --single-transaction` + manifest with checksums, in a zip. That option gives a consistent dump for InnoDB tables only.
- Restore takes a safety snapshot first, verifies checksums, then restores.
- Default retention: 7 daily, 4 weekly.

### 5.9 Logs and terminal
- Tail web, PHP, database and agent logs with search, level filter and pause.
- Terminal uses ConPTY with the selected PHP and tools added to `PATH`. It runs as the user.
- Rotate at 10 MB, keep 5 files.

### 5.10 Settings
Start with Windows, start minimized, hosts sync, document root, default PHP and web server, ports, theme, update channel.

Optional in v1.1: Redis. It has no official native Windows build, so a compatible server must be chosen and its license checked.

---

## 6. IPC Design

Transport: named pipe `\\.\pipe\netfie-agent`, length-prefixed JSON. The pipe ACL allows only the installing user and administrators, and rejects remote clients.

```rust
#[derive(Serialize, Deserialize)]
#[serde(tag = "cmd", content = "args", rename_all = "snake_case")]
pub enum Request {
    ServiceList,
    ServiceStart { id: ServiceId },
    ServiceStop { id: ServiceId },
    SiteCreate(NewSite),
    SiteDelete { id: SiteId, delete_files: bool },
    PhpSetExtension { version: PhpVersion, name: String, enabled: bool },
    DbCreate { name: DbName },
    BackupCreate { site: SiteId },
}

#[derive(Serialize, Deserialize)]
pub enum Event {
    ServiceChanged { id: ServiceId, state: ServiceState },
    Telemetry(Sample),
    Log(LogLine),
    Task { id: TaskId, percent: u8 },
}
```

Rules: typed commands only (no "run any command as admin"), validate in the agent, include a protocol version, return a stable error code and a readable message.

---

## 7. Data Model (SQLite)

```sql
CREATE TABLE sites (
  id INTEGER PRIMARY KEY,
  domain TEXT NOT NULL UNIQUE,
  root_path TEXT NOT NULL,
  php_version TEXT,
  web_server TEXT NOT NULL,
  ssl INTEGER NOT NULL DEFAULT 1,
  status TEXT NOT NULL DEFAULT 'active',
  created_at TEXT NOT NULL
);
CREATE TABLE db_accounts (
  id INTEGER PRIMARY KEY, db_name TEXT UNIQUE, username TEXT, secret BLOB
);
CREATE TABLE cron_jobs (
  id INTEGER PRIMARY KEY, site_id INTEGER REFERENCES sites(id) ON DELETE CASCADE,
  expression TEXT, command TEXT, enabled INTEGER, last_run TEXT, last_status INTEGER
);
CREATE TABLE backups (
  id INTEGER PRIMARY KEY, site_id INTEGER, path TEXT, size INTEGER,
  sha256 TEXT, created_at TEXT
);
CREATE TABLE mails (
  id INTEGER PRIMARY KEY, sender TEXT, recipients TEXT, subject TEXT,
  raw BLOB, received_at TEXT, is_read INTEGER DEFAULT 0
);
CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT);
```
Use numbered migrations and back up `netfie.db` before upgrading.

---

## 8. Security Summary

| Threat | Protection |
|---|---|
| Another program drives the agent | Pipe ACL, typed commands, validation |
| Privilege escalation through PHP or cron | Children run without admin rights |
| Service binary replaced | Admin-only ACL on program and `bin` folders, quoted service path |
| Config injection via domain or path | Strict allow-lists, escaped templates |
| Malicious runtime download | HTTPS, signed manifest, SHA-256 check |
| Stolen CA key | Per-machine key, name constraints, DPAPI |
| Script injection in UI (mail, logs) | Strict CSP, escaping, sandboxed frames |
| Web pages reaching local services | No local HTTP admin API |
| Secrets in logs | Redaction |

Release binaries and the installer must be code-signed.

---

## 9. Error Handling and Recovery
- Error format: code, plain message, cause, suggested fix.
- All config writes are atomic and keep the last good copy.
- On agent start, reconcile saved state with running processes.
- "Repair" action regenerates configs, hosts block and certificates.
- A diagnostic bundle exports logs with secrets removed.

---

## 10. Testing
| Level | Scope |
|---|---|
| Unit | Validation, templates, hosts editing, path safety, cron parsing |
| Integration | Start services, create site, request over HTTPS |
| UI | Component tests and WebDriver smoke tests |
| Security | Path traversal, IPC fuzzing, permission checks |
| System | Clean Windows 10 and 11 VMs, port conflicts, antivirus, paths with spaces and non-English characters |
| Upgrade | Data survives update and uninstall |

CI: `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo audit`, Windows runner.

---

## 11. Packaging and Updates
- NSIS installer registers the service and checks for WebView2 and the Visual C++ runtimes needed by PHP and the servers.
- Runtimes download on demand. Check each license (MariaDB and MySQL are GPL) before bundling anything.
- Signed auto-update with rollback.
- Uninstall asks whether to keep `www`, databases and backups. Default is keep.

---

## 12. Roadmap

Estimates assume one experienced developer working full time and are rough.

| Phase | Deliverable | Estimate |
|---|---|---|
| M0 | Workspace, UI shell from mockup, IPC skeleton | 3 weeks |
| M1 | Supervisor, Nginx, PHP pool, MariaDB, dashboard | 5 weeks |
| M2 | Sites, hosts, local CA, PHP manager | 5 weeks |
| M3 | Database studio, file manager | 5 weeks |
| M4 | Mail, cron, backups, logs, terminal | 5 weeks |
| M5 | Security review, installer, updates, beta | 4 weeks |

Total: about 27 weeks. Apache and MySQL support can move to v1.1 to shorten this.

---

## 13. v1 Acceptance Criteria
- [ ] Clean Windows PC goes from installer to a working HTTPS site.
- [ ] Two sites run different PHP versions at the same time.
- [ ] Stop All leaves no child processes.
- [ ] A bad config never takes down working sites.
- [ ] Hosts lines outside the Netfie block never change.
- [ ] Backup and restore reproduce files and database.
- [ ] No child process runs as SYSTEM.

## 14. Risks
| Risk | Mitigation |
|---|---|
| Antivirus blocks hosts edits or binaries | Code signing, clear messages |
| Port 80 or 443 already taken | Scanner, alternate ports |
| WebView2 RAM above target | Measure in M0, consider Slint |
| Upstream download links change | Own signed manifest |
| Scope too large | Ship Nginx + MariaDB first |

## 15. Mockup Changes Needed
- Rename "LightPanel" to "Netfie Web Panel" and `C:\LightPanel` to `C:\Netfie`.
- Replace "PHP-FPM" with "PHP FastCGI".
- Update the PHP version lists.
- Remove fixed claims such as "14MB" and "140ms"; show measured values.
- Replace simulated data with IPC events.

## 16. Open Questions
1. Free, paid or open source?
2. Is Apache required in v1?
3. UI languages: English only, or Bangla too?
4. Is remote or VPS management planned?

## 17. Future: Hosting Edition
A real multi-user hosting panel would be a separate product phase: web login with 2FA, roles, per-account isolation and quotas, public DNS, ACME certificates, mail server, audit log and abuse controls. The crate split in §3.3 allows reuse, but the local agent must not simply be exposed to the network.
