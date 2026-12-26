# Netfie Web Panel — Master Task List (`task.md`)

> Goal: Turn the static Tauri v2 UI prototype into a real, working XAMPP + cPanel local web stack manager for Windows.
> Reference: `design.md` | Plan artifact: `plan.md`

---

## Phase 0 — Foundation, Disk Layout & SQLite Persistence
- [ ] Split `src-tauri/src/lib.rs` into modular Rust files (`core/`, `db_store.rs`, `runtime.rs`, `supervisor.rs`, `web.rs`, `hosts.rs`, `tls.rs`, `php.rs`, `database.rs`, `files.rs`, `mail.rs`, `scheduler.rs`, `ports.rs`)
- [ ] Define structured error type `{ code, message, cause, fix }` serialized to the frontend
- [ ] Create bootstrap config in `%APPDATA%\Netfie\bootstrap.json` storing chosen install root (`C:\Netfie` default)
- [ ] Create disk layout initializer (`bin\`, `conf\`, `data\`, `logs\`, `ssl\`, `backups\`, `www\`)
- [ ] Add `rusqlite` and create `C:\Netfie\data\netfie.db` with numbered migrations
- [ ] Create tables: `sites`, `db_accounts`, `cron_jobs`, `backups`, `mails`, `settings`
- [ ] Add DB backup-before-migration helper
- [ ] Replace in-memory `sites`, `databases`, `cron_jobs`, `mails`, `settings` in `AppState` with real SQLite CRUD
- [ ] Add Windows DPAPI helper (`encrypt_secret` / `decrypt_secret`) for DB root password & CA key
- [ ] Verify: restarting the app preserves created sites, cron jobs, and settings

---

## Phase 1 — Runtime Manager & First-Run Setup Wizard (XAMPP Installer Feel)
- [ ] Define signed runtime manifest JSON format (`id`, `name`, `version`, `url`, `sha256`, `extract_to`, `size_bytes`)
- [ ] Support runtimes: Nginx (Windows x64), PHP 8.5/8.4/8.3 NTS (Windows x64), MariaDB 11.3 (Windows x64)
- [ ] Check for Visual C++ 2015–2022 Redistributable before starting PHP/MariaDB
- [ ] Implement downloader (`reqwest` streaming) with progress events (`task:progress`) and cancel support
- [ ] Verify SHA-256 checksum before extracting any archive
- [ ] Extract zip archives safely into `C:\Netfie\bin\<runtime>` with zip-slip protection
- [ ] Build **First-Run Setup Wizard** UI in `src/index.html` + `src/app.js`:
  - [ ] Step 1: Choose install folder (`C:\Netfie` default)
  - [ ] Step 2: Select components (Web Server, PHP version, MariaDB, Mail Catcher)
  - [ ] Step 3: Download & verify runtimes with live progress bar
  - [ ] Step 4: Port conflict scan (80, 443, 3306, 9000, 1025)
  - [ ] Step 5: Optional Local Root CA trust explanation & consent
  - [ ] Step 6: Create default `localhost` dashboard page + sample `hello.test` site
- [ ] Add **Components / Runtimes** manager inside Settings to install/update/remove PHP versions later
- [ ] Verify: fresh run downloads and extracts runtimes into `C:\Netfie\bin\` with verified hashes

---

## Phase 2 — Real Process Supervisor (Real Start / Stop / Restart)
- [ ] Add Windows Job Object wrapper (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) so Stop All / exit kills all children
- [ ] Implement state machine: `Stopped -> Starting -> Running -> Stopping -> Stopped`, plus `Failed` / `Degraded`
- [ ] Disable toggle buttons in UI while state is `Starting` / `Stopping`
- [ ] Implement real process launcher for:
  - [ ] `mariadbd.exe` (with `--defaults-file=C:\Netfie\conf\mariadb\my.ini`)
  - [ ] `php-cgi.exe` FastCGI pool (`-b 127.0.0.1:9000+`, `PHP_FCGI_MAX_REQUESTS`, per-version port)
  - [ ] `nginx.exe` (with `-p C:\Netfie -c conf\nginx\nginx.conf`)
  - [ ] Built-in SMTP Mail Catcher task (`127.0.0.1:1025`)
- [ ] Enforce start order: MariaDB → PHP FastCGI pools → Nginx → Mail Catcher
- [ ] Enforce graceful stop (`nginx -s quit`, `mariadb-admin shutdown`), then force kill after timeout
- [ ] Implement TCP + protocol health checks (HTTP GET for Nginx, SQL ping for MariaDB)
- [ ] Add restart backoff (1, 2, 4, 8 s); mark `Failed` after 5 attempts in 2 minutes
- [ ] Show real per-process PID, RAM, and CPU via `sysinfo` on each service card
- [ ] Enhance `ports.rs` to show **owning process name + PID** on Windows for conflicted ports (e.g. IIS on `:80`)
- [ ] Add per-service XAMPP-style action buttons: `Start/Stop`, `Restart`, `Config`, `Logs`, `Explorer`
- [ ] Reconcile saved vs running processes on app startup
- [ ] Verify: `http://localhost` serves a real PHP page; Stop All leaves 0 orphan processes in Task Manager

---

## Phase 3 — Real Domains, VHosts, Hosts File & Local HTTPS
- [ ] Add `minijinja` templates for Nginx: `plain`, `laravel`, `wordpress`, plus main `nginx.conf`
- [ ] Implement strict domain validation (allow-list, default `.test` suffix, warn on `.local` / `.dev`)
- [ ] Implement atomic apply pipeline:
  - [ ] Render config to `.tmp`
  - [ ] Run `nginx -t` and capture errors
  - [ ] Atomic swap into `C:\Netfie\conf\nginx\sites-enabled\`
  - [ ] Roll back automatically on any failure
  - [ ] Reload Nginx (`nginx -s reload`)
- [ ] Implement `hosts.rs`:
  - [ ] Manage only lines inside `# BEGIN NETFIE ... # END NETFIE`
  - [ ] Back up `hosts` file before every write
  - [ ] Prompt UAC elevation only when write fails due to permissions
  - [ ] Never modify any line outside the Netfie block
- [ ] Implement `tls.rs` using `rcgen`:
  - [ ] Generate per-machine Local Root CA with name constraints to local suffixes
  - [ ] Store CA private key DPAPI-encrypted
  - [ ] Issue & auto-renew site certificates (<= 825 days)
  - [ ] Install/remove CA in Windows Trusted Root store (only with user consent)
- [ ] Wire UI actions on Sites: `Open in Browser`, `Open Folder`, `Edit VHost`, `Delete Site` (confirm + optional delete files)
- [ ] Wire per-site PHP version selector (routes to that PHP version's FastCGI port)
- [ ] Verify: two `.test` sites run different PHP versions over trusted HTTPS simultaneously

---

## Phase 4 — Real MultiPHP & `php.ini` Manager
- [ ] Scan `C:\Netfie\bin\php\*` dynamically to populate installed PHP versions
- [ ] Show legacy warning badge for PHP 8.2 (EOL Dec 2026), 8.1, and 7.4
- [ ] Scan `<php-dir>\ext\php_*.dll` — display only extensions that actually exist for that version
- [ ] Implement safe `php.ini` reader/writer preserving comments and unrelated lines
- [ ] Wire extension toggle checkboxes to real `extension=...` / `zend_extension=...` lines
- [ ] Wire directives: `memory_limit`, `upload_max_filesize`, `post_max_size`, `max_execution_time`, `opcache.enable`
- [ ] Validate values, back up `php.ini`, restart only that PHP version's FastCGI pool
- [ ] Add raw `php.ini` editor modal/tab with Save + Restore Backup
- [ ] Verify: toggling an extension or changing `memory_limit` shows up immediately in `phpinfo()`

---

## Phase 5 — Real Database Studio (MariaDB / MySQL)
- [ ] Auto-initialize MariaDB data directory (`mariadb-install-db.exe`) on first start
- [ ] Generate random root password on init and store encrypted with DPAPI
- [ ] Add `sqlx` connection pool to `127.0.0.1:<db_port>`
- [ ] Wire real `list_databases`, `create_database`, `drop_database` (require typing DB name to confirm)
- [ ] Create dedicated DB user per created database (stored in `db_accounts` table)
- [ ] Add table browser (table list, row counts, size, schema columns, paginated rows)
- [ ] Implement real SQL runner:
  - [ ] Paginate results (500 rows max)
  - [ ] Support query cancellation
  - [ ] Warn before running `DROP`, `TRUNCATE`, `DELETE`, or `UPDATE` without `WHERE`
- [ ] Implement streaming `.sql` / `.sql.gz` import via `mariadb.exe`
- [ ] Implement streaming `.sql` export via `mariadb-dump.exe --single-transaction`
- [ ] Verify: create DB, create table, insert/select rows, export `.sql`, drop DB, import `.sql`

---

## Phase 6 — Real File Manager, Mail Catcher, Cron & Backups
### File Manager
- [ ] Replace mock file list with real filesystem browsing rooted at registered project roots (`C:\Netfie\www` + site roots)
- [ ] Enforce canonical path resolution rejecting `..`, junctions, and symlinks escaping the root
- [ ] Add folder navigation (double-click folder, Up button, breadcrumbs)
- [ ] Add real Create File, Create Folder, Rename, Delete to Windows Recycle Bin
- [ ] Add real Zip / Unzip with zip-slip protection
- [ ] Detect external file modification before saving in editor (5 MB limit)
- [ ] Add `Open in Explorer` and `Open in VS Code` buttons

### Mail Catcher
- [ ] Build async `tokio` SMTP sink on `127.0.0.1:1025` (no external relay ever)
- [ ] Parse sender, recipients, subject, date, text/HTML body into SQLite (keep latest 500)
- [ ] Render HTML mail inside sandboxed `<iframe sandbox="">` blocking scripts and remote images
- [ ] Wire unread badge, mark as read, delete single mail, clear inbox

### Cron Scheduler & Backups
- [ ] Implement 5-field cron parser & background loop inside backend (local time)
- [ ] Wire Add / Edit / Delete / Enable-Disable / `Run Now` UI controls
- [ ] Run cron commands with configured working folder, PHP version in `PATH`, timeout, overlap guard, and output log
- [ ] Implement snapshot backup: zip of project files + `mariadb-dump --single-transaction` + SHA-256 manifest in `C:\Netfie\backups\`
- [ ] Implement restore: safety snapshot first → verify SHA-256 checksums → restore files & DB
- [ ] Implement retention policy (default: 7 daily, 4 weekly)

---

## Phase 7 — Real Logs, Terminal, Tray, Autostart & NSIS Installer
### Logs & Terminal
- [ ] Tail real log files (`nginx\access.log`, `nginx\error.log`, `php\error.log`, `mariadb\error.log`, `netfie.log`)
- [ ] Add log source selector, level filter, search box, pause/resume, and clear buttons
- [ ] Implement log rotation (10 MB max, keep 5 files)
- [ ] Add `Open Shell` button launching PowerShell/Windows Terminal with active PHP & MariaDB added to `PATH`
- [ ] Embed interactive ConPTY terminal (`portable-pty`) inside Logs & Terminal view

### System Tray & Windows Integration
- [ ] Enable Tauri `tray-icon` feature with menu: `Open Dashboard`, `Start All`, `Stop All`, `Open www`, `Quit`
- [ ] Minimize/hide to tray on window close (with first-time toast/notice)
- [ ] Wire real `Start with Windows` (HKCU Run registry key) and `Start minimized`
- [ ] Wire editable ports (`80/443/3306/9000/1025`) and custom document root in Settings
- [ ] Add `Repair Stack` button (regenerates configs, hosts block, and certificates)
- [ ] Add `Export Diagnostics` button (zips logs with secrets redacted)

### NSIS Installer (`tauri.conf.json`)
- [ ] Enable customizable install directory, Desktop shortcut, and Start Menu shortcut
- [ ] Check WebView2 & Visual C++ runtime during install
- [ ] Add uninstall prompt: keep `www`, databases, and backups (default: **Keep**)
- [ ] Add uninstall option to remove Netfie Root CA from Windows cert store

---

## Phase 8 — Tests, Hardening & Release Verification
- [ ] Unit tests: domain validation, identifier validation, path traversal / zip-slip, hosts block editing, `php.ini` editing, cron parser
- [ ] Integration tests: supervisor Job Object cleanup, `nginx -t` rollback, SMTP sink on `:1025`, backup/restore round-trip
- [ ] UI smoke check: `Ctrl+K`, `Ctrl+Enter`, `Ctrl+S`, responsive layout (800×600, <1100px, <850px)
- [ ] Security check: strict CSP, escaped HTML everywhere, no secrets in logs, no child process running as SYSTEM
- [ ] Run `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`, `cargo tauri build`
