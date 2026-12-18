# ADR 0003: Node daemon and runtime boundary

- **Status:** Accepted
- **Context:** The panel must not directly control Docker and each node should run one daemon that manages multiple workloads.
- **Decision:** Put node-local operations behind a separate daemon and a runtime abstraction, with Docker as the first adapter.
- **Alternatives considered:** Panel directly accesses Docker; one daemon per game server.
- **Consequences:** Requires an authenticated panel-to-node protocol and secure daemon design before runtime implementation. An initial per-node bearer-token heartbeat slice exists; runtime and lifecycle operations do not.
