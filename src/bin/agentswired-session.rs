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

    let api_key = env::var("AGENTSWIRED_API_KEY")
        .or_else(|_| env::var("CODEX_INTERCOM_KEY"))
        .or_else(|_| env::var("OPENCODE_INTERCOM_KEY"))
        .map_err(|_| "set AGENTSWIRED_API_KEY or the runtime-specific Wire key")?;
    let base_url = env::var("AGENTSWIRED_URL").unwrap_or_else(|_| "http://127.0.0.1:10240".into());
    let response = reqwest::Client::new()
        .post(format!(
            "{}/v1/agents/me/sessions",
            base_url.trim_end_matches('/')
        ))
        .bearer_auth(api_key)
        .json(&json!({"runtime":runtime,"session_id":session_id}))
        .send()
        .await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(format!("AgentsWired returned HTTP {status}: {body}").into());
    }
    println!("{body}");
    Ok(())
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
