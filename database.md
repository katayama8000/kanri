# Database schema

Kanri uses one SQLite file. Commands write events to the source of truth; queries read the projected issue state. The database file and its contents are not included in this repository.

| Table | Used for | Can be rebuilt? |
| --- | --- | --- |
| [`issue_events`](#issue_events) | Append-only history written by commands | No; this is the source of truth |
| [`issue_views`](#issue_views) | Current issues returned by list and detail queries | Yes |
| [`issue_projection_checkpoint`](#issue_projection_checkpoint) | The worker's last processed event position | Yes |

## issue_events

One row per event. `position` orders events across all issues; `version` orders the events of a single issue.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `position` | INTEGER | Auto-incrementing primary key |
| `issue_id` | TEXT | Required; issue UUID |
| `version` | INTEGER | Required, greater than zero; unique together with `issue_id` |
| `payload` | TEXT | Required; JSON event, such as `created` or `status_changed` |

## issue_views

One row per issue. A write can succeed before this table reflects it.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `issue_id` | TEXT | Primary key; matches the event stream's issue UUID |
| `issue_json` | TEXT | Required; projected ID, title, description, status, and version |
| `created_position` | INTEGER | Required; position of the issue's creation event, indexed for newest-first listings |

## issue_projection_checkpoint

A single row that the worker updates in the same transaction as the read model.

| Column | SQLite type | Constraint or purpose |
| --- | --- | --- |
| `id` | INTEGER | Primary key; constrained to `1` |
| `position` | INTEGER | Required and nonnegative; starts at `0` and tracks the last applied global event position |

See [sql/create.sql](sql/create.sql) for the schema, [architecture.md](architecture.md#sqlite-tables) for the data flow, and the [README](README.md#inspect-the-database) to inspect a local database.
