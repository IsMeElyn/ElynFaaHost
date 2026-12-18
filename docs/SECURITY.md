# Security

The foundation binds to loopback and does not access Docker. Authentication, authorization, sessions, CSRF, rate limits, node authentication, and audit logging are not implemented. Treat the application as a development preview and do not expose it to untrusted networks.

Never commit `.env` files, credentials, private keys, production databases, or customer data. The repository `.gitignore` excludes common local secrets and database artifacts.
