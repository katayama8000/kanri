CREATE TABLE IF NOT EXISTS issue_events (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(version > 0),
    payload TEXT NOT NULL,
    UNIQUE(issue_id, version)
);

CREATE TABLE IF NOT EXISTS issue_views (
    issue_id TEXT PRIMARY KEY,
    issue_json TEXT NOT NULL,
    created_position INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS issue_views_created ON issue_views(created_position DESC);

CREATE TABLE IF NOT EXISTS issue_projection_checkpoint (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    position INTEGER NOT NULL CHECK (position >= 0)
);

INSERT OR IGNORE INTO issue_projection_checkpoint(id, position) VALUES (1, 0);
