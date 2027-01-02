# Testing NoteCraft

Last reviewed: 2026-11-12.

Quality is not negotiable here, so the project is tested on several levels. The UI testing
follows the method of the other Craft apps: no committed golden pictures, paired comparisons
rendered by the same renderer on the same machine, and a control channel that drives the real
window. Run everything the way the gate does:

```bash
cargo xtask ci
```

CI runs more than `cargo xtask ci`. The CI-only checks are the `cargo deny` dependency
policy, `cargo xtask check-branch`, the PII scan, the script self-tests (CI retry policy,
nightly version selection, macOS notarization handling, moderation pattern check), clippy
with the voice feature, the Android clippy job, and the coverage floor. A green local
gate does not promise a green pull request.

The dependency policy in `deny.toml` is checked by CI's `deny` job, not by `cargo xtask ci`. Run it
locally with the pinned tool:

```bash
cargo install cargo-deny --locked --version 0.20.2
cargo deny --locked check advisories licenses bans sources
```

That runs, in order: `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, the layer check, the asset attribution check, the documentation
link check, the text style check, the check that every packaging check expects the Welcome
notebook's real number of languages, and the check that the Welcome notebook in
`docs/demo/DemoNotebook` is current with its content. The default `cargo xtask demo` generates
both formats. Use `cargo xtask demo html` or `cargo xtask demo cmgfm` to generate one format,
or `cargo xtask demo both` to request both explicitly. Each can be run alone:
`cargo xtask fmt|clippy|test|layers|assets|docs|text|language-count|demo-check`.

## What is tested, and how

| Level | Where | What it proves |
|---|---|---|
| Unit tests | in each crate (`#[cfg(test)]`) | Pure logic: names, slugs, Markdown and HTML conversion, TeX parsing and layout, settings, ids, time, themes, the control transport. |
| Page representation parity | `crates/formats/src/render.rs`, `crates/formats/src/boxes.rs`, `crates/formats/tests/format_parity.rs` | Block and inline-markup round trips, box layout round trips, and semantic equality for every page in the complete HTML and CMGFM demo notebooks. This is a required gate against the two serializations drifting apart. |
| Store tests | `crates/store` | The folder format on a real temporary folder: creating nodes, the format cascade, deep nesting, unusual titles, both formats, attachments, search, the checker. |
| Engine tests | `crates/engine` | Every command through the registry, a full workflow with commands only, path confinement, and `hostile_params_never_panic`. |
| Command line tests | `apps/notecraft-cli` | A whole session through the command line, and error paths. |
| Install provisioning tests | `apps/notecraft-setup` | Creates or replaces only the managed Welcome notebook, keeps sibling user notebooks unchanged, rejects incomplete payloads before replacing an existing copy, and refreshes a deleted copy on the next launch. |
| Install payload checks | `packaging/*`, `.github/web-build`, `android/test.sh` and `android/src/welcome.rs` tests | Windows, Linux, macOS, Android and browser payloads include both generated formats and every language folder; release page version and archive checks guard the website bundle. Each check states the language count, and `cargo xtask language-count` (part of `cargo xtask ci`) fails when any of them differs from the folders in `docs/demo/DemoNotebook`. |
| MCP tests | `crates/mcp` | The protocol lifecycle over a pipe, the tool list and its schemas, a notebook made, written, searched and checked through the tools, and the errors a tool reports instead of failing. |
| MCP reconnect tests | `crates/ui-egui/tests/mcp_reconnect.rs` | The MCP client against the real window in a process of its own: an idle connection the window dropped, a window started again with a new key, a window that stops before it answers, and a window that is gone. |
| UI behaviour tests | `crates/ui-egui/tests/ui.rs` | The real window, driven headlessly through the control methods: open a page, toolbar buttons, dialogs, default format, theme, restart with the saved theme, a real TCP control connection, accessibility labels. |
| Note window tests | `crates/ui-egui/src/windows.rs` | Closing and updating with several windows open, and control requests answered while no window is drawn. |
| Pixel tests | `crates/ui-egui/tests/ui.rs` | Rendered pixels have the theme's colours for all 12 themes; display math leaves ink where it should. |
| Icon tests | `crates/ui-egui/tests/icons_visual.rs` | Each code-drawn icon is rendered twice by the same renderer and compared; the pairs must match exactly, and negative controls prove the comparison can fail. |
| Repository gates | `xtask` | Layering, asset attribution, links in documents, no byte order marks, plain punctuation. |

## Update tests (run.cmd)

Test the update flow without publishing anything. `run.cmd` (see its header) takes these flags:

- `run.cmd --new-version 0.0.14` shows a newer version in Options and starts the card. No download.
- `run.cmd --set-version 0.0.8` runs the real update check as if the installed copy were 0.0.8.
  Nothing is saved, so the next start is the real version again.
- `run.cmd --set-version 0.0.9 --update-from <folder>` offers the installer in `<folder>` (with a
  `SHA256SUMS.txt` beside it) instead of GitHub. The installer must be signed like the installed copy.

A development run hands these flags to the installed copy in Program Files, which is where the
install is tested. Headless tests cover the version rules, the checksum refusals, the macOS route,
and the card's decision. See `crates/ui-egui/src/update_card/mod.rs`.

## Why no golden pictures

A stored reference image breaks when a GPU, a driver or a font changes, and then people
regenerate it without looking. Instead, a test renders the thing under test and a reference
built in a different way in the same run, and compares them. Anything that differs by one pixel
fails, and a negative control (a deliberately wrong input) must fail too, so a broken
comparison cannot pass silently. Nothing is committed that depends on one machine.

## Looking at the window

The canonical UI automation and screenshot workflow is [`nc-uiux-testing`](../SKILLS/nc-uiux-testing/SKILL.md).
This document keeps the repository testing overview; read the skill for capture modes,
visual evidence rules, and platform automation boundaries.

Tests are not a substitute for looking.

- **Review captures.** Set `NOTECRAFT_UI_VISUAL_DIR` to a folder and run
  `cargo test -p notecraft-ui-egui --test ui`. The tests write PNGs there. Open them.
- **Scripted shots.** `ui_shot` renders any state off screen from a JSON-lines script, see
  [`control-protocol.md`](control-protocol.md). `cargo xtask screenshots` rebuilds the pictures
  used in the README from `scripts/readme-screens.jsonl`.
- **The running app.** `runpoc.cmd demo` opens the app on sample notebooks. With `--control 0`
  a tool can call `ui.screenshot` on the real window.

The tests render with egui's bundled fonts, so they do not depend on installed fonts.

The native OneNote notebook-import tests cover attachment bytes, partial import reporting,
unsupported sections, supported source choices and the no-empty-notebook error:
`cargo test -p notecraft-import --lib notebook::tests`.

## Hostile input

Code that reads files, parameters or user text is written to survive junk:

- Markdown, HTML and TeX parsers are run on empty text, unclosed markers, deeply nested
  markers, control characters and very long input.
- `hostile_params_never_panic` runs every engine command with empty, huge, traversal (`..`)
  and absolute-path parameters, and checks that nothing panics and nothing outside the
  notebooks folder is touched.
- The control channel refuses a wrong key, junk and over-long lines.
- Page and attachment sizes are capped; recursion depth is capped.

## Coverage

Coverage needs `cargo-llvm-cov`, which is not installed by default (installing it needs
the maintainer's permission):

```bash
rustup component add llvm-tools
cargo install cargo-llvm-cov --locked
cargo xtask coverage            # measure, and compare with docs/coverage.json
cargo xtask coverage --update   # measure, and make this run the new baseline
cargo xtask coverage --check-floor  # check the existing report against 80% line coverage
```

Semantic UI tests run in parallel. Tests that assert rendered pixels hold the shared renderer for
their full duration, so concurrent UI tests do not interfere with screenshots. The instrumented
CI run uses the same isolation. The baseline is [`coverage.json`](coverage.json), one entry per platform: the total line,
function and region coverage, line coverage per crate, and when and with what it was
measured. It covers the workspace without `xtask`. A run is compared with its own platform
only, because code for one platform counts only where it is built. `--update` writes the
current platform and keeps the others. `badges` holds the README figures, with "not measured"
for a platform that has no baseline yet. CI measures Linux, Windows and macOS.

Baseline drops of more than 0.5 points remain warnings. CI reads the baseline from the
base commit of the pull request, merge queue entry or push, not from the change itself,
so lowering `coverage.json` in a pull request does not silence its own warning; a local
run compares with the working copy. The **Coverage floor** job attaches
each platform's report and shows its coverage table in the run summary. The check in
[`ci.yml`](../.github/workflows/ci.yml) requires valid reports and at least 80% total line
coverage on each platform for code changes. It stands apart from the existing required
`CI` check during rollout so hosted measurements can be reviewed before requiring it for
merges. A trusted push to main with low or unavailable coverage files or updates a bug
via the [coverage backstop](../.github/workflows/coverage-backstop.yml).

Coverage rebuilds the workspace with instrumentation and runs outside `cargo xtask ci`
and the pre-push hook.

CI restores the Rust dependency cache for the instrumented build. The cache also keeps the build of
`vendor/` ([`vendored-build.sh`](../.github/scripts/vendored-build.sh)), so egui and the crates above
it do not compile again until `vendor/`, `Cargo.lock` or the toolchain changes. Only `main` saves it,
and only when everything in it was built.

CI downloads the platform binary for the pinned `cargo-llvm-cov` release. It verifies the archive
checksum and tool version. On each platform the build/test jobs' one instrumented run of the
workspace tests is also the coverage run: it includes the UI suite, doc tests and the voice feature.
Each job uploads its counters and coverage maps, and the Coverage floor job joins them into one
report per platform ([`coverage-parts.sh`](../.github/scripts/coverage-parts.sh)). Before it uploads,
a job checks that the packed data gives the same report as its test programs. `xtask` is left out of
the report by file name. There is no second test run for coverage.

Dependencies are built without debug information in these jobs only
([`ci-test.toml`](../.github/ci-test.toml)), which keeps the cache small. A backtrace from CI names
their functions but not their lines. Local builds and the workspace's own crates keep both.

When a change raises coverage, run `--update` in the same pull request, so the new figure
lands with the code that earned it and git keeps the history.

## Developer workflow timings

`cargo xtask ci` records local timings for each validation phase, and `cargo xtask test`
records its workspace and UI test phases. The build/test jobs also report their measured build
and test command times in CI summaries. Local timing history stays in ignored `target/`; hosted
history is kept in a platform-specific GitHub Actions cache. Warnings compare with recent
successful runs on the same platform and Rust toolchain, and never fail a gate. See
[`devx-performance.md`](devx-performance.md) for the data fields and thresholds.

The desktop build/test lanes and the tagged Linux lane also attach Cargo timing HTML for
build and test compilation. Compare it with the workflow steps to distinguish compilation
and linking from test execution. The website workflow times source patches, host tests,
Trunk and `wasm-opt` separately.

Hosted Linux lanes use the tracked [dependency setup script](../.github/scripts/linux-deps.sh).
It reports the runner image and packages already present. The build profile selects compile
dependencies. Test and voice profiles include GPU runtime libraries, and packaging adds
its archive and installer tools. The setup installs missing packages with bounded network
retries and timeouts.

## Large notebooks

`crates/ui-egui/examples/large_notebooks.rs` measures the real window, without a screen, over a
notebooks folder of 1,000, 10,000 or 100,000 pages:

```text
cargo run --release -p notecraft-ui-egui --example large_notebooks -- make DIR 10000
cargo run --release -p notecraft-ui-egui --example large_notebooks -- measure DIR 5
```

`make` writes the same folder every time. `measure` prints the milliseconds of each action, the
processor time an idle window uses and the most memory held. `clicks` presses every control it can
reach once, and `replay` presses a list of them again, to compare two versions. Some controls open a
file dialog or a web page: run those two where neither can be reached, on a copy.

It is not part of CI: times on shared machines say too little. What must not grow with a notebook
is tested by counting instead, such as files read and rows drawn
(`crates/ui-egui/src/app/large_notebook_tests.rs`, `crates/engine/tests/tree_refresh.rs`).

## Continuous integration

[`ci.yml`](../.github/workflows/ci.yml) runs formatting and static checks on every PR. The required `CI` and `Coverage floor` checks still report. PRs limited to prose or the two release entry points (`.github/workflows/nightly-release.yml` and `.github/workflows/release.yml`) skip the Rust build, test, clippy, voice, and coverage jobs. This exception does not cover changes to CI, packaging, build or test inputs, or unknown paths. Pushes to `main`, merge groups, and manually dispatched CI always run the full suite.

In a full run, each platform builds the workspace with coverage instrumentation and
`notecraft/voice` enabled, and runs every test once in that build. The Windows voice job also
checks the default-feature workspace in parallel with the instrumented build. macOS checks defaults
in its `ui` part and Linux checks them in workspace clippy. The test runner has eight threads.
Pixel tests still take the shared renderer lock.

- **A platform's tests run in parallel parts.** The matrix in `ci.yml` names the parts and gives
  each a share of the UI suite (`crates/ui-egui/tests/ui.rs`) in tenths, because that suite takes
  longer than all other tests together. Windows also splits the other tests into `lib` (library
  unit tests) and `rest`. [`ci-test.sh`](../.github/scripts/ci-test.sh) says what each part runs.
  The static checks run [`test-ci-parts.sh`](../.github/scripts/test-ci-parts.sh). It asks
  `ci-test.sh` for the commands of each part and compares their targets with cargo's own list, so
  a test that no part runs, or that two parts run, fails there. It cannot tell that a selected test
  really ran: compare the counts in the job logs when the parts change.

- **Prose-only pull requests skip the Rust jobs.** When every changed path is top-level
  Markdown, `SKILLS/`, `work/`, or `docs/` other than the files tests read (`docs/demo/`,
  `docs/commands.md`, `docs/coverage.json`), the build, test, clippy and voice jobs are
  skipped. fmt and the static checks (links, text style, PII) still run. Pushes to main always
  run everything. The `CI` status job fails if the change filter itself fails, so a skip can
  never pass by accident.
- **UI tests wait by the clock, not by counting sleeps.** `settle` in
  `crates/ui-egui/tests/ui.rs` gives background work half a second measured with a clock. The
  hosted macOS runners can take 100 ms for a 20 ms sleep. Step up to four immediate repaints
  without sleeping, then yield between polls. Two quiet frames must span 40 ms unless the
  deadline expires.
- **`settle` waits for work, not for timers.** It waits while the window polls for background
  work (a repaint due within 100 ms: a page opening, a save, a printout), asked for a repaint
  at once, or has a picture still loading. A repaint asked for later is a timer (autosave's
  countdown, a retry in a second) and is not waited for, and unsaved changes alone are not work
  until autosave starts the save. A test that reads the saved file, or the status a save
  leaves, calls `settle_saved`, which waits until nothing is unsaved. Waiting for timers held
  four settles in ten to the full half second; measured on 4 cores with 4 test threads, the UI
  suite went from 450 s to 308 s (issue #397).
- **UI tests share one offscreen GPU device per test binary** (`tests/support/gui.rs`), as the
  icon tests do. Each window still gets its own renderer and textures.
- **Independent matrix scenarios are separate tests.** The formatting-shortcut matrix runs
  every format, style and modifier combination in the light theme, and bold in the dark theme
  (the theme changes colours, not which words a shortcut marks): 14 cases, each with its own real temporary
  notebook, settings and harness. The test runner can schedule them across workers, and a
  failure names its exact combination. The scenario assertions and background waits stay
  the same. The existing `formatting_shortcuts_match_ribbon` filter still runs the full matrix.

## Clipboard in tests

No test reads or writes the system clipboard. The app takes its clipboard as a boundary (see
[ADR 0001](rfc/uiux/0001-clipboard-boundary.md)), and the UI tests give it an in-memory clipboard from
`crates/ui-egui/tests/support/clipboard.rs`. That double is the one mock the rules allow (see
`AGENTS.md`). Copies are read from it, and the UI suite runs in parallel.

## What is not tested yet

- Keyboard editing inside the text area (that behaviour is egui's).
- The OS file-drop event itself (the attach command is tested).
- macOS and Linux: the code avoids OS features, but it has only been built and run on Windows.
- Real cloud sync, beyond the one OneDrive test recorded in the prototype's README.
- Long documents and very large attachments.

For focused serialization and editor checks, see [Literal text regression checks](testing-literal-text.md).
