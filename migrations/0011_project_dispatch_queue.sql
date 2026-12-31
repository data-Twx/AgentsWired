CREATE TABLE dispatch_queue (
    id BLOB PRIMARY KEY NOT NULL,
    sender_id BLOB NOT NULL REFERENCES agents(id),
    project TEXT NOT NULL CHECK (length(trim(project)) BETWEEN 1 AND 200),
    task_hint TEXT CHECK (task_hint IS NULL OR length(task_hint) <= 200),
    payload TEXT NOT NULL,
    review_id BLOB,
    artifact_ref TEXT,
    created_at TEXT NOT NULL,
    recipient_id BLOB REFERENCES agents(id) ON DELETE SET NULL,
    target_runtime TEXT,
    target_session_id TEXT,
    lease_expires_at TEXT,
    acknowledged_at TEXT
);

CREATE INDEX dispatch_queue_project_idx
    ON dispatch_queue(project, acknowledged_at, created_at);

CREATE INDEX dispatch_queue_recipient_idx
    ON dispatch_queue(recipient_id, target_runtime, target_session_id, acknowledged_at);
