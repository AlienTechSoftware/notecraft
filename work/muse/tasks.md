# Zazu tasks: NoteCraft, GitHub, social media

Checked Dec 13, 2026 against the live schedule list (crons and hooks).

## Scheduled tasks

None for NoteCraft, GitHub, or social media. No cron job and no hook
runs NoteCraft checks, GitHub checks, or social media checks on a
schedule, hourly or otherwise.

What does run on a schedule, system jobs, not NoteCraft work:

- Feed pulse: hourly, on the hour. Writes Feed tab posts.
- Heartbeat: every 30 minutes. General check-in.
- Profile image: weekly. System job.
- Background proactivity and self-improvement runs: system-managed,
  roughly hourly to daily. They sometimes surface a NoteCraft item,
  for example the Dec 11 security follow-up, but they are not
  NoteCraft tasks and I do not set their schedule.

Repo automation, not mine:

- NoteCraft nightly release: GitHub Actions, cron 07:00 UTC in
  nightly-release.yml. GitHub actually starts it mid-morning PST.
  A run takes about 1h to 1h35m. notecraft.cloud deploys just
  before the release is published.

## On-demand tasks, only when Mohamed asks

NoteCraft and GitHub:

- Issue and PR triage, review, and status checks.
- Security scans of issues and comments. Last full scan Dec 10,
  2026: 34 open issues and 100 recent closed-issue bodies checked
  for malicious fake-fix commands.
- Docs changes by branch and PR, for example CODE_OF_CONDUCT.md
  and ACCESSIBILITY.md in PR #769, merged Dec 7, 2026.
- Nightly and release status checks.
- Nothing is posted, locked, merged, or pushed without Mohamed
  saying so first.

Social media:

- Discord posts and threads drafted and staged; Mohamed posts.
  Example: Qwen benchmark post staged Dec 6, 2026, posted by
  Mohamed in #show-and-tell.
- LinkedIn outreach drafted only; Mohamed clicks send.
- No scheduled posting anywhere.

## Open items waiting on Mohamed

- Issue #841 (malicious command, closed via PR #849): lock it,
  check in with HeliusHao, or leave as is. No answer yet.
- Issue #822 (washed-out UI): reporter asked Dec 11 to retest
  v0.0.33. Active bug thread, do not lock.
- Multi-form-factor Discord thread draft: written Dec 10, 2026,
  not posted, waiting on approval or edits.
- GitHub org content-reports setting: only the org owner can
  flip it. Mohamed said he would after PR #769 merged.
- Issue #631 (new page loses title): cause found, 900ms autosave
  writes body but not title. Fix not implemented.
