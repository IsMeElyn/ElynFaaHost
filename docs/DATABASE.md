# Database

The panel opens a SQLx SQLite pool and checks connectivity with `SELECT 1`. There are no application tables or migrations yet. Keep business logic portable to PostgreSQL; add schema changes through SQLx migrations when persistent domain data is introduced.
