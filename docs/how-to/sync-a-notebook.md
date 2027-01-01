# Sync a notebook

NoteCraft has no sync of its own, and does not want any. A notebook is a folder of small files,
so put your notebooks folder where your sync tool already looks:

```sh
notecraft --notebooks "C:\Users\you\OneDrive\Notes"
```

OneDrive, Dropbox, Google Drive, iCloud Drive, Syncthing, a network share or a git repository
all work the same way, because none of them has to understand NoteCraft: they copy files.

## Keep one notebook in the cloud and open it from every device

You do not need to move the whole notebooks folder. One notebook can live in a cloud folder and
be opened from each computer that has the same folder (issue #730). NoteCraft finds the folders
of these desktop apps by itself:

| Provider | Windows | macOS | Linux |
|---|---|---|---|
| OneDrive | the `OneDrive`, `OneDriveConsumer` and `OneDriveCommercial` variables the app sets | `~/Library/CloudStorage/OneDrive-*` | `sync_dir` in `~/.config/onedrive/config` (the open source `onedrive` client), else `~/OneDrive` |
| Google Drive | `My Drive` on the Google Drive for desktop drive (`G:` by default), or `~/My Drive` when mirrored | `~/Library/CloudStorage/GoogleDrive-*/My Drive` | no official app; `~/Insync/<account>/Google Drive` or `My Drive` (Insync), else `~/GoogleDrive` or `~/Google Drive` (rclone) |
| Dropbox | `personal` and `business` paths in `%APPDATA%\Dropbox\info.json` or `%LOCALAPPDATA%\Dropbox\info.json`, else `~/Dropbox` | `~/.dropbox/info.json`, `~/Library/CloudStorage/Dropbox*`, else `~/Dropbox` | `~/.dropbox/info.json`, else `~/Dropbox` |
| kDrive (Infomaniak) | `~/kDrive` | `~/Library/CloudStorage/kDrive*`, `~/kDrive` | `~/kDrive` |
| Nextcloud | every `localPath` in `%APPDATA%\Nextcloud\nextcloud.cfg`, else `~/Nextcloud` | `~/Library/Preferences/Nextcloud/nextcloud.cfg`, `~/Library/CloudStorage/Nextcloud*`, else `~/Nextcloud` | `~/.config/Nextcloud/nextcloud.cfg`, else `~/Nextcloud` |
| ownCloud | every `localPath` in `owncloud.cfg` (`%APPDATA%` or `%LOCALAPPDATA%`), else `~/ownCloud` | `~/Library/Preferences/ownCloud/owncloud.cfg`, else `~/ownCloud` | `~/.config/ownCloud/owncloud.cfg`, else `~/ownCloud` |
| pCloud | the `P:` drive, where `%LOCALAPPDATA%\pCloud` exists | `~/pCloud Drive` | `~/pCloudDrive` |
| iCloud Drive | `~/iCloudDrive` | `~/Library/Mobile Documents/com~apple~CloudDocs` | none |

Only folders that exist are shown. In the window:

- **File > New > Cloud storage** has a button for each folder found. It asks for the notebook's
  name and makes the notebook in that folder.
- **File > Open > Cloud storage** opens the folder chooser in that cloud folder. Pick a notebook,
  a folder of notebooks, or an empty folder to make into one.
- **File > Info** says which cloud a notebook is stored in.

From a script, `cloud.folders` lists the folders found, and `notebook.create` takes a `folder`:

```sh
notecraft-cli run cloud.folders
notecraft-cli run notebook.create name="Family recipes" folder="C:\Users\you\Dropbox"
```

NoteCraft never signs in to any of these services and never uploads anything. The provider's
own app does the syncing, so it has to be installed and running on each device. A folder in a
place NoteCraft does not know (a network share, an rclone mount, a Syncthing folder) is opened
with **File > Open > Browse for a notebook**, as before.

Online-only files: Google Drive for desktop, OneDrive and Dropbox can keep files in the cloud
until they are opened. NoteCraft reads a page when it is shown, which makes the app download it
first; the first open of a large notebook can be slow. Marking the notebook's folder "available
offline" (or "always keep on this device") avoids that.

## Why the folder format is shaped the way it is

Sync tools are happiest with many small files and no central index, and that is what a notebook
is. The rules that keep them happy, all checked by `notecraft-cli check`:

- **Short names.** A folder name is at most 64 characters and a path at most 255, so a deep
  notebook still fits in the limits a sync client imposes.
- **Safe names.** No reserved names (`CON`, `PRN`, `AUX`, ...), no trailing dots or spaces, no
  characters Windows refuses. A title keeps its own spelling; only the folder name is made safe.
- **One file per page.** Editing a page rewrites one small file, so two machines rarely touch
  the same bytes.
- **Atomic writes.** A page is written to a temporary file and renamed over the old one, so a
  sync client never sees a half-written page.
- **Conflict copies are noticed.** When a sync tool leaves `index (conflicted copy).md` or
  `index-PC-NAME.md` beside your page, the checker reports it:

  ```sh
  notecraft-cli check my-notebook
  ```

## What is not handled

- No direct connection to a cloud service: NoteCraft does not use the OneDrive, Google Drive,
  Dropbox or WebDAV web interfaces, so a device without the provider's desktop app (Android, the
  browser demo) cannot open a cloud notebook through NoteCraft. On Android, a folder a sync app
  keeps on the device can be opened as any other folder.
- The folder locations in the table above come from each app's documented defaults and
  configuration files. They are tested with folders laid out the same way, not on every
  provider's real app on every platform.
- NoteCraft does not merge the conflict copies a sync tool makes. If two machines change the same
  page before either has the other's version, the checker tells you where the copy is; you decide.
  A newer version that arrives while the page is open on the desktop or on Android does join what you are
  writing, when the two changed different paragraphs (see [Note windows](../note-windows.md)).
- There is no page-level history. Use a synced folder that keeps versions, or put the notebooks
  folder in git.
- The one real-world test so far was about 600 folders and 900 files in a OneDrive folder, with
  renames, moves and long paths. It is recorded in the journal of the private repository, not
  re-run for every release.
