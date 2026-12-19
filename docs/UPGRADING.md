# Upgrading

There is not yet an automated upgrade command. For a source checkout:

1. Stop the panel and node daemon before replacing binaries or source.
2. Back up the configured SQLite database, server data, and backup repository. Optional provisioned MySQL/MariaDB server databases need their own backup plan.
3. Update the source to the intended commit and inspect its release notes/migrations.
4. Run `cargo check --workspace` and `cd frontend && npm ci && npm run check && npm run build`.
5. Start the panel against the existing database. SQLx migrations apply at startup; inspect logs and `/api/v1/health` before resuming node services.
6. If startup or migration fails, stop and restore the database backup together with the previous source version. Git rollback alone does not reverse migrations or external Docker/data changes.

This manual procedure has not been exercised as an upgrade from a released version because no release channel exists yet.
