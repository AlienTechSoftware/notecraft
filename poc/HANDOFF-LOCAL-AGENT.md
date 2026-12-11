# Handoff: read, act, delete this file

This file is a one-time handoff to a local agent.
Read it in full. Then delete this file in your first commit on this branch.
Deletion removes it from the branch tip. Git history still contains it.
Do not put secrets in this file, ever.

## Where you are

- Branch: `poc/one-repo-separate-uis`
- This is a proof of concept. It is not a decision.
- Do not merge this branch to `main`.
- Do not close PR #858 or PR #878.
- Do not merge PR #878. It carries `do-not-merge`.

## Read these first

1. `poc/README.md` — map of this branch.
2. `docs/rfc/architecture/0001-one-repo-separate-uis.md` — the RFC.
3. RFC PR: https://github.com/AlienTechSoftware/notecraft/pull/878
4. Kotlin Android PR: https://github.com/AlienTechSoftware/notecraft/pull/858
5. Placeholder READMEs:
   `crates/core`, `crates/ui-desktop`, `crates/ui-touch`,
   `crates/ui-mobile`, `apps/notecraft-touch`, `ios`, `mobile-ui`.

## The plan, in few words

- One repo.
- Shared core: model, formats, store, text, ink.
- Separate UIs.
  - Desktop pointer: egui.
  - Touch: egui, tablets and Chromebooks.
  - Mobile Android: Kotlin, phone first.
  - Mobile iOS: Swift / Objective-C. Kotlin cannot make iOS apps.
- One notebook format everywhere.
- Mobile cannot block desktop releases.
- Divergence only in UI and final artifact build.
  Build tools may diverge. The core stays shared.
- Upgrade while moving.
  Add features, close the parity gap, and re-architect in slices.
  No big-bang rewrite.
- Separate core or libs repositories are a later decision, not now.
- Offline-first on every platform.
  Not everyone has internet access.

## What is real, what is placeholder

- Real: the Kotlin Android app in `mobile-ui/kotlin-android/`,
  merged into this branch from PR #858 by PR #895.
- Real: the RFC text.
- Placeholder: the new shell READMEs and hello worlds.
  They are not compiled. They change no Cargo workspace.
  Do not treat placeholder paths as approved structure.

## Still undecided, do not assume

1. Android tablet: egui touch, or Kotlin?
2. Bridge contract: what may cross, who reviews bridge changes?
3. Old Android app: replaced, or kept?
4. iOS: how much shared mobile logic, and who owns it?
5. Is `docs/rfc/architecture/` approved?

If not 100% sure, ask the owner. Do not assume.

## Your task

1. Check out `poc/one-repo-separate-uis`.
2. Read the files above.
3. Report back, in few words:
   - Your understanding of the plan.
   - What you found real, placeholder, or broken.
   - The next smallest slice you propose, and why.
   - Any question that needs an owner decision.
4. Delete this file, `poc/HANDOFF-LOCAL-AGENT.md`,
   in your first commit on this branch.
   Commit message: `docs(poc): consume local agent handoff`
5. Stop there. Wait for the owner's green light
   before scaffolding code or moving folders.

## Rules

- Avoid specific names where possible. Use roles.
- Formal, professional writing. No fluff.
- Clear, well spaced, short lines.
- Sign outward text as the NoteCraft team.
- A review request means findings, not a block.
- Only consider a PR for merge when all checks are green,
  oldest first. That rule is for `main`; this branch never merges there
  without an owner decision.
