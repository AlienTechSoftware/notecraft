# NoteCraft developer guide

This is the short entry point for contributors. The detailed, authoritative CI/CD
rules live in [`SKILLS/nc-devx/SKILL.md`](SKILLS/nc-devx/SKILL.md). Read that file
when changing build scripts, workflows, packaging, or release behavior.

New contributors can follow the step-by-step [`CONTRIBUTING.md`](CONTRIBUTING.md).

Android APK development is an optional Linux/WSL2 lane. Bootstrap its Rust target, JDK, Android
SDK/NDK, and ADB with [`setup.android.sh`](SKILLS/nc-devx/scripts/setup.android.sh); Windows users
can launch it through [`setup.android.ps1`](SKILLS/nc-devx/scripts/setup.android.ps1). See the
[`nc-devx Android guide`](SKILLS/nc-devx/references/android.md) for APK and device checks.

## Fork and clone

```bash
# Fork AlienTechSoftware/notecraft on GitHub first, then clone your fork:
git clone https://github.com/<your-username>/notecraft.git
cd notecraft
git remote add upstream https://github.com/AlienTechSoftware/notecraft.git
git fetch upstream
```

Contributors open pull requests from their fork against `main` in this repository.
Work on a branch, not `main` (see "First day" below).

## Shared assets live in a second repo

Fonts, translations, icons, brand images, dictionaries, OCR models, stickers, the demo
images, the Welcome notebook source and the third-party test corpus are **not** in this
repository. They live in [`AlienTechSoftware/notecraft-assets`](https://github.com/AlienTechSoftware/notecraft-assets).

- This repo pins one commit of it in [`assets.lock`](assets.lock). `cargo xtask assets-fetch`
  checks that commit out into `.notecraft-assets/`, and the build reads from there.
- **To change a resource, you need both repos.** First open a PR in `notecraft-assets` and let
  it merge. Then open a PR here that sets `assets.lock` to the merged commit and uses the change.
- A notecraft PR that only changes code never changes the pin.
- Which repos to clone:
  - `notecraft` (desktop and core): always.
  - `notecraft-assets`: not needed to build. `cargo xtask assets-fetch` downloads the pinned
    commit. Clone it only to change shared resources.
  - `notecraft-android`: only for Android work.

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

Each app has its own pin, so a resource change reaches the desktop app and the Android app
separately. The Android pin is bumped in the notecraft-android repo.

The full picture, with diagrams for the change and release sequences, is in
[`docs/assets.md`](docs/assets.md).

The website and browser demo are moving to notecraft-website, which builds them from a pinned
commit of this repo: see [`docs/website.md`](docs/website.md).

## First day

1. Install the pinned Rust toolchain and platform dependencies with the setup script
   for your operating system.
2. Enable the repository hooks:

   ```bash
   git config core.hooksPath .githooks
   ```

3. Work on a branch, not `main`.
4. Run the smallest useful check while working. CI runs the full gate on the pull request;
   run the same gate locally first if you want it before pushing:

   ```bash
   cargo xtask ci
   ```

## Start a coding agent session

Claude Code loads `CLAUDE.md` automatically, and Codex reads `AGENTS.md`
automatically, when started in the repository folder. Both files point at the
rules in `AGENTS.md`. Start the agent in the repo folder (`claude` or `codex`),
then use this as the first prompt, with the task filled in:

```text
Read AGENTS.md, README_DEV.md, and CONTRIBUTING.md first, and follow them.
Then work on this task: [describe the task and the issue number, if any].

Plan before implementing: share scope, acceptance criteria, likely files,
risks, and verification steps, and wait for my CHECKPOINT nod before writing code.
Work on branch [type/name]. Never use --no-verify, never push, merge, or
publish without my explicit go. Before claiming completion, run cargo xtask ci
and the focused tests for the change, and report the exact commands and results.
```

## OCR (optional)

OCR is not needed to build or run the app. To work on it:

- `cargo xtask ocr-check` runs the OCR lab's tests, and the headless read of the smoke pictures
  when the models are set (`NOTECRAFT_OCR_MODELS`, the folder with the two ONNX files).
- `.\SKILLS\nc-devx\scripts\setup.ps1 -OcrModels` fetches the models into
  `tools\ocr-lab\local\models` and checks them. They are about 12 MB and their weights are
  CC BY-SA 4.0, so the fetch is opt-in.
- `run.cmd --ocr-lab` opens the OCR test and label lab, with its own guide and screenshots in
  [`tools/ocr-lab/README.md`](tools/ocr-lab/README.md). Its header light shows whether the models
  are present and intact. Its settings, log, reports and downloaded models stay under
  `tools\ocr-lab\local\`, which is never committed. Saved OCR results (`<picture>.ocr.json`, the one OCR file) and labels
  (`<picture>.label.json`) are written beside each picture; the fixtures folder ignores them in git.

## Freeing disk space: cargo clean

The build output in `target\` can grow large. Run these from the repository root:

- `cargo clean` removes all of `target\`. The next build is a full rebuild, which is slow.
- `cargo clean -p notecraft` removes only the `notecraft` crate's output and keeps the compiled
  dependencies, so the next build is faster.

Neither command touches the local settings, notebooks or OCR models under `tools\ocr-lab\local\`.
`run.cmd` does not clean anything; its header points here.

## The four local quality levels

The levels are cumulative:

| Level | Purpose | Main command or trigger |
| --- | --- | --- |
| L0 | Fast feedback while changing code | `cargo fmt`, focused `cargo clippy`, focused `cargo test` |
| L1 | Commit safety | Pre-commit hook: branch, format of the staged files, and message shape |
| L2 | Push safety | Pre-push hook: branch freshness, PII, and format of the changed files |
| L3 | Merge safety | GitHub PR CI: quality checks plus build/test on Linux, Windows, and macOS; merge with the Merge button once CI is green and the branch is up to date with `main` |

L4 is the release process rather than an ordinary development gate: packaging,
installation validation, release notes, and publication approval.

## GitHub workflow lanes

The workflow lanes are deliberately separate:

1. **Quality** - `.github/workflows/ci.yml` runs format, clippy, static checks,
   demo checks, tests, and visible but non-blocking coverage.
2. **Platform build/test** - the same CI workflow builds and tests the workspace on
   Linux, Windows, and macOS. It does not create installers.
3. **Packaging** - `.github/workflows/packaging.yml` is manual-only. It builds and
   verifies the Linux, Windows, and macOS artifacts and uploads them as artifacts.
4. **Installation/deployment** - `.github/workflows/release.yml` is manual-only.
   It takes the successful Packaging run ID, downloads those exact artifacts, and
   creates a draft release. It does not rebuild them.

Normal PRs do not package, publish, sign, or notarize anything. We use standard
GitHub-hosted runners and local/VM validation because the project has no budget for
paid runners or signing services. Do not add a paid service or weaken a required
gate without owner approval.

## Before asking for review

CI runs the full gate on the pull request. To run the same checks locally first (optional):

```bash
cargo fmt --all -- --check
cargo xtask ci
git diff --check
```

For a release, follow [`docs/releasing.md`](docs/releasing.md): run Packaging first,
verify the artifacts, then run Release with that Packaging run ID. A green source
build does not prove that an installer places files correctly, and a packaging run
does not replace the cross-platform CI gate.
