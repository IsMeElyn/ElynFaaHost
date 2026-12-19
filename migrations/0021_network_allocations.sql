CREATE TABLE network_allocations (
    id TEXT PRIMARY KEY NOT NULL,
    node_id TEXT NOT NULL REFERENCES nodes(id) ON DELETE CASCADE,
    server_id TEXT NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    bind_address TEXT NOT NULL,
    host_port INTEGER NOT NULL CHECK (host_port BETWEEN 1 AND 65535),
    protocol TEXT NOT NULL CHECK (protocol IN ('tcp', 'udp')),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    UNIQUE (node_id, bind_address, host_port, protocol)
);

CREATE INDEX network_allocations_server ON network_allocations(server_id);

INSERT OR IGNORE INTO network_allocations (id, node_id, server_id, bind_address, host_port, protocol)
SELECT servers.id || ':' || ports.key, servers.node_id, servers.id,
       json_extract(ports.value, '$.bind_address'),
       CAST(json_extract(ports.value, '$.host_port') AS INTEGER),
       json_extract(ports.value, '$.protocol')
FROM servers, json_each(servers.ports_json) AS ports;
