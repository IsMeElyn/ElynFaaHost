# ADR 0007: Local Docker runtime adapter

- **Status:** Accepted for the Phase 2 runtime slice
- **Context:** The panel must not hold Docker Engine access, and workload settings should not be passed to a local `docker` CLI process where arguments and environment can leak secrets.
- **Decision:** Implement a runtime trait in the node daemon and a Bollard adapter connected only to a local Unix socket. Apply non-root execution, dropped capabilities, no-new-privileges, read-only root filesystem, per-server data/network boundaries, explicit port bindings, and bounded memory/CPU/PID resources.
- **Alternatives considered:** Panel access to Docker; shelling out to the Docker CLI; exposing a remote Docker TCP socket.
- **Consequences:** The daemon requires carefully restricted access to the Engine socket, which carries broad host privileges. Panel command delivery and persistent server lifecycle are separate work. Configuration tests do not replace live Engine compatibility tests; no Docker Engine was available in the current development environment.
