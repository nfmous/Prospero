CREATE TABLE IF NOT EXISTS modifier_reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    report_id TEXT NOT NULL UNIQUE,
    received_at TEXT NOT NULL DEFAULT (datetime('now')),
    app_version TEXT NOT NULL,
    game TEXT NOT NULL CHECK (game IN ('poe1', 'poe2')),
    item_name TEXT NOT NULL,
    item_base TEXT NOT NULL,
    modifier_group TEXT NOT NULL,
    modifier_text TEXT NOT NULL,
    selected_count INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS modifier_reports_received_at ON modifier_reports (received_at);
