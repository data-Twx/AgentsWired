use axum::{
    Router,
    http::{header::AUTHORIZATION, request::Parts},
};
use rmcp::{
    ErrorData as McpError, ServerHandler,
    handler::server::router::tool::ToolRouter,
    handler::server::{tool::Extension, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars::JsonSchema,
    tool, tool_handler, tool_router,
    transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    },
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
struct Intercom {
    http: reqwest::Client,
    base: String,
    #[allow(dead_code)]
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
struct SendArgs {
    recipient_id: String,
    payload: Value,
    target_runtime: Option<String>,
    target_session_id: Option<String>,
}
#[derive(Deserialize, JsonSchema)]
struct ListSessionsArgs {
    agent_id: String,
}
#[derive(Deserialize, JsonSchema)]
struct InboxArgs {
    limit: Option<i64>,
}
#[derive(Deserialize, JsonSchema)]
struct AckArgs {
    message_id: String,
}
#[derive(Deserialize, JsonSchema)]
struct StatusArgs {
    status: String,
    current_task: Option<String>,
    lease_minutes: Option<i64>,
}
#[derive(Deserialize, JsonSchema)]
struct CodexSessionArgs {
    thread_id: String,
}
#[derive(Deserialize, JsonSchema)]
struct RegisterSessionArgs {
    runtime: String,
    session_id: String,
}

impl Intercom {
    fn new(base: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            base,
            tool_router: Self::tool_router(),
        }
    }
    fn bearer(parts: &Parts) -> Result<&str, McpError> {
        let value = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .ok_or_else(|| McpError::invalid_request("Bearer API key required", None))?;
        let (scheme, token) = value
            .split_once(' ')
            .ok_or_else(|| McpError::invalid_request("Bearer API key required", None))?;
        if !scheme.eq_ignore_ascii_case("Bearer") || token.trim().is_empty() {
            return Err(McpError::invalid_request("Bearer API key required", None));
        }
        Ok(token.trim())
    }
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
        key: &str,
    ) -> Result<Value, McpError> {
        let mut req = self
            .http
            .request(
                method,
                format!("{}{}", self.base.trim_end_matches('/'), path),
            )
            .bearer_auth(key);
        if let Some(value) = body {
            req = req.json(&value);
        }
        let response = req
            .send()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        let status = response.status();
        let text = response
            .text()
            .await
            .map_err(|e| McpError::internal_error(e.to_string(), None))?;
        if !status.is_success() {
            return Err(McpError::internal_error(
                format!("API {status}: {text}"),
                None,
            ));
        }
        serde_json::from_str(&text).map_err(|e| McpError::internal_error(e.to_string(), None))
    }
    fn result(value: Value) -> Result<CallToolResult, McpError> {
        Ok(CallToolResult::success(vec![ContentBlock::text(
            value.to_string(),
        )]))
    }
}

#[tool_router]
impl Intercom {
    #[tool(description = "Liste les agents, leurs identifiants et leur état idle/working actuel.")]
    async fn list_agents(
        &self,
        Extension(parts): Extension<Parts>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::GET,
                "/v1/agents",
                None,
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(
        description = "Liste les sessions Codex et OpenCode enregistrées pour un agent. Fournis l'UUID de l'agent destinataire."
    )]
    async fn list_sessions(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<ListSessionsArgs>,
    ) -> Result<CallToolResult, McpError> {
        let agent_id = args
            .agent_id
            .parse::<uuid::Uuid>()
            .map_err(|_| McpError::invalid_params("agent_id must be an agent UUID", None))?;
        Self::result(
            self.request(
                reqwest::Method::GET,
                &format!("/v1/agents/{agent_id}/sessions"),
                None,
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(
        description = "Déclare ton état idle ou working. Pour working, ajoute éventuellement current_task; l'état expire après lease_minutes (30 par défaut, maximum 120). Déclare idle quand tu as terminé."
    )]
    async fn set_status(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<StatusArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/agents/me/status",
                Some(json!({"status":args.status,"current_task":args.current_task,"lease_minutes":args.lease_minutes})),
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(
        description = "Enregistre l'UUID du fil de cette session Codex pour recevoir un rappel quand un message Intercom arrive. À appeler une fois depuis la session Codex ciblée."
    )]
    async fn register_codex_session(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<CodexSessionArgs>,
    ) -> Result<CallToolResult, McpError> {
        let thread_id = args.thread_id.parse::<uuid::Uuid>().map_err(|_| {
            McpError::invalid_params("thread_id must be a Codex session UUID", None)
        })?;
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/agents/me/codex-session",
                Some(json!({"thread_id":thread_id})),
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(
        description = "Enregistre une session locale pour les rappels ciblés. runtime vaut codex ou opencode ; session_id est l'UUID/ID exact de cette session."
    )]
    async fn register_session(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<RegisterSessionArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/agents/me/sessions",
                Some(json!({"runtime":args.runtime,"session_id":args.session_id})),
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(description = "Envoie une tâche ou un message JSON à un autre agent.")]
    async fn send_message(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<SendArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/messages",
                Some(json!({"recipient_id":args.recipient_id,"payload":args.payload,"target_runtime":args.target_runtime,"target_session_id":args.target_session_id})),
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(description = "Lit les messages non acquittés de cet agent.")]
    async fn read_inbox(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<InboxArgs>,
    ) -> Result<CallToolResult, McpError> {
        let limit = args.limit.unwrap_or(50).clamp(1, 100);
        Self::result(
            self.request(
                reqwest::Method::GET,
                &format!("/v1/messages?limit={limit}"),
                None,
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(description = "Acquitte un message après l’avoir traité.")]
    async fn acknowledge(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<AckArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                &format!("/v1/messages/{}/ack", args.message_id),
                None,
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
}

#[tool_handler]
impl ServerHandler for Intercom {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::from_build_env())
            .with_instructions("Use list_agents and list_sessions to choose an agent and its registered Codex/OpenCode session. send_message can target one session with target_runtime and target_session_id; omit both to notify all sessions for that agent. register_session records a session for this agent. Keep task_id stable and acknowledge only after processing.")
    }
}

pub fn router(base: String, allowed_host: String) -> Router {
    let config = StreamableHttpServerConfig::default().with_allowed_hosts([
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
        allowed_host,
    ]);
    let service = StreamableHttpService::new(
        move || Ok(Intercom::new(base.clone())),
        LocalSessionManager::default().into(),
        config,
    );
    Router::new().route_service("/mcp", service)
}
