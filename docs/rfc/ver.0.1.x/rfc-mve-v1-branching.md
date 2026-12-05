# RFC - Branching and MVE for 0.1.x: The Migration from 0.0.27

**Status:** Draft - for review
**Current version:** NoteCraft 0.0.27 (0.0.x line)
**Target:** NoteCraft 0.1.x - reached only when this migration is complete
**Please do not publish or share yet. This draft is for review first.**

---

## Part 1 - Letter to the team

Dear friends,

When I first thought of NoteCraft, I thought a simple architecture and a familiar look would get us noticed.

It did.

But even if we reach about 50% parity with OneNote, we will still have to solve two big challenges.

**First, how do all these features integrate together?**

Model-View-Controller (MVC) failed in the first week. Model-View-ViewModel (MVVM) was overkill. That is why I introduced an official Editor, and why I believe the right balance is Model-View-Editor (MVE), where the Editor plays the role of the controller.

**Second, how do we align with the rest of ArtCraft?**

ArtCraft is going through its own re-architecture. There is a very large and useful library, craft-lib, that we can reuse and help expand. We already use parts of it, and parts of WordCraft.

We are at NoteCraft 0.0.27. To get to 0.1.x, we need to complete this migration first. 0.1.x is not just the next number after 0.0.27 - it marks that the new architecture is in place.

I need your help with what comes next.

Below is a proposal for how we work towards 0.1.x: the architecture we build on, and the branching system that lets us build it without stopping daily work on the 0.0.x line.

Please read it, question it, and tell me where it is weak.

---
## Part 2 - The proposal

### Summary

NoteCraft is at **0.0.27** on the 0.0.x line. The next milestone is **0.1.x**, and we should not use that number until the migration proposed here is complete.

This RFC proposes two linked decisions:

1. **Adopt MVE as the official architecture** for NoteCraft, with the Editor as the central coordinating component.
2. **Adopt a three-branch system** for the road to 0.1.x:
   - `main` stays hot, and continues the 0.0.x line.
   - Each release gets a short-lived, cold branch.
   - A parallel `_v1x` branch stays hot, receives merges from `main` in one direction only, and carries the migration work until it is complete. When it is complete, `_v1x` becomes 0.1.x.

The two decisions support each other. MVE gives us a stable place for features to integrate. The branching system gives us a stable place to build that integration without freezing the product people use today.

In short: **0.0.27 → migration on `_v1x` → 0.1.x.** There is no 0.1.x without the migration.

### Challenge 1 - Feature integration

As parity grows, the hard problem is no longer adding a single feature. It is making features work together, in one page, in one editing session, without breaking each other.

Our experience so far:

| Approach | Result |
|---|---|
| MVC | Failed in the first week |
| MVVM | Overkill for this application |
| MVE | Proposed balance - see below |

The Editor is already a real part of NoteCraft. This RFC proposes making its role formal, so new features integrate through it by design, rather than by exception.

### Proposal 1 - Model-View-Editor (MVE)

In MVE:

- The **Model** holds the data: notebooks, sections, pages, and page content.
- The **View** renders that data and presents the familiar notebook interface.
- The **Editor** coordinates change. It receives user intent, applies the editing rules, updates the Model, and decides what the View must refresh.

The Editor plays the role that a controller plays in MVC, but it is a first-class, permanent component with a defined remit - not a set of scattered controllers.

```mermaid
flowchart LR
    User["User"] --> View["View<br/>Renders pages<br/>Familiar notebook look"]
    View -->|"User intent"| Editor["Editor<br/>Coordinates editing<br/>Applies rules<br/>Owns the session"]
    Editor -->|"Updates"| Model["Model<br/>Notebooks, sections,<br/>pages, and content"]
    Model -->|"State to render"| View
    Editor -->|"Shared editing behaviour"| CraftLib["craft-lib / WordCraft<br/>Reused components"]
```

**What this asks of contributors:**

- Route new editing behaviour through the Editor, not around it.
- Keep the Model free of rendering and interaction logic.
- Keep the View free of editing rules.
- Raise it in review when a feature cannot fit this shape, so the architecture is adjusted openly rather than bypassed quietly.

### Challenge 2 - Alignment with ArtCraft

NoteCraft does not stand alone. ArtCraft is being re-architected, and NoteCraft should align with that work instead of diverging from it.

craft-lib is a large and useful shared library. We already use parts of it, and parts of WordCraft. The opportunity is to expand that reuse deliberately:

- Prefer a craft-lib component where one exists or can reasonably be added.
- Contribute improvements back to craft-lib when a need starts in NoteCraft but is general.
- Avoid building a private NoteCraft-only version of something ArtCraft already maintains.
- Track where we diverge, and why, so divergence is a decision and not an accident.

Alignment is not a one-time import. It is an ongoing discipline, and the `_v1x` branch proposed below - the branch that becomes 0.1.x - is where the larger alignment work would land.

### Proposal 2 - A three-branch system

#### The three branches at a glance

| Branch | Purpose | Temperature |
|---|---|---|
| `main` | Latest and greatest; daily work; the 0.0.x line from 0.0.27 onward | Hot |
| `release/*` | One release; testing and patches only | Cold, almost frozen |
| `_v1x` | The 0.1.x migration, built in parallel | Hot |

| Branch | Merges in from | Merges out to |
|---|---|---|
| `main` | Normal pull requests | `release/*` and `_v1x` |
| `release/*` | Its cut-off commit on `main`, plus release patches | Nowhere - it is deleted after release |
| `_v1x` | `main` only, in one direction - by merge, or by occasional cherry-pick | Nowhere until the migration is complete and it becomes 0.1.x |

#### Infographic - How the branches relate

Two long lines, running in parallel. `main` continues forever. Releases branch off it like a half fish-bone. `_v1x` (v0.1) runs above it until the migration is complete.

```mermaid
gitGraph
    commit id: "0.0.27"
    branch _v1x
    checkout _v1x
    commit id: "MVE + Editor"
    commit id: "craft-lib align"
    checkout main
    commit id: "daily work"
    branch release-0.0.28
    checkout release-0.0.28
    commit id: "tests + patches" tag: "v0.0.28"
    checkout main
    commit id: "parity + fixes"
    branch release-0.0.32
    checkout release-0.0.32
    commit id: "tests + patches" tag: "v0.0.32"
    checkout main
    commit id: "main continues"
    checkout _v1x
    merge main id: "sync main to _v1x"
    commit id: "migration continues"
    checkout main
    commit id: "main forever"
```

Read it as:

- **Long line - `_v1x` / v0.1:** the migration line. It does not stop `main`. It becomes 0.1.x only when the migration is complete.
- **Long line - `main`:** hot, latest and greatest, the 0.0.x line from 0.0.27 onward. It continues indefinitely.
- **Short branches off `main` - `release/*`:** the fish-bone teeth. Each one is cut from one commit on `main` (for example v0.0.27, then later v0.0.32), gets tests and patches only, ships, and is deleted.
- **Sync is one way only, `main` → `_v1x`:** shown above as a merge. In practice it can also be an occasional cherry-pick of a single commit from `main` to `_v1x`, or a CI job that automates the `main` → `_v1x` sync - see Branch 3 and Open questions. Nothing merges back from `_v1x` to `main` while the migration is incomplete.

How `_v1x` is finally promoted to 0.1.x is one of the decisions this RFC asks reviewers to settle - see Open questions.

#### Version path - 0.0.27 to 0.1.x

```mermaid
flowchart LR
    A["0.0.27<br/>Current release<br/>0.0.x line on main"]
    B["0.0.x continues<br/>Parity, fixes, daily work<br/>on main"]
    C["_v1x migration<br/>MVE + Editor<br/>ArtCraft / craft-lib alignment"]
    D["0.1.x<br/>First release after<br/>migration is complete"]

    A --> B
    A --> C
    B -->|"main merged one-way into _v1x"| C
    C -->|"Migration complete"| D
```

While the migration is incomplete, releases stay on 0.0.x. The version does not move to 0.1.x early to signal progress - it moves when the work is done.

#### Branch 1 - `main` remains hot

`main` remains our hot branch. Latest and greatest goes into `main`.

Daily development, fixes, and parity work continue there as they do today, and releases from `main` stay on the 0.0.x line - the line that is at 0.0.27 today. Nothing in this proposal freezes `main`, slows it down, or makes it wait for 0.1.x.

#### Branch 2 - A throwaway cold branch for each release

When we release, we create a throwaway branch off a cut-off commit on `main`.

That branch is cold, almost frozen:

- No new features land on it.
- All release test runs happen against it.
- Only release patches - fixes needed to ship that release - go onto it.
- When the release is done, the branch is discarded.

Any fix that is also needed in the product generally must also land on `main`. A release branch must never become the only home of a fix.

```mermaid
gitGraph
    commit id: "Work on main"
    commit id: "Cut-off commit"
    branch release
    checkout release
    commit id: "Release tests"
    commit id: "Release patch only"
    checkout main
    commit id: "Daily work continues"
    commit id: "Same fix, if needed on main"
```

#### Branch 3 - `_v1x`, a parallel hot branch for 0.1.x

In parallel with `main`, a long-lived `_v1x` branch carries the migration work. When that work is complete, `_v1x` becomes the 0.1.x line.

Its rules are different from both other branches:

- It is hot. Active migration work lands there regularly.
- Merges run in one direction only: `main` → `_v1x`.
- Work from `_v1x` does not merge back into `main` while the migration is incomplete.
- It exists until the migration is complete, and not beyond that without a new decision.

**How `main` reaches `_v1x` - two ways, both one-way:**

1. **Regular merge, `main` → `_v1x`.** The default. It keeps `_v1x` current with the 0.0.x line.
2. **Occasional cherry-pick, `main` → `_v1x`.** When only one fix or feature on `main` is needed on `_v1x` now, and a full merge is not wanted yet, cherry-pick that single commit.

**Open option - CI automation:** should we set up a CI job for `main` → `_v1x` - for example, a job that opens (or performs) the sync merge on a schedule, or after each release - instead of doing every sync by hand? This RFC does not decide that. It is listed in Open questions for reviewers to settle, including what the job may do automatically and what still needs a human check.

This protects both sides. `main` is not destabilised by unfinished architecture work, and the migration work is not lost or repeatedly rebased - it keeps receiving the latest work from `main`.

```mermaid
gitGraph
    commit id: "main: daily work"
    branch _v1x
    checkout _v1x
    commit id: "0.1.x migration"
    checkout main
    commit id: "main: parity work"
    commit id: "main: urgent fix"
    checkout _v1x
    cherry-pick id: "main: urgent fix"
    commit id: "migration work"
    checkout main
    commit id: "main: more work"
    checkout _v1x
    merge main id: "main into _v1x"
    commit id: "migration continues"
```

No merge or cherry-pick in the other direction is made while the migration is incomplete. All sync between the two hot branches runs from `main` to `_v1x` only.


### How a release would run

1. Choose the cut-off commit on `main`.
2. Create `release/*` from that commit. Name it for the release it will ship.
3. Run all release tests against `release/*`.
4. Land only release patches on `release/*`. Land the same fix on `main` as well, if `main` also needs it.
5. Ship from `release/*`.
6. Delete `release/*`. It was throwaway by design.

### How the 0.1.x migration would run

1. Create `_v1x` from `main` at the current 0.0.x line (0.0.27 or a later 0.0.x cut-off agreed when the branch is created).
2. Land migration work on `_v1x` through its own pull requests: MVE / Editor formalisation, and ArtCraft / craft-lib / WordCraft alignment.
3. Merge `main` into `_v1x` regularly, on a cadence reviewers agree in this RFC. Cherry-pick single commits from `main` to `_v1x` when only one change is needed sooner. Decide in this RFC whether a CI job should automate the `main` → `_v1x` sync.
4. Do not merge or cherry-pick `_v1x` back into `main`.
5. Continue until the agreed definition of "migration complete" is met.
6. Then promote `_v1x` to 0.1.x, as a separate step - for example, a final merge into `main` followed by the first 0.1.x release, or `_v1x` becoming the new `main` for the 0.1.x line.

### Risks and trade-offs

**Drift between `main` and `_v1x`.** The longer the migration takes, the larger each merge from `main` can become. A regular merge cadence, and keeping migration changes as contained as possible, are the mitigations.

**Two hot branches need discipline.** Contributors must be clear, for each change, whether it belongs on `main`, on `_v1x`, or on both. Unclear routing will create duplicated or missing work.

**Release patches can be lost.** A patch that lands only on a throwaway release branch is deleted with it. The rule that general fixes also land on `main` must be checked during every release.

**MVE is a constraint.** Making the Editor the formal centre will slow some features at first, especially features designed around bypassing it. That cost is the point of the proposal: integration is paid for once, centrally, instead of repeatedly, feature by feature.

### Alternatives considered

**Keep only `main`, with long-lived release branches.** Rejected in this proposal because a release branch that lives on stops being frozen, and starts collecting work that belongs on `main`.

**Build 0.1.x directly on `main`.** Rejected in this proposal because unfinished migration work would land in the product people use every day, and the 0.0.x line would carry half-migrated architecture.

**Merge `_v1x` back into `main` regularly.** Rejected in this proposal because it would import the incomplete migration into `main` before it is ready. One-directional merges keep that boundary clear, and keep 0.1.x meaning "migration complete."

**Stay with MVC or MVVM.** Rejected based on experience: MVC failed in the first week, and MVVM was overkill.

### Open questions - decisions needed before adoption

1. **Branch name.** Is `_v1x` the final name for the 0.1.x migration branch, and does it follow our branch naming and protection rules?
2. **Merge cadence and automation.** How often is `main` merged into `_v1x` - weekly, at each release, or on another schedule - and who owns each merge? When is a cherry-pick used instead of a full merge? Should a CI job automate the `main` → `_v1x` sync, and if so, what may it do on its own and what needs a human check?
3. **Definition of done.** What, in concrete terms, means "the migration is complete" and NoteCraft may move from 0.0.x (currently 0.0.27) to 0.1.x?
4. **Final promotion.** When the migration is complete, does `_v1x` merge into `main` and then ship as 0.1.x, replace `main`, or follow another path?
5. **What belongs where.** Which kinds of change go to `main` only, to `_v1x` only, and to both?
6. **craft-lib alignment.** Which parts of craft-lib and WordCraft are in scope for the 0.1.x migration, and who tracks divergence?
7. **Release branch naming and lifetime.** What is the exact `release/*` naming pattern, and when exactly is a release branch deleted?

### The ask

I need your help with the coming work.

Please review this proposal for the parts I cannot settle alone:

- Does MVE describe how we actually build, and where does it not fit?
- Is the one-directional rule for `_v1x` workable in practice?
- What cadence and completion criteria would make the migration succeed instead of drift, so we can honestly move from 0.0.27 / 0.0.x to 0.1.x?

Comments, objections, and counter-proposals are welcome. Nothing in this draft is final until we agree it together.

---

**End of draft - for review first. Do not publish yet.**
