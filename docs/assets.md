# Shared assets and how they connect to NoteCraft

## The short version

- The shared content (fonts, translations, icons, brand, dictionaries, OCR models, stickers, test files, the demo notebook source) lives in **notecraft-assets**, not here.
- Each app pins one commit of it. The desktop pin is `assets.lock`. The Android pin is `NOTECRAFT_ASSETS_REF` in notecraft-android.
- **Changing only code:** you don't need the second repo.
- **Changing a resource:** merge the change in notecraft-assets first, then open a PR here (and in notecraft-android, if Android uses it) that moves the pin.
- **Building:** `cargo xtask assets-fetch` downloads the pinned commit into `.notecraft-assets/`. The build reads from there.

The rest of this page gives the details.

## Repositories

NoteCraft is built from two repositories:

- **notecraft** (this repo): the code, the version, and the release.
- **notecraft-assets**: the shared content the app and the website use: fonts, translations, icons, brand artwork, dictionaries, the OCR models, stickers, the demo images, the Welcome notebook source, and the test fixtures.

The only link between them is one commit: `assets.lock` in this repo. A notecraft commit always builds with exactly one notecraft-assets commit.

## Who owns what

| Thing | Source of truth | Where it lives |
|---|---|---|
| Code, UI, engine | notecraft | `crates/`, `apps/` |
| Version number | notecraft | `version` under `[workspace.package]` in `Cargo.toml` |
| Which assets a build uses | notecraft | `assets.lock` (one commit hash) |
| Fonts, translations, icons, brand, dictionaries, models, stickers, app icon | notecraft-assets | `shared/` |
| Welcome and demo notebook source | notecraft-assets | `shared/demo-notebook/`, `shared/welcome-notebook/` |
| Third-party test corpus (with Git LFS) | notecraft-assets | `shared/fixtures/import/3p/` |
| Generated Welcome notebook | Built at build time from the pinned assets; never committed | build output |

`Cargo.lock` follows `Cargo.toml`; nobody edits it by hand.

## Who reads the assets repo

Both apps read the same repository, each through its own pin:

```mermaid
flowchart LR
    AS[notecraft-assets<br/>main branch] -->|merged commit| PIN1[notecraft assets.lock]
    AS -->|merged commit| PIN2[notecraft-android android.yml<br/>NOTECRAFT_ASSETS_REF]
    PIN1 -->|cargo xtask assets-fetch| CK1[.notecraft-assets checkout]
    PIN2 -->|checkout in CI and build.sh| CK2[.notecraft-assets checkout]
    CK1 --> DESK[Desktop app, CLI, web build, release]
    AS -->|merged commit| PIN3[notecraft-website assets.lock]
    PIN3 -->|build.py| WEB[Browser demo, notecraft.cloud]
    CK2 --> APK[Android APK]
```

- **Desktop (notecraft):** the pin is `assets.lock` in this repo. A desktop PR changes it.
- **Android (notecraft-android):** the pin is `NOTECRAFT_ASSETS_REF` in its CI workflow. Its
  Android PR changes it. Until that happens, Android builds use the older commit, even after
  the desktop pin moves.
- Neither app reads the assets repo's `main`, so a merged assets change reaches an app only
  after that app's PR bumps its pin.

## How a build gets its assets

```mermaid
flowchart LR
  subgraph NC["notecraft (this repo)"]
    LOCK["assets.lock<br/>one commit hash"]
    CODE["crates/ and apps/<br/>include_bytes! and include_str!"]
  end
  subgraph NA["notecraft-assets"]
    MAIN["main<br/>shared/..."]
    PIN["commit named in assets.lock"]
  end
  LOCK -- "cargo xtask assets-fetch<br/>checks out the pin" --> CHK[".notecraft-assets/<br/>(local checkout)"]
  MAIN -. "a commit is pinned" .-> PIN
  PIN --> CHK
  CHK -- "NOTECRAFT_ASSETS" --> CODE
  CODE --> BIN["build output"]
```

- `cargo xtask assets-fetch` clones notecraft-assets into `.notecraft-assets/` if needed, and checks out the commit in `assets.lock`.
- `.cargo/config.toml` sets `NOTECRAFT_ASSETS` to that checkout, so the code reads from it at compile time.
- Every CI job and the release run `cargo xtask assets-fetch` before it builds.

## Changing an asset

Assets change first, then the pin, so notecraft never points at an assets commit that doesn't exist on `main`.

```mermaid
sequenceDiagram
  autonumber
  actor Dev
  participant NA as notecraft-assets
  participant NC as notecraft
  Dev->>NA: PR adds or changes a file under shared/
  NA-->>Dev: CI and review
  NA->>NA: merge to main (commit A)
  Dev->>NC: PR uses the new file and sets assets.lock to A
  NC->>NC: CI runs cargo xtask assets-fetch at A, then the gates
  NC->>NC: merge through the merge queue
```

Rules:
- A notecraft change that needs a new asset merges after the assets PR, and its `assets.lock` names the merged commit.
- To test a notecraft change against an assets PR that isn't merged yet, set `assets.lock` to that PR's commit on a branch. Merge the assets PR first, then point the lock at `main`.
- Changing only the pin is its own notecraft change. Don't mix it with code changes.

## Release sequence

Releases come from notecraft `main` only.

```mermaid
sequenceDiagram
  autonumber
  participant Cron as Nightly (07:00 UTC or manual)
  participant NC as notecraft main
  participant Q as Merge queue
  participant B as Build and test
  Cron->>NC: take the next patch number after the last published release
  Cron->>NC: PR sets version in Cargo.toml (assets.lock unchanged)
  NC->>Q: queue the bump; checks run on the merged result
  Q-->>NC: bump merged (commit V)
  NC->>NC: tag V as v<version>
  NC->>B: assets-fetch at the pin in V, build, test
  B->>B: generate the Welcome notebook with the version
  B-->>NC: packages and website, then GitHub Release
```

The release never commits generated files back, and it doesn't change assets.

## Planned, not built yet

- **Assets bump workflow:** a daily check that runs the notecraft gates against the latest notecraft-assets `main`. If they pass, it opens a PR that sets `assets.lock`. If they fail, it opens an issue and leaves the pin alone.
- **Moving the Welcome and demo notebooks out of this repo:** until that lands, `docs/demo/DemoNotebook` and `docs/demo/scripts/` still live here.

## Where it is documented

- This file: the relationship and the sequences.
- `SKILLS/nc-devx/SKILL.md`, "Shared assets: where they live now": commands and the path map for developers.
- notecraft-assets `docs/relationship.md`: the same relationship from the assets side.
