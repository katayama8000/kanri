CREATE TABLE IF NOT EXISTS issue_events (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    issue_id TEXT NOT NULL,
    version INTEGER NOT NULL CHECK(version > 0),
    payload TEXT NOT NULL,
    actor_id TEXT,
    occurred_at INTEGER,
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

-- This phase has one event per project: creation.
CREATE TABLE IF NOT EXISTS project_events (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    project_id TEXT NOT NULL UNIQUE,
    project_key TEXT NOT NULL UNIQUE,
    payload TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS project_views (
    project_id TEXT PRIMARY KEY,
    created_position INTEGER NOT NULL UNIQUE,
    project_json TEXT NOT NULL
);

-- Older issue creation events have no assignment and are not indexed here.
CREATE UNIQUE INDEX IF NOT EXISTS issue_events_project_number
ON issue_events(json_extract(payload, '$.assignment.project_id'),
                json_extract(payload, '$.assignment.number'))
WHERE version = 1 AND json_type(payload, '$.assignment') = 'object';

CREATE UNIQUE INDEX IF NOT EXISTS issue_views_project_key
ON issue_views(json_extract(issue_json, '$.key'))
WHERE json_extract(issue_json, '$.key') IS NOT NULL;

-- Comments are independent of the issue stream; only posting is supported for now.
CREATE TABLE IF NOT EXISTS comment_events (
    position INTEGER PRIMARY KEY AUTOINCREMENT,
    comment_id TEXT NOT NULL UNIQUE,
    issue_id TEXT NOT NULL,
    payload TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS comment_views (
    comment_id TEXT PRIMARY KEY,
    issue_id TEXT NOT NULL,
    body TEXT NOT NULL,
    author_id TEXT,
    created_at INTEGER NOT NULL,
    posted_position INTEGER NOT NULL UNIQUE
);

CREATE INDEX IF NOT EXISTS comment_views_issue_order
ON comment_views(issue_id, created_at, posted_position);

CREATE INDEX IF NOT EXISTS issue_views_parent_position
ON issue_views(json_extract(issue_json, '$.parent_id'), created_position DESC);

CREATE TABLE IF NOT EXISTS users (
    id TEXT NOT NULL PRIMARY KEY,
    display_name TEXT NOT NULL CHECK(length(trim(display_name)) BETWEEN 1 AND 100)
);

CREATE TABLE IF NOT EXISTS password_credentials (
    user_id TEXT PRIMARY KEY NOT NULL REFERENCES users(id),
    username TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS sessions (
    token_hash BLOB PRIMARY KEY NOT NULL,
    user_id TEXT NOT NULL REFERENCES users(id),
    expires_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS sessions_expiry ON sessions(expires_at);
CREATE INDEX IF NOT EXISTS sessions_user ON sessions(user_id);

CREATE TABLE IF NOT EXISTS project_members (
    project_id TEXT NOT NULL REFERENCES project_events(project_id),
    user_id TEXT NOT NULL REFERENCES users(id),
    role TEXT NOT NULL DEFAULT 'member' CHECK(role IN ('admin','member','viewer')),
    PRIMARY KEY (project_id, user_id)
);
CREATE INDEX IF NOT EXISTS project_members_user ON project_members(user_id, project_id);

CREATE TABLE IF NOT EXISTS issue_activity (
    position INTEGER PRIMARY KEY,
    issue_id TEXT NOT NULL,
    version INTEGER NOT NULL,
    activity_json TEXT NOT NULL,
    UNIQUE(issue_id, version)
);
