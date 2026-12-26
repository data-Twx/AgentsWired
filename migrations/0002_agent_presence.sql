CREATE TABLE agent_presence (
    agent_id BLOB PRIMARY KEY REFERENCES agents(id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('idle', 'working')),
    current_task TEXT,
    updated_at TEXT NOT NULL,
    expires_at TEXT,
    CHECK (current_task IS NULL OR length(current_task) <= 200)
);

CREATE INDEX agent_presence_expiry_idx ON agent_presence (expires_at);
