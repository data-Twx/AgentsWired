ALTER TABLE messages ADD COLUMN review_id BLOB;
ALTER TABLE messages ADD COLUMN artifact_ref TEXT;

CREATE INDEX messages_review_context_idx
    ON messages (review_id, created_at, id);
