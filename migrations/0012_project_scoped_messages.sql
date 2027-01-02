ALTER TABLE messages ADD COLUMN project TEXT;

UPDATE messages
SET project = (
    SELECT p.project
    FROM agent_session_presence p
    WHERE p.agent_id = messages.recipient_id
      AND p.runtime = messages.target_runtime
      AND p.session_id = messages.target_session_id
      AND p.project IS NOT NULL
)
WHERE target_runtime IS NOT NULL AND target_session_id IS NOT NULL;

UPDATE messages
SET project = (
    SELECT p.project
    FROM agent_presence p
    WHERE p.agent_id = messages.sender_id
      AND p.project IS NOT NULL
)
WHERE project IS NULL
  AND (SELECT COUNT(*) FROM (
      SELECT p.project FROM agent_session_presence p WHERE p.agent_id=messages.sender_id AND p.project IS NOT NULL
      UNION SELECT p.project FROM agent_presence p WHERE p.agent_id=messages.sender_id AND p.project IS NOT NULL
  )) = 1;

UPDATE messages
SET project = (
    SELECT p.project
    FROM agent_presence p
    WHERE p.agent_id = messages.recipient_id
      AND p.project IS NOT NULL
)
WHERE project IS NULL
  AND (SELECT COUNT(*) FROM (
      SELECT p.project FROM agent_session_presence p WHERE p.agent_id=messages.recipient_id AND p.project IS NOT NULL
      UNION SELECT p.project FROM agent_presence p WHERE p.agent_id=messages.recipient_id AND p.project IS NOT NULL
  )) = 1;

CREATE INDEX messages_project_inbox_idx
    ON messages (recipient_id, project, acknowledged_at, created_at, id);
