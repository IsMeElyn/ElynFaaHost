use async_trait::async_trait;
use bollard::{
    errors::Error as DockerError,
    models::{
        ContainerCreateBody, ContainerStateStatusEnum, HostConfig, Mount, MountBindOptions,
        MountBindOptionsPropagationEnum, MountType, NetworkCreateRequest, PortBinding,
        RestartPolicy, RestartPolicyNameEnum,
    },
    query_parameters::{
        AttachContainerOptionsBuilder, CreateImageOptionsBuilder, LogsOptionsBuilder,
        RemoveContainerOptionsBuilder, StatsOptionsBuilder,
    },
    Docker, API_DEFAULT_VERSION,
};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    net::IpAddr,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const SERVER_DATA_PATH: &str = "/home/container";
const MIN_MEMORY_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MEMORY_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
const MAX_STARTUP_BYTES: usize = 4096;
const MAX_ENV_VARS: usize = 128;
const MAX_PORTS: usize = 128;

#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct PortMapping {
    pub bind_address: IpAddr,
    pub host_port: u16,
    pub container_port: u16,
    pub protocol: Protocol,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ContainerSpec {
    pub id: Uuid,
    pub image: String,
    pub memory_bytes: u64,
    pub cpu_millis: u32,
    pub process_limit: u32,
    pub startup_command: Option<String>,
    pub environment: BTreeMap<String, String>,
    pub ports: Vec<PortMapping>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContainerMetrics {
    pub cpu_percent: f32,
    pub memory_bytes: u64,
    pub network_rx_bytes: u64,
    pub network_tx_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerState {
    Created,
    Running,
    Paused,
    Restarting,
    Stopping,
    Exited,
    Dead,
    Removing,
    Unknown,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeCommandAction {
    Create,
    Delete,
    Reconfigure,
    SendInput,
    FileList,
    FileRead,
    FileWrite,
    FileMkdir,
    FileDelete,
    FileDownload,
    FileUpload,
    FileRename,
    FileMove,
    FileCopy,
    FileArchive,
    FileExtract,
    Start,
    Stop,
    Restart,
    Kill,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NodeCommand {
    pub command_id: Uuid,
    pub server_id: Uuid,
    pub action: NodeCommandAction,
    pub spec: Option<ContainerSpec>,
    pub input: Option<String>,
    pub file_path: Option<String>,
    pub file_content: Option<String>,
    pub file_content_base64: Option<String>,
    pub file_destination: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeError {
    InvalidSpec(&'static str),
    InvalidConfiguration(&'static str),
    DataDirectory,
    EngineUnavailable,
    OperationFailed(&'static str),
    OperationFailedDetail(&'static str, String),
}

impl std::fmt::Display for RuntimeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidSpec(reason) => {
                write!(formatter, "invalid container specification: {reason}")
            }
            Self::InvalidConfiguration(reason) => {
                write!(formatter, "invalid runtime configuration: {reason}")
            }
            Self::DataDirectory => {
                formatter.write_str("server data directory is unavailable or unsafe")
            }
            Self::EngineUnavailable => formatter.write_str("local Docker Engine is unavailable"),
            Self::OperationFailed(operation) => {
                write!(formatter, "Docker operation failed: {operation}")
            }
            Self::OperationFailedDetail(operation, detail) => {
                write!(formatter, "Docker operation failed: {operation}: {detail}")
            }
        }
    }
}

impl std::error::Error for RuntimeError {}

#[async_trait]
pub trait Runtime: Send + Sync {
    async fn check_engine(&self) -> Result<(), RuntimeError>;
    async fn create(&self, spec: &ContainerSpec) -> Result<String, RuntimeError>;
    async fn start(&self, id: Uuid) -> Result<(), RuntimeError>;
    async fn stop(&self, id: Uuid) -> Result<(), RuntimeError>;
    async fn kill(&self, id: Uuid) -> Result<(), RuntimeError>;
    async fn remove(&self, id: Uuid, force: bool) -> Result<(), RuntimeError>;
    async fn inspect(&self, id: Uuid) -> Result<ContainerState, RuntimeError>;
    async fn send_input(&self, id: Uuid, input: &str) -> Result<(), RuntimeError>;
}

pub struct DockerRuntime {
    docker: Docker,
    server_root: PathBuf,
    container_user: String,
}

impl DockerRuntime {
    pub fn connect_from_env() -> Result<Self, RuntimeError> {
        let socket = std::env::var("ELYNS_DOCKER_SOCKET")
            .unwrap_or_else(|_| "/var/run/docker.sock".to_owned());
        let server_root = std::env::var_os("ELYNS_SERVER_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/var/lib/elynfaahost/servers"));
        let container_user =
            std::env::var("ELYNS_CONTAINER_UID_GID").unwrap_or_else(|_| "1000:1000".to_owned());
        validate_container_user(&container_user)?;
        let docker = Docker::connect_with_unix(&socket, 30, API_DEFAULT_VERSION)
            .map_err(|_| RuntimeError::EngineUnavailable)?;
        Ok(Self {
            docker,
            server_root,
            container_user,
        })
    }

    pub fn new(
        docker: Docker,
        server_root: PathBuf,
        container_user: String,
    ) -> Result<Self, RuntimeError> {
        validate_container_user(&container_user)?;
        Ok(Self {
            docker,
            server_root,
            container_user,
        })
    }

    pub async fn console_logs(
        &self,
        id: Uuid,
        since: i32,
    ) -> Result<Vec<(String, String)>, RuntimeError> {
        use futures_util::StreamExt;
        let options = LogsOptionsBuilder::default()
            .follow(false)
            .stdout(true)
            .stderr(true)
            .since(since)
            .timestamps(true)
            .tail("100")
            .build();
        let mut stream = self.docker.logs(&container_name(id), Some(options));
        let mut output = Vec::new();
        while let Some(item) = stream.next().await {
            let item = item.map_err(|_| RuntimeError::OperationFailed("read container logs"))?;
            let (kind, bytes) = match item {
                bollard::container::LogOutput::StdOut { message } => ("stdout", message),
                bollard::container::LogOutput::StdErr { message } => ("stderr", message),
                bollard::container::LogOutput::Console { message } => ("stdout", message),
                bollard::container::LogOutput::StdIn { .. } => continue,
            };
            for line in String::from_utf8_lossy(&bytes).lines() {
                if output.len() == 64 {
                    return Ok(output);
                }
                output.push((kind.to_owned(), line.chars().take(4096).collect()));
            }
        }
        Ok(output)
    }

    pub async fn send_console_input(&self, id: Uuid, input: &str) -> Result<(), RuntimeError> {
        use tokio::io::AsyncWriteExt;
        let options = AttachContainerOptionsBuilder::default()
            .stdin(true)
            .stdout(false)
            .stderr(false)
            .stream(true)
            .logs(false)
            .build();
        let mut attached = self
            .docker
            .attach_container(&container_name(id), Some(options))
            .await
            .map_err(|_| RuntimeError::OperationFailed("attach container input"))?;
        attached
            .input
            .write_all(input.as_bytes())
            .await
            .map_err(|_| RuntimeError::OperationFailed("write container input"))?;
        attached
            .input
            .write_all(b"\n")
            .await
            .map_err(|_| RuntimeError::OperationFailed("write container input"))?;
        attached
            .input
            .flush()
            .await
            .map_err(|_| RuntimeError::OperationFailed("flush container input"))
    }

    pub async fn container_metrics(&self, id: Uuid) -> Result<ContainerMetrics, RuntimeError> {
        use futures_util::StreamExt;
        let options = StatsOptionsBuilder::default()
            .stream(false)
            .one_shot(true)
            .build();
        let mut stream = self.docker.stats(&container_name(id), Some(options));
        let stats = stream
            .next()
            .await
            .ok_or(RuntimeError::OperationFailed("read container metrics"))?
            .map_err(|_| RuntimeError::OperationFailed("read container metrics"))?;
        let cpu = stats.cpu_stats.as_ref();
        let previous_cpu = stats.precpu_stats.as_ref();
        let current_total = cpu
            .and_then(|value| value.cpu_usage.as_ref())
            .and_then(|value| value.total_usage)
            .unwrap_or(0);
        let previous_total = previous_cpu
            .and_then(|value| value.cpu_usage.as_ref())
            .and_then(|value| value.total_usage)
            .unwrap_or(0);
        let system_delta = cpu
            .and_then(|value| value.system_cpu_usage)
            .unwrap_or(0)
            .saturating_sub(
                previous_cpu
                    .and_then(|value| value.system_cpu_usage)
                    .unwrap_or(0),
            );
        let cpu_delta = current_total.saturating_sub(previous_total);
        let online_cpus = cpu.and_then(|value| value.online_cpus).unwrap_or(1).max(1);
        let cpu_percent = if system_delta == 0 {
            0.0
        } else {
            100.0 * cpu_delta as f32 / system_delta as f32 * online_cpus as f32
        };
        let memory = stats.memory_stats.as_ref();
        let usage = memory.and_then(|value| value.usage).unwrap_or(0);
        let cache = memory
            .and_then(|value| value.stats.as_ref())
            .and_then(|value| value.get("inactive_file").or_else(|| value.get("cache")))
            .copied()
            .unwrap_or(0);
        let memory_bytes = usage.saturating_sub(cache);
        let (network_rx_bytes, network_tx_bytes) = stats
            .networks
            .as_ref()
            .map(|networks| {
                networks.values().fold((0_u64, 0_u64), |(rx, tx), value| {
                    (
                        rx.saturating_add(value.rx_bytes.unwrap_or(0)),
                        tx.saturating_add(value.tx_bytes.unwrap_or(0)),
                    )
                })
            })
            .unwrap_or_default();
        Ok(ContainerMetrics {
            cpu_percent: cpu_percent.clamp(0.0, online_cpus as f32 * 100.0),
            memory_bytes,
            network_rx_bytes,
            network_tx_bytes,
        })
    }
}

fn server_data_dir(server_root: &Path, id: Uuid) -> Result<PathBuf, RuntimeError> {
    fs::create_dir_all(server_root).map_err(|_| RuntimeError::DataDirectory)?;
    let root = fs::canonicalize(server_root).map_err(|_| RuntimeError::DataDirectory)?;
    let root_metadata = fs::symlink_metadata(&root).map_err(|_| RuntimeError::DataDirectory)?;
    if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
        return Err(RuntimeError::DataDirectory);
    }

    let candidate = root.join(id.to_string());
    match fs::symlink_metadata(&candidate) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
            return Err(RuntimeError::DataDirectory);
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&candidate).map_err(|_| RuntimeError::DataDirectory)?;
        }
        Err(_) => return Err(RuntimeError::DataDirectory),
    }
    let canonical = fs::canonicalize(&candidate).map_err(|_| RuntimeError::DataDirectory)?;
    if !canonical.starts_with(&root) {
        return Err(RuntimeError::DataDirectory);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&canonical, fs::Permissions::from_mode(0o700))
            .map_err(|_| RuntimeError::DataDirectory)?;
    }
    Ok(canonical)
}

#[async_trait]
impl Runtime for DockerRuntime {
    async fn check_engine(&self) -> Result<(), RuntimeError> {
        self.docker
            .ping()
            .await
            .map(|_| ())
            .map_err(|_| RuntimeError::EngineUnavailable)
    }

    async fn create(&self, spec: &ContainerSpec) -> Result<String, RuntimeError> {
        validate_spec(spec)?;
        if let Ok(existing) = self
            .docker
            .inspect_container(&container_name(spec.id), None)
            .await
        {
            let labels = existing.config.and_then(|config| config.labels);
            let expected_id = spec.id.to_string();
            if labels.as_ref().is_some_and(|labels| {
                labels.get("io.elynfaahost.managed").map(String::as_str) == Some("true")
                    && labels.get("io.elynfaahost.server-id").map(String::as_str)
                        == Some(expected_id.as_str())
            }) {
                return existing
                    .id
                    .ok_or(RuntimeError::OperationFailed("inspect existing container"));
            }
            return Err(RuntimeError::OperationFailed(
                "container name is already in use",
            ));
        }
        if self
            .docker
            .inspect_image(
                &spec.image,
                None::<bollard::query_parameters::InspectImageOptions>,
            )
            .await
            .is_err()
        {
            self.docker
                .create_image(
                    Some(
                        CreateImageOptionsBuilder::default()
                            .from_image(&spec.image)
                            .build(),
                    ),
                    None,
                    None,
                )
                .try_for_each(|_| async { Ok(()) })
                .await
                .map_err(|error| {
                    RuntimeError::OperationFailedDetail(
                        "pull server image",
                        bounded_docker_error(&error.to_string()),
                    )
                })?;
        }
        let data_dir = server_data_dir(&self.server_root, spec.id)?;
        let network_name = network_name(spec.id);
        let labels = HashMap::from([
            ("io.elynfaahost.managed".to_owned(), "true".to_owned()),
            ("io.elynfaahost.server-id".to_owned(), spec.id.to_string()),
        ]);
        if self
            .docker
            .create_network(NetworkCreateRequest {
                name: network_name.clone(),
                driver: Some("bridge".to_owned()),
                internal: Some(false),
                attachable: Some(false),
                labels: Some(labels.clone()),
                ..Default::default()
            })
            .await
            .is_err()
        {
            let existing = self
                .docker
                .inspect_network(&network_name, None)
                .await
                .map_err(|_| RuntimeError::OperationFailed("create isolated server network"))?;
            let expected_id = spec.id.to_string();
            let matches_server = existing.labels.as_ref().is_some_and(|labels| {
                labels.get("io.elynfaahost.managed").map(String::as_str) == Some("true")
                    && labels.get("io.elynfaahost.server-id").map(String::as_str)
                        == Some(expected_id.as_str())
            });
            if !matches_server {
                return Err(RuntimeError::OperationFailed(
                    "network name is already in use",
                ));
            }
        }

        let body = container_body(spec, &data_dir, &network_name, &self.container_user)?;
        match self
            .docker
            .create_container(Some(container_options(spec.id)), body)
            .await
        {
            Ok(response) => Ok(response.id),
            Err(_) => {
                let _ = self.docker.remove_network(&network_name).await;
                Err(RuntimeError::OperationFailed("create container"))
            }
        }
    }

    async fn start(&self, id: Uuid) -> Result<(), RuntimeError> {
        self.docker
            .start_container(&container_name(id), None)
            .await
            .map(|_| ())
            .map_err(|_| RuntimeError::OperationFailed("start container"))
    }

    async fn stop(&self, id: Uuid) -> Result<(), RuntimeError> {
        self.docker
            .stop_container(&container_name(id), None)
            .await
            .map(|_| ())
            .map_err(|_| RuntimeError::OperationFailed("stop container"))
    }

    async fn kill(&self, id: Uuid) -> Result<(), RuntimeError> {
        self.docker
            .kill_container(&container_name(id), None)
            .await
            .map_err(|_| RuntimeError::OperationFailed("kill container"))
    }

    async fn remove(&self, id: Uuid, force: bool) -> Result<(), RuntimeError> {
        let options = RemoveContainerOptionsBuilder::default()
            .force(force)
            .v(false)
            .build();
        match self
            .docker
            .remove_container(&container_name(id), Some(options))
            .await
        {
            Ok(()) => {}
            Err(error) if is_docker_not_found(&error) => {}
            Err(_) => return Err(RuntimeError::OperationFailed("remove container")),
        }
        match self.docker.remove_network(&network_name(id)).await {
            Ok(()) => Ok(()),
            Err(error) if is_docker_not_found(&error) => Ok(()),
            Err(_) => Err(RuntimeError::OperationFailed("remove server network")),
        }
    }

    async fn inspect(&self, id: Uuid) -> Result<ContainerState, RuntimeError> {
        let container = self
            .docker
            .inspect_container(&container_name(id), None)
            .await
            .map_err(|_| RuntimeError::OperationFailed("inspect container"))?;
        let status = container.state.and_then(|state| state.status);
        Ok(match status {
            Some(ContainerStateStatusEnum::CREATED) => ContainerState::Created,
            Some(ContainerStateStatusEnum::RUNNING) => ContainerState::Running,
            Some(ContainerStateStatusEnum::PAUSED) => ContainerState::Paused,
            Some(ContainerStateStatusEnum::RESTARTING) => ContainerState::Restarting,
            Some(ContainerStateStatusEnum::STOPPING) => ContainerState::Stopping,
            Some(ContainerStateStatusEnum::EXITED | ContainerStateStatusEnum::STOPPED) => {
                ContainerState::Exited
            }
            Some(ContainerStateStatusEnum::DEAD) => ContainerState::Dead,
            Some(ContainerStateStatusEnum::REMOVING) => ContainerState::Removing,
            Some(ContainerStateStatusEnum::EMPTY) | None => ContainerState::Unknown,
        })
    }

    async fn send_input(&self, id: Uuid, input: &str) -> Result<(), RuntimeError> {
        self.send_console_input(id, input).await
    }
}

fn is_docker_not_found(error: &DockerError) -> bool {
    matches!(
        error,
        DockerError::DockerResponseServerError {
            status_code: 404,
            ..
        }
    )
}

fn bounded_docker_error(message: &str) -> String {
    let detail = message
        .chars()
        .filter(|character| !character.is_control())
        .take(400)
        .collect::<String>();
    if detail.is_empty() {
        "Docker Engine returned no error detail".to_owned()
    } else {
        detail
    }
}

fn container_options(id: Uuid) -> bollard::query_parameters::CreateContainerOptions {
    let name = container_name(id);
    bollard::query_parameters::CreateContainerOptionsBuilder::default()
        .name(&name)
        .build()
}

fn container_name(id: Uuid) -> String {
    format!("elynfaahost-{}", id.simple())
}

fn network_name(id: Uuid) -> String {
    format!("ehnet-{}", id.simple())
}

fn validate_container_user(value: &str) -> Result<(), RuntimeError> {
    let Some((uid, gid)) = value.split_once(':') else {
        return Err(RuntimeError::InvalidConfiguration(
            "container user must be UID:GID",
        ));
    };
    let uid = uid
        .parse::<u32>()
        .map_err(|_| RuntimeError::InvalidConfiguration("container UID must be numeric"))?;
    let gid = gid
        .parse::<u32>()
        .map_err(|_| RuntimeError::InvalidConfiguration("container GID must be numeric"))?;
    if uid == 0 || gid == 0 {
        return Err(RuntimeError::InvalidConfiguration(
            "game server containers cannot run as root",
        ));
    }
    Ok(())
}

fn validate_spec(spec: &ContainerSpec) -> Result<(), RuntimeError> {
    if !valid_image_reference(&spec.image) {
        return Err(RuntimeError::InvalidSpec("invalid image reference"));
    }
    if !(MIN_MEMORY_BYTES..=MAX_MEMORY_BYTES).contains(&spec.memory_bytes)
        || spec.memory_bytes > i64::MAX as u64
    {
        return Err(RuntimeError::InvalidSpec(
            "memory limit is outside the supported range",
        ));
    }
    if !(100..=64_000).contains(&spec.cpu_millis) {
        return Err(RuntimeError::InvalidSpec(
            "CPU limit must be between 100 and 64000 millicores",
        ));
    }
    if !(1..=65_535).contains(&spec.process_limit) {
        return Err(RuntimeError::InvalidSpec(
            "process limit is outside the supported range",
        ));
    }
    if spec.environment.len() > MAX_ENV_VARS {
        return Err(RuntimeError::InvalidSpec("too many environment variables"));
    }
    for (key, value) in &spec.environment {
        if !valid_environment_key(key) || value.contains('\0') || value.len() > 16 * 1024 {
            return Err(RuntimeError::InvalidSpec("invalid environment variable"));
        }
    }
    if spec
        .startup_command
        .as_ref()
        .is_some_and(|command| command.len() > MAX_STARTUP_BYTES || command.contains('\0'))
    {
        return Err(RuntimeError::InvalidSpec(
            "startup command is too long or invalid",
        ));
    }
    if spec.ports.len() > MAX_PORTS {
        return Err(RuntimeError::InvalidSpec("too many port mappings"));
    }
    let mut host_bindings = HashSet::new();
    for port in &spec.ports {
        if port.host_port == 0 || port.container_port == 0 {
            return Err(RuntimeError::InvalidSpec("port numbers must be nonzero"));
        }
        if !host_bindings.insert((port.bind_address, port.host_port, port.protocol)) {
            return Err(RuntimeError::InvalidSpec("duplicate host port mapping"));
        }
    }
    Ok(())
}

fn valid_image_reference(image: &str) -> bool {
    !image.is_empty()
        && image.len() <= 255
        && image.as_bytes()[0].is_ascii_alphanumeric()
        && image
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._:/@-".contains(&byte))
}

fn valid_environment_key(key: &str) -> bool {
    let mut bytes = key.bytes();
    matches!(bytes.next(), Some(b'A'..=b'Z') | Some(b'_'))
        && bytes.all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

fn container_body(
    spec: &ContainerSpec,
    data_dir: &Path,
    network_name: &str,
    container_user: &str,
) -> Result<ContainerCreateBody, RuntimeError> {
    validate_spec(spec)?;
    let mut exposed_ports = Vec::with_capacity(spec.ports.len());
    let mut port_bindings: HashMap<String, Option<Vec<PortBinding>>> = HashMap::new();
    for port in &spec.ports {
        let key = format!("{}/{}", port.container_port, port.protocol.as_str());
        exposed_ports.push(key.clone());
        port_bindings
            .entry(key)
            .or_default()
            .get_or_insert_with(Vec::new)
            .push(PortBinding {
                host_ip: Some(port.bind_address.to_string()),
                host_port: Some(port.host_port.to_string()),
            });
    }

    let mut environment: Vec<String> = spec
        .environment
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    environment.push(format!("HOME={SERVER_DATA_PATH}"));

    let mut tmpfs = HashMap::new();
    tmpfs.insert(
        "/tmp".to_owned(),
        "rw,nosuid,nodev,noexec,size=67108864".to_owned(),
    );
    let mut host_config = HostConfig {
        network_mode: Some(network_name.to_owned()),
        memory: Some(spec.memory_bytes as i64),
        memory_swap: Some(spec.memory_bytes as i64),
        nano_cpus: Some(i64::from(spec.cpu_millis) * 1_000_000),
        pids_limit: Some(i64::from(spec.process_limit)),
        cap_drop: Some(vec!["ALL".to_owned()]),
        security_opt: Some(vec!["no-new-privileges:true".to_owned()]),
        readonly_rootfs: Some(true),
        privileged: Some(false),
        init: Some(true),
        restart_policy: Some(RestartPolicy {
            name: Some(RestartPolicyNameEnum::NO),
            maximum_retry_count: None,
        }),
        publish_all_ports: Some(false),
        port_bindings: Some(port_bindings),
        tmpfs: Some(tmpfs),
        mounts: Some(vec![Mount {
            target: Some(SERVER_DATA_PATH.to_owned()),
            source: Some(data_dir.to_string_lossy().into_owned()),
            typ: Some(MountType::BIND),
            read_only: Some(false),
            bind_options: Some(MountBindOptions {
                propagation: Some(MountBindOptionsPropagationEnum::RPRIVATE),
                non_recursive: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }]),
        ..Default::default()
    };
    if spec.ports.is_empty() {
        host_config.port_bindings = None;
    }

    let labels = HashMap::from([
        ("io.elynfaahost.managed".to_owned(), "true".to_owned()),
        ("io.elynfaahost.server-id".to_owned(), spec.id.to_string()),
    ]);
    let (entrypoint, cmd) = match &spec.startup_command {
        Some(command) => (
            Some(vec!["/bin/sh".to_owned(), "-lc".to_owned()]),
            Some(vec![command.clone()]),
        ),
        None => (None, None),
    };
    Ok(ContainerCreateBody {
        image: Some(spec.image.clone()),
        user: Some(container_user.to_owned()),
        attach_stdin: Some(true),
        attach_stdout: Some(true),
        attach_stderr: Some(true),
        open_stdin: Some(true),
        stdin_once: Some(false),
        tty: Some(false),
        working_dir: Some(SERVER_DATA_PATH.to_owned()),
        entrypoint,
        cmd,
        env: Some(environment),
        exposed_ports: (!exposed_ports.is_empty()).then_some(exposed_ports),
        labels: Some(labels),
        host_config: Some(host_config),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bollard::models::MountType;
    use std::{net::Ipv4Addr, os::unix::fs::symlink};

    fn valid_spec() -> ContainerSpec {
        ContainerSpec {
            id: Uuid::new_v4(),
            image: "ghcr.io/example/game:1.2".to_owned(),
            memory_bytes: 1024 * 1024 * 1024,
            cpu_millis: 1500,
            process_limit: 256,
            startup_command: Some("./start.sh".to_owned()),
            environment: BTreeMap::from([("GAME_MODE".to_owned(), "survival".to_owned())]),
            ports: vec![PortMapping {
                bind_address: IpAddr::V4(Ipv4Addr::LOCALHOST),
                host_port: 25565,
                container_port: 25565,
                protocol: Protocol::Udp,
            }],
        }
    }

    #[test]
    fn container_configuration_enforces_isolation_and_resource_limits() {
        let spec = valid_spec();
        let data_dir = Path::new("/var/lib/elynfaahost/servers/test-id");
        let body = container_body(&spec, data_dir, "ehnet-test", "1000:1000")
            .expect("valid spec should build");
        assert_eq!(body.open_stdin, Some(true));
        assert_eq!(body.attach_stdin, Some(true));
        assert_eq!(body.stdin_once, Some(false));
        assert_eq!(body.tty, Some(false));
        let host = body.host_config.expect("host config");
        assert_eq!(body.user.as_deref(), Some("1000:1000"));
        assert_eq!(host.memory, Some(1024 * 1024 * 1024));
        assert_eq!(host.nano_cpus, Some(1_500_000_000));
        assert_eq!(host.pids_limit, Some(256));
        assert_eq!(host.network_mode.as_deref(), Some("ehnet-test"));
        assert_eq!(host.readonly_rootfs, Some(true));
        assert_eq!(host.privileged, Some(false));
        assert_eq!(host.cap_drop, Some(vec!["ALL".to_owned()]));
        assert_eq!(host.mounts.as_ref().unwrap().len(), 1);
        let mount = &host.mounts.as_ref().unwrap()[0];
        assert_eq!(mount.typ, Some(MountType::BIND));
        assert_eq!(mount.source.as_deref(), Some(data_dir.to_str().unwrap()));
        assert_eq!(mount.target.as_deref(), Some(SERVER_DATA_PATH));
        assert_eq!(
            host.port_bindings.as_ref().unwrap()["25565/udp"]
                .as_ref()
                .unwrap()[0]
                .host_ip
                .as_deref(),
            Some("127.0.0.1")
        );
        assert_eq!(
            body.entrypoint,
            Some(vec!["/bin/sh".to_owned(), "-lc".to_owned()])
        );
        assert_eq!(body.cmd, Some(vec!["./start.sh".to_owned()]));
    }

    #[test]
    fn validation_rejects_unsafe_or_unbounded_configuration() {
        let mut spec = valid_spec();
        spec.image = "--privileged".to_owned();
        assert!(matches!(
            validate_spec(&spec),
            Err(RuntimeError::InvalidSpec(_))
        ));

        let mut spec = valid_spec();
        spec.cpu_millis = 0;
        assert!(matches!(
            validate_spec(&spec),
            Err(RuntimeError::InvalidSpec(_))
        ));

        let mut spec = valid_spec();
        spec.environment
            .insert("BAD=KEY".to_owned(), "value".to_owned());
        assert!(matches!(
            validate_spec(&spec),
            Err(RuntimeError::InvalidSpec(_))
        ));

        assert!(matches!(
            validate_container_user("0:1000"),
            Err(RuntimeError::InvalidConfiguration(_))
        ));
    }

    #[test]
    fn docker_pull_error_detail_is_visible_and_bounded() {
        assert_eq!(bounded_docker_error("manifest unknown"), "manifest unknown");
        assert_eq!(bounded_docker_error("line\nfeed"), "linefeed");
        assert_eq!(bounded_docker_error("x".repeat(500).as_str()).len(), 400);
        assert_eq!(
            bounded_docker_error("\n\t"),
            "Docker Engine returned no error detail"
        );
    }

    #[test]
    fn data_directory_rejects_symlink_escape() {
        let temporary = tempfile::tempdir().expect("temporary directory");
        let root = temporary.path().join("servers");
        fs::create_dir_all(&root).expect("server root");
        let outside = temporary.path().join("outside");
        fs::create_dir(&outside).expect("outside directory");
        let id = Uuid::new_v4();
        symlink(&outside, root.join(id.to_string())).expect("directory symlink");

        assert_eq!(server_data_dir(&root, id), Err(RuntimeError::DataDirectory));
    }
}
