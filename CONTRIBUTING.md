# Contributing to NoteCraft

NoteCraft is an open-source, clean-room recreation of the OneNote notebook
experience. Notebooks, sections, pages, pictures and attachments are ordinary
folders and files on the device. There is no NoteCraft server and no account.
Contributions are welcome: bug reports, feature and parity requests,
documentation, and code.

This guide is the step-by-step entry point for new contributors. The developer
workflow is in [`README_DEV.md`](README_DEV.md), and the authoritative CI and
release rules are in [`SKILLS/nc-devx/SKILL.md`](SKILLS/nc-devx/SKILL.md).
For questions, ask in the
[NoteCraft Discord](https://discord.gg/KZfCj8SDr).

## Before opening an issue

1. Search the [open issues](https://github.com/AlienTechSoftware/notecraft/issues)
   first. The problem may already be reported, or fixed on `main`.
2. Use the bug report form for a defect, and the blank issue for anything else.
   A good report states:
   - the NoteCraft version and the platform (Windows, macOS, Linux, Android,
     or the web demo),
   - the steps to reproduce, starting from a new notebook where possible,
   - what you expected, and what happened instead.
3. Remove private data before attaching a notebook, a screenshot, or a log.
   Use synthetic notes for reproduction.
4. For a missing OneNote feature, state the OneNote behaviour you expect.
   Feature parity is tracked against OneNote in
   [`docs/feature-parity.md`](docs/feature-parity.md), and what is missing or
   unproven is listed in [`docs/gaps.md`](docs/gaps.md).

## Before writing code

1. Fork the repository and clone your fork. Add the upstream remote and keep
   your fork current with `main`.
2. Work on a branch, never on `main`. Name it `<type>/<name>`, where `<type>`
   is one of `feat`, `fix`, `docs`, `test`, `chore`, `refactor`, `perf`, `ci`,
   `build`, or `release`. Example: `fix/window-position`.
3. Install the pinned Rust toolchain and the platform dependencies with the
   setup script for your operating system, as described in
   [`README_DEV.md`](README_DEV.md).
4. Enable the repository hooks:

   ```sh
   git config core.hooksPath .githooks
   ```

   Never use `--no-verify` on commit or push, and never bypass or edit the
   hooks to get past them. A failing gate is a failure to fix, not to push
   around.
5. One branch holds one change. Keep the scope small, and keep unrelated
   changes out of the pull request.

## Build, run, and check

```sh
cargo run --release -p notecraft                      # the app
cargo run -p notecraft-cli -- --notebooks ./my-notebooks sample  # sample notebooks
cargo xtask ci     # fmt, clippy -D warnings, every test, layers, assets, links, text style
```

Run the local gate, `cargo xtask ci`, before pushing. While working, the
smallest useful check is enough: `cargo fmt`, a focused `cargo clippy`, and
the focused `cargo test` for the changed behaviour.

CI runs more than the local gate. These checks are CI-only, so a green
`cargo xtask ci` does not promise a green pull request:

- `cargo deny` dependency policy (advisories, licences, bans, sources);
  [docs/testing.md](docs/testing.md) gives the pinned local command.
- `cargo xtask check-branch` and the PII scan of the changed files.
- The script self-tests: CI retry policy, nightly version selection, macOS
  notarization handling, and the moderation pattern check.
- Clippy with the voice feature on Linux, Windows and macOS, and the
  Android clippy job.
- The coverage floor and the per-platform build/test jobs.

Run the one that matches your change before pushing when you can.

For a bug fix, add a regression test whenever the behaviour is testable. For
new user-facing behaviour, write the test for the acceptance criteria first
and confirm it fails before implementing.

## Opening a pull request

1. Open the pull request from your fork against `main` in this repository.
2. Fill in the pull request template: what the change is and why, how it was
   checked, and what was not checked.
3. Keep the documentation in step with the change: `docs/commands.md`
   (regenerated), `docs/gaps.md`, `docs/testing.md`, `docs/mcp.md`, and
   `docs/control-protocol.md`, as they apply.
4. A new user action is a `CommandSpec` with a test.
5. New files under `assets/` or `docs/images/` need a row in
   [`ATTRIBUTION.md`](ATTRIBUTION.md). A check fails the build if one is
   missing.
6. For page or demo changes, run `cargo xtask demo-check` and the format
   parity test, and compare both page formats side by side. For UI changes,
   look at the pictures; run `cargo xtask screenshots` if they changed.
7. Read the coverage warnings of the Coverage floor job. If coverage rose on your platform, run
   `cargo xtask coverage --update` there and commit the updated
   [`docs/coverage.json`](docs/coverage.json) with the change.

Address review findings, or explain why a finding does not apply. Keep the
branch up to date with `main`; a maintainer merges after required CI and
review requirements pass.

## Clean-room rule

NoteCraft is a clean-room project. Never copy code, assets, or text from
OneNote or any other application. The `.one` reader is built from
Microsoft's published specifications ([MS-ONESTORE] and [MS-ONE]) and from
using the application that writes those files, never from its code or its
assets.

## Licence

NoteCraft is dual-licensed under MIT or Apache-2.0, at your option. By
contributing, you agree that your contribution is licensed under the same
terms.
