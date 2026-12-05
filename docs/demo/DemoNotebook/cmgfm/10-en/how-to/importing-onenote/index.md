---
id: 42a8b62a48f81f58952a
title: "Import OneNote into NoteCraft"
order: 95
created: 2026-10-18T00:00:00Z
updated: 2026-10-18T00:00:00Z
tags: []
---

NoteCraft's native reader imports supported OneNote sections into its plain folder format. The
source stays unchanged. Sections it cannot read are listed with recovery steps; open each in
OneNote and save it as a `.one` section before retrying. Unlock password-protected sections first.

On **File > Open**, use the two import actions:

- **Import notebook folder** imports a complete folder tree.
- **Import file** imports one `.one` section file.

![Import actions](assets/import-open.png)

## Import notebook folder

Choose **Import notebook folder** and select a folder such as `2026`. The folder name becomes
the notebook name. Nested folders become section groups, and `.one` files become sections. Pages
and nested pages keep their names and hierarchy.

## Import file

Choose **Import file** and select one `.one` file. NoteCraft creates a notebook named after the
file and places the imported section inside it.

## What happens during import

NoteCraft creates the destination inside the configured notebooks folder, opens the imported
notebook after a successful import, and adds it to Recently opened. The original OneNote files
are never changed. A progress dialog shows the current section and lets you cancel safely.

If a notebook with the same name already exists, NoteCraft avoids overwriting it by adding a
Windows-style suffix: `2026`, `2026 (1)`, `2026 (2)`, and so on.

Folder imports recurse through nested folders. Folders become section groups, `.one` files become
sections, and pages and nested pages keep their names and hierarchy.

![Notebook view](assets/imported-notebook.png)

While an import is running, NoteCraft shows one themed progress dialog with the current section,
progress count, and a Cancel import button.

![Import progress](assets/import-progress.png)

Encrypted or unsupported sections are reported in the imported notebook's `import-errors.txt`.
Readable sections still open when a folder contains a mixture of readable and unsupported files.
