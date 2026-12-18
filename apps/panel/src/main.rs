use axum::{routing::get, Json, Router};
use serde::Serialize;
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use std::{env, net::SocketAddr};
use tracing_subscriber::EnvFilter;

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    database: &'static str,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let host = env::var("ELYNS_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
    let port = env::var("ELYNS_PORT")
        .unwrap_or_else(|_| "8080".to_owned())
        .parse::<u16>()?;
    let database_url = env::var("ELYNS_DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://data/elynfaahost.db?mode=rwc".to_owned());
    if let Some(path) = database_url.strip_prefix("sqlite://") {
        let path = path.split('?').next().unwrap_or(path);
        if let Some(parent) = std::path::Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                tokio::fs::create_dir_all(parent).await?;
            }
        }
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect(&database_url)
        .await?;
    sqlx::query("SELECT 1").execute(&pool).await?;

    let app = Router::new().route("/api/v1/health", get(move || health(pool.clone())));
    let address: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "panel listening");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health(pool: SqlitePool) -> Json<HealthResponse> {
    let database = if sqlx::query("SELECT 1").execute(&pool).await.is_ok() {
        "ok"
    } else {
        "error"
    };
    let status = if database == "ok" { "ok" } else { "degraded" };
    Json(HealthResponse { status, database })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn health_reports_database_connection() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite should open");

        let Json(response) = health(pool).await;

        assert_eq!(response.status, "ok");
        assert_eq!(response.database, "ok");
    }

    #[tokio::test]
    async fn health_reports_degraded_when_database_is_closed() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite should open");
        pool.close().await;

        let Json(response) = health(pool).await;

        assert_eq!(response.status, "degraded");
        assert_eq!(response.database, "error");
    }
}
