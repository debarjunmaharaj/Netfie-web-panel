use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpStream};
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortStatus {
    pub port: u16,
    pub label: String,
    pub in_use: bool,
    pub pid: Option<u32>,
    pub process_name: Option<String>,
}

pub fn is_port_open(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&addr, Duration::from_millis(60)).is_ok()
}

pub fn scan_standard_ports(ports: &[(u16, &str)]) -> Vec<PortStatus> {
    let owners = get_listening_owners();
    let names = get_process_names();

    ports
        .iter()
        .map(|(port, label)| {
            let pid = owners.get(port).copied();
            let in_use = pid.is_some() || is_port_open(*port);
            let process_name = pid.and_then(|p| names.get(&p).cloned());
            PortStatus {
                port: *port,
                label: (*label).to_string(),
                in_use,
                pid,
                process_name,
            }
        })
        .collect()
}

fn get_listening_owners() -> HashMap<u16, u32> {
    let mut map = HashMap::new();
    let output = Command::new("netstat").args(["-ano", "-p", "TCP"]).output();
    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 5 && parts[0] == "TCP" && parts[3].eq_ignore_ascii_case("LISTENING") {
                if let (Some(port_str), Ok(pid)) = (parts[1].rsplit(':').next(), parts[4].parse::<u32>()) {
                    if let Ok(port) = port_str.parse::<u16>() {
                        map.entry(port).or_insert(pid);
                    }
                }
            }
        }
    }
    map
}

fn get_process_names() -> HashMap<u32, String> {
    let mut map = HashMap::new();
    let output = Command::new("tasklist").args(["/FO", "CSV", "/NH"]).output();
    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            let cols: Vec<&str> = line.split("\",\"").collect();
            if cols.len() >= 2 {
                let name = cols[0].trim_matches('"').to_string();
                if let Ok(pid) = cols[1].trim_matches('"').parse::<u32>() {
                    map.insert(pid, name);
                }
            }
        }
    }
    map
}
