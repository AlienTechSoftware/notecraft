---
name: nc-dev-test
description: 'Write, run and triage NoteCraft tests: unit tests, regression tests for bug fixes, and egui_kittest UI tests. Covers making UI tests stable and reproducible (waiting on conditions, not fixed step counts), test data, CI parity and flake triage. Use before adding or changing any test in the NoteCraft repos.'
license: MIT
metadata:
  tags: "Testing, Unit, UI, egui_kittest, Flakes, CI"
  category: "engineering"
  version: "1.0.0"
---

# nc-dev-test

NoteCraft is a Rust workspace. This skill is the testing rulebook for its
implementation checkout (`.repos\o-NoteCraft*`). Do not put test code in the
host or the assets repo. Layer rules and repo rules live in the project's
`AGENTS.md`; this skill adds the test-writing rules.

## 1. Before writing a test

1. Write the requirement and its observable acceptance criteria first. AGENTS.md
   requires this for every new UI behaviour or user-facing feature.
2. For a bug fix, write a regression test that fails on the current code, for
   the intended reason, before the fix. Run it once and keep the failure output.
3. Pick the smallest level that can observe the behaviour: unit before
   integration, integration before UI.

## 2. Unit and integration tests

- Keep each test to one behaviour. Name it for the behaviour, not the function.
- Use `notecraft_store::testing::TempDir` for any file or folder. Never write to
  a fixed path, the user's home, or the repo tree.
- No wall-clock sleeps. Inject time or use a condition with a bounded retry.
- Test data is fixed or generated per call. Never reuse a secret-looking
  constant. A test passphrase is a placeholder, so it should be generated with a
  helper rather than repeated as a literal. CodeQL flags repeated literals as
  `rust/hard-coded-cryptographic-value`.
- Assert on the outcome a user or caller sees, not on internal state.
- Keep unit tests next to the code, and integration tests under `tests/`.

## 3. UI tests (egui_kittest)

The UI tests live in `crates/ui-egui/tests/ui.rs` and use `egui_kittest::Harness`.

Stable pattern:
- Build the state from `TempDir` and `Settings::at(...)`, never from the real
  profile.
- Drive the UI with the harness, then wait for a condition with the existing
  helpers (`settle`, `settle_saved`, `settle_menu`), not with a fixed number of
  frames.
- Query widgets by role and label (`get_by_label`, accesskit roles). Do not
  query by layout position, pixel coordinates or egui's internal ids.
- Animations and spinners repaint forever. A test that waits for "no repaint"
  will time out. Wait for the specific state (for example, the spinner is gone),
  with a bounded number of steps.

Known failure (CI, Linux UI, `file_backups_keep_a_long_titles_actions_off_its_name_and_inside_the_window`):
`Harness::run` hit `max_steps` (4) because a spinner kept repainting. The fix
waits for the backup spinner to finish before asserting. Use that pattern for any
background task.

Rules:
- Do not raise `max_steps` to hide a slow test. Find the condition and wait for it.
- Do not add `sleep`. Step the harness until the condition holds, or fail after
  a fixed bound with a message that names the condition.
- Set the window size explicitly so layout and label wrapping are the same on
  every OS.
- Every UI test must leave no state behind: `TempDir` cleans up, and no global
  settings file is shared between tests.

## 4. Reproducibility checks

Before you claim a test is stable:
- Run the focused test at least 10 times in a row, with the same command, and
  record the pass count.
- Run it with `--test-threads=1` and with the default parallel run.
- For UI tests, run on the platform where it failed before (CI Linux UI, macOS
  UI, or Windows UI shard). A local pass is not enough for a flake fix.
- Check the failing CI log and the local output for the same step. If they
  differ, the test still depends on something environmental.

Report results as counts, for example "10 of 10 passed locally, CI run NNN
passed on Linux UI". Do not write "stable" without these numbers.

## 5. CI parity

Run the same commands CI runs, in this order:

```
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked          # plain cargo test keeps doc tests
cargo xtask ci                           # full gate before "ready to test"
```

Use `cargo xtask ci` for the final check. Use focused `cargo test <name>` runs
while iterating. Report exact commands and results. Never claim a check passed
unless it ran.

## 6. Triage a flaky test

1. Read the failing log for the first error, not the last.
2. Reproduce with the same platform and command.
3. Classify it: timing or repaint (fix the wait), shared state (fix isolation),
   environmental (for example a macOS runner outage; re-run and say so), or a
   real bug (fix the code, keep the test).
4. Never delete or skip a failing test to make CI green. Quarantine only with a
   written reason and an owner decision.

## 7. What to report

- The test name, file and line.
- The level (unit, integration, UI) and the platform it ran on.
- The command and the pass count.
- Whether it was a regression test, and whether it failed before the fix.
- Remaining flake risk, or "None observed in N runs".

## Limits

- This skill does not decide whether a failing test is a bug or a bad test. Find
  out from the requirement, and say so when unsure.
- It does not change GitHub settings, dismiss code-scanning alerts, or merge.
  Those need owner approval.
