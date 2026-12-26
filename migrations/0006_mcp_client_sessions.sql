ALTER TABLE messages ADD COLUMN target_runtime TEXT;
ALTER TABLE messages ADD COLUMN target_session_id TEXT;

CREATE INDEX messages_target_inbox_idx
    ON messages (recipient_id, target_runtime, target_session_id, acknowledged_at, created_at);

CREATE TABLE agent_sessions_next (
    agent_id BLOB NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    runtime TEXT NOT NULL CHECK (runtime IN ('codex', 'opencode', 'interpreter', 'hermes', 'openclaw')),
    session_id TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (agent_id, runtime, session_id),
    UNIQUE (runtime, session_id)
);

INSERT INTO agent_sessions_next (agent_id,runtime,session_id,updated_at)
SELECT agent_id,runtime,session_id,updated_at FROM agent_sessions;

DROP TABLE agent_sessions;
ALTER TABLE agent_sessions_next RENAME TO agent_sessions;
CREATE INDEX agent_sessions_agent_idx ON agent_sessions (agent_id, runtime, updated_at);

CREATE TABLE agent_session_presence_next (
    agent_id BLOB NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    runtime TEXT NOT NULL CHECK (runtime IN ('codex', 'opencode', 'interpreter', 'hermes', 'openclaw')),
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

INSERT INTO agent_session_presence_next
    (agent_id,runtime,session_id,status,project,current_task,updated_at,expires_at)
SELECT agent_id,runtime,session_id,status,project,current_task,updated_at,expires_at
FROM agent_session_presence;

DROP TABLE agent_session_presence;
ALTER TABLE agent_session_presence_next RENAME TO agent_session_presence;
CREATE INDEX agent_session_presence_expiry_idx
    ON agent_session_presence (agent_id, status, expires_at);
