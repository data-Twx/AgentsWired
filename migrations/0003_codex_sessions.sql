CREATE TABLE codex_sessions (
    agent_id BLOB PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE,
    thread_id TEXT NOT NULL UNIQUE,
    updated_at TEXT NOT NULL
);
