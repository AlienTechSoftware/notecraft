---
name: nc-arch-x-products
description: NoteCraft's cross-product rule. Several products (desktop pointer, desktop touch, web demo, Android, iOS) share one core and one notebook format, and each product is a thin UI shell. Covers the shell boundary, the bridge contract, build-tool divergence, release isolation for mobile, and offline-first packaging.
license: MIT
metadata:
  version: "0.0.20261211"
  related_skills: [nc-arch, nc-arch-x-plat, nc-devx, nc-release-signoff, nc-dom-ser]
---

# nc-arch-x-products - One core, many product shells

## Job to be done

Keep every NoteCraft product one product underneath. Let each product have the UI that fits its
device, and keep the parts that must match (core, notebook format, i18n, Welcome notebook) in one
place.

Use this skill for any change that adds, moves or changes a product shell, a bridge between a native
UI and the core, the build of one product's final artifact, or CI that decides whether a product can
block another.

This skill sits above `nc-arch-x-plat`. That skill covers what one platform's branch does. This one
covers which products exist and what each one is allowed to depend on.

## Status

Proposal in RFC 0001 (PR #878, `docs/rfc/architecture/0001-one-repo-separate-uis.md`). It is not adopted
until the owner accepts the RFC. The open decisions in the RFC are listed in "Open decisions" below.
Do not treat any placeholder path as approved structure.

## The rules

1. **One core.** Model, engine, formats, store, text, onenote, import, search and ink live in
   `crates/*`. Core has no UI code, ever: no egui, no Kotlin, no Swift, no shell types.
2. **One notebook format.** A notebook made on any product opens the same on every other product.
   A change to the format is a core change, and it lands once.
3. **Products are shells.** A product is a UI and a final build over the core. Each shell depends on
   core, and core depends on no shell.
4. **Divergence stays at the surface.** Divergence is allowed only in:
   - the UI of each product, and
   - the final artifact build: packaging, signing and store submission.
   Core, format, i18n and the Welcome notebook do not diverge. Ship them in every package.
5. **The bridge is the seam.** A native UI (Kotlin, Swift or Objective-C) reaches the core only
   through a bridge contract. The bridge stays thin and stable. Logic that grows on the native side
   only is a second core, and it is out of bounds. Changes to the bridge need a named reviewer.
6. **Mobile cannot block desktop.** Required CI and the nightly cover desktop and web. The mobile
   workflow runs separately, is not a required check, is not part of nightly packaging, and cannot
   block a release. A red mobile build is a mobile problem, not a release problem.
7. **Offline-first in every package.** Each product ships complete. No download-on-demand for core
   content, on any platform.
8. **Upgrade in slices, no big-bang rewrite.** Parity work keeps shipping. Structural change happens
   one product surface at a time, behind the shared-core seam. Each slice leaves `main` green and
   releasable.
9. **Undecided is undecided.** Do not choose an owner, a bridge scope or a retirement date that the
   owner has not chosen. Record the question and ask.

## Products and their shells

| Product | Shell | Final artifact build | Status |
|---|---|---|---|
| Desktop pointer | egui, `apps/notecraft`, `crates/ui-egui` | Cargo, packaging workflow | Shipping |
| Desktop touch | egui, `crates/ui-touch` (placeholder on the POC branch) | Cargo | Not started |
| Web demo | egui compiled to WASM | WASM / trunk | Shipping (desktop UI, not a separate UI) |
| Android phone | Kotlin, in `AlienTechSoftware/notecraft-android` | Gradle, its own CI | In development there |
| Android tablet | Open: egui touch or Kotlin | Undecided | Open decision |
| iOS | Swift / Objective-C, `ios/` (placeholder) | Xcode | Design not started |

Kotlin cannot build iOS apps. Android and iOS are separate shells and share only what lies below the
UI: core, the format, and any agreed bridge contract.

## Where code goes

- Shared behaviour: `crates/*`, behind a boundary.
- Platform branches inside a shared crate: `<feature>.<platform>.rs` with `cfg`-gated wiring
  (see `nc-arch-x-plat`).
- A product shell: its own folder. Desktop and web use `apps/` and `crates/ui-*`. The Kotlin
  Android app lives in `AlienTechSoftware/notecraft-android`; `android/` here is the egui build, until its retirement is decided.
  iOS uses `ios/`.
- Placeholders with no `Cargo.toml` are excluded from the Cargo workspace, so they cannot break a
  build. Add a crate to the workspace only when it has real code and its own check.

## The bridge contract

- Name every call that crosses the bridge, its types and its errors. Keep the list in the bridge
  crate or its README.
- Keep text, time and file handling inside core. The native side passes values, not rules.
- A change to the bridge needs review by the named bridge reviewer and a green core test run.
- Decision still open: what the bridge may expose, and who reviews it.

## Release isolation for mobile

- Required CI: desktop and web. Mobile jobs are visible but not required, and not in nightly
  packaging.
- A failing mobile job never blocks a desktop merge or release. Say so in the PR template when a
  change touches a shell.
- Mobile packaging follows its own release process, owned by the mobile owner once one is named.

## Checklist for a cross-product change

1. Name the product or products affected, and the shell each change lands in.
2. Confirm the change is core-first: write the shared behaviour and its test in `crates/*` before
   the shell.
3. If the change crosses the bridge, name the contract change and its reviewer.
4. Check the notebook format and the Welcome notebook still match across products.
5. Confirm mobile CI is not in the required set for this change.
6. Note which products were built and which were not, with the exact command. Do not claim a
   product builds that was not built.

## Open decisions (owner)

1. Who serves the Android tablet: egui touch, or Kotlin?
2. What the Kotlin bridge may expose, and who reviews bridge changes?
3. Is the old egui Android build replaced or kept, and on what date is it retired?
4. How much iOS logic is shared with Android, and who owns the iOS shell?
5. Is `docs/rfc/architecture/` approved?

## References

- RFC 0001, one repository and separate UIs on a shared core: PR #878, `docs/rfc/architecture/0001-one-repo-separate-uis.md`.
- [`SKILLS/nc-arch-x-plat/SKILL.md`](../nc-arch-x-plat/SKILL.md): per-platform branches inside a shell.
- [`SKILLS/nc-devx/SKILL.md`](../nc-devx/SKILL.md): setup for desktop, Android and macOS, and the CI lanes.
