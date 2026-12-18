# Networking

The panel exposes local HTTP health and node-management routes. The daemon sends outbound heartbeats; TLS termination, node command transport, game traffic, SFTP, trusted-proxy handling, and firewall configuration are not implemented. HTTP/HTTPS tunnels do not provide arbitrary game TCP/UDP connectivity; future deployment guidance must treat those paths separately.
