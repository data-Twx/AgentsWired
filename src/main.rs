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
use std::{env, io, net::SocketAddr, path::Path as FsPath, str::FromStr};
use tower_http::trace::TraceLayer;
use uuid::Uuid;

#[derive(Clone)]
struct AppState {
    db: SqlitePool,
    admin_hash: String,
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
}
#[derive(Deserialize)]
struct InboxQuery {
    limit: Option<i64>,
    unacknowledged_only: Option<bool>,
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
    let agent = sqlx::query_as::<_, Agent>("INSERT INTO agents (id,name,token_hash) VALUES (?1,?2,?3) ON CONFLICT (name) DO NOTHING RETURNING id,name,created_at")
        .bind(Uuid::new_v4()).bind(name).bind(token_hash(&api_key)).fetch_optional(&state.db).await?.ok_or(ApiError::Conflict)?;
    Ok((StatusCode::CREATED, Json(CreatedAgent { agent, api_key })))
}

async fn list_agents(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<Vec<Agent>>, ApiError> {
    authorize_agent(&state, &headers).await?;
    let agents = sqlx::query_as::<_, Agent>(
        "SELECT id,name,created_at FROM agents WHERE active = TRUE ORDER BY name",
    )
    .fetch_all(&state.db)
    .await?;
    Ok(Json(agents))
}

async fn send_message(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SendMessage>,
) -> Result<(StatusCode, Json<Message>), ApiError> {
    let sender_id = authorize_agent(&state, &headers).await?;
    let message = sqlx::query_as::<_, Message>("INSERT INTO messages (id,sender_id,recipient_id,payload) SELECT ?1,?2,id,?4 FROM agents WHERE id=?3 AND active=TRUE RETURNING id,sender_id,recipient_id,payload,created_at,acknowledged_at")
        .bind(Uuid::new_v4()).bind(sender_id).bind(body.recipient_id).bind(body.payload).fetch_optional(&state.db).await?.ok_or(ApiError::NotFound)?;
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
    sqlx::migrate::Migrator::new(FsPath::new("migrations"))
        .await?
        .run(&db)
        .await?;
    let state = AppState {
        db,
        admin_hash: token_hash(&admin),
    };
    let app = Router::new()
        .route("/health", get(health))
        .route("/v1/agents", get(list_agents).post(create_agent))
        .route("/v1/messages", get(inbox).post(send_message))
        .route("/v1/messages/{id}/ack", post(acknowledge))
        .layer(DefaultBodyLimit::max(64 * 1024))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
        .merge(mcp::router(format!("http://{addr}"), addr.to_string()));
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "agent communication API started");
    axum::serve(listener, app).await?;
    Ok(())
}
