use elynfaahost_node_daemon::runtime::{
    ContainerState, DockerRuntime, NodeCommand, NodeCommandAction, Runtime,
};
use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    env,
    net::IpAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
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
    metrics: Option<NodeMetrics>,
}

#[derive(Serialize)]
struct NodeMetrics {
    cpu_percent: f32,
    memory_total_bytes: u64,
    memory_used_bytes: u64,
    load_average: [f32; 3],
    uptime_seconds: u64,
}

#[derive(Default)]
struct MetricsCollector {
    previous_cpu: Option<(u64, u64)>,
}

impl MetricsCollector {
    fn collect(&mut self) -> Result<NodeMetrics, Box<dyn std::error::Error + Send + Sync>> {
        let stat = std::fs::read_to_string("/proc/stat")?;
        let cpu = parse_cpu_totals(&stat)?;
        let cpu_percent = self
            .previous_cpu
            .map_or(0.0, |previous| cpu_percent(previous, cpu));
        self.previous_cpu = Some(cpu);
        let meminfo = std::fs::read_to_string("/proc/meminfo")?;
        let mut memory_total_bytes = 0;
        let mut memory_available_bytes = 0;
        for line in meminfo.lines() {
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let bytes = value
                .split_whitespace()
                .next()
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or(0)
                .saturating_mul(1024);
            match key {
                "MemTotal" => memory_total_bytes = bytes,
                "MemAvailable" => memory_available_bytes = bytes,
                _ => {}
            }
        }
        let loads = std::fs::read_to_string("/proc/loadavg")?;
        let load_values = loads
            .split_whitespace()
            .take(3)
            .map(str::parse::<f32>)
            .collect::<Result<Vec<_>, _>>()?;
        if load_values.len() != 3 {
            return Err("invalid node load average".into());
        }
        let load_average = [load_values[0], load_values[1], load_values[2]];
        let uptime_seconds = std::fs::read_to_string("/proc/uptime")?
            .split_whitespace()
            .next()
            .and_then(|value| value.parse::<f64>().ok())
            .unwrap_or(0.0) as u64;
        if memory_total_bytes == 0 {
            return Err("could not read node memory metrics".into());
        }
        Ok(NodeMetrics {
            cpu_percent,
            memory_total_bytes,
            memory_used_bytes: memory_total_bytes.saturating_sub(memory_available_bytes),
            load_average,
            uptime_seconds,
        })
    }
}

fn parse_cpu_totals(stat: &str) -> Result<(u64, u64), Box<dyn std::error::Error + Send + Sync>> {
    let line = stat.lines().next().ok_or("missing aggregate CPU stats")?;
    let values = line
        .split_whitespace()
        .skip(1)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    if values.len() < 4 {
        return Err("invalid aggregate CPU stats".into());
    }
    let total = values.iter().copied().sum();
    let idle = values[3].saturating_add(values.get(4).copied().unwrap_or(0));
    Ok((total, idle))
}

fn cpu_percent(previous: (u64, u64), current: (u64, u64)) -> f32 {
    let total = current.0.saturating_sub(previous.0);
    let idle = current.1.saturating_sub(previous.1);
    if total == 0 {
        0.0
    } else {
        (100.0 * total.saturating_sub(idle) as f64 / total as f64) as f32
    }
}

#[derive(Serialize)]
struct CommandResultRequest<'a> {
    succeeded: bool,
    error: Option<&'a str>,
    output: Option<&'a serde_json::Value>,
}

#[derive(Deserialize)]
struct ConsoleServer {
    server_id: Uuid,
}

#[derive(Serialize)]
struct ConsoleBatch {
    lines: Vec<ConsoleLine>,
}

#[derive(Serialize)]
struct ConsoleLine {
    stream: String,
    line: String,
}

#[derive(Serialize)]
struct ContainerMetricsBatch {
    cpu_percent: f32,
    memory_bytes: u64,
    network_rx_bytes: u64,
    network_tx_bytes: u64,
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
    let console_servers_endpoint = config
        .panel_url
        .join(&format!("api/v1/nodes/{}/console/servers", config.node_id))?;
    let mut console_interval = time::interval(Duration::from_secs(2));
    console_interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let mut seen_console_lines: HashMap<Uuid, Vec<String>> = HashMap::new();
    let mut metrics_collector = MetricsCollector::default();
    let mut server_metrics_interval = time::interval(Duration::from_secs(30));
    server_metrics_interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);
    let mut interval = time::interval(config.interval);
    interval.set_missed_tick_behavior(time::MissedTickBehavior::Delay);

    tracing::info!(node_id = %config.node_id, "node daemon started");
    loop {
        tokio::select! {
            _ = interval.tick() => {
                let metrics = metrics_collector.collect().ok();
                if let Err(error) = send_heartbeat(&client, &endpoint, &config.token, metrics).await {
                    tracing::warn!(%error, "panel heartbeat failed");
                    continue;
                }
                if let Err(error) = poll_and_run_command(&client, &commands_endpoint, &config.token).await {
                    tracing::warn!(%error, "node command polling failed");
                }
            }
            _ = console_interval.tick() => {
                if let Err(error) = poll_console_logs(&client, &config.panel_url, &console_servers_endpoint, &config.token, config.node_id, &mut seen_console_lines).await {
                    tracing::debug!(%error, "console log poll failed");
                }
            }
            _ = server_metrics_interval.tick() => {
                if let Err(error) = poll_server_metrics(&client, &config.panel_url, &console_servers_endpoint, &config.token, config.node_id).await {
                    tracing::debug!(%error, "server metrics poll failed");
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

async fn poll_server_metrics(
    client: &Client,
    panel_url: &Url,
    servers_endpoint: &Url,
    token: &str,
    node_id: Uuid,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = client
        .get(servers_endpoint.clone())
        .bearer_auth(token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(format!(
            "panel returned HTTP {} for metrics server list",
            response.status()
        )
        .into());
    }
    let servers = response.json::<Vec<ConsoleServer>>().await?;
    if servers.is_empty() {
        return Ok(());
    }
    let runtime = DockerRuntime::connect_from_env()?;
    for server in servers {
        let metrics = match runtime.container_metrics(server.server_id).await {
            Ok(metrics) => metrics,
            Err(error) => {
                tracing::debug!(server_id = %server.server_id, %error, "could not read server metrics");
                continue;
            }
        };
        let endpoint = panel_url.join(&format!(
            "api/v1/nodes/{node_id}/servers/{}/metrics",
            server.server_id
        ))?;
        let response = client
            .post(endpoint)
            .bearer_auth(token)
            .json(&ContainerMetricsBatch {
                cpu_percent: metrics.cpu_percent,
                memory_bytes: metrics.memory_bytes,
                network_rx_bytes: metrics.network_rx_bytes,
                network_tx_bytes: metrics.network_tx_bytes,
            })
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(format!(
                "panel returned HTTP {} for server metrics",
                response.status()
            )
            .into());
        }
    }
    Ok(())
}

async fn poll_console_logs(
    client: &Client,
    panel_url: &Url,
    servers_endpoint: &Url,
    token: &str,
    node_id: Uuid,
    seen: &mut HashMap<Uuid, Vec<String>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = client
        .get(servers_endpoint.clone())
        .bearer_auth(token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(format!(
            "panel returned HTTP {} for console server list",
            response.status()
        )
        .into());
    }
    let servers = response.json::<Vec<ConsoleServer>>().await?;
    let runtime = DockerRuntime::connect_from_env()?;
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .saturating_sub(5)
        .min(i32::MAX as u64) as i32;
    for server in servers {
        let logs = match runtime.console_logs(server.server_id, since).await {
            Ok(lines) => lines,
            Err(error) => {
                tracing::debug!(server_id = %server.server_id, %error, "could not read server console");
                continue;
            }
        };
        let recent = seen.entry(server.server_id).or_default();
        let mut fresh = Vec::new();
        for (stream, line) in logs {
            if recent.contains(&line) {
                continue;
            }
            recent.push(line.clone());
            if recent.len() > 128 {
                recent.remove(0);
            }
            fresh.push(ConsoleLine { stream, line });
        }
        if fresh.is_empty() {
            continue;
        }
        let endpoint = panel_url.join(&format!(
            "api/v1/nodes/{node_id}/servers/{}/console",
            server.server_id
        ))?;
        let result = client
            .post(endpoint)
            .bearer_auth(token)
            .json(&ConsoleBatch { lines: fresh })
            .send()
            .await?;
        if !result.status().is_success() {
            return Err(format!("panel returned HTTP {} for console logs", result.status()).into());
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

    let result = if matches!(
        command.action,
        NodeCommandAction::FileList
            | NodeCommandAction::FileRead
            | NodeCommandAction::FileWrite
            | NodeCommandAction::FileMkdir
            | NodeCommandAction::FileDelete
            | NodeCommandAction::FileDownload
            | NodeCommandAction::FileUpload
            | NodeCommandAction::FileRename
            | NodeCommandAction::FileMove
            | NodeCommandAction::FileCopy
            | NodeCommandAction::FileArchive
            | NodeCommandAction::FileExtract
    ) {
        run_file_command(&command).await
    } else {
        let runtime = DockerRuntime::connect_from_env()?;
        run_command(&runtime, &command).await.map(|()| None)
    };
    let (succeeded, error, output) = match result {
        Ok(output) => (true, None, output),
        Err(error) => (false, Some(error.to_string()), None),
    };
    let result_endpoint = command_result_url(endpoint, command.command_id)?;
    let response = client
        .post(result_endpoint)
        .bearer_auth(token)
        .json(&CommandResultRequest {
            succeeded,
            error: error.as_deref(),
            output: output.as_ref(),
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

async fn run_file_command(
    command: &NodeCommand,
) -> Result<Option<serde_json::Value>, Box<dyn std::error::Error + Send + Sync>> {
    let root = env::var_os("ELYNS_SERVER_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/var/lib/elynfaahost/servers"));
    let backup_root = env::var_os("ELYNS_BACKUP_ROOT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("/var/lib/elynfaahost/backups"));
    let files = elynfaahost_node_daemon::files::ServerFiles::new(&root, command.server_id)
        .map_err(|_| elynfaahost_node_daemon::runtime::RuntimeError::DataDirectory)?;
    let backups =
        elynfaahost_node_daemon::files::ServerBackups::new(&backup_root, command.server_id)
            .map_err(|_| elynfaahost_node_daemon::runtime::RuntimeError::DataDirectory)?;
    let path = command.file_path.as_deref().ok_or(
        elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
            "file operation path is missing",
        ),
    )?;
    match command.action {
        NodeCommandAction::FileList if path == ".elyn_backups" => Ok(Some(serde_json::to_value(
            backups
                .list()
                .map_err(|_| {
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "list server backups",
                    )
                })?
                .into_iter()
                .map(|backup| elynfaahost_node_daemon::files::FileEntry {
                    name: format!("{}.tar", backup.id),
                    kind: "file",
                    size_bytes: backup.size_bytes,
                })
                .collect::<Vec<_>>(),
        )?)),
        NodeCommandAction::FileList => Ok(Some(serde_json::to_value(files.list(path).map_err(
            |_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed("list server files")
            },
        )?)?)),
        NodeCommandAction::FileRead => {
            Ok(Some(serde_json::json!({"content": files.read_text(path)
            .map_err(|_| elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed("read server file"))?})))
        }
        NodeCommandAction::FileWrite => {
            let content = command.file_content.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "file write content is missing",
                ),
            )?;
            files.write_text(path, content).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed("write server file")
            })?;
            Ok(Some(serde_json::json!({"written": true})))
        }
        NodeCommandAction::FileMkdir => {
            files.create_directory(path).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "create server directory",
                )
            })?;
            Ok(Some(serde_json::json!({"created": true})))
        }
        NodeCommandAction::FileDelete => {
            if let Some(id) = path
                .strip_prefix(".elyn_backups/")
                .and_then(|name| name.strip_suffix(".tar"))
            {
                backups.delete(id).map_err(|_| {
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "delete server backup",
                    )
                })?;
                return Ok(Some(serde_json::json!({"deleted": true})));
            }
            files.delete(path).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "delete server file",
                )
            })?;
            Ok(Some(serde_json::json!({"deleted": true})))
        }
        NodeCommandAction::FileDownload => {
            use base64::Engine;
            let bytes = files.read_bytes(path).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "download server file",
                )
            })?;
            Ok(Some(
                serde_json::json!({"content_base64": base64::engine::general_purpose::STANDARD.encode(bytes)}),
            ))
        }
        NodeCommandAction::FileUpload => {
            use base64::Engine;
            let encoded = command.file_content_base64.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "file upload content is missing",
                ),
            )?;
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded)
                .map_err(|_| {
                    elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                        "invalid base64 file content",
                    )
                })?;
            files.write_bytes(path, &bytes).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "upload server file",
                )
            })?;
            Ok(Some(
                serde_json::json!({"written": true, "size_bytes": bytes.len()}),
            ))
        }
        NodeCommandAction::FileRename | NodeCommandAction::FileMove => {
            let destination = command.file_destination.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "file destination is missing",
                ),
            )?;
            files.rename_or_move(path, destination).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed("move server file")
            })?;
            Ok(Some(serde_json::json!({"moved": true})))
        }
        NodeCommandAction::FileCopy => {
            let destination = command.file_destination.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "file destination is missing",
                ),
            )?;
            files.copy_file(path, destination).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed("copy server file")
            })?;
            Ok(Some(serde_json::json!({"copied": true})))
        }
        NodeCommandAction::FileArchive => {
            let destination = command.file_destination.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "archive destination is missing",
                ),
            )?;
            if let Some(spec) = destination.strip_prefix("backup:") {
                let mut parts = spec.split(':');
                let id = parts.next().unwrap_or_default();
                let retention_count =
                    parts
                        .next()
                        .map(str::parse::<usize>)
                        .transpose()
                        .map_err(|_| {
                            elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                                "invalid backup retention count",
                            )
                        })?;
                if parts.next().is_some()
                    || retention_count.is_some_and(|count| !(1..=100).contains(&count))
                {
                    return Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                        "invalid backup retention count",
                    )
                    .into());
                }
                let backup = backups.create(&files, id).map_err(|_| {
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "create server backup",
                    )
                })?;
                if let Some(retention_count) = retention_count {
                    backups.prune(retention_count, id).map_err(|_| {
                        elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                            "apply server backup retention",
                        )
                    })?;
                }
                return Ok(Some(serde_json::to_value(backup)?));
            }
            files.create_archive(path, destination).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "create server archive",
                )
            })?;
            Ok(Some(serde_json::json!({"archived": true})))
        }
        NodeCommandAction::FileExtract => {
            let destination = command.file_destination.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "extract destination is missing",
                ),
            )?;
            if let Some(id) = path
                .strip_prefix(".elyn_backups/")
                .and_then(|name| name.strip_suffix(".tar"))
            {
                backups.restore(&files, id).map_err(|_| {
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "restore server backup",
                    )
                })?;
                return Ok(Some(serde_json::json!({"restored": true})));
            }
            files.extract_archive(path, destination).map_err(|_| {
                elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                    "extract server archive",
                )
            })?;
            Ok(Some(serde_json::json!({"extracted": true})))
        }
        _ => Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
            "not a file operation",
        )
        .into()),
    }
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
    let current = if matches!(
        command.action,
        NodeCommandAction::Create | NodeCommandAction::Delete
    ) {
        ContainerState::Unknown
    } else {
        runtime.inspect(command.server_id).await?
    };
    match command.action {
        NodeCommandAction::FileList
        | NodeCommandAction::FileRead
        | NodeCommandAction::FileWrite
        | NodeCommandAction::FileMkdir
        | NodeCommandAction::FileDelete
        | NodeCommandAction::FileDownload
        | NodeCommandAction::FileUpload
        | NodeCommandAction::FileRename
        | NodeCommandAction::FileMove
        | NodeCommandAction::FileCopy
        | NodeCommandAction::FileArchive
        | NodeCommandAction::FileExtract => {
            Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                "file commands use the file handler",
            )
            .into())
        }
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
        NodeCommandAction::Delete => {
            runtime.remove(command.server_id, true).await?;
            let server_root = env::var_os("ELYNS_SERVER_ROOT")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("/var/lib/elynfaahost/servers"));
            let backup_root = env::var_os("ELYNS_BACKUP_ROOT")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from("/var/lib/elynfaahost/backups"));
            elynfaahost_node_daemon::files::remove_server_storage(&server_root, command.server_id)
                .map_err(|_| elynfaahost_node_daemon::runtime::RuntimeError::DataDirectory)?;
            elynfaahost_node_daemon::files::remove_server_storage(&backup_root, command.server_id)
                .map_err(|_| elynfaahost_node_daemon::runtime::RuntimeError::DataDirectory)?;
            Ok(())
        }
        NodeCommandAction::SendInput => {
            if current != ContainerState::Running {
                return Err(
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "server is not running",
                    )
                    .into(),
                );
            }
            let input = command.input.as_deref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "console input command is empty",
                ),
            )?;
            if input.is_empty() || input.len() > 1024 || input.chars().any(char::is_control) {
                return Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "console input command is invalid",
                )
                .into());
            }
            runtime.send_input(command.server_id, input).await?;
            Ok(())
        }
        NodeCommandAction::Reconfigure => {
            let spec = command.spec.as_ref().ok_or(
                elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "reconfigure command is missing its specification",
                ),
            )?;
            if spec.id != command.server_id {
                return Err(elynfaahost_node_daemon::runtime::RuntimeError::InvalidSpec(
                    "reconfigure command server ID does not match its specification",
                )
                .into());
            }
            if current == ContainerState::Running {
                return Err(
                    elynfaahost_node_daemon::runtime::RuntimeError::OperationFailed(
                        "cannot reconfigure a running server",
                    )
                    .into(),
                );
            }
            if !matches!(current, ContainerState::Unknown) {
                runtime.remove(command.server_id, false).await?;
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
    metrics: Option<NodeMetrics>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let response = client
        .post(endpoint.clone())
        .bearer_auth(token)
        .json(&HeartbeatRequest {
            protocol_version: 1,
            metrics,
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

    #[test]
    fn cpu_metrics_use_busy_tick_delta() {
        let previous = parse_cpu_totals("cpu 100 0 50 700 10 0 0 0\n").unwrap();
        let current = parse_cpu_totals("cpu 160 0 80 780 20 0 0 0\n").unwrap();
        assert!((cpu_percent(previous, current) - 50.0).abs() < 0.01);
    }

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

        async fn send_input(
            &self,
            _id: Uuid,
            _input: &str,
        ) -> Result<(), elynfaahost_node_daemon::runtime::RuntimeError> {
            Ok(())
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
            input: None,
            file_path: None,
            file_content: None,
            file_content_base64: None,
            file_destination: None,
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
            input: None,
            file_path: None,
            file_content: None,
            file_content_base64: None,
            file_destination: None,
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
            input: None,
            file_path: None,
            file_content: None,
            file_content_base64: None,
            file_destination: None,
        };
        run_command(&create_runtime, &create_command)
            .await
            .expect("valid create command should reach the runtime");
        assert_eq!(create_runtime.creates.load(Ordering::SeqCst), 1);
    }
}
