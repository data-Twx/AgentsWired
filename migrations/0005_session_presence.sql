ALTER TABLE agent_presence
    ADD COLUMN project TEXT CHECK (project IS NULL OR length(project) <= 200);

CREATE TABLE agent_session_presence (
    agent_id BLOB NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    runtime TEXT NOT NULL CHECK (runtime IN ('codex', 'opencode')),
    session_id TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('idle', 'working')),
    project TEXT,
    current_task TEXT,
    updated_at TEXT NOT NULL,
    expires_at TEXT,
    PRIMARY KEY (agent_id, runtime, session_id),
    CHECK (project IS NULL OR length(project) <= 200),
    CHECK (current_task IS NULL OR length(current_task) <= 200)
);

CREATE INDEX agent_session_presence_expiry_idx
    ON agent_session_presence (agent_id, status, expires_at);
