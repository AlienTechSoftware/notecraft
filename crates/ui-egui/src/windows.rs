//! Native note windows over main-thread-owned editors.
//!
//! Deferred viewport callbacks capture only an ID. The non-Send editor, clipboard and
//! platform handles stay on the event-loop thread. A hidden root remains the lifetime owner.

use crate::NoteCraftApp;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
#[path = "window_frame.mac.rs"]
mod mac_frame;

/// Sets the same frame on the main window and on newly opened note windows.
pub fn with_window_frame(viewport: egui::ViewportBuilder, own_frame: bool) -> egui::ViewportBuilder {
    #[cfg(target_os = "macos")]
    if own_frame {
        return mac_frame::integrate_title_bar(viewport);
    }
    viewport.with_decorations(!own_frame)
}

pub(crate) fn set_window_frame(ctx: &egui::Context, own_frame: bool, native_hosted: bool) {
    #[cfg(target_os = "macos")]
    if native_hosted {
        mac_frame::set_integrated_title_bar(ctx, own_frame);
        return;
    }
    let _ = native_hosted;
    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(!own_frame));
}

#[derive(Clone, Debug)]
pub struct Request {
    pub path: PathBuf,
    pub quick: bool,
    /// View > New Docked Window (issue #554): the new window docks itself to the side of the
    /// screen once it is shown, and the window it came from stays as it is.
    pub docked: bool,
}

pub(crate) use notecraft_store::coordination::Revision;

struct Child {
    app: NoteCraftApp,
    closing: bool,
}
struct Window {
    id: egui::ViewportId,
    quick: bool,
    /// Whether the window draws its own title bar, as the main window's frame setting says.
    own_frame: bool,
}

thread_local! {
    static CHILDREN: RefCell<BTreeMap<egui::ViewportId, Child>> = const { RefCell::new(BTreeMap::new()) };
}

/// Owns the window identities; editor handles remain on the native event-loop thread.
pub struct Host {
    pub primary: NoteCraftApp,
    windows: Vec<Window>,
    next: u64,
    primary_closed: bool,
}

impl Host {
    pub fn new(mut primary: NoteCraftApp) -> Self {
        primary.prepare_native_view();
        Self { primary, windows: Vec::new(), next: 0, primary_closed: false }
    }

    fn with_view<R>(&mut self, id: egui::ViewportId, f: impl FnOnce(&mut NoteCraftApp) -> R) -> Option<R> {
        if id == egui::ViewportId::ROOT {
            return Some(f(&mut self.primary));
        }
        if !self.windows.iter().any(|w| w.id == id) {
            return None;
        }
        CHILDREN.with(|views| views.try_borrow_mut().ok()?.get_mut(&id).map(|child| f(&mut child.app)))
    }

    /// Shift+Delete, Ctrl+Insert and Shift+Insert, for the window this input is for (issue #1306).
    pub fn insert_and_delete_keys(&mut self, raw: &mut egui::RawInput) {
        self.with_view(raw.viewport_id, |app| app.insert_and_delete_keys(&mut raw.events));
    }

    /// `plain`: Ctrl+Shift+V, the text only (issue #535).
    pub fn queue_keyboard_paste(&mut self, id: egui::ViewportId, plain: bool) {
        self.with_view(id, |app| if plain { app.queue_keyboard_paste_plain() } else { app.queue_keyboard_paste() });
    }

    /// What each finger and pen on the glass is, for the window this input is for (issues #667
    /// and #670).
    pub fn route_touches(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let id = raw.viewport_id;
        self.with_view(id, |app| app.route_touches(ctx, raw));
    }

    pub fn take_events(&mut self, id: egui::ViewportId) -> Vec<egui::Event> {
        self.with_view(id, NoteCraftApp::take_events).unwrap_or_default()
    }

    /// Tells a window of the native input its next frame gets.
    pub fn note_input(&mut self, raw: &egui::RawInput) {
        self.with_view(raw.viewport_id, |app| app.note_input(&raw.events));
    }

    fn add_window(&mut self, mut app: NoteCraftApp, quick: bool) {
        app.prepare_native_view();
        self.next += 1;
        let id = egui::ViewportId::from_hash_of(("note-window", self.next));
        let own_frame = app.own_frame();
        CHILDREN.with(|views| views.borrow_mut().insert(id, Child { app, closing: false }));
        self.windows.push(Window { id, quick, own_frame });
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if !self.primary_closed {
            self.primary.prepare_native_view();
            self.primary.show(ui);
        }
        self.show_windows(&ctx);
        if ctx.data_mut(|data| data.remove_temp::<bool>(egui::Id::new("update-process-close"))).unwrap_or(false) {
            self.request_update_close(&ctx);
        }
        // A child requested in this pass must exist before deciding whether the root may exit.
        if !self.primary_closed && (self.primary.take_native_close() || ctx.input(|i| i.viewport().close_requested())) {
            if !self.primary.save_to_close() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                return;
            }
            self.primary.clear_open_page_marker();
            if self.windows.is_empty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.primary_closed = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            }
        }
    }

    /// Save every editor before committing the process to an update restart.
    fn request_update_close(&mut self, ctx: &egui::Context) {
        let mut ready = self.primary.save_to_close();
        CHILDREN.with(|views| {
            let mut views = views.borrow_mut();
            for child in views.values_mut() {
                ready &= child.app.save_to_close();
            }
            if ready {
                for child in views.values_mut() {
                    child.closing = true;
                }
            }
        });
        if ready {
            self.primary.request_window_close(ctx);
            for window in &self.windows {
                ctx.send_viewport_cmd_to(window.id, egui::ViewportCommand::Close);
            }
        } else {
            self.primary_closed = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            self.primary.alert(
                "update-close",
                "NoteCraft",
                "Save or resolve conflicts in all note and Quick Note windows, then choose Restart to Update again.",
            );
        }
        ctx.request_repaint();
    }

    /// The logic pass queues a real render pass; it never initializes native viewports itself.
    /// It also answers control requests for the windows that are not drawn.
    pub fn logic(&mut self, ctx: &egui::Context) {
        if self.primary_closed {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        } else {
            self.primary.logic(ctx);
        }
        CHILDREN.with(|views| {
            let Ok(mut views) = views.try_borrow_mut() else { return };
            for window in &self.windows {
                if let Some(child) = views.get_mut(&window.id).filter(|child| !child.closing) {
                    child.app.logic(ctx);
                }
            }
        });
    }

    fn show_windows(&mut self, ctx: &egui::Context) {
        let mut requests: Vec<_> = self.primary.take_window_requests().into_iter().map(|r| (egui::ViewportId::ROOT, r)).collect();
        let mut closed = Vec::new();
        CHILDREN.with(|views| {
            let mut views = views.borrow_mut();
            for window in &self.windows {
                if let Some(child) = views.get_mut(&window.id) {
                    requests.extend(child.app.take_window_requests().into_iter().map(|r| (window.id, r)));
                    if child.closing {
                        closed.push(window.id);
                    }
                }
            }
        });
        for (source, request) in requests {
            let created =
                self.with_view(source, |view| view.child_window(&request)).unwrap_or_else(|| Err("the note window is no longer available".into()));
            match created {
                Ok(mut child) => {
                    match crate::clipboard::open() {
                        Ok(board) => child = child.with_clipboard(board),
                        Err(e) => child.alert("clipboard-open", "NoteCraft", &e),
                    }
                    if self.primary.control_enabled()
                        && let Err(e) = child.start_window_control(ctx.clone())
                    {
                        child.alert("control-open", "NoteCraft", &e);
                    }
                    // A quick note is a new page, which the other windows are to list. The window
                    // that asked has it already, and any other window opened adds nothing.
                    if request.quick {
                        let section: Vec<PathBuf> = request.path.parent().map(Path::to_path_buf).into_iter().collect();
                        if source != egui::ViewportId::ROOT {
                            self.primary.session_mut().refresh_folders(&section);
                        }
                        CHILDREN.with(|views| {
                            for (_, child) in views.borrow_mut().iter_mut().filter(|(id, _)| **id != source) {
                                child.app.session_mut().refresh_folders(&section);
                            }
                        });
                    }
                    self.add_window(child, request.quick);
                    ctx.request_repaint();
                }
                Err(e) => {
                    self.with_view(source, |view| view.alert("window-open", "NoteCraft", &e));
                }
            }
        }
        self.windows.retain(|window| !closed.contains(&window.id));
        CHILDREN.with(|views| {
            let mut views = views.borrow_mut();
            for id in closed {
                views.remove(&id);
            }
        });
        for window in &self.windows {
            let id = window.id;
            let size = if window.quick { [520.0, 440.0] } else { [1100.0, 760.0] };
            let title = if window.quick { crate::tl_id!("ui.window_quick_title") } else { "NoteCraft" };
            let viewport = egui::ViewportBuilder::default().with_title(title).with_inner_size(size).with_min_inner_size([360.0, 280.0]);
            ctx.show_viewport_deferred(id, with_window_frame(viewport, window.own_frame), move |ui, _class| {
                render_child(id, ui);
            });
        }
        if self.primary_closed && self.windows.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if !self.windows.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }
}

fn render_child(id: egui::ViewportId, ui: &mut egui::Ui) {
    // Each viewport polls peer changes and its own control channel independently.
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
    CHILDREN.with(|views| {
        let Ok(mut views) = views.try_borrow_mut() else {
            ui.label(crate::tl_id!("ui.window_owner_unavailable"));
            return;
        };
        let Some(child) = views.get_mut(&id) else {
            ui.label(crate::tl_id!("ui.window_owner_unavailable"));
            return;
        };
        if !child.closing {
            child.app.prepare_native_view();
            child.app.show(ui);
            if child.app.take_native_close() || ui.input(|i| i.viewport().close_requested()) {
                if !child.app.save_to_close() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
                } else {
                    child.closing = true;
                }
            }
        }
        if child.closing || child.app.has_window_requests() {
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    });
}

impl Drop for Host {
    fn drop(&mut self) {
        CHILDREN.with(|views| {
            if let Ok(mut views) = views.try_borrow_mut() {
                for window in &self.windows {
                    views.remove(&window.id);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A managed child must save before the host disposes its native window.
    #[test]
    fn managed_close_saves_then_queues_without_a_backend_close_command() {
        let t = notecraft_store::testing::TempDir::new("managed-window-close");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let mut session = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        let sample = notecraft_engine::sample::create_sample(&mut session, None).expect("sample");
        let mut app = NoteCraftApp::new(session);
        app.open_path(&sample.html_page.to_string_lossy());
        app.set_body("<p>retained before closing</p>");
        let mut host = Host::new(app);
        let ctx = egui::Context::default();
        let (request, reply) = crate::control::ControlRequest::new("app.quit", serde_json::json!({}));
        let mut request = Some(request);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            if let Some(request) = request.take() {
                host.primary.handle_control(ui.ctx(), request);
            }
        });
        output.textures_delta.clear();
        assert!(reply.recv().expect("reply").is_ok());
        assert!(host.primary.take_native_close(), "the host owns the queued close request");
        assert!(notecraft_store::page::load_page(&sample.html_page).expect("saved page").body.contains("retained before closing"));
        assert!(
            !output.viewport_output.values().any(|v| v.commands.iter().any(|c| matches!(c, egui::ViewportCommand::Close))),
            "the host must dispose of immediate viewports after the callback"
        );
    }
    #[test]
    fn update_close_requests_every_window() {
        let t = notecraft_store::testing::TempDir::new("update-window-close");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let session = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        let primary = NoteCraftApp::new(session);
        let child = primary.child_window(&Request { path: primary.session().root().to_path_buf(), quick: true, docked: false }).expect("child");
        let mut host = Host::new(primary);
        host.add_window(child, true);
        let ctx = egui::Context::default();
        host.request_update_close(&ctx);
        assert!(host.primary.take_native_close());
        CHILDREN.with(|views| assert!(views.borrow().values().all(|child| child.closing)));
    }

    #[test]
    fn a_hidden_root_requests_a_render_pass_for_its_children() {
        let t = notecraft_store::testing::TempDir::new("hidden-window-render");
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let session = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        let primary = NoteCraftApp::new(session);
        let child = primary.child_window(&Request { path: primary.session().root().to_path_buf(), quick: true, docked: false }).expect("child");
        let mut host = Host::new(primary);
        host.primary_closed = true;
        host.add_window(child, true);
        let ctx = egui::Context::default();
        let output = ctx.run_logic(&egui::RawInput::default(), |ctx| host.logic(ctx));
        assert!(
            output.viewport_commands.values().flatten().any(|c| matches!(c, egui::ViewportCommand::RequestPaintWhileHidden)),
            "new native windows must be initialized from a full rendering pass"
        );
    }

    use crate::control::ControlRequest;
    use serde_json::{Value, json};
    use std::sync::mpsc::{Receiver, Sender, channel};

    /// A window with one more note window, and the sender of each one's control requests.
    fn two_windows(label: &str) -> (notecraft_store::testing::TempDir, Host, [Sender<ControlRequest>; 2]) {
        let t = notecraft_store::testing::TempDir::new(label);
        let settings = notecraft_store::Settings::at(t.path().join("settings.toml"));
        settings.set("privacy_welcome_seen", "true").expect("settings");
        let session = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        let ((to_primary, primary_requests), (to_child, child_requests)) = (channel(), channel());
        let primary = NoteCraftApp::new(session).with_requests(primary_requests);
        let child = primary.child_window(&Request { path: primary.session().root().to_path_buf(), quick: false, docked: false }).expect("child");
        let mut host = Host::new(primary);
        host.add_window(child.with_requests(child_requests), false);
        (t, host, [to_primary, to_child])
    }

    fn ask(window: &Sender<ControlRequest>, method: &str, params: Value) -> Receiver<Result<Value, String>> {
        let (request, reply) = ControlRequest::new(method, params);
        window.send(request).expect("the window takes requests");
        reply
    }

    /// What eframe does with a main window and a note window: which passes it runs, and the events
    /// it takes from the host before each one and keeps until a frame is drawn.
    struct Desktop {
        ctx: egui::Context,
        kept: Vec<egui::Event>,
    }

    impl Desktop {
        fn new() -> Desktop {
            let ctx = egui::Context::default();
            // A note window is a window of its own, not drawn inside the main one.
            ctx.set_embed_viewports(false);
            Desktop { ctx, kept: Vec::new() }
        }

        /// The main window is shown: the logic, then the frame.
        fn frame(&mut self, host: &mut Host) {
            self.kept.extend(host.take_events(egui::ViewportId::ROOT));
            let input = egui::RawInput { events: std::mem::take(&mut self.kept), ..Default::default() };
            let mut output = self.ctx.run_ui(input, |ui| {
                host.logic(ui.ctx());
                host.show(ui);
            });
            output.textures_delta.clear();
        }

        /// The main window is not shown: the logic alone.
        fn hidden(&mut self, host: &mut Host) {
            self.kept.extend(host.take_events(egui::ViewportId::ROOT));
            let _ = self.ctx.run_logic(&egui::RawInput::default(), |ctx| host.logic(ctx));
        }

        /// The note window is shown: its own frame, without the logic.
        fn note_frame(&mut self, host: &mut Host) {
            let id = host.windows[0].id;
            let events = host.take_events(id);
            let info = egui::ViewportInfo { parent: Some(egui::ViewportId::ROOT), ..Default::default() };
            let input = egui::RawInput { viewport_id: id, viewports: std::iter::once((id, info)).collect(), events, ..Default::default() };
            let mut output = self.ctx.run_ui(input, |ui| render_child(id, ui));
            output.textures_delta.clear();
        }
    }

    #[test]
    fn control_requests_are_answered_while_no_window_is_drawn() {
        let (_t, mut host, windows) = two_windows("control-hidden");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        desktop.note_frame(&mut host);
        for (window, name) in windows.iter().zip(["From the main window", "From a note window"]) {
            let made = ask(window, "engine.execute", json!({"command": "notebook.create", "params": {"name": name}}));
            let inspected = ask(window, "ui.inspect", json!({}));
            desktop.hidden(&mut host);
            desktop.hidden(&mut host);
            assert!(made.try_recv().expect("answered").is_ok(), "{name}");
            let rows = inspected.try_recv().expect("answered").expect("inspect")["rows"].to_string();
            assert!(rows.contains(name), "{rows}");
        }
    }

    #[test]
    fn a_note_window_that_is_not_drawn_describes_itself_and_not_the_main_window() {
        let (_t, mut host, [_, note]) = two_windows("control-note-pass");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        desktop.note_frame(&mut host);
        for _ in 0..5 {
            desktop.frame(&mut host);
        }
        let inspected = ask(&note, "ui.inspect", json!({}));
        desktop.frame(&mut host);
        desktop.frame(&mut host);
        let passes = inspected.try_recv().expect("answered").expect("inspect")["pass"].as_u64();
        assert_eq!(passes, Some(desktop.ctx.cumulative_pass_nr_for(host.windows[0].id)));
        assert_ne!(passes, Some(desktop.ctx.cumulative_pass_nr_for(egui::ViewportId::ROOT)));
    }

    #[test]
    fn a_request_that_needs_a_frame_waits_for_it_while_others_only_read() {
        let (_t, mut host, [window, _]) = two_windows("control-frame");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        let key = ask(&window, "ui.key", json!({"key": "Escape"}));
        let new_window = ask(&window, "engine.execute", json!({"command": "window.new"}));
        let commands = ask(&window, "engine.commands", json!({}));
        desktop.hidden(&mut host);
        desktop.hidden(&mut host);
        assert!(commands.try_recv().expect("answered").is_ok());
        assert!(key.try_recv().is_err(), "a key press is not reported done before a frame can take it");
        assert!(new_window.try_recv().is_err(), "a window is not reported open before a frame can open it");
    }

    #[test]
    fn input_that_was_accepted_comes_before_a_later_request() {
        let (_t, mut host, [window, _]) = two_windows("control-order");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        let cut = ask(&window, "ui.cut", json!({}));
        desktop.frame(&mut host);
        assert!(cut.try_recv().expect("answered in the frame").is_ok());
        // Minimized before the next frame: the window has the event, and nothing has acted on it.
        let made = ask(&window, "engine.execute", json!({"command": "notebook.create", "params": {"name": "After the cut"}}));
        for _ in 0..4 {
            desktop.hidden(&mut host);
        }
        assert!(desktop.kept.contains(&egui::Event::Cut));
        assert!(made.try_recv().is_err(), "the request does not overtake the cut");
        desktop.frame(&mut host);
        assert!(made.try_recv().expect("answered in the frame that cuts").is_ok());
    }

    #[test]
    fn requests_that_change_something_keep_their_order() {
        let (_t, mut host, [window, _]) = two_windows("control-changes");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        let cut = ask(&window, "ui.cut", json!({}));
        let made = ask(&window, "engine.execute", json!({"command": "notebook.create", "params": {"name": "After the cut"}}));
        let opened = ask(&window, "ui.open", json!({"path": "after-the-cut"}));
        let inspected = ask(&window, "ui.inspect", json!({}));
        for _ in 0..3 {
            desktop.hidden(&mut host);
        }
        assert!(inspected.try_recv().expect("reading does not wait").is_ok());
        for reply in [&cut, &made, &opened] {
            assert!(reply.try_recv().is_err(), "nothing overtakes the cut");
        }
        desktop.frame(&mut host);
        for reply in [&cut, &made, &opened] {
            assert!(reply.try_recv().expect("answered in the frame").is_ok());
        }
    }

    #[test]
    fn a_paste_from_the_keyboard_comes_before_a_later_request() {
        let (_t, mut host, [window, _]) = two_windows("control-paste");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        for plain in [false, true] {
            host.queue_keyboard_paste(egui::ViewportId::ROOT, plain);
            let made = ask(&window, "engine.execute", json!({"command": "notebook.create", "params": {"name": "After the paste"}}));
            for _ in 0..3 {
                desktop.hidden(&mut host);
            }
            assert!(made.try_recv().is_err(), "the request does not overtake the paste");
            desktop.frame(&mut host);
            assert!(made.try_recv().expect("answered in the frame that pastes").is_ok());
        }
    }

    #[test]
    fn input_from_the_system_comes_before_a_later_request() {
        let (_t, mut host, [window, _]) = two_windows("control-native");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        // Losing the focus is not input, nor is the input method that goes away with it.
        let no_preview = egui::Event::Ime(egui::ImeEvent::Preedit { text: String::new(), active_range_chars: None });
        let typed = egui::Event::Ime(egui::ImeEvent::Commit("é".into()));
        let events = [
            (egui::Event::WindowFocused(false), false),
            (egui::Event::PointerGone, false),
            (no_preview, false),
            (typed, true),
            (egui::Event::Cut, true),
        ];
        for (event, waits) in events {
            host.note_input(&egui::RawInput { events: vec![event.clone()], ..Default::default() });
            desktop.kept.push(event.clone());
            let made = ask(&window, "engine.execute", json!({"command": "notebook.create", "params": {"name": "After the input"}}));
            for _ in 0..3 {
                desktop.hidden(&mut host);
            }
            assert_eq!(made.try_recv().is_err(), waits, "{event:?}");
            desktop.frame(&mut host);
            assert!(!waits || made.try_recv().expect("answered in the frame").is_ok());
        }
    }

    #[test]
    fn a_screenshot_that_waits_does_not_keep_the_notes_from_being_written() {
        let (_t, mut host, [window, _]) = two_windows("control-screenshot");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        let picture = ask(&window, "ui.screenshot", json!({}));
        let made = ask(&window, "engine.execute", json!({"command": "notebook.create", "params": {"name": "Meanwhile"}}));
        desktop.hidden(&mut host);
        desktop.hidden(&mut host);
        assert!(made.try_recv().expect("answered").is_ok());
        assert!(picture.try_recv().is_err(), "there is no picture of a window that is not drawn");
    }

    #[test]
    fn a_window_that_is_not_drawn_sees_what_another_program_made() {
        let (t, mut host, [window, _]) = two_windows("control-outside");
        let mut desktop = Desktop::new();
        desktop.frame(&mut host);
        let settings = notecraft_store::Settings::at(t.path().join("other.toml"));
        let mut other = notecraft_engine::Session::new(&t.path().join("notebooks"), settings).expect("session");
        other.run("notebook.create", &notecraft_engine::params_from_json(Some(&json!({"name": "Made elsewhere"})))).expect("notebook");
        // The system reports the change when it gets to it.
        let started = std::time::Instant::now();
        loop {
            let inspected = ask(&window, "ui.inspect", json!({}));
            desktop.hidden(&mut host);
            desktop.hidden(&mut host);
            let rows = inspected.try_recv().expect("answered").expect("inspect")["rows"].to_string();
            if rows.contains("Made elsewhere") {
                return;
            }
            assert!(started.elapsed().as_secs() < 20, "{rows}");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    fn a_window_that_is_drawn_answers_in_the_frame() {
        let (_t, mut host, [window, _]) = two_windows("control-drawn");
        let mut desktop = Desktop::new();
        for _ in 0..3 {
            desktop.frame(&mut host);
            let commands = ask(&window, "engine.commands", json!({}));
            desktop.hidden(&mut host);
            assert!(commands.try_recv().is_err(), "one logic pass comes before every frame");
            desktop.frame(&mut host);
            assert!(commands.try_recv().expect("answered").is_ok());
        }
    }
}
