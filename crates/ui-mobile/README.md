# crates/ui-mobile (placeholder, not a crate)

This folder holds only this README. It is excluded from the workspace in
the root `Cargo.toml` and contains no source code, so nothing builds it.
There is no shared mobile UI crate and no bridge contract here.

The mobile pieces live elsewhere:

- The Kotlin Android app is in `mobile-ui/kotlin-android/`, and its native
  bridge is `mobile-ui/kotlin-android/bridge`, a workspace member built on
  `main`.
- The Rust Android app shell is in `android/`, also a workspace member.
- Shared logic is in the workspace crates (`crates/model`,
  `crates/engine`, `crates/formats`, `crates/store` and the rest), which
  the bridge calls.

Background: the RFC in
[docs/rfc/architecture/0001-one-repo-separate-uis.md](../../docs/rfc/architecture/0001-one-repo-separate-uis.md).
