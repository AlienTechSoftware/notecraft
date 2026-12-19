# POC: one repo, separate UIs on a shared core

Branch: `poc/one-repo-separate-uis`, from main.
For looking at only. Not a decision. Do not merge to main.

RFC: `docs/rfc/architecture/0001-one-repo-separate-uis.md` (PR #878, draft,
`do-not-merge`).

## What is real, what is placeholder

| Place | State |
|---|---|
| Kotlin Android app | Moved to its own repository, `AlienTechSoftware/notecraft-android` |
| `docs/rfc/architecture/0001-one-repo-separate-uis.md` | Real: the draft RFC |
| `crates/core/`, `crates/ui-desktop/`, `crates/ui-touch/`, `crates/ui-mobile/` | Placeholder `README.md` only |
| `apps/notecraft-touch/`, `ios/`, `mobile-ui/README.md` | Placeholder `README.md` only |
| `android/` | Existing egui Android build from main, untouched |

Placeholders have no `Cargo.toml`, are excluded from the Cargo workspace in the root `Cargo.toml`, and have no workflow.
They cannot break CI and they compile nothing.
Hello-world snippets live in each placeholder README. They are not compiled.

## How to look

1. Read the RFC first. It is the proposal; this branch is only its shape.
2. Walk the tree: products at the top, UI shells under them,
   `crates/core/` at the bottom. Every UI depends on core.
   Core depends on no UI.
3. The one real new UI, the Kotlin Android app, is in `AlienTechSoftware/notecraft-android`.

## Rules shown by this shape

- Divergence only in the UI and the final artifact build.
- Build tools diverge per product: Cargo, trunk/WASM, Gradle, Xcode.
  Core, notebook format, i18n, and Welcome notebook stay shared.
- Android is Kotlin. iOS is Swift / Objective-C. They share below the UI.
- Mobile cannot block desktop releases.
- Offline-first on every platform.

## Decisions still open

1. Who serves the Android tablet: egui ui-touch, or Kotlin?
2. Kotlin bridge contract: what may cross it, who reviews it?
3. Old egui Android app: replaced, or kept?
4. iOS: how much mobile logic is shared, and who owns the shell?
5. Is `docs/rfc/architecture/` approved?

PR #858 and PR #878 stay open. Nothing here is adopted until the owner
accepts the RFC and everybody has given the green light.

-- The NoteCraft team
