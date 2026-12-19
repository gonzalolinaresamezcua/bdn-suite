use std::net::SocketAddr;
use std::path::PathBuf;

use bdn_suite::boot;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "bdn-suite", about = "BDN Suite — Software Empresarial BDN")]
struct Args {
    /// Path to bdn-suite.toml
    #[arg(long, default_value = "bdn-suite.toml")]
    config: PathBuf,
    /// Populate realistic sample records if the database is empty of demo data
    #[arg(long)]
    seed_demo: bool,
    /// Override listen port
    #[arg(long)]
    port: Option<u16>,
    /// Override bind host
    #[arg(long)]
    bind: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    let (state, mut cfg) = match boot(&args.config, args.seed_demo) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("bdn-suite: {e}");
            std::process::exit(1);
        }
    };
    if let Some(port) = args.port {
        cfg.port = port;
    }
    if let Some(bind) = args.bind {
        cfg.bind_host = bind;
    }

    let addr: SocketAddr = format!("{}:{}", cfg.bind_host, cfg.port)
        .parse()
        .unwrap_or_else(|_| {
            eprintln!("bdn-suite: invalid bind address");
            std::process::exit(1);
        });

    let app = bdn_suite::app(state);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("bdn-suite: bind {addr}: {e}");
            std::process::exit(1);
        });
    tracing::info!("BDN Suite listening on http://{addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("server");
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
