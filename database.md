# Database schema

Kanri uses one SQLite file. See [Event sourcing boundaries](architecture.md#event-sourcing-boundaries) for the features that use event logs and those that store current state directly. The database file and its contents are not included in this repository.

| Table | Used for | Can be rebuilt? |
| --- | --- | --- |
| [`users`](#users) | Local user identities for issue assignees, authors and project members | No; this is the source of truth |
| `project_members` | Project ID and user ID form the primary key. Each pair has an admin, member or viewer role. | No. Managed by project admins and the local operator. |
| `password_credentials` | One unique username and salted Argon2id hash per local user ID | No |
| `sessions` | SHA-256 token digest, user ID and absolute expiry in Unix seconds | No. Sign in again to replace a session. |
| [`issue_events`](#issue_events) | Append-only history written by commands | No; this is the source of truth |
| [`issue_activity`](#issue_activity) | One readable change per issue version | Yes |
| [`issue_views`](#issue_views) | Current issues returned by list and detail queries | Yes |
| [`issue_projection_checkpoint`](#issue_projection_checkpoint) | The worker's last processed issue-event position | Yes |
| [`project_events`](#project_events) | Project creation events | No; this is the source of truth |
| [`project_views`](#project_views) | Current projects returned by queries | Yes |
| [`comment_events`](#comment_events) | Comment posting events, separate from issue versions | No; this is the source of truth |
| [`comment_views`](#comment_views) | Issue comments returned by queries | Yes |

## users

This table is written directly. Rebuilding the issue, project, and comment
projections does not change users.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `id` | TEXT | Required primary key; internal UUID |
| `display_name` | TEXT | Required; 1 to 100 characters, not unique |

## issue_events

One row per event. `position` orders events across all issues; `version` orders the events of a single issue.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `position` | INTEGER | Auto-incrementing primary key |
| `issue_id` | TEXT | Required; issue UUID |
| `version` | INTEGER | Required, greater than zero; unique together with `issue_id` |
| `payload` | TEXT | Required; JSON event, such as `created`, `status_changed`, or `assignee_changed` |
| `actor_id` | TEXT | Signed-in actor ID, nullable for anonymous or legacy events |
| `occurred_at` | INTEGER | Server time in Unix milliseconds, nullable for legacy events |

## issue_activity

The primary key `position` tracks the source event. The unique pair
`(issue_id, version)` supports ordered reads. `activity_json` stores the
summary, action, version, actor ID and time. The highest projected position
is the activity checkpoint. Backfill runs on startup for existing databases.

## issue_views

One row per issue. A write can succeed before this table reflects it.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `issue_id` | TEXT | Primary key; matches the event stream's issue UUID |
| `issue_json` | TEXT | Required; projected ID, title, description, status, priority, due date, assignee and version |
| `created_position` | INTEGER | Required; position of the issue's creation event, indexed for newest-first listings |

A subtask's `parent_id` is included in its created event and projected JSON.
An index on the projected parent ID and creation position supports parent lists.

An `assignee_changed` event stores an existing local user ID or `null` to clear
it. The user is checked before the event is appended. The derived issue JSON
includes `assignee_id` only when assigned.

## issue_projection_checkpoint

A single row that the worker updates in the same transaction as the read model.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `id` | INTEGER | Primary key; constrained to `1` |
| `position` | INTEGER | Required and nonnegative; starts at `0` and tracks the last applied global event position |

## project_events

One creation event per project in this phase.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `position` | INTEGER | Auto-incrementing primary key |
| `project_id` | TEXT | Required, unique UUID |
| `project_key` | TEXT | Required, unique uppercase key prefix |
| `payload` | TEXT | Required; JSON creation event |

## project_views

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `project_id` | TEXT | Primary key; matches the project event |
| `created_position` | INTEGER | Required, unique; highest projected position is the worker's progress marker |
| `project_json` | TEXT | Required; projected ID, name, and key |

A project-scoped issue keeps its project ID, number, and display key in its original `created` event. A unique index protects the pair of project ID and issue number; a second index supports key lookup in the read model. Unassigned events do not participate in these indexes.

## comment_events

One posting event per comment. The issue reference is checked against the issue
creation event in the same write transaction.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `position` | INTEGER | Auto-incrementing primary key |
| `comment_id` | TEXT | Required, unique comment UUID |
| `issue_id` | TEXT | Required; parent issue UUID |
| `payload` | TEXT | Required; `comment_posted` JSON with body, creation time and optional author ID |

## comment_views

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `comment_id` | TEXT | Primary key; matches the posting event |
| `issue_id` | TEXT | Required; index prefix for issue-specific lists |
| `body` | TEXT | Required; original comment body |
| `created_at` | INTEGER | Required; server time in Unix milliseconds, ascending |
| `author_id` | TEXT | Signed-in user UUID. NULL for anonymous and historical comments. |
| `posted_position` | INTEGER | Required, unique; breaks timestamp ties and tracks projection progress |

See [sql/create.sql](sql/create.sql) for the schema, [architecture.md](architecture.md#sqlite-tables) for the data flow, and the [README](README.md#inspect-the-database) to inspect a local database.
