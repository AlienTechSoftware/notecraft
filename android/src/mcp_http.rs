//! The MCP server on the network (Android port): MCP's "Streamable HTTP" transport, answering
//! each POST with JSON (no event stream), so Claude Code in Termux, or on a computer on the same
//! Wi-Fi, can drive the app.
//!
//! Each MCP session uses upstream's own [`notecraft_mcp`] server, bridged to the app's live
//! control channel, so the tools are exactly the desktop's. This adds only HTTP and a bearer
//! token: every request must carry `Authorization: Bearer <token>`. Only the Android app runs
//! it, on loopback by default; `MCP_BIND_HOST` and `MCP_TOKEN` override the defaults for testing
//! on a trusted local network.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Longest request line or header block accepted.
const MAX_HEADERS: usize = 16 << 10;
/// Longest request body.
const MAX_BODY: usize = 16 * 1024 * 1024;
/// Sessions kept at once; the one used longest ago goes first.
const MAX_SESSIONS: usize = 8;
/// How long a client may take to send its request.
const READ_TIMEOUT: Duration = Duration::from_secs(30);
/// How often the listener looks whether it should stop.
const POLL: Duration = Duration::from_millis(50);
/// Connections being read at once, so a flood can't start threads without end.
const MAX_CONNECTIONS: usize = 32;

/// A generic MCP server trait implemented by app servers or default fallbacks.
pub trait McpServer: Send {
    fn handle_line(&mut self, line: &str) -> Option<String>;
}

/// Makes the MCP server for a new session (on that session's own thread).
pub type MakeServer = Arc<dyn Fn() -> Box<dyn McpServer> + Send + Sync>;
/// Whether the app can run a tool call now (Android pauses it off screen).
pub type Ready = Arc<dyn Fn() -> bool + Send + Sync>;

/// How long a tool call waits for the app to come back on screen before it is answered.
const READY_WAIT: Duration = Duration::from_secs(15);
/// What a tool call that couldn't run says, for the agent to pass on.
const NOT_ON_SCREEN: &str = "The app is in the background on the Android device, and Android pauses it there, so this call did \
not run. Ask the user to bring the app back on screen (split screen or a pop-up window keeps it running next to Termux), \
then send the call again.";

/// What the endpoint has done, for the settings page.
#[derive(Clone, Debug, Default)]
pub struct Activity {
    pub sessions: usize,
    pub requests: u64,
    pub last_request: Option<Instant>,
    /// Requests refused for a missing or wrong token.
    pub refused: u64,
}

/// A running endpoint. Dropping it stops it.
pub struct Endpoint {
    port: u16,
    stop: Arc<AtomicBool>,
    activity: Arc<Mutex<Activity>>,
    thread: Option<JoinHandle<()>>,
}

impl Endpoint {
    /// Listen on `addr` (port 0: any free one) for clients with `token`.
    pub fn start(addr: SocketAddr, token: String, make: MakeServer, ready: Ready) -> std::io::Result<Endpoint> {
        let listener = TcpListener::bind(addr)?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let activity = Arc::new(Mutex::new(Activity::default()));
        let (s, a) = (stop.clone(), activity.clone());
        let shared = Arc::new(Shared { token, make, ready, activity: a, sessions: Mutex::new(HashMap::new()), open: AtomicUsize::new(0) });
        let thread = std::thread::Builder::new().name("mcp-http".into()).spawn(move || serve(listener, &shared, &s))?;
        Ok(Endpoint { port, stop, activity, thread: Some(thread) })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn activity(&self) -> Activity {
        self.activity.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Stop listening. Waits a moment for the thread to let go of the port, so a new endpoint can
    /// take it; a tool call still running finishes on its own.
    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !thread.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.stop();
    }
}

/// A new cryptographically secure random token (or pseudorandom fallback).
pub fn new_token() -> Option<String> {
    use std::io::Read;
    let mut bytes = [0u8; 32];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        if f.read_exact(&mut bytes).is_ok() {
            return Some(bytes.iter().map(|b| format!("{:02x}", b)).collect());
        }
    }
    use std::time::SystemTime;
    let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).ok()?.as_nanos();
    let pid = std::process::id();
    let ptr = &t as *const _ as usize;
    Some(format!("{:032x}{:016x}{:016x}", t, pid as u64, ptr as u64))
}

/// A default lightweight MCP server exposing app metadata, status and ping.
pub struct DefaultMcpServer {
    pub app_name: String,
    pub app_version: String,
}

impl DefaultMcpServer {
    pub fn new(app_name: impl Into<String>, app_version: impl Into<String>) -> Self {
        Self { app_name: app_name.into(), app_version: app_version.into() }
    }
}

impl McpServer for DefaultMcpServer {
    fn handle_line(&mut self, line: &str) -> Option<String> {
        let msg: serde_json::Value = serde_json::from_str(line).ok()?;
        let id = msg.get("id").cloned().unwrap_or(serde_json::Value::Null);
        let method = msg.get("method").and_then(|m| m.as_str())?;
        match method {
            "initialize" => Some(
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {
                            "tools": {}
                        },
                        "serverInfo": {
                            "name": self.app_name,
                            "version": self.app_version
                        }
                    }
                })
                .to_string(),
            ),
            "notifications/initialized" => None,
            "ping" => Some(
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {}
                })
                .to_string(),
            ),
            "tools/list" => Some(
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": [
                            {
                                "name": "get_status",
                                "description": format!("Get status and runtime info of {}", self.app_name),
                                "inputSchema": {
                                    "type": "object",
                                    "properties": {}
                                }
                            },
                            {
                                "name": "ping",
                                "description": "Ping the application",
                                "inputSchema": {
                                    "type": "object",
                                    "properties": {}
                                }
                            }
                        ]
                    }
                })
                .to_string(),
            ),
            "tools/call" => {
                let name = msg.get("params").and_then(|p| p.get("name")).and_then(|n| n.as_str()).unwrap_or("");
                let result = match name {
                    "get_status" => {
                        serde_json::json!({
                            "content": [{
                                "type": "text",
                                "text": format!("{} is running on Android", self.app_name)
                            }]
                        })
                    }
                    "ping" => {
                        serde_json::json!({
                            "content": [{
                                "type": "text",
                                "text": "pong"
                            }]
                        })
                    }
                    _ => {
                        serde_json::json!({
                            "content": [{
                                "type": "text",
                                "text": format!("Unknown tool: {name}")
                            }],
                            "isError": true
                        })
                    }
                };
                Some(
                    serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result
                    })
                    .to_string(),
                )
            }
            _ => Some(
                serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": -32601,
                        "message": format!("Method not found: {method}")
                    }
                })
                .to_string(),
            ),
        }
    }
}

struct UiControlBackend;

impl notecraft_mcp::Backend for UiControlBackend {
    fn call(&mut self, method: &str, params: &serde_json::Value) -> Result<serde_json::Value, String> {
        let tx = {
            let g = crate::CONTROL_TX.lock().map_err(|e| e.to_string())?;
            g.clone().ok_or_else(|| "NoteCraft UI not initialized".to_string())?
        };
        let (req, rx) = notecraft_ui_egui::control::ControlRequest::new(method, params.clone());
        tx.send(req).map_err(|e| format!("failed to send to UI: {e}"))?;
        if let Ok(g) = crate::EGUI_CTX.lock() {
            if let Some(ctx) = g.as_ref() {
                ctx.request_repaint();
            }
        }
        let res = rx.recv_timeout(std::time::Duration::from_secs(30)).map_err(|e| format!("UI timeout: {e}"))?;
        res
    }

    fn has_window(&self) -> bool {
        true
    }

    fn describe(&self) -> String {
        "NoteCraft Android Live UI".to_string()
    }
}

pub struct NoteCraftMcpServer {
    backend: UiControlBackend,
}

impl NoteCraftMcpServer {
    pub fn new() -> Option<Self> {
        Some(Self { backend: UiControlBackend })
    }
}

impl McpServer for NoteCraftMcpServer {
    fn handle_line(&mut self, line: &str) -> Option<String> {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return None;
        }
        notecraft_mcp::handle_line(&mut self.backend, trimmed)
    }
}

/// Write the endpoint and token where the person (or `adb`) can find them: the app's own
/// documents folder, beside `mcp.json` on desktop. The token is the bearer credential every
/// request needs; the file is created only after the listener is up.
fn write_connection(dir: &std::path::Path, port: u16, token: &str) {
    let path = dir.join("mcp.json");
    let text = format!("{{\n  \"url\": \"http://127.0.0.1:{port}/mcp\",\n  \"token\": \"{token}\"\n}}\n");
    match std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&path, text)) {
        Ok(()) => log::info!("MCP connection details written to {}", path.display()),
        Err(error) => log::warn!("Could not write {}: {error}", path.display()),
    }
}

/// Convenience launcher for starting an MCP Streamable HTTP service in the background.
pub fn start_mcp_service(app_name: String, app_version: String, ready: Ready, token_dir: Option<std::path::PathBuf>) -> Option<Endpoint> {
    let make: MakeServer = Arc::new(move || {
        NoteCraftMcpServer::new()
            .map(|s| Box::new(s) as Box<dyn McpServer>)
            .unwrap_or_else(|| Box::new(DefaultMcpServer::new(app_name.clone(), app_version.clone())))
    });
    let host: IpAddr = std::env::var("MCP_BIND_HOST").ok().and_then(|h| h.parse().ok()).unwrap_or_else(|| IpAddr::from([127, 0, 0, 1]));
    let addr = SocketAddr::new(host, 27880);
    let token = match std::env::var("MCP_TOKEN") {
        Ok(t) if !t.trim().is_empty() => t,
        _ => new_token()?,
    };
    match Endpoint::start(addr, token.clone(), make.clone(), ready.clone()) {
        Ok(ep) => {
            log::info!("MCP server listening on {}:{}", addr.ip(), ep.port());
            if let Some(dir) = token_dir.as_deref() {
                write_connection(dir, ep.port(), &token);
            }
            Some(ep)
        }
        Err(e) => {
            log::warn!("Could not bind MCP server on port 27880: {e}, falling back to dynamic port...");
            let fallback_addr = SocketAddr::new(host, 0);
            match Endpoint::start(fallback_addr, token.clone(), make, ready) {
                Ok(ep) => {
                    log::info!("MCP server listening on {}:{}", fallback_addr.ip(), ep.port());
                    if let Some(dir) = token_dir.as_deref() {
                        write_connection(dir, ep.port(), &token);
                    }
                    Some(ep)
                }
                Err(err) => {
                    log::warn!("Could not start MCP server: {err}");
                    None
                }
            }
        }
    }
}

/// This device's address on its network (the one the default route leaves by), when it has one.
/// No packet is sent: connecting a UDP socket only picks the route.
pub fn lan_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    // TEST-NET-1 (RFC 5737): never a real host.
    socket.connect(("192.0.2.1", 9)).ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// A session: its own thread, which owns its MCP server and answers its calls in turn. A long
/// tool call holds up only its own session's next call; the endpoint goes on taking connections,
/// and answers other sessions, pings and `DELETE`s at once.
struct Session {
    calls: Sender<Call>,
    used: Instant,
}

/// A call for a session's thread: the request's body, and where its reply goes.
struct Call {
    body: String,
    stream: TcpStream,
    /// Sent back as `Mcp-Session-Id` (none for the default session).
    id: Option<String>,
}

/// What the endpoint's threads share.
struct Shared {
    token: String,
    make: MakeServer,
    ready: Ready,
    activity: Arc<Mutex<Activity>>,
    sessions: Mutex<HashMap<String, Session>>,
    /// Connections being read.
    open: AtomicUsize,
}

impl Shared {
    fn sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn count_sessions(&self) {
        let n = self.sessions().len();
        self.activity.lock().unwrap_or_else(PoisonError::into_inner).sessions = n;
    }
}

fn serve(listener: TcpListener, shared: &Arc<Shared>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if shared.open.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
                    let mut w = stream;
                    let _ = write_reply(&mut w, &Reply::error(503, "too many connections at once"));
                    continue;
                }
                shared.open.fetch_add(1, Ordering::Relaxed);
                let mine = shared.clone();
                let spawned = std::thread::Builder::new().name("mcp-conn".into()).spawn(move || {
                    if let Err(e) = connection(stream, &mine) {
                        log::info!("mcp: connection: {e}");
                    }
                    mine.open.fetch_sub(1, Ordering::Relaxed);
                });
                if let Err(e) = spawned {
                    log::warn!("mcp: no thread for a connection: {e}");
                    shared.open.fetch_sub(1, Ordering::Relaxed);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(POLL),
            Err(e) => {
                log::warn!("mcp: accept: {e}");
                std::thread::sleep(POLL);
            }
        }
    }
    // Stopped: the sessions' threads end once their calls in hand are answered.
    shared.sessions().clear();
}

/// A request as read off the connection.
#[derive(Debug, Default)]
struct Request {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// A reply: status, extra headers, JSON body (empty for none).
struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
}

impl Reply {
    fn new(status: u16, body: impl Into<String>) -> Reply {
        Reply { status, headers: Vec::new(), body: body.into() }
    }

    fn error(status: u16, message: &str) -> Reply {
        Reply::new(status, serde_json::json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32000, "message": message}}).to_string())
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        503 => "Service Unavailable",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        404 => "Not Found",
        405 => "Method Not Allowed",
        411 => "Length Required",
        413 => "Payload Too Large",
        _ => "Error",
    }
}

fn connection(stream: TcpStream, shared: &Shared) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    let mut writer = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let reply = match read_request(&mut reader, shared) {
        Ok(request) => match handle(&request, shared) {
            Routed::Reply(reply) => reply,
            // A session's thread answers it.
            Routed::To(sender, body, id) => {
                if sender.send(Call { body, stream: writer.try_clone()?, id }).is_ok() {
                    return Ok(());
                }
                Reply::error(404, "session not found: start a new one")
            }
        },
        Err(reply) => reply,
    };
    write_reply(&mut writer, &reply)
}

/// Read one HTTP/1.1 request, refusing what is too large or not understood.
fn read_request(reader: &mut impl BufRead, shared: &Shared) -> Result<Request, Reply> {
    let mut used = 0usize;
    let mut line = |reader: &mut dyn BufRead| -> Result<String, Reply> {
        let mut buf = Vec::new();
        let n = (&mut *reader)
            .take((MAX_HEADERS - used.min(MAX_HEADERS)) as u64 + 1)
            .read_until(b'\n', &mut buf)
            .map_err(|_| Reply::error(400, "bad request"))?;
        used += n;
        if used > MAX_HEADERS {
            return Err(Reply::error(413, "headers too large"));
        }
        String::from_utf8(buf).map(|s| s.trim_end_matches(['\r', '\n']).to_string()).map_err(|_| Reply::error(400, "headers are not UTF-8"))
    };
    let first = line(reader)?;
    let mut parts = first.split_whitespace();
    let (Some(method), Some(target)) = (parts.next(), parts.next()) else { return Err(Reply::error(400, "bad request line")) };
    let mut request = Request { method: method.to_ascii_uppercase(), path: target.split('?').next().unwrap_or("").to_string(), ..Default::default() };
    loop {
        let header = line(reader)?;
        if header.is_empty() {
            break;
        }
        if let Some((k, v)) = header.split_once(':') {
            request.headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    let path = request.path.trim_end_matches('/');
    if !matches!(path, "/mcp" | "" | "/sse") {
        return Err(Reply::error(404, "the MCP endpoint is /mcp"));
    }
    if request.method != "OPTIONS" && request.method != "GET" {
        let bearer = request.header("authorization").and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")));
        let is_valid = !shared.token.is_empty() && bearer.is_some_and(|b| same(b.trim(), &shared.token));
        if !is_valid {
            shared.activity.lock().unwrap_or_else(PoisonError::into_inner).refused += 1;
            let mut reply = Reply::error(401, "a valid access token is needed: copy the command from the app's Settings › MCP server again");
            reply.headers.push(("WWW-Authenticate", "Bearer".into()));
            return Err(reply);
        }
    }
    if request.header("transfer-encoding").is_some() {
        return Err(Reply::error(411, "send the body with a Content-Length"));
    }
    let length = match request.header("content-length") {
        None => 0,
        Some(v) => v.parse::<usize>().map_err(|_| Reply::error(400, "bad Content-Length"))?,
    };
    if length > MAX_BODY {
        return Err(Reply::error(413, "request too large"));
    }
    request.body = vec![0; length];
    reader.read_exact(&mut request.body).map_err(|_| Reply::error(400, "the body ended early"))?;
    Ok(request)
}

/// Compare without stopping at the first difference, so timing says nothing about the token.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Where a request goes: answered here, or to a session's thread (its body and session id).
enum Routed {
    Reply(Reply),
    To(Sender<Call>, String, Option<String>),
}

fn handle(request: &Request, shared: &Shared) -> Routed {
    {
        let mut a = shared.activity.lock().unwrap_or_else(PoisonError::into_inner);
        a.requests += 1;
        a.last_request = Some(Instant::now());
    }
    let session_id = request.header("mcp-session-id").map(str::to_string);
    match request.method.as_str() {
        "POST" => post(request, session_id, shared),
        "DELETE" => {
            let removed = session_id.and_then(|id| shared.sessions().remove(&id));
            shared.count_sessions();
            Routed::Reply(match removed {
                Some(_) => Reply::new(200, ""),
                None => Reply::error(404, "no such session"),
            })
        }
        "OPTIONS" => {
            let reply = Reply::new(204, "");
            Routed::Reply(reply)
        }
        "GET" => {
            let reply = Reply::new(200, serde_json::json!({"status": "ok", "mcp": "Streamable HTTP"}).to_string());
            Routed::Reply(reply)
        }
        _ => {
            let mut reply = Reply::new(405, "");
            reply.headers.push(("Allow", "POST, GET, DELETE, OPTIONS".into()));
            Routed::Reply(reply)
        }
    }
}

/// The methods that reach the app (the others the MCP server answers itself).
fn reaches_app(message: &serde_json::Value) -> bool {
    match message {
        serde_json::Value::Array(batch) => batch.iter().any(reaches_app),
        m => matches!(m.get("method").and_then(|m| m.as_str()), Some("tools/call" | "resources/read")),
    }
}

/// Wait a moment for the app to come back on screen; `false`: it didn't.
fn wait_ready(ready: &Ready) -> bool {
    let deadline = Instant::now() + READY_WAIT;
    while !ready() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    true
}

/// The answer to a call the app couldn't take: a tool error the agent reads, else a JSON-RPC one.
fn not_on_screen(message: &serde_json::Value) -> String {
    let id = message.get("id").cloned().unwrap_or(serde_json::Value::Null);
    if message.get("method").and_then(|m| m.as_str()) == Some("tools/call") {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "result": {"content": [{"type": "text", "text": NOT_ON_SCREEN}], "isError": true}})
    } else {
        serde_json::json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32000, "message": NOT_ON_SCREEN}})
    }
    .to_string()
}

fn post(request: &Request, session_id: Option<String>, shared: &Shared) -> Routed {
    let Ok(body) = String::from_utf8(request.body.clone()) else { return Routed::Reply(Reply::error(400, "the body is not UTF-8")) };
    let initialize = serde_json::from_str::<serde_json::Value>(&body).is_ok_and(|m| m.get("method").and_then(|m| m.as_str()) == Some("initialize"));
    let mut sessions = shared.sessions();
    let id = if initialize {
        // A new session, even when the client sends an old id with it.
        let Some(id) = new_token().map(|t| t.chars().take(32).collect::<String>()) else {
            return Routed::Reply(Reply::error(500, "no random session id"));
        };
        if sessions.len() >= MAX_SESSIONS {
            if let Some(oldest) = sessions.iter().min_by_key(|(_, s)| s.used).map(|(k, _)| k.clone()) {
                sessions.remove(&oldest);
            }
        }
        let Some(session) = start_session(shared) else { return Routed::Reply(Reply::error(500, "no thread for a session")) };
        sessions.insert(id.clone(), session);
        id
    } else {
        match session_id {
            Some(id) if sessions.contains_key(&id) => id,
            // The client re-initializes on 404 (the app was restarted, or the session evicted).
            Some(_) => return Routed::Reply(Reply::error(404, "session not found: start a new one")),
            // A client that doesn't keep sessions gets one of its own, kept as for any other.
            None => {
                let id = String::from("-");
                if !sessions.contains_key(&id) {
                    let Some(session) = start_session(shared) else { return Routed::Reply(Reply::error(500, "no thread for a session")) };
                    sessions.insert(id.clone(), session);
                }
                id
            }
        }
    };
    let Some(session) = sessions.get_mut(&id) else { return Routed::Reply(Reply::error(500, "session lost")) };
    session.used = Instant::now();
    let to = session.calls.clone();
    drop(sessions);
    shared.count_sessions();
    Routed::To(to, body, (id != "-").then_some(id))
}

/// A session's thread: its MCP server, made there, answers each call in turn until the session
/// is closed or evicted.
fn start_session(shared: &Shared) -> Option<Session> {
    let (calls, rx) = channel::<Call>();
    let (make, ready) = (shared.make.clone(), shared.ready.clone());
    std::thread::Builder::new()
        .name("mcp-session".into())
        .spawn(move || {
            let mut server = make();
            for call in rx {
                let message = serde_json::from_str::<serde_json::Value>(&call.body).unwrap_or_default();
                let answer =
                    if reaches_app(&message) && !wait_ready(&ready) { Some(not_on_screen(&message)) } else { server.handle_line(&call.body) };
                let mut reply = match answer {
                    Some(json) => Reply::new(200, json),
                    None => Reply::new(202, ""),
                };
                if let Some(id) = call.id {
                    reply.headers.push(("Mcp-Session-Id", id));
                }
                let mut stream = call.stream;
                if let Err(e) = write_reply(&mut stream, &reply) {
                    log::info!("mcp: reply: {e}");
                }
            }
        })
        .ok()?;
    Some(Session { calls, used: Instant::now() })
}

fn write_reply(w: &mut impl Write, reply: &Reply) -> std::io::Result<()> {
    let mut head = format!("HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n", reply.status, reason(reply.status), reply.body.len());
    if !reply.body.is_empty() {
        head.push_str("Content-Type: application/json\r\n");
    }
    for (k, v) in &reply.headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    w.write_all(head.as_bytes())?;
    w.write_all(reply.body.as_bytes())?;
    w.flush()
}
