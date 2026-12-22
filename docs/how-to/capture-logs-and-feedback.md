# Capture logs and send feedback

NoteCraft keeps your notes, settings, logs, and telemetry on your device. Nothing is
sent over the network automatically. When you find a bug, a visual fault, or a crash,
you can collect diagnostic logs locally and attach them to an issue or feedback report.

## Choose a diagnostics level

Open **File > Options > Privacy and diagnostics**. Under **Local diagnostics and usage**,
**This session** shows the active collection level. When a session exists, the current
session identifier and folder identify the data available for export. **Next launch**
controls collection after restarting NoteCraft.

Five levels are available:

| Level | What it records |
|---|---|
| `none` | Records nothing. Default in release builds. |
| `usage` | Records user interface navigation and feature actions. |
| `warning` | Records warnings and usage events. |
| `error` | Records errors, warnings, and usage events. |
| `debug` | Records detailed diagnostic traces across all subsystems. |

To troubleshoot a problem:

1. Open **File**, then **Options**.
2. Under **Privacy and diagnostics**, set **Next launch** to **Debug**.
3. Restart NoteCraft. Check **This session**, then repeat the action that failed.
4. Return to **File** -> **Options** to export the log.

## Export session diagnostics (ZIP)

The **Options** page provides three buttons for session data:

- **Export current session ZIP**: prompts you for a save location and packages the
  active session into a `.zip` file named `notecraft-<session-id>-telemetry.zip`.
  Exporting copies the session into the archive and leaves the session folder where it
  is: NoteCraft is still writing to it. Use **Clear telemetry** to delete it.
- **Open telemetry folder**: opens the diagnostics directory in your file manager.
- **Clear telemetry**: deletes existing local session folders when you want to free disk
  space.

### What the session archive contains

The exported ZIP archive contains two files:

- `manifest.json`: records the schema version, session identifier, logging level, and
  build profile (production or debug).
- `events.jsonl`: records timestamped JSON lines for each event.

A field value that contains a path is replaced whole with `[path]` before it is recorded,
so directory and user names do not reach `events.jsonl`. Values that are not paths, such
as counts and setting names, are kept.

## The application log (notecraft.log)

NoteCraft also writes a plain-text log file named `notecraft.log` in the configuration
directory outside your notebooks:

- Windows: `%APPDATA%\NoteCraft\notecraft.log`
- Linux and macOS: `~/.config/notecraft/notecraft.log`

Each line records the UTC timestamp, log level, and message. Panic backtraces, GPU
initialization errors, and windowing failures are written here. The start line names the
executable file and the number of arguments, not their values, and paths under your home
folder are shown with `~` in place of the home folder, so a pasted line does not publish
your account name. Other lines can still name folders outside your home folder; read a
line before pasting it. When the file reaches
1 MB, it rotates to `notecraft.log.old`.

If NoteCraft fails to open or closes unexpectedly before you can reach the **Options**
screen, check `notecraft.log` directly. You can also run NoteCraft with debug logging
enabled from your terminal by setting the `RUST_LOG` environment variable:

```sh
RUST_LOG=debug notecraft
```

## How to send actionable feedback

When submitting a bug report or feedback on the project issue tracker
(<https://github.com/AlienTechSoftware/notecraft/issues>):

1. **Steps to reproduce**: list the exact actions that lead to the issue.
2. **Expected behavior**: describe what should have happened.
3. **Observed behavior**: describe what actually happened, including any error message.
4. **Environment**: your operating system, screen scaling, and NoteCraft version (found
   under **File** -> **About**).
5. **Logs**: attach the exported telemetry ZIP or paste relevant lines from
   `notecraft.log`.
