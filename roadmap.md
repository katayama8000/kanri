# Kanri roadmap

Build and verify the backend first. Keep each phase small enough to exercise over HTTP against a local SQLite database. Start the frontend after the core API is usable without it.

| Phase | Goal | Status |
| --- | --- | --- |
| 0 | Issue API and event-sourced storage | Complete |
| 1 | List and filter issues reliably | Complete |
| 2 | Organize issues into projects | Complete |
| 3 | Support small-team collaboration | In progress |
| 4 | Build the first frontend | Deferred |

## Phase 0: Issue API and storage

- [x] Create, edit, list, and view issues.
- [x] Append events on the command side and project them into a separate read table.
- [x] Reject stale writes and rebuild the read model from the event log.

## Phase 1: Issue triage API

- [x] Define the five built-in issue statuses and preserve replay of existing issues.
- [x] Filter the issue list by status and add stable cursor pagination. Keep the default order newest first.
- [x] Add synthetic demo data covering all current statuses.
- [x] Test the complete flow: create an issue, wait for the committed version to appear, change its status, and confirm it appears in the matching list.

Done when the flow can be reproduced from the terminal and new issues inserted between pages do not cause duplicates.

## Phase 2: Projects

- [x] Add project creation, listing, and retrieval. Let an issue belong to a project.
- [x] Add project-scoped issue lists and readable, project-scoped issue keys. Keep UUIDs as internal IDs.
- [x] Decide how pre-project issues are represented before changing the existing event schema. Defer moving issues between projects.

Done when two projects can each create and list their own issues, concurrent creates cannot reuse a key, and replay preserves project membership and issue keys.

## Phase 3: Collaboration

- [x] Add issue comments first. On localhost, post and list comments on an issue. Store the body and timestamp, and list comments in chronological order. Defer verified authorship, editing, deletion, and mentions.
- [x] Add one level of subtasks, including creation from the local preview.
- [x] Store local user IDs and display names in SQLite without a cloud identity dependency.
- [x] Set or clear the issue assignee from the local preview.
- [x] Add local password sign-in, session expiry and logout. Track [federated sign-in](https://github.com/katayama8000/kanri/issues/3) separately.
- [x] Limit project data to members when signed in. Record the signed-in author on new comments. Publish only on host loopback.
- [x] Run Kanri locally with Docker Compose and persist SQLite data across container replacements.
- [x] Add optional issue priorities and due dates.
- [x] Expose readable issue activity through the API.
- [x] Search titles and filter by assignee before pagination.

Done when two users can collaborate on a shared issue and a user without project access cannot read or change it.

## Phase 4: Frontend

`make demo` runs a temporary UI for local API checks. Keep it usable for testing.
The v0.1.0 release criteria are verified through HTTP or the CLI. Defer new screens,
visual polish, and the Kanban board until frontend work resumes.

- [ ] Start with an issue list, a detail panel, and fast keyboard navigation. Support creating an issue and changing its status without leaving the list.
- [ ] Make pending changes and stale-write conflicts visible instead of assuming every read reflects the last write.

Done when the basic triage workflow can be completed from the keyboard. Charts, automation, and custom workflows are out of scope for the first frontend.

## Working rules

- Keep Rust, Axum, SQLite, CQRS, and event sourcing unless a concrete requirement calls for a change.
- At each phase, test write, read, and replay where relevant. Update [design.md](design.md) in the same change as design decisions, and update this roadmap as phases land.
