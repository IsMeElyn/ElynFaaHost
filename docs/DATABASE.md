# Database

The panel opens a SQLx SQLite pool, runs embedded SQLx migrations at startup, and checks connectivity with `SELECT 1`. Migration `0001_nodes.sql` creates node metadata, a credential digest, state, and heartbeat timestamps. Raw node tokens are never stored. Keep business logic portable to PostgreSQL; avoid SQLite-only behavior in domain rules.

## Per-server MySQL/MariaDB databases

Set `ELYNS_SERVER_DATABASE_URL` on the panel to enable per-server database provisioning. The URL must point to a dedicated MySQL or MariaDB instance, and its account needs permission to create/drop databases and users and grant database access. Leave it unset to disable provisioning; the panel still starts normally. Restrict database network access with firewall rules to the hosts that need it.

An authorized operator can create up to five databases for a server. The panel generates a unique database and account, grants access only to that database, and returns the random password once in the create response. Passwords are not persisted. Save the password when it is shown; the panel cannot recover it. Dropping a database permanently removes its data and account. Server metadata uses `ON DELETE RESTRICT`, so provisioned databases must be dropped before deleting their server.
