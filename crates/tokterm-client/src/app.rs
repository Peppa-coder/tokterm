use anyhow::Result;
use crossterm::terminal;
use std::io::{self, Read, Write};
use std::path::Path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokterm_core::protocol::{self, ClientMsg, ServerMsg};
use tracing::{error, info};

/// Prefix key: Ctrl-B (0x02)
const PREFIX_KEY: u8 = 0x02;

pub async fn run(socket_path: &Path) -> Result<()> {
    let mut stream = UnixStream::connect(socket_path).await?;
    info!("connected to daemon");

    // Get terminal size
    let (cols, rows) = terminal::size()?;

    // Send Hello
    let hello = protocol::encode(&ClientMsg::Hello {
        version: tokterm_core::PROTOCOL_VERSION,
        cols,
        rows,
    })?;
    stream.write_all(&hello).await?;

    // Read HelloAck
    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf).await?;
    let (ack, _): (ServerMsg, usize) =
        protocol::decode(&buf[..n])?.ok_or_else(|| anyhow::anyhow!("no HelloAck"))?;

    let session_id = match ack {
        ServerMsg::HelloAck { session_id, .. } => {
            info!(session_id = %session_id, "session attached");
            session_id
        }
        ServerMsg::Error(e) => {
            eprintln!("tokterm: daemon error: {}", e);
            return Ok(());
        }
        _ => {
            eprintln!("tokterm: unexpected response from daemon");
            return Ok(());
        }
    };

    // Enter raw mode
    terminal::enable_raw_mode()?;
    let _raw_guard = RawModeGuard;

    let (mut sock_reader, mut sock_writer) = stream.into_split();

    // Task: daemon output → stdout (raw passthrough)
    let output_task = tokio::spawn(async move {
        let mut stdout = io::stdout();
        let mut buf = vec![0u8; 8192];
        let mut pending = Vec::new();
        loop {
            match sock_reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    loop {
                        match protocol::decode::<ServerMsg>(&pending) {
                            Ok(Some((msg, consumed))) => {
                                pending.drain(..consumed);
                                match msg {
                                    ServerMsg::Output(data) => {
                                        let _ = stdout.write_all(&data);
                                        let _ = stdout.flush();
                                    }
                                    ServerMsg::ChildExited { exit_code } => {
                                        info!("shell exited with code {}", exit_code);
                                        return;
                                    }
                                    ServerMsg::Error(e) => {
                                        error!("daemon error: {}", e);
                                        return;
                                    }
                                    _ => {}
                                }
                            }
                            Ok(None) => break,
                            Err(e) => {
                                error!("decode error: {}", e);
                                return;
                            }
                        }
                    }
                }
                Err(_) => break,
            }
        }
    });

    // Task: stdin → daemon (with prefix key handling)
    let input_task = tokio::spawn(async move {
        let mut prefix_active = false;

        loop {
            // Read stdin in blocking thread
            let read_result = tokio::task::spawn_blocking(move || {
                let mut buf = [0u8; 1024];
                match io::stdin().read(&mut buf) {
                    Ok(0) => Ok((buf, 0)),
                    Ok(n) => Ok((buf, n)),
                    Err(e) => Err(e),
                }
            })
            .await;

            match read_result {
                Ok(Ok((_buf, 0))) => break,
                Ok(Ok((buf, n))) => {
                    let data = &buf[..n];

                    // Check for prefix key sequences
                    if n == 1 && data[0] == PREFIX_KEY {
                        if prefix_active {
                            // Double prefix: send literal Ctrl-B
                            prefix_active = false;
                            let msg = protocol::encode(&ClientMsg::Input(vec![PREFIX_KEY])).unwrap();
                            if sock_writer.write_all(&msg).await.is_err() {
                                break;
                            }
                        } else {
                            prefix_active = true;
                            continue;
                        }
                    } else if prefix_active {
                        prefix_active = false;
                        if n == 1 {
                            match data[0] {
                                b'd' => {
                                    // Detach
                                    info!("detaching");
                                    let msg = protocol::encode(&ClientMsg::Detach).unwrap();
                                    let _ = sock_writer.write_all(&msg).await;
                                    return;
                                }
                                _ => {
                                    // Unknown command, ignore
                                }
                            }
                        }
                        continue;
                    } else {
                        // Normal input: forward to daemon
                        let msg = protocol::encode(&ClientMsg::Input(data.to_vec())).unwrap();
                        if sock_writer.write_all(&msg).await.is_err() {
                            break;
                        }
                    }
                }
                Ok(Err(_)) | Err(_) => break,
            }
        }
    });

    // Wait for either task
    tokio::select! {
        _ = output_task => {},
        _ = input_task => {},
    }

    println!("\r\n[tokterm: session {} detached]", session_id);
    Ok(())
}

/// Guard to restore terminal on drop.
struct RawModeGuard;
impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}
