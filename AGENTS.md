# Repository guidance

- Keep each Rust crate's `lib.rs` minimal: use it for module declarations, public re-exports, and crate-level configuration.
- Put implementation and tests in named modules. Keep feature modules such as `issue.rs`, `project.rs`, and `comment.rs` aligned across domain, command, and query where practical.
