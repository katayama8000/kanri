# Repository guidance

- Keep each Rust crate's `lib.rs` minimal: use it for module declarations, public re-exports, and crate-level configuration.
- Put implementation and tests in named modules. Keep feature modules such as `issue.rs`, `project.rs`, and `comment.rs` aligned across domain, command, and query where practical.
- Use English by default for replies, code comments, documentation, commits, issues and pull requests unless another language is explicitly requested. Preserve the existing Japanese convention for `design.md`.
- Maintain the handwritten API contract in `openapi.yaml`. Update it and `scripts/test-openapi.py` in the same PR as HTTP API changes. Preserve operation IDs for generated clients.
- Include the root `LICENSE` in every release archive and image. Provide corresponding source for the exact build and preserve applicable third-party notices.
