pub mod protocol;

use std::path::PathBuf;

/// Returns the runtime directory for tokterm socket and PID files.
/// Prefers XDG_RUNTIME_DIR, falls back to /tmp/tokterm-{uid}.
pub fn runtime_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
        PathBuf::from(xdg).join("tokterm")
    } else {
        let uid = unsafe { libc::getuid() };
        PathBuf::from(format!("/tmp/tokterm-{}", uid))
    }
}

/// Default socket path.
pub fn socket_path() -> PathBuf {
    runtime_dir().join("tokterm.sock")
}

/// Default PID file path.
pub fn pid_path() -> PathBuf {
    runtime_dir().join("tokterm.pid")
}

pub const PROTOCOL_VERSION: u32 = 1;
