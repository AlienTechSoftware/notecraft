//! The MCP server's client (`notecraft_mcp::Remote`) against the real window and its real control
//! channel. The window runs in a process of its own, because closing it has to close its
//! connections and free its port, as it does for a person. That process is this test program,
//! started again to run only `window_process`.

use egui_kittest::Harness;
use notecraft_engine::Session;
use notecraft_mcp::{Backend, Remote};
use notecraft_store::Settings;
use notecraft_store::testing::TempDir;
use notecraft_ui_egui::NoteCraftApp;
use notecraft_ui_egui::control::start;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, mpsc};
use std::time::Duration;

/// The folder of the window's settings and notebooks. Only a window process has it.
const FOLDER: &str = "NOTECRAFT_TEST_WINDOW_FOLDER";
/// The port to listen on, 0 for any free one.
const PORT: &str = "NOTECRAFT_TEST_WINDOW_PORT";
/// The command at which the window process ends, after the request arrived and before it is answered.
const ENDS_AT: &str = "NOTECRAFT_TEST_WINDOW_ENDS_AT";
/// Marks the lines a window process prints for the test, among those of the test program.
const MARK: &str = "window: ";
/// Longer than any step takes on a busy machine.
const LIMIT: Duration = Duration::from_secs(60);

/// The window itself. Does nothing in an ordinary test run.
#[test]
fn window_process() {
    let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else { return };
    let port = std::env::var(PORT).ok().and_then(|p| p.parse().ok()).expect("port");
    let ends_at = std::env::var(ENDS_AT).ok();

    let settings = Settings::at(folder.join("settings.toml"));
    settings.set("privacy_welcome_seen", "true").expect("settings");
    let session = Session::new(&folder.join("notebooks"), settings).expect("session");
    let (server, requests) = start(port, &folder, egui::Context::default()).expect("start");
    println!("{MARK}{}", server.port);

    // Notes each request on its way from the control channel to the window.
    let (to_window, from_channel) = channel();
    std::thread::spawn(move || {
        for request in requests {
            let command = request.params["command"].as_str().unwrap_or(&request.method).to_string();
            println!("{MARK}{command}");
            if ends_at.as_ref() == Some(&command) {
                std::process::exit(0);
            }
            if to_window.send(request).is_err() {
                return;
            }
        }
    });
    // The window closes when the test closes its end of the pipe, or ends.
    let closing = Arc::new(AtomicBool::new(false));
    let close = closing.clone();
    std::thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        close.store(true, Ordering::Relaxed);
    });

    let app = NoteCraftApp::new(session).with_control(server, from_channel);
    let mut window =
        Harness::builder().with_size(egui::vec2(1200.0, 760.0)).with_max_steps(30).build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
    while !closing.load(Ordering::Relaxed) {
        let events = window.state_mut().take_events();
        window.input_mut().events.extend(events);
        window.step();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A running window process.
struct Window {
    process: Child,
    port: u16,
    lines: Receiver<String>,
}

impl Window {
    fn open(folder: &Path, port: u16, ends_at: Option<&str>) -> Window {
        let mut command = Command::new(std::env::current_exe().expect("this program"));
        command.args(["--exact", "window_process", "--nocapture"]).env(FOLDER, folder).env(PORT, port.to_string());
        if let Some(name) = ends_at {
            command.env(ENDS_AT, name);
        }
        let mut process = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().expect("window process");
        let output = BufReader::new(process.stdout.take().expect("output"));
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some((_, said)) = line.split_once(MARK) {
                    let _ = tx.send(said.to_string());
                }
            }
        });
        // Owned from here on, so that a window that does not start is ended too.
        let mut window = Window { process, port, lines };
        window.port = window.lines.recv_timeout(LIMIT).expect("the window started").parse().expect("port");
        window
    }

    fn key(&self, folder: &Path) -> String {
        std::fs::read_to_string(folder.join(format!("control-key.local-{}", self.port))).expect("key file")
    }

    /// Closes the window, waits for its process to end, and gives the requests it received.
    fn close(mut self) -> Vec<String> {
        drop(self.process.stdin.take());
        let mut received = Vec::new();
        // The lines end when the process does.
        loop {
            match self.lines.recv_timeout(LIMIT) {
                Ok(line) => received.push(line),
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => panic!("the window did not close"),
            }
        }
        self.process.wait().expect("the window ended");
        received
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// True when the test may run in this process. The client uses `NOTECRAFT_CONTROL_KEY` before the
/// key file, so on a machine that sets it the test runs in a process of its own without it. This
/// process keeps its environment, which the other tests share.
fn runs_here(test: &str) -> bool {
    const KEY: &str = "NOTECRAFT_CONTROL_KEY";
    if std::env::var_os(KEY).is_none() {
        return true;
    }
    let program = std::env::current_exe().expect("this program");
    let output = Command::new(program).args(["--exact", test, "--nocapture"]).env_remove(KEY).output().expect("test process");
    let said = String::from_utf8_lossy(&output.stdout);
    // A name that matches no test succeeds too, so look for the one that ran.
    assert!(output.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&output.stderr));
    false
}

fn connect(window: &Window, folder: &Path) -> Remote {
    Remote::connect(window.port, folder).unwrap_or_else(|e| panic!("{e}"))
}

fn run(remote: &mut Remote, command: &str, params: Value) -> Result<Value, String> {
    remote.call("engine.execute", &json!({"command": command, "params": params}))
}

fn tree(remote: &mut Remote) -> String {
    run(remote, "tree.read", json!({})).unwrap_or_else(|e| panic!("{e}")).as_str().unwrap_or_default().to_string()
}

/// Waits for the control channel's real idle limit, 30 seconds.
#[test]
fn a_connection_dropped_for_being_idle_is_opened_again() {
    if !runs_here("a_connection_dropped_for_being_idle_is_opened_again") {
        return;
    }
    let t = TempDir::new("mcp-reconnect-idle");
    let window = Window::open(t.path(), 0, None);
    let mut remote = connect(&window, t.path());
    run(&mut remote, "notebook.create", json!({"name": "Before the pause"})).unwrap_or_else(|e| panic!("{e}"));
    std::thread::sleep(Duration::from_secs(33));
    assert!(tree(&mut remote).contains("Before the pause"));
    assert_eq!(window.close(), ["ui.inspect", "notebook.create", "tree.read"]);
}

#[test]
fn a_window_that_started_again_is_reached_with_its_new_key() {
    if !runs_here("a_window_that_started_again_is_reached_with_its_new_key") {
        return;
    }
    let t = TempDir::new("mcp-reconnect-key");
    let first = Window::open(t.path(), 0, None);
    let (port, old_key) = (first.port, first.key(t.path()));
    let mut remote = connect(&first, t.path());
    run(&mut remote, "notebook.create", json!({"name": "Kept"})).unwrap_or_else(|e| panic!("{e}"));
    first.close();

    let second = Window::open(t.path(), port, None);
    assert_ne!(second.key(t.path()), old_key, "a window has a key of its own");
    assert!(tree(&mut remote).contains("Kept"));
    assert_eq!(second.close(), ["tree.read"]);
}

#[test]
fn a_request_that_may_have_run_is_not_sent_again() {
    if !runs_here("a_request_that_may_have_run_is_not_sent_again") {
        return;
    }
    let t = TempDir::new("mcp-reconnect-once");
    let first = Window::open(t.path(), 0, Some("notebook.create"));
    let port = first.port;
    let mut remote = connect(&first, t.path());
    let e = run(&mut remote, "notebook.create", json!({"name": "Lost"})).err().unwrap_or_default();
    assert!(e.contains("may have run"), "{e}");
    assert_eq!(first.close(), ["ui.inspect", "notebook.create"]);

    let second = Window::open(t.path(), port, None);
    assert!(!tree(&mut remote).contains("Lost"));
    assert_eq!(second.close(), ["tree.read"], "only the new request arrives");
}

#[test]
fn a_window_that_is_gone_is_reported_and_nothing_is_sent() {
    if !runs_here("a_window_that_is_gone_is_reported_and_nothing_is_sent") {
        return;
    }
    let t = TempDir::new("mcp-reconnect-gone");
    let window = Window::open(t.path(), 0, None);
    let mut remote = connect(&window, t.path());
    window.close();
    let e = run(&mut remote, "tree.read", json!({})).err().unwrap_or_default();
    assert!(e.contains("nothing was sent"), "{e}");
}
