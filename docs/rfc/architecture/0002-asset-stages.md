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
must not require access to a second repository. The installation includes the
application's UI translations and the small built-in **Welcome to NoteCraft**
onboarding experience. It does not include the full demo notebook snapshot by
default. The in-app first-use flow offers the user an explicit choice to
download and install the full demo notebook later.

## First-use Welcome notebook experience

The existing first-use wizard already asks about the Welcome notebook after it
asks for the default page format. Stage 1 changes the meaning of that step from
"create the notebook" to "get the demo notebook": the installer always
provides the small built-in **Welcome to NoteCraft** onboarding and the UI
translations, but the large demo snapshot is never embedded in an installer or
application package. The wizard must keep the user's first launch useful while
the demo is unavailable, offline, or still downloading.

### First-use choices

The Welcome step must offer three explicit outcomes:

1. **Get the demo notebook now.** Use the selected page format and download
   and install the verified snapshot. The small built-in **Welcome to NoteCraft**
   experience remains available while the full demo is unavailable or being
   downloaded.
2. **Choose later.** Finish setup without downloading the demo notebook. The user can
   start the same operation later from a visible command in the app.
3. **Continue without it.** Finish setup and use the built-in **Welcome to
   NoteCraft** experience and normal empty application. This must remain
   available when the download is unavailable, fails, is cancelled, or is not
   offered by the build.

The step must describe what is actually available in the verified manifest. It
may show the artifact version, the available formats, and the approved language
count or language names. It must not claim that a language is available when it
is absent from the manifest. The UI locale list and the demo notebook language
list are separate contracts: the demo may contain fewer languages than the app
interface.

The current artifact contract publishes whole HTML and CMGFM notebook trees,
not one ZIP per language. If the product offers a language selector, it must
select the starting language or language group from the installed tree; it must
not imply that a per-language download exists. The selector must contain only
languages present in the verified snapshot.

### Dynamic availability and state

The implementation must derive the Welcome step from a manifest-backed state,
not from a hard-coded button. At minimum the state distinguishes:

| State | User-facing behavior |
|---|---|
| Built-in onboarding available | Show the Welcome to NoteCraft experience immediately; it is usable offline and does not depend on the large demo snapshot. |
| Download available | Offer **Get demo now**, show the snapshot version/languages, and explain that a download is required. |
| Offline with no downloaded demo | Explain that the full demo is unavailable offline; keep **Continue without it** enabled and leave the built-in Welcome to NoteCraft experience available. |
| Missing artifact or manifest | Show a clear unavailable message and **Continue without it**; do not show an unexplained disabled primary button. |
| Checksum or manifest failure | Reject the snapshot, explain that verification failed, keep the existing notebook untouched, and offer **Retry** or **Continue without it**. |
| Cancelled or interrupted download | Remove the incomplete staging data, return to the choice, and allow **Retry** or **Continue without it**. |
| Install failure | Report the reason, leave no partial notebook, and do not mark first-use as successfully completed for the notebook action. |

The app must never hide an unavailable full demo silently, and it must
never leave a greyed-out action without explaining why it cannot be used. A
missing artifact is a release or distribution problem; the user-facing state
must remain understandable and usable while that problem is being repaired.

### Safe install and replacement rules

Every download or package install follows this sequence:

```mermaid
flowchart TD
    A[Read verified manifest] --> B{User chooses Get demo now?}
    B -- no --> C[Keep built-in Welcome to NoteCraft onboarding]
    B -- yes --> D[Download to temporary staging path]
    D --> E[Verify size, SHA-256, source commit and release tag]
    E -- fail --> F[Delete staging path and show Retry or Continue]
    E -- pass --> G[Validate archive structure and selected format]
    G -- fail --> F
    G -- pass --> H[Atomically install or replace only an untouched copy]
    H -- edited copy --> I[Keep user copy and ask explicitly]
    H -- success --> J[Record snapshot and open demo page]
```

The installer must stage outside the destination notebook and perform an
atomic move only after validation. A failed or cancelled operation must not
leave a partial demo notebook tree. An existing demo notebook may
be replaced only when its recorded manifest still matches the installed tree,
or after the user explicitly chooses replacement. User edits must never be
discarded by a download, update, or first-use retry.

### Desktop implementation

The desktop app owns the first-use state and the final install decision. The
first-use wizard should retain the existing page-format choice and add the
manifest-backed demo state described above. The application should:

- keep UI translations and the built-in Welcome to NoteCraft onboarding in the
  installation;
- start an explicit demo download from the manifest's artifact URL;
- verify the artifact before extracting it;
- install the selected edition into the user's notebooks folder atomically;
- record the snapshot version, source commit, release tag and installed tree
  manifest; and
- leave first-use usable when the download or install fails.

The normal editor and notebook creation commands must not depend on the Welcome
download. The user can create an empty notebook and continue writing before,
during, or after a Welcome download attempt.

### Android implementation

Android must consume the same certified snapshot identified by the Android pin
and the manifest contract. Android first use must:

- start without network access and without requiring access to the assets
  repository;
- keep UI translations and the built-in Welcome to NoteCraft onboarding in the
  APK;
- make downloading the large demo an explicit user action;
- perform the transfer in a lifecycle-safe background operation with visible
  progress, cancellation and retry;
- verify the manifest, source commit, release tag, size and SHA-256 before
  unpacking;
- stage and atomically move the notebook into app-managed storage; and
- preserve an edited demo notebook instead of replacing it silently.

The Android build must not invent a different language list or silently use a
different snapshot. When Android cannot obtain the artifact, the user keeps a
working app and can continue with the built-in Welcome to NoteCraft onboarding.

### WASM and website implementation

The WASM and website builds must consume the same certified snapshot as the
desktop and Android consumers, while respecting browser storage and network
constraints. The web first-use flow must:

- start the core application and built-in Welcome to NoteCraft onboarding
  without requiring a remote demo request;
- make downloading the large demo explicit rather than downloading it silently;
- fetch only the artifact named by the verified manifest for the selected
  format;
- show progress, cancellation, retry and checksum/manifest failure states;
- keep the downloaded tree in the browser storage mechanism selected by the
  web implementation; and
- never replace a user-edited notebook without an explicit choice.

The web build must report an unavailable or blocked artifact in the Welcome
step and leave **Continue without it** usable. A browser deployment must not
claim a language or format that its manifest does not contain.

### Acceptance flow

The following flow is the required cross-platform behavior:

```mermaid
sequenceDiagram
    participant U as User
    participant W as First-use wizard
    participant M as Verified manifest
    participant N as Network artifact
    participant S as Notebook storage

    U->>W: Choose page format and Welcome option
    W->>M: Read version, formats and approved languages
    alt User continues without the full demo
        W-->>U: Keep built-in Welcome to NoteCraft onboarding
    else User chooses Get demo now
        W->>N: Download only after explicit user action
        N-->>W: Bytes and progress
        W->>M: Verify manifest, commit, tag, size and SHA-256
        alt Verification succeeds
            W->>S: Stage, validate and install atomically
        else Verification or install fails
            W-->>U: Explain failure; offer Retry or Continue without it
        end
    end
    S-->>W: Open demo page only after successful install
```

Acceptance tests must cover built-in onboarding offline success, optional
download success, no-artifact failure, offline failure, checksum failure, cancellation,
retry, incomplete staging cleanup, edited-notebook protection, dynamic
language display, HTML/CMGFM selection, and continuation without the Welcome
notebook. Results from the v0.0.38 snapshot are useful provisional evidence,
but the final gate must be rerun against the next approved snapshot.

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
- A certified snapshot is identified by both the source commit and the release
  tag. The manifest must bind those two values; a tag without its recorded
  source commit is not a valid consumer pin.
- A resource change is validated before consumer pin-bump changes are made.
- Asset validation and pin bumps do not publish a release by themselves.
- The core release process remains the authority for release timing and
  certification.
- A consumer must not silently substitute a different demo notebook revision.

### Stage 1 artifact contract

The assets repository publishes these deterministic ZIP artifacts for the
certified snapshot:

- `notecraft-demo-html-v<version>.zip`
- `notecraft-demo-cmgfm-v<version>.zip`
- `notecraft-demo-all-v<version>.zip`

It also publishes a machine-readable manifest and a SHA-256 checksum file. The
manifest records `compatibility.core`, `source_commit`, the artifact URL, byte
size and `sha256` for each artifact, the ordered `languages` list, and a
`parity` result. Artifact names and these field meanings are stable contract
surface. The `all` artifact contains both notebook editions and only the shared
payload required by the installation contract.

The core certifies a snapshot before any consumer changes its pin. Certification
requires that the assets build produces all three artifacts, validates notebook
structure and language completeness, passes HTML/CMGFM semantic parity, and is
reproducible with the recorded checksums. A draft assets release may be tested
by consumers, but it is not a product release and must not trigger one by
itself.

The core consumer records the exact certified source commit (and its matching
release tag when one exists) in its lock or equivalent. The application and
installer include UI translations and the small built-in Welcome to NoteCraft
onboarding, but never embed the large demo snapshot. A runtime demo download,
when offered, is optional, requires explicit user action, and must verify the
manifest and checksums before it is opened. It must never replace a user's
edited demo notebook silently.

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
- The fetched demo notebook must render consistently with the checked-in
  authoritative output; no full demo snapshot may be embedded in an installer.
- Desktop, WASM, Android and website consumers must identify the same pinned
  demo snapshot.
- The app must start and provide its core UI offline without the assets repo.
- The existing first-use wizard must offer **Get demo now**, **Choose later**, and
  **Continue without it**, with availability derived from the verified
  manifest.
- The installation must contain UI translations and built-in Welcome to
  NoteCraft onboarding. The full demo snapshot must be downloaded only after
  explicit user action and verified before it is opened.
- Missing artifacts, offline state, checksum failures, cancellation and install
  failures must produce an understandable message, leave **Continue without
  it** usable, and leave no partial notebook.
- A failed operation must not mark the Welcome action successful or silently
  replace an edited notebook.
- The Welcome step must show only the approved languages present in the
  manifest and must not confuse UI locale coverage with demo notebook coverage.
- An assets repository update must not silently trigger a product release.
- A later asset category cannot move until Stage 1 has shipped cleanly.

## Open questions

1. Which user-facing command reopens the demo download after the user
   chooses **Choose later** or **Continue without it**.
2. Which browser storage mechanism the WASM implementation uses for a verified
   downloaded notebook.
3. What validation workflow coordinates consumer pin-bump pull requests.

## Changelog

- 2026-12-19: narrowed the proposal to the demo notebook only and added the
  cross-repository contract for core, assets, Android and website.
- 2026-12-21: fixed the Stage 1 artifact names and manifest fields, bound
  release tags to source commits, and made offline packaging and checksum
  verification part of the consumer contract.
- 2026-12-22: specified the first-use Welcome download choices, dynamic
  manifest-backed availability, safe failure states, and desktop, Android and
  WASM/website implementation requirements.
