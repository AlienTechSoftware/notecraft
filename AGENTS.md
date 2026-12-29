# Agents contract: NoteCraft

Rules for AI agents working in this folder. The project-wide contract is one level up
(`p-NoteCraft/AGENTS.md`); this file adds what is specific to the code.

## Hard rule

- **NEVER use the workspace for work.**

## Shared agent workflow

- **Understand first.** Read the host contract and this file, inspect status and
  branch, then read relevant code, design docs, tests and existing work notes.
  State the issue and likely cause before changing code.
- **Test-driven feature work.** From version 0.0.7 onward, begin new UI
  behavior and user-facing features with explicit requirements and observable
  acceptance criteria. Write tests for those criteria before implementation,
  run them once to confirm the expected failure, then implement until they
  pass. Add regression tests for bug fixes whenever the behavior is testable.
  Finish with focused checks and the relevant broader quality gates.
- **Plan before implementation.** Share scope, acceptance criteria, likely
  files, risks and verification. For substantial work, include the estimate
  required by the host guide and wait for the owner's CHECKPOINT nod.
- **Track work.** NoteCraft planning, progress, decisions, handoffs and
  remaining work belong in the private host repo's `work/` folder. Add to
  existing notes without replacing another session's work. Keep public repo
  issues and pull requests clear enough for external review.
- **Managed checkout worktrees are prohibited for automated agents.** Do not
  create, use, move, lock or remove linked Git worktrees in these managed
  checkouts, and do not invoke a mode that creates one silently. Work in the
  normal repository folders. This rule applies to automated agents in the
  managed workspace only. External contributors may use their own forks,
  clones, branches and worktrees.
- **Branches and user work.** Follow the branch the owner names. Otherwise use
  one branch for one feature and keep one active branch at a time. Check status
  before switching. If Git reports a branch checked out elsewhere, stop,
  inspect and preserve that work, and report the path. Never force a checkout,
  delete a folder, reset, clean or stash unrelated changes. Stage only files
  changed for this task.
- **Branch names.** Form `<type>/<name>[/<id>]`. `<type>` is one of `feat fix docs
  test chore refactor perf ci build release`. `<name>` is short, lowercase and
  hyphenated. `<id>` is optional: an agent ID such as `agent-1`, or a GitHub ID.
  Examples: `release/0.0.10` (shared integration), `release/0.0.10/agent-1`,
  `feat/ocr/agent-3`, `fix/attachment-caret/mameen`. The `check-branch` hook warns
  on other prefixes; it does not refuse them.
- **Keep repositories distinct.** Planning and discussion belong in the
  private host; NoteCraft implementation and its design docs belong here.
  Other repositories in the workspace remain separate projects.
- **Quality and delivery.** For every sizable change, after the final edit and
  before claiming completion, run the relevant lint, link, build, and test
  checks. If a check fails, fix it and rerun the affected checks; if a check
  cannot run, say why and leave the result unverified. Report the exact commands
  and outcomes. Run the repository's relevant checks before committing as well.
  Commit substantial tested work in coherent chunks when authorized. Do not
  push, merge, publish or release without explicit authorization.
- **Completion and ready-to-test handoff.** Do not claim a change is done
  before finishing the relevant linting, build, focused tests, broader checks
  required by the change, self-test, and reflection. Review the result for
  correctness, regressions, and unfinished work. Only after all of these are
  complete may you state explicitly that it is **ready to test**, and you must
  include the exact checks and their results.
- **Never skip the gates.** Do not use `--no-verify` on commit or push, do not bypass or edit the hooks to get past them, and do not push while a gate is red. If a gate fails, find the cause and fix it, or stop and report it to the owner. A failing or flaky test is a failure, not something to push around. Re-run a flaky test only to diagnose it; the gate must pass before the push.
- **External contribution path.** Contributors may use their own fork or clone
  and submit a pull request to this repository. Pull requests are reviewed
  against the relevant design docs and tests; run `cargo xtask ci` and focused
  checks for changed behavior before requesting review.
- **Completion report.** State the branch, files changed, exact lint, link,
  build, and test commands with their results, commits, and remaining work. Do
  not report unverified work as complete.

## What this is

NoteCraft is an open-source note-taking and organization app, built to be user-friendly and cross-platform. Your notes are local files: keep them on your device and sync or back them up with the tools you choose. Notebooks, section groups, sections and pages are plain folders. See [`docs/architecture.md`](docs/architecture.md).

## Harmony, reuse and platforms

- Prioritize compatibility with established interaction patterns and
  conventions in related suite apps where they fit NoteCraft's requirements.
  Inspect available references and shared libraries before implementing a new
  capability. Prefer reusable shared code over one-off duplication when the
  dependency and repository boundaries allow it. Keep app-specific behavior at
  clear edges.
- Keep shared contracts and behavior platform-neutral while using useful native
  platform support through isolated implementations. Name platform-specific
  files `<feature>.<platform>.<extension>`: `.win.*` for Windows, `.mac.*` for
  macOS, `.lnx.*` for Linux. Platform placement, in this order: code shared with
  desktop uses `<feature>.android.<extension>` (or `<feature>.ios.<extension>` for
  code shared with iOS) next to the shared module; code used only on Android lives
  in `android/` with no suffix, and iOS-only code lives in `ios/` the same way.
  `.droid.*` is retired. Shared code stays in `crates/`; there is no `shared/`
  folder, and desktop code stays where it is until the owner approves a move. Rust
  must select these files explicitly through `cfg`-gated module wiring; the
  suffix alone does not select a file.
- **Union, not intersection.** NoteCraft does not reduce every platform to what they
  all share. Each platform branch uses what that platform does best, and a shared
  fallback is only for a platform with no specialized branch yet. Any missing
  feature says so in the UI; it is never silently dropped. The full rules are in
  [`SKILLS/nc-arch-x-plat/SKILL.md`](SKILLS/nc-arch-x-plat/SKILL.md).
- **One core, many product shells.** Desktop pointer, desktop touch, web demo, Android and iOS
  share one core and one notebook format. Each product is a thin UI shell plus its own final build.
  Core has no UI code. Android (Kotlin) and iOS (Swift / Objective-C) are shells in
  `mobile-ui/` and `ios/`, reached through a bridge contract, not `<feature>.<platform>` files in
  `crates/`. Mobile CI is not a required check and cannot block a desktop release. The full rules
  are in [`SKILLS/nc-arch-x-products/SKILL.md`](SKILLS/nc-arch-x-products/SKILL.md). The proposal is
  RFC 0001 (PR #878, not yet adopted).

## Bundled notebook and browser playground

- **The demo has one source of truth and one disposable test copy.** The
  authoritative authored content is under `docs/demo/scripts/content`; the
  checked-in, official generated release notebook is
  `docs/demo/DemoNotebook` (both `html` and `cmgfm`). Never hand-edit the
  generated notebook and never treat `my-notebooks/welcome-notebook` as the
  source. That folder is ignored, disposable test data. Refresh it from the
  official source with `cargo xtask demo-copy html --replace` or
  `cargo xtask demo-copy cmgfm --replace`; a build or test setup that uses it
  must replace it from `docs/demo/DemoNotebook` rather than accumulating edits
  in the copy. If the running app disagrees with the source, inspect the
  notebook path first.

- The Welcome notebook's authored content lives in `docs/demo/scripts/content`.
  `cargo xtask demo` generates `docs/demo/DemoNotebook`. The canonical
  `packaging/installation artifacts.md` contract
  defines how each platform bundles the generated User Assistance notebook and
  how the app refreshes its dedicated per-user Welcome folder at startup. The
  app replaces only `welcome-to-notecraft`; sibling user notebooks stay intact.
  Edit the authored content, regenerate the notebook, and use `cargo xtask demo-check`
  to confirm the checked-in bundle matches its source. Inspect Git status first
  and preserve unrelated edits to the source or generated notebook.
- **HARD RULE: `docs/demo/DemoNotebook/html` and
  `docs/demo/DemoNotebook/cmgfm` MUST remain identical in notebook structure,
  pages, languages, translations, metadata, links, assets and feature examples.
  The only permitted difference is the serialized page file format and its
  required format declaration.** At the same viewport, zoom, theme and app
  settings, both notebooks MUST render nearly pixel-for-pixel alike. Every
  demo or rendering change must pass
  `cargo xtask demo-check` and
  `cargo test -p notecraft-formats --test format_parity`, plus a visual
  side-by-side check at matching settings. The automated parity test compares
  page metadata, shared files and semantic page blocks; it does not compare
  rendered pixels, so record visual verification separately.
- The owner's OpenPlayground fork is checked out at `../openplayground` from
  this repository. Use it to inspect browser deployment and integration.
  `tools.yaml` currently identifies NoteCraft as slug `onenote`, builds from
  `AlienTechSoftware/notecraft` on the head channel, watches
  `docs/demo/DemoNotebook` among its rebuild paths, and applies
  `patches/onenote.yaml` for the web build. Regenerate the notebook after
  content changes so the watched output is current. For browser-only behavior,
  inspect the patch rules and coordinate changes in the OpenPlayground repo
  with the upstream NoteCraft source they target. Check status in both repos
  before editing; never push or publish without an explicit GO.

## Commands

```bash
cargo xtask ci              # the full gate
cargo test --workspace
cargo xtask screenshots     # rebuild docs/images
cargo xtask demo            # rebuild docs/demo/DemoNotebook from docs/demo/scripts/content

git config core.hooksPath .githooks   # once per clone: turn the hooks on
```

## Local skills

The reusable NoteCraft skills are stored under [`SKILLS/`](SKILLS). Use the smallest set that
covers the task. The skill files are the detailed references; this table is the inventory and
purpose summary.

| Skill | Level or role | Owns | Does not own / routes to |
|---|---|---|---|
| `nc-arch` | Level 1: architecture authority | System architecture, MVC boundaries, crate layering, ownership, data flow, and cross-platform constraints. | Does not define feature details or UI polish. Routes feature design to `nc-hl-design`. |
| `nc-arch-x-plat` | Architecture rule: platforms | Union, not intersection: each platform branch uses what that platform does best, `<feature>.<platform>.<ext>` files, `cfg`-gated wiring, and a visible note for anything missing. | Does not own a feature's design. Applies inside `nc-arch` and every feature that touches a platform service. |
| `nc-arch-x-products` | Architecture rule: products | One core, many product shells: core has no UI, one notebook format, the bridge contract for native UIs, divergence only in UI and final build, mobile cannot block desktop releases, offline-first packaging. | Does not own a platform's native branch (`nc-arch-x-plat`) or a feature's design. Proposal in RFC 0001, not yet adopted. |
| `nc-hl-design` | Level 2: design router | Feature scope, architecture handoff, state and data-flow design, decisions, risks, and acceptance criteria. | Does not replace `nc-arch` or implement MVC details. Routes the detailed design to the relevant specialist below. |
| `nc-design-artcraft-integration` | Design specialist: ArtCraft integration | Reuse and adapt established ArtCraft suite patterns, shared tools, and Android integration guidance while preserving NoteCraft product and architecture boundaries. | Does not override NoteCraft requirements, repository boundaries, licenses, or platform rules. |
| `nc-design-egui-integration` | Design specialist: egui integration | egui and winit input boundaries, semantic events, raw input adapters, clipboard behavior, and ArtCraft egui interaction patterns. | Does not own commands, product behavior, or platform service implementation. Consult `nc-design-controller` and `nc-arch-x-plat`. |
| `nc-design-controller` | MVC specialist: user actions | User actions and commands: which behaviour is a command, and which model, controller and view it touches. | Does not own product requirements or the editing history. Consult `nc-design-editor` for undo and redo. Review against the MVE proposal (`docs/rfc/ver.0.1.x/rfc-mve-v1-branching.md`, a draft) before recommending a new boundary. |
| `nc-design-editor` | Editing and history | Every change to page content reaches the editor, is recorded in its history, and can be undone and redone. | Does not own the stored form (`nc-dom-ser`) or the controls (`nc-uiux-controls`). |
| `nc-info-search` | Design reference: search | Today's plain scan, the planned hybrid search (keyword BM25 plus embeddings, merged by reciprocal rank fusion), and what is indexed. | Does not own the search box UI (`nc-uiux-features`) or product scope (`nc-prod`). |
| `nc-devx-docs` | Developer documentation | MSDN-level reference documentation, accuracy checked against the code, and the map of every document and skill. | Does not decide design or architecture, and does not own machine setup (`nc-devx`). |
| `nc-prod` | Product authority | Product requirements, non-negotiable behavior, local-file model, OneNote behavior, import, and format parity. | Does not design crate APIs or implement features. |
| `nc-dom-ser` | MVC specialist: DOM and persistence | HTML and CMGFM page model, DOM semantics, serialization, deserialization, asset references, round trips, and cross-format parity. | Does not own general architecture or UI styling. Consult with `nc-arch`; route feature design through `nc-hl-design`. |
| `nc-code-rust` | Implementation specialist | Rust code quality, error handling, logging, tests, linting, and maintainable crate implementation. | Does not decide product scope or architecture. Implements the approved design. |
| `nc-uiux-features` | MVC specialist: end-to-end feature view | Complete user-facing features spanning ribbon, page content, storage integration, persistence, accessibility, and regression tests. | Does not redefine storage or format semantics. Consult `nc-dom-ser` and `nc-arch` when those boundaries are crossed. |
| `nc-uiux-controls` | MVC specialist: interaction controls | Buttons, menus, hit targets, hover states, keyboard behavior, object selection, and dragging. | Does not own dialog theming, DOM persistence, or product scope. Consult `nc-uiux-z-order` when surfaces overlap or compete for pointer input. |
| `nc-uiux-keys` | MVC specialist: keyboard and pointer navigation | Moving into and out of page objects (code blocks, math, tables, images, diagrams) and between blocks: arrows, Page Up and Down, Home, End, and a single click to edit. | Does not own control hit targets (`nc-uiux-controls`) or the editing history (`nc-design-editor`). |
| `nc-uiux-dialogs` | MVC specialist: dialog view | Themed modal dialogs, confirmations, progress surfaces, privacy prompts, recovery prompts, and error states. | Does not own command behavior or persistence. Consult `nc-uiux-controls` for interaction details and `nc-uiux-z-order` for layer priority, modality, and focus. |
| `nc-uiux-bidi` | MVC specialist: text interaction | Bidirectional text, RTL controls, caret placement, selection, mixed-script behavior, and mirrored layout. | Does not own general editor serialization. Consult `nc-dom-ser` for persisted page representation. |
| `nc-uiux-i18n` | UI foundation specialist | Interface string extraction, locale catalogs, language preference, translation fallback, coverage audits, and localization verification using ArtCraft conventions. | Does not own notebook content translation or RTL interaction/mirroring. Consult `nc-uiux-bidi` for RTL behavior and `nc-ua` for localized help and demo content. |
| `nc-themes` | UI foundation specialist | Theme tokens, contrast, borders, typography, state colors, modal surfaces, and visual regression checks. | Does not own individual feature behavior or dialog flow. |
| `nc-uiux-drawing` | MVC specialist: ink | Handwriting, drawing tools, stylus pressure, ink selection, and OneNote-compatible drawing workflows. | Does not own page serialization or theme tokens. Consult `nc-dom-ser` for stored ink and `nc-themes` for colours. Apply `nc-uiux-z-order` whenever ink, page content, or controls overlap. |
| `nc-uiux-z-order` | MVC specialist: visual and interaction priority | Visual stacking, pointer ownership, modality, focus, and hit testing across page content, ink, controls, dialogs, and overlays. | Does not own individual control, dialog, drawing, or page-serialization behavior. Routes details to `nc-uiux-controls`, `nc-uiux-dialogs`, `nc-uiux-drawing`, and `nc-dom-ser`. |
| `nc-uiux-icons` | UI foundation specialist | Licensed icon selection, local asset integration, semantic mapping, accessibility, and icon-state consistency. | Does not own Windows Shell asset extraction or page serialization. Consult `nc-dom-ser` and `nc-themes` where applicable. |
| `nc-uiux-testing` | UI automation and visual verification specialist | NoteCraft UI automation, semantic interaction tests, headless and real-window screenshot capture, visual assertions, accessibility-test integration, platform automation boundaries, and test evidence. | Does not own product documentation or demo content. Routes User Assistance assets and public screenshot selection to `nc-ua`; routes release acceptance evidence to `nc-release-signoff`. |
| `nc-runtime-diagnostics` | Runtime diagnostics specialist | Local application logs, telemetry sessions, settings and diagnostic paths, session correlation, event schemas, redaction, export/clear behavior, and troubleshooting evidence. | Does not set product privacy policy, implement logging, or own CI/machine setup. Routes privacy decisions to `nc-prod`, Rust implementation to `nc-code-rust`, architecture to `nc-arch`, and developer environment issues to `nc-devx`. |
| `nc-info-ocr` | Design reference: image text | Traditional OCR of printed text in pictures (companion text, line boxes, search hits) and AI image descriptions for alt text; engines, models, licences, status and open decisions. | Does not own the search index (`nc-info-search`) or product scope (`nc-prod`). Read before changing the OCR crate, its companion files, or the description path. |
| `nc-ua` | Product coverage specialist | User assistance, product coverage, multilingual demo content, generated outputs, scratch copies, public documentation screenshots, and demo-notebook consistency. | Does not own screenshot capture mechanics or UI automation. Consumes `nc-uiux-testing` and does not replace implementation or design skills. |
| `nc-release-signoff` | Release gate | Versioning, demo parity, tests, lint, packaging, installers, assets, and release evidence. | Does not implement features or waive failing gates. |
| `nc-devx` | Developer experience | Machine setup and its check scripts, the quality levels L0 to L4, git hooks, coverage, the PII scanner, and the daily workflow. | Does not decide product or architecture. Owns how work is checked, not what is built. |

Use the smallest set that covers the work, in this order when the change is substantial:
`nc-arch` -> `nc-hl-design` -> the relevant MVC or UI specialist -> `nc-code-rust`.
When a change integrates with ArtCraft conventions or tooling, also consult
`nc-design-artcraft-integration`. When it crosses egui, eframe, winit, or raw input
boundaries, consult `nc-design-egui-integration`.
Add `nc-prod` when product requirements are involved, `nc-dom-ser` when page or DOM
representation is involved, `nc-runtime-diagnostics` when logs, telemetry, sessions, or
runtime evidence are involved, and `nc-release-signoff` for release work. `nc-ua` owns the
user-facing coverage map, but it does not replace the implementation or design skills.
Apply `nc-uiux-z-order` to UI work involving overlapping surfaces, overlays, layered content,
hit-test priority, modal blocking, or focus priority.

## Quality levels

Each level includes the ones before it. The detail, with every check, is in
[`SKILLS/nc-devx/SKILL.md`](SKILLS/nc-devx/SKILL.md#quality-levels).

| Level | When | What runs |
|---|---|---|
| **L0** | After each task | `cargo fmt`, clippy and tests for the crates changed |
| **L1** | Before a commit (pre-commit and commit-msg hooks) | `cargo xtask check-branch` (not on `main`, branch prefix, nothing stray or huge staged, warns when behind `origin/main`), `cargo xtask fmt-staged` (formatting of the staged files only, without `vendor/`); subject `type(scope): what`. PII, layers, assets, docs, text run in CI |
| **L2** | Before a push | The `.githooks/pre-push` hook runs the fast checks: branch current with `origin/main`, PII against `origin/main`, formatting of the files the branch changes, without `vendor/` (`cargo xtask fmt-pushed`). The full gate runs in CI; `cargo xtask pre-push` runs it locally first. Merge commits are allowed. |
| **L3** | Pull request (CI) | The full gate on Linux, Windows, and macOS, branch name check, coverage compared per platform (warns, never blocks), the pull request template's checklist |
| **L4** | Release | `nc-release-signoff`; by hand today, automation planned, starting with the installer smoke test |

Coverage runs on demand (`cargo xtask coverage`) and in CI on pull requests, not in a hook:
it takes minutes.

## Runtime environments and local diagnostics

NoteCraft has three supported build environments:

- `debug`: local development and test builds; verbose local diagnostics are enabled by default.
- `release`: optimized distributable builds.
- `production`: the installed release binary running from the production install folder.

The app has five local collection levels, in this order: `None`, `Usage`, `Warning`, `Error`,
and `Debug`. `None` is the default for release and production unless the user chooses another
level. `Debug` is the default for debug builds. Collection is local only; NoteCraft does not
upload logs or telemetry automatically.

Diagnostic paths depend on the active settings file, not just the build profile. In a development
checkout, the app normally selects `local/settings.toml`; `notecraft.log` and the `telemetry`
directory are siblings there. The Options page's Folder value is the telemetry directory, not
`notecraft.log`. An installed Windows build normally selects `%APPDATA%\\NoteCraft\\settings.toml`,
with both diagnostics beside it. `NOTECRAFT_SETTINGS` overrides the default, and a release binary
launched from a development checkout may still use `local/settings.toml`. See
[`SKILLS/nc-runtime-diagnostics/references/paths-and-files.md`](SKILLS/nc-runtime-diagnostics/references/paths-and-files.md).
The first-run privacy dialog is an in-app themed modal and persists the user's choice in the
active settings file.

## Rules

- **Layers.** A crate depends only on lower layers. `cargo xtask layers` enforces it. Only
  `ui-egui` and the apps may use egui, eframe, winit or rfd.
- **Never crash.** No `unwrap`, `expect`, `panic`, `todo`, `unimplemented` or `unreachable`
  outside tests; the lints deny them. No `unsafe`.
- **Everything is a command.** A new user action is a `CommandSpec` in the engine, with a test.
  Refresh `docs/commands.md` with `UPDATE_DOCS=1 cargo test -p notecraft-engine commands_doc`.
- **UI tests** follow the method in [`docs/testing.md`](docs/testing.md): paired comparisons
  and the control channel. Do not commit golden images.
- **HARD RULE: no mocks. Prefer test data.** Test with the real code and real or checked-in
  test data: sample notebooks, fixture files, real temporary folders, recorded inputs. Do not
  add mocks, stubs, fakes or spies for code we own, and do not replace a dependency with a
  double to make a test easier to write. Build the test data instead.
  - **Clipboard exemption (the only one).** The system clipboard may be replaced by a test double, for Windows first, and the double lives only in the test folder (`crates/*/tests/`). It is an exemption from the no-mock rule, not permission to change the product:
    - Product code gets no test hook of any kind: no `cfg(test)` branch, no feature flag for tests, no setter or injected backend that exists only for tests.
    - A test may use the double only where the product code already reaches the clipboard through a boundary that is there for the app itself. Where there is no such boundary, the test uses the real clipboard and runs alone, as a single-threaded test binary.
    - Every other platform service stays unmocked until it gets its own exemption here.
    - No test reads or writes the real clipboard. Copy and paste tests use the in-memory double, and read what was copied from it.
  - **Isolation.** A test owns its state. Tests must not share the system clipboard, the
    environment, the working directory or a fixed folder. A test that cannot be isolated says so
    and runs alone.
- **Themes.** The UI uses theme tokens only. Contrast tests must pass for all 12 themes.
- **Assets.** Every file in `assets/` or `docs/images/` needs a row in `ATTRIBUTION.md`.
- **Text style.** Plain ASCII, no em dashes, short sentences. `cargo xtask text` checks it.
- **Product language.** Describe NoteCraft in its own terms. The approved tagline is "An
  open-source note-taking and organization app, built to be user-friendly and cross-platform."
  The approved short description is "NoteCraft is an open-source note-taking and organization
  app that keeps your notebooks, sections and pages tidy and easy to find, built to be
  user-friendly and to work the same across platforms." Both live in `i18n/` as `product.tagline`
  and `product.short_description`. Do not name competing products or their
  companies in user-facing text: the UI, docs, READMEs, the website, release notes, store
  listings, and issue and pull request text. Do not call NoteCraft a recreation, clone or
  alternative of another product, and do not compare it to one. A name may appear only where it
  describes a real function, such as importing `.one` files, a file format, a platform API or a
  published specification, or in a licence, attribution, copyright or trademark notice.
- **Honesty.** Mark what is verified and what is assumed. Do not claim coverage, platform
  support or licences that were not checked. Keep `docs/gaps.md` true.
- **Personal data.** No owner name, email or real notebook names in tracked files. Never copy
  the owner's `.one` files into the repository.
- **Clean room.** Use only Microsoft's published specifications for the `.one` format.
- **Versions.** The version on `main` matches the latest release. The `Nightly release` workflow takes the next patch number each night, lands the version bump on `main` through a pull request from the nightly GitHub App, merged once CI is green like any other change, and tags the merged commit (rule changed by the owner; the 2026-11-12 "never pushes to main" rule is withdrawn; see PR #421 and [`docs/releasing.md`](docs/releasing.md)). Any other change happens only when the owner says so, in words, for that change. No agent bumps it, runs `cargo xtask version set`, tags a release or starts a release with a version override on its own judgement, and an earlier approval does not cover the next bump. Semantic versioning, `MAJOR.MINOR.PATCH`, as the sibling Craft apps do. Still 0.x. A patch (0.1.0 to 0.1.1) is bug fixes only, or a rebuild after a packaging or workflow fix, and never changes the folder format. A minor (0.1.x to 0.2.0) adds features or changes behaviour, and resets the patch to 0. A pre-release adds a tag, `0.2.0-rc.1`. The version lives only in `[workspace.package]`; change it with `cargo xtask version set`. Tags are `v<version>`. Details in [`docs/releasing.md`](docs/releasing.md).
- **Page model.** Read [`docs/dom_serialization/page-model.md`](docs/dom_serialization/page-model.md) before changing how a page is stored, edited on screen or shown as code. The page file names everything the page owns, and what the window shows and what the folder holds must never disagree. A new kind of page content is named in the page file, has a reader and writer in `notecraft_formats`, appears in the code view's list and has a round-trip test.
- **Page representation changes.** Apply [`SKILLS/nc-dom-ser/SKILL.md`](SKILLS/nc-dom-ser/SKILL.md) for changes crossing the page model, HTML/CMGFM, rendering, storage, or editor. `cargo xtask ci` must keep the cross-format and whole-demo parity checks green.
- **One feature at a time.** One feature, one branch. Do not start a second branch, or work on a second feature, unless the owner asks for more than one. A request that arrives while a branch is open is answered or written down and waits; it does not start another branch. Land the branch before the next one begins: update it from `origin/main`, run `cargo xtask ci`, check out `main`, pull it, and integrate it. Merge commits are allowed when they preserve useful integration provenance. The owner says when to push. Delete the branch once it is merged.
- **Git.** Do not commit, push or publish without explicit permission.
- **Hooks.** [`.githooks/pre-commit`](.githooks/pre-commit) runs quality level L1 (the branch
  check and formatting of the staged files only), a few seconds, and
  [`.githooks/commit-msg`](.githooks/commit-msg) checks the subject line.
  [`.githooks/pre-push`](.githooks/pre-push) runs the fast L2 checks (branch freshness, PII,
  formatting of the changed files) before Git opens the remote transport; `cargo xtask
  pre-push` runs the full gate locally first, if you want it. CI records per-phase timings
  because total duration varies by platform, machine and cache. See
  [`docs/devx-performance.md`](docs/devx-performance.md). Git does not pick up a tracked hooks
  folder by itself, so each clone needs the `core.hooksPath` line above once. The hooks check
  only what is staged (commit) or what the branch changes (push), so another session's
  half-written file cannot stop your commit or push; `--no-verify` is the way through a check
  that fails on work that is not yours, and it is not a thing to reach for otherwise.
- **Installs and downloads** (for example `cargo-llvm-cov`) need explicit permission.
