use serde::Deserialize;
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use uuid::Uuid;

const MAX_SESSIONS: usize = 10_000;
const MAX_CATALOG_BYTES: u64 = 64 * 1024 * 1024;
const MAX_FILE_METADATA_BYTES: usize = 2 * 1024 * 1024;
const FILE_HEAD_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub struct ClaudeSession {
    pub session_id: String,
    pub title: String,
    pub updated_at: Option<String>,
    pub workspace: Option<String>,
    pub working_directory: Option<PathBuf>,
}

#[derive(Debug)]
pub struct ClaudeSessionCatalog {
    pub sessions: Vec<ClaudeSession>,
    pub complete: bool,
}

#[derive(Deserialize)]
struct MetadataLine {
    #[serde(rename = "type")]
    record_type: Option<String>,
    #[serde(rename = "customTitle")]
    custom_title: Option<String>,
    #[serde(rename = "aiTitle")]
    ai_title: Option<String>,
    cwd: Option<String>,
}

pub fn default_config_dir() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("CLAUDE_CONFIG_DIR") {
        return Some(PathBuf::from(path));
    }
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .map(|home| home.join(".claude"))
}

pub fn list_local_sessions(config_dir: &Path) -> ClaudeSessionCatalog {
    let projects_dir = config_dir.join("projects");
    let projects = match fs::read_dir(&projects_dir) {
        Ok(projects) => projects,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return ClaudeSessionCatalog {
                sessions: Vec::new(),
                complete: false,
            };
        }
        Err(error) => {
            tracing::warn!(%error, "could not read Claude projects directory");
            return ClaudeSessionCatalog {
                sessions: Vec::new(),
                complete: false,
            };
        }
    };

    let mut files = Vec::new();
    let mut complete = true;
    for project in projects {
        let project = match project {
            Ok(project) if project.file_type().is_ok_and(|kind| kind.is_dir()) => project,
            Ok(_) => continue,
            Err(error) => {
                tracing::warn!(%error, "could not inspect Claude project entry");
                complete = false;
                continue;
            }
        };
        let entries = match fs::read_dir(project.path()) {
            Ok(entries) => entries,
            Err(error) => {
                tracing::warn!(%error, "could not read Claude project sessions");
                complete = false;
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) if entry.file_type().is_ok_and(|kind| kind.is_file()) => entry,
                Ok(_) => continue,
                Err(error) => {
                    tracing::warn!(%error, "could not inspect Claude session entry");
                    complete = false;
                    continue;
                }
            };
            let path = entry.path();
            if path
                .extension()
                .is_none_or(|extension| extension != "jsonl")
                || path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(|stem| Uuid::parse_str(stem).ok())
                    .is_none()
            {
                continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) => {
                    tracing::warn!(%error, "could not inspect Claude session metadata");
                    complete = false;
                    continue;
                }
            };
            files.push((path, metadata.len(), metadata.modified().ok()));
        }
    }

    files.sort_by(|left, right| right.2.cmp(&left.2));
    if files.len() > MAX_SESSIONS {
        files.truncate(MAX_SESSIONS);
        complete = false;
    }

    let mut sessions = Vec::with_capacity(files.len());
    let mut bytes_scanned = 0_u64;
    for (path, file_size, modified) in files {
        if bytes_scanned >= MAX_CATALOG_BYTES {
            complete = false;
            break;
        }
        let remaining = (MAX_CATALOG_BYTES - bytes_scanned) as usize;
        let read_limit = MAX_FILE_METADATA_BYTES.min(remaining);
        let metadata = match read_session_metadata(&path, file_size, read_limit) {
            Ok(metadata) => metadata,
            Err(error) => {
                tracing::warn!(%error, "could not read Claude session metadata");
                complete = false;
                ClaudeFileMetadata::default()
            }
        };
        bytes_scanned = bytes_scanned.saturating_add(file_size.min(read_limit as u64));

        let Some(session_id) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        let working_directory = metadata
            .cwd
            .filter(|cwd| Path::new(cwd).is_absolute())
            .map(PathBuf::from);
        let workspace = working_directory
            .as_deref()
            .and_then(Path::file_name)
            .and_then(|name| name.to_str())
            .map(str::to_owned);
        let title = metadata
            .custom_title
            .or(metadata.ai_title)
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| format!("Claude · {}", &session_id[..8]));
        let updated_at = modified
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .and_then(|duration| chrono::DateTime::from_timestamp(duration.as_secs() as i64, 0))
            .map(|time| time.to_rfc3339());
        sessions.push(ClaudeSession {
            session_id: session_id.to_owned(),
            title,
            updated_at,
            workspace,
            working_directory,
        });
    }

    ClaudeSessionCatalog { sessions, complete }
}

#[derive(Default)]
struct ClaudeFileMetadata {
    cwd: Option<String>,
    custom_title: Option<String>,
    ai_title: Option<String>,
}

fn read_session_metadata(
    path: &Path,
    file_size: u64,
    read_limit: usize,
) -> io::Result<ClaudeFileMetadata> {
    let mut file = File::open(path)?;
    let mut metadata = ClaudeFileMetadata::default();
    let head_len = (file_size as usize).min(FILE_HEAD_BYTES).min(read_limit);
    let mut head = vec![0; head_len];
    file.read_exact(&mut head)?;
    parse_metadata_lines(&head, &mut metadata);

    if file_size as usize > head_len && read_limit > head_len {
        let tail_len = (read_limit - head_len).min(file_size as usize - head_len);
        file.seek(SeekFrom::End(-(tail_len as i64)))?;
        let mut tail = vec![0; tail_len];
        file.read_exact(&mut tail)?;
        parse_metadata_lines(&tail, &mut metadata);
    }
    Ok(metadata)
}

fn parse_metadata_lines(bytes: &[u8], metadata: &mut ClaudeFileMetadata) {
    for line in bytes.split(|byte| *byte == b'\n') {
        let Ok(line) = serde_json::from_slice::<MetadataLine>(line) else {
            continue;
        };
        if metadata.cwd.is_none() {
            metadata.cwd = line.cwd.filter(|cwd| !cwd.trim().is_empty());
        }
        match line.record_type.as_deref() {
            Some("custom-title") => metadata.custom_title = line.custom_title,
            Some("ai-title") => metadata.ai_title = line.ai_title,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::list_local_sessions;
    use serde_json::json;
    use std::{fs, path::PathBuf};
    use uuid::Uuid;

    fn temp_dir() -> PathBuf {
        std::env::temp_dir().join(format!("agentswired-claude-catalog-{}", Uuid::new_v4()))
    }

    #[test]
    fn lists_exact_session_id_and_safe_metadata_without_transcript_text() {
        let root = temp_dir();
        let project = root.join("projects").join("-synthetic-project");
        fs::create_dir_all(&project).unwrap();
        let session_id = Uuid::new_v4();
        fs::write(
            project.join(format!("{session_id}.jsonl")),
            format!(
                "{}\n{}\n",
                json!({"type":"user","cwd":"/tmp/synthetic-project","message":{"content":"private transcript must not be returned"}}),
                json!({"type":"custom-title","customTitle":"MCP targeting test"})
            ),
        )
        .unwrap();

        let catalog = list_local_sessions(&root);
        assert!(catalog.complete);
        assert_eq!(catalog.sessions.len(), 1);
        let session = &catalog.sessions[0];
        assert_eq!(session.session_id, session_id.to_string());
        assert_eq!(session.title, "MCP targeting test");
        assert_eq!(session.workspace.as_deref(), Some("synthetic-project"));
        assert_eq!(
            session.working_directory.as_deref(),
            Some(std::path::Path::new("/tmp/synthetic-project"))
        );

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn ignores_non_uuid_files_and_nested_subagent_transcripts() {
        let root = temp_dir();
        let project = root.join("projects").join("-synthetic-project");
        let nested = project.join(Uuid::new_v4().to_string()).join("subagents");
        fs::create_dir_all(&nested).unwrap();
        fs::write(project.join("not-a-session.jsonl"), "{}\n").unwrap();
        fs::write(nested.join(format!("{}.jsonl", Uuid::new_v4())), "{}\n").unwrap();

        let catalog = list_local_sessions(&root);
        assert!(catalog.complete);
        assert!(catalog.sessions.is_empty());

        let _ = fs::remove_dir_all(root);
    }
}
