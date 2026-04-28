use serde::{Deserialize, Serialize};

/// Messages sent from client to daemon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ClientMsg {
    /// Initial handshake with protocol version and terminal size.
    Hello {
        version: u32,
        cols: u16,
        rows: u16,
    },
    /// Raw keyboard input bytes to forward to PTY stdin.
    Input(Vec<u8>),
    /// Terminal was resized.
    Resize { cols: u16, rows: u16 },
    /// Client is detaching gracefully.
    Detach,
}

/// Messages sent from daemon to client.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ServerMsg {
    /// Handshake response.
    HelloAck { version: u32, session_id: String },
    /// Raw PTY output bytes.
    Output(Vec<u8>),
    /// The shell process exited.
    ChildExited { exit_code: i32 },
    /// Error message.
    Error(String),
}

/// Encode a message into a length-prefixed bincode frame.
pub fn encode<T: Serialize>(msg: &T) -> Result<Vec<u8>, bincode::Error> {
    let payload = bincode::serialize(msg)?;
    let len = (payload.len() as u32).to_be_bytes();
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&len);
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Read a length-prefixed frame from a byte buffer.
/// Returns (message, bytes_consumed) or None if not enough data.
pub fn decode<T: for<'de> Deserialize<'de>>(buf: &[u8]) -> Result<Option<(T, usize)>, bincode::Error> {
    if buf.len() < 4 {
        return Ok(None);
    }
    let len = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    if buf.len() < 4 + len {
        return Ok(None);
    }
    let msg = bincode::deserialize(&buf[4..4 + len])?;
    Ok(Some((msg, 4 + len)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_roundtrip_client_msg() {
        let msg = ClientMsg::Hello {
            version: 1,
            cols: 80,
            rows: 24,
        };
        let frame = encode(&msg).unwrap();
        let (decoded, consumed): (ClientMsg, _) = decode(&frame).unwrap().unwrap();
        assert_eq!(consumed, frame.len());
        match decoded {
            ClientMsg::Hello { version, cols, rows } => {
                assert_eq!(version, 1);
                assert_eq!(cols, 80);
                assert_eq!(rows, 24);
            }
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_roundtrip_server_msg() {
        let msg = ServerMsg::Output(b"hello world".to_vec());
        let frame = encode(&msg).unwrap();
        let (decoded, _): (ServerMsg, _) = decode(&frame).unwrap().unwrap();
        match decoded {
            ServerMsg::Output(data) => assert_eq!(data, b"hello world"),
            _ => panic!("wrong variant"),
        }
    }

    #[test]
    fn test_decode_partial() {
        let msg = ClientMsg::Input(vec![65]);
        let frame = encode(&msg).unwrap();
        // Partial frame: not enough data
        let result: Result<Option<(ClientMsg, usize)>, _> = decode(&frame[..3]);
        assert!(result.unwrap().is_none());
        let result: Result<Option<(ClientMsg, usize)>, _> = decode(&frame[..5]);
        assert!(result.unwrap().is_none());
    }
}
