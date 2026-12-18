CREATE TABLE nodes (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL,
    credential_hash BLOB,
    status TEXT NOT NULL CHECK (status IN ('offline', 'online', 'revoked')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    last_seen_at TEXT,
    revoked_at TEXT
);

CREATE INDEX nodes_status_idx ON nodes(status);
