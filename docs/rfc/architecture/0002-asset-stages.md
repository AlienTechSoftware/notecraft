# RFC 0002: staged move of the demo notebook to notecraft-assets

Status: draft, not accepted. Date: 2026-12-19.
Related: RFC 0001 and PR #1044 (open, `do-not-merge`).

## Summary

NoteCraft will move the demo notebook out of the core repository and into
`AlienTechSoftware/notecraft-assets`. The migration is incremental. Stage 1
moves only the demo notebook and its demo-specific images and graphics. It does
not move application resources or translations.

Each later stage requires the previous stage to ship and operate without issues.
No later stage is authorized by this RFC.

## Stage 1: demo notebook only

Move the official demo notebook content and its images and graphics to
`notecraft-assets`. The demo notebook and the Welcome notebook are one
notebook: demo is the content name, Welcome is the installed folder name.

The HTML and CMGFM demo notebooks remain the same notebook in structure,
content, metadata, links, languages, assets and feature examples. Their only
allowed difference is the serialized page format and its required declaration.
The build and release checks must continue to verify semantic parity and the
project's visual side-by-side parity requirement.

The installer does not contain the full demo notebook. It contains a thin
Welcome notebook, generated from the UI translations already in the app, in
every supported language, with no large images. First launch works fully
offline with the thin Welcome notebook.

The full demo notebook is downloaded from `notecraft-assets` on user request.
Three entry points call the same download flow:

- a "Download full demo notebook" button in the thin Welcome notebook;
- a Help menu entry, "Download demo notebook";
- Reset settings, which reruns first-use and offers the download.

Download choices:

- **My language:** one package with the demo notebook for the selected language.
- **All languages:** one package with the complete multilingual demo set.

No internet, or the user declines: the app keeps working with the thin
Welcome notebook, never blocks, and offers the download again later.
After download, the full demo is cached locally and works offline.
Updates happen only with user consent, to a pinned snapshot, never silently.

Override rule: an untouched demo notebook may be replaced by the downloaded
full demo. A demo notebook the user has edited is never overwritten; the
full demo is added beside it, or the user is asked first. User work is
never deleted by this flow.

Integrity: Stage 1 uses a checksum. Core pins the demo snapshot commit and
its SHA-256 checksum in the certified core snapshot; a download whose hash
does not match is rejected and the thin Welcome notebook is kept. The trust
anchor is the signed app itself. A signed manifest using the project's
certificates is a later stage, not a Stage 1 blocker.

The demo source and generated output must be split by language without losing
the parity rule. For every language, the HTML and CMGFM notebooks must contain
the same notebook structure, content, metadata, links, assets and feature
examples, with only their serialized page format differing.

## Resources that stay in the core repository

This RFC does not move:

- UI translations or other localization resources;
- editor fonts;
- UI graphics and app icons;
- OCR models or dictionaries;
- release and help screenshots;
- importer test fixtures;
- any other application resource not explicitly approved in a later stage.

Keeping UI translations in core ensures that the application can support its
interface languages without downloading demo content.

## Cross-repository contract

The contract applies to `notecraft`, `notecraft-assets`, `notecraft-android`,
and `notecraft-website`.

- `notecraft-assets` owns the Stage 1 demo notebook and its demo-specific media.
- `notecraft` defines and certifies the compatible snapshot.
- Android and the website consume the same certified demo-notebook snapshot.
- Consumers pin an exact assets commit or release, never a moving `main` branch.
- The assets CI builds and checks one all-language package and one package per
  supported demo language.
- Every package has a manifest and checksum and identifies the same source
  snapshot and package format.
- Desktop, WASM, Android and website consumers may choose the all-language or a
  language-specific package, but must not silently mix files from different
  snapshots.
- A resource change is validated before consumer pin-bump changes are made.
- Asset validation and pin bumps do not publish a release by themselves.
- The core release process remains the authority for release timing and
  certification.
- A consumer must not silently substitute a different demo notebook revision.

The exact checkout, packaging and pin-bump mechanisms remain implementation
details of the consumer repositories, but must preserve this contract.

## Later stages

These are candidates only, and require separate review:

1. Release and help screenshots.
2. Importer test fixtures.
3. Optional feature data such as OCR models and dictionaries.

Fonts, UI graphics, translations and app icons remain in the application unless
a later approved RFC explicitly changes that decision.

## Rules and acceptance criteria

- Stage 1 is not complete until both demo formats pass parity checks.
- Stage 1 is not complete until the all-language package and every
  language-specific package pass packaging, manifest and checksum checks.
- The fetched and packaged demo notebook must render consistently with the
  checked-in authoritative output.
- Desktop, WASM, Android and website consumers must identify the same pinned
  demo snapshot.
- The app must start offline with the thin Welcome notebook, without the assets repo.
- A downloaded demo whose checksum does not match the core pin is rejected.
- An edited demo notebook is never overwritten by a download.
- An assets repository update must not silently trigger a product release.
- A later asset category cannot move until Stage 1 has shipped cleanly.

## Open questions

1. Whether the pinned demo snapshot is represented by a commit, a release tag,
   or both.
2. The exact package names and language identifiers.
3. How offline packaging stores the pinned snapshot for each consumer.
4. The exact thin Welcome notebook pages and download button placement.
5. What validation workflow coordinates consumer pin-bump pull requests.

## Changelog

- 2026-12-19: narrowed the proposal to the demo notebook only and added the
  cross-repository contract for core, assets, Android and website.
- 2026-12-19: added all-language and per-language demo packages and the
  first-use selection contract.
- 2026-12-19: owner decisions: installer ships a thin localized Welcome
  notebook only; full demo downloads on request (Welcome button, Help menu,
  Reset settings); edited demo never overwritten; Stage 1 integrity is a
  core-pinned checksum, signed manifest later.
