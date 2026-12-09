-- Die Aktivitätsliste sortiert Ereignisse nach (created_at, id) absteigend. Ohne diesen Index
-- liest sie die ganze Tabelle und sortiert in einem temporären B-Baum (#171).
CREATE INDEX IF NOT EXISTS idx_events_created_at_id ON events(created_at, id);
