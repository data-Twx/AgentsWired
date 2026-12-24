CREATE TABLE agent_sessions (
    agent_id BLOB NOT NULL REFERENCES agents(id) ON DELETE CASCADE,
    runtime TEXT NOT NULL CHECK (runtime IN ('codex', 'opencode')),
    session_id TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (agent_id, runtime, session_id),
    UNIQUE (runtime, session_id)
);

INSERT INTO agent_sessions (agent_id, runtime, session_id, updated_at)
SELECT agent_id, 'codex', thread_id, updated_at FROM codex_sessions;

DROP TABLE codex_sessions;

CREATE INDEX agent_sessions_agent_idx ON agent_sessions (agent_id, runtime, updated_at);
