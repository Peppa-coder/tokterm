mod app;

use anyhow::Result;
use tracing::info;

#[tokio::main]
async fn main() -> Result<()> {
    // Log to file to avoid interfering with raw terminal
    let log_dir = tokterm_core::runtime_dir();
    let _ = std::fs::create_dir_all(&log_dir);
    let log_file = std::fs::File::create(log_dir.join("client.log"))?;
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "tokterm_client=info".into()),
        )
        .with_writer(log_file)
        .init();

    info!("tokterm client starting");

    let socket_path = tokterm_core::socket_path();
    if !socket_path.exists() {
        eprintln!(
            "tokterm: daemon not running. Start it with: tokterm-daemon &"
        );
        std::process::exit(1);
    }

    app::run(&socket_path).await
}
