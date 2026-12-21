CREATE TABLE agents (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    name TEXT NOT NULL UNIQUE CHECK (length(trim(name)) BETWEEN 1 AND 64),
    token_hash TEXT NOT NULL UNIQUE,
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE TABLE messages (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    sender_id BLOB NOT NULL REFERENCES agents(id),
    recipient_id BLOB NOT NULL REFERENCES agents(id),
    payload TEXT NOT NULL CHECK (json_valid(payload)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    acknowledged_at TEXT
);

CREATE INDEX messages_inbox_idx ON messages (recipient_id, acknowledged_at, created_at, id);
