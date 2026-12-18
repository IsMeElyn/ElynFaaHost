use elynfaahost_node_daemon::runtime::{DockerRuntime, Runtime};
use reqwest::{Client, StatusCode, Url};
use serde::Serialize;
use std::{env, net::IpAddr, time::Duration};
use tokio::time;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone)]
struct Config {
    panel_url: Url,
    node_id: Uuid,
    token: String,
    interval: Duration,
}

#[derive(Serialize)]
struct HeartbeatRequest {
    protocol_version: u16,
}

fn read_config() -> Result<Config, Box<dyn std::error::Error>> {
    let panel_url = env::var("ELYNS_PANEL_URL")?.parse::<Url>()?;
    let node_id = env::var("ELYNS_NODE_ID")?.parse::<Uuid>()?;
    let token = env::var("ELYNS_NODE_TOKEN")?;
    if token.len() < 32 {
        return Err("ELYNS_NODE_TOKEN is missing or too short".into());
    }

    validate_panel_url(&panel_url)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;

    let interval_seconds = env::var("ELYNS_HEARTBEAT_INTERVAL_SECONDS")
        .unwrap_or_else(|_| "30".to_owned())
        .parse::<u64>()?;
    if !(5..=300).contains(&interval_seconds) {
        return Err("ELYNS_HEARTBEAT_INTERVAL_SECONDS must be between 5 and 300".into());
    }

    Ok(Config {
        panel_url,
        node_id,
        token,
        interval: Duration::from_secs(interval_seconds),
    })
}

fn is_loopback(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    host == "localhost"
        || host
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

fn validate_panel_url(url: &Url) -> Result<(), &'static str> {
    if !url.username().is_empty() || url.password().is_some() {
        return Err("panel URL must not contain credentials");
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("panel URL must not contain a query or fragment");
    }
    match url.scheme() {
        "https" => Ok(()),
        "http" if is_loopback(url) => Ok(()),
        "http" => Err("non-loopback panel URLs must use HTTPS"),
        _ => Err("panel URL scheme must be HTTP or HTTPS"),
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    match env::args().nth(1).as_deref() {
        Some("--check-runtime") => {
            let runtime = DockerRuntime::connect_from_env()?;
            runtime.check_engine().await?;
            println!("Local Docker Engine is reachable.");
            return Ok(());
        }
        Some("--help") | Some("-h") => {
            println!("Usage: elynfaahost-node-daemon [--check-runtime]\n\nWithout arguments, sends periodic panel heartbeats. --check-runtime verifies the configured local Docker Engine socket.");
            return Ok(());
        }
        Some(_) => return Err("unknown option; use --help".into()),
        None => {}
    }

    let config = read_config()?;
    let client = Client::builder().timeout(Duration::from_secs(10)).build()?;
    let endpoint = config
        .panel_url
        .join(&format!("api/v1/nodes/{}/heartbeat", config.node_id))?;
    let mut interval = time::interval(config.interval);
    interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);

    tracing::info!(node_id = %config.node_id, "node daemon started");
    loop {
        tokio::select! {
            _ = interval.tick() => {
                if let Err(error) = send_heartbeat(&client, &endpoint, &config.token).await {
                    tracing::warn!(%error, "panel heartbeat failed");
                }
            }
            signal = tokio::signal::ctrl_c() => {
                signal?;
                tracing::info!("node daemon shutting down");
                break;
            }
        }
    }
    Ok(())
}

async fn send_heartbeat(
    client: &Client,
    endpoint: &Url,
    token: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = client
        .post(endpoint.clone())
        .bearer_auth(token)
        .json(&HeartbeatRequest {
            protocol_version: 1,
        })
        .send()
        .await?;
    if response.status() == StatusCode::NO_CONTENT {
        return Ok(());
    }
    Err(format!("panel returned HTTP {}", response.status()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_allows_cleartext_loopback_urls() {
        let local = Url::parse("http://127.0.0.1:8080").expect("valid url");
        let localhost = Url::parse("http://localhost:8080").expect("valid url");
        let remote = Url::parse("http://panel.example.test").expect("valid url");
        let remote_tls = Url::parse("https://panel.example.test").expect("valid url");

        assert!(is_loopback(&local));
        assert!(is_loopback(&localhost));
        assert!(!is_loopback(&remote));
        assert!(!is_loopback(&remote_tls));
        assert!(validate_panel_url(&local).is_ok());
        assert!(validate_panel_url(&remote_tls).is_ok());
        assert!(validate_panel_url(&remote).is_err());
        assert!(validate_panel_url(&Url::parse("ftp://127.0.0.1").expect("valid url")).is_err());
        assert!(validate_panel_url(
            &Url::parse("https://user:secret@panel.test").expect("valid url")
        )
        .is_err());
    }
}
