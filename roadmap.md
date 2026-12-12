# Kanri roadmap

Build and verify the backend first. Keep each phase small enough to exercise over HTTP against a local SQLite database. Start the frontend after the core API is usable without it.

| Phase | Goal | Status |
| --- | --- | --- |
| 0 | Issue API and event-sourced storage | Complete |
| 1 | List and filter issues reliably | Complete |
| 2 | Organize issues into projects | Complete |
| 3 | Support small-team collaboration | Next |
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

- [ ] Add authentication and project access checks before making the API available beyond localhost.
- [ ] Add issue assignees and an activity timeline. Expose meaningful activity, not raw storage events.
- [ ] Add issue comments: authenticated project members can post and list comments on an issue. Store the author, body, and timestamp; list in chronological order. Defer editing, deletion, and mentions.
- [ ] Add titles-only search and assignee filtering when there is enough data to test them usefully.

Done when two users can collaborate on a shared issue and a user without project access cannot read or change it.

## Phase 4: Frontend

- [ ] Start with an issue list, a detail panel, and fast keyboard navigation. Support creating an issue and changing its status without leaving the list.
- [ ] Make pending changes and stale-write conflicts visible instead of assuming every read reflects the last write.

Done when the basic triage workflow can be completed from the keyboard. Charts, automation, and custom workflows are out of scope for the first frontend.

## Working rules

- Keep Rust, Axum, SQLite, CQRS, and event sourcing unless a concrete requirement calls for a change.
- At each phase, test write, read, and replay where relevant. Update [design.md](design.md) in the same change as design decisions, and update this roadmap as phases land.
