//! Send to NoteCraft on macOS (issue #818). The Print dialog's PDF menu lists what is in the
//! person's `~/Library/PDF Services` folder; a program there is run with the document's title,
//! the print options and the path of the PDF made. Send to NoteCraft is such a program: it moves
//! the PDF into the print folder, named after the document, and opens NoteCraft, which takes it
//! in, as OneNote's printer starts OneNote. It needs no administrator.

use std::path::{Path, PathBuf};

/// NoteCraft's bundle identifier, which `open -b` starts.
const BUNDLE: &str = "com.alientechsoftware.notecraft";

/// A string for `sh`, in single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

/// The program in the PDF menu, for the print folder `inbox`.
pub(super) fn service_script(inbox: &Path) -> String {
    format!(
        r#"#!/bin/sh
# Send to NoteCraft (issue #818): the Print dialog's PDF menu runs this with the document's
# title, the print options and the path of the PDF. It puts the PDF in NoteCraft's print folder,
# named after the document, and opens NoteCraft, which takes it in.
inbox={inbox}
incoming="$inbox/.incoming"
umask 077
mkdir -p "$incoming" || exit 1
name=$(printf '%s' "$1" | tr '/:' '\055\055' | cut -c1-120)
# The watcher ignores files beginning with dots or a tilde. A print title may start with either.
while :; do
    case "$name" in
        .*) name=${{name#.}} ;;
        ~*) name=${{name#\~}} ;;
        *) break ;;
    esac
done
[ -n "$name" ] || name=Printout
part="$incoming/print-$$.pdf"
cp "$3" "$part" || exit 1
dest="$inbox/$name.pdf"
n=2
while [ -e "$dest" ]; do
    dest="$inbox/$name ($n).pdf"
    n=$((n + 1))
done
mv "$part" "$dest" || exit 1
open -b {BUNDLE} >/dev/null 2>&1 || true
"#,
        inbox = quoted(&inbox.to_string_lossy())
    )
}

/// Where the program goes: the person's PDF Services folder.
fn service_path() -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME").ok_or("the home folder is not known")?;
    Ok(Path::new(&home).join("Library").join("PDF Services").join(super::PRINTER))
}

/// Adds Send to NoteCraft to the PDF menu.
pub(super) fn add(inbox: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let path = service_path()?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, service_script(inbox)).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

/// Takes it away again.
pub(super) fn remove(_inbox: &Path) -> Result<(), String> {
    match std::fs::remove_file(service_path()?) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// Whether Send to NoteCraft is in the PDF menu.
pub(super) fn installed(_inbox: &Path) -> bool {
    service_path().is_ok_and(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    #[test]
    fn the_service_quotes_the_print_folder() {
        let script = service_script(Path::new("/Users/o'brien/.config/notecraft/send-to-notecraft"));
        assert!(script.contains(r"inbox='/Users/o'\''brien/.config/notecraft/send-to-notecraft'"), "{script}");
        assert!(script.contains("open -b com.alientechsoftware.notecraft"));
    }

    /// The program as the Print dialog runs it: the PDF lands in the print folder named after the
    /// document. (`open` finds no NoteCraft on a build machine, and says nothing.)
    #[test]
    fn the_service_puts_the_pdf_in_the_print_folder() {
        let t = TempDir::new("send-to-pdf-service");
        let inbox = t.path().join("inbox");
        let service = t.path().join("Send to NoteCraft");
        std::fs::write(&service, service_script(&inbox)).expect("write");
        let pdf = t.path().join("made.pdf");
        std::fs::write(&pdf, b"%PDF-1.4 printed").expect("write");
        let status = std::process::Command::new("/bin/sh").arg(&service).arg("Notes: week 2").arg("").arg(&pdf).status().expect("run");
        assert!(status.success());
        assert_eq!(std::fs::read(inbox.join("Notes- week 2.pdf")).expect("delivered"), b"%PDF-1.4 printed");
    }

    #[test]
    fn service_titles_remain_visible_to_the_print_watcher() {
        let t = TempDir::new("send-to-pdf-service-visible");
        let inbox = t.path().join("inbox");
        let service = t.path().join("Send to NoteCraft");
        std::fs::write(&service, service_script(&inbox)).expect("write");
        let pdf = t.path().join("made.pdf");
        std::fs::write(&pdf, b"%PDF-1.4 printed").expect("write");
        for (title, name) in [("..~Notes: week 2", "Notes- week 2.pdf"), ("~..", "Printout.pdf")] {
            let status = std::process::Command::new("/bin/sh").arg(&service).arg(title).arg("").arg(&pdf).status().expect("run");
            assert!(status.success());
            assert_eq!(std::fs::read(inbox.join(name)).expect("visible print delivered"), b"%PDF-1.4 printed");
        }
    }
}
