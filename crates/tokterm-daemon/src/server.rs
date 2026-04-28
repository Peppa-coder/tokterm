use crate::pty;
use anyhow::Result;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokterm_core::protocol::{self, ClientMsg, ServerMsg};
use tracing::{error, info, warn};

pub async fn run_server(socket_path: &Path) -> Result<()> {
    let listener = UnixListener::bind(socket_path)?;
    info!("server ready, waiting for connections");

    loop {
        match listener.accept().await {
            Ok((stream, _addr)) => {
                info!("client connected");
                tokio::spawn(async move {
                    if let Err(e) = handle_client(stream).await {
                        error!("client error: {}", e);
                    }
                    info!("client disconnected");
                });
            }
            Err(e) => {
                error!("accept error: {}", e);
            }
        }
    }
}

async fn handle_client(mut stream: UnixStream) -> Result<()> {
    // Read handshake
    let mut buf = vec![0u8; 8192];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }

    let (hello, _consumed): (ClientMsg, usize) = protocol::decode(&buf[..n])?
        .ok_or_else(|| anyhow::anyhow!("incomplete handshake"))?;

    let (cols, rows) = match hello {
        ClientMsg::Hello { version, cols, rows } => {
            if version != tokterm_core::PROTOCOL_VERSION {
                let err_msg = protocol::encode(&ServerMsg::Error(format!(
                    "version mismatch: client={} server={}",
                    version,
                    tokterm_core::PROTOCOL_VERSION,
                )))?;
                stream.write_all(&err_msg).await?;
                return Ok(());
            }
            (cols, rows)
        }
        _ => {
            let err_msg = protocol::encode(&ServerMsg::Error("expected Hello".into()))?;
            stream.write_all(&err_msg).await?;
            return Ok(());
        }
    };

    // Create PTY
    let parts = pty::spawn_pty(cols, rows)?;
    let session_id = uuid::Uuid::new_v4().to_string();
    info!(session_id = %session_id, "session created ({}x{})", cols, rows);

    // Send HelloAck
    let ack = protocol::encode(&ServerMsg::HelloAck {
        version: tokterm_core::PROTOCOL_VERSION,
        session_id: session_id.clone(),
    })?;
    stream.write_all(&ack).await?;

    let pty_reader = Arc::new(Mutex::new(parts.reader));
    let pty_writer = Arc::new(Mutex::new(parts.writer));

    // Resize channel: send resize commands to the task that owns master
    let (resize_tx, mut resize_rx) = tokio::sync::mpsc::channel::<(u16, u16)>(8);

    // Split the Unix stream
    let (mut sock_reader, mut sock_writer) = stream.into_split();

    // Task: handle PTY master resize (owns non-Send master)
    let _resize_task = tokio::task::spawn_blocking(move || {
        let master = parts.master;
        // Block on channel in a sync context
        while let Some((cols, rows)) = resize_rx.blocking_recv() {
            if let Err(e) = master.resize(portable_pty::PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            }) {
                warn!("resize error: {}", e);
            }
        }
    });

    // Task: PTY stdout → client
    let pty_reader_clone = pty_reader.clone();
    let pty_to_client = tokio::spawn(async move {
        loop {
            let reader = pty_reader_clone.clone();
            let read_result = tokio::task::spawn_blocking(move || {
                let mut r = reader.lock().unwrap();
                let mut buf = [0u8; 4096];
                match r.read(&mut buf) {
                    Ok(0) => Ok(None),
                    Ok(n) => Ok(Some(buf[..n].to_vec())),
                    Err(e) => Err(e),
                }
            })
            .await;

            match read_result {
                Ok(Ok(Some(data))) => {
                    let frame = match protocol::encode(&ServerMsg::Output(data)) {
                        Ok(f) => f,
                        Err(e) => {
                            error!("encode error: {}", e);
                            break;
                        }
                    };
                    if sock_writer.write_all(&frame).await.is_err() {
                        break;
                    }
                }
                _ => break,
            }
        }
    });

    // Task: client → PTY stdin
    let client_to_pty = tokio::spawn(async move {
        let mut buf = vec![0u8; 8192];
        let mut pending = Vec::new();
        loop {
            match sock_reader.read(&mut buf).await {
                Ok(0) => break,
                Ok(n) => {
                    pending.extend_from_slice(&buf[..n]);
                    loop {
                        match protocol::decode::<ClientMsg>(&pending) {
                            Ok(Some((msg, consumed))) => {
                                pending.drain(..consumed);
                                match msg {
                                    ClientMsg::Input(data) => {
                                        let writer = pty_writer.clone();
                                        let _ = tokio::task::spawn_blocking(move || {
                                            let mut w = writer.lock().unwrap();
                                            w.write_all(&data)
                                        })
                                        .await;
                                    }
                                    ClientMsg::Resize { cols, rows } => {
                                        let _ = resize_tx.send((cols, rows)).await;
                                    }
                                    ClientMsg::Detach => {
                                        info!("client detached");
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
                Err(e) => {
                    warn!("client read error: {}", e);
                    break;
                }
            }
        }
    });

    tokio::select! {
        _ = pty_to_client => {},
        _ = client_to_pty => {},
    }

    info!(session_id = %session_id, "session ended");
    Ok(())
}
