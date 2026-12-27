# crates/core (placeholder, not a crate)

This folder holds only this README. It is excluded from the workspace in
the root `Cargo.toml` and contains no source code, so nothing builds it.

The shared core it once sketched lives in the workspace crates instead:
`crates/model`, `crates/engine`, `crates/formats`, `crates/store`,
`crates/text`, `crates/onenote`, `crates/import`, `crates/search` and
`crates/ink`, with the desktop window in `crates/ui-egui`. The layer rule
in `AGENTS.md` keeps those crates free of UI dependencies, and
`cargo xtask layers` enforces it.

Background: the RFC in
[docs/rfc/architecture/0001-one-repo-separate-uis.md](../../docs/rfc/architecture/0001-one-repo-separate-uis.md).
