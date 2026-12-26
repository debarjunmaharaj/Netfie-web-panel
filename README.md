<p align="center">
  <img src="assets/icon.png" alt="Netfie Web Panel Logo" width="96" height="96" />
</p>

<h1 align="center">Netfie Web Panel</h1>

<p align="center">
  A lightweight native Windows desktop app (Tauri v2 + Rust) that runs and manages a local web development stack (Nginx, PHP FastCGI, MariaDB, Mail Catcher) from one clean cPanel-style dashboard.
</p>

<p align="center">
  <a href="https://github.com/netfie/netfie-web-panel/releases/latest">
    <img src="https://img.shields.io/badge/Download-Windows%20x64%20(NSIS)-6344f5?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows x64" />
  </a>
  <a href="https://github.com/netfie/netfie-web-panel/releases/latest">
    <img src="https://img.shields.io/badge/Platform-Windows%2010%2F11-12a150?style=for-the-badge" alt="Windows 10/11" />
  </a>
  <a href="#build-from-source">
    <img src="https://img.shields.io/badge/Built%20with-Tauri%20v2%20%2B%20Rust-ff7e3e?style=for-the-badge&logo=rust&logoColor=white" alt="Tauri v2 + Rust" />
  </a>
</p>

---

## Download

| Build | Description | Link |
|---|---|---|
| **Windows Installer (`.exe`)** | NSIS setup with shortcuts & Start Menu entry | [Download Latest Release](https://github.com/netfie/netfie-web-panel/releases/latest) |
| **Standalone Executable** | Build locally with `cargo tauri build --no-bundle` | `src-tauri\target\release\netfie-web-panel.exe` |

> **System requirements:** Windows 10 (22H2+) or Windows 11 (x64), Microsoft Edge WebView2 Runtime (preinstalled on Windows 11).

---

## Features

- **Real Process Supervisor (XAMPP-style):** Start, stop, restart, open config (`nginx.conf`, `my.ini`, `php.ini`), view logs, and open Explorer per service. Tracks real PID and RAM via `sysinfo`.
- **System Tray Icon:** Minimizes to the Windows system tray with quick actions (`Open Dashboard`, `Start All`, `Stop All`, `Open www`, `Quit`).
- **Domains & Virtual Hosts:** Creates real Nginx vhost files (`plain`, `laravel`, `wordpress` presets), runs `nginx -t`, and safely manages only the `# BEGIN NETFIE ... # END NETFIE` block in `C:\Windows\System32\drivers\etc\hosts`.
- **MultiPHP & `php.ini` Manager:** Dynamically detects installed PHP versions under `C:\Netfie\bin\php\`, scans real `ext\php_*.dll` extensions, toggles extensions and directives preserving comments, and includes a raw `php.ini` editor.
- **Database Studio (MariaDB / MySQL):** Initializes MariaDB (`mariadb-install-db.exe`), generates `my.ini`, runs real SQL queries, creates/drops databases, and exports `.sql` backups via `mariadb-dump.exe`.
- **Sandboxed File Manager:** Real filesystem browsing inside `C:\Netfie\www` with path-traversal protection (`..` and symlink checks), create file/folder, rename, delete, 5 MB code editor, and ZIP backup.
- **Built-in SMTP Mail Catcher:** Embedded `tokio` SMTP server listening on `127.0.0.1:1025` — captures local app emails safely without external relaying.
- **Cron Jobs & Backups:** Execute scheduled/manual commands with active PHP and MariaDB in `PATH`, and create SHA-256 verified ZIP snapshots in `C:\Netfie\backups\`.
- **Port Conflict Scanner:** Real Windows `netstat` + `tasklist` check showing owning process name and PID for ports `80`, `443`, `3306`, `9000`, and `1025`.
- **Runtimes Manager:** Download and extract HTTPS runtime ZIPs (Nginx, PHP NTS, MariaDB) with optional SHA-256 verification directly into `C:\Netfie\bin\`.
- **Windows Integration:** Real `Start with Windows` registry toggle (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), PowerShell shell launcher with stack tools in `PATH`, and live host telemetry.

---

## Disk Layout (`C:\Netfie\`)

```text
C:\Netfie\
├── bin\        nginx\  php\8.4\  mariadb\
├── conf\       nginx\sites-enabled\  php\  mariadb\  custom\
├── data\       mariadb\  netfie-state.json
├── logs\       nginx\  php\  mariadb\
├── ssl\        sites\
├── backups\
└── www\        localhost\
```

---

## Architecture

```text
src/                     # Plain HTML/CSS/JS UI (strict CSP, no inline JS)
src-tauri/src/
├── main.rs              # Tauri entry point
├── lib.rs               # App state, tray icon, supervisor, IPC commands
├── core.rs              # Disk layout, atomic writes, bootstrap, validators
├── ports.rs             # Windows netstat + tasklist port scanner
├── web.rs               # Nginx config, vhost templates, hosts editor
├── php.rs               # PHP version & DLL scanner, php.ini editor
├── files.rs             # Sandboxed File Manager & ZIP backup
├── database.rs          # MariaDB init, SQL CLI & dump export
├── mail.rs              # Built-in tokio SMTP Mail Catcher (127.0.0.1:1025)
└── system.rs            # Explorer, browser, shell, autostart, log tail, downloader
```

---

## Build from Source

Prerequisites:
- Rust & Cargo (1.80+ / MSVC toolchain)
- Visual Studio Build Tools 2022 (C++ desktop workload)
- Tauri CLI v2 (`cargo install tauri-cli`)
- WebView2 Runtime

```powershell
cd D:\rust-project\Netfie-web-panel

# Run in development mode
cargo tauri dev

# Run Rust unit tests
cargo test --manifest-path src-tauri\Cargo.toml

# Build standalone .exe (no installer)
cargo tauri build --no-bundle

# Build NSIS installer (.exe)
cargo tauri build
```

Output locations:
- Standalone executable: `src-tauri\target\release\netfie-web-panel.exe`
- NSIS installer: `src-tauri\target\release\bundle\nsis\`

---

## Docs

- [Design Document](design.md)
- [Master Task Checklist](task.md)
- [UI Reference Mockup](cpanel.html)

---

## License

MIT / Apache-2.0 (update with your chosen license).
