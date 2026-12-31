//! Local MCP stdio bridge with first-run identity provisioning.
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
};
use uuid::Uuid;

fn private_dir() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .ok_or("HOME ou XDG_CONFIG_HOME absent")?;
    let dir = root.join("agentswired").join("identities");
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    Ok(dir)
}

fn runtime_name() -> Result<String, Box<dyn std::error::Error>> {
    let value = env::args()
        .nth(1)
        .ok_or("usage : agentswired-connect <nom-client>")?;
    if value.is_empty()
        || value.len() > 40
        || !value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    {
        return Err("nom-client invalide".into());
    }
    Ok(value)
}

fn write_private(path: &std::path::Path, value: &str) -> Result<(), Box<dyn std::error::Error>> {
    let tmp = path.with_extension(format!("tmp-{}", Uuid::new_v4().simple()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    file.write_all(value.as_bytes())?;
    file.sync_all()?;
    fs::rename(tmp, path)?;
    Ok(())
}

async fn identity(
    client: &reqwest::Client,
    base: &str,
    name: &str,
    recover: bool,
) -> Result<String, Box<dyn std::error::Error>> {
    let root = private_dir()?;
    let parsed = reqwest::Url::parse(base)?;
    let port = parsed.port_or_known_default().ok_or("port absent")?;
    let dir = if port == 10240 {
        root
    } else {
        root.join(format!("local-{port}"))
    };
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    let path = dir.join(format!("{name}.key"));
    let id_path = dir.join(format!("{name}.id"));
    if path.exists() && !recover {
        return Ok(fs::read_to_string(path)?.trim().to_owned());
    }
    let lock_path = dir.join(format!("{name}.lock"));
    let lock = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&lock_path)
        .map_err(|_| "enrôlement déjà en cours ou fichier .lock périmé")?;
    let result = async {
        if path.exists() && !recover {
            return Ok(fs::read_to_string(&path)?.trim().to_owned());
        }
        let cookie = if let Some(path) = env::var_os("AGENTSWIRED_ENROLLMENT_ADMIN_FILE") {
            let path = PathBuf::from(path);
            let metadata = fs::symlink_metadata(&path)?;
            if !metadata.file_type().is_file() {
                return Err("fichier de jeton administrateur invalide".into());
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if metadata.permissions().mode() & 0o077 != 0 {
                    return Err("fichier de jeton administrateur non privé".into());
                }
            }
            let token = fs::read_to_string(path)?;
            let response = client
                .post(format!("{base}/admin/api/login"))
                .header("Origin", base)
                .json(&json!({"token":token.trim()}))
                .send()
                .await?;
            if !response.status().is_success() {
                return Err("authentification administrateur refusée".into());
            }
            Some(
                response
                    .headers()
                    .get(reqwest::header::SET_COOKIE)
                    .ok_or("cookie administrateur absent")?
                    .to_str()?
                    .split(';')
                    .next()
                    .ok_or("cookie invalide")?
                    .to_owned(),
            )
        } else {
            None
        };
        let saved_id = if id_path.exists() {
            Some(Uuid::parse_str(fs::read_to_string(&id_path)?.trim())?.to_string())
        } else {
            let mut request = client.get(format!("{base}/admin/api/agents"));
            if let Some(value) = &cookie {
                request = request.header(reqwest::header::COOKIE, value);
            }
            let response = request.send().await?;
            if !response.status().is_success() {
                return Err("accès local à la console requis pour l'enrôlement".into());
            }
            let agents: Value = response.json().await?;
            agents
                .as_array()
                .ok_or("liste d'agents invalide")?
                .iter()
                .find(|a| a["name"].as_str() == Some(name) && a["active"] == true)
                .and_then(|a| a["id"].as_str())
                .map(str::to_owned)
        };
        let body: Value = if let Some(id) = saved_id {
            let mut request = client.post(format!("{base}/admin/api/agents/{id}/rotate-key"));
            if let Some(value) = &cookie {
                request = request.header(reqwest::header::COOKIE, value);
            }
            let response = request
                .header("Origin", base)
                .json(&json!({}))
                .send()
                .await?;
            if !response.status().is_success() {
                return Err(format!(
                    "récupération refusée ({}) ; vérifier que l'agent est actif",
                    response.status()
                )
                .into());
            }
            response.json().await?
        } else {
            if recover {
                return Err("identité introuvable ; récupération refusée".into());
            }
            let mut request = client.post(format!("{base}/admin/api/agents"));
            if let Some(value) = &cookie {
                request = request.header(reqwest::header::COOKIE, value);
            }
            let response = request
                .header("Origin", base)
                .json(&json!({"name":name,"tenant_id":"00000000-0000-4000-8000-000000000001"}))
                .send()
                .await?;
            if !response.status().is_success() {
                return Err(format!("enrôlement refusé ({})", response.status()).into());
            }
            response.json().await?
        };
        let id = body["agent_id"]
            .as_str()
            .or_else(|| body["agent"]["id"].as_str())
            .ok_or("identifiant absent")?;
        let key = body["api_key"].as_str().ok_or("clé absente")?;
        // Save the identity first so recovery remains possible if the process stops.
        write_private(&id_path, id)?;
        write_private(&path, key)?;
        Ok::<String, Box<dyn std::error::Error>>(key.to_owned())
    }
    .await;
    drop(lock);
    let _ = fs::remove_file(lock_path);
    result
}

fn json_response(body: &str) -> Option<String> {
    if serde_json::from_str::<Value>(body).is_ok() {
        return Some(body.to_owned());
    }
    body.lines()
        .filter_map(|line| line.strip_prefix("data:").map(str::trim))
        .find(|line| serde_json::from_str::<Value>(line).is_ok())
        .map(str::to_owned)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let name = runtime_name()?;
    // Loopback only. This avoids turning a remote endpoint into an unauthenticated enrollment service.
    let base =
        env::var("AGENTSWIRED_LOCAL_URL").unwrap_or_else(|_| "http://127.0.0.1:10240".into());
    let url = reqwest::Url::parse(&base)?;
    if url.scheme() != "http"
        || url.host_str() != Some("127.0.0.1")
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
    {
        return Err("AGENTSWIRED_LOCAL_URL doit être une origine HTTP 127.0.0.1".into());
    }
    let base = base.trim_end_matches('/');
    let client = reqwest::Client::builder().no_proxy().build()?;
    let mut key = identity(&client, base, &name, false).await?;
    let mut session: Option<String> = None;
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = serde_json::from_str(&line)?;
        let mut req = client
            .post(format!("{base}/mcp"))
            .bearer_auth(&key)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json");
        if let Some(id) = &session {
            req = req.header("Mcp-Session-Id", id);
        }
        let res = req.body(line).send().await?;
        if !res.status().is_success() {
            return Err(format!("requête MCP refusée ({})", res.status()).into());
        }
        if let Some(id) = res.headers().get("mcp-session-id") {
            session = Some(id.to_str()?.to_owned());
        }
        let body = res.text().await?;
        if parsed.get("id").is_some() {
            let mut response = json_response(&body).ok_or("réponse MCP JSON absente")?;
            if serde_json::from_str::<Value>(&response)
                .ok()
                .and_then(|v| {
                    v["error"]["message"].as_str().map(|message| {
                        message.starts_with("API 401 Unauthorized:")
                            && message.contains("Bearer token required or invalid")
                    })
                })
                .unwrap_or(false)
            {
                key = identity(&client, base, &name, true).await?;
                let mut retry = client
                    .post(format!("{base}/mcp"))
                    .bearer_auth(&key)
                    .header("Accept", "application/json, text/event-stream")
                    .header("Content-Type", "application/json");
                if let Some(id) = &session {
                    retry = retry.header("Mcp-Session-Id", id);
                }
                let retry = retry.json(&parsed).send().await?;
                if !retry.status().is_success() {
                    return Err(format!("requête MCP refusée ({})", retry.status()).into());
                }
                response = json_response(&retry.text().await?).ok_or("réponse MCP JSON absente")?;
            }
            writeln!(stdout, "{response}")?;
            stdout.flush()?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::json_response;
    #[test]
    fn parses_json_and_event_stream() {
        assert_eq!(json_response("{\"id\":1}").as_deref(), Some("{\"id\":1}"));
        assert_eq!(
            json_response("event: message\ndata: {\"id\":2}\n\n").as_deref(),
            Some("{\"id\":2}")
        );
        assert_eq!(json_response("event: ping\n"), None);
    }
}
