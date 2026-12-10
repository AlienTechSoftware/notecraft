# Sync a notebook

NoteCraft has no sync of its own, and does not want any: it never signs in to a cloud service and
never uploads anything. A notebook is a folder of small files, so put your notebooks folder where
your sync tool already looks:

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

## On Android: link a folder another app shares

An Android cloud app does not always keep its files in a folder with a path. Google Drive's app,
for one, gives other apps its files only through Android's system folder picker, as an address
(`content://...`), not as a folder NoteCraft can open. For such a folder (issue #862):

1. On the computer, put the notebook in the cloud folder as above (for Google Drive, in `My Drive`
   with Google Drive for desktop).
2. On the phone, open **File > Open > Folders from other apps > Link a folder**. Android's folder
   picker opens. Choose the cloud app in its side menu, then the notebook's folder (or a folder
   of notebooks), and allow access.
3. NoteCraft copies the folder into its notebooks folder on the phone and opens the copy.
   **File > Info** names the notebook as a copy of the shared folder, not as a local notebook.

The copy and the shared folder are kept in step when NoteCraft starts, every five minutes while it
is open, and when you press **Sync now**. Each link shows when it last synced and what it sent,
received and removed. What the steps are, and who does them:

| Step | Who does it |
|---|---|
| Signing in to the cloud account | The cloud app, never NoteCraft |
| Uploading to and downloading from the cloud | The cloud app |
| Showing the folder to NoteCraft | Android's folder picker, with access you grant once |
| Copying changes between the copy on the phone and the shared folder | NoteCraft |
| Keeping both versions of a page changed in two places | NoteCraft (see below) |

How a sync treats your pages:

- A file changed on one side only is copied to the other.
- A file changed on both sides since the last sync keeps both versions. The phone's version
  stays under its own name; the other is kept beside it on both sides as
  `index-conflict-<date>-<time>.html` (or `.md`), which `notecraft-cli check` reports as a
  conflict copy. Open both and keep what you want.
- An edit beats a deletion: a page deleted on one side and edited on the other comes back.
- A file deleted in the shared folder is moved out of the phone's copy into a folder NoteCraft
  keeps beside its settings, not deleted.
- A file that cannot be read or written (no connection, no room, a file the cloud app holds) is
  listed under the link and tried again at the next sync. A folder that cannot be listed, or
  that the cloud app is still loading, is left alone, so nothing in it is taken for deleted.
- If the shared folder, or the copy on the phone, comes back empty when it held files at the last
  sync (another account, a folder emptied by mistake), the sync stops and changes nothing.
- A page open with unsaved changes when a sync brings in a newer version goes into the window's
  page conflict, as with any change made on disk by another program.

**Unlink** forgets the link and gives back the access Android granted. The copy on the phone and
the files in the shared folder both stay. If Android takes the access back (you cleared the
cloud app's data, or signed out of it), the link says NoteCraft can no longer use the folder:
unlink it and link it again.

Limits:

- Only Android links folders this way. On a computer the provider's own app keeps a real folder,
  which the table above finds.
- A cloud app that is not in the picker's side menu does not share folders with other apps. Use
  a sync app that keeps a real folder on the phone (opened with **File > Open > Browse for a
  notebook**), or copy the notebook to the phone over USB.
- What NoteCraft sees is the shared folder as the cloud app shows it on the phone. Whether a file
  has reached the cloud yet is the cloud app's to say; NoteCraft cannot see it.
- The rules above are tested against real folders on a computer. They have not yet been run
  against Google Drive's own Android app on a phone.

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
  Dropbox or WebDAV web interfaces, and has no account of its own. On Android, a folder a sync app
  keeps on the device opens as any other folder, and a folder a cloud app shares only through the
  system's folder picker can be linked (above). The browser demo cannot open a cloud notebook.
- The folder locations in the table above come from each app's documented defaults and
  configuration files. They are tested with folders laid out the same way, not on every
  provider's real app on every platform.
- NoteCraft does not merge two versions of a page. If two machines change the same page, your
  sync tool (or a linked folder's sync on Android) makes a conflict copy and the checker tells you
  where it is; you decide.
- There is no page-level history. Use a synced folder that keeps versions, or put the notebooks
  folder in git.
- The one real-world test so far was about 600 folders and 900 files in a OneDrive folder, with
  renames, moves and long paths. It is recorded in the journal of the private repository, not
  re-run for every release.
