use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{
    mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions},
    sqlite::SqlitePoolOptions,
    Sqlite, SqlitePool, Transaction,
};
use std::{
    collections::HashMap,
    env,
    net::SocketAddr,
    str::FromStr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    server_database: Option<ServerDatabaseState>,
    bootstrap_token: Option<String>,
    console_events: tokio::sync::broadcast::Sender<ConsoleEvent>,
    console_tickets: Arc<Mutex<HashMap<String, (Uuid, Instant)>>>,
    login_failures: Arc<Mutex<HashMap<String, (u32, Instant)>>>,
}

#[derive(Clone)]
struct ServerDatabaseState {
    pool: MySqlPool,
    host: String,
    port: u16,
}

#[derive(Clone, Serialize)]
struct ConsoleEvent {
    server_id: Uuid,
    stream: String,
    line: String,
}
#[derive(Serialize)]
struct ConsoleTicket {
    ticket: String,
}
#[derive(Deserialize)]
struct ConsoleTicketQuery {
    ticket: String,
}
#[derive(Deserialize)]
struct ConsoleLogRequest {
    lines: Vec<ConsoleLogLine>,
}
#[derive(Deserialize)]
struct ConsoleLogLine {
    stream: String,
    line: String,
}
#[derive(Deserialize)]
struct ConsoleInputRequest {
    command: String,
}
#[derive(Deserialize)]
struct FileRequest {
    path: String,
}
#[derive(Deserialize)]
struct FileWriteRequest {
    path: String,
    content: String,
}
#[derive(Deserialize)]
struct FileUploadRequest {
    path: String,
    content_base64: String,
}
#[derive(Deserialize)]
struct FileTransferRequest {
    path: String,
    destination: String,
}
#[derive(Deserialize)]
struct BackupScheduleRequest {
    interval_hours: u16,
    retention_count: u8,
}
#[derive(Serialize)]
struct BackupScheduleResponse {
    interval_hours: u16,
    retention_count: u8,
    next_run_at: String,
    last_run_at: Option<String>,
    last_status: String,
}
#[derive(Deserialize)]
struct ServerMetricsRequest {
    cpu_percent: f32,
    memory_bytes: u64,
    network_rx_bytes: u64,
    network_tx_bytes: u64,
}
#[derive(Deserialize)]
struct MetricsRangeQuery {
    range: Option<String>,
}
#[derive(Serialize)]
struct ServerMetricPoint {
    sampled_at: String,
    cpu_percent: f32,
    memory_bytes: u64,
    network_rx_bytes: u64,
    network_tx_bytes: u64,
}
#[derive(Serialize)]
struct NodeMetricPoint {
    sampled_at: String,
    cpu_percent: f32,
    memory_total_bytes: u64,
    memory_used_bytes: u64,
    load_average: [f32; 3],
    uptime_seconds: u64,
}
#[derive(Serialize)]
struct ConsoleServer {
    server_id: Uuid,
}

#[derive(Serialize)]
struct HealthResponse {
    status: &'static str,
    database: &'static str,
}

#[derive(Deserialize)]
struct CreateNodeRequest {
    name: String,
}

#[derive(Deserialize)]
struct SetupAdminRequest {
    username: String,
    password: String,
}

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct AuthenticatedUser {
    id: String,
    username: String,
    role: String,
    #[serde(skip)]
    api_scopes: Option<Vec<String>>,
}

#[derive(Serialize)]
struct AuthStatus {
    setup_required: bool,
}

#[derive(Deserialize)]
struct CreateUserRequest {
    username: String,
    password: String,
    role: String,
}

#[derive(Deserialize)]
struct CreateApiTokenRequest {
    name: String,
    scopes: Vec<String>,
    expires_in_days: Option<u16>,
}
#[derive(Serialize)]
struct ApiTokenSummary {
    id: String,
    name: String,
    scopes: Vec<String>,
    expires_at: Option<String>,
    created_at: String,
}
#[derive(Serialize)]
struct CreatedApiToken {
    token: ApiTokenSummary,
    secret: String,
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    password: String,
}

#[derive(Deserialize)]
struct ChangeRoleRequest {
    role: String,
}

#[derive(Serialize)]
struct UserSummary {
    id: String,
    username: String,
    role: String,
    disabled: bool,
    created_at: String,
}

#[derive(Deserialize)]
struct ServerPermissionRequest {
    username: String,
    permission: String,
}

#[derive(Deserialize)]
struct AuditQuery {
    limit: Option<u16>,
}

#[derive(Serialize)]
struct AuditEvent {
    id: String,
    actor_username: Option<String>,
    action: String,
    resource_type: String,
    resource_id: Option<String>,
    created_at: String,
}

#[derive(Deserialize)]
struct HeartbeatRequest {
    protocol_version: u16,
    #[serde(default)]
    metrics: Option<NodeMetrics>,
}

#[derive(Clone, Deserialize, Serialize)]
struct NodeMetrics {
    cpu_percent: f32,
    memory_total_bytes: u64,
    memory_used_bytes: u64,
    load_average: [f32; 3],
    uptime_seconds: u64,
}

#[derive(Clone, Deserialize, Serialize)]
struct ServerMetrics {
    cpu_percent: f32,
    memory_bytes: u64,
    network_rx_bytes: u64,
    network_tx_bytes: u64,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum NodeCommandAction {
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

impl NodeCommandAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Delete => "delete",
            Self::Reconfigure => "reconfigure",
            Self::SendInput => "send_input",
            Self::FileList => "file_list",
            Self::FileRead => "file_read",
            Self::FileWrite => "file_write",
            Self::FileMkdir => "file_mkdir",
            Self::FileDelete => "file_delete",
            Self::FileDownload => "file_download",
            Self::FileUpload => "file_upload",
            Self::FileRename => "file_rename",
            Self::FileMove => "file_move",
            Self::FileCopy => "file_copy",
            Self::FileArchive => "file_archive",
            Self::FileExtract => "file_extract",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Kill => "kill",
        }
    }
}

#[derive(Deserialize, Serialize)]
struct CreateContainerSpec {
    id: Uuid,
    image: String,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
}

#[derive(Clone, Deserialize, Serialize)]
struct CreatePortMapping {
    bind_address: std::net::IpAddr,
    host_port: u16,
    container_port: u16,
    protocol: CreateProtocol,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum CreateProtocol {
    Tcp,
    Udp,
}

#[derive(Serialize)]
struct CommandResponse {
    command_id: Uuid,
}

#[derive(Serialize)]
struct CommandStatusResponse {
    command_id: Uuid,
    server_id: Uuid,
    action: String,
    status: String,
    error: Option<String>,
    created_at: String,
    completed_at: Option<String>,
    result: Option<serde_json::Value>,
}

#[derive(Serialize)]
struct NodeCommand {
    command_id: Uuid,
    server_id: Uuid,
    action: NodeCommandAction,
    spec: Option<CreateContainerSpec>,
    input: Option<String>,
    file_path: Option<String>,
    file_content: Option<String>,
    file_content_base64: Option<String>,
    file_destination: Option<String>,
}

#[derive(Deserialize)]
struct CommandResultRequest {
    succeeded: bool,
    error: Option<String>,
    output: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct CreateServerRequest {
    #[serde(default)]
    template_id: Option<Uuid>,
    node_id: Uuid,
    name: String,
    image: String,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
}

#[derive(Deserialize)]
struct TemplateRequest {
    name: String,
    description: String,
    image: String,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    supported_versions: Vec<String>,
}

#[derive(Serialize)]
struct ServerTemplate {
    id: Uuid,
    name: String,
    description: String,
    image: String,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    supported_versions: Vec<String>,
    is_builtin: bool,
}

#[derive(Serialize)]
struct ServerDatabaseResponse {
    id: Uuid,
    database_name: String,
    database_user: String,
    host: String,
    port: u16,
    created_at: String,
}

#[derive(Serialize)]
struct CreatedServerDatabaseResponse {
    database: ServerDatabaseResponse,
    password: String,
}

#[derive(Deserialize)]
struct UpdateServerConfigRequest {
    image: String,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ServerPowerAction {
    Start,
    Stop,
    Restart,
    Kill,
}

impl ServerPowerAction {
    fn as_command(self) -> NodeCommandAction {
        match self {
            Self::Start => NodeCommandAction::Start,
            Self::Stop => NodeCommandAction::Stop,
            Self::Restart => NodeCommandAction::Restart,
            Self::Kill => NodeCommandAction::Kill,
        }
    }

    fn status(self) -> &'static str {
        match self {
            Self::Start => "starting",
            Self::Stop | Self::Kill => "stopping",
            Self::Restart => "restarting",
        }
    }
}

#[derive(Deserialize)]
struct ServerPowerRequest {
    action: ServerPowerAction,
}

#[derive(Serialize)]
struct ServerSummary {
    id: Uuid,
    node_id: Uuid,
    name: String,
    image: String,
    status: String,
    memory_bytes: u64,
    cpu_millis: u32,
    process_limit: u32,
    last_error: Option<String>,
    last_command_id: Option<Uuid>,
    created_at: String,
    updated_at: String,
    metrics: Option<ServerMetrics>,
}

#[derive(Serialize)]
struct ServerDetail {
    #[serde(flatten)]
    summary: ServerSummary,
    template_id: Option<Uuid>,
    startup_command: Option<String>,
    environment: std::collections::BTreeMap<String, String>,
    ports: Vec<CreatePortMapping>,
    suspended_at: Option<String>,
    deletion_scheduled_at: Option<String>,
    deletion_in_progress: bool,
}

#[derive(Serialize)]
struct NetworkAllocationResponse {
    id: String,
    bind_address: String,
    host_port: u16,
    protocol: String,
    server_id: Uuid,
    server_name: String,
}

#[derive(Serialize)]
struct CreatedServerResponse {
    server: ServerSummary,
    command_id: Uuid,
}

#[derive(Serialize)]
struct NodeCredentialResponse {
    node_id: Uuid,
    name: String,
    token: String,
}

#[derive(Serialize)]
struct NodeSummary {
    node_id: Uuid,
    name: String,
    status: String,
    created_at: String,
    last_seen_at: Option<String>,
    metrics: Option<NodeMetrics>,
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
}

#[derive(Debug)]
struct ApiError(StatusCode, &'static str);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(ErrorResponse { error: self.1 })).into_response()
    }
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
    sqlx::migrate!("../../migrations").run(&pool).await?;

    let server_database = if let Ok(url) = env::var("ELYNS_SERVER_DATABASE_URL") {
        let options = MySqlConnectOptions::from_str(&url)?;
        let host = options.get_host().to_owned();
        let port = options.get_port();
        let pool = MySqlPoolOptions::new()
            .max_connections(2)
            .connect_with(options)
            .await?;
        Some(ServerDatabaseState { pool, host, port })
    } else {
        None
    };

    let state = AppState {
        pool,
        server_database,
        bootstrap_token: env::var("ELYNS_BOOTSTRAP_TOKEN")
            .ok()
            .filter(|token| token.len() >= 32),
        console_events: tokio::sync::broadcast::channel(256).0,
        console_tickets: Arc::new(Mutex::new(HashMap::new())),
        login_failures: Arc::new(Mutex::new(HashMap::new())),
    };
    let scheduler_state = state.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            interval.tick().await;
            if let Err(error) = run_due_backup_schedule(&scheduler_state).await {
                tracing::warn!(%error, "backup scheduler iteration failed");
            }
            if let Err(error) = run_due_server_deletion(&scheduler_state).await {
                tracing::warn!(%error, "server deletion scheduler iteration failed");
            }
        }
    });
    if state.bootstrap_token.is_none() {
        tracing::warn!(
            "node provisioning is disabled: ELYNS_BOOTSTRAP_TOKEN is unset or too short"
        );
    }

    let address: SocketAddr = format!("{host}:{port}").parse()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, "panel listening");
    axum::serve(listener, build_router(state)).await?;
    Ok(())
}

fn build_router(state: AppState) -> Router {
    let frontend_root =
        env::var("ELYNS_FRONTEND_ROOT").unwrap_or_else(|_| "frontend/dist".to_owned());
    let frontend_index = std::path::Path::new(&frontend_root).join("index.html");
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/auth/setup", post(setup_admin))
        .route("/api/v1/auth/status", get(auth_status))
        .route("/api/v1/auth/login", post(login))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/me", get(current_user))
        .route(
            "/api/v1/auth/tokens",
            get(list_api_tokens).post(create_api_token),
        )
        .route(
            "/api/v1/auth/tokens/:token_id",
            axum::routing::delete(revoke_api_token),
        )
        .route("/api/v1/users", get(list_users).post(create_user))
        .route(
            "/api/v1/users/:user_id/password",
            post(change_user_password),
        )
        .route("/api/v1/users/:user_id/role", post(change_user_role))
        .route("/api/v1/users/:user_id/disable", post(disable_user))
        .route("/api/v1/audit", get(list_audit_events))
        .route(
            "/api/v1/servers/:server_id/permissions",
            post(grant_server_permission).delete(revoke_server_permission),
        )
        .route("/api/v1/nodes", get(list_nodes).post(register_node))
        .route(
            "/api/v1/nodes/:node_id/allocations",
            get(list_node_allocations),
        )
        .route("/api/v1/servers", get(list_servers).post(create_server))
        .route(
            "/api/v1/templates",
            get(list_server_templates).post(create_server_template),
        )
        .route(
            "/api/v1/templates/:template_id",
            put(update_server_template).delete(delete_server_template),
        )
        .route("/api/v1/servers/:server_id", get(get_server))
        .route("/api/v1/servers/:server_id/suspend", post(suspend_server))
        .route("/api/v1/servers/:server_id/restore", post(restore_server))
        .route(
            "/api/v1/servers/:server_id/delete",
            post(schedule_server_deletion),
        )
        .route(
            "/api/v1/servers/:server_id/force-delete",
            post(force_delete_server),
        )
        .route(
            "/api/v1/servers/:server_id/databases",
            get(list_server_databases).post(create_server_database),
        )
        .route(
            "/api/v1/servers/:server_id/databases/:database_id",
            axum::routing::delete(delete_server_database),
        )
        .route(
            "/api/v1/servers/:server_id/backups/schedule",
            get(get_backup_schedule)
                .post(set_backup_schedule)
                .delete(delete_backup_schedule),
        )
        .route(
            "/api/v1/servers/:server_id/config",
            post(update_server_config),
        )
        .route(
            "/api/v1/servers/:server_id/metrics",
            get(get_server_metrics),
        )
        .route(
            "/api/v1/servers/:server_id/console/ticket",
            post(create_console_ticket),
        )
        .route("/api/v1/servers/:server_id/console", get(server_console_ws))
        .route(
            "/api/v1/servers/:server_id/console/input",
            post(send_console_input),
        )
        .route(
            "/api/v1/servers/:server_id/files/list",
            post(queue_file_list),
        )
        .route(
            "/api/v1/servers/:server_id/files/read",
            post(queue_file_read),
        )
        .route(
            "/api/v1/servers/:server_id/files/write",
            post(queue_file_write),
        )
        .route(
            "/api/v1/servers/:server_id/files/mkdir",
            post(queue_file_mkdir),
        )
        .route(
            "/api/v1/servers/:server_id/files/delete",
            post(queue_file_delete),
        )
        .route(
            "/api/v1/servers/:server_id/files/download",
            post(queue_file_download),
        )
        .route(
            "/api/v1/servers/:server_id/files/upload",
            post(queue_file_upload),
        )
        .route(
            "/api/v1/servers/:server_id/files/rename",
            post(queue_file_rename),
        )
        .route(
            "/api/v1/servers/:server_id/files/move",
            post(queue_file_move),
        )
        .route(
            "/api/v1/servers/:server_id/files/copy",
            post(queue_file_copy),
        )
        .route(
            "/api/v1/servers/:server_id/files/archive",
            post(queue_file_archive),
        )
        .route(
            "/api/v1/servers/:server_id/files/extract",
            post(queue_file_extract),
        )
        .route("/api/v1/servers/:server_id/power", post(power_server))
        .route("/api/v1/nodes/:node_id/heartbeat", post(receive_heartbeat))
        .route("/api/v1/nodes/:node_id/metrics", get(get_node_metrics))
        .route("/api/v1/nodes/:node_id/commands", get(poll_node_command))
        .route(
            "/api/v1/nodes/:node_id/servers/:server_id/metrics",
            post(receive_server_metrics),
        )
        .route(
            "/api/v1/nodes/:node_id/console/servers",
            get(list_node_console_servers),
        )
        .route(
            "/api/v1/nodes/:node_id/servers/:server_id/console",
            post(receive_console_logs),
        )
        .route(
            "/api/v1/nodes/:node_id/commands/:command_id/result",
            post(report_node_command_result),
        )
        .route(
            "/api/v1/nodes/:node_id/commands/:command_id",
            get(get_node_command_status),
        )
        .route(
            "/api/v1/nodes/:node_id/credentials",
            post(rotate_node_credential).delete(revoke_node_credential),
        )
        .with_state(state)
        .fallback_service(
            ServeDir::new(frontend_root).not_found_service(ServeFile::new(frontend_index)),
        )
}

async fn setup_admin(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<SetupAdminRequest>,
) -> Result<StatusCode, ApiError> {
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
    validate_username_password(&request.username, &request.password)?;
    let password_hash = hash_password(request.password).await?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not start account setup",
        )
    })?;
    let existing = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not check account setup",
            )
        })?;
    if existing != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "initial administrator is already configured",
        ));
    }
    let admin_id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO users (id, username, password_hash, role) VALUES (?, ?, ?, 'admin')")
        .bind(&admin_id)
        .bind(request.username.trim())
        .bind(password_hash)
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::CONFLICT,
                "could not create initial administrator",
            )
        })?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not finish account setup",
        )
    })?;
    write_audit_event(
        &state.pool,
        Some(&admin_id),
        "initial_admin_setup",
        "user",
        Some(&admin_id),
    )
    .await?;
    Ok(StatusCode::CREATED)
}

async fn auth_status(State(state): State<AppState>) -> Result<Json<AuthStatus>, ApiError> {
    let count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
        .fetch_one(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not check account setup",
            )
        })?;
    Ok(Json(AuthStatus {
        setup_required: count == 0,
    }))
}

fn login_is_throttled(
    attempts: &Mutex<HashMap<String, (u32, Instant)>>,
    key: &str,
) -> Result<bool, ApiError> {
    let mut attempts = attempts.lock().map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "login protection unavailable",
        )
    })?;
    attempts.retain(|_, (_, last)| last.elapsed() < Duration::from_secs(3600));
    if let Some((failures, last)) = attempts.get(key) {
        if *failures >= 5 {
            let delay = 1_u64 << (*failures - 5).min(5);
            return Ok(last.elapsed() < Duration::from_secs(delay));
        }
    }
    Ok(false)
}

fn record_login_failure(
    attempts: &Mutex<HashMap<String, (u32, Instant)>>,
    key: String,
) -> Result<(), ApiError> {
    let mut attempts = attempts.lock().map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "login protection unavailable",
        )
    })?;
    if attempts.len() >= 10_000 {
        attempts.retain(|_, (_, last)| last.elapsed() < Duration::from_secs(3600));
    }
    let entry = attempts.entry(key).or_insert((0, Instant::now()));
    entry.0 = entry.0.saturating_add(1).min(10);
    entry.1 = Instant::now();
    Ok(())
}

async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<(StatusCode, HeaderMap, Json<AuthenticatedUser>), ApiError> {
    let throttle_key = request.username.trim().to_ascii_lowercase();
    if login_is_throttled(&state.login_failures, &throttle_key)? {
        return Err(ApiError(
            StatusCode::TOO_MANY_REQUESTS,
            "too many login attempts; retry later",
        ));
    }
    if request.username.len() > 64 || request.password.len() > 1024 {
        record_login_failure(&state.login_failures, throttle_key)?;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid username or password",
        ));
    }
    let row = sqlx::query_as::<_, (String, String, String, Option<String>, String)>(
        "SELECT id, username, password_hash, disabled_at, role FROM users WHERE username = ? COLLATE NOCASE",
    ).bind(request.username.trim()).fetch_optional(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read account"))?;
    let Some(row) = row else {
        let _ = hash_password(request.password).await?;
        record_login_failure(&state.login_failures, throttle_key)?;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid username or password",
        ));
    };
    if row.3.is_some() || !verify_password(request.password, row.2).await? {
        record_login_failure(&state.login_failures, throttle_key)?;
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid username or password",
        ));
    }
    let session_token = new_node_token();
    let session_hash = token_hash(&session_token);
    sqlx::query("INSERT INTO user_sessions (token_hash, user_id, expires_at) VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+12 hours'))")
        .bind(session_hash.to_vec()).bind(&row.0).execute(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not create session"))?;
    state
        .login_failures
        .lock()
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "login protection unavailable",
            )
        })?
        .remove(&throttle_key);
    write_audit_event(&state.pool, Some(&row.0), "login", "user", Some(&row.0)).await?;
    let mut response_headers = HeaderMap::new();
    let cookie = HeaderValue::from_str(&format!(
        "elyn_session={session_token}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=43200"
    ))
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not create session cookie",
        )
    })?;
    response_headers.insert(header::SET_COOKIE, cookie);
    Ok((
        StatusCode::OK,
        response_headers,
        Json(AuthenticatedUser {
            id: row.0,
            username: row.1,
            role: row.4,
            api_scopes: None,
        }),
    ))
}

async fn current_user(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<AuthenticatedUser>, ApiError> {
    Ok(Json(authenticated_user(&state.pool, &headers).await?))
}

async fn list_api_tokens(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ApiTokenSummary>>, ApiError> {
    let actor = authenticated_user(&state.pool, &headers).await?;
    let rows = sqlx::query_as::<_, (String, String, String, Option<String>, String)>("SELECT id, name, scopes_json, expires_at, created_at FROM api_tokens WHERE user_id = ? ORDER BY created_at DESC")
        .bind(&actor.id).fetch_all(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list API tokens"))?;
    Ok(Json(
        rows.into_iter()
            .filter_map(|(id, name, scopes_json, expires_at, created_at)| {
                Some(ApiTokenSummary {
                    id,
                    name,
                    scopes: serde_json::from_str(&scopes_json).ok()?,
                    expires_at,
                    created_at,
                })
            })
            .collect(),
    ))
}

async fn create_api_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateApiTokenRequest>,
) -> Result<(StatusCode, Json<CreatedApiToken>), ApiError> {
    let actor = authenticated_user(&state.pool, &headers).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 64 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "token name must be 1-64 characters",
        ));
    }
    let allowed: &[&str] = match actor.role.as_str() {
        "admin" => &["read", "write", "admin"],
        "operator" => &["read", "write"],
        _ => &["read"],
    };
    if request.scopes.is_empty()
        || request
            .scopes
            .iter()
            .any(|scope| !allowed.contains(&scope.as_str()))
        || request.scopes.iter().any(|scope| scope == "admin") && request.scopes.len() != 1
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "scopes must fit your account role: read, write, or admin",
        ));
    }
    if request
        .expires_in_days
        .is_some_and(|days| !(1..=365).contains(&days))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "token expiration must be 1-365 days",
        ));
    }
    let id = Uuid::new_v4().to_string();
    let secret = new_node_token();
    let scopes_json = serde_json::to_string(&request.scopes).map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not encode token scopes",
        )
    })?;
    let expires_at = request.expires_in_days.map(|days| days.to_string());
    sqlx::query("INSERT INTO api_tokens (id, user_id, name, token_hash, scopes_json, expires_at) VALUES (?, ?, ?, ?, ?, CASE WHEN ? IS NULL THEN NULL ELSE strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+' || ? || ' days') END)")
        .bind(&id).bind(&actor.id).bind(name).bind(token_hash(&secret).to_vec()).bind(&scopes_json).bind(&expires_at).bind(&expires_at)
        .execute(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not create API token"))?;
    let row = sqlx::query_as::<_, (Option<String>, String)>(
        "SELECT expires_at, created_at FROM api_tokens WHERE id = ?",
    )
    .bind(&id)
    .fetch_one(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not read API token",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "api_token.create",
        "api_token",
        Some(&id),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedApiToken {
            token: ApiTokenSummary {
                id,
                name: name.to_owned(),
                scopes: request.scopes,
                expires_at: row.0,
                created_at: row.1,
            },
            secret,
        }),
    ))
}

async fn revoke_api_token(
    State(state): State<AppState>,
    Path(token_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let actor = authenticated_user(&state.pool, &headers).await?;
    let result = sqlx::query("DELETE FROM api_tokens WHERE id = ? AND user_id = ?")
        .bind(&token_id)
        .bind(&actor.id)
        .execute(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not revoke API token",
            )
        })?;
    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "API token not found"));
    }
    audit_request(
        &state.pool,
        &headers,
        "api_token.revoke",
        "api_token",
        Some(&token_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_users(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<UserSummary>>, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let rows = sqlx::query_as::<_, (String, String, String, Option<String>, String)>("SELECT id, username, role, disabled_at, created_at FROM users ORDER BY username COLLATE NOCASE")
        .fetch_all(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list users"))?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, username, role, disabled_at, created_at)| UserSummary {
                    id,
                    username,
                    role,
                    disabled: disabled_at.is_some(),
                    created_at,
                },
            )
            .collect(),
    ))
}

async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserSummary>), ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    validate_username_password(&request.username, &request.password)?;
    validate_role(&request.role)?;
    let password_hash = hash_password(request.password).await?;
    let id = Uuid::new_v4().to_string();
    sqlx::query("INSERT INTO users (id, username, password_hash, role) VALUES (?, ?, ?, ?)")
        .bind(&id)
        .bind(request.username.trim())
        .bind(password_hash)
        .bind(&request.role)
        .execute(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::CONFLICT, "username is already in use"))?;
    audit_request(&state.pool, &headers, "user.create", "user", Some(&id)).await?;
    let (created_at,): (String,) = sqlx::query_as("SELECT created_at FROM users WHERE id = ?")
        .bind(&id)
        .fetch_one(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not read created user",
            )
        })?;
    Ok((
        StatusCode::CREATED,
        Json(UserSummary {
            id,
            username: request.username.trim().to_owned(),
            role: request.role,
            disabled: false,
            created_at,
        }),
    ))
}

async fn change_user_password(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    if !(12..=1024).contains(&request.password.len()) || request.password.contains('\0') {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "password must be 12-1024 bytes",
        ));
    }
    let hash = hash_password(request.password).await?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not update password",
        )
    })?;
    let result =
        sqlx::query("UPDATE users SET password_hash = ? WHERE id = ? AND disabled_at IS NULL")
            .bind(hash)
            .bind(&user_id)
            .execute(&mut *transaction)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not update password",
                )
            })?;
    if result.rows_affected() != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "user not found"));
    }
    sqlx::query("DELETE FROM user_sessions WHERE user_id = ?")
        .bind(&user_id)
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not revoke user sessions",
            )
        })?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not update password",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "user.password_change",
        "user",
        Some(&user_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_user_role(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ChangeRoleRequest>,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    validate_role(&request.role)?;
    let result = sqlx::query("UPDATE users SET role = ? WHERE id = ? AND disabled_at IS NULL AND (? = 'admin' OR role != 'admin' OR EXISTS (SELECT 1 FROM users AS other WHERE other.role = 'admin' AND other.disabled_at IS NULL AND other.id != users.id))").bind(&request.role).bind(&user_id).bind(&request.role).execute(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update user role"))?;
    if result.rows_affected() != 1 {
        let active = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM users WHERE id = ? AND disabled_at IS NULL",
        )
        .bind(&user_id)
        .fetch_one(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check user"))?;
        if active == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "user not found"));
        }
        return Err(ApiError(
            StatusCode::CONFLICT,
            "cannot remove the last active administrator",
        ));
    }
    audit_request(
        &state.pool,
        &headers,
        "user.role_change",
        "user",
        Some(&user_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn disable_user(
    State(state): State<AppState>,
    Path(user_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    let current = authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    if current.id == user_id {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "cannot disable the current administrator",
        ));
    }
    let mut transaction = state
        .pool
        .begin()
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not disable user"))?;
    let result = sqlx::query("UPDATE users SET disabled_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND disabled_at IS NULL AND (role != 'admin' OR EXISTS (SELECT 1 FROM users AS other WHERE other.role = 'admin' AND other.disabled_at IS NULL AND other.id != users.id))").bind(&user_id).execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not disable user"))?;
    if result.rows_affected() != 1 {
        let active = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM users WHERE id = ? AND disabled_at IS NULL",
        )
        .bind(&user_id)
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check user"))?;
        if active == 0 {
            return Err(ApiError(StatusCode::NOT_FOUND, "user not found"));
        }
        return Err(ApiError(
            StatusCode::CONFLICT,
            "cannot remove the last active administrator",
        ));
    }
    sqlx::query("DELETE FROM user_sessions WHERE user_id = ?")
        .bind(&user_id)
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not revoke user sessions",
            )
        })?;
    transaction
        .commit()
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not disable user"))?;
    audit_request(
        &state.pool,
        &headers,
        "user.disable",
        "user",
        Some(&user_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_audit_events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<AuditQuery>,
) -> Result<Json<Vec<AuditEvent>>, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let limit = query.limit.unwrap_or(100).clamp(1, 200);
    let rows = sqlx::query_as::<_, (String, Option<String>, String, String, Option<String>, String)>("SELECT audit_events.id, users.username, audit_events.action, audit_events.resource_type, audit_events.resource_id, audit_events.created_at FROM audit_events LEFT JOIN users ON users.id = audit_events.actor_user_id ORDER BY audit_events.created_at DESC, audit_events.id DESC LIMIT ?")
        .bind(limit).fetch_all(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read audit events"))?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(id, actor_username, action, resource_type, resource_id, created_at)| AuditEvent {
                    id,
                    actor_username,
                    action,
                    resource_type,
                    resource_id,
                    created_at,
                },
            )
            .collect(),
    ))
}

async fn audit_request(
    pool: &SqlitePool,
    headers: &HeaderMap,
    action: &str,
    resource_type: &str,
    resource_id: Option<&str>,
) -> Result<(), ApiError> {
    let actor_id = if session_cookie(headers).is_some() {
        Some(authenticated_user(pool, headers).await?.id)
    } else {
        None
    };
    write_audit_event(
        pool,
        actor_id.as_deref(),
        action,
        resource_type,
        resource_id,
    )
    .await
}

async fn write_audit_event(
    pool: &SqlitePool,
    actor_user_id: Option<&str>,
    action: &str,
    resource_type: &str,
    resource_id: Option<&str>,
) -> Result<(), ApiError> {
    sqlx::query("INSERT INTO audit_events (id, actor_user_id, action, resource_type, resource_id) VALUES (?, ?, ?, ?, ?)")
        .bind(Uuid::new_v4().to_string()).bind(actor_user_id).bind(action).bind(resource_type).bind(resource_id)
        .execute(pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not record audit event"))?;
    Ok(())
}

async fn grant_server_permission(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ServerPermissionRequest>,
) -> Result<StatusCode, ApiError> {
    authorize_server_owner(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
    )
    .await?;
    validate_server_permission(&request.permission)?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let user_id = sqlx::query_scalar::<_, String>(
        "SELECT id FROM users WHERE username = ? COLLATE NOCASE AND disabled_at IS NULL",
    )
    .bind(request.username.trim())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not find user"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "user not found"))?;
    sqlx::query("INSERT INTO server_permissions (server_id, user_id, permission) VALUES (?, ?, ?) ON CONFLICT DO NOTHING")
        .bind(server_uuid.to_string()).bind(user_id).bind(&request.permission).execute(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not grant permission"))?;
    audit_request(
        &state.pool,
        &headers,
        "server.permission_grant",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_server_permission(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ServerPermissionRequest>,
) -> Result<StatusCode, ApiError> {
    authorize_server_owner(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
    )
    .await?;
    validate_server_permission(&request.permission)?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let result = sqlx::query("DELETE FROM server_permissions WHERE server_id = ? AND user_id = (SELECT id FROM users WHERE username = ? COLLATE NOCASE) AND permission = ?")
        .bind(server_uuid.to_string()).bind(request.username.trim()).bind(&request.permission).execute(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not revoke permission"))?;
    if result.rows_affected() == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "permission not found"));
    }
    audit_request(
        &state.pool,
        &headers,
        "server.permission_revoke",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn validate_server_permission(permission: &str) -> Result<(), ApiError> {
    if matches!(
        permission,
        "view" | "console" | "console_input" | "power" | "config" | "files_read" | "files_write"
    ) {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::BAD_REQUEST,
            "unknown server permission",
        ))
    }
}

fn validate_role(role: &str) -> Result<(), ApiError> {
    if matches!(role, "admin" | "operator" | "readonly") {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::BAD_REQUEST,
            "role must be admin, operator, or readonly",
        ))
    }
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<(StatusCode, HeaderMap), ApiError> {
    if let Some(token) = session_cookie(&headers) {
        let actor = sqlx::query_scalar::<_, String>(
            "SELECT user_id FROM user_sessions WHERE token_hash = ?",
        )
        .bind(token_hash(token).to_vec())
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read session"))?;
        sqlx::query("DELETE FROM user_sessions WHERE token_hash = ?")
            .bind(token_hash(token).to_vec())
            .execute(&state.pool)
            .await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not end session"))?;
        if let Some(actor) = actor {
            write_audit_event(&state.pool, Some(&actor), "logout", "user", Some(&actor)).await?;
        }
    }
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        header::SET_COOKIE,
        HeaderValue::from_static(
            "elyn_session=; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=0",
        ),
    );
    Ok((StatusCode::NO_CONTENT, response_headers))
}

async fn authenticated_user(
    pool: &SqlitePool,
    headers: &HeaderMap,
) -> Result<AuthenticatedUser, ApiError> {
    if let Some(token) = session_cookie(headers) {
        return sqlx::query_as::<_, (String, String, String)>("SELECT users.id, users.username, users.role FROM user_sessions JOIN users ON users.id = user_sessions.user_id WHERE user_sessions.token_hash = ? AND user_sessions.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now') AND users.disabled_at IS NULL")
            .bind(token_hash(token).to_vec()).fetch_optional(pool).await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not verify session"))?
            .map(|(id, username, role)| AuthenticatedUser { id, username, role, api_scopes: None })
            .ok_or(ApiError(StatusCode::UNAUTHORIZED, "session is invalid or expired"));
    }
    let token = bearer_token(headers).ok_or(ApiError(
        StatusCode::UNAUTHORIZED,
        "authentication required",
    ))?;
    let row = sqlx::query_as::<_, (String, String, String, String)>("SELECT users.id, users.username, users.role, api_tokens.scopes_json FROM api_tokens JOIN users ON users.id = api_tokens.user_id WHERE api_tokens.token_hash = ? AND (api_tokens.expires_at IS NULL OR api_tokens.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ', 'now')) AND users.disabled_at IS NULL")
        .bind(token_hash(token).to_vec()).fetch_optional(pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not verify API token"))?
        .ok_or(ApiError(StatusCode::UNAUTHORIZED, "API token is invalid or expired"))?;
    let scopes = serde_json::from_str(&row.3)
        .map_err(|_| ApiError(StatusCode::UNAUTHORIZED, "API token scopes are invalid"))?;
    Ok(AuthenticatedUser {
        id: row.0,
        username: row.1,
        role: row.2,
        api_scopes: Some(scopes),
    })
}

fn session_cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name == "elyn_session" && value.len() == 64).then_some(value)
        })
}

fn validate_username_password(username: &str, password: &str) -> Result<(), ApiError> {
    let username = username.trim();
    if !(3..=64).contains(&username.len())
        || !username
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "username must be 3-64 ASCII letters, numbers, dots, underscores, or hyphens",
        ));
    }
    if !(12..=1024).contains(&password.len()) || password.contains('\0') {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "password must be 12-1024 bytes",
        ));
    }
    Ok(())
}

async fn hash_password(password: String) -> Result<String, ApiError> {
    tokio::task::spawn_blocking(move || {
        let salt = SaltString::generate(&mut OsRng);
        Argon2::default()
            .hash_password(password.as_bytes(), &salt)
            .map(|hash| hash.to_string())
    })
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "password hashing failed"))?
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "password hashing failed"))
}

async fn verify_password(password: String, encoded_hash: String) -> Result<bool, ApiError> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&encoded_hash).map_err(|_| ())?;
        Ok::<_, ()>(
            Argon2::default()
                .verify_password(password.as_bytes(), &parsed)
                .is_ok(),
        )
    })
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "password verification failed",
        )
    })?
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "password verification failed",
        )
    })
}

async fn health(State(state): State<AppState>) -> Json<HealthResponse> {
    let database = if sqlx::query("SELECT 1").execute(&state.pool).await.is_ok() {
        "ok"
    } else {
        "error"
    };
    let status = if database == "ok" { "ok" } else { "degraded" };
    Json(HealthResponse { status, database })
}

async fn create_console_ticket(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<ConsoleTicket>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "console",
    )
    .await?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM servers WHERE id = ?")
        .bind(server_id.to_string())
        .fetch_one(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check server"))?;
    if exists != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "server not found"));
    }
    let mut bytes = [0_u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let ticket = hex::encode(bytes);
    let mut tickets = state
        .console_tickets
        .lock()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "console unavailable"))?;
    tickets.retain(|_, (_, expiry)| *expiry > Instant::now());
    tickets.insert(
        ticket.clone(),
        (server_id, Instant::now() + Duration::from_secs(60)),
    );
    Ok(Json(ConsoleTicket { ticket }))
}

async fn server_console_ws(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    Query(query): Query<ConsoleTicketQuery>,
    ws: WebSocketUpgrade,
) -> Result<impl IntoResponse, ApiError> {
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let valid = state
        .console_tickets
        .lock()
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "console unavailable"))?
        .remove(&query.ticket)
        .is_some_and(|(allowed, expiry)| allowed == server_id && expiry > Instant::now());
    if !valid {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid or expired console ticket",
        ));
    }
    Ok(ws.on_upgrade(move |socket| {
        stream_console(socket, state.console_events.subscribe(), server_id)
    }))
}

async fn send_console_input(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ConsoleInputRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "console_input",
    )
    .await?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let command = request.command.trim();
    if command.is_empty() || command.len() > 1024 || command.chars().any(|ch| ch.is_control()) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "console command must be 1-1024 printable bytes",
        ));
    }
    let row = sqlx::query_as::<_, (String, String)>("SELECT servers.node_id, servers.status FROM servers JOIN nodes ON nodes.id = servers.node_id WHERE servers.id = ? AND nodes.status = 'online' AND nodes.revoked_at IS NULL")
        .bind(&server_id).fetch_optional(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
        .ok_or(ApiError(StatusCode::NOT_FOUND, "server or online node not found"))?;
    if row.1 != "running" {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server must be running to accept console input",
        ));
    }
    let command_id = Uuid::new_v4();
    let payload = serde_json::json!({"command": command}).to_string();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, 'send_input', ?)")
        .bind(command_id.to_string()).bind(row.0).bind(server_uuid.to_string()).bind(payload)
        .execute(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue console input"))?;
    audit_request(
        &state.pool,
        &headers,
        "console.input",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
}

async fn queue_file_list(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        request,
        None,
        None,
        NodeCommandAction::FileList,
    )
    .await
}

async fn queue_file_read(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        request,
        None,
        None,
        NodeCommandAction::FileRead,
    )
    .await
}

async fn queue_file_write(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileWriteRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        FileRequest { path: request.path },
        Some(request.content),
        None,
        NodeCommandAction::FileWrite,
    )
    .await
}

async fn queue_file_mkdir(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        request,
        None,
        None,
        NodeCommandAction::FileMkdir,
    )
    .await
}

async fn queue_file_delete(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        request,
        None,
        None,
        NodeCommandAction::FileDelete,
    )
    .await
}

async fn queue_file_download(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        request,
        None,
        None,
        NodeCommandAction::FileDownload,
    )
    .await
}

async fn queue_file_upload(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileUploadRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_operation(
        state,
        server_id,
        headers,
        FileRequest { path: request.path },
        None,
        Some(request.content_base64),
        NodeCommandAction::FileUpload,
    )
    .await
}

async fn queue_file_transfer(
    state: AppState,
    server_id: String,
    headers: HeaderMap,
    request: FileTransferRequest,
    action: NodeCommandAction,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    let payload = serde_json::json!({"path": request.path, "destination": request.destination});
    queue_file_payload(state, server_id, headers, payload, action).await
}

async fn queue_file_rename(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileTransferRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_transfer(
        state,
        server_id,
        headers,
        request,
        NodeCommandAction::FileRename,
    )
    .await
}
async fn queue_file_move(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileTransferRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_transfer(
        state,
        server_id,
        headers,
        request,
        NodeCommandAction::FileMove,
    )
    .await
}
async fn queue_file_copy(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileTransferRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_transfer(
        state,
        server_id,
        headers,
        request,
        NodeCommandAction::FileCopy,
    )
    .await
}

async fn queue_file_archive(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileTransferRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_transfer(
        state,
        server_id,
        headers,
        request,
        NodeCommandAction::FileArchive,
    )
    .await
}

async fn queue_file_extract(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<FileTransferRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    queue_file_transfer(
        state,
        server_id,
        headers,
        request,
        NodeCommandAction::FileExtract,
    )
    .await
}

async fn queue_file_payload(
    state: AppState,
    server_id: String,
    headers: HeaderMap,
    payload: serde_json::Value,
    action: NodeCommandAction,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "files_write",
    )
    .await?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let request: FileTransferRequest = serde_json::from_value(payload.clone())
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server file paths"))?;
    let backup_mutation = (action == NodeCommandAction::FileArchive
        && request.destination.starts_with("backup:"))
        || (action == NodeCommandAction::FileExtract && request.path.starts_with(".elyn_backups/"));
    if backup_mutation {
        let status = sqlx::query_scalar::<_, String>("SELECT status FROM servers WHERE id = ?")
            .bind(server_uuid.to_string())
            .fetch_optional(&state.pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not check server status",
                )
            })?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
        if status != "offline" {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "server must be offline to create or restore a backup",
            ));
        }
    }
    if request.path.len() > 512
        || request.destination.len() > 512
        || request.path.contains('\0')
        || request.destination.contains('\0')
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid server file paths",
        ));
    }
    let node_id = sqlx::query_scalar::<_, String>("SELECT servers.node_id FROM servers JOIN nodes ON nodes.id = servers.node_id WHERE servers.id = ? AND nodes.status = 'online' AND nodes.revoked_at IS NULL")
        .bind(server_uuid.to_string()).fetch_optional(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
        .ok_or(ApiError(StatusCode::NOT_FOUND, "server or online node not found"))?;
    let command_id = Uuid::new_v4();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, ?, ?)")
        .bind(command_id.to_string()).bind(node_id).bind(server_uuid.to_string()).bind(action.as_str()).bind(payload.to_string())
        .execute(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue file operation"))?;
    audit_request(
        &state.pool,
        &headers,
        action.as_str(),
        "server",
        Some(&server_id),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
}

async fn queue_file_operation(
    state: AppState,
    server_id: String,
    headers: HeaderMap,
    request: FileRequest,
    content: Option<String>,
    content_base64: Option<String>,
    action: NodeCommandAction,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    if matches!(action.as_str(), "file_list" | "file_read" | "file_download") {
        authorize_server_access(
            &state.pool,
            &headers,
            state.bootstrap_token.as_deref(),
            &server_id,
            "files_read",
        )
        .await?;
    } else {
        authorize_server_access(
            &state.pool,
            &headers,
            state.bootstrap_token.as_deref(),
            &server_id,
            "files_write",
        )
        .await?;
    }
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    if request.path.len() > 512
        || request.path.contains('\0')
        || content
            .as_ref()
            .is_some_and(|value| value.len() > 1024 * 1024 || value.contains('\0'))
        || content_base64
            .as_ref()
            .is_some_and(|value| value.len() > 1_400_000)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid server file path",
        ));
    }
    let node_id = sqlx::query_scalar::<_, String>("SELECT servers.node_id FROM servers JOIN nodes ON nodes.id = servers.node_id WHERE servers.id = ? AND nodes.status = 'online' AND nodes.revoked_at IS NULL")
        .bind(server_uuid.to_string()).fetch_optional(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
        .ok_or(ApiError(StatusCode::NOT_FOUND, "server or online node not found"))?;
    let command_id = Uuid::new_v4();
    let payload = serde_json::json!({"path": request.path, "content": content, "content_base64": content_base64}).to_string();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, ?, ?)")
        .bind(command_id.to_string()).bind(node_id).bind(server_uuid.to_string()).bind(action.as_str()).bind(payload)
        .execute(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue file operation"))?;
    audit_request(
        &state.pool,
        &headers,
        action.as_str(),
        "server",
        Some(&server_id),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
}

async fn stream_console(
    socket: WebSocket,
    mut events: tokio::sync::broadcast::Receiver<ConsoleEvent>,
    server_id: Uuid,
) {
    use futures_util::{SinkExt, StreamExt};
    let (mut sender, mut receiver) = socket.split();
    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                _ => {}
            },
            event = events.recv() => match event {
                Ok(event) if event.server_id == server_id => {
                    let Ok(message) = serde_json::to_string(&event) else { continue };
                    if sender.send(Message::Text(message)).await.is_err() { break; }
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }
}

async fn list_node_console_servers(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Vec<ConsoleServer>>, ApiError> {
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    authorize_node(&state.pool, &headers, node_id).await?;
    let ids = sqlx::query_scalar::<_, String>(
        "SELECT id FROM servers WHERE node_id = ? AND status = 'running'",
    )
    .bind(node_id.to_string())
    .fetch_all(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not list running servers",
        )
    })?;
    Ok(Json(
        ids.into_iter()
            .filter_map(|id| Uuid::parse_str(&id).ok())
            .map(|server_id| ConsoleServer { server_id })
            .collect(),
    ))
}

async fn receive_console_logs(
    State(state): State<AppState>,
    Path((node_id, server_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<ConsoleLogRequest>,
) -> Result<StatusCode, ApiError> {
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    authorize_node(&state.pool, &headers, node_id).await?;
    if request.lines.len() > 64
        || request.lines.iter().any(|line| {
            !matches!(line.stream.as_str(), "stdout" | "stderr")
                || line.line.len() > 4096
                || line.line.contains('\0')
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid console log batch",
        ));
    }
    let assigned = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM servers WHERE id = ? AND node_id = ? AND status = 'running'",
    )
    .bind(server_id.to_string())
    .bind(node_id.to_string())
    .fetch_one(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not authorize server logs",
        )
    })?;
    if assigned != 1 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "running server not found on node",
        ));
    }
    for line in request.lines {
        let _ = state.console_events.send(ConsoleEvent {
            server_id,
            stream: line.stream,
            line: line.line,
        });
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn receive_server_metrics(
    State(state): State<AppState>,
    Path((node_id, server_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(metrics): Json<ServerMetricsRequest>,
) -> Result<StatusCode, ApiError> {
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    authorize_node(&state.pool, &headers, node_id).await?;
    if !metrics.cpu_percent.is_finite() || !(0.0..=6400.0).contains(&metrics.cpu_percent) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid server metrics"));
    }
    let assigned = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM servers WHERE id = ? AND node_id = ? AND status = 'running'",
    )
    .bind(server_id.to_string())
    .bind(node_id.to_string())
    .fetch_one(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not authorize server metrics",
        )
    })?;
    if assigned != 1 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "running server not found on node",
        ));
    }
    let json = serde_json::to_string(&ServerMetrics {
        cpu_percent: metrics.cpu_percent,
        memory_bytes: metrics.memory_bytes,
        network_rx_bytes: metrics.network_rx_bytes,
        network_tx_bytes: metrics.network_tx_bytes,
    })
    .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server metrics"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not store server metrics",
        )
    })?;
    sqlx::query("UPDATE servers SET metrics_json = ? WHERE id = ? AND node_id = ?")
        .bind(json)
        .bind(server_id.to_string())
        .bind(node_id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not store server metrics",
            )
        })?;
    sqlx::query("INSERT INTO server_metric_samples (server_id, cpu_percent, memory_bytes, network_rx_bytes, network_tx_bytes) VALUES (?, ?, ?, ?, ?)")
        .bind(server_id.to_string()).bind(f64::from(metrics.cpu_percent)).bind(metric_i64(metrics.memory_bytes))
        .bind(metric_i64(metrics.network_rx_bytes)).bind(metric_i64(metrics.network_tx_bytes)).execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save metric sample"))?;
    sqlx::query("DELETE FROM server_metric_samples WHERE server_id = ? AND id NOT IN (SELECT id FROM server_metric_samples WHERE server_id = ? ORDER BY id DESC LIMIT 20160)")
        .bind(server_id.to_string()).bind(server_id.to_string()).execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not retain metric samples"))?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit metric sample",
        )
    })?;
    Ok(StatusCode::NO_CONTENT)
}

fn metric_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

async fn register_node(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateNodeRequest>,
) -> Result<(StatusCode, Json<NodeCredentialResponse>), ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let name = request.name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "node name must contain between 1 and 128 bytes",
        ));
    }

    let node_id = Uuid::new_v4();
    let token = new_node_token();
    let credential_hash = token_hash(&token);
    sqlx::query(
        "INSERT INTO nodes (id, name, credential_hash, status) VALUES (?, ?, ?, 'offline')",
    )
    .bind(node_id.to_string())
    .bind(name)
    .bind(credential_hash.as_slice())
    .execute(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not register node"))?;
    audit_request(
        &state.pool,
        &headers,
        "node.create",
        "node",
        Some(&node_id.to_string()),
    )
    .await?;

    Ok((
        StatusCode::CREATED,
        Json(NodeCredentialResponse {
            node_id,
            name: name.to_owned(),
            token,
        }),
    ))
}

async fn list_nodes(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<NodeSummary>>, ApiError> {
    authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let rows = sqlx::query_as::<_, (String, String, String, String, Option<String>, Option<String>)>(
        "SELECT id, name, status, created_at, last_seen_at, metrics_json FROM nodes ORDER BY created_at",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list nodes"))?;

    let nodes = rows
        .into_iter()
        .filter_map(|(id, name, status, created_at, last_seen_at, metrics)| {
            Uuid::parse_str(&id).ok().map(|node_id| NodeSummary {
                node_id,
                name,
                status,
                created_at,
                last_seen_at,
                metrics: metrics.and_then(|json| serde_json::from_str(&json).ok()),
            })
        })
        .collect();
    Ok(Json(nodes))
}

async fn list_node_allocations(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Vec<NetworkAllocationResponse>>, ApiError> {
    authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let node_uuid =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM nodes WHERE id = ?")
        .bind(node_uuid.to_string())
        .fetch_one(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check node"))?;
    if exists != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "node not found"));
    }
    let rows = sqlx::query_as::<_, (String, String, i64, String, String, String)>(
        "SELECT allocations.id, allocations.bind_address, allocations.host_port, allocations.protocol, servers.id, servers.name FROM network_allocations allocations JOIN servers ON servers.id = allocations.server_id WHERE allocations.node_id = ? ORDER BY allocations.bind_address, allocations.host_port, allocations.protocol",
    )
    .bind(node_uuid.to_string())
    .fetch_all(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list network allocations"))?;
    let allocations = rows
        .into_iter()
        .filter_map(
            |(id, bind_address, host_port, protocol, server_id, server_name)| {
                Some(NetworkAllocationResponse {
                    id,
                    bind_address,
                    host_port: u16::try_from(host_port).ok()?,
                    protocol,
                    server_id: Uuid::parse_str(&server_id).ok()?,
                    server_name,
                })
            },
        )
        .collect();
    Ok(Json(allocations))
}

type ServerSummaryRow = (
    String,
    String,
    String,
    String,
    String,
    i64,
    i64,
    i64,
    Option<String>,
    Option<String>,
    String,
    String,
    Option<String>,
);

const SERVER_SUMMARY_COLUMNS: &str = "id, node_id, name, image, status, memory_bytes, cpu_millis, process_limit, last_error, last_command_id, created_at, updated_at, metrics_json";

async fn list_servers(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ServerSummary>>, ApiError> {
    let actor = authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let query = if actor.role == "admin" {
        format!("SELECT {SERVER_SUMMARY_COLUMNS} FROM servers ORDER BY created_at DESC")
    } else {
        format!("SELECT {SERVER_SUMMARY_COLUMNS} FROM servers WHERE owner_user_id = ? OR EXISTS (SELECT 1 FROM server_permissions WHERE server_id = servers.id AND user_id = ? AND permission = 'view') ORDER BY created_at DESC")
    };
    let mut request = sqlx::query_as::<_, ServerSummaryRow>(&query);
    if actor.role != "admin" {
        request = request.bind(&actor.id).bind(&actor.id);
    }
    let rows = request
        .fetch_all(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list servers"))?;
    rows.into_iter()
        .map(server_summary)
        .collect::<Result<Vec<_>, _>>()
        .map(Json)
}

async fn get_server(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<ServerDetail>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "view",
    )
    .await?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let row = sqlx::query_as::<_, (String, String, String, String, String, i64, i64, i64, Option<String>, Option<String>, String, String, Option<String>, Option<String>, String, String)>(
        &format!("SELECT {SERVER_SUMMARY_COLUMNS}, startup_command, environment_json, ports_json FROM servers WHERE id = ?"),
    )
    .bind(server_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let (
        id,
        node_id,
        name,
        image,
        status,
        memory,
        cpu,
        processes,
        last_error,
        last_command,
        created,
        updated,
        metrics,
        startup,
        environment,
        ports,
    ) = row;
    let summary = server_summary((
        id,
        node_id,
        name,
        image,
        status,
        memory,
        cpu,
        processes,
        last_error,
        last_command,
        created,
        updated,
        metrics,
    ))?;
    let template_id =
        sqlx::query_scalar::<_, Option<String>>("SELECT template_id FROM servers WHERE id = ?")
            .bind(server_id.to_string())
            .fetch_one(&state.pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not read server template",
                )
            })?;
    let lifecycle = sqlx::query_as::<_, (Option<String>, Option<String>, Option<String>)>(
        "SELECT suspended_at, deletion_scheduled_at, deletion_command_id FROM servers WHERE id = ?",
    )
    .bind(server_id.to_string())
    .fetch_one(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not read server lifecycle",
        )
    })?;
    Ok(Json(ServerDetail {
        summary,
        template_id: template_id.and_then(|value| Uuid::parse_str(&value).ok()),
        startup_command: startup,
        environment: serde_json::from_str(&environment).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid server environment",
            )
        })?,
        ports: serde_json::from_str(&ports)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server ports"))?,
        suspended_at: lifecycle.0,
        deletion_scheduled_at: lifecycle.1,
        deletion_in_progress: lifecycle.2.is_some(),
    }))
}

async fn cancel_queued_server_commands(
    transaction: &mut Transaction<'_, Sqlite>,
    server_id: &str,
    reason: &'static str,
) -> Result<(), ApiError> {
    sqlx::query("UPDATE node_commands SET status = 'failed', error = ?, payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE server_id = ? AND status = 'queued'")
        .bind(reason).bind(server_id).execute(&mut **transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not cancel pending server commands"))?;
    sqlx::query("UPDATE backup_schedules SET last_status = 'failed', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE server_id = ? AND last_command_id IN (SELECT id FROM node_commands WHERE server_id = ? AND status = 'failed' AND action = 'file_archive')")
        .bind(server_id).bind(server_id).execute(&mut **transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update canceled backup state"))?;
    Ok(())
}

async fn suspend_server(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not suspend server",
        )
    })?;
    let row = sqlx::query_as::<_, (String, String, Option<String>, Option<String>, Option<String>)>(
        "SELECT node_id, status, suspended_at, deletion_scheduled_at, deletion_command_id FROM servers WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    if row.2.is_some() || row.3.is_some() || row.4.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server is already suspended or pending deletion",
        ));
    }
    if !matches!(row.1.as_str(), "running" | "offline" | "error") {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server has an operation in progress",
        ));
    }
    let processing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM node_commands WHERE server_id = ? AND status = 'processing'",
    )
    .bind(id.to_string())
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check pending operations",
        )
    })?;
    if processing != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "wait for the current server operation to finish",
        ));
    }
    cancel_queued_server_commands(
        &mut transaction,
        &server_id,
        "server suspended by administrator",
    )
    .await?;
    let command_id = if row.1 == "running" {
        let command_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO node_commands (id, node_id, server_id, action) VALUES (?, ?, ?, 'stop')",
        )
        .bind(command_id.to_string())
        .bind(&row.0)
        .bind(id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not queue suspension stop",
            )
        })?;
        Some(command_id.to_string())
    } else {
        None
    };
    sqlx::query("UPDATE servers SET suspended_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), status = CASE WHEN ? IS NULL THEN status ELSE 'stopping' END, last_command_id = COALESCE(?, last_command_id), updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(&command_id).bind(&command_id).bind(id.to_string())
        .execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not suspend server"))?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit suspension",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "server.suspend",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn schedule_server_deletion(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not schedule server deletion",
        )
    })?;
    let row = sqlx::query_as::<_, (String, String, Option<String>, Option<String>)>(
        "SELECT node_id, status, deletion_scheduled_at, deletion_command_id FROM servers WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    if row.2.is_some() || row.3.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server deletion is already scheduled or in progress",
        ));
    }
    if !matches!(row.1.as_str(), "running" | "offline" | "error") {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server has an operation in progress",
        ));
    }
    let processing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM node_commands WHERE server_id = ? AND status = 'processing'",
    )
    .bind(id.to_string())
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check pending operations",
        )
    })?;
    if processing != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "wait for the current server operation to finish",
        ));
    }
    cancel_queued_server_commands(&mut transaction, &server_id, "server deletion scheduled")
        .await?;
    let command_id = if row.1 == "running" {
        let command_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO node_commands (id, node_id, server_id, action) VALUES (?, ?, ?, 'stop')",
        )
        .bind(command_id.to_string())
        .bind(&row.0)
        .bind(id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not queue server stop",
            )
        })?;
        Some(command_id.to_string())
    } else {
        None
    };
    sqlx::query("UPDATE servers SET suspended_at = COALESCE(suspended_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), deletion_scheduled_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+5 days'), deletion_command_id = NULL, force_delete = 0, status = CASE WHEN ? IS NULL THEN 'offline' ELSE 'stopping' END, last_command_id = COALESCE(?, last_command_id), updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(&command_id).bind(&command_id).bind(id.to_string())
        .execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not schedule server deletion"))?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit server deletion schedule",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "server.deletion_scheduled",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::ACCEPTED)
}

async fn restore_server(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not restore server",
        )
    })?;
    let processing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM node_commands WHERE server_id = ? AND status = 'processing'",
    )
    .bind(&server_id)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check pending operations",
        )
    })?;
    if processing != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "wait for the current server operation to finish before restoring it",
        ));
    }
    let result = sqlx::query("UPDATE servers SET suspended_at = NULL, deletion_scheduled_at = NULL, deletion_command_id = NULL, force_delete = 0, status = CASE WHEN status = 'stopping' AND EXISTS (SELECT 1 FROM node_commands WHERE server_id = servers.id AND action = 'stop' AND status = 'queued') THEN 'running' WHEN status = 'stopping' THEN 'offline' ELSE status END, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND deletion_command_id IS NULL AND (suspended_at IS NOT NULL OR deletion_scheduled_at IS NOT NULL)")
        .bind(&server_id).execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not restore server"))?;
    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server is not suspended or deletion has already started",
        ));
    }
    sqlx::query("UPDATE node_commands SET status = 'failed', error = 'server restored by administrator', payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE server_id = ? AND action = 'stop' AND status = 'queued'")
        .bind(&server_id).execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not cancel queued stop"))?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit server restore",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "server.restore",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn force_delete_server(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not force-delete server",
        )
    })?;
    let row = sqlx::query_as::<_, (String, String, Option<String>)>(
        "SELECT servers.node_id, servers.status, servers.deletion_command_id FROM servers WHERE servers.id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    if row.2.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server deletion is already in progress",
        ));
    }
    let processing = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM node_commands WHERE server_id = ? AND status = 'processing'",
    )
    .bind(id.to_string())
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check pending operations",
        )
    })?;
    if processing != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "wait for the current server operation to finish",
        ));
    }
    let online = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM nodes WHERE id = ? AND status = 'online' AND revoked_at IS NULL",
    )
    .bind(&row.0)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check node"))?;
    if online != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server node must be online for force deletion",
        ));
    }
    let managed_databases =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM server_databases WHERE server_id = ?")
            .bind(id.to_string())
            .fetch_one(&mut *transaction)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not check managed databases",
                )
            })?;
    if managed_databases != 0 && state.server_database.is_none() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "configure ELYNS_SERVER_DATABASE_URL before force-deleting this server",
        ));
    }
    cancel_queued_server_commands(&mut transaction, &server_id, "canceled by force deletion")
        .await?;
    let command_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO node_commands (id, node_id, server_id, action) VALUES (?, ?, ?, 'delete')",
    )
    .bind(command_id.to_string())
    .bind(&row.0)
    .bind(id.to_string())
    .execute(&mut *transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not queue force deletion",
        )
    })?;
    sqlx::query("UPDATE servers SET suspended_at = COALESCE(suspended_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')), deletion_scheduled_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deletion_command_id = ?, force_delete = 1, status = 'stopping', last_command_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(command_id.to_string()).bind(command_id.to_string()).bind(id.to_string())
        .execute(&mut *transaction).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not mark server for force deletion"))?;
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit force deletion",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "server.force_delete",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::ACCEPTED)
}

async fn list_server_templates(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<ServerTemplate>>, ApiError> {
    authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let ids = sqlx::query_scalar::<_, String>(
        "SELECT id FROM server_templates ORDER BY is_builtin DESC, name COLLATE NOCASE",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not list server templates",
        )
    })?;
    let mut templates = Vec::with_capacity(ids.len());
    for id in ids {
        let id = Uuid::parse_str(&id).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid server template id",
            )
        })?;
        templates.push(load_server_template(&state.pool, id).await?);
    }
    Ok(Json(templates))
}

async fn create_server_template(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<TemplateRequest>,
) -> Result<(StatusCode, Json<ServerTemplate>), ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    validate_template_request(&request)?;
    let id = Uuid::new_v4();
    let (environment, ports, versions) = serialize_template_fields(&request)?;
    sqlx::query("INSERT INTO server_templates (id, name, description, image, startup_command, environment_json, ports_json, memory_bytes, cpu_millis, process_limit, supported_versions_json) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)")
        .bind(id.to_string())
        .bind(request.name.trim())
        .bind(request.description.trim())
        .bind(&request.image)
        .bind(&request.startup_command)
        .bind(environment)
        .bind(ports)
        .bind(request.memory_bytes as i64)
        .bind(i64::from(request.cpu_millis))
        .bind(i64::from(request.process_limit))
        .bind(versions)
        .execute(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::CONFLICT, "template name already exists or could not be saved"))?;
    audit_request(
        &state.pool,
        &headers,
        "template.create",
        "template",
        Some(&id.to_string()),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(load_server_template(&state.pool, id).await?),
    ))
}

async fn update_server_template(
    State(state): State<AppState>,
    Path(template_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<TemplateRequest>,
) -> Result<Json<ServerTemplate>, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    validate_template_request(&request)?;
    let id = Uuid::parse_str(&template_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "template not found"))?;
    let (environment, ports, versions) = serialize_template_fields(&request)?;
    let updated = sqlx::query("UPDATE server_templates SET name = ?, description = ?, image = ?, startup_command = ?, environment_json = ?, ports_json = ?, memory_bytes = ?, cpu_millis = ?, process_limit = ?, supported_versions_json = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
        .bind(request.name.trim())
        .bind(request.description.trim())
        .bind(&request.image)
        .bind(&request.startup_command)
        .bind(environment)
        .bind(ports)
        .bind(request.memory_bytes as i64)
        .bind(i64::from(request.cpu_millis))
        .bind(i64::from(request.process_limit))
        .bind(versions)
        .bind(id.to_string())
        .execute(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::CONFLICT, "template name already exists or could not be saved"))?;
    if updated.rows_affected() != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "template not found"));
    }
    audit_request(
        &state.pool,
        &headers,
        "template.update",
        "template",
        Some(&template_id),
    )
    .await?;
    Ok(Json(load_server_template(&state.pool, id).await?))
}

async fn delete_server_template(
    State(state): State<AppState>,
    Path(template_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let id = Uuid::parse_str(&template_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "template not found"))?;
    let builtin =
        sqlx::query_scalar::<_, i64>("SELECT is_builtin FROM server_templates WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&state.pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not check template",
                )
            })?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "template not found"))?;
    if builtin != 0 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "built-in templates cannot be deleted",
        ));
    }
    sqlx::query("DELETE FROM server_templates WHERE id = ?")
        .bind(id.to_string())
        .execute(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not delete template",
            )
        })?;
    audit_request(
        &state.pool,
        &headers,
        "template.delete",
        "template",
        Some(&template_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn load_server_template(pool: &SqlitePool, id: Uuid) -> Result<ServerTemplate, ApiError> {
    let row = sqlx::query_as::<_, (String, String, String, String, Option<String>, String, String, i64, i64, i64, String, i64)>(
        "SELECT id, name, description, image, startup_command, environment_json, ports_json, memory_bytes, cpu_millis, process_limit, supported_versions_json, is_builtin FROM server_templates WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server template"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "template not found"))?;
    Ok(ServerTemplate {
        id: Uuid::parse_str(&row.0)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid template id"))?,
        name: row.1,
        description: row.2,
        image: row.3,
        startup_command: row.4,
        environment: serde_json::from_str(&row.5).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid template environment",
            )
        })?,
        ports: serde_json::from_str(&row.6).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid template port mappings",
            )
        })?,
        memory_bytes: u64::try_from(row.7)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid template memory"))?,
        cpu_millis: u32::try_from(row.8)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid template CPU"))?,
        process_limit: u32::try_from(row.9).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid template process limit",
            )
        })?,
        supported_versions: serde_json::from_str(&row.10).map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "invalid template versions",
            )
        })?,
        is_builtin: row.11 != 0,
    })
}

fn serialize_template_fields(
    request: &TemplateRequest,
) -> Result<(String, String, String), ApiError> {
    Ok((
        serde_json::to_string(&request.environment)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid template environment"))?,
        serde_json::to_string(&request.ports)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid template ports"))?,
        serde_json::to_string(&request.supported_versions)
            .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid supported versions"))?,
    ))
}

fn validate_template_request(request: &TemplateRequest) -> Result<(), ApiError> {
    if request.name.trim().len() < 3
        || request.name.trim().len() > 64
        || request.description.len() > 512
        || request.description.contains('\0')
        || request.supported_versions.len() > 100
        || request.supported_versions.iter().any(|version| {
            version.trim().is_empty() || version.len() > 64 || version.chars().any(char::is_control)
        })
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid template metadata",
        ));
    }
    validate_server_request(&CreateServerRequest {
        template_id: None,
        node_id: Uuid::nil(),
        name: request.name.clone(),
        image: request.image.clone(),
        memory_bytes: request.memory_bytes,
        cpu_millis: request.cpu_millis,
        process_limit: request.process_limit,
        startup_command: request.startup_command.clone(),
        environment: request.environment.clone(),
        ports: request.ports.clone(),
    })
}

async fn list_server_databases(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Vec<ServerDatabaseResponse>>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "view",
    )
    .await?;
    let rows = sqlx::query_as::<_, (String, String, String, String, i64, String)>(
        "SELECT id, database_name, database_user, host, port, created_at FROM server_databases WHERE server_id = ? ORDER BY created_at",
    ).bind(&server_id).fetch_all(&state.pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list server databases"))?;
    Ok(Json(
        rows.into_iter()
            .filter_map(
                |(id, database_name, database_user, host, port, created_at)| {
                    Some(ServerDatabaseResponse {
                        id: Uuid::parse_str(&id).ok()?,
                        database_name,
                        database_user,
                        host,
                        port: u16::try_from(port).ok()?,
                        created_at,
                    })
                },
            )
            .collect(),
    ))
}

async fn create_server_database(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<CreatedServerDatabaseResponse>), ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "config",
    )
    .await?;
    let database_state = state.server_database.as_ref().ok_or(ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "server database provisioning is not configured",
    ))?;
    let parsed = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let server_state = sqlx::query_as::<_, (i64, Option<String>)>(
        "SELECT COUNT(*), MAX(suspended_at) FROM servers WHERE id = ?",
    )
    .bind(&server_id)
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?;
    if server_state.0 == 0 {
        return Err(ApiError(StatusCode::NOT_FOUND, "server not found"));
    }
    if server_state.1.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "cannot provision a database for a suspended server",
        ));
    }
    let count =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM server_databases WHERE server_id = ?")
            .bind(&server_id)
            .fetch_one(&state.pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not read server databases",
                )
            })?;
    if count >= 5 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "a server can have at most five databases",
        ));
    }
    let db = format!("elyn_{}", parsed.simple());
    let user = format!("elynu_{}", parsed.simple());
    let id = Uuid::new_v4();
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let password = hex::encode(bytes);
    let pool = &database_state.pool;
    sqlx::query(&format!(
        "CREATE DATABASE `{db}` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci"
    ))
    .execute(pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not create database",
        )
    })?;
    if sqlx::query(&format!(
        "CREATE USER '{user}'@'%' IDENTIFIED BY '{password}'"
    ))
    .execute(pool)
    .await
    .is_err()
    {
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS `{db}`"))
            .execute(pool)
            .await;
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not create database user",
        ));
    }
    if sqlx::query(&format!("GRANT ALL PRIVILEGES ON `{db}`.* TO '{user}'@'%'"))
        .execute(pool)
        .await
        .is_err()
    {
        let _ = sqlx::query(&format!("DROP USER IF EXISTS '{user}'@'%'"))
            .execute(pool)
            .await;
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS `{db}`"))
            .execute(pool)
            .await;
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not grant database access",
        ));
    }
    let inserted = sqlx::query("INSERT INTO server_databases (id, server_id, database_name, database_user, host, port) VALUES (?, ?, ?, ?, ?, ?)")
        .bind(id.to_string()).bind(&server_id).bind(&db).bind(&user).bind(&database_state.host).bind(database_state.port).execute(&state.pool).await;
    if inserted.is_err() {
        let _ = sqlx::query(&format!("DROP USER IF EXISTS '{user}'@'%'"))
            .execute(pool)
            .await;
        let _ = sqlx::query(&format!("DROP DATABASE IF EXISTS `{db}`"))
            .execute(pool)
            .await;
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not save database metadata",
        ));
    }
    let created_at =
        sqlx::query_scalar::<_, String>("SELECT created_at FROM server_databases WHERE id = ?")
            .bind(id.to_string())
            .fetch_one(&state.pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not read database metadata",
                )
            })?;
    audit_request(
        &state.pool,
        &headers,
        "server.database.create",
        "server_database",
        Some(&id.to_string()),
    )
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(CreatedServerDatabaseResponse {
            database: ServerDatabaseResponse {
                id,
                database_name: db,
                database_user: user,
                host: database_state.host.clone(),
                port: database_state.port,
                created_at,
            },
            password,
        }),
    ))
}

async fn delete_server_database(
    State(state): State<AppState>,
    Path((server_id, database_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "config",
    )
    .await?;
    let db_state = state.server_database.as_ref().ok_or(ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "server database provisioning is not configured",
    ))?;
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT database_name, database_user FROM server_databases WHERE id = ? AND server_id = ?",
    )
    .bind(&database_id)
    .bind(&server_id)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not read database metadata",
        )
    })?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "database not found"))?;
    let (name, user) = row;
    if !name.starts_with("elyn_") || !user.starts_with("elynu_") {
        return Err(ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "database metadata is invalid",
        ));
    }
    sqlx::query(&format!("DROP USER IF EXISTS '{user}'@'%'"))
        .execute(&db_state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not drop database user",
            )
        })?;
    sqlx::query(&format!("DROP DATABASE IF EXISTS `{name}`"))
        .execute(&db_state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not drop database"))?;
    sqlx::query("DELETE FROM server_databases WHERE id = ? AND server_id = ?")
        .bind(&database_id)
        .bind(&server_id)
        .execute(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not remove database metadata",
            )
        })?;
    audit_request(
        &state.pool,
        &headers,
        "server.database.delete",
        "server_database",
        Some(&database_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_backup_schedule(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Option<BackupScheduleResponse>>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "view",
    )
    .await?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let row = sqlx::query_as::<_, (i64, i64, String, Option<String>, String)>(
        "SELECT interval_hours, retention_count, next_run_at, last_run_at, last_status FROM backup_schedules WHERE server_id = ?",
    )
    .bind(server_uuid.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read backup schedule"))?;
    Ok(Json(row.map(
        |(interval_hours, retention_count, next_run_at, last_run_at, last_status)| {
            BackupScheduleResponse {
                interval_hours: interval_hours as u16,
                retention_count: retention_count as u8,
                next_run_at,
                last_run_at,
                last_status,
            }
        },
    )))
}

async fn set_backup_schedule(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<BackupScheduleRequest>,
) -> Result<Json<BackupScheduleResponse>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "files_write",
    )
    .await?;
    if !(1..=720).contains(&request.interval_hours) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "backup interval must be between 1 and 720 hours",
        ));
    }
    if !(1..=100).contains(&request.retention_count) {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "backup retention must be between 1 and 100 snapshots",
        ));
    }
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let schedule_id = Uuid::new_v4().to_string();
    let row = sqlx::query_as::<_, (String, Option<String>, String)>(
        "INSERT INTO backup_schedules (id, server_id, interval_hours, retention_count, next_run_at) VALUES (?, ?, ?, ?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+' || ? || ' hours')) ON CONFLICT(server_id) DO UPDATE SET interval_hours = excluded.interval_hours, retention_count = excluded.retention_count, next_run_at = excluded.next_run_at, last_status = CASE WHEN backup_schedules.last_status = 'queued' THEN 'queued' ELSE 'idle' END, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') RETURNING next_run_at, last_run_at, last_status",
    )
    .bind(schedule_id)
    .bind(server_uuid.to_string())
    .bind(i64::from(request.interval_hours))
    .bind(i64::from(request.retention_count))
    .bind(i64::from(request.interval_hours))
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save backup schedule"))?;
    audit_request(
        &state.pool,
        &headers,
        "backup.schedule_set",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(Json(BackupScheduleResponse {
        interval_hours: request.interval_hours,
        retention_count: request.retention_count,
        next_run_at: row.0,
        last_run_at: row.1,
        last_status: row.2,
    }))
}

async fn delete_backup_schedule(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "files_write",
    )
    .await?;
    let server_uuid = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    sqlx::query("DELETE FROM backup_schedules WHERE server_id = ?")
        .bind(server_uuid.to_string())
        .execute(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not delete backup schedule",
            )
        })?;
    audit_request(
        &state.pool,
        &headers,
        "backup.schedule_deleted",
        "server",
        Some(&server_id),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn run_due_backup_schedule(state: &AppState) -> Result<(), sqlx::Error> {
    loop {
        let mut transaction = state.pool.begin().await?;
        let schedule = sqlx::query_as::<_, (String, String, i64)>(
            "UPDATE backup_schedules SET next_run_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '+' || interval_hours || ' hours'), last_run_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), last_status = 'queued', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = (SELECT schedules.id FROM backup_schedules schedules JOIN servers ON servers.id = schedules.server_id JOIN nodes ON nodes.id = servers.node_id WHERE schedules.next_run_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now') AND schedules.last_status != 'queued' AND servers.status = 'offline' AND nodes.status = 'online' AND nodes.revoked_at IS NULL ORDER BY schedules.next_run_at LIMIT 1) RETURNING id, server_id, retention_count",
        )
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((schedule_id, server_id, retention_count)) = schedule else {
            transaction.commit().await?;
            return Ok(());
        };
        let node_id = sqlx::query_scalar::<_, String>("SELECT node_id FROM servers WHERE id = ?")
            .bind(&server_id)
            .fetch_one(&mut *transaction)
            .await?;
        let command_id = Uuid::new_v4();
        let backup_id = Uuid::new_v4();
        let payload = serde_json::json!({
            "path": "",
            "destination": format!("backup:{backup_id}:{retention_count}")
        });
        sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, 'file_archive', ?)")
            .bind(command_id.to_string())
            .bind(node_id)
            .bind(&server_id)
            .bind(payload.to_string())
            .execute(&mut *transaction)
            .await?;
        sqlx::query("UPDATE backup_schedules SET last_command_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(command_id.to_string())
            .bind(schedule_id)
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
    }
}

async fn run_due_server_deletion(state: &AppState) -> Result<(), sqlx::Error> {
    loop {
        let mut transaction = state.pool.begin().await?;
        let candidate = sqlx::query_as::<_, (String, String)>(
            "SELECT servers.id, servers.node_id FROM servers JOIN nodes ON nodes.id = servers.node_id WHERE servers.deletion_scheduled_at <= strftime('%Y-%m-%dT%H:%M:%fZ', 'now') AND servers.deletion_command_id IS NULL AND nodes.status = 'online' AND nodes.revoked_at IS NULL AND NOT EXISTS (SELECT 1 FROM node_commands WHERE server_id = servers.id AND status = 'processing') AND (? OR NOT EXISTS (SELECT 1 FROM server_databases WHERE server_id = servers.id)) ORDER BY servers.deletion_scheduled_at LIMIT 1",
        )
        .bind(state.server_database.is_some())
        .fetch_optional(&mut *transaction)
        .await?;
        let Some((server_id, node_id)) = candidate else {
            transaction.commit().await?;
            return Ok(());
        };
        sqlx::query("UPDATE node_commands SET status = 'failed', error = 'server deletion started', payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE server_id = ? AND status = 'queued'")
            .bind(&server_id).execute(&mut *transaction).await?;
        sqlx::query("UPDATE backup_schedules SET last_status = 'failed', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE server_id = ? AND last_command_id IN (SELECT id FROM node_commands WHERE server_id = ? AND status = 'failed' AND action = 'file_archive')")
            .bind(&server_id).bind(&server_id).execute(&mut *transaction).await?;
        let command_id = Uuid::new_v4().to_string();
        sqlx::query(
            "INSERT INTO node_commands (id, node_id, server_id, action) VALUES (?, ?, ?, 'delete')",
        )
        .bind(&command_id)
        .bind(node_id)
        .bind(&server_id)
        .execute(&mut *transaction)
        .await?;
        sqlx::query("UPDATE servers SET deletion_command_id = ?, last_command_id = ?, status = 'stopping', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ?")
            .bind(&command_id).bind(&command_id).bind(&server_id)
            .execute(&mut *transaction).await?;
        transaction.commit().await?;
    }
}

async fn get_server_metrics(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<MetricsRangeQuery>,
) -> Result<Json<Vec<ServerMetricPoint>>, ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "view",
    )
    .await?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let modifier = match query.range.as_deref().unwrap_or("1h") {
        "1m" => "-1 minute",
        "5m" => "-5 minutes",
        "1h" => "-1 hour",
        "6h" => "-6 hours",
        "24h" => "-24 hours",
        "7d" => "-7 days",
        _ => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "unsupported metrics range",
            ))
        }
    };
    let rows = sqlx::query_as::<_, (String, f64, i64, i64, i64)>(
        "SELECT sampled_at, cpu_percent, memory_bytes, network_rx_bytes, network_tx_bytes FROM server_metric_samples WHERE server_id = ? AND sampled_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?) ORDER BY sampled_at LIMIT 20160",
    ).bind(server_id.to_string()).bind(modifier).fetch_all(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server metrics"))?;
    let points = rows
        .into_iter()
        .map(|row| {
            Ok(ServerMetricPoint {
                sampled_at: row.0,
                cpu_percent: row.1 as f32,
                memory_bytes: u64::try_from(row.2).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
                network_rx_bytes: u64::try_from(row.3).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
                network_tx_bytes: u64::try_from(row.4).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(points))
}

async fn get_node_metrics(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
    Query(query): Query<MetricsRangeQuery>,
) -> Result<Json<Vec<NodeMetricPoint>>, ApiError> {
    authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let modifier = metrics_range_modifier(query.range.as_deref())?;
    let rows = sqlx::query_as::<_, (String, f64, i64, i64, f64, f64, f64, i64)>(
        "SELECT sampled_at, cpu_percent, memory_total_bytes, memory_used_bytes, load_1, load_5, load_15, uptime_seconds FROM node_metric_samples WHERE node_id = ? AND sampled_at >= strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?) ORDER BY sampled_at LIMIT 20160",
    ).bind(node_id.to_string()).bind(modifier).fetch_all(&state.pool).await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read node metrics"))?;
    let points = rows
        .into_iter()
        .map(|row| {
            Ok(NodeMetricPoint {
                sampled_at: row.0,
                cpu_percent: row.1 as f32,
                memory_total_bytes: u64::try_from(row.2).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
                memory_used_bytes: u64::try_from(row.3).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
                load_average: [row.4 as f32, row.5 as f32, row.6 as f32],
                uptime_seconds: u64::try_from(row.7).map_err(|_| {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid metric sample")
                })?,
            })
        })
        .collect::<Result<Vec<_>, ApiError>>()?;
    Ok(Json(points))
}

fn metrics_range_modifier(range: Option<&str>) -> Result<&'static str, ApiError> {
    match range.unwrap_or("1h") {
        "1m" => Ok("-1 minute"),
        "5m" => Ok("-5 minutes"),
        "1h" => Ok("-1 hour"),
        "6h" => Ok("-6 hours"),
        "24h" => Ok("-24 hours"),
        "7d" => Ok("-7 days"),
        _ => Err(ApiError(
            StatusCode::BAD_REQUEST,
            "unsupported metrics range",
        )),
    }
}

async fn create_server(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateServerRequest>,
) -> Result<(StatusCode, Json<CreatedServerResponse>), ApiError> {
    let actor = authorize_writer(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    validate_server_request(&request)?;
    let online = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM nodes WHERE id = ? AND status = 'online' AND revoked_at IS NULL AND credential_hash IS NOT NULL",
    )
    .bind(request.node_id.to_string())
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check node"))?;
    if online != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "selected node is not online",
        ));
    }
    if let Some(template_id) = request.template_id {
        let template_exists =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM server_templates WHERE id = ?")
                .bind(template_id.to_string())
                .fetch_one(&state.pool)
                .await
                .map_err(|_| {
                    ApiError(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "could not check server template",
                    )
                })?;
        if template_exists != 1 {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "selected template does not exist",
            ));
        }
    }

    let server_id = Uuid::new_v4();
    let command_id = Uuid::new_v4();
    let spec = CreateContainerSpec {
        id: server_id,
        image: request.image.clone(),
        memory_bytes: request.memory_bytes,
        cpu_millis: request.cpu_millis,
        process_limit: request.process_limit,
        startup_command: request.startup_command.clone(),
        environment: request.environment.clone(),
        ports: request.ports,
    };
    let payload = serde_json::to_string(&spec)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server configuration"))?;
    let environment_json = serde_json::to_string(&spec.environment)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server environment"))?;
    let ports_json = serde_json::to_string(&spec.ports)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server ports"))?;
    let name = request.name.trim();
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not start server transaction",
        )
    })?;
    sqlx::query(
        "INSERT INTO servers (id, node_id, name, image, memory_bytes, cpu_millis, process_limit, template_id, startup_command, environment_json, ports_json, status, last_command_id, owner_user_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'installing', ?, ?)",
    )
    .bind(server_id.to_string())
    .bind(request.node_id.to_string())
    .bind(name)
    .bind(&request.image)
    .bind(request.memory_bytes as i64)
    .bind(i64::from(request.cpu_millis))
    .bind(i64::from(request.process_limit))
    .bind(request.template_id.map(|id| id.to_string()))
    .bind(&request.startup_command)
    .bind(environment_json)
    .bind(ports_json)
    .bind(command_id.to_string())
    .bind((actor.id != "bootstrap").then_some(actor.id))
    .execute(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not create server record"))?;
    reserve_server_allocations(
        &mut transaction,
        &request.node_id.to_string(),
        &server_id.to_string(),
        &spec.ports,
    )
    .await?;
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, 'create', ?)")
        .bind(command_id.to_string())
        .bind(request.node_id.to_string())
        .bind(server_id.to_string())
        .bind(payload)
        .execute(&mut *transaction)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue server installation"))?;
    transaction
        .commit()
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save server"))?;
    audit_request(
        &state.pool,
        &headers,
        "server.create",
        "server",
        Some(&server_id.to_string()),
    )
    .await?;
    let row = load_server_summary(&state.pool, server_id).await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(CreatedServerResponse {
            server: row,
            command_id,
        }),
    ))
}

async fn power_server(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<ServerPowerRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "power",
    )
    .await?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not start server transaction",
        )
    })?;
    let row = sqlx::query_as::<_, (String, String)>(
        "SELECT servers.node_id, servers.status FROM servers JOIN nodes ON nodes.id = servers.node_id WHERE servers.id = ? AND nodes.status = 'online' AND nodes.revoked_at IS NULL",
    )
    .bind(server_id.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server state"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server or online node not found"))?;
    let allowed = match request.action {
        ServerPowerAction::Start => matches!(row.1.as_str(), "offline" | "error"),
        ServerPowerAction::Stop | ServerPowerAction::Kill => row.1 == "running",
        ServerPowerAction::Restart => row.1 == "running",
    };
    if !allowed {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "invalid server lifecycle transition",
        ));
    }
    let command_id = Uuid::new_v4();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action) VALUES (?, ?, ?, ?)")
        .bind(command_id.to_string())
        .bind(&row.0)
        .bind(server_id.to_string())
        .bind(request.action.as_command().as_str())
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not queue lifecycle action",
            )
        })?;
    let updated = sqlx::query(
        "UPDATE servers SET status = ?, last_error = NULL, last_command_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND status = ?",
    )
    .bind(request.action.status())
    .bind(command_id.to_string())
    .bind(server_id.to_string())
    .bind(&row.1)
    .execute(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update server state"))?;
    if updated.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server state changed; retry",
        ));
    }
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not save server action",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        request.action.as_command().as_str(),
        "server",
        Some(&server_id.to_string()),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
}

async fn update_server_config(
    State(state): State<AppState>,
    Path(server_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<UpdateServerConfigRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &server_id,
        "config",
    )
    .await?;
    let server_id = Uuid::parse_str(&server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    let row =
        sqlx::query_as::<_, (String, String)>("SELECT node_id, name FROM servers WHERE id = ?")
            .bind(server_id.to_string())
            .fetch_optional(&state.pool)
            .await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
            .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    validate_server_request(&CreateServerRequest {
        template_id: None,
        node_id: Uuid::parse_str(&row.0)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server record"))?,
        name: row.1,
        image: request.image.clone(),
        memory_bytes: request.memory_bytes,
        cpu_millis: request.cpu_millis,
        process_limit: request.process_limit,
        startup_command: request.startup_command.clone(),
        environment: request.environment.clone(),
        ports: request.ports.clone(),
    })?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not start configuration transaction",
        )
    })?;
    sqlx::query("UPDATE nodes SET status = status WHERE id = ?")
        .bind(&row.0)
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not lock node allocation state",
            )
        })?;
    let node_online = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM nodes WHERE id = ? AND status = 'online' AND revoked_at IS NULL",
    )
    .bind(&row.0)
    .fetch_one(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check node"))?;
    if node_online != 1 {
        return Err(ApiError(StatusCode::CONFLICT, "server node is offline"));
    }
    let status = sqlx::query_scalar::<_, String>("SELECT status FROM servers WHERE id = ?")
        .bind(server_id.to_string())
        .fetch_one(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not read server state",
            )
        })?;
    if !matches!(status.as_str(), "offline" | "error") {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server must be offline before configuration changes",
        ));
    }
    sqlx::query("DELETE FROM network_allocations WHERE server_id = ?")
        .bind(server_id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not release previous port allocations",
            )
        })?;
    reserve_server_allocations(
        &mut transaction,
        &row.0,
        &server_id.to_string(),
        &request.ports,
    )
    .await?;
    let spec = CreateContainerSpec {
        id: server_id,
        image: request.image.clone(),
        memory_bytes: request.memory_bytes,
        cpu_millis: request.cpu_millis,
        process_limit: request.process_limit,
        startup_command: request.startup_command.clone(),
        environment: request.environment.clone(),
        ports: request.ports.clone(),
    };
    let payload = serde_json::to_string(&spec)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server configuration"))?;
    let environment = serde_json::to_string(&request.environment)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server environment"))?;
    let ports = serde_json::to_string(&request.ports)
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid server ports"))?;
    let command_id = Uuid::new_v4();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, 'reconfigure', ?)")
        .bind(command_id.to_string()).bind(&row.0).bind(server_id.to_string()).bind(payload)
        .execute(&mut *transaction).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue configuration update"))?;
    let updated = sqlx::query("UPDATE servers SET image = ?, memory_bytes = ?, cpu_millis = ?, process_limit = ?, startup_command = ?, environment_json = ?, ports_json = ?, status = 'installing', last_error = NULL, last_command_id = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND status IN ('offline', 'error')")
        .bind(request.image).bind(request.memory_bytes as i64).bind(i64::from(request.cpu_millis)).bind(i64::from(request.process_limit)).bind(request.startup_command).bind(environment).bind(ports).bind(command_id.to_string()).bind(server_id.to_string())
        .execute(&mut *transaction).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update server configuration"))?;
    if updated.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "server state changed; retry",
        ));
    }
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not save configuration update",
        )
    })?;
    audit_request(
        &state.pool,
        &headers,
        "server.config_update",
        "server",
        Some(&server_id.to_string()),
    )
    .await?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
}

async fn load_server_summary(
    pool: &SqlitePool,
    server_id: Uuid,
) -> Result<ServerSummary, ApiError> {
    let row = sqlx::query_as::<_, ServerSummaryRow>(&format!(
        "SELECT {SERVER_SUMMARY_COLUMNS} FROM servers WHERE id = ?"
    ))
    .bind(server_id.to_string())
    .fetch_optional(pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read server"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    server_summary(row)
}

fn server_summary(row: ServerSummaryRow) -> Result<ServerSummary, ApiError> {
    Ok(ServerSummary {
        id: Uuid::parse_str(&row.0)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server record"))?,
        node_id: Uuid::parse_str(&row.1)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server record"))?,
        name: row.2,
        image: row.3,
        status: row.4,
        memory_bytes: u64::try_from(row.5)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server resource"))?,
        cpu_millis: u32::try_from(row.6)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server resource"))?,
        process_limit: u32::try_from(row.7)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server resource"))?,
        last_error: row.8,
        last_command_id: row.9.and_then(|id| Uuid::parse_str(&id).ok()),
        created_at: row.10,
        updated_at: row.11,
        metrics: row.12.and_then(|json| serde_json::from_str(&json).ok()),
    })
}

fn validate_server_request(request: &CreateServerRequest) -> Result<(), ApiError> {
    let name = request.name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "server name must contain 1–128 bytes",
        ));
    }
    if !(64 * 1024 * 1024..=1024_u64 * 1024 * 1024 * 1024).contains(&request.memory_bytes)
        || !(100..=64_000).contains(&request.cpu_millis)
        || !(1..=65_535).contains(&request.process_limit)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "server resource limits are invalid",
        ));
    }
    if request.image.is_empty()
        || request.image.len() > 255
        || !request.image.as_bytes()[0].is_ascii_alphanumeric()
        || !request
            .image
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._:/@-".contains(&byte))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid container image reference",
        ));
    }
    if request.environment.len() > 128
        || request.environment.iter().any(|(key, value)| {
            let mut bytes = key.bytes();
            !matches!(bytes.next(), Some(b'A'..=b'Z') | Some(b'_'))
                || !bytes
                    .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
                || value.contains('\0')
                || value.len() > 16 * 1024
        })
        || request
            .startup_command
            .as_ref()
            .is_some_and(|command| command.len() > 4096 || command.contains('\0'))
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "invalid startup configuration",
        ));
    }
    if request.ports.len() > 128 {
        return Err(ApiError(StatusCode::BAD_REQUEST, "too many port mappings"));
    }
    for (index, port) in request.ports.iter().enumerate() {
        if port.host_port == 0
            || port.container_port == 0
            || request.ports[..index]
                .iter()
                .any(|existing| port_bindings_conflict(existing, port))
        {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "invalid or duplicate port mapping",
            ));
        }
    }
    Ok(())
}

fn port_bindings_conflict(left: &CreatePortMapping, right: &CreatePortMapping) -> bool {
    left.host_port == right.host_port
        && left.protocol as u8 == right.protocol as u8
        && (left.bind_address == right.bind_address
            || left.bind_address.is_unspecified()
            || right.bind_address.is_unspecified())
}

fn protocol_name(protocol: CreateProtocol) -> &'static str {
    match protocol {
        CreateProtocol::Tcp => "tcp",
        CreateProtocol::Udp => "udp",
    }
}

async fn reserve_server_allocations(
    transaction: &mut Transaction<'_, Sqlite>,
    node_id: &str,
    server_id: &str,
    ports: &[CreatePortMapping],
) -> Result<(), ApiError> {
    let rows = sqlx::query_scalar::<_, String>(
        "SELECT ports_json FROM servers WHERE node_id = ? AND id != ?",
    )
    .bind(node_id)
    .bind(server_id)
    .fetch_all(&mut **transaction)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check node port allocations",
        )
    })?;
    for ports_json in rows {
        let existing_ports =
            serde_json::from_str::<Vec<CreatePortMapping>>(&ports_json).map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "invalid saved port allocations",
                )
            })?;
        if ports.iter().any(|requested| {
            existing_ports
                .iter()
                .any(|existing| port_bindings_conflict(requested, existing))
        }) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "one or more host ports are already allocated on this node",
            ));
        }
    }
    for port in ports {
        sqlx::query("INSERT INTO network_allocations (id, node_id, server_id, bind_address, host_port, protocol) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(Uuid::new_v4().to_string())
            .bind(node_id)
            .bind(server_id)
            .bind(port.bind_address.to_string())
            .bind(i64::from(port.host_port))
            .bind(protocol_name(port.protocol))
            .execute(&mut **transaction)
            .await
            .map_err(|error| {
                if error.as_database_error().is_some_and(|database| database.is_unique_violation()) {
                    ApiError(StatusCode::CONFLICT, "one or more host ports are already allocated on this node")
                } else {
                    ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not reserve node port allocation")
                }
            })?;
    }
    Ok(())
}

async fn receive_heartbeat(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<HeartbeatRequest>,
) -> Result<StatusCode, ApiError> {
    if request.protocol_version != 1 {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "unsupported node protocol version",
        ));
    }
    if request.metrics.as_ref().is_some_and(|metrics| {
        !metrics.cpu_percent.is_finite()
            || !(0.0..=100.0).contains(&metrics.cpu_percent)
            || metrics.memory_total_bytes == 0
            || metrics.memory_used_bytes > metrics.memory_total_bytes
            || metrics
                .load_average
                .iter()
                .any(|load| !load.is_finite() || *load < 0.0)
    }) {
        return Err(ApiError(StatusCode::BAD_REQUEST, "invalid node metrics"));
    }
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let token = bearer_token(&headers).ok_or(ApiError(
        StatusCode::UNAUTHORIZED,
        "invalid node credentials",
    ))?;
    let credential_hash = token_hash(token);
    let metrics = request
        .metrics
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid node metrics"))?;
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not update node status",
        )
    })?;
    let result = sqlx::query(
        "UPDATE nodes SET status = 'online', last_seen_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), metrics_json = COALESCE(?, metrics_json) WHERE id = ? AND credential_hash = ? AND revoked_at IS NULL",
    )
    .bind(metrics)
    .bind(node_id.to_string())
    .bind(credential_hash.as_slice())
    .execute(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update node status"))?;

    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid node credentials",
        ));
    }
    if let Some(metrics) = request.metrics {
        sqlx::query("INSERT INTO node_metric_samples (node_id, cpu_percent, memory_total_bytes, memory_used_bytes, load_1, load_5, load_15, uptime_seconds) VALUES (?, ?, ?, ?, ?, ?, ?, ?)")
            .bind(node_id.to_string()).bind(f64::from(metrics.cpu_percent)).bind(metric_i64(metrics.memory_total_bytes)).bind(metric_i64(metrics.memory_used_bytes))
            .bind(f64::from(metrics.load_average[0])).bind(f64::from(metrics.load_average[1])).bind(f64::from(metrics.load_average[2])).bind(metric_i64(metrics.uptime_seconds))
            .execute(&mut *transaction).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not store node metric sample"))?;
        sqlx::query("DELETE FROM node_metric_samples WHERE node_id = ? AND id NOT IN (SELECT id FROM node_metric_samples WHERE node_id = ? ORDER BY id DESC LIMIT 20160)")
            .bind(node_id.to_string()).bind(node_id.to_string()).execute(&mut *transaction).await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not retain node metric samples"))?;
    }
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit node heartbeat",
        )
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn poll_node_command(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Vec<NodeCommand>>, ApiError> {
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    authorize_node(&state.pool, &headers, node_id).await?;
    let row = sqlx::query_as::<_, (String, String, String, Option<String>)>(
        "UPDATE node_commands SET status = 'processing', claimed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = (SELECT id FROM node_commands WHERE node_id = ? AND (status = 'queued' OR (status = 'processing' AND claimed_at < strftime('%Y-%m-%dT%H:%M:%fZ', 'now', '-60 seconds'))) ORDER BY created_at, id LIMIT 1) RETURNING id, server_id, action, payload",
    )
    .bind(node_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read command queue"))?;
    let commands = row
        .and_then(|(id, server_id, action, payload)| {
            Some(NodeCommand {
                command_id: Uuid::parse_str(&id).ok()?,
                server_id: Uuid::parse_str(&server_id).ok()?,
                action: match action.as_str() {
                    "create" => NodeCommandAction::Create,
                    "delete" => NodeCommandAction::Delete,
                    "reconfigure" => NodeCommandAction::Reconfigure,
                    "send_input" => NodeCommandAction::SendInput,
                    "file_list" => NodeCommandAction::FileList,
                    "file_read" => NodeCommandAction::FileRead,
                    "file_write" => NodeCommandAction::FileWrite,
                    "file_mkdir" => NodeCommandAction::FileMkdir,
                    "file_delete" => NodeCommandAction::FileDelete,
                    "file_download" => NodeCommandAction::FileDownload,
                    "file_upload" => NodeCommandAction::FileUpload,
                    "file_rename" => NodeCommandAction::FileRename,
                    "file_move" => NodeCommandAction::FileMove,
                    "file_copy" => NodeCommandAction::FileCopy,
                    "file_archive" => NodeCommandAction::FileArchive,
                    "file_extract" => NodeCommandAction::FileExtract,
                    "start" => NodeCommandAction::Start,
                    "stop" => NodeCommandAction::Stop,
                    "restart" => NodeCommandAction::Restart,
                    "kill" => NodeCommandAction::Kill,
                    _ => return None,
                },
                spec: if action.as_str() == "send_input" {
                    None
                } else {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str(value).ok())
                },
                input: if action.as_str() == "send_input" {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str::<ConsoleInputRequest>(value).ok())
                        .map(|input| input.command)
                } else {
                    None
                },
                file_path: if matches!(
                    action.as_str(),
                    "file_list"
                        | "file_read"
                        | "file_write"
                        | "file_mkdir"
                        | "file_delete"
                        | "file_download"
                        | "file_upload"
                        | "file_rename"
                        | "file_move"
                        | "file_copy"
                        | "file_archive"
                        | "file_extract"
                ) {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str::<FileRequest>(value).ok())
                        .map(|request| request.path)
                } else {
                    None
                },
                file_content: if action.as_str() == "file_write" {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str::<FileWriteRequest>(value).ok())
                        .map(|request| request.content)
                } else {
                    None
                },
                file_content_base64: if action.as_str() == "file_upload" {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str::<FileUploadRequest>(value).ok())
                        .map(|request| request.content_base64)
                } else {
                    None
                },
                file_destination: if matches!(
                    action.as_str(),
                    "file_rename" | "file_move" | "file_copy" | "file_archive" | "file_extract"
                ) {
                    payload
                        .as_ref()
                        .and_then(|value| serde_json::from_str::<FileTransferRequest>(value).ok())
                        .map(|request| request.destination)
                } else {
                    None
                },
            })
        })
        .into_iter()
        .collect();
    Ok(Json(commands))
}

async fn report_node_command_result(
    State(state): State<AppState>,
    Path((node_id, command_id)): Path<(String, String)>,
    headers: HeaderMap,
    Json(request): Json<CommandResultRequest>,
) -> Result<StatusCode, ApiError> {
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let command_id = Uuid::parse_str(&command_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    authorize_node(&state.pool, &headers, node_id).await?;
    let error = request
        .error
        .map(|message| message.chars().take(512).collect::<String>());
    let status = if request.succeeded {
        "succeeded"
    } else {
        "failed"
    };
    let output_json = request
        .output
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|_| ApiError(StatusCode::BAD_REQUEST, "invalid command output"))?;
    if output_json
        .as_ref()
        .is_some_and(|output| output.len() > 1_500_000)
    {
        return Err(ApiError(
            StatusCode::BAD_REQUEST,
            "command output exceeds the limit",
        ));
    }
    let mut transaction = state.pool.begin().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not save command result",
        )
    })?;
    let command = sqlx::query_as::<_, (String, String)>(
        "SELECT server_id, action FROM node_commands WHERE id = ? AND node_id = ? AND status = 'processing'",
    )
    .bind(command_id.to_string())
    .bind(node_id.to_string())
    .fetch_optional(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read command"))?
    .ok_or(ApiError(StatusCode::CONFLICT, "command is not pending"))?;
    if command.1 == "delete" && request.succeeded {
        let databases = sqlx::query_as::<_, (String, String)>(
            "SELECT database_name, database_user FROM server_databases WHERE server_id = ?",
        )
        .bind(&command.0)
        .fetch_all(&mut *transaction)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not read server databases",
            )
        })?;
        for (database, user) in &databases {
            let suffix = Uuid::parse_str(&command.0)
                .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid server id"))?
                .simple()
                .to_string();
            if database != &format!("elyn_{suffix}") || user != &format!("elynu_{suffix}") {
                return Err(ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "server database metadata failed validation",
                ));
            }
        }
        if !databases.is_empty() {
            let mysql = state.server_database.as_ref().ok_or(ApiError(
                StatusCode::SERVICE_UNAVAILABLE,
                "server databases exist but MySQL cleanup is unavailable; configure ELYNS_SERVER_DATABASE_URL before deletion",
            ))?;
            for (database, user) in &databases {
                sqlx::query(&format!("DROP USER IF EXISTS '{user}'@'%'"))
                    .execute(&mysql.pool)
                    .await
                    .map_err(|_| {
                        ApiError(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "could not remove managed MySQL user; deletion can be retried",
                        )
                    })?;
                sqlx::query(&format!("DROP DATABASE IF EXISTS `{database}`"))
                    .execute(&mysql.pool)
                    .await
                    .map_err(|_| {
                        ApiError(
                            StatusCode::SERVICE_UNAVAILABLE,
                            "could not remove managed MySQL database; deletion can be retried",
                        )
                    })?;
            }
        }
        sqlx::query("DELETE FROM server_databases WHERE server_id = ?")
            .bind(&command.0)
            .execute(&mut *transaction)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not remove server database records",
                )
            })?;
        sqlx::query("DELETE FROM servers WHERE id = ?")
            .bind(&command.0)
            .execute(&mut *transaction)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not remove server record",
                )
            })?;
        sqlx::query("UPDATE node_commands SET status = 'succeeded', error = NULL, result_json = ?, payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE id = ? AND node_id = ? AND status = 'processing'")
            .bind(output_json).bind(command_id.to_string()).bind(node_id.to_string())
            .execute(&mut *transaction).await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save deletion result"))?;
        transaction.commit().await.map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not commit server deletion",
            )
        })?;
        return Ok(StatusCode::NO_CONTENT);
    }
    let result = sqlx::query(
        "UPDATE node_commands SET status = ?, error = ?, result_json = ?, payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE id = ? AND node_id = ? AND status = 'processing'",
    )
    .bind(status)
    .bind(error.clone())
    .bind(output_json)
    .bind(command_id.to_string())
    .bind(node_id.to_string())
    .execute(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save command result"))?;
    if result.rows_affected() != 1 {
        return Err(ApiError(StatusCode::CONFLICT, "command is not pending"));
    }
    sqlx::query("UPDATE backup_schedules SET last_status = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE last_command_id = ?")
        .bind(status)
        .bind(command_id.to_string())
        .execute(&mut *transaction)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update backup schedule state"))?;
    let server_status = if !request.succeeded {
        "error"
    } else {
        match command.1.as_str() {
            "create" | "reconfigure" | "stop" | "kill" => "offline",
            "start" | "restart" => "running",
            _ => "error",
        }
    };
    sqlx::query(
        "UPDATE servers SET status = ?, last_error = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND last_command_id = ?",
    )
    .bind(server_status)
    .bind(if request.succeeded { None } else { error.clone() })
    .bind(&command.0)
    .bind(command_id.to_string())
    .execute(&mut *transaction)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update server state"))?;
    if command.1 == "delete" {
        sqlx::query("UPDATE servers SET deletion_command_id = NULL, status = 'error', last_error = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND deletion_command_id = ?")
            .bind(error.clone()).bind(&command.0).bind(command_id.to_string())
            .execute(&mut *transaction).await
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not schedule deletion retry"))?;
    }
    transaction.commit().await.map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not commit command result",
        )
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_node_command_status(
    State(state): State<AppState>,
    Path((node_id, command_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<CommandStatusResponse>, ApiError> {
    authorize_operator(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let node_id = Uuid::parse_str(&node_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    let command_id = Uuid::parse_str(&command_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    let row = sqlx::query_as::<_, (String, String, String, String, Option<String>, String, Option<String>, Option<String>)>(
        "SELECT id, server_id, action, status, error, created_at, completed_at, result_json FROM node_commands WHERE id = ? AND node_id = ?",
    )
    .bind(command_id.to_string())
    .bind(node_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read command status"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    let permission = match row.2.as_str() {
        "file_list" | "file_read" | "file_download" => "files_read",
        "file_write" | "file_mkdir" | "file_delete" | "file_upload" | "file_rename"
        | "file_move" | "file_copy" | "file_archive" | "file_extract" => "files_write",
        "send_input" => "console_input",
        "reconfigure" => "config",
        "create" | "start" | "stop" | "restart" | "kill" => "power",
        _ => "view",
    };
    authorize_server_access(
        &state.pool,
        &headers,
        state.bootstrap_token.as_deref(),
        &row.1,
        permission,
    )
    .await?;
    Ok(Json(CommandStatusResponse {
        command_id: Uuid::parse_str(&row.0)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid command record"))?,
        server_id: Uuid::parse_str(&row.1)
            .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "invalid command record"))?,
        action: row.2,
        status: row.3,
        error: row.4,
        created_at: row.5,
        completed_at: row.6,
        result: row.7.and_then(|json| serde_json::from_str(&json).ok()),
    }))
}

async fn authorize_node(
    pool: &SqlitePool,
    headers: &HeaderMap,
    node_id: Uuid,
) -> Result<(), ApiError> {
    let token = bearer_token(headers).ok_or(ApiError(
        StatusCode::UNAUTHORIZED,
        "invalid node credentials",
    ))?;
    let credential_hash = token_hash(token);
    let active = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM nodes WHERE id = ? AND credential_hash = ? AND revoked_at IS NULL",
    )
    .bind(node_id.to_string())
    .bind(credential_hash.as_slice())
    .fetch_one(pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not authenticate node",
        )
    })?;
    if active != 1 {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid node credentials",
        ));
    }
    Ok(())
}

async fn rotate_node_credential(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<NodeCredentialResponse>, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let node = sqlx::query_as::<_, (String, Option<Vec<u8>>, Option<String>)>(
        "SELECT name, credential_hash, revoked_at FROM nodes WHERE id = ?",
    )
    .bind(node_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read node"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    if node.2.is_some() {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "node credential was revoked",
        ));
    }
    let previous_hash = node.1.ok_or(ApiError(
        StatusCode::CONFLICT,
        "node has no active credential",
    ))?;

    let token = new_node_token();
    let credential_hash = token_hash(&token);
    let result = sqlx::query(
        "UPDATE nodes SET credential_hash = ?, status = 'offline' WHERE id = ? AND credential_hash = ? AND revoked_at IS NULL",
    )
        .bind(credential_hash.as_slice())
        .bind(node_id.to_string())
        .bind(previous_hash)
        .execute(&state.pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not rotate credential",
            )
        })?;
    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::CONFLICT,
            "node credential changed; retry rotation",
        ));
    }
    audit_request(
        &state.pool,
        &headers,
        "node.credential_rotate",
        "node",
        Some(&node_id.to_string()),
    )
    .await?;

    Ok(Json(NodeCredentialResponse {
        node_id,
        name: node.0,
        token,
    }))
}

async fn revoke_node_credential(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, ApiError> {
    authorize_admin(&state.pool, &headers, state.bootstrap_token.as_deref()).await?;
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let result = sqlx::query(
        "UPDATE nodes SET credential_hash = NULL, status = 'revoked', revoked_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND revoked_at IS NULL",
    )
    .bind(node_id.to_string())
    .execute(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not revoke credential"))?;
    if result.rows_affected() != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "active node not found"));
    }
    sqlx::query(
        "UPDATE node_commands SET status = 'failed', error = 'node revoked', payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE node_id = ? AND status IN ('queued', 'processing')",
    )
    .bind(node_id.to_string())
    .execute(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not cancel node commands"))?;
    audit_request(
        &state.pool,
        &headers,
        "node.credential_revoke",
        "node",
        Some(&node_id.to_string()),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

fn authorize_bootstrap(
    headers: &HeaderMap,
    configured_token: Option<&str>,
) -> Result<(), ApiError> {
    let expected = configured_token.ok_or(ApiError(
        StatusCode::SERVICE_UNAVAILABLE,
        "node provisioning is disabled",
    ))?;
    let provided = bearer_token(headers).ok_or(ApiError(
        StatusCode::UNAUTHORIZED,
        "invalid bootstrap credentials",
    ))?;
    if constant_time_eq(expected.as_bytes(), provided.as_bytes()) {
        Ok(())
    } else {
        Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid bootstrap credentials",
        ))
    }
}

async fn authorize_operator(
    pool: &SqlitePool,
    headers: &HeaderMap,
    bootstrap_token: Option<&str>,
) -> Result<AuthenticatedUser, ApiError> {
    if session_cookie(headers).is_some() {
        return authenticated_user(pool, headers).await;
    }
    if bearer_token(headers).is_some() {
        if let Ok(user) = authenticated_user(pool, headers).await {
            return Ok(user);
        }
    }
    let has_valid_bootstrap =
        bootstrap_token
            .zip(bearer_token(headers))
            .is_some_and(|(expected, provided)| {
                constant_time_eq(expected.as_bytes(), provided.as_bytes())
            });
    if has_valid_bootstrap {
        let user_count = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM users")
            .fetch_one(pool)
            .await
            .map_err(|_| {
                ApiError(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "could not check account setup",
                )
            })?;
        if user_count == 0 {
            return Ok(AuthenticatedUser {
                id: "bootstrap".to_owned(),
                username: "bootstrap".to_owned(),
                role: "admin".to_owned(),
                api_scopes: None,
            });
        }
    }
    if bootstrap_token.is_none() {
        return Err(ApiError(
            StatusCode::SERVICE_UNAVAILABLE,
            "operator authentication is not configured",
        ));
    }
    Err(ApiError(
        StatusCode::UNAUTHORIZED,
        "authentication required",
    ))
}

async fn authorize_admin(
    pool: &SqlitePool,
    headers: &HeaderMap,
    bootstrap_token: Option<&str>,
) -> Result<AuthenticatedUser, ApiError> {
    let user = authorize_operator(pool, headers, bootstrap_token).await?;
    if user
        .api_scopes
        .as_ref()
        .is_some_and(|scopes| !scopes.iter().any(|scope| scope == "admin"))
    {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "API token requires admin scope",
        ));
    }
    if user.role != "admin" {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "administrator role required",
        ));
    }
    Ok(user)
}

async fn authorize_writer(
    pool: &SqlitePool,
    headers: &HeaderMap,
    bootstrap_token: Option<&str>,
) -> Result<AuthenticatedUser, ApiError> {
    let user = authorize_operator(pool, headers, bootstrap_token).await?;
    if user.api_scopes.as_ref().is_some_and(|scopes| {
        !scopes
            .iter()
            .any(|scope| scope == "write" || scope == "admin")
    }) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "API token requires write scope",
        ));
    }
    if user.role == "readonly" {
        return Err(ApiError(StatusCode::FORBIDDEN, "operator role required"));
    }
    Ok(user)
}

async fn authorize_server_access(
    pool: &SqlitePool,
    headers: &HeaderMap,
    bootstrap_token: Option<&str>,
    server_id: &str,
    permission: &str,
) -> Result<AuthenticatedUser, ApiError> {
    let actor = authorize_operator(pool, headers, bootstrap_token).await?;
    if actor.api_scopes.as_ref().is_some_and(|scopes| {
        !(scopes.iter().any(|scope| scope == "admin")
            || (permission == "view" && scopes.iter().any(|scope| scope == "read"))
            || (permission != "view" && scopes.iter().any(|scope| scope == "write")))
    }) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "API token scope does not allow this server action",
        ));
    }
    if actor.role == "admin" {
        return Ok(actor);
    }
    let server_uuid = Uuid::parse_str(server_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "server not found"))?;
    if permission != "view" {
        let suspended = sqlx::query_scalar::<_, i64>(
            "SELECT COUNT(*) FROM servers WHERE id = ? AND suspended_at IS NOT NULL",
        )
        .bind(server_uuid.to_string())
        .fetch_one(pool)
        .await
        .map_err(|_| {
            ApiError(
                StatusCode::INTERNAL_SERVER_ERROR,
                "could not check server state",
            )
        })?;
        if suspended != 0 {
            return Err(ApiError(StatusCode::FORBIDDEN, "server is suspended"));
        }
    }
    let allowed = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM servers WHERE id = ? AND (owner_user_id = ? OR EXISTS (SELECT 1 FROM server_permissions WHERE server_id = servers.id AND user_id = ? AND permission = ?))")
        .bind(server_uuid.to_string()).bind(&actor.id).bind(&actor.id).bind(permission)
        .fetch_one(pool).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check server permission"))?;
    if allowed != 1 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "server not found or permission denied",
        ));
    }
    Ok(actor)
}

async fn authorize_server_owner(
    pool: &SqlitePool,
    headers: &HeaderMap,
    bootstrap_token: Option<&str>,
    server_id: &str,
) -> Result<AuthenticatedUser, ApiError> {
    let actor = authorize_operator(pool, headers, bootstrap_token).await?;
    if actor.api_scopes.as_ref().is_some_and(|scopes| {
        !scopes
            .iter()
            .any(|scope| scope == "write" || scope == "admin")
    }) {
        return Err(ApiError(
            StatusCode::FORBIDDEN,
            "API token requires write scope",
        ));
    }
    if actor.role == "admin" {
        return Ok(actor);
    }
    let owns = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM servers WHERE id = ? AND owner_user_id = ?",
    )
    .bind(server_id)
    .bind(&actor.id)
    .fetch_one(pool)
    .await
    .map_err(|_| {
        ApiError(
            StatusCode::INTERNAL_SERVER_ERROR,
            "could not check server owner",
        )
    })?;
    if owns != 1 {
        return Err(ApiError(
            StatusCode::NOT_FOUND,
            "server not found or owner permission required",
        ));
    }
    Ok(actor)
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len() && bool::from(left.ct_eq(right))
}

fn token_hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

fn new_node_token() -> String {
    let mut token = [0_u8; 32];
    OsRng.fill_bytes(&mut token);
    hex::encode(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{to_bytes, Body},
        http::Request,
    };
    use serde_json::Value;
    use tower::ServiceExt;

    async fn test_app() -> Router {
        test_app_with_console_receiver().await.0
    }

    async fn test_app_with_console_receiver(
    ) -> (Router, tokio::sync::broadcast::Receiver<ConsoleEvent>) {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite should open");
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("node migration should apply");
        let (console_events, receiver) = tokio::sync::broadcast::channel(256);
        (
            build_router(AppState {
                pool,
                server_database: None,
                bootstrap_token: Some("bootstrap-secret-012345678901234567890".to_owned()),
                console_events,
                console_tickets: Arc::new(Mutex::new(HashMap::new())),
                login_failures: Arc::new(Mutex::new(HashMap::new())),
            }),
            receiver,
        )
    }

    fn request(method: &str, uri: &str, token: Option<&str>, body: Option<&str>) -> Request<Body> {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        if body.is_some() {
            builder = builder.header("content-type", "application/json");
        }
        builder
            .body(body.map_or_else(Body::empty, |body| Body::from(body.to_owned())))
            .expect("request should be valid")
    }

    async fn response_json(response: Response) -> Value {
        let body = to_bytes(response.into_body(), usize::MAX)
            .await
            .expect("response body should be readable");
        serde_json::from_slice(&body).expect("response should be valid JSON")
    }

    #[tokio::test]
    async fn health_reports_database_connection() {
        let app = test_app().await;
        let response = app
            .oneshot(request("GET", "/api/v1/health", None, None))
            .await
            .expect("router should respond");
        assert_eq!(response.status(), StatusCode::OK);
        let body = response_json(response).await;
        assert_eq!(body["status"], "ok");
        assert_eq!(body["database"], "ok");
    }

    #[tokio::test]
    async fn initial_admin_setup_and_revocable_session_work() {
        let app = test_app().await;
        let bootstrap = "bootstrap-secret-012345678901234567890";
        let setup = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/setup",
                Some(bootstrap),
                Some(r#"{"username":"admin","password":"a-long-test-password-123"}"#),
            ))
            .await
            .unwrap();
        assert_eq!(setup.status(), StatusCode::CREATED);
        let repeated = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/setup",
                Some(bootstrap),
                Some(r#"{"username":"second","password":"a-long-test-password-456"}"#),
            ))
            .await
            .unwrap();
        assert_eq!(repeated.status(), StatusCode::CONFLICT);
        let login = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(r#"{"username":"admin","password":"a-long-test-password-123"}"#),
            ))
            .await
            .unwrap();
        assert_eq!(login.status(), StatusCode::OK);
        let cookie = login
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        assert!(cookie.contains("HttpOnly; Secure; SameSite=Strict"));
        assert!(!cookie.contains("a-long-test-password-123"));
        let session = cookie.split(';').next().unwrap().to_owned();
        let bootstrap_operator = app
            .clone()
            .oneshot(request("GET", "/api/v1/nodes", Some(bootstrap), None))
            .await
            .unwrap();
        assert_eq!(bootstrap_operator.status(), StatusCode::UNAUTHORIZED);
        let mut operator_request = request("GET", "/api/v1/nodes", None, None);
        operator_request
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone()
                .oneshot(operator_request)
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let mut admin_me = request("GET", "/api/v1/auth/me", None, None);
        admin_me
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let admin_id = response_json(app.clone().oneshot(admin_me).await.unwrap()).await["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut demote_last_admin = request(
            "POST",
            &format!("/api/v1/users/{admin_id}/role"),
            None,
            Some(r#"{"role":"operator"}"#),
        );
        demote_last_admin
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone()
                .oneshot(demote_last_admin)
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let mut create_viewer = request(
            "POST",
            "/api/v1/users",
            None,
            Some(r#"{"username":"viewer","password":"viewer-password-123","role":"readonly"}"#),
        );
        create_viewer
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone().oneshot(create_viewer).await.unwrap().status(),
            StatusCode::CREATED
        );
        let viewer_login = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/auth/login",
                None,
                Some(r#"{"username":"viewer","password":"viewer-password-123"}"#),
            ))
            .await
            .unwrap();
        let viewer_cookie = viewer_login
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        assert_eq!(response_json(viewer_login).await["role"], "readonly");
        let mut viewer_users = request("GET", "/api/v1/users", None, None);
        viewer_users.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone().oneshot(viewer_users).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        let mut viewer_read = request("GET", "/api/v1/nodes", None, None);
        viewer_read.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone().oneshot(viewer_read).await.unwrap().status(),
            StatusCode::OK
        );
        let mut viewer_write = request(
            "POST",
            "/api/v1/servers/not-a-uuid/power",
            None,
            Some(r#"{"action":"start"}"#),
        );
        viewer_write.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone().oneshot(viewer_write).await.unwrap().status(),
            StatusCode::NOT_FOUND
        );
        let mut create_node = request(
            "POST",
            "/api/v1/nodes",
            None,
            Some(r#"{"name":"owned-node"}"#),
        );
        create_node
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let node = response_json(app.clone().oneshot(create_node).await.unwrap()).await;
        let node_id = node["node_id"].as_str().unwrap().to_owned();
        let node_token = node["token"].as_str().unwrap();
        assert_eq!(
            app.clone()
                .oneshot(request(
                    "POST",
                    &format!("/api/v1/nodes/{node_id}/heartbeat"),
                    Some(node_token),
                    Some(r#"{"protocol_version":1}"#)
                ))
                .await
                .unwrap()
                .status(),
            StatusCode::NO_CONTENT
        );
        let server_body = serde_json::json!({"node_id":node_id,"name":"private-server","image":"ghcr.io/example/game:1","memory_bytes":536870912_u64,"cpu_millis":1000,"process_limit":256,"startup_command":null,"environment":{},"ports":[]}).to_string();
        let mut create_server = request("POST", "/api/v1/servers", None, Some(&server_body));
        create_server
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let created = response_json(app.clone().oneshot(create_server).await.unwrap()).await;
        let server_id = created["server"]["id"].as_str().unwrap().to_owned();
        let mut viewer_server_list = request("GET", "/api/v1/servers", None, None);
        viewer_server_list.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert!(
            response_json(app.clone().oneshot(viewer_server_list).await.unwrap())
                .await
                .as_array()
                .unwrap()
                .is_empty()
        );
        let mut grant_view = request(
            "POST",
            &format!("/api/v1/servers/{server_id}/permissions"),
            None,
            Some(r#"{"username":"viewer","permission":"view"}"#),
        );
        grant_view
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone().oneshot(grant_view).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        let mut viewer_server_detail =
            request("GET", &format!("/api/v1/servers/{server_id}"), None, None);
        viewer_server_detail.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone()
                .oneshot(viewer_server_detail)
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );
        let mut grant_power = request(
            "POST",
            &format!("/api/v1/servers/{server_id}/permissions"),
            None,
            Some(r#"{"username":"viewer","permission":"power"}"#),
        );
        grant_power
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone().oneshot(grant_power).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        let mut viewer_power = request(
            "POST",
            &format!("/api/v1/servers/{server_id}/power"),
            None,
            Some(r#"{"action":"start"}"#),
        );
        viewer_power.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone().oneshot(viewer_power).await.unwrap().status(),
            StatusCode::CONFLICT
        );
        let mut list_users = request("GET", "/api/v1/users", None, None);
        list_users
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let users = response_json(app.clone().oneshot(list_users).await.unwrap()).await;
        let viewer_id = users
            .as_array()
            .unwrap()
            .iter()
            .find(|user| user["username"] == "viewer")
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let mut disable_viewer = request(
            "POST",
            &format!("/api/v1/users/{viewer_id}/disable"),
            None,
            None,
        );
        disable_viewer
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone().oneshot(disable_viewer).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        let mut viewer_revoked = request("GET", "/api/v1/nodes", None, None);
        viewer_revoked.headers_mut().insert(
            header::COOKIE,
            HeaderValue::from_str(&viewer_cookie).unwrap(),
        );
        assert_eq!(
            app.clone().oneshot(viewer_revoked).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        let mut me_request = request("GET", "/api/v1/auth/me", None, None);
        me_request
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let me = app.clone().oneshot(me_request).await.unwrap();
        assert_eq!(me.status(), StatusCode::OK);
        assert_eq!(response_json(me).await["username"], "admin");
        let mut audit_request = request("GET", "/api/v1/audit", None, None);
        audit_request
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        let audit = response_json(app.clone().oneshot(audit_request).await.unwrap()).await;
        assert!(audit
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["action"] == "login"));
        let mut logout_request = request("POST", "/api/v1/auth/logout", None, None);
        logout_request
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.clone().oneshot(logout_request).await.unwrap().status(),
            StatusCode::NO_CONTENT
        );
        let mut expired_request = request("GET", "/api/v1/auth/me", None, None);
        expired_request
            .headers_mut()
            .insert(header::COOKIE, HeaderValue::from_str(&session).unwrap());
        assert_eq!(
            app.oneshot(expired_request).await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn login_throttle_uses_bounded_exponential_cooldown() {
        let attempts = Mutex::new(HashMap::new());
        for _ in 0..4 {
            record_login_failure(&attempts, "admin".to_owned()).unwrap();
        }
        assert!(!login_is_throttled(&attempts, "admin").unwrap());
        record_login_failure(&attempts, "admin".to_owned()).unwrap();
        assert!(login_is_throttled(&attempts, "admin").unwrap());
        attempts.lock().unwrap().insert(
            "admin".to_owned(),
            (10, Instant::now() - Duration::from_secs(40)),
        );
        assert!(!login_is_throttled(&attempts, "admin").unwrap());
    }

    #[tokio::test]
    async fn node_provisioning_is_disabled_without_bootstrap_token() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite should open");
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("node migration should apply");
        let app = build_router(AppState {
            pool,
            server_database: None,
            bootstrap_token: None,
            console_events: tokio::sync::broadcast::channel(256).0,
            console_tickets: Arc::new(Mutex::new(HashMap::new())),
            login_failures: Arc::new(Mutex::new(HashMap::new())),
        });
        let response = app
            .oneshot(request(
                "POST",
                "/api/v1/nodes",
                Some("bootstrap-secret-012345678901234567890"),
                Some(r#"{"name":"node-a"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    }

    #[tokio::test]
    async fn node_credentials_are_authenticated_rotated_and_revoked() {
        let app = test_app().await;
        let bootstrap = "bootstrap-secret-012345678901234567890";
        let unauthorized = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/nodes",
                Some("wrong-bootstrap-secret"),
                Some(r#"{"name":"node-a"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let created = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/nodes",
                Some(bootstrap),
                Some(r#"{"name":"node-a"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(created.status(), StatusCode::CREATED);
        let created = response_json(created).await;
        let node_id = created["node_id"].as_str().expect("node id");
        let old_token = created["token"].as_str().expect("node token").to_owned();
        assert_eq!(old_token.len(), 64);

        let heartbeat_uri = format!("/api/v1/nodes/{node_id}/heartbeat");
        let heartbeat = app
            .clone()
            .oneshot(request(
                "POST",
                &heartbeat_uri,
                Some(&old_token),
                Some(r#"{"protocol_version":1}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(heartbeat.status(), StatusCode::NO_CONTENT);

        let rotate_uri = format!("/api/v1/nodes/{node_id}/credentials");
        let rotated = app
            .clone()
            .oneshot(request("POST", &rotate_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(rotated.status(), StatusCode::OK);
        let rotated = response_json(rotated).await;
        let new_token = rotated["token"].as_str().expect("rotated token").to_owned();
        assert_ne!(old_token, new_token);

        let old_heartbeat = app
            .clone()
            .oneshot(request(
                "POST",
                &heartbeat_uri,
                Some(&old_token),
                Some(r#"{"protocol_version":1}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(old_heartbeat.status(), StatusCode::UNAUTHORIZED);
        let new_heartbeat = app
            .clone()
            .oneshot(request(
                "POST",
                &heartbeat_uri,
                Some(&new_token),
                Some(r#"{"protocol_version":1,"metrics":{"cpu_percent":23.5,"memory_total_bytes":8589934592,"memory_used_bytes":4294967296,"load_average":[1.2,0.8,0.4],"uptime_seconds":3600}}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(new_heartbeat.status(), StatusCode::NO_CONTENT);
        let nodes = app
            .clone()
            .oneshot(request("GET", "/api/v1/nodes", Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(
            response_json(nodes).await[0]["metrics"]["memory_used_bytes"],
            4294967296_u64
        );
        let node_history = app
            .clone()
            .oneshot(request(
                "GET",
                &format!("/api/v1/nodes/{node_id}/metrics?range=5m"),
                Some(bootstrap),
                None,
            ))
            .await
            .expect("router should respond");
        assert_eq!(
            response_json(node_history).await.as_array().unwrap().len(),
            1
        );

        let revoked = app
            .clone()
            .oneshot(request("DELETE", &rotate_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(revoked.status(), StatusCode::NO_CONTENT);
        let revoked_heartbeat = app
            .oneshot(request(
                "POST",
                &heartbeat_uri,
                Some(&new_token),
                Some(r#"{"protocol_version":1}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(revoked_heartbeat.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn server_creation_listing_and_lifecycle_are_authenticated() {
        let (app, mut console_receiver) = test_app_with_console_receiver().await;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let ws_address = listener.local_addr().unwrap();
        let ws_app = app.clone();
        let ws_server = tokio::spawn(async move {
            axum::serve(listener, ws_app).await.unwrap();
        });
        let bootstrap = "bootstrap-secret-012345678901234567890";
        let created = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/nodes",
                Some(bootstrap),
                Some(r#"{"name":"node-command-test"}"#),
            ))
            .await
            .expect("router should respond");
        let node = response_json(created).await;
        let node_id = node["node_id"].as_str().expect("node id");
        let token = node["token"].as_str().expect("node token");
        let heartbeat = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("/api/v1/nodes/{node_id}/heartbeat"),
                Some(token),
                Some(r#"{"protocol_version":1}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(heartbeat.status(), StatusCode::NO_CONTENT);

        let create_server = app
            .clone()
            .oneshot(request(
                "POST",
                "/api/v1/servers",
                Some(bootstrap),
                Some(&format!(
                    r#"{{"node_id":"{node_id}","name":"survival","image":"ghcr.io/example/game:1","memory_bytes":536870912,"cpu_millis":1000,"process_limit":256,"startup_command":"./start.sh","environment":{{"PORT":"25565"}},"ports":[{{"bind_address":"127.0.0.1","host_port":25565,"container_port":25565,"protocol":"tcp"}}]}}"#
                )),
            ))
            .await
            .expect("router should respond");
        assert_eq!(create_server.status(), StatusCode::ACCEPTED);
        let created_server = response_json(create_server).await;
        let server_id = created_server["server"]["id"]
            .as_str()
            .expect("server id")
            .to_owned();
        let command_id = created_server["command_id"]
            .as_str()
            .expect("command id")
            .to_owned();
        assert_eq!(created_server["server"]["status"], "installing");

        let list = app
            .clone()
            .oneshot(request("GET", "/api/v1/servers", Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(list.status(), StatusCode::OK);
        assert_eq!(response_json(list).await.as_array().unwrap().len(), 1);

        let detail_uri = format!("/api/v1/servers/{server_id}");
        let detail = app
            .clone()
            .oneshot(request("GET", &detail_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(detail.status(), StatusCode::OK);
        assert_eq!(response_json(detail).await["environment"]["PORT"], "25565");

        let commands_uri = format!("/api/v1/nodes/{node_id}/commands");
        let unauthorized = app
            .clone()
            .oneshot(request(
                "GET",
                &commands_uri,
                Some("wrong-node-token"),
                None,
            ))
            .await
            .expect("router should respond");
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);

        let poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        assert_eq!(poll.status(), StatusCode::OK);
        let commands = response_json(poll).await;
        assert_eq!(commands.as_array().expect("command list").len(), 1);
        assert_eq!(commands[0]["command_id"], command_id);
        assert_eq!(commands[0]["server_id"], server_id.to_string());
        assert_eq!(commands[0]["action"], "create");
        assert_eq!(commands[0]["spec"]["image"], "ghcr.io/example/game:1");

        let result_uri = format!("{commands_uri}/{command_id}/result");
        let reported = app
            .clone()
            .oneshot(request(
                "POST",
                &result_uri,
                Some(token),
                Some(r#"{"succeeded":true}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(reported.status(), StatusCode::NO_CONTENT);

        let detail = app
            .clone()
            .oneshot(request("GET", &detail_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(response_json(detail).await["status"], "offline");

        let status_uri = format!("{commands_uri}/{command_id}");
        let status_response = app
            .clone()
            .oneshot(request("GET", &status_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(status_response.status(), StatusCode::OK);
        assert_eq!(response_json(status_response).await["status"], "succeeded");

        let empty_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        assert_eq!(response_json(empty_poll).await, serde_json::json!([]));

        let config_uri = format!("{detail_uri}/config");
        let config_update = app.clone().oneshot(request(
            "POST", &config_uri, Some(bootstrap),
            Some(r#"{"image":"ghcr.io/example/game:2","memory_bytes":1073741824,"cpu_millis":1500,"process_limit":300,"startup_command":"./run.sh","environment":{"PORT":"25566"},"ports":[{"bind_address":"127.0.0.1","host_port":25566,"container_port":25566,"protocol":"tcp"}]}"#),
        )).await.expect("router should respond");
        assert_eq!(config_update.status(), StatusCode::ACCEPTED);
        let config_command_id = response_json(config_update).await["command_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let config_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let config_command = response_json(config_poll).await;
        assert_eq!(config_command[0]["action"], "reconfigure");
        assert_eq!(config_command[0]["spec"]["image"], "ghcr.io/example/game:2");
        let config_result = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{commands_uri}/{config_command_id}/result"),
                Some(token),
                Some(r#"{"succeeded":true}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(config_result.status(), StatusCode::NO_CONTENT);
        let updated_detail = app
            .clone()
            .oneshot(request("GET", &detail_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        let updated_detail = response_json(updated_detail).await;
        assert_eq!(updated_detail["image"], "ghcr.io/example/game:2");
        assert_eq!(updated_detail["ports"][0]["host_port"], 25566);

        let duplicate_result = app
            .clone()
            .oneshot(request(
                "POST",
                &result_uri,
                Some(token),
                Some(r#"{"succeeded":true}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(duplicate_result.status(), StatusCode::CONFLICT);

        let start = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/power"),
                Some(bootstrap),
                Some(r#"{"action":"start"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(start.status(), StatusCode::ACCEPTED);
        let start_command_id = response_json(start).await["command_id"]
            .as_str()
            .expect("start command id")
            .to_owned();
        let invalid_transition = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/power"),
                Some(bootstrap),
                Some(r#"{"action":"stop"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(invalid_transition.status(), StatusCode::CONFLICT);

        let start_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let start_command = response_json(start_poll).await;
        assert_eq!(start_command[0]["command_id"], start_command_id);
        assert_eq!(start_command[0]["action"], "start");
        let start_result_uri = format!("{commands_uri}/{start_command_id}/result");
        let start_reported = app
            .clone()
            .oneshot(request(
                "POST",
                &start_result_uri,
                Some(token),
                Some(r#"{"succeeded":true}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(start_reported.status(), StatusCode::NO_CONTENT);
        let running_detail = app
            .clone()
            .oneshot(request("GET", &detail_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(response_json(running_detail).await["status"], "running");
        let running_config = app
            .clone()
            .oneshot(request(
                "POST",
                &config_uri,
                Some(bootstrap),
                Some(r#"{"image":"ghcr.io/example/game:3","memory_bytes":1073741824,"cpu_millis":1500,"process_limit":300,"startup_command":null,"environment":{},"ports":[]}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(running_config.status(), StatusCode::CONFLICT);
        let ticket_response = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/console/ticket"),
                Some(bootstrap),
                None,
            ))
            .await
            .expect("router should respond");
        assert_eq!(ticket_response.status(), StatusCode::OK);
        let ticket = response_json(ticket_response).await["ticket"]
            .as_str()
            .unwrap()
            .to_owned();
        assert_eq!(ticket.len(), 64);
        let (mut websocket, _) = tokio_tungstenite::connect_async(format!(
            "ws://{ws_address}{detail_uri}/console?ticket={ticket}"
        ))
        .await
        .expect("one-use console ticket should open WebSocket");
        let log_ingest = app.clone().oneshot(request(
            "POST", &format!("/api/v1/nodes/{node_id}/servers/{server_id}/console"), Some(token),
            Some(r#"{"lines":[{"stream":"stdout","line":"server ready"},{"stream":"stderr","line":"warning"}]}"#),
        )).await.expect("router should respond");
        assert_eq!(log_ingest.status(), StatusCode::NO_CONTENT);
        let forwarded = console_receiver
            .try_recv()
            .expect("stdout should be broadcast");
        assert_eq!(forwarded.server_id.to_string(), server_id);
        assert_eq!(forwarded.stream, "stdout");
        assert_eq!(forwarded.line, "server ready");
        let forwarded = console_receiver
            .try_recv()
            .expect("stderr should be broadcast");
        assert_eq!(forwarded.stream, "stderr");
        use futures_util::StreamExt;
        let streamed = tokio::time::timeout(std::time::Duration::from_secs(2), websocket.next())
            .await
            .expect("console stream should deliver promptly")
            .expect("WebSocket should remain connected")
            .expect("frame should be valid");
        let streamed: Value =
            serde_json::from_str(&streamed.into_text().expect("console uses text frames")).unwrap();
        assert_eq!(streamed["server_id"], server_id);
        assert_eq!(streamed["stream"], "stdout");
        assert_eq!(streamed["line"], "server ready");
        let input_response = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/console/input"),
                Some(bootstrap),
                Some(r#"{"command":"say hello"}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(input_response.status(), StatusCode::ACCEPTED);
        let input_command_id = response_json(input_response).await["command_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let input_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let input_command = response_json(input_poll).await;
        assert_eq!(input_command[0]["action"], "send_input");
        assert_eq!(input_command[0]["input"], "say hello");
        let input_result = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{commands_uri}/{input_command_id}/result"),
                Some(token),
                Some(r#"{"succeeded":true}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(input_result.status(), StatusCode::NO_CONTENT);
        let metrics_response = app.clone().oneshot(request(
            "POST", &format!("/api/v1/nodes/{node_id}/servers/{server_id}/metrics"), Some(token),
            Some(r#"{"cpu_percent":12.5,"memory_bytes":67108864,"network_rx_bytes":123,"network_tx_bytes":456}"#),
        )).await.expect("router should respond");
        assert_eq!(metrics_response.status(), StatusCode::NO_CONTENT);
        let server_metrics = app
            .clone()
            .oneshot(request("GET", &detail_uri, Some(bootstrap), None))
            .await
            .expect("router should respond");
        assert_eq!(
            response_json(server_metrics).await["metrics"]["cpu_percent"],
            12.5
        );
        let metric_history = app
            .clone()
            .oneshot(request(
                "GET",
                &format!("/api/v1/servers/{server_id}/metrics?range=5m"),
                Some(bootstrap),
                None,
            ))
            .await
            .expect("router should respond");
        assert_eq!(
            response_json(metric_history)
                .await
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let file_list = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/files/list"),
                Some(bootstrap),
                Some(r#"{"path":""}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(file_list.status(), StatusCode::ACCEPTED);
        let file_list_id = response_json(file_list).await["command_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let file_list_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let file_list_command = response_json(file_list_poll).await;
        assert_eq!(file_list_command[0]["action"], "file_list");
        assert_eq!(file_list_command[0]["file_path"], "");
        let file_result = app.clone().oneshot(request(
            "POST", &format!("{commands_uri}/{file_list_id}/result"), Some(token),
            Some(r#"{"succeeded":true,"output":[{"name":"server.properties","kind":"file","size_bytes":42}]}"#),
        )).await.expect("router should respond");
        assert_eq!(file_result.status(), StatusCode::NO_CONTENT);
        let file_status = app
            .clone()
            .oneshot(request(
                "GET",
                &format!("{commands_uri}/{file_list_id}"),
                Some(bootstrap),
                None,
            ))
            .await
            .expect("router should respond");
        assert_eq!(
            response_json(file_status).await["result"][0]["name"],
            "server.properties"
        );
        let file_read = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/files/read"),
                Some(bootstrap),
                Some(r#"{"path":"server.properties"}"#),
            ))
            .await
            .expect("router should respond");
        let file_read_id = response_json(file_read).await["command_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let read_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let read_command = response_json(read_poll).await;
        assert_eq!(read_command[0]["action"], "file_read");
        assert_eq!(read_command[0]["file_path"], "server.properties");
        let read_result = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{commands_uri}/{file_read_id}/result"),
                Some(token),
                Some(r#"{"succeeded":true,"output":{"content":"hello"}}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(read_result.status(), StatusCode::NO_CONTENT);
        let file_write = app
            .clone()
            .oneshot(request(
                "POST",
                &format!("{detail_uri}/files/write"),
                Some(bootstrap),
                Some(r#"{"path":"server.properties","content":"motd=updated"}"#),
            ))
            .await
            .expect("router should respond");
        let file_write_id = response_json(file_write).await["command_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let write_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let write_command = response_json(write_poll).await;
        assert_eq!(write_command[0]["action"], "file_write");
        assert_eq!(write_command[0]["file_content"], "motd=updated");
        let write_result = app
            .oneshot(request(
                "POST",
                &format!("{commands_uri}/{file_write_id}/result"),
                Some(token),
                Some(r#"{"succeeded":true,"output":{"written":true}}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(write_result.status(), StatusCode::NO_CONTENT);
        ws_server.abort();
    }
}
