# ADR 0002: SQLite for initial deployments

- **Status:** Accepted
- **Context:** Initial deployments should run simply without a separate database service.
- **Decision:** Use SQLx with SQLite initially and preserve a path to PostgreSQL.
- **Alternatives considered:** PostgreSQL-only (adds an initial service requirement); handwritten SQL drivers (less consistent migration/runtime support).
- **Consequences:** Schema portability must be maintained. The current code only opens a pool; migrations and schema are still outstanding.
