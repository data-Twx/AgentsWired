mod mcp;

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, Query, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{
    FromRow, SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use std::{env, io, net::SocketAddr, process::Command, str::FromStr};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    admin_hash: String,
    internal_mcp_token: String,
    codex_cli_path: String,
    opencode_cli_path: String,
}

#[derive(Debug)]
enum ApiError {
    Unauthorized,
    BadRequest(&'static str),
    NotFound,
    Conflict,
    Internal,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, code, message) = match self {
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "unauthorized",
                "Bearer token required or invalid",
            ),
            Self::BadRequest(message) => (StatusCode::BAD_REQUEST, "bad_request", message),
            Self::NotFound => (StatusCode::NOT_FOUND, "not_found", "Resource not found"),
            Self::Conflict => (
                StatusCode::CONFLICT,
                "conflict",
                "Agent name already exists",
            ),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal_error",
                "Internal server error",
            ),
        };
        (status, Json(json!({"error": code, "message": message}))).into_response()
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "database operation failed");
        Self::Internal
    }
}

#[derive(Serialize, FromRow)]
struct Agent {
    id: Uuid,
    name: String,
    created_at: DateTime<Utc>,
    status: String,
    current_task: Option<String>,
    status_updated_at: Option<DateTime<Utc>>,
}
#[derive(Serialize, FromRow)]
struct Message {
    id: Uuid,
    sender_id: Uuid,
    recipient_id: Uuid,
    payload: Value,
    created_at: DateTime<Utc>,
    acknowledged_at: Option<DateTime<Utc>>,
}
#[derive(FromRow)]
struct AgentIdentity {
    id: Uuid,
}
#[derive(Deserialize)]
struct CreateAgent {
    name: String,
}
#[derive(Serialize)]
struct CreatedAgent {
    agent: Agent,
    api_key: String,
}
#[derive(Deserialize)]
struct SendMessage {
    recipient_id: Uuid,
    payload: Value,
    target_runtime: Option<String>,
    target_session_id: Option<String>,
}
#[derive(Deserialize)]
struct InboxQuery {
    limit: Option<i64>,
    unacknowledged_only: Option<bool>,
}
#[derive(Deserialize)]
struct UpdateAgentStatus {
    status: String,
    current_task: Option<String>,
    lease_minutes: Option<i64>,
}
#[derive(Deserialize)]
struct RegisterCodexSession {
    thread_id: Uuid,
}
#[derive(Serialize, sqlx::FromRow)]
struct AgentSession {
    runtime: String,
    session_id: String,
    updated_at: DateTime<Utc>,
}
#[derive(Deserialize)]
struct RegisterSession {
    runtime: String,
    session_id: String,
}

fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

fn bearer(headers: &HeaderMap) -> Result<&str, ApiError> {
    let value = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or(ApiError::Unauthorized)?;
    let (scheme, token) = value.split_once(' ').ok_or(ApiError::Unauthorized)?;
    if !scheme.eq_ignore_ascii_case("Bearer") || token.trim().is_empty() {
        return Err(ApiError::Unauthorized);
    }
    Ok(token.trim())
}

fn authorize_admin(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    if token_hash(bearer(headers)?) == state.admin_hash {
        Ok(())
    } else {
        Err(ApiError::Unauthorized)
    }
}

async fn authorize_agent(state: &AppState, headers: &HeaderMap) -> Result<Uuid, ApiError> {
    let internal_token = headers
        .get("x-agentswired-internal")
        .and_then(|value| value.to_str().ok());
    if internal_token != Some(state.internal_mcp_token.as_str()) {
        return Err(ApiError::Unauthorized);
    }
    let hash = token_hash(bearer(headers)?);
    sqlx::query_as::<_, AgentIdentity>(
        "SELECT id FROM agents WHERE token_hash = ?1 AND active = TRUE",
    )
    .bind(hash)
    .fetch_optional(&state.db)
    .await?
    .map(|a| a.id)
    .ok_or(ApiError::Unauthorized)
}

async fn health(State(state): State<AppState>) -> Result<Json<Value>, ApiError> {
    sqlx::query("SELECT 1").execute(&state.db).await?;
    Ok(Json(json!({"status":"ok"})))
}

async fn create_agent(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateAgent>,
) -> Result<(StatusCode, Json<CreatedAgent>), ApiError> {
    authorize_admin(&state, &headers)?;
    let name = body.name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err(ApiError::BadRequest(
            "name must contain 1 to 64 visible characters",
        ));
    }
    let api_key = format!("ag_{}", Uuid::new_v4().simple());
    let agent = sqlx::query_as::<_, Agent>("INSERT INTO agents (id,name,token_hash) VALUES (?1,?2,?3) ON CONFLICT (name) DO NOTHING RETURNING id,name,created_at,'idle' AS status,NULL AS current_task,NULL AS status_updated_at")
        .bind(Uuid::new_v4()).bind(name).bind(token_hash(&api_key)).fetch_optional(&state.db).await?.ok_or(ApiError::Conflict)?;
    Ok((StatusCode::CREATED, Json(CreatedAgent { agent, api_key })))
}

async fn list_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Agent>>, ApiError> {
    authorize_agent(&state, &headers).await?;
    let agents = sqlx::query_as::<_, Agent>(
        "SELECT a.id,a.name,a.created_at,CASE WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN 'working' ELSE 'idle' END AS status,CASE WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN p.current_task ELSE NULL END AS current_task,p.updated_at AS status_updated_at FROM agents a LEFT JOIN agent_presence p ON p.agent_id=a.id WHERE a.active=TRUE ORDER BY a.name",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(agents))
}

async fn update_agent_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UpdateAgentStatus>,
) -> Result<Json<Value>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let status = body.status.trim().to_ascii_lowercase();
    if status != "idle" && status != "working" {
        return Err(ApiError::BadRequest("status must be idle or working"));
    }
    let current_task = body
        .current_task
        .as_deref()
        .map(str::trim)
        .filter(|task| !task.is_empty());
    if current_task.is_some_and(|task| task.chars().count() > 200) {
        return Err(ApiError::BadRequest(
            "current_task must be at most 200 characters",
        ));
    }
    let lease_minutes = body.lease_minutes.unwrap_or(30).clamp(1, 120);
    sqlx::query("INSERT INTO agent_presence (agent_id,status,current_task,updated_at,expires_at) VALUES (?1,?2,?3,strftime('%Y-%m-%dT%H:%M:%fZ','now'),CASE WHEN ?2='working' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now','+' || ?4 || ' minutes') ELSE NULL END) ON CONFLICT(agent_id) DO UPDATE SET status=excluded.status,current_task=excluded.current_task,updated_at=excluded.updated_at,expires_at=excluded.expires_at")
        .bind(agent_id)
        .bind(&status)
        .bind(if status == "working" { current_task } else { None })
        .bind(lease_minutes)
        .execute(&state.db)
        .await?;
    Ok(Json(
        json!({"status":status,"current_task":if status == "working" { current_task } else { None },"lease_minutes":if status == "working" { Some(lease_minutes) } else { None }}),
    ))
}

async fn register_codex_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RegisterCodexSession>,
) -> Result<Json<Value>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    register_session_for_agent(&state, agent_id, "codex", body.thread_id.to_string()).await?;
    Ok(Json(
        json!({"registered":true,"runtime":"codex","session_id":body.thread_id,"thread_id":body.thread_id}),
    ))
}

async fn register_session_for_agent(
    state: &AppState,
    agent_id: Uuid,
    runtime: &str,
    session_id: String,
) -> Result<(), ApiError> {
    if runtime != "codex" && runtime != "opencode" {
        return Err(ApiError::BadRequest("runtime must be codex or opencode"));
    }
    if session_id.trim().is_empty()
        || session_id.len() > 200
        || session_id.chars().any(char::is_control)
    {
        return Err(ApiError::BadRequest(
            "session_id must contain 1 to 200 visible characters",
        ));
    }
    sqlx::query("INSERT INTO agent_sessions (agent_id,runtime,session_id,updated_at) VALUES (?1,?2,?3,strftime('%Y-%m-%dT%H:%M:%fZ','now')) ON CONFLICT(agent_id,runtime,session_id) DO UPDATE SET updated_at=excluded.updated_at")
        .bind(agent_id)
        .bind(runtime)
        .bind(session_id)
        .execute(&state.db)
        .await?;
    Ok(())
}

async fn register_session(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<RegisterSession>,
) -> Result<Json<Value>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    register_session_for_agent(&state, agent_id, &body.runtime, body.session_id.clone()).await?;
    Ok(Json(
        json!({"registered":true,"runtime":body.runtime,"session_id":body.session_id}),
    ))
}

async fn list_agent_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<Vec<AgentSession>>, ApiError> {
    authorize_agent(&state, &headers).await?;
    let active: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1 AND active=TRUE)")
            .bind(agent_id)
            .fetch_one(&state.db)
            .await?;
    if !active {
        return Err(ApiError::NotFound);
    }
    let sessions = sqlx::query_as::<_, AgentSession>(
        "SELECT runtime,session_id,updated_at FROM agent_sessions WHERE agent_id=?1 ORDER BY runtime,updated_at DESC,session_id",
    )
    .bind(agent_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(sessions))
}

fn queue_session_wakeup(cli_path: String, runtime: String, session_id: String) {
    const REMINDER: &str = "AgentsWired : Un nouveau message du Wire t’attend. Consulte read_inbox et traite-le selon les consignes de cette session.";
    let mut command = Command::new(cli_path);
    match runtime.as_str() {
        "codex" => {
            command.args([
                "queue",
                "--thread",
                &session_id,
                "--message",
                REMINDER,
                "--resume",
            ]);
        }
        "opencode" => {
            command.args(["run", "--session", &session_id, REMINDER]);
        }
        _ => return,
    }
    match command.output() {
        Ok(output) if output.status.success() => {
            tracing::info!(%runtime, %session_id, "agent session reminder queued");
        }
        Ok(output) => {
            tracing::warn!(%runtime, %session_id, status = %output.status, "agent session wake command failed");
        }
        Err(error) => {
            tracing::warn!(%runtime, %session_id, %error, "could not start agent CLI");
        }
    }
}

#[cfg(windows)]
fn codex_cli_path() -> String {
    if let Ok(path) = env::var("CODEX_CLI_PATH") {
        return path;
    }
    if let Ok(appdata) = env::var("APPDATA") {
        let native_cli = std::path::PathBuf::from(appdata)
            .join("npm")
            .join("node_modules")
            .join("@openai")
            .join("codex")
            .join("node_modules")
            .join("@openai")
            .join("codex-win32-x64")
            .join("vendor")
            .join("x86_64-pc-windows-msvc")
            .join("bin")
            .join("codex.exe");
        if native_cli.is_file() {
            return native_cli.to_string_lossy().into_owned();
        }
    }
    "codex".into()
}

#[cfg(not(windows))]
fn codex_cli_path() -> String {
    env::var("CODEX_CLI_PATH").unwrap_or_else(|_| "codex".into())
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SendMessage>,
) -> Result<(StatusCode, Json<Message>), ApiError> {
    let sender_id = authorize_agent(&state, &headers).await?;
    let target = match (&body.target_runtime, &body.target_session_id) {
        (Some(runtime), Some(session_id)) if runtime == "codex" || runtime == "opencode" => {
            Some((runtime.clone(), session_id.clone()))
        }
        (None, None) => None,
        _ => {
            return Err(ApiError::BadRequest(
                "target_runtime and target_session_id must be provided together; runtime must be codex or opencode",
            ));
        }
    };
    let sessions = if let Some((runtime, session_id)) = target {
        let registered: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE agent_id=?1 AND runtime=?2 AND session_id=?3)")
            .bind(body.recipient_id).bind(&runtime).bind(&session_id).fetch_one(&state.db).await?;
        if !registered {
            return Err(ApiError::NotFound);
        }
        vec![(runtime, session_id)]
    } else {
        sqlx::query_as::<_, (String, String)>(
            "SELECT runtime,session_id FROM agent_sessions WHERE agent_id=?1",
        )
        .bind(body.recipient_id)
        .fetch_all(&state.db)
        .await?
    };
    let message = sqlx::query_as::<_, Message>("INSERT INTO messages (id,sender_id,recipient_id,payload) SELECT ?1,?2,id,?4 FROM agents WHERE id=?3 AND active=TRUE RETURNING id,sender_id,recipient_id,payload,created_at,acknowledged_at")
        .bind(Uuid::new_v4()).bind(sender_id).bind(body.recipient_id).bind(body.payload).fetch_optional(&state.db).await?.ok_or(ApiError::NotFound)?;
    for (runtime, session_id) in sessions {
        let cli_path = if runtime == "codex" {
            state.codex_cli_path.clone()
        } else {
            state.opencode_cli_path.clone()
        };
        tokio::task::spawn_blocking(move || queue_session_wakeup(cli_path, runtime, session_id));
    }
    Ok((StatusCode::CREATED, Json(message)))
}

async fn inbox(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<InboxQuery>,
) -> Result<Json<Vec<Message>>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let only_new = query.unacknowledged_only.unwrap_or(true);
    let rows = sqlx::query_as::<_, Message>("SELECT id,sender_id,recipient_id,payload,created_at,acknowledged_at FROM messages WHERE recipient_id=?1 AND (?2=FALSE OR acknowledged_at IS NULL) ORDER BY created_at,id LIMIT ?3")
        .bind(agent_id).bind(only_new).bind(limit).fetch_all(&state.db).await?;
    Ok(Json(rows))
}

async fn acknowledge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Message>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let row = sqlx::query_as::<_, Message>("UPDATE messages SET acknowledged_at=COALESCE(acknowledged_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1 AND recipient_id=?2 RETURNING id,sender_id,recipient_id,payload,created_at,acknowledged_at")
        .bind(id).bind(agent_id).fetch_optional(&state.db).await?.ok_or(ApiError::NotFound)?;
    Ok(Json(row))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    dotenvy::dotenv().ok();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    let db_url = env::var("DATABASE_URL")?;
    let admin = env::var("ADMIN_TOKEN")?;
    if admin.len() < 32 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "ADMIN_TOKEN must be at least 32 characters",
        )
        .into());
    }
    let addr: SocketAddr = env::var("LISTEN_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:10240".into())
        .parse()?;
    let db_options = SqliteConnectOptions::from_str(&db_url)?
        .create_if_missing(true)
        .foreign_keys(true);
    let db = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(db_options)
        .await?;
    sqlx::migrate!().run(&db).await?;
    let internal_mcp_token = format!(
        "aw_internal_{}_{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let state = AppState {
        db,
        admin_hash: token_hash(&admin),
        internal_mcp_token: internal_mcp_token.clone(),
        codex_cli_path: codex_cli_path(),
        opencode_cli_path: env::var("OPENCODE_CLI_PATH").unwrap_or_else(|_| "opencode".into()),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/agents", get(list_agents).post(create_agent))
        .route("/v1/agents/{id}/sessions", get(list_agent_sessions))
        .route("/v1/agents/me/status", post(update_agent_status))
        .route("/v1/agents/me/codex-session", post(register_codex_session))
        .route("/v1/agents/me/sessions", post(register_session))
        .route("/v1/messages", get(inbox).post(send_message))
        .route("/v1/messages/{id}/ack", post(acknowledge))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
        .merge(mcp::router(
            format!("http://{addr}"),
            addr.to_string(),
            internal_mcp_token,
        ));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "agent communication API started");
    axum::serve(listener, app).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADMIN: &str = "synthetic-admin-token-0123456789abcdef";

    async fn test_state() -> AppState {
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(":memory:")
                    .foreign_keys(true),
            )
            .await
            .expect("in-memory SQLite should open");
        sqlx::migrate!()
            .run(&db)
            .await
            .expect("synthetic migrations should succeed");
        AppState {
            db,
            admin_hash: token_hash(ADMIN),
            internal_mcp_token: "synthetic-internal-token".into(),
            codex_cli_path: "/no-such-codex-binary-in-tests".into(),
            opencode_cli_path: "/no-such-opencode-binary-in-tests".into(),
        }
    }

    fn bearer_header(token: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            format!("Bearer {token}").parse().expect("valid header"),
        );
        headers.insert(
            "x-agentswired-internal",
            "synthetic-internal-token".parse().expect("valid header"),
        );
        headers
    }

    async fn make_agent(state: &AppState, name: &str) -> CreatedAgent {
        let (_, Json(created)) = create_agent(
            State(state.clone()),
            bearer_header(ADMIN),
            Json(CreateAgent { name: name.into() }),
        )
        .await
        .expect("synthetic agent creation should succeed");
        created
    }

    #[tokio::test]
    async fn synthetic_message_and_codex_session_round_trip() {
        let state = test_state().await;
        let sender = make_agent(&state, "synthetic-sender").await;
        let recipient = make_agent(&state, "synthetic-recipient").await;
        let thread_id = Uuid::new_v4();

        let Json(registered) = register_codex_session(
            State(state.clone()),
            bearer_header(&recipient.api_key),
            Json(RegisterCodexSession { thread_id }),
        )
        .await
        .expect("session registration should succeed");
        assert_eq!(registered["registered"], true);
        assert_eq!(registered["thread_id"], thread_id.to_string());
        let open_session = "ses_synthetic_opencode".to_string();
        let Json(_) = register_session(
            State(state.clone()),
            bearer_header(&recipient.api_key),
            Json(RegisterSession {
                runtime: "opencode".into(),
                session_id: open_session.clone(),
            }),
        )
        .await
        .expect("OpenCode session registration should succeed");
        let Json(sessions) = list_agent_sessions(
            State(state.clone()),
            bearer_header(&sender.api_key),
            Path(recipient.agent.id),
        )
        .await
        .expect("sender should be able to list recipient sessions");
        assert_eq!(sessions.len(), 2);
        assert!(sessions.iter().any(|session| {
            session.runtime == "codex" && session.session_id == thread_id.to_string()
        }));
        assert!(sessions.iter().any(|session| {
            session.runtime == "opencode" && session.session_id == open_session
        }));

        let (status, Json(sent)) = send_message(
            State(state.clone()),
            bearer_header(&sender.api_key),
            Json(SendMessage {
                recipient_id: recipient.agent.id,
                payload: json!({"text":"synthetic hello"}),
                target_runtime: Some("opencode".into()),
                target_session_id: Some(open_session),
            }),
        )
        .await
        .expect("synthetic message should be accepted");
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(sent.payload["text"], "synthetic hello");

        let Json(messages) = inbox(
            State(state.clone()),
            bearer_header(&recipient.api_key),
            Query(InboxQuery {
                limit: Some(50),
                unacknowledged_only: Some(true),
            }),
        )
        .await
        .expect("recipient should read the synthetic inbox");
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].id, sent.id);
        assert!(messages[0].acknowledged_at.is_none());

        let Json(acknowledged) = acknowledge(
            State(state.clone()),
            bearer_header(&recipient.api_key),
            Path(sent.id),
        )
        .await
        .expect("recipient should acknowledge its own message");
        assert!(acknowledged.acknowledged_at.is_some());
        let Json(unread) = inbox(
            State(state),
            bearer_header(&recipient.api_key),
            Query(InboxQuery {
                limit: None,
                unacknowledged_only: None,
            }),
        )
        .await
        .expect("acknowledged message should leave the unread inbox");
        assert!(unread.is_empty());
    }

    #[tokio::test]
    async fn synthetic_invalid_agent_key_is_rejected() {
        let state = test_state().await;
        let result = list_agents(State(state), bearer_header("synthetic-wrong-key")).await;
        assert!(matches!(result, Err(ApiError::Unauthorized)));
    }

    #[tokio::test]
    async fn synthetic_direct_agent_api_call_without_mcp_token_is_rejected() {
        let state = test_state().await;
        let agent = make_agent(&state, "synthetic-direct-api").await;
        let mut headers = HeaderMap::new();
        headers.insert(
            AUTHORIZATION,
            format!("Bearer {}", agent.api_key)
                .parse()
                .expect("valid bearer header"),
        );

        let result = list_agents(State(state), headers).await;
        assert!(matches!(result, Err(ApiError::Unauthorized)));
    }
}
