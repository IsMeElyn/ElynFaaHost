# Database

The panel opens a SQLx SQLite pool, runs embedded SQLx migrations at startup, and checks connectivity with `SELECT 1`. Migration `0001_nodes.sql` creates node metadata, a credential digest, state, and heartbeat timestamps. Raw node tokens are never stored. Keep business logic portable to PostgreSQL; avoid SQLite-only behavior in domain rules.
