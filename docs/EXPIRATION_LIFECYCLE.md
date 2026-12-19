# Expiration lifecycle

# Server lifecycle

Administrators can suspend a server, schedule its deletion, restore it during the grace period, or force-delete it from the server detail panel.

- **Suspend** stops a running container and blocks customer operations while retaining its files and backups. Admins can restore it.
- **Delete** suspends the server and schedules deletion five days later. An admin can restore it any time before deletion begins. The scheduler waits for the server's node to reconnect before starting deletion.
- **Force delete now** requires the node to be online and an exact server-name confirmation. It immediately removes the container, server files, backups, managed MySQL user/database, and panel records. This action cannot be restored.

The panel exposes these admin-only endpoints: `POST /api/v1/servers/{id}/suspend`, `/restore`, `/delete`, and `/force-delete`. Suspended servers cannot be started, edited, or otherwise operated by customer accounts. Managed MySQL databases are dropped when permanent deletion completes; keep `ELYNS_SERVER_DATABASE_URL` configured while such a deletion is pending.
