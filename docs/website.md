# The website and how it connects to NoteCraft

## The short version

- The website (notecraft.cloud) and its browser demo are moving to
  **[notecraft-website](https://github.com/AlienTechSoftware/notecraft-website)**.
- **For now both repos can build and deploy the site** to the same Azure Static Web App. This repo
  keeps `website/`, `.github/web-build/` and its website workflows until the owner hands the site
  over. After the handover they are removed here (see "After the handover" below).
- notecraft-website pins one commit of this repo in its `desktop.lock` and one commit of
  notecraft-assets in its `assets.lock`, and builds the demo from those two commits.
- **Changing desktop code:** nothing extra to do. The nightly still deploys from here, and
  notecraft-website picks up your change when someone bumps `desktop.lock` there.
- **Changing the site's pages, styles or the web build patches:** while both copies exist, make the
  change in both repos, or the next deploy from the other repo puts the old version back.
- **Deploying:** run only one deploy at a time. The two repos do not share a deploy lock.

The rest of this page gives the details.

## Repositories

| Repository | Owns |
|---|---|
| **notecraft** (this repo) | The code (including what the browser demo runs), the version, the Welcome notebook output (`docs/demo/DemoNotebook`), the desktop and Android releases. Until the handover, also a copy of the site and its deploy |
| **notecraft-assets** | Shared content: fonts, translations, icons, brand, OCR models (see [assets.md](assets.md)) |
| **notecraft-website** | The site's pages (`site/`), the browser build recipe (`.github/web-build/`), the two pins, and the build and deploy workflows. After the handover, the only owner of the site |

## Who owns what

| Thing | Until the handover | After the handover |
|---|---|---|
| Site pages, styles, images | Both: `website/` here, `site/` there | notecraft-website `site/` |
| Web build recipe (`web.diff`, `patches.yaml`) | Both: `.github/web-build/` in each repo | notecraft-website |
| Which desktop commit the demo runs | Here: the release commit. There: `desktop.lock` | notecraft-website `desktop.lock` |
| Which assets the demo uses | Here: `assets.lock`. There: its own `assets.lock` | notecraft-website `assets.lock` |
| The demo's code and version number | notecraft `crates/`, `apps/`, `Cargo.toml` | the same |
| The Welcome notebook the demo ships | notecraft `docs/demo/DemoNotebook` | the same, at the pinned commit |
| The production deploy and its token | Both repos, each with its own copy of the `AZURE_STATIC_WEB_APPS_API_TOKEN` secret | notecraft-website only |

## How the site is built during the transition

```mermaid
flowchart LR
    NC[notecraft<br/>release commit] -->|nightly, Deploy website| D1[notecraft workflows<br/>website/ + web-build]
    NC -->|desktop.lock| WB[notecraft-website<br/>scripts/build.py]
    AS[notecraft-assets<br/>a merged commit] -->|assets.lock| D1
    AS -->|assets.lock| WB
    D1 --> PROD[notecraft.cloud<br/>Azure Static Web App]
    WB -->|Deploy website, by hand| PROD
```

- Both builds apply the same `web.diff` and `patches.yaml` and produce the same files for the same
  commits.
- `release-identity.json` on the live site says who deployed last. A deploy from here writes
  `source_sha` and `version`. A deploy from notecraft-website also writes `site_sha` and
  `assets_sha`.
- Each deploy refuses to put an older desktop commit live. A deploy from notecraft-website also
  refuses an older website commit when production names one.

## After the handover

A follow-up PR deletes
`website/`, `.github/web-build/`, the four website workflows and `scripts/wasm.ps1`. It also stops
the nightly and Release workflows from building or deploying the site, and drops the
`AZURE_STATIC_WEB_APPS_API_TOKEN` secret from this repo's docs. From then on a release reaches the
site through a `desktop.lock` bump in notecraft-website:

```mermaid
sequenceDiagram
    participant NC as notecraft
    participant WS as notecraft-website
    participant PROD as notecraft.cloud
    NC->>NC: nightly or Release publishes v<version>
    WS->>WS: PR moves desktop.lock to the release commit
    WS->>WS: PR build: patches apply, demo builds, tests pass
    WS->>WS: owner merges the PR
    WS->>PROD: owner runs Deploy website
    PROD-->>WS: live check: same commits, WASM and notebook bytes
```

## When a desktop change breaks the web build

`web.diff` and `patches.yaml` edit this repo's source by matching its text. A desktop change can
make a patch stop applying. Here, the nightly's website job fails. In notecraft-website, the next
`desktop.lock` bump fails. Until the handover, fix the patch in both repos.
