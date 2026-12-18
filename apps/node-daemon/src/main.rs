use elynfaahost_node_daemon::runtime::{
    ContainerState, DockerRuntime, NodeCommand, NodeCommandAction, Runtime,
};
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

#[derive(Serialize)]
struct CommandResultRequest<'a> {
    succeeded: bool,
    error: Option<&'a str>,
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
    let commands_endpoint = config
        .panel_url
        .join(&format!("api/v1/nodes/{}/commands", config.node_id))?;
    let mut interval = time::interval(config.interval);
    interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);

    tracing::info!(node_id = %config.node_id, "node daemon started");
    loop {
        tokio::select! {
            _ = interval.tick() => {
                if let Err(error) = send_heartbeat(&client, &endpoint, &config.token).await {
                    tracing::warn!(%error, "panel heartbeat failed");
                    continue;
                }
                if let Err(error) = poll_and_run_command(&client, &commands_endpoint, &config.token).await {
                    tracing::warn!(%error, "node command polling failed");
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

async fn poll_and_run_command(
    client: &Client,
    endpoint: &Url,
    token: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = client
        .get(endpoint.clone())
        .bearer_auth(token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(format!("panel returned HTTP {}", response.status()).into());
    }
    let commands = response.json::<Vec<NodeCommand>>().await?;
    let Some(command) = commands.into_iter().next() else {
        return Ok(());
    };

    let runtime = DockerRuntime::connect_from_env()?;
    let result = run_command(&runtime, &command).await;
    let (succeeded, error) = match result {
        Ok(()) => (true, None),
        Err(error) => (false, Some(error.to_string())),
    };
    let result_endpoint = command_result_url(endpoint, command.command_id)?;
    let response = client
        .post(result_endpoint)
        .bearer_auth(token)
        .json(&CommandResultRequest {
            succeeded,
            error: error.as_deref(),
        })
        .send()
        .await?;
    if response.status() != StatusCode::NO_CONTENT {
        return Err(format!(
            "panel returned HTTP {} for command result",
            response.status()
        )
        .into());
    }
    Ok(())
}

fn command_result_url(endpoint: &Url, command_id: Uuid) -> Result<Url, &'static str> {
    let mut result_endpoint = endpoint.clone();
    result_endpoint
        .path_segments_mut()
        .map_err(|_| "panel URL cannot accept a command result path")?
        .push(&command_id.to_string())
        .push("result");
    Ok(result_endpoint)
}

async fn run_command(
    runtime: &dyn Runtime,
    command: &NodeCommand,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let current = if matches!(command.action, NodeCommandAction::Create) {
        ContainerState::Unknown
    } else {
        runtime.inspect(command.server_id).await?
    };
    match command.action {
        NodeCommandAction::Create => {
            let spec = command.spec.as_ref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "create command is missing its specification",
                ),
            )?;
            if spec.id != command.server_id {
                return Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "create command server ID does not match its specification",
                )
                .into());
            }
            runtime.create(spec).await?;
            Ok(())
        }
        NodeCommandAction::Start if current == ContainerState::Running => Ok(()),
        NodeCommandAction::Start => runtime.start(command.server_id).await.map_err(Into::into),
        NodeCommandAction::Stop
            if matches!(current, ContainerState::Exited | ContainerState::Dead) =>
        {
            Ok(())
        }
        NodeCommandAction::Stop => runtime.stop(command.server_id).await.map_err(Into::into),
        NodeCommandAction::Restart => {
            if current == ContainerState::Running {
                runtime.stop(command.server_id).await?;
            }
            runtime.start(command.server_id).await.map_err(Into::into)
        }
        NodeCommandAction::Kill
            if matches!(current, ContainerState::Exited | ContainerState::Dead) =>
        {
            Ok(())
        }
        NodeCommandAction::Kill => runtime.kill(command.server_id).await.map_err(Into::into),
    }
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct MockRuntime {
        state: ContainerState,
        creates: AtomicUsize,
        starts: AtomicUsize,
        stops: AtomicUsize,
        kills: AtomicUsize,
    }

    #[async_trait::async_trait]
    impl Runtime for MockRuntime {
        async fn check_engine(&self) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            Ok(())
        }

        async fn create(
            &self,
            _spec: &elynfaahost_node_daemon::runtime::ContainerSpec,
        ) -> Result<String, elynfaahost_node_daemon::runtime::RuntimeError> {
            self.creates.fetch_add(1, Ordering::SeqCst);
            Ok(String::new())
        }

        async fn start(
            &self,
            _id: Uuid,
        ) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            self.starts.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        async fn stop(
            &self,
            _id: Uuid,
        ) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            self.stops.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        async fn kill(
            &self,
            _id: Uuid,
        ) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            self.kills.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        async fn remove(
            &self,
            _id: Uuid,
            _force: bool,
        ) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            Ok(())
        }

        async fn inspect(
            &self,
            _id: Uuid,
        ) -> Result<ContainerState, elynfaahost_node_daemon::runtime::RuntimeError> {
            Ok(self.state)
        }
    }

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

    #[test]
    fn command_result_url_keeps_commands_path() {
        let endpoint = Url::parse("https://panel.example.test/api/v1/nodes/node-id/commands")
            .expect("valid endpoint");
        let command_id = Uuid::new_v4();
        let result = command_result_url(&endpoint, command_id).expect("result endpoint");
        assert_eq!(
            result.path(),
            format!("/api/v1/nodes/node-id/commands/{command_id}/result")
        );
    }

    #[tokio::test]
    async fn lifecycle_commands_are_safe_to_retry() {
        let running = MockRuntime {
            state: ContainerState::Running,
            creates: AtomicUsize::new(0),
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
            kills: AtomicUsize::new(0),
        };
        let command = NodeCommand {
            command_id: Uuid::new_v4(),
            server_id: Uuid::new_v4(),
            action: NodeCommandAction::Start,
            spec: None,
        };
        run_command(&running, &command)
            .await
            .expect("starting an already running server should succeed");
        assert_eq!(running.starts.load(Ordering::SeqCst), 0);

        let exited = MockRuntime {
            state: ContainerState::Exited,
            creates: AtomicUsize::new(0),
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
            kills: AtomicUsize::new(0),
        };
        let command = NodeCommand {
            command_id: Uuid::new_v4(),
            server_id: Uuid::new_v4(),
            action: NodeCommandAction::Stop,
            spec: None,
        };
        run_command(&exited, &command)
            .await
            .expect("stopping an exited server should succeed");
        assert_eq!(exited.stops.load(Ordering::SeqCst), 0);

        let create_runtime = MockRuntime {
            state: ContainerState::Unknown,
            creates: AtomicUsize::new(0),
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
            kills: AtomicUsize::new(0),
        };
        let server_id = Uuid::new_v4();
        let create_command = NodeCommand {
            command_id: Uuid::new_v4(),
            server_id,
            action: NodeCommandAction::Create,
            spec: Some(elynfaahost_node_daemon::runtime::ContainerSpec {
                id: server_id,
                image: "ghcr.io/example/game:1".to_owned(),
                memory_bytes: 512 * 1024 * 1024,
                cpu_millis: 1000,
                process_limit: 256,
                startup_command: Some("./start.sh".to_owned()),
                environment: Default::default(),
                ports: vec![],
            }),
        };
        run_command(&create_runtime, &create_command)
            .await
            .expect("valid create command should reach the runtime");
        assert_eq!(create_runtime.creates.load(Ordering::SeqCst), 1);
    }
}
