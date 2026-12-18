CREATE TABLE node_commands (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    server_id TEXT NOT NULL,
    action TEXT NOT NULL CHECK (action IN ('create', 'start', 'stop', 'kill')),
    payload TEXT,
    status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued', 'processing', 'succeeded', 'failed')),
    error TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    claimed_at TEXT,
    completed_at TEXT
);

CREATE INDEX node_commands_queue_idx ON node_commands(node_id, status, created_at);
