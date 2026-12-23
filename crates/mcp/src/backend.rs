//! Where the tools land: a notebooks folder opened here, or a running window.

use notecraft_engine::{InvocationOrigin, Session, commands_json, output_json, params_from_json};
use notecraft_store::Settings;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What a tool call reaches. The methods are the control channel's, so one tool works the
/// same whether a window is running or not.
pub trait Backend {
    /// Runs one control method, for example `engine.execute` or `ui.inspect`.
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String>;

    /// True when a window is on the other end, so the `ui.*` tools can be offered.
    fn has_window(&self) -> bool;

    /// One line for the model: where these tools write.
    fn describe(&self) -> String;
}

/// What a `ui.*` tool answers with when nothing is running.
pub const NEEDS_APP: &str = "that needs a running NoteCraft window. Start one with `notecraft --control 0`, \
then run the MCP server with `notecraft-cli mcp --connect PORT`.";

/// A notebooks folder opened by the server itself: no window, no control channel.
pub struct Headless {
    session: Session,
}

impl Headless {
    /// Opens (and creates, if needed) the notebooks folder `root`.
    pub fn open(root: &Path, settings: Settings) -> Result<Headless, String> {
        Ok(Headless { session: Session::new(root, settings).map_err(|e| e.to_string())? })
    }

    pub fn session(&mut self) -> &mut Session {
        &mut self.session
    }
}

impl Backend for Headless {
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        match method {
            "engine.commands" => Ok(commands_json()),
            "engine.execute" => {
                let id = params.get("command").and_then(Value::as_str).ok_or("missing command")?;
                let out = self
                    .session
                    .run_with_origin(id, &params_from_json(params.get("params")), InvocationOrigin::Automation)
                    .map_err(|e| e.to_string())?;
                Ok(output_json(&out))
            }
            m if m.starts_with("ui.") || m == "app.quit" => Err(NEEDS_APP.to_string()),
            other => Err(format!("unknown method '{other}'")),
        }
    }

    fn has_window(&self) -> bool {
        false
    }

    fn describe(&self) -> String {
        format!("the notebooks folder {} (no window is running)", notecraft_store::tree::display_path(self.session.root()))
    }
}

/// The folder the key files live in: beside the settings file, where the window writes them.
pub fn key_dir(settings: &Settings) -> PathBuf {
    settings.path().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

const REPLY_TIMEOUT: Duration = Duration::from_secs(60);

/// A running window, over its control channel. The window drops a connection that stays idle, and
/// starts with a new key every time, so a call that finds its connection closed opens another one.
pub struct Remote {
    /// `None` after a failure: the next call connects again.
    connection: Option<Connection>,
    port: u16,
    key_dir: PathBuf,
    next_id: u64,
}

/// One connection to the window, signed in.
struct Connection {
    stream: TcpStream,
    reader: BufReader<TcpStream>,
}

/// Why a request got no result.
enum Failure {
    /// The window answered with an error. The connection is still good.
    Refused(String),
    /// The connection failed, so whether the request ran is not known.
    Lost(String),
}

impl Failure {
    fn message(self) -> String {
        match self {
            Failure::Refused(e) | Failure::Lost(e) => e,
        }
    }
}

impl Connection {
    /// Connects to the window on `127.0.0.1:port` and signs in, without asking it to do anything.
    fn open(port: u16, key_dir: &Path) -> Result<Connection, String> {
        let key = window_key(port, key_dir)?;
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| format!("cannot reach 127.0.0.1:{port}: {e}"))?;
        stream.set_read_timeout(Some(REPLY_TIMEOUT)).map_err(|e| e.to_string())?;
        let reader = BufReader::new(stream.try_clone().map_err(|e| e.to_string())?);
        let mut connection = Connection { stream, reader };
        connection.request(&json!({"id": 0, "key": key, "method": "auth"})).map_err(Failure::message)?;
        Ok(connection)
    }

    /// False when the window has closed the connection, or sent something no request asked for.
    /// Asking before a request is sent is what makes it safe to send that request on a new connection.
    fn is_open(&self) -> bool {
        if !self.reader.buffer().is_empty() || self.stream.set_nonblocking(true).is_err() {
            return false;
        }
        let peeked = self.stream.peek(&mut [0]);
        self.stream.set_nonblocking(false).is_ok() && peeked.is_err_and(|e| e.kind() == ErrorKind::WouldBlock)
    }

    /// Sends one request and reads its reply.
    fn request(&mut self, req: &Value) -> Result<Value, Failure> {
        writeln!(self.stream, "{req}").and_then(|()| self.stream.flush()).map_err(|e| Failure::Lost(format!("cannot send to the window: {e}")))?;
        let mut line = String::new();
        match self.reader.read_line(&mut line) {
            Ok(0) => return Err(Failure::Lost("the window closed the connection".into())),
            Ok(_) => {}
            Err(e) => return Err(Failure::Lost(format!("no answer from the window: {e}"))),
        }
        let reply: Value = serde_json::from_str(&line).map_err(|e| Failure::Lost(format!("the window sent something that is not JSON: {e}")))?;
        if reply.get("ok").and_then(Value::as_bool) == Some(true) {
            Ok(reply.get("result").cloned().unwrap_or(Value::Null))
        } else {
            Err(Failure::Refused(reply.get("error").and_then(Value::as_str).unwrap_or("the window refused the request").to_string()))
        }
    }
}

/// The window's key: `NOTECRAFT_CONTROL_KEY` if it is set, else the window's own
/// `control-key.local-PORT` file in `key_dir`.
fn window_key(port: u16, key_dir: &Path) -> Result<String, String> {
    match std::env::var("NOTECRAFT_CONTROL_KEY") {
        Ok(k) if !k.trim().is_empty() => Ok(k.trim().to_string()),
        _ => {
            let file = key_dir.join(format!("control-key.local-{port}"));
            let key = std::fs::read_to_string(&file)
                .map_err(|e| format!("cannot read the window's key from {}: {e}. Is NoteCraft running with --control {port}?", file.display()))?;
            Ok(key.trim().to_string())
        }
    }
}

impl Remote {
    /// Connects to a window listening on `127.0.0.1:port`. The key is `NOTECRAFT_CONTROL_KEY`
    /// if it is set, else the window's own `control-key.local-PORT` file in `key_dir`, which is
    /// read again for every new connection.
    pub fn connect(port: u16, key_dir: &Path) -> Result<Remote, String> {
        let connection = Connection::open(port, key_dir)?;
        let mut remote = Remote { connection: Some(connection), port, key_dir: key_dir.to_path_buf(), next_id: 1 };
        remote.call("ui.inspect", &json!({})).map_err(|e| format!("the window did not answer: {e}"))?;
        Ok(remote)
    }
}

impl Backend for Remote {
    fn call(&mut self, method: &str, params: &Value) -> Result<Value, String> {
        let mut connection = match self.connection.take().filter(Connection::is_open) {
            Some(open) => open,
            None => Connection::open(self.port, &self.key_dir).map_err(|e| format!("{e}; nothing was sent"))?,
        };
        let id = self.next_id;
        self.next_id += 1;
        let result = connection.request(&json!({"id": id, "method": method, "params": params}));
        match result {
            // A lost connection is dropped with its late reply. The request is not sent again: it may have run.
            Err(Failure::Lost(e)) => Err(format!("{e}. `{method}` may have run: check before trying again")),
            answered => {
                self.connection = Some(connection);
                answered.map_err(Failure::message)
            }
        }
    }

    fn has_window(&self) -> bool {
        true
    }

    fn describe(&self) -> String {
        format!("the NoteCraft window on 127.0.0.1:{} (what the person is looking at)", self.port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;
    use std::net::TcpListener;
    use std::sync::mpsc::{Receiver, channel};
    use std::thread::JoinHandle;

    fn headless(name: &str) -> (TempDir, Headless) {
        let t = TempDir::new(name);
        let settings = Settings::at(t.path().join("settings.toml"));
        let h = Headless::open(&t.path().join("nb"), settings).unwrap_or_else(|e| panic!("{e}"));
        (t, h)
    }

    #[test]
    fn the_headless_backend_runs_commands() {
        let (_t, mut h) = headless("mcp-backend1");
        let list = h.call("engine.commands", &json!({})).unwrap_or_else(|e| panic!("{e}"));
        assert!(list.as_array().is_some_and(|a| a.len() > 5));
        let made = h.call("engine.execute", &json!({"command": "notebook.create", "params": {"name": "Work"}}));
        assert!(made.is_ok(), "{made:?}");
        let tree = h.call("engine.execute", &json!({"command": "tree.read", "params": {}})).unwrap_or_else(|e| panic!("{e}"));
        let text = tree.as_str().unwrap_or_default();
        assert!(text.contains("Work  [notebook") && text.contains("New Section 1"), "{text}");
    }

    #[test]
    fn the_headless_backend_says_what_it_cannot_do() {
        let (_t, mut h) = headless("mcp-backend2");
        assert_eq!(h.call("ui.inspect", &json!({})), Err(NEEDS_APP.to_string()));
        assert!(h.call("nonsense", &json!({})).is_err_and(|e| e.contains("unknown method")));
        assert!(h.call("engine.execute", &json!({})).is_err_and(|e| e.contains("missing command")));
        assert!(h.call("engine.execute", &json!({"command": "no.such"})).is_err());
        assert!(!h.has_window() && h.describe().contains("no window"));
    }

    #[test]
    fn a_missing_window_is_reported_not_guessed() {
        let t = TempDir::new("mcp-backend3");
        // Port 1 is not something a window listens on, and there is no key file either.
        let e = Remote::connect(1, t.path()).err().unwrap_or_default();
        assert!(e.contains("cannot read the window's key"), "{e}");
    }

    /// What the stand-in window does with one connection.
    #[derive(Clone, Copy)]
    enum Conn {
        /// Answers this many requests, then closes, as the window does with an idle connection.
        CloseAfter(usize),
        /// Signs the client in and answers this many requests, then reads one more and closes without a reply.
        DropReplyAfter(usize),
    }

    /// A stand-in for the window's control channel: serves `script`, one connection after the other, each with
    /// its own key, and notes the method of every request it accepted. `closed` hears when a connection is closed.
    struct FakeWindow {
        port: u16,
        closed: Receiver<()>,
        thread: JoinHandle<Vec<String>>,
    }

    impl FakeWindow {
        fn serve(key_dir: &Path, script: Vec<(&'static str, Conn)>) -> FakeWindow {
            let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
            let port = listener.local_addr().expect("address").port();
            let key_file = key_dir.join(format!("control-key.local-{port}"));
            let (tell, closed) = channel();
            std::fs::write(&key_file, script[0].0).expect("key file");
            let thread = std::thread::spawn(move || {
                let mut seen = Vec::new();
                for (i, (key, conn)) in script.iter().enumerate() {
                    let (stream, _) = listener.accept().expect("accept");
                    serve_one(stream, key, *conn, &mut seen);
                    // The next connection reaches a window that started again, with a key of its own.
                    if let Some((next, _)) = script.get(i + 1) {
                        std::fs::write(&key_file, next).expect("key file");
                    }
                    let _ = tell.send(());
                }
                seen
            });
            FakeWindow { port, closed, thread }
        }

        fn wait_until_closed(&self) {
            self.closed.recv_timeout(Duration::from_secs(10)).expect("the connection was closed");
        }

        fn requests(self) -> Vec<String> {
            self.thread.join().expect("the stand-in window")
        }
    }

    fn serve_one(mut stream: TcpStream, key: &str, conn: Conn, seen: &mut Vec<String>) {
        stream.set_read_timeout(Some(Duration::from_secs(10))).expect("timeout");
        let mut reader = BufReader::new(stream.try_clone().expect("clone"));
        let mut authed = false;
        let (answers, drop_next) = match conn {
            Conn::CloseAfter(n) => (n, false),
            Conn::DropReplyAfter(n) => (n, true),
        };
        let mut answered = 0;
        while answered < answers || drop_next {
            let mut line = String::new();
            if reader.read_line(&mut line).expect("a request") == 0 {
                return;
            }
            let req: Value = serde_json::from_str(&line).expect("JSON");
            let method = req["method"].as_str().unwrap_or_default().to_string();
            authed = authed || req["key"].as_str() == Some(key);
            if !authed {
                writeln!(stream, "{}", json!({"id": req["id"], "ok": false, "error": "unauthorized"})).expect("reply");
                return;
            }
            if method != "auth" {
                seen.push(method.clone());
                if answered == answers {
                    return;
                }
                answered += 1;
            }
            writeln!(stream, "{}", json!({"id": req["id"], "ok": true, "result": method})).expect("reply");
        }
    }

    #[test]
    fn a_connection_the_window_closed_is_opened_again() {
        let t = TempDir::new("mcp-reconnect-idle");
        // `connect` asks for `ui.inspect` itself, so the first connection answers that and one call.
        let w = FakeWindow::serve(t.path(), vec![("one", Conn::CloseAfter(2)), ("one", Conn::CloseAfter(1))]);
        let mut r = Remote::connect(w.port, t.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.call("engine.commands", &json!({})), Ok(json!("engine.commands")));
        w.wait_until_closed();
        assert_eq!(r.call("engine.execute", &json!({})), Ok(json!("engine.execute")));
        assert_eq!(w.requests(), ["ui.inspect", "engine.commands", "engine.execute"]);
    }

    #[test]
    fn a_window_that_started_again_is_reached_with_its_new_key() {
        let t = TempDir::new("mcp-reconnect-key");
        let w = FakeWindow::serve(t.path(), vec![("old", Conn::CloseAfter(1)), ("new", Conn::CloseAfter(1))]);
        let mut r = Remote::connect(w.port, t.path()).unwrap_or_else(|e| panic!("{e}"));
        w.wait_until_closed();
        assert_eq!(r.call("engine.commands", &json!({})), Ok(json!("engine.commands")));
        assert_eq!(w.requests(), ["ui.inspect", "engine.commands"]);
    }

    #[test]
    fn a_request_that_may_have_run_is_not_sent_again() {
        let t = TempDir::new("mcp-reconnect-once");
        let w = FakeWindow::serve(t.path(), vec![("one", Conn::DropReplyAfter(1)), ("one", Conn::CloseAfter(1))]);
        let mut r = Remote::connect(w.port, t.path()).unwrap_or_else(|e| panic!("{e}"));
        let e = r.call("engine.execute", &json!({"command": "node.create"})).err().unwrap_or_default();
        assert!(e.contains("may have run"), "{e}");
        w.wait_until_closed();
        // The next call is served by a new connection, and the lost one was sent only once.
        assert_eq!(r.call("engine.commands", &json!({})), Ok(json!("engine.commands")));
        assert_eq!(w.requests(), ["ui.inspect", "engine.execute", "engine.commands"]);
    }

    #[test]
    fn a_window_that_is_gone_is_reported_and_nothing_is_sent() {
        let t = TempDir::new("mcp-reconnect-gone");
        let w = FakeWindow::serve(t.path(), vec![("one", Conn::CloseAfter(1))]);
        let port = w.port;
        let mut r = Remote::connect(port, t.path()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(w.requests(), ["ui.inspect"]);
        let e = r.call("engine.execute", &json!({})).err().unwrap_or_default();
        assert!(e.contains("nothing was sent") && e.contains(&port.to_string()), "{e}");
    }

    #[test]
    fn the_key_folder_is_beside_the_settings_file() {
        let s = Settings::at(PathBuf::from("a").join("b").join("settings.toml"));
        assert_eq!(key_dir(&s), PathBuf::from("a").join("b"));
        assert_eq!(key_dir(&Settings::at("settings.toml")), PathBuf::from(""));
    }
}
