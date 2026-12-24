# Releasing NoteCraft

NoteCraft is laid out like the Craft apps (WordCraft, PdfCraft) so a release could move into their
pipeline later with little change. It is not part of ArtCraft, and nothing here uses an ArtCraft
name or mark.

## Nightly releases

The `Nightly release` workflow (`.github/workflows/nightly-release.yml`) makes a release every day
at 07:00 UTC, which is midnight Mountain Standard Time. While daylight time is in force it runs at
01:00 Mountain time, because GitHub's schedule has no time zones. No one has to do anything.

One run:

1. Stops, and releases nothing, when no commit reached `main` since the last release.
2. Stops with an error when CI on `main`'s newest commit is not green. CI that has not started or not finished
   is waited for, up to 75 minutes, so a merge just before the run does not fail the night (issue #834).
3. Takes the next patch after the highest published version (0.0.30 becomes 0.0.31). When no
   published version exists, it uses the workspace version as the starting point. If `main` already
   has the selected version, the workflow tags that CI-checked commit. Otherwise, it runs
   `cargo xtask version set`, rebuilds the Welcome notebook, and lands the change through a pull
   request. It mints a token for the nightly GitHub
   App, opens a pull request with it, merges it once CI is green like any other change, and waits for it to
   merge, so the bump gets CI before it lands. The App token matters: a pull request opened
   with `GITHUB_TOKEN` gets no CI without a manual approval. Then it tags the merged commit `v<version>`.
   The nightly never pushes to `main` directly: `main`'s branch protection restricts pushes
   to a named list, and a direct push fails (GH006; the 0.0.16 nightly failed this way on
   2026-11-20). `main`'s `Cargo.toml` therefore matches the latest release, except after
   a failed run (see below).
4. Builds and tests the tagged commit on Linux.
5. Runs the Packaging workflow on the tagged commit: Windows x64 (MSI and portable zip), Linux
   x86_64 and aarch64 (tar.gz, AppImage, deb and rpm), macOS Apple Silicon and Intel (DMG and
   command line zip), and Android arm64 (APK; see Android signing below).
6. Builds and verifies the website for the same tagged commit while Linux tests and packaging
   run. Once all three pass, the deploy job downloads the site's artifact, verifies its source
   commit, version and checksum, and deploys it to notecraft.cloud. It checks the live `/demo/`
   and both Welcome notebook formats. The built web app is kept as `notecraft-web-<version>.zip`.
7. Publishes GitHub Release `v<version>` as a regular release marked latest, with every file above and
   one `SHA256SUMS.txt`. The notes are a fixed alpha notice plus GitHub's list of merged pull
   requests.

### Run a release by hand

- On GitHub: Actions, Nightly release, Run workflow, branch `main`, Run workflow.
- From a terminal: `gh workflow run nightly-release.yml --repo AlienTechSoftware/notecraft --ref main`.
- When nothing has merged since the last release the run stops early. Tick **force** (or add
  `-f force=true`) to release anyway, for example after a failed run.
- The patch number advances when GitHub publishes the release. A failed run reuses the
  same number on the next attempt. If `main` already carries that number, the workflow
  uses the CI-checked commit directly. Otherwise, it opens or updates the version-bump
  pull request.
- If a failed run left a tag without a GitHub Release, the nightly updates that tag to
  the commit being released. An existing GitHub Release for that tag, including a draft,
  stops the run.
- To update only the website, run Actions, Deploy website. It builds `main` and needs no release.

### What it needs

- The `AZURE_STATIC_WEB_APPS_API_TOKEN` repository secret, the one Deploy website already uses.
- The nightly GitHub App, installed on this repository with Contents and Pull requests
  read and write, and its App ID and private key in the `NIGHTLY_APP_ID` and
  `NIGHTLY_APP_PRIVATE_KEY` secrets. The workflow mints a token each run and uses it for
  the version-bump pull request. `GITHUB_TOKEN` cannot do this job: a pull request it
  opens gets no CI without a manual approval. The repository setting "Allow GitHub
  Actions to create and approve pull requests" is not needed, because the App token,
  not `GITHUB_TOKEN`, opens the pull request.
- Each job asks only for what it needs (`GITHUB_TOKEN` writes contents for the tag and
  the release). The repository default for workflow permissions is only a default: a
  job's `permissions` block can still ask for more. Do not broaden the default for all
  workflows to fix one job.
- No tag ruleset may block `github-actions[bot]` from creating `v*` tags.
- For macOS Developer ID signing, configure the protected environment described in the
  [macOS packaging guide](../packaging/OSX/README.md#signing-and-secret-handling).
  If Apple is still processing the DMG when the wait runs out, the job does not fail: it
  [ships the signed DMG without a stapled ticket](../packaging/OSX/README.md#resume-a-pending-notarization)
  and adds a warning to the job summary. Nothing needs re-running; Gatekeeper finds the ticket
  online once Apple accepts. If the job fails for another reason, re-run the failed job in the
  original run: it checks the saved submissions and sends the same signed DMG again.

## Versions

- One source: `[workspace.package] version` in the root `Cargo.toml`. Every crate inherits it.
- **Nightly releases bump the patch number by themselves, once a day, and land the bump on
  `main` through a pull request.** The owner approved that on 2026-11-20. It replaces the
  2026-11-12 rule that nightly bumps live in the tag only. A minor or major number still
  needs the owner's approval in words, each time. The first release was
  `v0.0.1`. The owner approved 0.0.2 on 2026-10-19 for the title band, 0.0.3 on 2026-10-21, 0.0.6
  on 2026-10-25, 0.0.7 on 2026-10-29, 0.0.8 on 2026-11-02, and 0.0.9 on 2026-11-06.
- A nightly patch number can carry features, not only fixes. The patch rule below is for releases
  made by hand.
- Plain semantic versioning: `MAJOR.MINOR.PATCH`, with an optional `-rc.1` style tag. The Craft
  apps do the same, and they are all in the 0.x range today.
- **Patch** (0.1.0 to 0.1.1): bug fixes only, or a rebuild after a packaging or workflow fix. No new
  features, and never a change to the notebook folder format. The Craft apps' patch tags (WordCraft
  0.6.1, PdfCraft 0.7.1, CADCraft 0.6.2) were rebuilds after a release workflow fix.
- **Minor** (0.1.x to 0.2.0): new features or changed behaviour. In 0.x, anything that might break
  something goes here too. The patch number goes back to 0.
- **Pre-release:** `0.2.0-rc.1`. Source of these rules: the Craft apps' tags and release guides.
  Their central release playbook was not available, so the rules above are the standard meaning of
  semantic versioning plus what the tags show.
- Git tags and release names are `v<version>`, for example `v0.1.0`.
- `cargo xtask version` prints it. `cargo xtask version set 0.1.0` changes it and refreshes
  `Cargo.lock`.
- Nightly releases are regular GitHub releases marked latest. The manual draft workflow marks
  every 0.x and every pre-release version as a pre-release.
- The maturity label is **alpha**, said in the README and in each release's notes. The sibling
  Craft apps (WordCraft, PdfCraft, GridCraft) call themselves alpha in their READMEs and release
  plain `v0.x` tags; none of them uses `-alpha` or `-beta` in a version, and neither do we. A
  `-rc.N` tag is for a build to test before a number is final. Beta is a word for later, when
  the owner says so, and it changes the README, not the version.
- An MSI version is numeric, so `0.1.0-rc.1` and `0.1.0-rc.2` both become `0.1.0` there. The
  installer allows same-version upgrades so release candidates replace each other.

## Making a release by hand

The nightly does all of this. These steps are for a release with a number the nightly would not
pick, such as a minor version.

1. On `main`, with the gate green, keep the version as it is. Change it with `cargo xtask version set <x.y.z>` only
   when the owner has approved that exact number. Commit it.
2. Run Actions, Packaging, Run workflow on the approved commit. This manually builds and verifies
   Linux, Windows, macOS and Android artifacts and uploads them without publishing anything. Record its
   source commit and the version from `[workspace.package]`.
3. Run Actions, Release, Run workflow from `main` at that same commit and enter that Packaging run
   ID. The workflow rejects runs from another branch, commit, or workflow, and derives the release
   version from the checked-out workspace. It also checks the downloaded artifacts against the
   same required-file list the nightly uses, so an Android-only Packaging run, or any run missing
   a platform file, is rejected instead of drafting an incomplete release. If `main` advanced,
   rerun Packaging for the new commit.
   The workflow drafts `NoteCraft v<version>`; it does not publish it.
4. Android is built by the same Packaging run (`android/build.sh`, checked by `android/test.sh`):
   `notecraft-<version>-android-arm64.apk`. Check the run's summary for how it was signed (see
   Android signing below), then install it on a clean emulator or device before publishing.
5. The Release run deploys the website from the release commit once the draft is created.
   It publishes the browser app and the separately version-checked Welcome notebook archive from
   `docs/demo/DemoNotebook`. The production deploy shares one concurrency group with the
   nightly. It checks the deployed source identity before upload and refuses an older or
   divergent candidate. After upload it checks the live source commit and the exact WASM and
   notebook digests against the verified site archive. Open the demo in a clean browser
   session and confirm it opens the official Welcome
   notebook. If the website job fails, rerun it before signoff.
6. Review the draft's complete asset list and rendered notes, then test each platform package on a
   clean target. Publish the draft only after the owner approves.

The website and the packages are separate pipelines. Each bundles both
generated Welcome formats. Desktop NoteCraft runs the first-use wizard once after installation or
a preferences reset and creates the managed Welcome notebook only when the user chooses Yes. For
0.0.9 the wizard is verified on Windows only; the website flow is deferred for it. The Android app
unpacks both editions into its own storage and runs the same wizard (android/src/welcome.rs). The website uses a static archive transport. The generic engine sample stays
separate. Record and verify the source revision and version for every artifact.

### Android signing

Android installs only signed APKs, and an installed app can be updated only by an APK signed with
the same key. The Packaging workflow signs with the release key when these repository secrets
exist, and otherwise with a key made for that one build (with a warning in the run):

| Secret | Holds |
|---|---|
| `ANDROID_KEYSTORE_BASE64` | The keystore file (`.jks` or `.p12`), base64-encoded |
| `ANDROID_KEYSTORE_PASSWORD` | Its password |
| `ANDROID_KEY_ALIAS` | Optional: the key's alias, when the keystore holds more than one |
| `ANDROID_KEY_PASSWORD` | Optional: the key's password, when it differs from the keystore's |

Make the key once, keep a copy offline, and never commit it. For example:
`keytool -genkeypair -keystore notecraft-release.p12 -storetype PKCS12 -alias notecraft -keyalg RSA -keysize 4096 -validity 10000`,
then `base64 -w0 notecraft-release.p12` for the secret. The nightly release notes say which kind
of key signed that night's APK. Until the secrets exist, each nightly APK has its own key: it
installs, but cannot update another night's APK in place.

### Notes and the draft

- The workflow writes its own fixed text into the draft, not the notes in
  `docs/releases/<version>/RELEASE_NOTES.md`. After the draft exists, replace its body with those
  notes: `gh release edit v<version> --draft --notes-file <file>`.
- Release notes are body content below the GitHub release title: do not add a duplicate H1 title
  such as `# NoteCraft <version>` to `RELEASE_NOTES.md`.
- Relative images are unreliable on a release page. Use absolute release-asset URLs for the
  artwork and animated GIF, upload both assets, and verify that both the image and GIF render
  before publishing. The release is not complete if either asset is only present in the checkout.
- Where `pwsh` is not installed, run the packaging script with
  `powershell -NoProfile -ExecutionPolicy Bypass -File packaging/windows/package.ps1`.

### Clean-machine check

Before publishing, install the MSI on a machine that has never run NoteCraft. Follow the
`packaging/installation artifacts.md` contract for the expected user notebook location. Launch
NoteCraft and verify the first-use wizard appears: welcome page with the banner, logging, page format,
create the demo, then thank you. Choose Yes on the demo page and verify it creates
`welcome-to-notecraft` in the chosen format before opening it. Place a sentinel user notebook beside
it and verify it is unchanged. Restart and confirm the wizard does not appear again. Reset the
preferences and confirm it appears again. Confirm an upgrade does not show it.

| File | What it is |
|---|---|
| `notecraft-<version>-windows-x64.msi` | Per-machine installer: Program Files, Start menu shortcut |
| `notecraft-<version>-windows-x64-portable.zip` | App and CLI with the paired-format Welcome source |
| `SHA256SUMS.txt` | SHA-256 of the two files above |

Each file also gets a build provenance attestation. Check a download with
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

The manual Packaging workflow builds Windows x64, Linux x64, macOS Apple Silicon/Intel and
Android arm64 artifacts. They are not official public releases until the separate Release workflow is run and
the draft is reviewed. A maintainer must complete native Intel and clean-machine testing,
Developer ID signing and notarization before public macOS distribution.

## In-app updates

File > About and File > Options have **Check for updates** (issue #253), and a start can
check too. Both open the shared `craft-update` prompt (`crates/ui-egui/src/update_prompt.rs`
over `crates/craft-update`); there is no second updater. Nothing is fetched until a check
runs. It reads GitHub's `releases/latest`, and when that release is newer than the running
version it downloads the file for this computer, checks it against the SHA-256 GitHub gives
with the file (or the release's `SHA256SUMS.txt`), and puts it in place. The checksum is
checked again at install time: on Linux a system package or system Flatpak bundle is copied
by root into a folder only root can write to, the copy is checked against the published
SHA-256, and only the checked copy is installed, so swapping the download in the user's
cache while the password prompt is up installs nothing.

| Install | File it downloads | What happens |
|---|---|---|
| Windows, in Program Files | `notecraft-<version>-windows-x64.msi` | NoteCraft closes, `msiexec /passive` upgrades it, NoteCraft starts again |
| Windows, anywhere else | `notecraft-<version>-windows-x64-portable.zip` | NoteCraft closes, the zip is copied over its folder, NoteCraft starts again |
| Linux AppImage | `notecraft-<version>-linux-<arch>.AppImage` | NoteCraft closes, the new AppImage replaces the old one and starts |
| Linux deb, rpm or Arch package | `notecraft-<version>-linux-<arch>.deb` / `.rpm` / `.pkg.tar.zst` | installed by the system's package tool through the polkit prompt, from the root-checked copy above |
| Linux Flatpak | `notecraft-<version>-linux-<arch>.flatpak` | reinstalled on the same (per-user or system) installation; a system install goes through the polkit prompt and the root-checked copy above |
| macOS app bundle | `NoteCraft-<version>-macos-<arch>.dmg` | NoteCraft closes, the bundle is replaced and starts; if it cannot be, the disk image opens |
| anything else (web, Android, a build) | none | the releases page is offered |

The updater finds files by these name endings, so **renaming a release file breaks updates
for that platform**. A download that does not match its checksum is deleted and never run.

Each AppImage also carries `gh-releases-zsync` update information and `X-AppImage-*` desktop
entry keys, with its version taken from `Cargo.toml`. Its `.AppImage.zsync` file is published
beside it, so AppImageUpdate and AppImage managers such as AppManager can find and apply newer
releases (issue #743). `APPIMAGE_UPDATE_REPO` names the repository the information points at
(by default the one the workflow runs in); set it empty to build an AppImage without it.

## Signing

`packaging/windows/sign.ps1` signs with `WINDOWS_CERTIFICATE` (a base64 PFX) or with Azure Trusted
Signing (`AZURE_*` secrets), and leaves the files unsigned with a warning when neither is set.
No signing secret exists yet, so releases are unsigned and Windows SmartScreen shows "Windows
protected your PC" until a file builds reputation. The draft's notes say so. Keep any secret in
the `release` environment of the repository, never in a file.

## Before the first public release

- Decide on signing (SignPath Foundation is free for open source; check its conditions).
- The MSI `UpgradeCode` in `packaging/windows/notecraft.wxs` is fixed once the first MSI is public.
  Changing it later stops new versions from replacing old ones.
- The exes carry the app icon and version information (build.rs, winresource), and the packaging script checks both.
- Smoke test the artifact: it starts with no console window, asks before refreshing the managed
  Welcome notebook, leaves sibling notebooks unchanged, and reports an invalid notebooks folder.
  Install, upgrade and uninstall must preserve other user notebook data. Use the canonical
  `packaging/installation artifacts.md` contract for the full checks.

## Building locally

```text
cargo xtask version
pwsh packaging/windows/package.ps1 -ZipOnly     # portable zip and checksums, no WiX needed
pwsh packaging/windows/package.ps1              # also the MSI (needs WiX v5, see the script)
```

WiX 5 installs with `dotnet tool install --global wix --version 5.0.2`, which needs .NET SDK 6 or newer. With only SDK 5 on the machine, download the `wix` package from NuGet and run its `wix.dll` with the .NET 8 runtime (`DOTNET_ROLL_FORWARD=Major`) instead.

Output goes to `dist/release`. The script checks that the app is a Windows GUI program and the
command line tool a console one, and that both are x64, before it packs anything.
