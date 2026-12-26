use serde_json::{Value, json};
use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let action = args
        .next()
        .ok_or("usage: agentswired-session <list-local|register> <codex|opencode> [session-id]")?;
    let runtime = args
        .next()
        .ok_or("runtime is required: codex or opencode")?;
    if runtime != "codex" && runtime != "opencode" {
        return Err("runtime must be codex or opencode".into());
    }
    if action == "list-local" {
        let sessions = if runtime == "codex" {
            json!(list_codex_sessions()?)
        } else {
            list_opencode_sessions()?
        };
        println!("{}", serde_json::to_string_pretty(&sessions)?);
        return Ok(());
    }
    if action != "register" {
        return Err("action must be list-local or register".into());
    }
    let session_id = match args.next() {
        Some(id) => id,
        None if runtime == "codex" => env::var("CODEX_SESSION_ID")
            .or_else(|_| env::var("CODEX_THREAD_ID"))
            .map_err(|_| "Codex did not expose CODEX_SESSION_ID to this command")?,
        None => return Err("OpenCode registration requires an explicit session ID".into()),
    };
    if session_id.trim().is_empty()
        || session_id.len() > 200
        || session_id.chars().any(char::is_control)
    {
        return Err("session ID must contain 1 to 200 visible characters".into());
    }

    let api_key_env = runtime_key_env(&runtime);
    let api_key = env::var("AGENTSWIRED_API_KEY")
        .or_else(|_| env::var(api_key_env))
        .map_err(|_| "set AGENTSWIRED_API_KEY or the runtime-specific Wire key")?;
    let base_url = env::var("AGENTSWIRED_URL").unwrap_or_else(|_| "http://127.0.0.1:10240".into());
    register_via_mcp(&base_url, &api_key, &runtime, &session_id).await?;
    Ok(())
}

fn runtime_key_env(runtime: &str) -> &'static str {
    match runtime {
        "codex" => "CODEX_INTERCOM_KEY",
        "opencode" => "OPENCODE_INTERCOM_KEY",
        _ => unreachable!("runtime is validated before selecting its key"),
    }
}

#[cfg(test)]
mod tests {
    use super::runtime_key_env;

    #[test]
    fn registration_uses_the_key_for_its_runtime() {
        assert_eq!(runtime_key_env("codex"), "CODEX_INTERCOM_KEY");
        assert_eq!(runtime_key_env("opencode"), "OPENCODE_INTERCOM_KEY");
    }
}

async fn register_via_mcp(
    base_url: &str,
    api_key: &str,
    runtime: &str,
    session_id: &str,
) -> Result<(), Box<dyn Error>> {
    let endpoint = format!("{}/mcp", base_url.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let accept = "application/json, text/event-stream";
    let initialize = client
        .post(&endpoint)
        .bearer_auth(api_key)
        .header(reqwest::header::ACCEPT, accept)
        .json(&json!({
            "jsonrpc":"2.0",
            "id":1,
            "method":"initialize",
            "params":{
                "protocolVersion":"2025-03-26",
                "capabilities":{},
                "clientInfo":{"name":"agentswired-session","version":env!("CARGO_PKG_VERSION")}
            }
        }))
        .send()
        .await?;
    let status = initialize.status();
    let session_header = initialize
        .headers()
        .get("mcp-session-id")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let body = initialize.text().await?;
    if !status.is_success() {
        return Err(format!("AgentsWired MCP initialize returned HTTP {status}: {body}").into());
    }
    let initialize_result =
        parse_mcp_json(&body).ok_or("AgentsWired MCP initialize returned no JSON-RPC response")?;
    if initialize_result["error"].is_object() {
        return Err(format!("AgentsWired MCP initialize failed: {initialize_result}").into());
    }
    let protocol_version = initialize_result["result"]["protocolVersion"]
        .as_str()
        .ok_or("AgentsWired MCP initialize response omitted protocolVersion")?;

    let mut initialized = client
        .post(&endpoint)
        .bearer_auth(api_key)
        .header(reqwest::header::ACCEPT, accept)
        .header("mcp-protocol-version", protocol_version);
    if let Some(session_id) = &session_header {
        initialized = initialized.header("mcp-session-id", session_id);
    }
    let response = initialized
        .json(&json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
        .send()
        .await?;
    if !response.status().is_success() {
        let status = response.status();
        let body = response.text().await?;
        return Err(
            format!("AgentsWired MCP initialization returned HTTP {status}: {body}").into(),
        );
    }

    let mut call = client
        .post(&endpoint)
        .bearer_auth(api_key)
        .header(reqwest::header::ACCEPT, accept)
        .header("mcp-protocol-version", protocol_version);
    if let Some(session_id) = session_header {
        call = call.header("mcp-session-id", session_id);
    }
    let response = call
        .json(&json!({
            "jsonrpc":"2.0",
            "id":2,
            "method":"tools/call",
            "params":{"name":"register_session","arguments":{"runtime":runtime,"session_id":session_id}}
        }))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(
            format!("AgentsWired MCP register_session returned HTTP {status}: {body}").into(),
        );
    }
    let result = parse_mcp_json(&body).ok_or("AgentsWired MCP returned no JSON-RPC result")?;
    if result["error"].is_object() || result["result"]["isError"] == true {
        return Err(format!("AgentsWired MCP tool failed: {result}").into());
    }
    println!("{}", result["result"]);
    Ok(())
}

fn parse_mcp_json(body: &str) -> Option<Value> {
    body.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .find_map(|data| serde_json::from_str(data).ok())
        .or_else(|| serde_json::from_str(body).ok())
}

fn codex_sessions_root() -> Result<PathBuf, Box<dyn Error>> {
    if let Ok(root) = env::var("CODEX_HOME") {
        return Ok(PathBuf::from(root).join("sessions"));
    }
    let home = env::var("HOME").or_else(|_| env::var("USERPROFILE"))?;
    Ok(PathBuf::from(home).join(".codex").join("sessions"))
}

fn walk_codex_sessions(root: &Path, sessions: &mut Vec<Value>) -> Result<(), Box<dyn Error>> {
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            walk_codex_sessions(&path, sessions)?;
            continue;
        }
        if path.extension().and_then(|value| value.to_str()) != Some("jsonl") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        let Some(id) = stem.get(stem.len().saturating_sub(36)..) else {
            continue;
        };
        if uuid::Uuid::parse_str(id).is_err() {
            continue;
        }
        let modified_at = entry
            .metadata()?
            .modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        sessions.push(json!({
            "runtime":"codex",
            "session_id":id,
            "modified_at_unix":modified_at
        }));
    }
    Ok(())
}

fn list_codex_sessions() -> Result<Vec<Value>, Box<dyn Error>> {
    let mut sessions = Vec::new();
    walk_codex_sessions(&codex_sessions_root()?, &mut sessions)?;
    sessions.sort_by(|left, right| {
        right["modified_at_unix"]
            .as_u64()
            .cmp(&left["modified_at_unix"].as_u64())
    });
    Ok(sessions)
}

fn list_opencode_sessions() -> Result<Value, Box<dyn Error>> {
    let cli = env::var("OPENCODE_CLI_PATH").unwrap_or_else(|_| "opencode".into());
    let output = Command::new(cli)
        .args(["session", "list", "--format", "json", "--max-count", "1000"])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "opencode session list failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}
