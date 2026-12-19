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

Move the official demo notebook content and its images and graphics, including
the Welcome notebook images, to `notecraft-assets`.

The HTML and CMGFM demo notebooks remain the same notebook in structure,
content, metadata, links, languages, assets and feature examples. Their only
allowed difference is the serialized page format and its required declaration.
The build and release checks must continue to verify semantic parity and the
project's visual side-by-side parity requirement.

The app must remain usable offline on first launch. A normal app installation
must not require access to a second repository. The first-use flow may offer
two choices:

- **All languages:** one package containing the complete multilingual demo set,
  matching today's bundled experience.
- **An individual language:** one package containing the demo notebook for the
  selected language.

The user may select or download a language-specific package later. The package
selection must not affect the application's built-in UI localization.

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
- The app must start and provide its core UI offline without the assets repo.
- An assets repository update must not silently trigger a product release.
- A later asset category cannot move until Stage 1 has shipped cleanly.

## Open questions

1. Whether the pinned demo snapshot is represented by a commit, a release tag,
   or both.
2. The exact package names and language identifiers.
3. How offline packaging stores the pinned snapshot for each consumer.
4. Whether first-run demo selection is offered immediately or after the core
   application has started.
5. What validation workflow coordinates consumer pin-bump pull requests.

## Changelog

- 2026-12-19: narrowed the proposal to the demo notebook only and added the
  cross-repository contract for core, assets, Android and website.
- 2026-12-19: added all-language and per-language demo packages and the
  first-use selection contract.
