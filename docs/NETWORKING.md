# Networking and port allocations

Each server's host port mappings are reserved per node in the panel database. Server creation and offline reconfiguration reject host-port conflicts, including wildcard binds that overlap a specific address. TCP and UDP reservations are independent. The Nodes view shows the current allocations and their server owners.

Docker publishes the requested mappings on the node. Operators still need to expose the chosen addresses and ports through host firewalls and upstream routers. The panel's HTTP/HTTPS endpoint does not carry arbitrary game TCP/UDP traffic. TLS termination, SFTP, trusted-proxy handling, and firewall configuration remain deployment responsibilities.
