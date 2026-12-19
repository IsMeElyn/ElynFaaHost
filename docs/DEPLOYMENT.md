# Deployment status

The project is ready for local source-based evaluation, but automated production deployment is not supported yet. The panel and node daemon have authentication, RBAC, SQLite migrations, Docker-backed runtime commands, backups, and server management. The repository installer is currently read-only diagnostics; it does not install packages or configure host services.

For a local evaluation, follow [INSTALLATION.md](INSTALLATION.md). For a node, use [NODE_SETUP.md](NODE_SETUP.md). Before exposing the panel remotely, put it behind HTTPS, restrict network access, store bootstrap/node/database credentials securely, and protect the Docker socket and server/backup roots. Do not treat a successful build or smoke test as a production deployment certification.

System users, systemd units, firewall rules, automated backups of panel metadata, monitored upgrades/rollbacks, and live Docker integration checks still need a deployment milestone. Apply the repository's SQLx migrations by starting the panel with the intended SQLite database; back up that database before upgrading because schema migrations are not automatically reversed by rolling back application code.
