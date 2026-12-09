-- Issue #171: the activity list orders events by (created_at, id) descending. Without this index it
-- reads the whole table and sorts it in a temporary B-tree.
CREATE INDEX IF NOT EXISTS idx_events_created_at_id ON events(created_at, id);
