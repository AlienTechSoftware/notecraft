# RFC 0001: One repository, separate UIs on a shared core

Status: draft. Proposed 2026-12-10. Nothing in this document is adopted until the owner
accepts it. Feedback is wanted from the reviewers
before any decision.

## Executive summary

- One repo
  - Shared core: model, formats, store, text, ink
  - Separate UIs
    - Desktop pointer: egui
    - Touch: egui, tablets and Chromebooks
    - Android: Kotlin, phone first
    - iOS: Swift / Objective-C shell. Kotlin cannot make iOS apps,
      so Android and iOS stay split at the UI layer.
  - One notebook format everywhere
  - Mobile cannot block desktop releases
  - Divergence only in the UI and in the final product artifact build.
    The core stays shared.

## Context

NoteCraft is becoming several products:

- A desktop app, pointer-based: hover, keyboard, right-click, dense layout.
  It ships on Windows, macOS, and Linux, and the ARM builds run the same desktop
  egui interface on ARM chips, tablets, and Chromebooks.
- A web demo, the desktop UI compiled to WASM.
- A touch-first mobile app. PR #858 adds a Kotlin Android phone app under
  `mobile-ui/kotlin-android`, compared directly against the OneNote mobile app.
  iOS is expected to follow, as a Swift / Objective-C shell, not Kotlin.
- An older egui Android build, broken since 0.0.13: it freezes on launch,
  and 0.0.11 cannot open anything.

Pointer desktop and touch mobile are different products. They want different layouts,
different targets, and different gestures. Forcing one UI to serve both serves neither.

Two concerns frame this RFC:

1. The products must remain one product underneath: one core, one notebook format,
   so a notebook made anywhere opens the same everywhere.
2. Community feedback, 2026-12-10: the Kotlin work must not block releases.
   Errors or packaging failures in the mobile work must not block
   desktop releases. If it is totally separate and a new UI,
   maybe it should be a separate repository.

## Options considered

1. **One repository, separate UIs on a shared core.** Every product is a shell over
   the same core crates. Mobile CI runs separately and cannot block desktop releases.
   - Proposed. It keeps core changes atomic across products, keeps one history,
     and answers the release-blocking concern by construction rather than by distance.
2. **A separate repository for mobile.** The existing notecraft-android repository,
   or a new one.
   - Open. It gives the cleanest isolation, at the cost of overhead:
     every core change crosses a repository boundary, and the two histories drift.
     This is the fallback if release isolation inside one repository proves unreliable.
3. **One UI for pointer and touch.** The desktop egui UI adapts to touch by layout alone.
   - Rejected. It is what the broken Android build attempted.
     Touch wants its own interaction model, not a scaled desktop.
4. **Decline the Kotlin app.** Mobile waits for an egui touch UI.
   - Open, but it turns away working code and a new contributor,
     and leaves Android broken in the meantime.

## Proposal

One repository. Every product is a shell on one shared core.

```
crates/
  core/           model, engine, formats, store, text, onenote, import, search, ink
                  # no UI in core, ever
  ui-desktop/     egui, pointer, hover, keyboard, right click, dense layout
  ui-touch/       egui, touch, large targets, gestures, no hover
                  # ARM tablets / Chromebooks
  ui-mobile/      shared mobile logic and bridge contract, if any
                  # no Android-only or iOS-only UI in here

apps/
  notecraft/          desktop pointer binary, uses ui-desktop
  notecraft-touch/    desktop touch binary, uses ui-touch

android/          Android shell (existing egui build; see open question 3)
ios/              iOS shell, Swift / Objective-C, uses ui-mobile and core
mobile-ui/
  kotlin-android/ #858, the Kotlin Android phone app, Android only
```

The web demo is ui-desktop compiled to WASM. It is not a separate UI.

Android and iOS are separate UI shells.
Kotlin serves Android. Swift / Objective-C serves iOS.
What they share is below the UI: core, format, and any agreed
mobile logic or bridge contract in `ui-mobile`.

## Build tools diverge, core does not

Build tools may diverge per product. The core must not.

| Product | UI | Final artifact build |
|---|---|---|
| Desktop pointer | egui | Cargo |
| Desktop touch | egui | Cargo |
| Web demo | egui | WASM / trunk |
| Android phone | Kotlin | Gradle |
| iOS | Swift / Objective-C | Xcode |

Divergence is kept in two places only:

1. The UI layer.
2. The final product artifact build: packaging, signing, store submission.

Everything below that seam stays shared:

- Core: model, engine, formats, store, text, onenote, import, search, ink.
- One notebook format.
- i18n and the Welcome notebook, shipped in every package.

The bridge contract is the seam between a native UI and the core.
It must stay thin and stable.
Logic that grows on one native side only is a second core in the making,
and is out of bounds under this proposal.

## Upgrade while moving

No big-bang rewrite.

Parity features continue to ship while the structure changes.
Re-architecture happens in slices, behind the shared-core seam,
one product surface at a time.
Each slice must leave main green and releasable.

A later extraction stays possible, and is a later decision, not now:

- A separate core repository, as SolidCraft keeps its engine and drivers
  in SolidCore.
- Separate UI / UX library repositories, as ArtCraft keeps Craft-Libs.

One repository now keeps core changes atomic across products.
If the seams in this RFC hold, that later move is a cut along known lines,
not a redesign.

## Rules

1. **No UI in core, ever.** Core crates never depend on egui, Kotlin, Swift,
   or any shell. Every UI depends on core; core depends on no UI.
2. **One notebook format.** A notebook made on any product opens the same on all others.
   Separate UIs, shared core, shared files.
   This contract is what keeps the products one product.
3. **Release isolation.** Required CI and the nightly cover desktop and web only.
   The mobile workflow runs separately. It is not a required check,
   it is not part of nightly packaging, and it cannot block a release.
   A red mobile build is a mobile problem, never a release problem.
4. **Offline-first.** Every product ships complete in its package.
   No download-on-demand for core content, on any platform.
   Not everyone has internet access.
5. **Divergence stays at the surface.** UI and final artifact build may diverge.
   Core, format, i18n, and Welcome notebook do not.

## Proof of concept branch

Branch: `poc/one-repo-separate-uis`, from main.

It exists to look at, not to merge to main.
It is not a decision, and it does not settle any open question below.

It contains:

- This RFC, copied in directly.
- Placeholder `README.md` files only, with hello-world snippets,
  in each proposed new place: `poc/`, `crates/core/`, `crates/ui-desktop/`,
  `crates/ui-touch/`, `crates/ui-mobile/`, `apps/notecraft-touch/`,
  `ios/`, and `mobile-ui/`.
  No `Cargo.toml`. The root `Cargo.toml` excludes these paths from the
  workspace, so the workspace loads and no placeholder crate builds.
  No workflow files, so placeholders cannot break CI.
  `android/README.md` already exists on main and is not overwritten.
- The Kotlin Android app from PR #858, merged into the POC branch only,
  so the real mobile UI can be seen in place.

PR #858 stays open and unmerged to main until this RFC is settled.
Merging into the POC branch changes nothing on main.

## Open questions

Each question needs a decision, not just discussion.
The decision is recorded here when the owner makes it.

1. **Two touch UIs: who serves the Android tablet?**
   ui-touch (egui) and the Kotlin phone app overlap.
   Options, none decided:
   (a) ui-touch serves Chromebooks and Windows tablets; Kotlin serves Android phone and Android tablet.
   (b) Kotlin serves Android phone only; the Android tablet is served by another option, to be named.
   Both touch UIs surviving long-term is double work, so one owner per device class.
   Decision needed from: owner, with the reviewers.
2. **The Kotlin bridge: what may cross it, and who reviews it?**
   PR #858 reaches the core through a Rust bridge. That bridge is the contract.
   Thin and stable, the Kotlin app is just another shell.
   If logic grows on the Kotlin side, the project ends up with two cores.
   Decision needed: what the bridge may expose, what must stay in core,
   and who must review bridge changes.
3. **The old Android app: replaced or kept?**
   The egui Android build is broken since 0.0.13.
   Proposal to confirm or amend: the Kotlin app replaces it,
   and the old build is retired on a schedule the owner sets.
   Decision needed from: owner.
4. **iOS: shared mobile logic, or separate?**
   A Swift / Objective-C iOS shell is confirmed in principle:
   Kotlin cannot make iOS apps, so the iOS UI is its own shell.
   Open: how much mobile logic is shared with Android through
   `ui-mobile` and the bridge contract, how much stays separate,
   and who owns the iOS shell.
   Decision needed from: owner, with the reviewers.
5. **RFC folder: is `architecture/` approved?**
   This RFC creates `docs/rfc/architecture/`.
   New RFC folders need the owner's approval.
   Decision needed from: owner. If not approved, the RFC moves to `uiux/`.

## Consequences if accepted

- PR #858 is reviewed as the Android phone shell under these rules:
  bridge contract checked, mobile workflow kept out of required CI and packaging.
- The broken egui Android build is retired on the schedule the owner sets.
- Core changes land once and reach every product in the same commit.
- A future move to separate core or UI library repositories remains possible.
  The rules above are exactly the seams such a move would cut along.

## Proposal addendum: shared resources and one nightly

Proposed in version 0.3, revised 2026-12-17 after review feedback.
Not adopted until the owner accepts it.
This addendum assumes the product-repository update in PR #1041
(separate Android, assets, and website repositories, with the repo
relationship deck). Merge #1041 first, then rebase this change on it,
so the RFC never contradicts itself about where Android lives.

The split line is "does it change together", not "does it need a
different toolset". CI can run Cargo, Gradle, and Xcode jobs side by
side. A part gets its own repository only when it changes separately,
has its own maintainers and release cadence, and talks to the others
through a stable, versioned contract. Few repositories along stable
contracts, not one per platform. The core bridge contract is the
first decision; until it settles, core and any new shell stay together.

Stage 1 moves only the demo (Welcome) notebook and its demo-specific
media to `AlienTechSoftware/notecraft-assets` (RFC 0002, asset stages).
UI translations, fonts, UI graphics, app icons, OCR models, dictionaries,
screenshots, and importer fixtures stay in their current repositories.
Later asset categories move only in separately approved stages, after
Stage 1 ships cleanly. Consumers pin the demo snapshot; none reads
assets `main` in a build. The installer ships a thin localized Welcome
notebook; the full demo downloads on request, checksum pinned in core.

Repositories:

- `notecraft`: the core, the desktop and CLI apps, and the release.
- `notecraft-assets`: Stage 1, demo notebook and its media only.
  No release trigger; later stages separately approved.
- `notecraft-android`: the Android shell, with its own assets pin.
- `notecraft-website`: notecraft.cloud and the browser demo.
  It pins one `notecraft` commit (`desktop.lock`) and one
  `notecraft-assets` commit (`assets.lock`), builds the demo,
  and deploys it. During the transition both `notecraft` and
  `notecraft-website` can deploy the same site, with no shared
  deploy lock: one deploy owner at a time, until the handover
  removes the website from `notecraft`.

```mermaid
flowchart LR
    AS[notecraft-assets<br/>main] -->|merged commit| PIN1[notecraft assets.lock]
    AS -->|merged commit| PIN2[notecraft-android pin]
    AS -->|merged commit| PIN3[notecraft-website assets.lock]
    AS -->|repository_dispatch, validate only| VALIDATE[assets validation]
    VALIDATE -->|tests pass| PIN1
    PIN1 --> REL[desktop release, scheduled or manual only]
    PIN2 --> APK[Android APK]
    PIN3 --> SITE[website deploy]
```

Rules:

1. A build reads only a pinned commit of `notecraft-assets`,
   never its `main`.
2. A resource change merges in `notecraft-assets` first. Then each
   consuming repository moves its own pin in a PR. The pin is never
   moved in the same commit as code that needs it.
3. Validation and release are separate workflows.
   A `repository_dispatch` from `notecraft-assets` may only validate:
   test the desktop gates against the assets `main` tip, and open or
   update a pin-bump PR if they pass. It must never build a release,
   deploy the website, or publish anything. Releases start only on
   schedule or manual dispatch in `notecraft`, and only from the
   pinned commit, never from the assets `main` tip.
   Pinning constrains the bytes that ship; this rule preserves
   who can initiate publication.
4. The translation audit is staged, never blocking on old gaps.
   It stays warning-only until existing gaps are backfilled,
   including `ui.edit_styles` in 14 locales. After backfill it may
   become blocking for new strings only: a code change that adds a
   string must pair it with translations in the assets repository
   first. Pre-existing gaps must never fail an unrelated PR.
5. The cross-repository credential is least-privilege: a GitHub App
   that can only send the validation dispatch and open pin-bump PRs.
   No release, deploy, or contents-write permission on `notecraft`.
   Stored as a secret in `notecraft-assets`, never in a file.
   The owner owns rotation.


### Source of truth: core certifies the snapshot

Owner model, 2026-12-17. The main app repository (core) is the
source of truth. A core version bump certifies a snapshot: that
version already includes a tested assets pin and satisfied
dependencies. Everything else snaps after core.

```text
assets merge
   -> validation only
core tests assets tip
   -> pass
core bumps pin and version
   one file, atomic, one place
   -> snapshot certified
android snaps to core version
website snaps to core version
diagnostic snaps to core version
```

- The version bump is the release button. It is written by core
  only, after gates are green. Atomicity prevents half-updated
  state; who writes it decides what ships.
- Assets is upstream only. An assets merge triggers validation,
  never a release. Assets has no version of its own: it is named
  by commit in the core snapshot, for example "core 0.0.38
  includes assets commit abc123". Nothing is written back to
  assets; a write-back would restart the circle.
- Nothing downstream triggers core. A downstream break after a
  snap is a downstream fix. Core is never blocked and never
  rolled back for a downstream failure.
- Diagnostic is the test case for this flow. It is desktop only
  (Windows, macOS, Linux, FreeBSD), embedded in the app and
  standalone from `NoteCraft-diagnostic`, both over one shared
  core crate with no copy-paste. Proof: core bumps version,
  diagnostic CI runs against that version, pass publishes the
  standalone, fail is fixed in diagnostic only.

Cost: all repositories are public. GitHub Actions is free for public
repositories on standard hosted runners, and the triggers themselves
(schedule, `workflow_dispatch`, `repository_dispatch`) cost nothing.
Scheduled runs can be delayed, and GitHub turns off scheduled
workflows in public repositories after 60 days without activity.

Open questions for the owner, numbered after the list in
"Open questions" above:

6. **Who owns the cross-repository credential, and where is it
   rotated?** Decision needed from: owner.
7. **Do pin-bump PRs for `notecraft-android` and
   `notecraft-website` come from the same validation workflow,
   or from their own?** Decision needed from: owner, with the
   Android and website maintainers.

## Changelog

| Version | Date | Change |
|---|---|---|
| 0.1 | 2026-12-10 | First draft, proposed for feedback. |
| 0.2 | 2026-12-11 | Discord feedback: divergence only in UI and final artifact build; iOS is Swift / Objective-C, not Kotlin; build tools diverge, core does not; upgrade while moving, no big-bang; separate core/libs repos are a later decision; POC branch added. |
| 0.3 | 2026-12-17 | Proposal addendum: shared resources in notecraft-assets, validation separate from release, staged translation audit, website consumer, least-privilege credential, cost of the triggers, open questions 6 and 7. Revised after review feedback. |
