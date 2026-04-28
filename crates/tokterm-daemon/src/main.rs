mod pty;
mod server;

use anyhow::Result;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tokterm_daemon=info".into()),
        )
        .init();

    info!("tokterm-daemon starting (protocol v{})", tokterm_core::PROTOCOL_VERSION);

    let runtime_dir = tokterm_core::runtime_dir();
    std::fs::create_dir_all(&runtime_dir)?;

    // Set directory permissions to 0700
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&runtime_dir, std::fs::Permissions::from_mode(0o700))?;
    }

    // Write PID file
    let pid_path = tokterm_core::pid_path();
    std::fs::write(&pid_path, std::process::id().to_string())?;

    let socket_path = tokterm_core::socket_path();
    // Clean up stale socket
    if socket_path.exists() {
        std::fs::remove_file(&socket_path)?;
    }

    info!("listening on {:?}", socket_path);

    let result = server::run_server(&socket_path).await;

    // Cleanup
    let _ = std::fs::remove_file(&socket_path);
    let _ = std::fs::remove_file(&pid_path);

    result
}
