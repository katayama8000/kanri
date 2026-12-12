# Kanri

Kanri is a task tracker for teams. The current prototype supports creating, editing, listing, and viewing issues. It uses Rust, Axum, and SQLite.

## Quick start

Run this from the repository root. No Docker or external database is required.

```sh
cargo run
```

The API listens at `http://127.0.0.1:8080` by default and creates `kanri.sqlite3` in the current directory. The prototype has no authentication and only binds to loopback addresses.

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `KANRI_ADDR` | `127.0.0.1:8080` | Listen address |
| `KANRI_DB_PATH` | `kanri.sqlite3` | SQLite database path |

## Issue API

| Method | Path | Description |
| --- | --- | --- |
| GET | `/health` | Liveness |
| POST | `/issues` | Create an issue with a title and optional description |
| GET | `/issues?limit=50&offset=0` | List issues, newest first |
| GET | `/issues/{id}` | Get one issue |
| PATCH | `/issues/{id}` | Change its title, description, or status using its expected version |

```sh
curl -sS http://127.0.0.1:8080/issues \
  -H 'Content-Type: application/json' \
  -d '{"title":"Add issue search","description":"Start with title matching."}'

# Replace ISSUE_ID with the id returned above.
curl -sS http://127.0.0.1:8080/issues/ISSUE_ID

curl -sS -X PATCH http://127.0.0.1:8080/issues/ISSUE_ID \
  -H 'Content-Type: application/json' \
  -d '{"version":1,"status":"in_progress"}'
```

Writes return the committed event stream version. A stale edit returns HTTP 409. A read immediately after a write may return an older version or HTTP 404 for a newly created issue. Poll until the read model reaches the returned version when you need to observe the change. The fixed workflow has five statuses: `backlog`, `todo`, `in_progress`, `done`, and `canceled`. New issues start in `backlog`. Older `open` and `closed` values are still accepted and are returned as `todo` and `done`.

## Rebuild the read model

Stop the server, then run `cargo run -- rebuild` with the same database path. This replays the event log without modifying it.

## Roadmap

See [roadmap.md](roadmap.md) for the backend phases and deferred frontend work.

## Development

```sh
cargo test --workspace
```

See [architecture.md](architecture.md) for the diagrams and [design.md](design.md) for design decisions. Update the design notes in the same change whenever API behavior, domain rules, crate boundaries, or persistence change. Keep the README and other documentation in English; write only `design.md` in Japanese.
