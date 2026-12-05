---
name: nc-devx-docs
description: Owns NoteCraft's developer documentation: accurate, MSDN-level reference for the repo, its crates, commands and formats, kept in step with the code. Knows where every architecture and design skill and document lives, and routes questions to them.
license: MIT
metadata:
  version: "0.1.20261205"
  related_skills: [nc-arch, nc-arch-x-plat, nc-design-editor, nc-dom-ser, nc-hl-design, nc-devx, nc-code-rust, nc-release-signoff]
---

# nc-devx-docs: NoteCraft developer documentation

## Job to be done

Keep NoteCraft's developer documentation exact. A reader who has never seen the repo should be able to
find a fact, check it against the code, and act on it without asking anyone. Documentation that
disagrees with the code is a defect, the same as a failing test.

## The standard: MSDN level

Write reference documentation the way Microsoft Learn documents an API:

- **Summary first.** One or two sentences: what it is, and what it is for.
- **Remarks.** Behaviour, limits, ordering, and the reasons for non-obvious choices.
- **Parameters, fields and outputs.** Every one, with its type, unit and valid range.
- **Errors.** Every error a caller can see, and what the caller should do.
- **Examples.** At least one example that runs, with its expected output.
- **See also.** Links to the related page, skill or RFC, by relative path.

Every factual claim must point at its source: a file and line (`crates/onenote/src/one.rs:409`), a
command, or a test name. A claim with no source is not allowed to stay in the document.

## Accuracy rules

1. **Verify before writing.** Read the code the document describes. Do not copy claims from older
   documents, from memory, or from a PR description.
2. **Name what is not built.** Say "planned", "proposed" or "not yet implemented" in the text itself. A
   proposal written in the present tense reads as a fact.
3. **Date the status.** Put "Status as of YYYY-MM-DD" on any document that describes progress.
4. **Keep one source of truth.** If two documents describe the same thing, one links to the other and
   does not repeat the facts.
5. **Relative links only.** `cargo xtask docs` checks relative links; a broken link fails the gate.
6. **No personal data.** Use generic notebook names in examples. Never copy a real notebook's content.
7. **Re-check after each change.** When code changes a documented behaviour, update the document in the
   same pull request.

## Where documents live

See `references/doc-map.md` for the full map. In short:

| Kind | Location |
|---|---|
| Product and user documentation | `docs/` (`page-model.md`, `folder-format.md`, `how-to/`) |
| Engineering reference | `docs/architecture.md`, `docs/testing.md`, `docs/coverage.json`, `docs/feature-parity.md` |
| Decisions | `docs/rfc/uiux/` and `docs/rfc/release/` (short records of a single decision, ADRs) |
| Proposals | `docs/rfc/` (versioned by product line) and `SKILLS/nc-dom-ser/references/rfc-*.md` |
| Research | `docs/research/` |
| Status of work in progress | `docs/onenote-migration-status.md`, `docs/onenote-reader-replacement.md` |
| Skills (design and architecture contracts) | `SKILLS/*/SKILL.md` |

## Architecture and design skills: when to use which

| Question | Skill | Read first |
|---|---|---|
| How are the crates layered, and who owns what? | `nc-arch` | `SKILLS/nc-arch/SKILL.md` |
| How do we branch the code per platform, without shrinking the app? | `nc-arch-x-plat` | `SKILLS/nc-arch-x-plat/SKILL.md`, `references/` |
| How does an edit reach the editor, and can it be undone? | `nc-design-editor` | `SKILLS/nc-design-editor/SKILL.md` |
| How is a page written to HTML and CommonMark, and kept in parity? | `nc-dom-ser` | `SKILLS/nc-dom-ser/SKILL.md`, `references/`, RFC 0001 to 0003 |
| How is a new feature or refactor designed (scope, data flow, acceptance)? | `nc-hl-design` | `SKILLS/nc-hl-design/SKILL.md`, `references/` |
| How is a user action made MVC-aligned? | `nc-design-controller` | `SKILLS/nc-design-controller/SKILL.md` |
| How do we integrate with ArtCraft's suite conventions? | `nc-design-artcraft-integration` | `SKILLS/nc-design-artcraft-integration/SKILL.md` |
| How do the egui boundaries, input and clipboard work? | `nc-design-egui-integration` | `SKILLS/nc-design-egui-integration/SKILL.md` |
| How is search designed, now and planned? | `nc-info-search` | `SKILLS/nc-info-search/SKILL.md` |
| Does a feature meet product requirements? | `nc-prod` | `SKILLS/nc-prod/SKILL.md` |
| What must pass before a release? | `nc-release-signoff` | `SKILLS/nc-release-signoff/SKILL.md` |
| How are themes and contrast handled? | `nc-themes` | `SKILLS/nc-themes/SKILL.md` |
| How is the user-facing product kept complete (demo, coverage, versions)? | `nc-ua` | `SKILLS/nc-ua/SKILL.md` |
| How do we diagnose a runtime failure from logs? | `nc-runtime-diagnostics` | `SKILLS/nc-runtime-diagnostics/SKILL.md` |
| How is Rust code written and reviewed here? | `nc-code-rust` | `SKILLS/nc-code-rust/SKILL.md` |
| How do I set up, lint, test and run locally? | `nc-devx` | `SKILLS/nc-devx/SKILL.md` |
| Dialogs, controls, keys, icons, drawing, bidi, i18n, z-order, testing | `nc-uiux-*` | `SKILLS/nc-uiux-*/SKILL.md` |

### Important: the architecture is changing

The target architecture for 0.1.x is **Model-View-Editor (MVE)**, proposed in
`docs/rfc/ver.0.1.x/rfc-mve-v1-branching.md`. The Editor coordinates change and plays the controller's role.
That RFC is a **draft for review**, not yet adopted.

Until it is accepted:

- `nc-design-controller` and `nc-hl-design` still describe MVC-aligned design. Read them as current, and
  check the RFC before recommending a new boundary.
- Name the Editor only as the proposal says, and do not describe MVE as the current design.
- Record the proposed three-branch model (`main` hot, `release/*` cold, `_v1x` hot) as a proposal too.

## Workflow

1. Identify the reader's question, and pick the document that owns the answer (table above).
2. Read the code it describes; list each claim you will write.
3. Write the document in the MSDN shape, with a source for every claim.
4. Run `cargo xtask docs` for the links, and `cargo xtask text` for the text rules.
5. If the document describes progress, add the status date and the open items.
6. Link the document from the nearest index (`docs/README.md`, a skill, or the RFC index).

## Related

- `references/doc-map.md`: the full map of documents and skills.
- `references/writing-standard.md`: the template for a reference page, and a checklist.
