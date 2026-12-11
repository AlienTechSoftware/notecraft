# RFC 0001: One repository, separate UIs on a shared core

Status: draft. Proposed 2026-12-10. Nothing in this document is adopted until the owner
accepts it. Feedback is wanted from DWAA1660 and bearinmindcat before any decision.

## Executive summary

- One repo
  - Shared core: model, formats, store, text, ink
  - Separate UIs
    - Desktop pointer: egui
    - Touch: egui, tablets and Chromebooks
    - Mobile: Kotlin, phone first
  - One notebook format everywhere
  - Mobile cannot block desktop releases

## Context

NoteCraft is becoming several products:

- A desktop app, pointer-based: hover, keyboard, right-click, dense layout.
  It ships on Windows, macOS, and Linux, and DWAA's ARM builds run the same desktop
  egui interface on ARM chips, tablets, and Chromebooks.
- A web demo, the desktop UI compiled to WASM.
- A touch-first mobile app. PR #858 adds a Kotlin Android phone app under
  `mobile-ui/kotlin-android`, compared directly against the OneNote mobile app.
  iOS is expected to follow.
- An older egui Android build, broken since 0.0.13: it freezes on launch,
  and 0.0.11 cannot open anything.

Pointer desktop and touch mobile are different products. They want different layouts,
different targets, and different gestures. Forcing one UI to serve both serves neither.

Two concerns frame this RFC:

1. The products must remain one product underneath: one core, one notebook format,
   so a notebook made anywhere opens the same everywhere.
2. DWAA, 2026-12-10: the Kotlin work must not block releases.
   "I just don't want any of his errors or packaging failures blocking our releases.
   If it's going to be totally separate and a new UI, maybe it should be a separate repo."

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
                  # DWAA ARM tablets / Chromebooks
  ui-mobile/      mobile UI, shared mobile logic if any

apps/
  notecraft/          desktop pointer binary, uses ui-desktop
  notecraft-touch/    desktop touch binary, uses ui-touch

android/          Android shell, uses ui-mobile
ios/              iOS shell, uses ui-mobile
mobile-ui/
  kotlin-android/ #858, the Kotlin phone app, under ui-mobile
```

The web demo is ui-desktop compiled to WASM. It is not a separate UI.

## Rules

1. **No UI in core, ever.** Core crates never depend on egui, Kotlin, or any shell.
   Every UI depends on core; core depends on no UI.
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

## Open questions

Each question needs a decision, not just discussion.
The decision is recorded here when the owner makes it.

1. **Two touch UIs: who serves the Android tablet?**
   ui-touch (egui) and the Kotlin phone app overlap.
   Proposal to confirm or amend: ui-touch serves Chromebooks and Windows tablets;
   Kotlin serves Android phone and Android tablet.
   Both touch UIs surviving long-term is double work, so one owner per device class.
   Decision needed from: owner, with DWAA1660 and bearinmindcat.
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
4. **iOS: shell or separate UI?**
   Under this proposal, iOS is another shell on ui-mobile, sharing mobile logic.
   Decision needed: confirm, or state that iOS gets its own UI.
5. **RFC folder: is `architecture/` approved?**
   This RFC creates `docs/rfc/architecture/`.
   New RFC folders need the owner's approval.
   Decision needed from: owner. If not approved, the RFC moves to `uiux/`.

## Consequences if accepted

- PR #858 is reviewed as the Android phone shell under these rules:
  bridge contract checked, mobile workflow kept out of required CI and packaging.
- The broken egui Android build is retired on the schedule the owner sets.
- Core changes land once and reach every product in the same commit.
- A future move to a separate mobile repository remains possible.
  The rules above are exactly the seams such a move would cut along.

## Changelog

| Version | Date | Change |
|---|---|---|
| 0.1 | 2026-12-10 | First draft, proposed for feedback. |
