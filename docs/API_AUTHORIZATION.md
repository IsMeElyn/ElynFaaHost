# API authorization

User authentication and granular server authorization are not implemented. The health endpoint is unauthenticated; node administration routes use the bootstrap secret, and heartbeat routes use per-node credentials. Before adding customer resources, verify identity, ownership, and server state on every API, WebSocket, and daemon path.
