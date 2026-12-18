# Docker runtime

# Docker runtime

The node daemon now contains a Bollard runtime adapter that uses the local Docker Engine Unix socket. It supports container create/start/stop/kill/remove/inspect behind a runtime trait. The panel never opens the Docker socket. The daemon exposes `--check-runtime` to ping the configured engine.

Container creation currently applies a non-root UID/GID, drops Linux capabilities, enables `no-new-privileges`, uses a read-only root filesystem and a restricted temporary filesystem, and sets memory, CPU, and PID limits. Each container receives a server-specific data directory and bridge network. Port bindings are explicit. The adapter rejects unsafe resource and startup configuration.

Configuration: `ELYNS_DOCKER_SOCKET` (default `/var/run/docker.sock`), `ELYNS_SERVER_ROOT` (default `/var/lib/elynfaahost/servers`), and `ELYNS_CONTAINER_UID_GID` (default `1000:1000`; root is rejected). The daemon service account needs access to the socket and data root. Docker socket access is effectively host-root access; restrict daemon access to trusted operators and never expose the socket over TCP.

The adapter's unit tests validate isolation settings, resource limits, input rejection, and symlink escape prevention. This environment has no Docker Engine, so live Engine compatibility and a create-to-remove integration round trip remain unverified. Panel command delivery, server lifecycle APIs, image policy, network cleanup, and persistent server management are not implemented. Do not treat this as production-ready.
