# Backup and restore

The server Files view supports persistent, manual server data snapshots. Create a backup to write a TAR archive in the node's backup root, under a directory named for the server ID. Open `.elyn_backups/` in the Files view to list snapshots, restore one to the server data root, or delete it. Backups no longer pass through the 1 MiB file transfer path.

The daemon uses streaming TAR creation and restore with limits of 100 GiB and 100,000 entries. The default backup root is `/var/lib/elynfaahost/backups`; set `ELYNS_BACKUP_ROOT` to a mounted backup volume to choose another location. This allows storage on a separate disk or mounted off-node storage. The default remains on the same node and disk as server data, so it does not protect against node loss. Configure an off-node mount and keep independent copies for disaster recovery.

Backups cover regular files and directories under the server data directory. Symlinks and special files are rejected. Docker image/configuration, panel SQLite state, and data outside the server directory are not included. Restore writes files from the selected snapshot into the server root and can replace regular files with matching names; it rejects symlink and directory collisions. Keep a separate current-data copy before restoring if the data matters.

## Scheduled backups

Each server can have one recurring schedule, with an interval from 1 to 720 hours and retention from 1 to 100 snapshots. The panel stores schedules in SQLite and checks for due work every 30 seconds. A due backup waits until the node is online and the server is offline; a queued run is not duplicated while its node command is pending. When a backup succeeds, the node keeps the newest configured number of snapshots and deletes older ones. Manual backups also apply the configured retention. Updating or removing a schedule does not immediately prune existing snapshots. Completion or failure is shown in the server view. Deleting a schedule does not delete existing snapshots.
