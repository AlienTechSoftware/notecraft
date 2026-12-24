# Developer workflow timing

NoteCraft measures the time spent in its build and test gates so a slower developer workflow is
visible. This is a timing benchmark of the real validation commands, not a microbenchmark of app
code.

## Commands and measurements

`cargo xtask pre-push` runs PII and the full `cargo xtask ci` gate locally, if you want the
same gate before pushing. The pre-push hook itself runs only the fast checks: branch freshness,
PII, and formatting of the changed files. `cargo xtask ci` records the duration of each phase, including separate
workspace and UI phases. Only tests that need the shared pixel renderer take its lock. `cargo xtask test` records those two test phases. The Linux, Windows, and
macOS CI build/test jobs wrap their instrumented `cargo test --workspace --no-run` (the build) and
`cargo test --workspace` (the run) and add their durations to the GitHub Actions summary. Each
part of a platform's tests keeps its own history.

For another command, use:

```text
cargo xtask devx-time PHASE -- COMMAND [ARGS...]
```

For example, `cargo xtask devx-time build -- cargo build --workspace --locked` measures a
workspace build.

## Measuring desktop CI

Measure the elapsed time from workflow creation through completion. Compare full runs of
the same event, listing cancellations, reruns, queue delays and prose-only runs separately.
Use the step times and Cargo timing artifacts to distinguish a cold cache from slower tests.
Do not add the durations of concurrent jobs to estimate elapsed time.

The Windows default-feature check runs on the existing Windows voice runner while the
instrumented tests build. Its compilation report is in `cargo-timings-windows-check-<attempt>`.
On macOS it runs in `build/test (macos, ui)`. The instrumented builds are in
`cargo-timings-<platform>-<part>-<attempt>`.

The slowest job sets the time of a full run, so compare the slowest job of each run, not the
median of each job, and count every job, the voice jobs included. To even the parts out, move
tenths of the UI suite between them in the `ci.yml` matrix. Hosted macOS jobs sometimes wait five
or ten minutes for a runner (26 of 166 jobs sampled in December 2026), and each further macOS job
is one more chance of that wait.

A job's Rust cache is saved only when `Cargo.lock`, the toolchain or the cache key changes. When
a job starts to build something new, change its key as well, or every run compiles that part again.

The coverage build and test commands share [.github/scripts/ci-test.sh](../.github/scripts/ci-test.sh).
Only those commands use [the test profile overrides](../.github/ci-test.toml). Local development
and release builds keep the workspace profiles.

To check a speed change, compare the same suite and feature selection on each platform.
Count passed and ignored tests by name, including doc tests. Download the three
`coverage-<platform>` artifacts and compare the source files and covered and total lines in
`coverage-summary.json`. A higher percentage can hide missing files. The advisory 80 percent
floor alone cannot establish equivalent coverage.

## Local history and privacy

Local records are written to the ignored file `target/devx/timings.jsonl`. They include the task,
phase names, elapsed milliseconds, success state, operating system, Rust compiler version, and a
timestamp. They do not include a machine name, user name, branch name, notebook path, or note
content. The app's runtime telemetry is separate. Local timing records are never uploaded.

CI keeps a separate timing history in the GitHub Actions cache, keyed by platform and the Rust
toolchain file. Successful `main` build/test jobs add samples. Pull request jobs restore that
history, report timings and warnings, and do not save their samples. This keeps local computer
measurements out of GitHub while allowing the hosted runners to compare like with like.

## Warning policy

Comparisons use only successful samples for the same task, platform, and Rust compiler version.
At least three prior samples are required. The reference is the slowest of the latest five
successful samples, which reduces warnings from variable runner load. A phase warns only when it
takes more than 25 percent and at least 30 seconds longer than that reference. Warnings appear in
the console, and in CI as an annotation and summary entry. They never fail a build or test gate.

The first runs on a new machine or runner have no baseline. CI timing history also starts empty
when this feature is first enabled and warms as successful `main` runs populate the cache.
