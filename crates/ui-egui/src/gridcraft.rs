//! Handing a table to GridCraft, the spreadsheet beside this one.
//!
//! OneNote's Table tab ends with Convert to Excel Spreadsheet. NoteCraft has no Excel to
//! hand a table to, and would not reach for one: GridCraft is the open spreadsheet from
//! the same workshop, so the table goes there instead.
//!
//! Nothing here is required. When GridCraft is not installed the button is greyed and the
//! page carries on exactly as before; the table is written out as a CSV file beside the
//! page, which is a file anything can read, GridCraft included.

use notecraft_formats::markdown::Block;
use std::path::{Path, PathBuf};

/// Where GridCraft is, if it is installed.
///
/// Looked for in the places an installed app is: on the PATH, in the folders the Windows
/// installer and the ArtCraft Launcher use, and on Windows wherever the installer recorded
/// it, so a copy installed to a folder of the user's choosing is found too (issue #997). On Linux
/// an AppImage is looked for last: its file name has its version, so it is never just `gridcraft`
/// (issue #1364).
/// Nothing is run to find out; the window asks once, when it opens.
pub fn installed() -> Option<PathBuf> {
    let name = if cfg!(target_os = "windows") { "gridcraft.exe" } else { "gridcraft" };
    let on_path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    found_in(on_path.iter().chain(known_homes().iter()), name)
        .or_else(elsewhere)
        // macOS keeps an app in a bundle, with the binary inside it.
        .or_else(|| {
            let bundle = PathBuf::from("/Applications/GridCraft.app/Contents/MacOS/gridcraft");
            bundle.is_file().then_some(bundle)
        })
}

/// Where the Windows installer recorded GridCraft: its `App Paths` entry, or the folder of its
/// uninstall record. A GridCraft installed to `D:\Tools` is found here and nowhere else.
#[cfg(windows)]
fn elsewhere() -> Option<PathBuf> {
    craft_update::detect::windows::registered_exe(&craft_update::suite::GRIDCRAFT)
}

/// The newest GridCraft AppImage in the folders AppImages are kept in.
#[cfg(target_os = "linux")]
fn elsewhere() -> Option<PathBuf> {
    newest_appimage(&craft_update::detect::linux::appimage_dirs())
}

/// The newest GridCraft AppImage in `dirs` that can be started here. A download is not executable
/// until the user makes it so, and one for another processor does not run. Only a name with a
/// version says which processor it is for, as in `gridcraft-0.20.0-linux-x86_64.AppImage`.
#[cfg(target_os = "linux")]
fn newest_appimage(dirs: &[PathBuf]) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let here = format!("-linux-{}", std::env::consts::ARCH);
    let runs_here =
        |file: &Path| file.file_stem().and_then(|name| name.to_str()).is_some_and(|name| !name.contains("-linux-") || name.ends_with(&here));
    let may_run = |file: &Path| std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
    let found = craft_update::detect::linux::appimages_in(&craft_update::suite::GRIDCRAFT, dirs);
    found.into_iter().map(|(file, _)| file).find(|file| runs_here(file) && may_run(file))
}

#[cfg(not(any(windows, target_os = "linux")))]
fn elsewhere() -> Option<PathBuf> {
    None
}

/// The first of `dirs` that holds a file called `name`.
pub fn found_in<'a>(dirs: impl Iterator<Item = &'a PathBuf>, name: &str) -> Option<PathBuf> {
    dirs.map(|d| d.join(name)).find(|exe| exe.is_file())
}

/// The folders an installer puts GridCraft in, beside the PATH.
fn known_homes() -> Vec<PathBuf> {
    let mut homes = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(dir) = std::env::var_os(var) {
            homes.extend(homes_under(&PathBuf::from(dir)));
        }
    }
    homes.push(PathBuf::from("/usr/local/bin"));
    homes.push(PathBuf::from("/usr/bin"));
    homes
}

/// The folders under one Windows root (Program Files, or local app data) that an installer
/// may put GridCraft in: its own folder, the per-user `Programs` folder, and the ArtCraft
/// Launcher's `ArtCraft` folder for the suite.
fn homes_under(root: &Path) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    for base in [root.to_path_buf(), root.join("Programs")] {
        homes.push(base.join("GridCraft"));
        homes.push(base.join("ArtCraft").join("GridCraft"));
    }
    homes
}

/// Writes the table beside the page and opens it in GridCraft.
///
/// The file stays: a spreadsheet saved over it is a file in the page's own folder, which
/// is where everything else a page carries lives.
pub fn hand_over(exe: &Path, page_dir: &Path, name: &str, block: &Block) -> std::io::Result<PathBuf> {
    let file = write_csv(page_dir, name, block)?;
    std::process::Command::new(exe).arg(&file).spawn()?;
    Ok(file)
}

/// Writes the table beside the page as `<name>.csv` and returns the file.
pub fn write_csv(page_dir: &Path, name: &str, block: &Block) -> std::io::Result<PathBuf> {
    let csv = notecraft_formats::csv::from_table(block)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "that block is not a table"))?;
    let file = page_dir.join(format!("{name}.csv"));
    std::fs::write(&file, csv)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::markdown::parse;

    #[test]
    fn it_is_found_in_the_first_folder_that_holds_it() {
        let t = notecraft_store::testing::TempDir::new("gridcraft-find");
        let (empty, here) = (t.path().join("empty"), t.path().join("here"));
        std::fs::create_dir_all(&empty).expect("dir");
        std::fs::create_dir_all(&here).expect("dir");
        std::fs::write(here.join("gridcraft.exe"), b"not really").expect("exe");
        let dirs = [empty.clone(), here.clone()];
        assert_eq!(found_in(dirs.iter(), "gridcraft.exe"), Some(here.join("gridcraft.exe")));
        assert_eq!(found_in(dirs.iter(), "something-else.exe"), None, "nothing is invented");
        assert_eq!(found_in(std::iter::empty(), "gridcraft.exe"), None);
    }

    /// Issue #1364: the newest version that can be started is taken, whichever folder it is in.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_newest_appimage_that_may_be_run_is_found() {
        use std::os::unix::fs::PermissionsExt;
        let here = std::env::consts::ARCH;
        let other = if here == "x86_64" { "aarch64" } else { "x86_64" };
        let t = notecraft_store::testing::TempDir::new("gridcraft-appimage");
        let (apps, bin) = (t.path().join("Applications"), t.path().join("bin"));
        let dirs = [apps.clone(), t.path().join("missing"), bin.clone()];
        assert_eq!(newest_appimage(&dirs), None, "nothing is invented");
        let add = |dir: &Path, name: String, mode: u32| {
            std::fs::create_dir_all(dir).expect("dir");
            let file = dir.join(name);
            std::fs::write(&file, b"not really").expect("file");
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).expect("mode");
            file
        };
        add(&apps, format!("wordcraft-0.22.0-linux-{here}.AppImage"), 0o755);
        add(&apps, format!("gridcraft-0.22.0-linux-{here}.AppImage"), 0o644);
        add(&apps, format!("gridcraft-0.23.0-linux-{other}.AppImage"), 0o755);
        assert_eq!(newest_appimage(&dirs), None, "another app, a file that may not be run, and one for another processor");
        let plain = add(&bin, "gridcraft.appimage".into(), 0o755);
        assert_eq!(newest_appimage(&dirs), Some(plain), "a name with no version does not say");
        let old = add(&apps, format!("gridcraft-0.9.0-linux-{here}.AppImage"), 0o755);
        assert_eq!(newest_appimage(&dirs), Some(old));
        let new = add(&bin, format!("gridcraft-0.20.0-linux-{here}.AppImage"), 0o755);
        assert_eq!(newest_appimage(&dirs), Some(new), "0.20 is newer than 0.9");
    }

    #[test]
    fn the_artcraft_launchers_folder_is_one_of_the_homes() {
        let root = PathBuf::from("C:/Program Files");
        let homes = homes_under(&root);
        assert!(homes.contains(&root.join("ArtCraft").join("GridCraft")), "{homes:?}");
        assert!(homes.contains(&root.join("GridCraft")), "{homes:?}");
        assert!(homes.contains(&root.join("Programs").join("ArtCraft").join("GridCraft")), "{homes:?}");
    }

    #[test]
    fn the_table_is_written_beside_the_page() {
        let t = notecraft_store::testing::TempDir::new("gridcraft-csv");
        let page = t.path().join("page");
        std::fs::create_dir_all(&page).expect("dir");
        let table = parse("| a | b |\n|---|---|\n| 1 | 2 |\n").remove(0);
        let file = write_csv(&page, "table-1", &table).expect("write");
        assert_eq!(file, page.join("table-1.csv"));
        assert_eq!(std::fs::read_to_string(&file).expect("read"), "a,b\n1,2\n");

        let para = parse("just words\n").remove(0);
        assert!(write_csv(&page, "nope", &para).is_err(), "a paragraph is not a table");
    }
}
