CREATE TABLE server_templates (
    id TEXT PRIMARY KEY NOT NULL,
    name TEXT NOT NULL UNIQUE,
    description TEXT NOT NULL,
    image TEXT NOT NULL,
    startup_command TEXT,
    environment_json TEXT NOT NULL,
    ports_json TEXT NOT NULL,
    memory_bytes INTEGER NOT NULL,
    cpu_millis INTEGER NOT NULL,
    process_limit INTEGER NOT NULL,
    supported_versions_json TEXT NOT NULL,
    is_builtin INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0, 1)),
    created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
);

ALTER TABLE servers ADD COLUMN template_id TEXT REFERENCES server_templates(id) ON DELETE SET NULL;

INSERT INTO server_templates (id, name, description, image, startup_command, environment_json, ports_json, memory_bytes, cpu_millis, process_limit, supported_versions_json, is_builtin)
VALUES
('d702fe75-6b17-4bbc-a289-12d41f9b2202', 'Minecraft Java', 'Minecraft Java server using the itzg image. Set EULA=TRUE before creating the server.', 'itzg/minecraft-server:latest', NULL, '{"EULA":"TRUE","VERSION":"LATEST"}', '[{"bind_address":"0.0.0.0","host_port":25565,"container_port":25565,"protocol":"tcp"}]', 1073741824, 1000, 256, '["LATEST"]', 1);
