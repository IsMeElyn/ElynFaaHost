# Deployment status

The project supports automated single-host installation on Ubuntu/Pop!_OS 22.04/24.04 and Debian 12. The installer builds and installs panel, dashboard, and local node services, but it has not yet been exercised on a clean supported VM. The panel and node daemon have authentication, RBAC, SQLite migrations, Docker-backed runtime commands, backups, and server management.

For a local evaluation, follow [INSTALLATION.md](INSTALLATION.md). For a node, use [NODE_SETUP.md](NODE_SETUP.md). Before exposing the panel remotely, put it behind HTTPS, restrict network access, store bootstrap/node/database credentials securely, and protect the Docker socket and server/backup roots. Do not treat a successful build or smoke test as a production deployment certification.

The installer creates system users and systemd units. It does not configure public TLS, firewall rules, automated backups of panel metadata, or monitored upgrades/rollbacks. Live Docker integration checks on a clean VM remain outstanding. Apply SQLx migrations by starting the panel with the intended SQLite database; back up that database before upgrading because schema migrations are not automatically reversed by rolling back application code.
