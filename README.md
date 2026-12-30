# Kanri

Kanri is a task tracker for teams. The current prototype supports issues, projects, subtasks, and issue comments. It uses Rust, Axum, and SQLite.

[Manage issues. Help cats.](cat.md) Read the plan for free self-hosting, optional paid hosting, maintainer pay, and a public ledger for cat support.

Follow the [v0.1.0 milestone](https://github.com/katayama8000/kanri/milestone/1) or pick a [good first issue](https://github.com/katayama8000/kanri/issues?q=is%3Aissue+is%3Aopen+label%3A%22good+first+issue%22).

## License

Kanri is licensed under the [GNU Affero General Public License, version 3 only](LICENSE)
(`AGPL-3.0-only`). You can self-host every feature for free. You pay for your
own infrastructure. [Optional paid hosting](cat.md) covers running and maintaining
Kanri for you.

If you modify Kanri and let users interact with it over a network, prominently
offer those users the corresponding source code of your modified version at
no charge. See section 13 of the license.

## Standalone packages

See the [download, verification and upgrade guide](docs/release.md) for macOS,
Linux and Windows. Until the first release is published, use the quick start
below or download the `release-assets` artifact from a successful
[Standalone packages run](https://github.com/katayama8000/kanri/actions/workflows/release.yml).

## Quick start

Run this from the repository root. No Docker or external database is required.

```sh
cargo run
```

The API listens at `http://127.0.0.1:8080` by default and creates `kanri.sqlite3` in the current directory. The standard binary accepts only loopback addresses. Each database starts in open demo mode until you set its first password.

| Environment variable | Default | Purpose |
| --- | --- | --- |
| `KANRI_ADDR` | `127.0.0.1:8080` | Listen address |
| `KANRI_DB_PATH` | `kanri.sqlite3` | SQLite database path |

## Docker Compose

From the repository root, run the following with Docker and Compose installed.
The first build downloads Rust and compiles Kanri inside Docker.

```sh
docker compose up --build -d
docker compose logs kanri
```

Open <http://127.0.0.1:8080/>. A fresh database starts empty with sign-in
disabled. To try the sample projects, run `docker compose exec kanri /kanri seed-demo`.
For a different host port, run `KANRI_PORT=8081 docker compose up -d`.

The container build allows `0.0.0.0:8080` inside its network namespace so Docker
can forward requests. Compose publishes only `127.0.0.1` on the host. Other
containers on the same Docker network can reach Kanri directly. Keep this
network private and do not expose the open demo to the internet.

The named volume `kanri-data` holds `/data/kanri.sqlite3` and its SQLite sidecar
files. This is separate from any database in the checkout. The runtime image
contains the executable and a writable data directory. Run CLI commands directly
as `docker compose exec kanri /kanri COMMAND`.

```sh
docker compose restart kanri
docker compose down
# After updating the checkout, start again from the same project directory.
docker compose up --build -d
```

Keep the same Compose project name to reuse the volume. Back up the data
before upgrading. **`docker compose down -v` deletes the database volume.**

To verify startup, restart and replacement locally, run
`bash scripts/test-compose.sh` with curl and jq installed. It creates a
disposable Compose project and removes its own volume on exit.

## Local sign-in

Create a user or reuse an existing user ID. Run these commands against the same
database as the server. For the preview, set `KANRI_DB_PATH=kanri-demo.sqlite3`
before running each command.

```sh
cargo run -- create-user "Ada"
cargo run -- set-password USER_ID ada
```

Replace `USER_ID` with the printed UUID. Enter the password twice at the hidden
prompts (at least 15 characters, at most 1024 bytes). Usernames are unique,
case-sensitive and accept 1–64 ASCII letters, digits, dots, underscores or hyphens.
Running the command again replaces that user's credentials and revokes their sessions.

The first password immediately requires sign-in for all workspace APIs. Reload
the preview to sign in. Only project members can read or change project data.
Keep the host port on loopback.

API clients can POST JSON with `username` and `password` to `/session` and retain
the returned cookie for the examples below. GET `/session` returns the current
user, `null` in open demo mode, or HTTP 401 when sign-in is required. DELETE
`/session` signs out. Sessions expire after eight hours.

## Project access

When signed in, you can see your role beside each project in the sidebar.
Select a project to see **Your role** and its permissions. Open **Members**
to see teammates and your own row marked **(you)**.

| Role | Read issues and comments | Edit issues and post comments | Manage other members |
| --- | --- | --- | --- |
| Admin | Yes | Yes | Yes |
| Member | Yes | Yes | No |
| Viewer | Yes | No | No |

Signed-in project creators become Admins. Existing memberships default to Member.
Admins can add users, change roles and remove other members in the preview.
The local operator can bootstrap or recover admin access with `set-role`.

For existing projects, the local database operator must grant access explicitly.
Use the project key and the UUID from `create-user` against the server's database.

```sh
cargo run --locked -- add-member APP USER_ID
cargo run --locked -- set-role APP USER_ID admin
cargo run --locked -- remove-member APP USER_ID
```

`add-member` preserves existing roles. `set-role` grants or updates access using
`admin`, `member` or `viewer`. Changes take effect on the next request,
including for active sessions. Refresh the preview to see changes.
Project list and detail responses include `my_role` when signed in.
GET `/projects/{id}/members` lists members. Admins can PUT a JSON body such as
`{"role":"viewer"}` or DELETE at `/projects/{id}/members/{user_id}`.
Insufficient permissions within a visible project return HTTP 403.
Membership survives projection rebuilds.
Project and issue lists only include accessible records. Direct requests for
inaccessible records return HTTP 404. Subtasks and comments use the parent
issue's project. The local user directory remains workspace-wide.

When signed in, supply `project_id` on issue creation. Legacy issues without
a project stay in storage and are hidden from signed-in users. Examples below
that omit a project or session cookie assume open demo mode.

## Browser preview

The current UI is a temporary tool for testing the backend locally. For v0.1.0,
new features can ship through the API or CLI before they appear in the browser.
The preview can change or be replaced.

```sh
make demo
```

Open <http://127.0.0.1:8080/> on the same computer. The preview groups issues by
status, filters by project, opens issue details, assigns users, and creates subtasks. It uses
HTML, CSS, and plain JavaScript.

Run `make seed` to insert two sample projects, ten issues, four comments, and three local users, or
`make preview` to serve the demo database without inserting data. Running the
seed again does not duplicate the sample records or overwrite edits. These
targets use `kanri-demo.sqlite3`, separate from the normal database. Override
`DEMO_ADDR` if port 8080 is busy, for example `make demo DEMO_ADDR=127.0.0.1:8081`.

### Sign-in demo

Open <http://localhost:18764/> in Chrome while the sign-in demo is running.

| Username | Password |
| --- | --- |
| `demo` | `kanri-demo-12345` |

Use these public example credentials only with disposable local data.
`make demo` does not create this account automatically.

To recreate the demo after the temporary server stops, run these commands
from the repository root in the same terminal. Replace `USER_ID` with the
UUID printed by `create-user` and enter the example password twice when prompted.

```sh
demo_db="$(mktemp -d)/demo.sqlite3"
KANRI_DB_PATH="$demo_db" cargo run --locked -- create-user "Demo"
KANRI_DB_PATH="$demo_db" cargo run --locked -- set-password USER_ID demo
make seed DEMO_DB="$demo_db"
KANRI_DB_PATH="$demo_db" cargo run --locked -- set-role APP USER_ID admin
KANRI_DB_PATH="$demo_db" cargo run --locked -- set-role CORE USER_ID viewer
make preview DEMO_DB="$demo_db" DEMO_ADDR=127.0.0.1:18764
```

After signing in, check that the ten sample issues appear. Compare Product (Admin) with Platform (Viewer). Select **Sign out**
to return to the login form.

## Local users

```sh
cargo run -- create-user "Demo User"
```

This writes an internal UUID and a display name to the configured SQLite
database and prints the UUID. Names are not unique. Creating a record does
not grant access or create login credentials. There is no user registration
endpoint or external authentication dependency.
Use the configured demo database path when adding a user for the preview:

```sh
KANRI_DB_PATH=kanri-demo.sqlite3 cargo run -- create-user "Another Demo User"
```

## API contract

[openapi.yaml](openapi.yaml) is the handwritten OpenAPI 3.1 contract for HTTP clients.
Use it directly as Orval input. Keep operation IDs stable because they become client function names.

CI validates the document and exercises every documented operation against a temporary
SQLite workspace. To run the same check on Linux or macOS with Python 3.12 or 3.13:

```sh
cargo build --locked --bin kanri
venv=$(mktemp -d)
python3 -m venv "$venv"
"$venv/bin/pip" install -r scripts/requirements.txt
"$venv/bin/python" scripts/test-openapi.py
```

## Issue API

| Method | Path | Description |
| --- | --- | --- |
| GET | `/health` | Liveness |
| POST | `/issues` | Create an issue with a title and optional description |
| GET | `/issues?status=todo&limit=50` | List issues, newest first; filter by status if needed |
| GET | `/issues/{id}` | Get one issue |
| PATCH | `/issues/{id}` | Change its title, description, status, priority or due date using its expected version |
| GET | `/issues/{id}/activity` | Read projected changes in ascending version order |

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

### Priority and due date

Issue and subtask creation accept optional `priority` and `due_date` fields.
Priority is `low`, `medium` or `high`. A due date is a calendar date in
`YYYY-MM-DD` format with no time zone. Both fields default to `null`, including
for older issues. On PATCH, omit a field to preserve it or send `null` to clear it.

```sh
curl -sS -X PATCH http://127.0.0.1:8080/issues/ISSUE_ID \
  -H 'Content-Type: application/json' \
  -d '{"version":2,"priority":"high","due_date":"2028-02-29"}'
```

Each changed field increments the version once. Use the returned version for
the next edit. An unchanged value produces no event.

### Issue activity

```sh
curl -sS 'http://127.0.0.1:8080/issues/ISSUE_ID/activity?after_version=0&limit=50'
```

Each entry contains `version`, `action`, a readable `summary`, `actor_id` and
`occurred_at` (Unix milliseconds). Unknown historical metadata and anonymous
actors are `null`. Comments have their own endpoint. Pass the last version as
`after_version` for the next page (limit 1–100, default 50). Activity may briefly
lag behind the issue view.

### Filter and page through issues

Issue and subtask lists accept `q` for literal title substrings (up to 200
characters, ASCII case-insensitive). Use `assignee_id=USER_ID` for one user
or `assignee_id=unassigned` for issues without an assignee. Combine these
with `status` and `project_id`. Drop the cursor when changing any filter.

```sh
curl -sS 'http://127.0.0.1:8080/issues?q=search&assignee_id=unassigned&status=todo'
```


```sh
curl -i 'http://127.0.0.1:8080/issues?status=todo&limit=2'
# If the response includes X-Next-Cursor, pass it with the same status filter:
curl -i 'http://127.0.0.1:8080/issues?status=todo&limit=2&cursor=CURSOR'
```

The response body is an array. When more matches exist, the response includes `X-Next-Cursor`; otherwise the header is absent. Page size is 1 to 100 (default 50). The legacy `offset` parameter still works but cannot be combined with `cursor`.

### Load demo data

```sh
cargo run -- seed
```

This adds one synthetic issue per status to the configured database. Running it again does not duplicate or overwrite existing issues.

## Projects

Projects have a UUID and a unique key. A key begins with an ASCII letter, has 2 to 10 letters or digits, and is normalized to uppercase. Names and keys cannot be changed in this phase.

```sh
curl -sS http://127.0.0.1:8080/projects \
  -H 'Content-Type: application/json' \
  -d '{"key":"APP","name":"Application"}'

# Replace PROJECT_ID with the returned id.
curl -sS http://127.0.0.1:8080/projects/PROJECT_ID
curl -sS http://127.0.0.1:8080/issues \
  -H 'Content-Type: application/json' \
  -d '{"title":"Add search","project_id":"PROJECT_ID"}'
curl -sS 'http://127.0.0.1:8080/issues?project_id=PROJECT_ID'
curl -sS http://127.0.0.1:8080/issues/by-key/APP-1
```

`GET /projects` lists projects. Issue creation returns a key like `APP-1` when `project_id` is supplied. Only open demo mode allows omitting `project_id`. Project assignment is set at issue creation; moving issues is not supported. For edits, continue to use the issue UUID. Project and issue reads may briefly lag their committed writes.

## Issue assignees

In the preview, open an issue, select a local user, and choose **Save assignee**.
Choose **Unassigned** to clear it. Current assignee IDs appear as `assignee_id`
in issue reads when assigned.

- `GET /users?limit=50&offset=0` lists local users by display name.
- `PUT /issues/{id}/assignee` accepts `{"version":1,"user_id":"USER_ID"}`.
  Send `"user_id":null` to clear the assignee. The current issue version is
  required; stale versions return HTTP 409. Unknown users return HTTP 404.

Any local user can be assigned. Assignment does not grant project membership.

## Subtasks

Use the parent issue UUID:

```sh
curl -sS http://127.0.0.1:8080/issues/ISSUE_ID/subtasks \
  -H 'Content-Type: application/json' -d '{"title":"Add a focused test"}'
curl -sS 'http://127.0.0.1:8080/issues/ISSUE_ID/subtasks?limit=50'
```

A subtask is an issue that inherits its parent's project and receives its own
issue key if assigned. It starts in `backlog` and appears in ordinary issue
lists. Only one level is supported. Existing issues cannot be reparented.
The subtask list uses newest-first cursor pagination and can briefly lag writes.

## Issue comments

Use the issue UUID to post and list comments.

```sh
curl -sS http://127.0.0.1:8080/issues/ISSUE_ID/comments \
  -H 'Content-Type: application/json' \
  -d '{"body":"Search is ready for review."}'

curl -sS 'http://127.0.0.1:8080/issues/ISSUE_ID/comments?limit=50&offset=0'
```

A post returns HTTP 201 with the comment ID, issue ID, body, and server timestamp
(`created_at`, Unix milliseconds). Comments appear in the list after projection,
oldest first. The body must be nonblank and at most 10,000 characters.
Page size is 1 to 100 (default 50). Unknown issues return HTTP 404. Signed-in
posts include the session user's `author_id`. Clients cannot supply this field.
Older comments and open demo posts remain anonymous.

## Inspect the database

For the table schema and column descriptions, see [database.md](database.md).

After starting Kanri, run this from the repository root with the SQLite CLI:

```sh
db="${KANRI_DB_PATH:-kanri.sqlite3}"
test -f "$db" && sqlite3 "$db" < sql/inspect.sql
```

The script sets SQLite to query-only mode. The output shows the latest 20 issues, the latest 20 events, and how many events the projector has not applied yet. If the database file does not exist, start Kanri first. If no issues have been created, the progress table still shows the current position.

## Rebuild the read model

See [Event sourcing boundaries](architecture.md#event-sourcing-boundaries) for
a feature-by-feature breakdown. User accounts, project roles, credentials and
sessions are stored directly and survive a rebuild.

Stop the server, then run `cargo run -- rebuild` with the same database path. This rebuilds issue, activity, project, and comment views without modifying their event logs.

## Roadmap

See [roadmap.md](roadmap.md) for the backend phases and deferred frontend work.

## Preparing a release

Update the workspace package versions, lockfile and [release notes](docs/release.md).
Run **Standalone packages** manually to review the archives and checksums.
Pushing a matching version tag (for example `v0.1.0`) builds and tests all five
packages again and creates a draft GitHub release. Review the source archive,
notices, checksums and notes before publishing manually.

## Development

[CI](.github/workflows/ci.yml) runs formatting, Clippy, and workspace tests on pull requests and pushes to `main`. The runner uses Rust 1.90.0 with `rustfmt` and `clippy`.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked
```

See [architecture.md](architecture.md) for the diagrams and [design.md](design.md) for design decisions. Update the design notes in the same change whenever API behavior, domain rules, crate boundaries, or persistence change. Keep the README and other documentation in English; write only `design.md` in Japanese.

## Verify Issue events

Run `cargo test -p kanri-domain --test issue_replay` to check all 54,241 sequences of up to four events from 15 representative examples. This test also runs with `cargo test`.
