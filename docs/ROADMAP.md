# Roadmap

1. **Foundation:** configuration validation, migrations, health integration, verified frontend shell, and installer diagnostics.
2. **Runtime:** node heartbeat/registration, a hardened Docker adapter, container creation, resource limits, and authenticated create/start/stop/kill dispatch are implemented. Live Engine verification remains an environment-dependent check.
3. **Server management:** server records, listing/detail, startup configuration, and start/stop/restart/kill are implemented in part; live console and broader account-level authorization remain.
4. **Files and monitoring:** isolated file operations, metrics, and event streaming.
5. **Security:** authentication, permissions, node credentials, audit trail.
6. **Advanced operations:** streaming backup/restore, recurring schedules and retention, per-node port allocation tracking, and image-based server templates are implemented. Per-server database management and scoped API tokens remain before Phase 7. Subscriptions and SFTP remain in the broader product backlog.
7. **Production:** installer/deployment workflows, recovery, integration tests, performance and security review.

This roadmap records the master plan. Phases 1–6 have implementations; Phase 7 production readiness is active. See `PROJECT_STATUS.md` and `INSTALLATION.md` for working install/use verification and the remaining deployment work.
