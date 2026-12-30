# Architecture

Kanri is an issue tracker built with Rust, Axum, and SQLite. Kanri uses CQRS to separate commands from queries. Each feature stores its data in the same SQLite file.

## Event sourcing boundaries

For event-sourced features, the event log is the source of truth. The projection
worker builds the read models listed below. For directly stored features, the
current rows are the source of truth.

| Feature | Write model | Source of truth | Rebuilt by `cargo run -- rebuild` |
| --- | --- | --- | --- |
| Issues and subtasks, including status, priority, due date and assignee | Event sourcing | `issue_events` | `issue_views`, `issue_activity`, `issue_projection_checkpoint` |
| Project creation | Event sourcing | `project_events` | `project_views` |
| Comment posting and author ID | Event sourcing | `comment_events` | `comment_views` |
| User IDs and display names | Direct writes | `users` | Nothing |
| Project membership and roles | Direct writes | `project_members` | Nothing |
| Local sign-in credentials | Direct writes | `password_credentials` | Nothing |
| Session creation, expiry and revocation | Direct writes | `sessions` | Nothing |

**Project creation uses both models.** When a signed-in user creates a project,
one transaction appends the creation event and inserts the creator’s Admin
membership. Replaying the event restores the project details. Access checks
use the current membership row, so replay cannot undo a later role change.

**Issue history covers issue changes only.** Assigning an issue records a user
ID in the issue stream. The display name comes from `users`, and the assignment
grants no access. Comments have their own stream and do not increment the issue
version. Search and filters read `issue_views`.

A rebuild preserves the three event logs and all four directly written tables.
Back up the whole SQLite database to retain both kinds of data.

## Crate dependencies

Arrows point from a crate to its dependency. The root binary calls `main`, which wires the HTTP router, handlers, and SQLite adapter together.

```mermaid
flowchart TD
    Main["main · composition root"]
    API["api · Axum routes"]
    Command["command · writes"]
    Query["query · reads"]
    Infra["infrastructure · SQLite"]
    Domain["domain · Issue, events, and ports"]

    Main --> API
    Main --> Command
    Main --> Query
    Main --> Infra
    Main --> Domain
    API --> Command
    API --> Query
    API --> Domain
    Command --> Domain
    Query --> Domain
    Infra --> Domain
```

Within `domain`, `command`, and `query`, look in `issue.rs`, `project.rs`, or
`comment.rs` for the corresponding feature. Each crate root declares its modules;
the domain also exposes the shared `Error` type.

The domain defines its repository and reader interfaces next to the corresponding
model. Command and query handlers use those interfaces, not the SQLite adapter.

## Issue writes, projection and reads

```mermaid
sequenceDiagram
    participant C as Client
    participant A as Axum API
    participant W as Command handler
    participant E as SQLite event log
    participant P as Projection worker
    participant V as SQLite read model
    participant Q as Query handler

    C->>A: POST /issues or PATCH /issues/{id}
    A->>W: Create or edit issue
    opt Edit an existing issue
        W->>E: Load events and replay issue state
    end
    W->>E: Check expected version and append in one transaction
    alt Version conflict
        W-->>A: Conflict
        A-->>C: 409 Conflict
    else Write accepted
        E-->>W: Committed version
        W-->>A: Issue ID and version
        A-->>C: 201 Created or 200 OK
    end

    Note over E,V: After a commit, independently of the HTTP response
    P->>E: Read the next batch after the checkpoint
    P->>E: Replay affected issue streams up to the batch boundary
    P->>V: Update issue views and checkpoint atomically

    C->>A: GET /issues or GET /issues/{id}
    A->>Q: List or get issue
    Q->>V: Read projected state only
    V-->>Q: Current projection
    Q-->>A: Issue data
    A-->>C: Response
```

A commit wakes the projection worker, and a periodic check picks up work if a wake-up is missed. A successful write does not wait for projection, so a subsequent read can briefly return an older version or 404 for a newly created issue.

## SQLite tables

The issue, project, and comment tables live in one file. The links below show how the projector uses the data, not SQL foreign keys.

```mermaid
flowchart LR
    Events["issue_events<br/>position · issue_id · version · payload · actor_id · occurred_at"] --> Projector["Replay changed issues"]
    Projector --> Views["issue_views<br/>issue_id · created_position · issue_json"]
    Events --> Activity["Project readable changes"]
    Activity --> History["issue_activity"]
    Projector --> Checkpoint["issue_projection_checkpoint<br/>id · position"]
```

Project creation is stored in `project_events` and projected into `project_views`. When an issue is created in a project, the write transaction allocates its number and stores its key in the issue creation event.

Comments have an independent event stream per comment, with one `comment_posted`
event in this phase. Posting checks the issue exists and inserts the event in one
SQLite transaction without changing the issue version.

```mermaid
flowchart LR
    Post["Post comment"] --> Tx["Check issue exists and append comment event"]
    IssueEvents["issue_events"] --> Tx
    Tx --> CommentEvents["comment_events"]
    CommentEvents --> CommentProjector["Project posted comments"]
    CommentProjector --> CommentViews["comment_views"]
    CommentViews --> List["List comments for an issue"]
```

See [database.md](database.md) for the table and column reference. For a local preview, see the [README](README.md#inspect-the-database).

Subtasks use the existing issue event log and views. The child creation event
stores the parent ID. Creation validates the parent and allocates a key within
the same write transaction, without appending an event to the parent.

## Recover and rebuild

```mermaid
flowchart TD
    Start["Open the SQLite database"] --> Mode{"Rebuild requested?"}
    Mode -- "No" --> CatchUp["Replay unprocessed events from the saved checkpoint"]
    CatchUp --> Serve["Start HTTP and the background worker"]
    Mode -- "Yes, with HTTP stopped" --> Reset["Clear issue, activity, project and comment views and reset the issue checkpoint"]
    Reset --> Replay["Replay all event logs from the beginning"]
    Replay --> Stop["Exit after rebuilding the read model"]
    Log[("issue_events · project_events · comment_events")] -.-> CatchUp
    Log -.-> Replay
```

- `issue_events` is append-only in the application. Each issue has a monotonically increasing version.
- `issue_views`, `issue_activity` and `issue_projection_checkpoint` are derived. A rebuild replaces them without changing the event log.

See [README.md](README.md) for commands and [design.md](design.md) for design decisions.
