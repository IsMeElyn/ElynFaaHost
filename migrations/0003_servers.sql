CREATE TABLE servers (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id),
    name TEXT NOT NULL,
    image TEXT NOT NULL,
    memory_bytes INTEGER NOT NULL,
    cpu_millis INTEGER NOT NULL,
    process_limit INTEGER NOT NULL,
    startup_command TEXT,
    environment_json TEXT NOT NULL,
    ports_json TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('installing', 'starting', 'running', 'stopping', 'offline', 'restarting', 'error')),
    last_error TEXT,
    last_command_id TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX servers_node_idx ON servers(node_id, created_at);
CREATE INDEX servers_status_idx ON servers(status);
