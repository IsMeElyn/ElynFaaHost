ALTER TABLE servers ADD COLUMN suspended_at TEXT;
ALTER TABLE servers ADD COLUMN deletion_scheduled_at TEXT;
ALTER TABLE servers ADD COLUMN deletion_command_id TEXT;
ALTER TABLE servers ADD COLUMN force_delete INTEGER NOT NULL DEFAULT 0 CHECK (force_delete IN (0, 1));

CREATE INDEX servers_deletion_due ON servers(deletion_scheduled_at, deletion_command_id);

CREATE TABLE node_commands_new (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    action TEXT NOT NULL CHECK (action IN ('create', 'start', 'stop', 'restart', 'kill', 'reconfigure', 'send_input', 'file_list', 'file_read', 'file_write', 'file_mkdir', 'file_delete', 'file_download', 'file_upload', 'file_rename', 'file_move', 'file_copy', 'file_archive', 'file_extract', 'delete')),
    payload TEXT,
    status TEXT NOT NULL CHECK (status IN ('queued', 'processing', 'succeeded', 'failed')) DEFAULT 'queued',
    result_json TEXT,
    error TEXT,
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    claimed_at TEXT,
    completed_at TEXT
);
INSERT INTO node_commands_new SELECT id, node_id, server_id, action, payload, status, result_json, error, created_at, claimed_at, completed_at FROM node_commands;
DROP TABLE node_commands;
ALTER TABLE node_commands_new RENAME TO node_commands;
CREATE INDEX node_commands_queue_idx ON node_commands(node_id, status, created_at);
