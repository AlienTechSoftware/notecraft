//! The Send to NoteCraft printer on Windows (issue #818).
//!
//! The printer uses the driver Windows ships, Microsoft Print To PDF, with a local port that is a
//! file in the print folder: every job is written there as a PDF without asking for a name, and
//! the window takes it in ([`super::Watcher`]). Adding a printer needs an administrator, so the
//! script runs elevated, and Windows asks the person first.
//!
//! OneNote's printer also starts OneNote. Here the same script turns on the print service's own
//! log and adds a task for the person: when a job printed on Send to NoteCraft is logged, the task
//! starts NoteCraft unless it is running already.

use std::path::Path;
use std::process::Command;

/// The file the printer's port writes each job to, in the print folder.
const PORT_FILE: &str = "Send to NoteCraft.pdf";
/// The task that starts NoteCraft after a print.
const TASK: &str = "NoteCraft Send to NoteCraft";

/// A string for a PowerShell script, in single quotes, where only `'` needs doubling.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// The script that adds the printer, its port and the task that starts NoteCraft for `user`.
pub(super) fn add_script(inbox: &Path, exe: &Path, user: &str) -> String {
    let port = inbox.join(PORT_FILE);
    let printer = quoted(super::PRINTER);
    let start = format!(
        "if (-not (Get-Process -Name {} -ErrorAction SilentlyContinue)) {{ Start-Process -FilePath {} }}",
        quoted(&exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "notecraft".into())),
        quoted(&exe.to_string_lossy())
    );
    let encoded = encoded_command(&start);
    let query = format!(
        "<QueryList><Query Id=\"0\" Path=\"Microsoft-Windows-PrintService/Operational\"><Select Path=\"Microsoft-Windows-PrintService/Operational\">*[System[EventID=307]] and *[UserData[DocumentPrinted[Param5='{}']]]</Select></Query></QueryList>",
        super::PRINTER
    );
    [
        "$ErrorActionPreference = 'Stop'".to_string(),
        format!("New-Item -ItemType Directory -Force -Path {} | Out-Null", quoted(&inbox.to_string_lossy())),
        format!("$port = {}", quoted(&port.to_string_lossy())),
        "if (-not (Get-PrinterPort -Name $port -ErrorAction SilentlyContinue)) { Add-PrinterPort -Name $port }".into(),
        format!("if (Get-Printer -Name {printer} -ErrorAction SilentlyContinue) {{ Remove-Printer -Name {printer} }}"),
        format!("Add-Printer -Name {printer} -DriverName 'Microsoft Print To PDF' -PortName $port"),
        // Starting NoteCraft on a print is a help, not the printer: it may fail on its own.
        "try {".into(),
        "  wevtutil sl Microsoft-Windows-PrintService/Operational /e:true".into(),
        "  $class = Get-CimClass -ClassName MSFT_TaskEventTrigger -Namespace Root/Microsoft/Windows/TaskScheduler".into(),
        "  $trigger = $class | New-CimInstance -ClientOnly".into(),
        "  $trigger.Enabled = $true".into(),
        format!("  $trigger.Subscription = {}", quoted(&query)),
        format!(
            "  $action = New-ScheduledTaskAction -Execute 'powershell.exe' -Argument {}",
            quoted(&format!("-NoProfile -WindowStyle Hidden -EncodedCommand {encoded}"))
        ),
        format!("  $principal = New-ScheduledTaskPrincipal -UserId {} -LogonType Interactive", quoted(user)),
        format!("  Register-ScheduledTask -TaskName {} -Trigger $trigger -Action $action -Principal $principal -Force | Out-Null", quoted(TASK)),
        "} catch { exit 3 }".into(),
    ]
    .join("\r\n")
}

/// The script that takes the printer, its port and the task away again.
pub(super) fn remove_script(inbox: &Path) -> String {
    let printer = quoted(super::PRINTER);
    [
        "$ErrorActionPreference = 'Stop'".to_string(),
        format!("if (Get-Printer -Name {printer} -ErrorAction SilentlyContinue) {{ Remove-Printer -Name {printer} }}"),
        format!("$port = {}", quoted(&inbox.join(PORT_FILE).to_string_lossy())),
        "if (Get-PrinterPort -Name $port -ErrorAction SilentlyContinue) { Remove-PrinterPort -Name $port }".into(),
        format!("Unregister-ScheduledTask -TaskName {} -Confirm:$false -ErrorAction SilentlyContinue", quoted(TASK)),
    ]
    .join("\r\n")
}

/// A script as `powershell -EncodedCommand` takes it: UTF-16LE in base64, so no quoting can break.
fn encoded_command(script: &str) -> String {
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    crate::control::base64(&bytes)
}

/// Runs `script` as an administrator: Windows asks the person first. Waits for it to finish.
fn run_elevated(script: &str) -> Result<i32, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let inner = format!("-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}", encoded_command(script));
    let outer = format!(
        "try {{ $p = Start-Process -FilePath 'powershell.exe' -Verb RunAs -Wait -PassThru -WindowStyle Hidden -ArgumentList {}; exit $p.ExitCode }} catch {{ exit 2 }}",
        quoted(&inner)
    );
    let status = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded_command(&outer)])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    Ok(status.code().unwrap_or(1))
}

/// Adds the printer. `Err` says why it was not added.
pub(super) fn add(inbox: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let user = match (std::env::var("USERDOMAIN"), std::env::var("USERNAME")) {
        (Ok(domain), Ok(name)) => format!("{domain}\\{name}"),
        (_, Ok(name)) => name,
        _ => return Err("the user's name is not known".into()),
    };
    match run_elevated(&add_script(inbox, &exe, &user))? {
        0 => Ok(()),
        2 => Err(crate::tl_id!("ui.printer_needs_permission").into()),
        // The printer is there; only starting NoteCraft on a print could not be set up.
        3 => Ok(()),
        code => Err(format!("the printer script stopped with code {code}")),
    }
}

/// Takes the printer away.
pub(super) fn remove(inbox: &Path) -> Result<(), String> {
    match run_elevated(&remove_script(inbox))? {
        0 => Ok(()),
        2 => Err(crate::tl_id!("ui.printer_needs_permission").into()),
        code => Err(format!("the printer script stopped with code {code}")),
    }
}

/// Whether the printer is there, from the printers Windows lists.
pub(super) fn installed(_inbox: &Path) -> bool {
    craft_print::printers().iter().any(|p| p.name == super::PRINTER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_add_script_names_the_port_file_in_the_print_folder_with_quotes_doubled() {
        let inbox = Path::new(r"C:\Users\O'Brien\AppData\Roaming\NoteCraft\send-to-notecraft");
        let script = add_script(inbox, Path::new(r"C:\Program Files\NoteCraft\notecraft.exe"), r"PC\O'Brien");
        assert!(script.contains(r"$port = 'C:\Users\O''Brien\AppData\Roaming\NoteCraft\send-to-notecraft\Send to NoteCraft.pdf'"), "{script}");
        assert!(script.contains("Add-Printer -Name 'Send to NoteCraft' -DriverName 'Microsoft Print To PDF' -PortName $port"));
        assert!(script.contains(r"-UserId 'PC\O''Brien'"));
        assert!(script.contains("Param5=''Send to NoteCraft''"), "the task starts only for this printer");
        let remove = remove_script(inbox);
        assert!(remove.contains("Remove-Printer -Name 'Send to NoteCraft'") && remove.contains("Remove-PrinterPort -Name $port"));
    }

    #[test]
    fn an_encoded_command_is_utf16_in_base64() {
        // "a" is 61 00 in UTF-16LE.
        assert_eq!(encoded_command("a"), "YQA=");
    }
}
