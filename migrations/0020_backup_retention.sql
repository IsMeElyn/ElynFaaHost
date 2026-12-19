ALTER TABLE backup_schedules
ADD COLUMN retention_count INTEGER NOT NULL DEFAULT 10 CHECK (retention_count BETWEEN 1 AND 100);
