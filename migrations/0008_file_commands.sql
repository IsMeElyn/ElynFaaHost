CREATE TABLE node_commands_new (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    server_id TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('create', 'start', 'stop', 'restart', 'kill', 'reconfigure', 'send_input', 'file_list', 'file_read', 'file_write')),
    payload TEXT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'processing', 'succeeded', 'failed')),
    error TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    claimed_at TEXT,
    completed_at TEXT,
    result_json TEXT
);

INSERT INTO node_commands_new (id, node_id, server_id, action, payload, status, error, created_at, claimed_at, completed_at, result_json)
SELECT id, node_id, server_id, action, payload, status, error, created_at, claimed_at, completed_at, result_json
FROM node_commands;

DROP TABLE node_commands;
ALTER TABLE node_commands_new RENAME TO node_commands;
CREATE INDEX node_commands_queue_idx ON node_commands(node_id, status, created_at);
