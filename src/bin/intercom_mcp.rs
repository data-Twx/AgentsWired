use rmcp::{
    ErrorData as McpError, ServerHandler, ServiceExt,
    handler::server::router::tool::ToolRouter,
    model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig},
    schemars::JsonSchema,
    tool, tool_handler, tool_router,
    transport::stdio,
    wrapper::Parameters,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone)]
struct Intercom {
    http: reqwest::Client,
    base: String,
    key: String,
    tool_router: ToolRouter<Self>,
}

#[derive(Deserialize, JsonSchema)]
struct SendArgs {
    recipient_id: String,
    payload: Value,
}
#[derive(Deserialize, JsonSchema)]
struct InboxArgs {
    limit: Option<i64>,
}
#[derive(Deserialize, JsonSchema)]
struct AckArgs {
    message_id: String,
}

impl Intercom {
    fn new(base: String, key: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            base,
            key,
            tool_router: Self::tool_router(),
        }
    }
    async fn request(
        &self,
        method: reqwest::Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, McpError> {
        let mut req = self
            .http
            .request(
                method,
                format!("{}{}", self.base.trim_end_matches('/'), path),
            )
            .bearer_auth(&self.key);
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
    #[tool(description = "Liste les agents joignables et leurs identifiants.")]
    async fn list_agents(&self) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(reqwest::Method::GET, "/v1/agents", None)
                .await?,
        )
    }
    #[tool(description = "Envoie une tâche ou un message JSON à un autre agent.")]
    async fn send_message(
        &self,
        Parameters(args): Parameters<SendArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/messages",
                Some(json!({"recipient_id":args.recipient_id,"payload":args.payload})),
            )
            .await?,
        )
    }
    #[tool(description = "Lit les messages non acquittés de cet agent.")]
    async fn read_inbox(
        &self,
        Parameters(args): Parameters<InboxArgs>,
    ) -> Result<CallToolResult, McpError> {
        let limit = args.limit.unwrap_or(50).clamp(1, 100);
        Self::result(
            self.request(
                reqwest::Method::GET,
                &format!("/v1/messages?limit={limit}"),
                None,
            )
            .await?,
        )
    }
    #[tool(description = "Acquitte un message après l’avoir traité.")]
    async fn acknowledge(
        &self,
        Parameters(args): Parameters<AckArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                &format!("/v1/messages/{}/ack", args.message_id),
                None,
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
            .with_instructions("Use list_agents, send_message, read_inbox and acknowledge to coordinate tasks. Keep task_id stable and acknowledge only after processing.")
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let base = std::env::var("INTERCOM_API_URL")?;
    let key = std::env::var("INTERCOM_API_KEY")?;
    let service = Intercom::new(base, key).serve(stdio()).await?;
    service.waiting().await?;
    Ok(())
}
