# Deployment

Production deployment is not supported yet. The panel has no user authentication/RBAC, TLS termination, or systemd unit. A node heartbeat client exists, but it does not provide lifecycle management or offline detection. Keep the panel bound to loopback unless placed behind TLS and strict network controls.
