# Backup and restore

The server Files view supports persistent, manual server data snapshots. Create a backup to write a TAR archive under `.elyn_backups/` in that server's node data directory. Open that directory to list snapshots, restore one to the server data root, download it, or delete it. Backup files are excluded from subsequent snapshots.

The current implementation inherits the node file archive limits: 1 MiB total archive size and 500 entries. It does not snapshot Docker image/configuration, panel SQLite state, or data outside the server directory. Backups live on the same node and disk as the server, so they do not protect against node or disk loss. Keep separate off-node copies for disaster recovery.

Restore writes files from the selected snapshot into the chosen destination and can replace files with matching names. Review the destination and keep a separate copy of current data before restoring if it matters.
