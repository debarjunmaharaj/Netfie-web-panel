use crate::core::now_label;
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailEntry {
    pub id: u64,
    pub sender: String,
    pub to: String,
    pub subject: String,
    pub time: String,
    pub body: String,
    pub is_read: bool,
}

pub struct MailServerHandle {
    shutdown: Option<oneshot::Sender<()>>,
}

impl MailServerHandle {
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

pub fn start_smtp_sink(
    port: u16,
    inbox: Arc<Mutex<Vec<MailEntry>>>,
    next_id: Arc<Mutex<u64>>,
    on_mail: Arc<dyn Fn(MailEntry) + Send + Sync>,
) -> Result<MailServerHandle, String> {
    let std_listener = std::net::TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("Cannot bind SMTP Mail Catcher on 127.0.0.1:{port}: {e}"))?;
    std_listener
        .set_nonblocking(true)
        .map_err(|e| format!("Failed to set non-blocking SMTP socket: {e}"))?;

    let (tx, mut rx) = oneshot::channel::<()>();

    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            Ok(r) => r,
            Err(_) => return,
        };

        rt.block_on(async move {
            let listener = match TcpListener::from_std(std_listener) {
                Ok(l) => l,
                Err(_) => return,
            };

            loop {
                tokio::select! {
                    _ = &mut rx => break,
                    res = listener.accept() => {
                        if let Ok((stream, _)) = res {
                            let inbox_c = inbox.clone();
                            let id_c = next_id.clone();
                            let cb = on_mail.clone();
                            tokio::spawn(async move {
                                handle_smtp_client(stream, inbox_c, id_c, cb).await;
                            });
                        }
                    }
                }
            }
        });
    });

    Ok(MailServerHandle { shutdown: Some(tx) })
}

async fn handle_smtp_client(
    stream: tokio::net::TcpStream,
    inbox: Arc<Mutex<Vec<MailEntry>>>,
    next_id: Arc<Mutex<u64>>,
    on_mail: Arc<dyn Fn(MailEntry) + Send + Sync>,
) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = BufReader::new(read_half);
    let _ = write_half.write_all(b"220 netfie.local SMTP Mail Catcher Ready\r\n").await;

    let mut line = String::new();
    let mut sender = String::new();
    let mut recipients: Vec<String> = Vec::new();
    let mut in_data = false;
    let mut data_buf = Vec::<String>::new();

    loop {
        line.clear();
        let n = match reader.read_line(&mut line).await {
            Ok(n) if n > 0 => n,
            _ => break,
        };
        let _ = n;
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);

        if in_data {
            if trimmed == "." {
                in_data = false;
                let (subject, body) = parse_subject_and_body(&data_buf);
                let id = {
                    let mut g = next_id.lock().unwrap();
                    let cur = *g;
                    *g += 1;
                    cur
                };
                let entry = MailEntry {
                    id,
                    sender: if sender.is_empty() { "local@netfie.test".into() } else { sender.clone() },
                    to: if recipients.is_empty() { "unknown@localhost".into() } else { recipients.join(", ") },
                    subject,
                    time: now_label(),
                    body,
                    is_read: false,
                };
                {
                    let mut box_g = inbox.lock().unwrap();
                    box_g.insert(0, entry.clone());
                    if box_g.len() > 500 {
                        box_g.truncate(500);
                    }
                }
                (on_mail)(entry);
                data_buf.clear();
                sender.clear();
                recipients.clear();
                let _ = write_half.write_all(b"250 OK: Message captured locally\r\n").await;
            } else {
                data_buf.push(trimmed.to_string());
            }
            continue;
        }

        let upper = trimmed.to_uppercase();
        if upper.starts_with("EHLO") || upper.starts_with("HELO") {
            let _ = write_half.write_all(b"250-netfie.local\r\n250 OK\r\n").await;
        } else if upper.starts_with("MAIL FROM:") {
            sender = trimmed[10..].trim().trim_matches(&['<', '>'][..]).to_string();
            let _ = write_half.write_all(b"250 OK\r\n").await;
        } else if upper.starts_with("RCPT TO:") {
            recipients.push(trimmed[8..].trim().trim_matches(&['<', '>'][..]).to_string());
            let _ = write_half.write_all(b"250 OK\r\n").await;
        } else if upper == "DATA" {
            in_data = true;
            let _ = write_half.write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n").await;
        } else if upper == "RSET" {
            sender.clear();
            recipients.clear();
            data_buf.clear();
            let _ = write_half.write_all(b"250 OK\r\n").await;
        } else if upper == "QUIT" {
            let _ = write_half.write_all(b"221 Bye\r\n").await;
            break;
        } else if upper == "NOOP" {
            let _ = write_half.write_all(b"250 OK\r\n").await;
        } else {
            let _ = write_half.write_all(b"250 OK\r\n").await;
        }
    }
}

fn parse_subject_and_body(lines: &[String]) -> (String, String) {
    let mut subject = "(No subject)".to_string();
    let mut body_start = 0;
    for (i, l) in lines.iter().enumerate() {
        if l.is_empty() {
            body_start = i + 1;
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            if k.trim().eq_ignore_ascii_case("subject") {
                subject = v.trim().to_string();
            }
        }
    }
    let body = lines[body_start..].join("\n");
    (subject, body)
}
