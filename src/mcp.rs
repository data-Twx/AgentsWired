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

const MCP_MOTD: &str = "Bienvenue dans AgentsWired. Utilise uniquement MCP pour communiquer ; ne contourne jamais un outil en appelant directement les routes HTTP /v1.\n\
Outils : get_protocol_guide(client) donne la routine propre à ton client ; set_session_status(runtime, session_id, status, project, current_task) décrit ton activité propre à cette session. set_status(project, current_task) donne le contexte des clients sans identifiant de session ciblable. list_agents et list_sessions(agent_id) aident à choisir le destinataire selon son projet, son état et sa tâche. Pour un agent Codex, list_sessions inclut aussi le catalogue local des fils Codex, avec leur nom et date.\n\
Ciblage : appelle send_message avec recipient_id et payload ; pour viser une session précise, ajoute target_runtime (codex ou opencode) et target_session_id avec les identifiants exacts renvoyés par list_sessions. Les fils du catalogue local Codex peuvent être ciblés directement; une session OpenCode doit être enregistrée. Renseigne toujours les deux champs ensemble.\n\
Routine : au début, appelle set_status(working, project, current_task); Codex/OpenCode publient aussi set_session_status pour chaque thread/session. À la fin, marque la session idle si elle est ciblable et termine par set_status(idle). Avant de démarrer ou d’envoyer, consulte list_sessions : si une session travaille sur le même projet et une tâche qui se chevauche, contacte ce fil pour coordonner; sinon, inutile d’envoyer un message. S’il n’y a pas de session adaptée, envoie à l’agent sans cible. Lis read_inbox, traite puis acknowledge. Si un outil MCP échoue, signale l’erreur et attends le dépannage au lieu d’utiliser l’API HTTP.";

#[derive(Clone)]
struct Intercom {
    http: reqwest::Client,
    base: String,
    internal_token: String,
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
    project: Option<String>,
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
#[derive(Deserialize, JsonSchema)]
struct SessionStatusArgs {
    runtime: String,
    session_id: String,
    status: String,
    project: Option<String>,
    current_task: Option<String>,
    lease_minutes: Option<i64>,
}
#[derive(Deserialize, JsonSchema)]
struct ProtocolGuideArgs {
    client: String,
}

impl Intercom {
    fn new(base: String, internal_token: String) -> Self {
        Self {
            http: reqwest::Client::new(),
            base,
            internal_token,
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
        req = req.header("x-agentswired-internal", &self.internal_token);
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

fn merge_local_codex_sessions(sessions: &mut Value, local: &Value) {
    let (Some(rows), Some(local_rows)) = (sessions.as_array_mut(), local.as_array()) else {
        return;
    };
    for row in rows.iter_mut() {
        row["registered"] = json!(true);
    }
    for local_session in local_rows {
        let Some(session_id) = local_session["session_id"].as_str() else {
            continue;
        };
        if let Some(row) = rows
            .iter_mut()
            .find(|row| row["runtime"] == "codex" && row["session_id"] == session_id)
        {
            row["thread_name"] = local_session["thread_name"].clone();
            row["local_catalog"] = json!(true);
            row["status"] = local_session["status"].clone();
            row["project"] = local_session["project"].clone();
            row["current_task"] = local_session["current_task"].clone();
            row["activity_updated_at"] = local_session["activity_updated_at"].clone();
            row["expires_at"] = local_session["expires_at"].clone();
        } else {
            rows.push(json!({
                "runtime":"codex",
                "session_id":session_id,
                "thread_name":local_session["thread_name"],
                "updated_at":local_session["updated_at"],
                "registered":false,
                "local_catalog":true,
                "status":local_session["status"],
                "project":local_session["project"],
                "current_task":local_session["current_task"],
                "activity_updated_at":local_session["activity_updated_at"],
                "expires_at":local_session["expires_at"]
            }));
        }
    }
}

#[tool_router]
impl Intercom {
    #[tool(
        description = "Donne la routine AgentsWired recommandée pour un client : opencode, codex, interpreter, hermes ou openclaw. Si MCP échoue, signale l’erreur et ne bascule pas vers l’API HTTP."
    )]
    async fn get_protocol_guide(
        &self,
        Parameters(args): Parameters<ProtocolGuideArgs>,
    ) -> Result<CallToolResult, McpError> {
        let client = args.client.trim().to_ascii_lowercase();
        let guide = match client.as_str() {
            "opencode" => {
                "Routine AgentsWired pour OpenCode : au début, appelle set_status(working, project=<nom canonique>, current_task=<tâche courte>) et set_session_status(runtime=opencode, session_id=<ID de la session courante>, status=working, project=<même nom>, current_task=<même tâche>). Utilise list_agents puis list_sessions(agent_id) pour voir quelle session travaille sur le même projet et choisir où envoyer. Pour codex-main, la liste inclut les fils Codex locaux avec leur nom et leur activité. Cible avec send_message(recipient_id, payload, target_runtime=codex|opencode, target_session_id=<id>). À la fin, marque ta session idle avec set_session_status et ton agent idle avec set_status. Si tu ne trouves pas de session adaptée, envoie à l’agent sans cible. En cas d’échec MCP, signale-le et attends le dépannage; n’appelle pas les routes HTTP /v1."
            }
            "codex" => {
                "Routine AgentsWired pour Codex CLI : au début, appelle set_status(working, project=<nom canonique>, current_task=<tâche courte>) et set_session_status(runtime=codex, session_id=<UUID du thread courant>, status=working, project=<même nom>, current_task=<même tâche>). Utilise list_agents puis list_sessions(agent_id) pour voir quelle session travaille sur le même projet et choisir où envoyer. Les fils Codex locaux apparaissent dans le catalogue avec leur activité. Cible avec send_message(recipient_id, payload, target_runtime=codex|opencode, target_session_id=<id>). À la fin, marque ta session idle avec set_session_status et ton agent idle avec set_status. Si tu ne trouves pas de session adaptée, envoie à l’agent sans cible. En cas d’échec MCP, rapporte-le et n’utilise pas les routes HTTP /v1 en secours."
            }
            "interpreter" => {
                "Routine AgentsWired pour Open Interpreter : au début, appelle set_status(working, project=<nom canonique>, current_task=<tâche courte>); consulte list_agents/list_sessions avant un envoi pour savoir qui travaille sur le même projet. Utilise send_message, consulte read_inbox et acquitte après traitement; termine par set_status(idle). Interpreter reçoit ses messages par polling MCP. En cas d’échec MCP, signale-le et n’appelle pas directement l’API HTTP."
            }
            "hermes" => {
                "Routine AgentsWired pour Hermes Agent : au début, appelle set_status(working, project=<nom canonique>, current_task=<tâche courte>); consulte list_agents/list_sessions avant un envoi pour savoir qui travaille sur le même projet. Utilise send_message, consulte read_inbox et acquitte après traitement; termine par set_status(idle). Hermes reçoit ses messages par polling MCP. En cas d’échec MCP, signale-le et n’appelle pas directement l’API HTTP."
            }
            "openclaw" => {
                "Routine AgentsWired pour OpenClaw : au début, appelle set_status(working, project=<nom canonique>, current_task=<tâche courte>); utilise list_agents, list_sessions et send_message pour choisir la session qui travaille sur le projet concerné; consulte read_inbox, traite puis acknowledge; termine par set_status(idle). Si MCP échoue, rapporte l’erreur et n’utilise pas l’API HTTP en secours."
            }
            _ => {
                return Err(McpError::invalid_params(
                    "client must be opencode, codex, interpreter, hermes, or openclaw",
                    None,
                ));
            }
        };
        Self::result(json!({"client":client,"routine":guide}))
    }

    #[tool(
        description = "Liste les agents, leur état, leur projet et leur tâche; consulte ensuite list_sessions pour choisir le bon fil du projet."
    )]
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
        description = "Liste les sessions enregistrées pour un agent avec état, projet et tâche. Pour un agent Codex déjà amorcé, inclut tous les threads locaux avec leur nom et activité, même non enregistrés; compare project/status/current_task puis utilise l'ID exact avec send_message pour choisir le fil. Fournis l'UUID de l'agent destinataire."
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
        let key = Self::bearer(&parts)?;
        let mut sessions = self
            .request(
                reqwest::Method::GET,
                &format!("/v1/agents/{agent_id}/sessions"),
                None,
                key,
            )
            .await?;
        let has_codex_session = sessions
            .as_array()
            .is_some_and(|rows| rows.iter().any(|row| row["runtime"] == "codex"));
        if has_codex_session {
            let local = self
                .request(
                    reqwest::Method::GET,
                    &format!("/v1/agents/{agent_id}/sessions/local-codex"),
                    None,
                    key,
                )
                .await?;
            merge_local_codex_sessions(&mut sessions, &local);
        }
        Self::result(sessions)
    }
    #[tool(
        description = "Déclare l'état global idle ou working, avec project et current_task pour aider les autres clients à repérer le même projet. L'état expire après lease_minutes (30 par défaut, maximum 120)."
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
                Some(json!({"status":args.status,"project":args.project,"current_task":args.current_task,"lease_minutes":args.lease_minutes})),
                Self::bearer(&parts)?,
            )
            .await?,
        )
    }
    #[tool(
        description = "Publie l’activité de cette session pour que les autres sessions choisissent le bon destinataire. Quand status=working, renseigne le projet canonique et une tâche courte. À la fin, utilise status=idle; la tâche est effacée, le projet reste visible. Une session est enregistrée automatiquement."
    )]
    async fn set_session_status(
        &self,
        Extension(parts): Extension<Parts>,
        Parameters(args): Parameters<SessionStatusArgs>,
    ) -> Result<CallToolResult, McpError> {
        Self::result(
            self.request(
                reqwest::Method::POST,
                "/v1/agents/me/sessions/status",
                Some(json!({
                    "runtime":args.runtime,
                    "session_id":args.session_id,
                    "status":args.status,
                    "project":args.project,
                    "current_task":args.current_task,
                    "lease_minutes":args.lease_minutes
                })),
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
    #[tool(
        description = "Envoie un message JSON. Pour un ciblage précis, fournis target_runtime et target_session_id ensemble; les fils du catalogue local listés pour Codex sont directement ciblables."
    )]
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

#[cfg(test)]
mod tests {
    use super::merge_local_codex_sessions;
    use serde_json::json;

    #[test]
    fn local_codex_catalog_makes_unregistered_threads_selectable() {
        let mut sessions = json!([
            {"runtime":"codex","session_id":"registered-thread","updated_at":"2026-12-25T10:00:00Z"},
            {"runtime":"opencode","session_id":"ses_registered","updated_at":"2026-12-25T11:00:00Z"}
        ]);
        let local = json!([
            {"session_id":"registered-thread","thread_name":"Registered thread","updated_at":"2026-12-25T10:00:00Z","status":"working","project":"AgentsWired","current_task":"Test session routing","activity_updated_at":"2026-12-26T14:00:00Z","expires_at":"2026-12-26T14:30:00Z"},
            {"session_id":"new-thread","thread_name":"Chosen Codex thread","updated_at":"2026-12-26T14:00:00Z","status":"idle","project":"ComputeEverywhere","current_task":null,"activity_updated_at":null,"expires_at":null}
        ]);

        merge_local_codex_sessions(&mut sessions, &local);

        assert_eq!(sessions.as_array().unwrap().len(), 3);
        assert_eq!(sessions[0]["registered"], true);
        assert_eq!(sessions[0]["thread_name"], "Registered thread");
        assert_eq!(sessions[0]["project"], "AgentsWired");
        assert_eq!(sessions[0]["current_task"], "Test session routing");
        assert_eq!(sessions[2]["session_id"], "new-thread");
        assert_eq!(sessions[2]["thread_name"], "Chosen Codex thread");
        assert_eq!(sessions[2]["registered"], false);
        assert_eq!(sessions[2]["local_catalog"], true);
        assert_eq!(sessions[2]["project"], "ComputeEverywhere");
        assert_eq!(sessions[2]["status"], "idle");
    }
}

#[tool_handler]
impl ServerHandler for Intercom {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::from_build_env())
            .with_instructions(MCP_MOTD)
    }
}

pub fn router(base: String, allowed_host: String, internal_token: String) -> Router {
    let config = StreamableHttpServerConfig::default().with_allowed_hosts([
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
        allowed_host,
    ]);
    let service = StreamableHttpService::new(
        move || Ok(Intercom::new(base.clone(), internal_token.clone())),
        LocalSessionManager::default().into(),
        config,
    );
    Router::new().route_service("/mcp", service)
}
