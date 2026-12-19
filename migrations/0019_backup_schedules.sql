CREATE TABLE backup_schedules (
    id TEXT PRIMARY KEY NOT NULL,
    server_id TEXT NOT NULL UNIQUE REFERENCES servers(id) ON DELETE CASCADE,
    interval_hours INTEGER NOT NULL CHECK (interval_hours BETWEEN 1 AND 720),
    next_run_at TEXT NOT NULL,
    last_run_at TEXT,
    last_command_id TEXT,
    last_status TEXT NOT NULL DEFAULT 'idle' CHECK (last_status IN ('idle', 'queued', 'succeeded', 'failed')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

CREATE INDEX backup_schedules_due ON backup_schedules(next_run_at, last_status);
