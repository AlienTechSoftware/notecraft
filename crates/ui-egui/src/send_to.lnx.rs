//! The Send to NoteCraft printer on Linux (issue #818): a CUPS printer whose backend hands each
//! print to the person who printed it. The deb and rpm packages add it when they install; Options
//! adds it for any other build through pkexec, which asks for an administrator first. The files
//! are the ones the packages install, from `packaging/linux/cups`.
//!
//! OneNote's printer also starts OneNote. Here a systemd user unit watches the print folder and
//! starts NoteCraft when a print arrives, unless it is running already.

use std::path::Path;
use std::process::Command;

const BACKEND: &str = include_str!("../../../packaging/linux/cups/notecraft");
const DELIVER: &str = include_str!("../../../packaging/linux/cups/notecraft-print-deliver");
const PPD: &str = include_str!("../../../packaging/linux/cups/send-to-notecraft.ppd");
const ADD: &str = include_str!("../../../packaging/linux/cups/add-printer.sh");
const REMOVE: &str = include_str!("../../../packaging/linux/cups/remove-printer.sh");
const PATH_UNIT: &str = include_str!("../../../packaging/linux/cups/notecraft-print.path");
const SERVICE_UNIT: &str = include_str!("../../../packaging/linux/cups/notecraft-print.service");

/// The CUPS queue name: CUPS names hold no spaces. Its description is [`super::PRINTER`].
const QUEUE: &str = "Send_to_NoteCraft";

/// A here-document that writes `text` to `path` with `mode`. The quoted delimiter keeps the
/// shell from reading anything in it.
fn file(path: &str, mode: &str, text: &str) -> String {
    format!("mkdir -p \"$(dirname '{path}')\"\ncat > '{path}' <<'NOTECRAFT_EOF'\n{}\nNOTECRAFT_EOF\nchmod {mode} '{path}'\n", text.trim_end())
}

/// The script pkexec runs as root: the files the packages install, then the printer.
pub(super) fn add_script() -> String {
    let mut script = String::from("set -e\n");
    script.push_str(&file("/usr/lib/cups/backend/notecraft", "0700", BACKEND));
    script.push_str(&file("/usr/lib/notecraft/notecraft-print-deliver", "0755", DELIVER));
    script.push_str(&file("/usr/share/notecraft/cups/send-to-notecraft.ppd", "0644", PPD));
    script.push_str(ADD.trim_start_matches("#!/bin/sh\n"));
    script
}

/// The service unit for this copy of NoteCraft: the packages' unit starts `/usr/bin/notecraft`.
fn service_unit(exe: &Path) -> String {
    let exe = exe.to_string_lossy().replace('\\', "\\\\").replace(' ', "\\x20");
    SERVICE_UNIT.replace("ExecStart=/usr/bin/notecraft", &format!("ExecStart={exe}"))
}

/// Runs `script` as root through pkexec, which asks for an administrator first.
fn run_as_root(script: &str) -> Result<(), String> {
    let status = Command::new("pkexec").args(["/bin/sh", "-c", script]).status().map_err(|e| format!("pkexec: {e}"))?;
    match status.code() {
        Some(0) => Ok(()),
        // Dismissed, or not allowed.
        Some(126) | Some(127) => Err(crate::tl_id!("ui.printer_needs_permission").into()),
        code => Err(format!("the printer script stopped with code {code:?}")),
    }
}

fn user_unit_dir() -> Option<std::path::PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    let config = config.or_else(|| std::env::var_os("HOME").map(|home| Path::new(&home).join(".config")))?;
    Some(config.join("systemd/user"))
}

/// Starts NoteCraft when a print arrives, for this person: the units in their systemd folder.
/// A help, not the printer: when there is no systemd it is skipped.
fn start_on_print() {
    let Some(units) = user_unit_dir() else { return };
    let Ok(exe) = std::env::current_exe() else { return };
    if std::fs::create_dir_all(&units).is_err()
        || std::fs::write(units.join("notecraft-print.path"), PATH_UNIT).is_err()
        || std::fs::write(units.join("notecraft-print.service"), service_unit(&exe)).is_err()
    {
        return;
    }
    let _ = Command::new("systemctl").args(["--user", "daemon-reload"]).status();
    let _ = Command::new("systemctl").args(["--user", "enable", "--now", "notecraft-print.path"]).status();
}

/// Adds the printer. `Err` says why it was not added.
pub(super) fn add(_inbox: &Path) -> Result<(), String> {
    run_as_root(&add_script())?;
    start_on_print();
    Ok(())
}

/// Takes the printer away, and stops starting NoteCraft on a print.
pub(super) fn remove(_inbox: &Path) -> Result<(), String> {
    run_as_root(REMOVE)?;
    let _ = Command::new("systemctl").args(["--user", "disable", "--now", "notecraft-print.path"]).status();
    if let Some(units) = user_unit_dir() {
        let _ = std::fs::remove_file(units.join("notecraft-print.path"));
        let _ = std::fs::remove_file(units.join("notecraft-print.service"));
    }
    Ok(())
}

/// Whether the printer is there, from the printers CUPS lists.
pub(super) fn installed(_inbox: &Path) -> bool {
    craft_print::printers().iter().any(|p| p.name == QUEUE || p.description == super::PRINTER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;

    #[test]
    fn the_add_script_writes_the_packaged_files_then_adds_the_printer() {
        let script = add_script();
        for path in
            ["/usr/lib/cups/backend/notecraft", "/usr/lib/notecraft/notecraft-print-deliver", "/usr/share/notecraft/cups/send-to-notecraft.ppd"]
        {
            assert!(script.contains(&format!("cat > '{path}'")), "{path}");
        }
        assert!(script.contains("chmod 0700 '/usr/lib/cups/backend/notecraft'"), "the backend runs as root");
        assert!(script.contains("lpadmin -p Send_to_NoteCraft"));
        assert!(!BACKEND.contains("NOTECRAFT_EOF") && !DELIVER.contains("NOTECRAFT_EOF") && !PPD.contains("NOTECRAFT_EOF"));
    }

    #[test]
    fn the_service_starts_this_copy_of_notecraft() {
        let unit = service_unit(Path::new("/opt/Note Craft/notecraft"));
        assert!(unit.contains("ExecStart=/opt/Note\\x20Craft/notecraft"), "{unit}");
    }

    /// The backend names the device it offers when CUPS asks with no arguments.
    #[test]
    fn the_backend_names_its_device() {
        let t = TempDir::new("send-to-backend");
        let backend = t.path().join("notecraft");
        std::fs::write(&backend, BACKEND).expect("write");
        let out = Command::new("/bin/sh").arg(&backend).output().expect("run");
        assert!(out.status.success());
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "file notecraft:/ \"NoteCraft\" \"Send to NoteCraft\"");
    }

    /// A print handed over goes into the print folder named after its title, complete, and a
    /// second with the same title does not overwrite the first.
    #[test]
    fn a_delivered_print_is_named_after_its_title() {
        use std::io::Write;
        let t = TempDir::new("send-to-deliver");
        let deliver = t.path().join("deliver");
        std::fs::write(&deliver, DELIVER).expect("write");
        let home = t.path().join("home");
        let custom = t.path().join("custom config");
        for config in [None, Some(custom.as_path())] {
            for job in ["7", "8"] {
                let mut command = Command::new("/bin/sh");
                command.env_remove("XDG_CONFIG_HOME").env_remove("XDG_RUNTIME_DIR");
                if let Some(config) = config {
                    command.env("XDG_CONFIG_HOME", config);
                }
                let mut child =
                    command.arg(&deliver).arg(&home).arg("Router: log/2").arg(job).stdin(std::process::Stdio::piped()).spawn().expect("run");
                child.stdin.take().expect("stdin").write_all(b"%PDF-1.4 printed").expect("pipe");
                assert!(child.wait().expect("wait").success());
            }
            let inbox = config.map_or_else(|| home.join(".config"), Path::to_path_buf).join("notecraft/send-to-notecraft");
            assert_eq!(std::fs::read(inbox.join("Router- log-2.pdf")).expect("first"), b"%PDF-1.4 printed");
            assert!(inbox.join("Router- log-2 (2).pdf").is_file(), "the second keeps its own name");
            assert_eq!(std::fs::read_dir(inbox.join(".incoming")).map(|d| d.count()).unwrap_or(9), 0, "nothing half written is left");
        }
    }
}
