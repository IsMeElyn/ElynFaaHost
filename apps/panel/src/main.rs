use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqlitePoolOptions, SqlitePool};
use std::{env, net::SocketAddr};
use subtle::ConstantTimeEq;
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    bootstrap_token: Option<String>,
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
struct HeartbeatRequest {
    protocol_version: u16,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum NodeCommandAction {
    Create,
    Start,
    Stop,
    Kill,
}

impl NodeCommandAction {
    fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Kill => "kill",
        }
    }
}

#[derive(Deserialize)]
struct QueueCommandRequest {
    server_id: Uuid,
    action: NodeCommandAction,
    spec: Option<CreateContainerSpec>,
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

#[derive(Deserialize, Serialize)]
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
}

#[derive(Serialize)]
struct NodeCommand {
    command_id: Uuid,
    server_id: Uuid,
    action: NodeCommandAction,
    spec: Option<CreateContainerSpec>,
}

#[derive(Deserialize)]
struct CommandResultRequest {
    succeeded: bool,
    error: Option<String>,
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
}

#[derive(Serialize)]
struct ErrorResponse {
    error: &'static str,
}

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

    let state = AppState {
        pool,
        bootstrap_token: env::var("ELYNS_BOOTSTRAP_TOKEN")
            .ok()
            .filter(|token| token.len() >= 32),
    };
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
    Router::new()
        .route("/api/v1/health", get(health))
        .route("/api/v1/nodes", get(list_nodes).post(register_node))
        .route("/api/v1/nodes/:node_id/heartbeat", post(receive_heartbeat))
        .route(
            "/api/v1/nodes/:node_id/commands",
            get(poll_node_command).post(queue_node_command),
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

async fn register_node(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<CreateNodeRequest>,
) -> Result<(StatusCode, Json<NodeCredentialResponse>), ApiError> {
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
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
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
    let rows = sqlx::query_as::<_, (String, String, String, String, Option<String>)>(
        "SELECT id, name, status, created_at, last_seen_at FROM nodes ORDER BY created_at",
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not list nodes"))?;

    let nodes = rows
        .into_iter()
        .filter_map(|(id, name, status, created_at, last_seen_at)| {
            Uuid::parse_str(&id).ok().map(|node_id| NodeSummary {
                node_id,
                name,
                status,
                created_at,
                last_seen_at,
            })
        })
        .collect();
    Ok(Json(nodes))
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
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let token = bearer_token(&headers).ok_or(ApiError(
        StatusCode::UNAUTHORIZED,
        "invalid node credentials",
    ))?;
    let credential_hash = token_hash(token);
    let result = sqlx::query(
        "UPDATE nodes SET status = 'online', last_seen_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now') WHERE id = ? AND credential_hash = ? AND revoked_at IS NULL",
    )
    .bind(node_id.to_string())
    .bind(credential_hash.as_slice())
    .execute(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not update node status"))?;

    if result.rows_affected() != 1 {
        return Err(ApiError(
            StatusCode::UNAUTHORIZED,
            "invalid node credentials",
        ));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn queue_node_command(
    State(state): State<AppState>,
    Path(node_id): Path<String>,
    headers: HeaderMap,
    Json(request): Json<QueueCommandRequest>,
) -> Result<(StatusCode, Json<CommandResponse>), ApiError> {
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
    let node_id =
        Uuid::parse_str(&node_id).map_err(|_| ApiError(StatusCode::NOT_FOUND, "node not found"))?;
    let active = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM nodes WHERE id = ? AND revoked_at IS NULL AND credential_hash IS NOT NULL",
    )
    .bind(node_id.to_string())
    .fetch_one(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not check node"))?;
    if active != 1 {
        return Err(ApiError(StatusCode::NOT_FOUND, "active node not found"));
    }
    let payload = match (request.action, request.spec) {
        (NodeCommandAction::Create, Some(spec)) if spec.id == request.server_id => {
            Some(serde_json::to_string(&spec).map_err(|_| {
                ApiError(StatusCode::BAD_REQUEST, "invalid container specification")
            })?)
        }
        (NodeCommandAction::Create, _) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "create requires a specification with a matching server_id",
            ));
        }
        (_, Some(_)) => {
            return Err(ApiError(
                StatusCode::BAD_REQUEST,
                "only create commands accept a specification",
            ));
        }
        (_, None) => None,
    };
    let command_id = Uuid::new_v4();
    sqlx::query("INSERT INTO node_commands (id, node_id, server_id, action, payload) VALUES (?, ?, ?, ?, ?)")
        .bind(command_id.to_string())
        .bind(node_id.to_string())
        .bind(request.server_id.to_string())
        .bind(request.action.as_str())
        .bind(payload)
        .execute(&state.pool)
        .await
        .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not queue command"))?;
    Ok((StatusCode::ACCEPTED, Json(CommandResponse { command_id })))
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
                    "start" => NodeCommandAction::Start,
                    "stop" => NodeCommandAction::Stop,
                    "kill" => NodeCommandAction::Kill,
                    _ => return None,
                },
                spec: match payload {
                    Some(payload) => Some(serde_json::from_str(&payload).ok()?),
                    None => None,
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
    let result = sqlx::query(
        "UPDATE node_commands SET status = ?, error = ?, payload = NULL, completed_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), claimed_at = NULL WHERE id = ? AND node_id = ? AND status = 'processing'",
    )
    .bind(status)
    .bind(error)
    .bind(command_id.to_string())
    .bind(node_id.to_string())
    .execute(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not save command result"))?;
    if result.rows_affected() != 1 {
        return Err(ApiError(StatusCode::CONFLICT, "command is not pending"));
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn get_node_command_status(
    State(state): State<AppState>,
    Path((node_id, command_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<CommandStatusResponse>, ApiError> {
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
    let node_id = Uuid::parse_str(&node_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    let command_id = Uuid::parse_str(&command_id)
        .map_err(|_| ApiError(StatusCode::NOT_FOUND, "command not found"))?;
    let row = sqlx::query_as::<_, (String, String, String, String, Option<String>, String, Option<String>)>(
        "SELECT id, server_id, action, status, error, created_at, completed_at FROM node_commands WHERE id = ? AND node_id = ?",
    )
    .bind(command_id.to_string())
    .bind(node_id.to_string())
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "could not read command status"))?
    .ok_or(ApiError(StatusCode::NOT_FOUND, "command not found"))?;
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
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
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
    authorize_bootstrap(&headers, state.bootstrap_token.as_deref())?;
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
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory SQLite should open");
        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("node migration should apply");
        build_router(AppState {
            pool,
            bootstrap_token: Some("bootstrap-secret-012345678901234567890".to_owned()),
        })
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
            bootstrap_token: None,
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
                Some(r#"{"protocol_version":1}"#),
            ))
            .await
            .expect("router should respond");
        assert_eq!(new_heartbeat.status(), StatusCode::NO_CONTENT);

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
    async fn node_commands_are_authenticated_leased_and_acknowledged() {
        let app = test_app().await;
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
        let server_id = Uuid::new_v4();
        let commands_uri = format!("/api/v1/nodes/{node_id}/commands");

        let queued = app
            .clone()
            .oneshot(request(
                "POST",
                &commands_uri,
                Some(bootstrap),
                Some(&format!(
                    r#"{{"server_id":"{server_id}","action":"start"}}"#
                )),
            ))
            .await
            .expect("router should respond");
        assert_eq!(queued.status(), StatusCode::ACCEPTED);
        let command_id = response_json(queued).await["command_id"]
            .as_str()
            .expect("command id")
            .to_owned();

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
        assert_eq!(commands[0]["action"], "start");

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

        let create_spec = format!(
            r#"{{"server_id":"{server_id}","action":"create","spec":{{"id":"{server_id}","image":"ghcr.io/example/game:1","memory_bytes":536870912,"cpu_millis":1000,"process_limit":256,"startup_command":"./start.sh","environment":{{"PORT":"25565"}},"ports":[{{"bind_address":"127.0.0.1","host_port":25565,"container_port":25565,"protocol":"tcp"}}]}}}}"#
        );
        let create_queued = app
            .clone()
            .oneshot(request(
                "POST",
                &commands_uri,
                Some(bootstrap),
                Some(&create_spec),
            ))
            .await
            .expect("router should respond");
        assert_eq!(create_queued.status(), StatusCode::ACCEPTED);
        let create_command_id = response_json(create_queued).await["command_id"]
            .as_str()
            .expect("create command id")
            .to_owned();
        let create_poll = app
            .clone()
            .oneshot(request("GET", &commands_uri, Some(token), None))
            .await
            .expect("router should respond");
        let create_command = response_json(create_poll).await;
        assert_eq!(create_command[0]["command_id"], create_command_id);
        assert_eq!(create_command[0]["action"], "create");
        assert_eq!(create_command[0]["spec"]["id"], server_id.to_string());
        assert_eq!(create_command[0]["spec"]["image"], "ghcr.io/example/game:1");
    }
}
