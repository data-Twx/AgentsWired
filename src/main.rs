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
use std::{
    collections::{HashMap, HashSet},
    env, fs, io,
    net::SocketAddr,
    path::PathBuf,
    process::Command,
    str::FromStr,
};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    admin_hash: String,
    internal_mcp_token: String,
    codex_cli_path: String,
    opencode_cli_path: String,
    interpreter_cli_path: String,
    hermes_cli_path: String,
    codex_session_index_path: Option<PathBuf>,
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
    project: Option<String>,
    status_updated_at: Option<DateTime<Utc>>,
}
#[derive(Serialize, FromRow)]
struct Message {
    id: Uuid,
    sender_id: Uuid,
    recipient_id: Uuid,
    payload: Value,
    target_runtime: Option<String>,
    target_session_id: Option<String>,
    review_id: Option<Uuid>,
    artifact_ref: Option<String>,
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
    review_id: Option<Uuid>,
    artifact_ref: Option<String>,
}
#[derive(Deserialize)]
struct InboxQuery {
    limit: Option<i64>,
    unacknowledged_only: Option<bool>,
    runtime: Option<String>,
    session_id: Option<String>,
}
#[derive(Deserialize)]
struct UpdateAgentStatus {
    status: String,
    current_task: Option<String>,
    project: Option<String>,
    lease_minutes: Option<i64>,
}
#[derive(Deserialize)]
struct UpdateSessionStatus {
    runtime: String,
    session_id: String,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    lease_minutes: Option<i64>,
}
#[derive(Serialize, sqlx::FromRow)]
struct AgentSession {
    runtime: String,
    session_id: String,
    updated_at: DateTime<Utc>,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    activity_updated_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
}
#[derive(FromRow)]
struct SessionActivity {
    session_id: String,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    updated_at: DateTime<Utc>,
    expires_at: Option<DateTime<Utc>>,
}
#[derive(Serialize)]
struct LocalCodexSession {
    session_id: String,
    thread_name: String,
    updated_at: Option<String>,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    activity_updated_at: Option<DateTime<Utc>>,
    expires_at: Option<DateTime<Utc>>,
}
struct LocalCodexIndexEntry {
    session_id: String,
    thread_name: String,
    updated_at: Option<String>,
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
    let agent = sqlx::query_as::<_, Agent>("INSERT INTO agents (id,name,token_hash) VALUES (?1,?2,?3) ON CONFLICT (name) DO NOTHING RETURNING id,name,created_at,'idle' AS status,NULL AS current_task,NULL AS project,NULL AS status_updated_at")
        .bind(Uuid::new_v4()).bind(name).bind(token_hash(&api_key)).fetch_optional(&state.db).await?.ok_or(ApiError::Conflict)?;
    Ok((StatusCode::CREATED, Json(CreatedAgent { agent, api_key })))
}

async fn list_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Agent>>, ApiError> {
    authorize_agent(&state, &headers).await?;
    let agents = sqlx::query_as::<_, Agent>(
        "SELECT a.id,a.name,a.created_at,CASE WHEN EXISTS(SELECT 1 FROM agent_session_presence sp WHERE sp.agent_id=a.id AND sp.status='working' AND sp.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now')) THEN 'working' WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN 'working' ELSE 'idle' END AS status,COALESCE((SELECT sp.current_task FROM agent_session_presence sp WHERE sp.agent_id=a.id AND sp.status='working' AND sp.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') ORDER BY sp.updated_at DESC LIMIT 1),CASE WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN p.current_task ELSE NULL END) AS current_task,COALESCE((SELECT sp.project FROM agent_session_presence sp WHERE sp.agent_id=a.id AND sp.status='working' AND sp.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') ORDER BY sp.updated_at DESC LIMIT 1),p.project) AS project,p.updated_at AS status_updated_at FROM agents a LEFT JOIN agent_presence p ON p.agent_id=a.id WHERE a.active=TRUE ORDER BY a.name",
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
    let project = body
        .project
        .as_deref()
        .map(str::trim)
        .filter(|project| !project.is_empty());
    if current_task.is_some_and(|task| task.chars().count() > 200)
        || project.is_some_and(|project| project.chars().count() > 200)
    {
        return Err(ApiError::BadRequest(
            "project and current_task must be at most 200 characters",
        ));
    }
    let lease_minutes = body.lease_minutes.unwrap_or(30).clamp(1, 120);
    sqlx::query("INSERT INTO agent_presence (agent_id,status,current_task,project,updated_at,expires_at) VALUES (?1,?2,?3,?4,strftime('%Y-%m-%dT%H:%M:%fZ','now'),CASE WHEN ?2='working' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now','+' || ?5 || ' minutes') ELSE NULL END) ON CONFLICT(agent_id) DO UPDATE SET status=excluded.status,current_task=excluded.current_task,project=COALESCE(excluded.project,agent_presence.project),updated_at=excluded.updated_at,expires_at=excluded.expires_at")
        .bind(agent_id)
        .bind(&status)
        .bind(if status == "working" { current_task } else { None })
        .bind(project)
        .bind(lease_minutes)
        .execute(&state.db)
        .await?;
    Ok(Json(
        json!({"status":status,"project":project,"current_task":if status == "working" { current_task } else { None },"lease_minutes":if status == "working" { Some(lease_minutes) } else { None }}),
    ))
}

async fn update_session_status(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<UpdateSessionStatus>,
) -> Result<Json<Value>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let status = body.status.trim().to_ascii_lowercase();
    if status != "idle" && status != "working" {
        return Err(ApiError::BadRequest("status must be idle or working"));
    }
    let project = body
        .project
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let current_task = body
        .current_task
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    if project.is_some_and(|value| value.chars().count() > 200)
        || current_task.is_some_and(|value| value.chars().count() > 200)
    {
        return Err(ApiError::BadRequest(
            "project and current_task must be at most 200 characters",
        ));
    }
    if status == "working" && (project.is_none() || current_task.is_none()) {
        return Err(ApiError::BadRequest(
            "project and current_task are required when status is working",
        ));
    }
    register_session_for_agent(&state, agent_id, &body.runtime, body.session_id.clone()).await?;
    let lease_minutes = body.lease_minutes.unwrap_or(30).clamp(1, 120);
    sqlx::query("INSERT INTO agent_session_presence (agent_id,runtime,session_id,status,project,current_task,updated_at,expires_at) VALUES (?1,?2,?3,?4,?5,?6,strftime('%Y-%m-%dT%H:%M:%fZ','now'),CASE WHEN ?4='working' THEN strftime('%Y-%m-%dT%H:%M:%fZ','now','+' || ?7 || ' minutes') ELSE NULL END) ON CONFLICT(agent_id,runtime,session_id) DO UPDATE SET status=excluded.status,project=COALESCE(excluded.project,agent_session_presence.project),current_task=excluded.current_task,updated_at=excluded.updated_at,expires_at=excluded.expires_at")
        .bind(agent_id)
        .bind(&body.runtime)
        .bind(&body.session_id)
        .bind(&status)
        .bind(project)
        .bind(if status == "working" { current_task } else { None })
        .bind(lease_minutes)
        .execute(&state.db)
        .await?;
    Ok(Json(json!({
        "runtime":body.runtime,
        "session_id":body.session_id,
        "status":status,
        "project":project,
        "current_task":if status == "working" { current_task } else { None },
        "lease_minutes":if status == "working" { Some(lease_minutes) } else { None }
    })))
}

async fn register_session_for_agent(
    state: &AppState,
    agent_id: Uuid,
    runtime: &str,
    session_id: String,
) -> Result<(), ApiError> {
    if !matches!(
        runtime,
        "codex" | "opencode" | "interpreter" | "hermes" | "openclaw"
    ) {
        return Err(ApiError::BadRequest(
            "runtime must be codex, opencode, interpreter, hermes, or openclaw",
        ));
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
        "SELECT s.runtime,s.session_id,s.updated_at,CASE WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN 'working' WHEN p.status IS NOT NULL THEN 'idle' ELSE 'unknown' END AS status,p.project,CASE WHEN p.status='working' AND p.expires_at > strftime('%Y-%m-%dT%H:%M:%fZ','now') THEN p.current_task ELSE NULL END AS current_task,p.updated_at AS activity_updated_at,p.expires_at FROM agent_sessions s LEFT JOIN agent_session_presence p ON p.agent_id=s.agent_id AND p.runtime=s.runtime AND p.session_id=s.session_id WHERE s.agent_id=?1 ORDER BY s.runtime,s.updated_at DESC,s.session_id",
    )
    .bind(agent_id)
    .fetch_all(&state.db)
    .await?;
    Ok(Json(sessions))
}

fn codex_session_index_path() -> Option<PathBuf> {
    if let Ok(root) = env::var("CODEX_HOME") {
        return Some(PathBuf::from(root).join("session_index.jsonl"));
    }
    env::var("HOME")
        .or_else(|_| env::var("USERPROFILE"))
        .ok()
        .map(|home| PathBuf::from(home).join(".codex/session_index.jsonl"))
}

fn read_local_codex_sessions(
    path: Option<&std::path::Path>,
) -> Result<Vec<LocalCodexIndexEntry>, ApiError> {
    let Some(path) = path else {
        return Ok(Vec::new());
    };
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => {
            tracing::warn!(%error, "could not read Codex session index");
            return Err(ApiError::Internal);
        }
    };
    let mut sessions = Vec::new();
    for line in contents.lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(session_id) = value["id"].as_str() else {
            continue;
        };
        if Uuid::parse_str(session_id).is_err() {
            continue;
        }
        let thread_name = value["thread_name"]
            .as_str()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or("Thread sans titre")
            .to_owned();
        sessions.push(LocalCodexIndexEntry {
            session_id: session_id.to_owned(),
            thread_name,
            updated_at: value["updated_at"].as_str().map(str::to_owned),
        });
    }
    sessions.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
    let mut seen = HashSet::new();
    sessions.retain(|session| seen.insert(session.session_id.clone()));
    sessions.truncate(500);
    Ok(sessions)
}

fn session_activity_fields(
    activity: Option<&SessionActivity>,
) -> (
    String,
    Option<String>,
    Option<String>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
) {
    let active = activity.is_some_and(|activity| {
        activity.status == "working"
            && activity
                .expires_at
                .as_ref()
                .is_some_and(|expires_at| expires_at > &Utc::now())
    });
    let status = match activity {
        Some(_) if active => "working",
        Some(_) => "idle",
        None => "unknown",
    }
    .to_owned();
    (
        status,
        activity.and_then(|activity| activity.project.clone()),
        if active {
            activity.and_then(|activity| activity.current_task.clone())
        } else {
            None
        },
        activity.map(|activity| activity.updated_at),
        activity.and_then(|activity| activity.expires_at),
    )
}

async fn list_local_codex_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(agent_id): Path<Uuid>,
) -> Result<Json<Vec<LocalCodexSession>>, ApiError> {
    authorize_agent(&state, &headers).await?;
    let active_agent: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agents WHERE id=?1 AND active=TRUE)")
            .bind(agent_id)
            .fetch_one(&state.db)
            .await?;
    if !active_agent {
        return Err(ApiError::NotFound);
    }
    let activities = sqlx::query_as::<_, SessionActivity>(
        "SELECT session_id,status,project,current_task,updated_at,expires_at FROM agent_session_presence WHERE agent_id=?1 AND runtime='codex'",
    )
    .bind(agent_id)
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|activity| (activity.session_id.clone(), activity))
    .collect::<HashMap<_, _>>();
    let sessions = read_local_codex_sessions(state.codex_session_index_path.as_deref())?
        .into_iter()
        .map(|session| {
            let activity = activities.get(&session.session_id);
            let (status, project, current_task, activity_updated_at, expires_at) =
                session_activity_fields(activity);
            LocalCodexSession {
                session_id: session.session_id,
                thread_name: session.thread_name,
                updated_at: session.updated_at,
                status,
                project,
                current_task,
                activity_updated_at,
                expires_at,
            }
        })
        .collect();
    Ok(Json(sessions))
}

fn session_wakeup_command(cli_path: &str, runtime: &str, session_id: &str) -> Option<Command> {
    let reminder = format!(
        "AgentsWired : un nouveau Wire t’attend. Appelle read_inbox(runtime={runtime}, session_id={session_id}), traite le message puis acknowledge."
    );
    let mut command = Command::new(cli_path);
    match runtime {
        "codex" => {
            command.args([
                "queue",
                "--thread",
                session_id,
                "--message",
                &reminder,
                "--resume",
            ]);
        }
        "opencode" => {
            command.args(["run", "--session", session_id, &reminder]);
        }
        "interpreter" => {
            command.args(["queue", "--thread", session_id, "--message", &reminder]);
        }
        "hermes" => {
            command.args(["--resume", session_id, "-z", &reminder]);
        }
        _ => return None,
    }
    Some(command)
}

fn queue_session_wakeup(cli_path: String, runtime: String, session_id: String) {
    let Some(mut command) = session_wakeup_command(&cli_path, &runtime, &session_id) else {
        return;
    };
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

fn interpreter_cli_path() -> String {
    if let Ok(path) = env::var("INTERPRETER_CLI_PATH") {
        return path;
    }
    if let Ok(home) = env::var("HOME").or_else(|_| env::var("USERPROFILE")) {
        let binary = if cfg!(windows) {
            "interpreter.exe"
        } else {
            "interpreter"
        };
        let local_path = PathBuf::from(home).join(".local/bin").join(binary);
        if local_path.is_file() {
            return local_path.to_string_lossy().into_owned();
        }
    }
    "interpreter".into()
}

fn hermes_cli_path() -> String {
    if let Ok(path) = env::var("HERMES_CLI_PATH") {
        return path;
    }
    if let Ok(home) = env::var("HOME").or_else(|_| env::var("USERPROFILE")) {
        let binary = if cfg!(windows) {
            "hermes.exe"
        } else {
            "hermes"
        };
        let local_path = PathBuf::from(home).join(".local/bin").join(binary);
        if local_path.is_file() {
            return local_path.to_string_lossy().into_owned();
        }
    }
    "hermes".into()
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SendMessage>,
) -> Result<(StatusCode, Json<Message>), ApiError> {
    let sender_id = authorize_agent(&state, &headers).await?;
    if body.review_id.is_some() != body.artifact_ref.is_some()
        || body
            .artifact_ref
            .as_ref()
            .is_some_and(|reference| reference.trim().is_empty() || reference.len() > 500)
    {
        return Err(ApiError::BadRequest(
            "review_id and a non-empty artifact_ref of at most 500 characters must be provided together",
        ));
    }
    let target = match (&body.target_runtime, &body.target_session_id) {
        (Some(runtime), Some(session_id))
            if matches!(
                runtime.as_str(),
                "codex" | "opencode" | "interpreter" | "hermes" | "openclaw"
            ) =>
        {
            Some((runtime.clone(), session_id.clone()))
        }
        (None, None) => None,
        _ => {
            return Err(ApiError::BadRequest(
                "target_runtime and target_session_id must be provided together with a supported runtime",
            ));
        }
    };
    if target.is_none() {
        let recipient_has_sessions: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE agent_id=?1)")
                .bind(body.recipient_id)
                .fetch_one(&state.db)
                .await?;
        if recipient_has_sessions {
            return Err(ApiError::BadRequest(
                "messages to an agent with registered sessions must include target_runtime and target_session_id from list_sessions",
            ));
        }
    }
    let sessions = if let Some((runtime, session_id)) = target {
        let registered: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE agent_id=?1 AND runtime=?2 AND session_id=?3)")
            .bind(body.recipient_id).bind(&runtime).bind(&session_id).fetch_one(&state.db).await?;
        let recipient_is_codex_agent = runtime == "codex"
            && sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM agent_sessions WHERE agent_id=?1 AND runtime='codex')",
            )
            .bind(body.recipient_id)
            .fetch_one(&state.db)
            .await?;
        let exists_in_local_codex_index = recipient_is_codex_agent
            && read_local_codex_sessions(state.codex_session_index_path.as_deref())?
                .iter()
                .any(|session| session.session_id == session_id);
        if !registered && !exists_in_local_codex_index {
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
    let message = sqlx::query_as::<_, Message>("INSERT INTO messages (id,sender_id,recipient_id,payload,target_runtime,target_session_id,review_id,artifact_ref) SELECT ?1,?2,id,?4,?5,?6,?7,?8 FROM agents WHERE id=?3 AND active=TRUE RETURNING id,sender_id,recipient_id,payload,target_runtime,target_session_id,review_id,artifact_ref,created_at,acknowledged_at")
        .bind(Uuid::new_v4()).bind(sender_id).bind(body.recipient_id).bind(body.payload).bind(body.target_runtime.clone()).bind(body.target_session_id.clone()).bind(body.review_id).bind(body.artifact_ref.clone()).fetch_optional(&state.db).await?.ok_or(ApiError::NotFound)?;
    for (runtime, session_id) in sessions {
        match runtime.as_str() {
            "codex" => {
                let cli_path = state.codex_cli_path.clone();
                tokio::task::spawn_blocking(move || {
                    queue_session_wakeup(cli_path, runtime, session_id)
                });
            }
            "opencode" => {
                let cli_path = state.opencode_cli_path.clone();
                tokio::task::spawn_blocking(move || {
                    queue_session_wakeup(cli_path, runtime, session_id)
                });
            }
            "interpreter" => {
                let cli_path = state.interpreter_cli_path.clone();
                tokio::task::spawn_blocking(move || {
                    queue_session_wakeup(cli_path, runtime, session_id)
                });
            }
            "hermes" => {
                let cli_path = state.hermes_cli_path.clone();
                tokio::task::spawn_blocking(move || {
                    queue_session_wakeup(cli_path, runtime, session_id)
                });
            }
            _ => {}
        }
    }
    Ok((StatusCode::CREATED, Json(message)))
}

async fn inbox(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<InboxQuery>,
) -> Result<Json<Vec<Message>>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let target = match (&query.runtime, &query.session_id) {
        (Some(runtime), Some(session_id))
            if matches!(
                runtime.as_str(),
                "codex" | "opencode" | "interpreter" | "hermes" | "openclaw"
            ) && !session_id.trim().is_empty() =>
        {
            Some((runtime.as_str(), session_id.as_str()))
        }
        (None, None) => None,
        _ => {
            return Err(ApiError::BadRequest(
                "runtime and session_id must be provided together with a supported runtime",
            ));
        }
    };
    let limit = query.limit.unwrap_or(50).clamp(1, 100);
    let only_new = query.unacknowledged_only.unwrap_or(true);
    let rows = sqlx::query_as::<_, Message>("SELECT id,sender_id,recipient_id,payload,target_runtime,target_session_id,review_id,artifact_ref,created_at,acknowledged_at FROM messages WHERE recipient_id=?1 AND (?2=FALSE OR acknowledged_at IS NULL) AND (?3 IS NULL OR target_runtime IS NULL OR (target_runtime=?3 AND target_session_id=?4)) ORDER BY created_at,id LIMIT ?5")
        .bind(agent_id).bind(only_new).bind(target.map(|(runtime, _)| runtime)).bind(target.map(|(_, session_id)| session_id)).bind(limit).fetch_all(&state.db).await?;
    Ok(Json(rows))
}

async fn read_review(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(review_id): Path<Uuid>,
) -> Result<Json<Vec<Message>>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let rows = sqlx::query_as::<_, Message>("SELECT id,sender_id,recipient_id,payload,target_runtime,target_session_id,review_id,artifact_ref,created_at,acknowledged_at FROM messages WHERE review_id=?1 AND (sender_id=?2 OR recipient_id=?2) ORDER BY created_at,id LIMIT 200")
        .bind(review_id).bind(agent_id).fetch_all(&state.db).await?;
    Ok(Json(rows))
}

async fn acknowledge(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Message>, ApiError> {
    let agent_id = authorize_agent(&state, &headers).await?;
    let row = sqlx::query_as::<_, Message>("UPDATE messages SET acknowledged_at=COALESCE(acknowledged_at,strftime('%Y-%m-%dT%H:%M:%fZ','now')) WHERE id=?1 AND recipient_id=?2 RETURNING id,sender_id,recipient_id,payload,target_runtime,target_session_id,review_id,artifact_ref,created_at,acknowledged_at")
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
        interpreter_cli_path: interpreter_cli_path(),
        hermes_cli_path: hermes_cli_path(),
        codex_session_index_path: codex_session_index_path(),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/agents", get(list_agents).post(create_agent))
        .route("/v1/agents/{id}/sessions", get(list_agent_sessions))
        .route(
            "/v1/agents/{id}/sessions/local-codex",
            get(list_local_codex_sessions),
        )
        .route("/v1/agents/me/status", post(update_agent_status))
        .route("/v1/agents/me/sessions/status", post(update_session_status))
        .route("/v1/agents/me/sessions", post(register_session))
        .route("/v1/messages", get(inbox).post(send_message))
        .route("/v1/reviews/{id}/messages", get(read_review))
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
            interpreter_cli_path: "/no-such-interpreter-binary-in-tests".into(),
            hermes_cli_path: "/no-such-hermes-binary-in-tests".into(),
            codex_session_index_path: None,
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

        let Json(registered) = register_session(
            State(state.clone()),
            bearer_header(&recipient.api_key),
            Json(RegisterSession {
                runtime: "codex".into(),
                session_id: thread_id.to_string(),
            }),
        )
        .await
        .expect("session registration should succeed");
        assert_eq!(registered["registered"], true);
        assert_eq!(registered["session_id"], thread_id.to_string());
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
                review_id: None,
                artifact_ref: None,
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
                runtime: None,
                session_id: None,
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
                runtime: None,
                session_id: None,
            }),
        )
        .await
        .expect("acknowledged message should leave the unread inbox");
        assert!(unread.is_empty());
    }

    #[tokio::test]
    async fn synthetic_session_activity_is_visible_and_clears_on_idle() {
        let state = test_state().await;
        let agent = make_agent(&state, "synthetic-session-presence").await;
        let session_uuid = Uuid::new_v4();
        let session_id = session_uuid.to_string();
        let index_path =
            env::temp_dir().join(format!("agentswired-presence-index-{session_uuid}.jsonl"));
        fs::write(
            &index_path,
            format!(
                "{}\n",
                json!({
                    "id":session_uuid,
                    "thread_name":"Synthetic project thread",
                    "updated_at":"2026-12-26T14:00:00Z"
                })
            ),
        )
        .expect("synthetic session index should be written");
        let mut state = state;
        state.codex_session_index_path = Some(index_path.clone());
        let Json(working) = update_session_status(
            State(state.clone()),
            bearer_header(&agent.api_key),
            Json(UpdateSessionStatus {
                runtime: "codex".into(),
                session_id: session_id.clone(),
                status: "working".into(),
                project: Some("AgentsWired".into()),
                current_task: Some("Ajouter la présence par session".into()),
                lease_minutes: Some(20),
            }),
        )
        .await
        .expect("session activity should be accepted");
        assert_eq!(working["status"], "working");
        assert_eq!(working["project"], "AgentsWired");

        let Json(sessions) = list_agent_sessions(
            State(state.clone()),
            bearer_header(&agent.api_key),
            Path(agent.agent.id),
        )
        .await
        .expect("session activity should appear in list_sessions");
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].status, "working");
        assert_eq!(sessions[0].project.as_deref(), Some("AgentsWired"));
        assert_eq!(
            sessions[0].current_task.as_deref(),
            Some("Ajouter la présence par session")
        );
        let Json(agents) = list_agents(State(state.clone()), bearer_header(&agent.api_key))
            .await
            .expect("agent status should aggregate active session activity");
        let current_agent = agents
            .iter()
            .find(|listed| listed.id == agent.agent.id)
            .expect("synthetic agent should be listed");
        assert_eq!(current_agent.status, "working");
        assert_eq!(current_agent.project.as_deref(), Some("AgentsWired"));
        let Json(local_sessions) = list_local_codex_sessions(
            State(state.clone()),
            bearer_header(&agent.api_key),
            Path(agent.agent.id),
        )
        .await
        .expect("local Codex catalog should include session activity");
        assert_eq!(local_sessions[0].status, "working");
        assert_eq!(local_sessions[0].project.as_deref(), Some("AgentsWired"));
        assert_eq!(
            local_sessions[0].current_task.as_deref(),
            Some("Ajouter la présence par session")
        );

        let Json(idle) = update_session_status(
            State(state.clone()),
            bearer_header(&agent.api_key),
            Json(UpdateSessionStatus {
                runtime: "codex".into(),
                session_id,
                status: "idle".into(),
                project: None,
                current_task: None,
                lease_minutes: None,
            }),
        )
        .await
        .expect("session should be allowed to declare itself idle");
        assert_eq!(idle["status"], "idle");

        let Json(sessions) = list_agent_sessions(
            State(state),
            bearer_header(&agent.api_key),
            Path(agent.agent.id),
        )
        .await
        .expect("idle session should remain visible");
        assert_eq!(sessions[0].status, "idle");
        assert_eq!(sessions[0].project.as_deref(), Some("AgentsWired"));
        assert!(sessions[0].current_task.is_none());
        fs::remove_file(index_path).expect("synthetic session index should be removed");
    }

    #[tokio::test]
    async fn synthetic_polling_clients_receive_only_their_targeted_messages() {
        let state = test_state().await;
        let sender = make_agent(&state, "synthetic-wire-sender").await;
        let recipient = make_agent(&state, "synthetic-polling-clients").await;
        for (runtime, session_id) in [
            ("interpreter", "interpreter-session-synthetic"),
            ("hermes", "hermes-session-synthetic"),
            ("openclaw", "openclaw-session-synthetic"),
        ] {
            let Json(activity) = update_session_status(
                State(state.clone()),
                bearer_header(&recipient.api_key),
                Json(UpdateSessionStatus {
                    runtime: runtime.into(),
                    session_id: session_id.into(),
                    status: "working".into(),
                    project: Some("AgentsWired".into()),
                    current_task: Some(format!("Synthetic {runtime} task")),
                    lease_minutes: Some(10),
                }),
            )
            .await
            .expect("polling runtime should publish its session activity");
            assert_eq!(activity["status"], "working");

            let (_, Json(message)) = send_message(
                State(state.clone()),
                bearer_header(&sender.api_key),
                Json(SendMessage {
                    recipient_id: recipient.agent.id,
                    payload: json!({"text":format!("message to {runtime}")}),
                    target_runtime: Some(runtime.into()),
                    target_session_id: Some(session_id.into()),
                    review_id: None,
                    artifact_ref: None,
                }),
            )
            .await
            .expect("polling runtime target should accept a Wire");
            assert_eq!(message.target_runtime.as_deref(), Some(runtime));
            assert_eq!(message.target_session_id.as_deref(), Some(session_id));

            let Json(delivered) = inbox(
                State(state.clone()),
                bearer_header(&recipient.api_key),
                Query(InboxQuery {
                    limit: Some(50),
                    unacknowledged_only: Some(true),
                    runtime: Some(runtime.into()),
                    session_id: Some(session_id.into()),
                }),
            )
            .await
            .expect("polling session should read its targeted Wire");
            assert_eq!(delivered.len(), 1);
            assert_eq!(delivered[0].id, message.id);

            let Json(other_session) = inbox(
                State(state.clone()),
                bearer_header(&recipient.api_key),
                Query(InboxQuery {
                    limit: Some(50),
                    unacknowledged_only: Some(true),
                    runtime: Some(runtime.into()),
                    session_id: Some(format!("{session_id}-other")),
                }),
            )
            .await
            .expect("a different polling session should be able to check its inbox");
            assert!(other_session.is_empty());
        }
    }

    #[tokio::test]
    async fn synthetic_messages_require_an_exact_session_target() {
        let state = test_state().await;
        for (runtime, sender_name, recipient_name) in [
            (
                "codex",
                "synthetic-codex-sender",
                "synthetic-codex-recipient",
            ),
            (
                "opencode",
                "synthetic-opencode-sender",
                "synthetic-opencode-recipient",
            ),
        ] {
            let sender = make_agent(&state, sender_name).await;
            let recipient = make_agent(&state, recipient_name).await;
            let selected_session = format!("{runtime}-selected-session");
            let other_session = format!("{runtime}-other-session");

            for session_id in [&selected_session, &other_session] {
                register_session_for_agent(&state, recipient.agent.id, runtime, session_id.clone())
                    .await
                    .expect("synthetic client session should register");
            }

            let unscoped = send_message(
                State(state.clone()),
                bearer_header(&sender.api_key),
                Json(SendMessage {
                    recipient_id: recipient.agent.id,
                    payload: json!({"text":"synthetic unscoped message"}),
                    target_runtime: None,
                    target_session_id: None,
                    review_id: None,
                    artifact_ref: None,
                }),
            )
            .await;
            assert!(matches!(unscoped, Err(ApiError::BadRequest(_))));

            let (status, Json(sent)) = send_message(
                State(state.clone()),
                bearer_header(&sender.api_key),
                Json(SendMessage {
                    recipient_id: recipient.agent.id,
                    payload: json!({"text":"synthetic targeted message"}),
                    target_runtime: Some(runtime.into()),
                    target_session_id: Some(selected_session.clone()),
                    review_id: None,
                    artifact_ref: None,
                }),
            )
            .await
            .expect("an exact client session target should be accepted");
            assert_eq!(status, StatusCode::CREATED);
            assert_eq!(
                sent.target_session_id.as_deref(),
                Some(selected_session.as_str())
            );

            for (session_id, expected_count) in [(&selected_session, 1), (&other_session, 0)] {
                let Json(messages) = inbox(
                    State(state.clone()),
                    bearer_header(&recipient.api_key),
                    Query(InboxQuery {
                        limit: Some(50),
                        unacknowledged_only: Some(true),
                        runtime: Some(runtime.into()),
                        session_id: Some(session_id.clone()),
                    }),
                )
                .await
                .expect("client session should read its filtered inbox");
                assert_eq!(messages.len(), expected_count);
            }
        }
    }

    #[test]
    fn interpreter_wakeup_queues_a_session_specific_mcp_reminder() {
        let command = session_wakeup_command(
            "/usr/bin/interpreter",
            "interpreter",
            "interpreter-session-123",
        )
        .expect("Interpreter should have a direct session wake command");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            &args[..4],
            ["queue", "--thread", "interpreter-session-123", "--message"]
        );
        assert!(args[4].contains("runtime=interpreter"));
        assert!(args[4].contains("session_id=interpreter-session-123"));
    }

    #[test]
    fn hermes_wakeup_resumes_the_target_session_with_an_mcp_reminder() {
        let command = session_wakeup_command(
            "/home/test/.local/bin/hermes",
            "hermes",
            "hermes-session-123",
        )
        .expect("Hermes should have a direct session wake command");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(&args[..3], ["--resume", "hermes-session-123", "-z"]);
        assert!(args[3].contains("runtime=hermes"));
        assert!(args[3].contains("session_id=hermes-session-123"));
    }

    #[tokio::test]
    async fn synthetic_target_can_select_unregistered_local_codex_thread() {
        let mut state = test_state().await;
        let sender = make_agent(&state, "synthetic-opencode").await;
        let recipient = make_agent(&state, "synthetic-codex").await;
        let thread_id = Uuid::new_v4();
        let seed_thread_id = Uuid::new_v4();
        register_session_for_agent(
            &state,
            recipient.agent.id,
            "codex",
            seed_thread_id.to_string(),
        )
        .await
        .expect("synthetic Codex agent should register a seed thread");
        let index_path =
            env::temp_dir().join(format!("agentswired-session-index-{thread_id}.jsonl"));
        fs::write(
            &index_path,
            format!(
                "{}\n",
                json!({
                    "id":thread_id,
                    "thread_name":"Synthetic destination thread",
                    "updated_at":"2026-12-26T14:00:00Z"
                })
            ),
        )
        .expect("synthetic session index should be written");
        state.codex_session_index_path = Some(index_path.clone());

        let Json(catalog) = list_local_codex_sessions(
            State(state.clone()),
            bearer_header(&sender.api_key),
            Path(recipient.agent.id),
        )
        .await
        .expect("MCP caller should be able to inspect the local Codex catalog");
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].session_id, thread_id.to_string());
        assert_eq!(catalog[0].thread_name, "Synthetic destination thread");

        let (status, Json(sent)) = send_message(
            State(state),
            bearer_header(&sender.api_key),
            Json(SendMessage {
                recipient_id: recipient.agent.id,
                payload: json!({"text":"synthetic targeted message"}),
                target_runtime: Some("codex".into()),
                target_session_id: Some(thread_id.to_string()),
                review_id: None,
                artifact_ref: None,
            }),
        )
        .await
        .expect("a discovered local Codex thread should be targetable");
        assert_eq!(status, StatusCode::CREATED);
        assert_eq!(sent.payload["text"], "synthetic targeted message");
        fs::remove_file(index_path).expect("synthetic session index should be removed");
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
