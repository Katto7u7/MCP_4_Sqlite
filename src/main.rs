mod agent;
mod config;
mod csv_exporter;
mod db;
mod models;
mod sql_generator;
mod web;

use std::{net::SocketAddr, sync::Arc};

use anyhow::Context;
use tokio::signal;
use tracing::info;
use tracing_subscriber::{EnvFilter, layer::SubscriberExt, util::SubscriberInitExt};

use crate::agent::DataAnalystAgent;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    dotenvy::dotenv().ok();
    init_tracing();

    let app_config = config::AppConfig::from_env()?;
    std::fs::create_dir_all(&app_config.output_dir).with_context(|| {
        format!(
            "No se pudo crear OUTPUT_DIR: {}",
            app_config.output_dir.display()
        )
    })?;

    let agent = Arc::new(DataAnalystAgent::new(app_config.clone()));
    let app = web::build_router(agent);

    let address: SocketAddr = format!("{}:{}", app_config.server_host, app_config.server_port)
        .parse()
        .context("SERVER_HOST o SERVER_PORT invalidos.")?;

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .with_context(|| {
            format!(
                "No se pudo abrir el puerto {} en {}.",
                app_config.server_port, app_config.server_host
            )
        })?;

    info!("Servicio activo en http://{}", address);
    info!("Interfaz web: http://{}/", address);

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("Error ejecutando servidor HTTP.")?;

    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = signal::ctrl_c().await {
        tracing::error!("Error esperando senal de cierre: {error}");
        return;
    }
    tracing::info!("Cierre solicitado por el usuario.");
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .init();
}
