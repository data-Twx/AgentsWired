CREATE TABLE tenants (
    id BLOB PRIMARY KEY CHECK (length(id) = 16),
    name TEXT NOT NULL UNIQUE CHECK (length(trim(name)) BETWEEN 1 AND 100),
    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

INSERT INTO tenants (id,name)
VALUES (X'00000000000040008000000000000001','Default workspace');

ALTER TABLE agents ADD COLUMN tenant_id BLOB REFERENCES tenants(id);
UPDATE agents SET tenant_id=X'00000000000040008000000000000001' WHERE tenant_id IS NULL;
CREATE INDEX agents_tenant_idx ON agents (tenant_id,active,name);
