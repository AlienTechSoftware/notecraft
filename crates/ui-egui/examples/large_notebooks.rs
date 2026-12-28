//! Measures NoteCraft with many notes: 1,000, 10,000 or 100,000 pages.
//!
//! ```text
//! cargo run --release -p notecraft-ui-egui --example large_notebooks -- make DIR PAGES
//! cargo run --release -p notecraft-ui-egui --example large_notebooks -- measure DIR [ROUNDS]
//! cargo run --release -p notecraft-ui-egui --example large_notebooks -- clicks DIR [PART/PARTS]
//! cargo run --release -p notecraft-ui-egui --example large_notebooks -- replay DIR LIST PART/PARTS
//! ```
//!
//! `make` writes a notebooks folder that is the same on every run. `measure` drives the real window
//! without a screen and prints one JSON object: milliseconds for each action (the median of ROUNDS),
//! the processor time an idle window uses, and the most memory the process held. Every action is
//! undone, so a folder can be measured again; the pages it adds end up in the recycle bin. Give it
//! a folder that `make` wrote, or a copy: should it be stopped half way, nothing is undone. The first round reads files the system may not have
//! in memory yet; it is reported apart as `cold`.
//!
//! `clicks` finds every control on every ribbon tab and File screen, and in the menus and dialogs
//! they open, clicks each once and prints how long the window took to answer. Some controls open a
//! file dialog, a web page or the microphone: run it where those cannot be reached, on a copy.

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use notecraft_engine::Session;
use notecraft_store::tree::{Node, page_file};
use notecraft_store::{NodeKind, Settings};
use notecraft_ui_egui::NoteCraftApp;
use notecraft_ui_egui::control::ControlRequest;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

type Fail = Box<dyn std::error::Error>;

fn main() -> Result<(), Fail> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["make", dir, pages] => make(Path::new(dir), pages.parse()?),
        ["measure", dir] => measure(Path::new(dir), 5),
        ["measure", dir, rounds] => measure(Path::new(dir), rounds.parse()?),
        ["clicks", dir] => clicks(Path::new(dir), 0, 1),
        ["clicks", dir, part] => {
            let (part, parts) = part.split_once('/').ok_or("PART/PARTS, for example 1/4")?;
            clicks(Path::new(dir), part.parse::<usize>()? - 1, parts.parse()?)
        }
        ["replay", dir, list, part] => {
            let (part, parts) = part.split_once('/').ok_or("PART/PARTS, for example 1/4")?;
            replay(Path::new(dir), Path::new(list), part.parse::<usize>()? - 1, parts.parse()?)
        }
        _ => Err("usage: large_notebooks make DIR PAGES | measure DIR [ROUNDS] | clicks DIR [PART/PARTS] | replay DIR LIST PART/PARTS".into()),
    }
}

// ---------- the notebooks ----------

const WORDS: &[&str] = &[
    "meeting", "budget", "review", "garden", "recipe", "travel", "lecture", "physics", "history", "project", "deadline", "invoice", "sketch",
    "library", "network", "battery", "window", "morning", "coffee", "bicycle", "mountain", "river", "holiday", "doctor", "school", "teacher",
    "keyboard", "engine", "protein", "market", "design", "contract", "station", "weather", "kitchen", "painting", "concert", "language", "grammar",
    "chapter", "formula", "sample", "result", "theory", "answer", "question", "summary", "agenda", "ticket", "energy",
];

/// A small repeatable random source, so two machines make the same folder.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below as u64) as usize
    }
    fn word(&mut self) -> &'static str {
        WORDS[self.roll(WORDS.len())]
    }
}

/// How many notebooks, sections in each, and pages in a section.
fn shape(pages: usize) -> (usize, usize, usize) {
    match pages {
        0..=2_000 => (4, 10, pages.div_ceil(40)),
        2_001..=20_000 => (5, 40, pages.div_ceil(200)),
        _ => (10, 100, pages.div_ceil(1_000)),
    }
}

fn make(dir: &Path, pages: usize) -> Result<(), Fail> {
    if dir.exists() {
        return Err(format!("{} is already there", dir.display()).into());
    }
    let (notebooks, sections, each) = shape(pages);
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let mut made = 0;
    for n in 0..notebooks {
        let notebook = dir.join("notebooks").join(format!("notebook-{n:02}"));
        node(&notebook, "notebook", &format!("Notebook {n}"), n)?;
        for s in 0..sections {
            let section = notebook.join(format!("section-{s:03}"));
            node(&section, "section", &format!("Section {s} {}", dice.word()), s)?;
            for p in 0..each {
                if made == pages {
                    return Ok(());
                }
                page(&section.join(format!("page-{p:04}")), made, p, &mut dice)?;
                made += 1;
            }
        }
    }
    Ok(())
}

fn node(dir: &Path, kind: &str, title: &str, at: usize) -> Result<(), Fail> {
    std::fs::create_dir_all(dir)?;
    let id = format!("{:020x}", dir.to_string_lossy().bytes().fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b))));
    let text = format!(
        "kind = \"{kind}\"\ntitle = \"{title}\"\nid = \"{id}\"\nformat = \"cmgfm\"\norder = {}\ncreated = \"2026-01-01T00:00:00Z\"\n",
        at * 10 + 10
    );
    Ok(std::fs::write(dir.join("_node.toml"), text)?)
}

/// About two kilobytes of words, half the pages in each format, and a picture on one page in ten.
/// One page in a thousand holds the word `zanzibar`, for a search with few results.
fn page(dir: &Path, number: usize, at: usize, dice: &mut Dice) -> Result<(), Fail> {
    std::fs::create_dir_all(dir.join("assets"))?;
    let title = format!("{} {} {number}", dice.word(), dice.word());
    let html = number.is_multiple_of(2);
    let mut body = String::new();
    for paragraph in 0..6 {
        let words: Vec<&str> = (0..45).map(|_| dice.word()).collect();
        let words = words.join(" ");
        if html {
            writeln!(body, "<p>{words}</p>")?
        } else {
            writeln!(body, "{words}\n")?
        }
        if paragraph == 2 && number % 1_000 == 7 {
            if html { writeln!(body, "<p>zanzibar</p>")? } else { writeln!(body, "zanzibar\n")? }
        }
    }
    if number.is_multiple_of(10) {
        std::fs::write(dir.join("assets/picture.png"), notecraft_ui_egui::LOGO_PNG)?;
        if html {
            writeln!(body, "<img src=\"assets/picture.png\" alt=\"a picture\">")?;
        } else {
            writeln!(body, "![a picture](assets/picture.png)")?;
        }
    }
    let (order, day) = (at * 10 + 10, "2026-01-01T00:00:00Z");
    let (name, text) = if html {
        let meta = [("id", format!("{number:020x}")), ("order", order.to_string()), ("created", day.into()), ("updated", day.into())]
            .map(|(key, value)| format!("<meta name=\"notecraft:{key}\" content=\"{value}\">\n"))
            .concat();
        let head = format!("<meta charset=\"utf-8\">\n<title>{title}</title>\n{meta}");
        ("index.html", format!("<!doctype html>\n<html>\n<head>\n{head}</head>\n<body>\n{body}</body>\n</html>\n"))
    } else {
        let front = format!("id: {number:020x}\ntitle: \"{title}\"\norder: {order}\ncreated: {day}\nupdated: {day}\ntags: []");
        ("index.md", format!("---\n{front}\n---\n\n{body}"))
    };
    Ok(std::fs::write(dir.join(name), text)?)
}

// ---------- the measurements ----------

/// Milliseconds `f` takes, and what it gives.
fn timed<T>(f: impl FnOnce() -> T) -> (f64, T) {
    let start = Instant::now();
    let out = f();
    (start.elapsed().as_secs_f64() * 1000.0, out)
}

fn settings(dir: &Path) -> Settings {
    let settings = Settings::at(dir.join("settings.toml"));
    for (key, value) in [("privacy_welcome_seen", "true"), ("pressure_unavailable_never", "true"), ("ui_language", "en")] {
        let _ = settings.set(key, value);
    }
    settings
}

/// One frame of the window, with the clicks and keys queued for it, up to the triangles the
/// graphics card is given. What the card does with them is not measured.
fn frame(h: &mut Harness<'_, NoteCraftApp>) {
    let events = h.state_mut().take_events();
    h.input_mut().events.extend(events);
    h.step();
    let shapes = h.output().shapes.clone();
    std::hint::black_box(h.ctx.tessellate(shapes, h.ctx.pixels_per_point()));
}

/// Draws frames for `time`, as the window does while it has work in the background, and gives the
/// longest one: how long the window did not answer.
fn frames_for(h: &mut Harness<'_, NoteCraftApp>, time: Duration) -> f64 {
    let end = Instant::now() + time;
    let mut longest = 0.0_f64;
    while Instant::now() < end {
        longest = longest.max(timed(|| frame(h)).0);
        std::thread::sleep(Duration::from_millis(16));
    }
    longest
}

fn ask(h: &mut Harness<'_, NoteCraftApp>, method: &str, p: Value) -> Result<Value, String> {
    let answer = ask_only(h, method, p);
    frame(h);
    answer
}

/// The same, without the frame after it.
fn ask_only(h: &mut Harness<'_, NoteCraftApp>, method: &str, p: Value) -> Result<Value, String> {
    let (request, answer) = ControlRequest::new(method, p);
    let ctx = h.ctx.clone();
    h.state_mut().handle_control(&ctx, request);
    answer.try_recv().unwrap_or_else(|_| Err("no answer".into()))
}

/// How many pages there are at and below these nodes.
fn count_pages(nodes: &[Node]) -> usize {
    nodes.iter().map(|n| usize::from(n.info.kind == NodeKind::Page) + count_pages(&n.children)).sum()
}

/// Runs a command through the window, and gives its time with that of the frame after it.
fn command(h: &mut Harness<'_, NoteCraftApp>, id: &str, args: Value) -> Result<(f64, Value), Fail> {
    let (ms, answer) = timed(|| ask(h, "engine.execute", json!({"command": id, "params": args})));
    Ok((ms, answer.map_err(|e| format!("{id}: {e}"))?))
}

/// The first page of the section in the middle of the middle notebook.
fn middle_page(session: &Session) -> Option<PathBuf> {
    let notebook = session.tree().get(session.tree().len() / 2)?;
    let section = notebook.children.get(notebook.children.len() / 2)?;
    section.children.first().map(|page| page.path.clone())
}

/// Processor time this process has used, and the most memory it held, in milliseconds and
/// megabytes. Read from `/proc`, so zero elsewhere than on Linux.
fn used() -> (f64, f64) {
    let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
    let after_name = stat.rsplit_once(')').map_or("", |(_, rest)| rest);
    let ticks: f64 = after_name.split_whitespace().skip(11).take(2).filter_map(|t| t.parse::<f64>().ok()).sum();
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let peak = status.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|l| l.split_whitespace().next()?.parse::<f64>().ok());
    (ticks * 10.0, peak.unwrap_or_default() / 1024.0)
}

fn measure(dir: &Path, rounds: usize) -> Result<(), Fail> {
    let root = dir.join("notebooks");
    if !root.is_dir() {
        return Err(format!("{} has no notebooks; run `make` first", dir.display()).into());
    }
    let mut times: Vec<(&str, Vec<f64>)> = Vec::new();
    let mut add = |name: &'static str, ms: f64| match times.iter_mut().find(|(n, _)| *n == name) {
        Some((_, all)) => all.push(ms),
        None => times.push((name, vec![ms])),
    };

    // Starting: read the notebooks, then the window until its first frame.
    for _ in 0..rounds {
        let (ms, session) = timed(|| Session::new(&root, settings(dir)));
        add("start: read the notebooks", ms);
        drop(session?);
    }

    let session = Session::new(&root, settings(dir))?;
    let pages = count_pages(session.tree());
    let open = middle_page(&session).ok_or("no page to open")?;
    // The pages written to below are put back as they were at the end.
    let others: Vec<PathBuf> = notecraft_store::tree::children(open.parent().ok_or("a page is in a section")?)
        .into_iter()
        .filter(|(_, node)| node.kind == NodeKind::Page)
        .map(|(page, _)| page)
        .take(rounds.max(2))
        .collect();
    let before: Vec<(PathBuf, Vec<u8>)> = [Some(&open), others.last()]
        .into_iter()
        .flatten()
        .filter_map(|page| page_file(page))
        .map(|(_, file)| std::fs::read(&file).map(|bytes| (file, bytes)))
        .collect::<Result<_, _>>()?;
    let section = open.parent().ok_or("a page is in a section")?.to_string_lossy().into_owned();
    let app = NoteCraftApp::new(session);
    let build = |app| Harness::builder().with_size(egui::vec2(1200.0, 760.0)).build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app);
    let (ms, mut h) = timed(|| build(app));
    add("start: first frame", ms);
    add("start: longest frame of the first 3 s", frames_for(&mut h, Duration::from_secs(3)));

    // Standing still, with a page open: every frame, and what the background costs.
    h.state_mut().open_path(&open.to_string_lossy());
    frames_for(&mut h, Duration::from_secs(1));
    let busy = used().0;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(4) {
        std::thread::sleep(Duration::from_millis(100));
    }
    add("idle: processor time in the background, ms per second", (used().0 - busy) / start.elapsed().as_secs_f64());
    for _ in 0..rounds * 20 {
        add("frame with a page open", timed(|| frame(&mut h)).0);
    }

    // Typing, the pointer moving over the window, and scrolling.
    ask(&mut h, "ui.caret", json!({"block": 1}))?;
    frames_for(&mut h, Duration::from_millis(300));
    for _ in 0..rounds * 10 {
        add("type a letter", timed(|| ask(&mut h, "ui.text", json!({"text": "a"}))).0);
    }
    frames_for(&mut h, Duration::from_millis(1500));
    for step in 0..rounds * 10 {
        h.event(egui::Event::PointerMoved(egui::pos2(20.0 + 20.0 * step as f32, 20.0 + 12.0 * step as f32)));
        add("move the pointer", timed(|| frame(&mut h)).0);
    }
    for _ in 0..rounds * 10 {
        let scroll = json!({"y": -40.0});
        add("scroll the page", timed(|| ask(&mut h, "ui.scroll", scroll)).0);
    }

    // Going to another section, and to another notebook.
    let elsewhere: Vec<(&str, PathBuf)> = {
        let tree = h.state().session().tree();
        let sections = tree[tree.len() / 2].children.iter().map(|n| ("open another section", n.path.clone()));
        let notebooks = tree.iter().map(|n| ("open another notebook", n.path.clone()));
        sections.take(rounds).chain(notebooks.take(rounds)).collect()
    };
    for (name, path) in &elsewhere {
        let (ms, ()) = timed(|| {
            h.state_mut().open_path(&path.to_string_lossy());
            let end = Instant::now() + Duration::from_secs(60);
            while !h.state().current_page().is_some_and(|page| page.starts_with(path)) && Instant::now() < end {
                frame(&mut h);
            }
            frame(&mut h);
        });
        add(name, ms);
    }

    // Going to another page in the section.
    for other in &others {
        let (ms, ()) = timed(|| {
            h.state_mut().open_path(&other.to_string_lossy());
            let end = Instant::now() + Duration::from_secs(60);
            while h.state().current_page() != Some(other.as_path()) && Instant::now() < end {
                frame(&mut h);
            }
        });
        add("open a page", ms);
    }

    // The search box: words put into it, until pages with them are listed under it. Before anything
    // else that searches: the first search reads every page.
    let listed = |h: &mut Harness<'_, NoteCraftApp>, words: &str| -> Result<(f64, f64), Fail> {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
        frame(h);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        frame(h);
        let (start, mut longest) = (Instant::now(), 0.0_f64);
        h.event(egui::Event::Text(words.into()));
        while start.elapsed() < Duration::from_secs(120) {
            longest = longest.max(timed(|| frame(h)).0);
            // Asked what it lists, the window first waits for a search under way: timed with it.
            let shown = ask_only(h, "ui.inspect", json!({}))?;
            longest = longest.max(timed(|| frame(h)).0);
            let took = start.elapsed().as_secs_f64() * 1000.0;
            if shown["search"]["query"] == words && shown["search"]["hits"].as_array().is_some_and(|hits| !hits.is_empty()) {
                return Ok((took, longest));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Err(format!("nothing was listed for {words}").into())
    };
    let (took, longest) = listed(&mut h, "coffee")?;
    add("search box: the first words", took);
    add("search box: longest frame of the first words", longest);
    for round in 0..rounds * 2 {
        let (took, longest) = listed(&mut h, ["river", "coffee"][round % 2])?;
        add("search box: other words", took);
        add("search box: longest frame of other words", longest);
    }

    h.key_press(egui::Key::Escape);
    frame(&mut h);

    // Changing the notebook. The longest frame after each covers the window catching up with the disk.
    for round in 0..rounds {
        let (ms, made) = command(&mut h, "node.create", json!({"parent": section, "kind": "page", "title": format!("New {round}")}))?;
        add("add a page", ms);
        add("add a page: longest frame of the next 1.5 s", frames_for(&mut h, Duration::from_millis(1500)));
        let page = made.as_str().or_else(|| made.get("path").and_then(Value::as_str)).ok_or_else(|| format!("no path in {made}"))?.to_string();
        add("rename a page", command(&mut h, "node.title", json!({"path": page, "title": format!("Renamed {round}")}))?.0);
        let body = format!("{} {round}\n", "some words to save ".repeat(40));
        add("save a page", command(&mut h, "page.save", json!({"path": page, "body": body}))?.0);
        add("delete a page", command(&mut h, "node.delete", json!({"path": page}))?.0);
        frames_for(&mut h, Duration::from_millis(1500));
    }

    // Putting a page one place up and back, and the lists that look at every page.
    let sibling = others.last().ok_or("a page to move")?.to_string_lossy().into_owned();
    // The first page of a section cannot go up.
    for _ in 0..if others.len() > 1 { rounds } else { 0 } {
        add("move a page up or down", command(&mut h, "node.move_up", json!({"path": sibling}))?.0);
        add("move a page up or down", command(&mut h, "node.move_down", json!({"path": sibling}))?.0);
        frames_for(&mut h, Duration::from_millis(1500));
    }
    for (name, id, args) in [("list: tagged notes", "tags.find", json!({})), ("list: authors", "authors.list", json!({}))] {
        for _ in 0..rounds {
            match command(&mut h, id, args.clone()) {
                Ok((ms, _)) => add(name, ms),
                Err(e) => eprintln!("{e}"),
            }
        }
    }

    // The menu of a page in the pane: the longest frame while it is open.
    let title = notecraft_store::tree::read_node(Path::new(&sibling)).map(|n| n.title).unwrap_or_default();
    let row = h.query_all_by(|n| n.label().is_some_and(|l| l.contains(&title))).map(|n| n.rect().center()).min_by(|a, b| a.x.total_cmp(&b.x));
    if row.is_none() {
        eprintln!("the page {title} is not in the pane, so its menu is not measured");
    }
    if let Some(at) = row {
        for _ in 0..rounds {
            for pressed in [true, false] {
                h.event(egui::Event::PointerMoved(at));
                h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE });
                frame(&mut h);
            }
            for _ in 0..3 {
                add("a frame with a page's menu open", timed(|| frame(&mut h)).0);
            }
            h.key_press(egui::Key::Escape);
            frame(&mut h);
        }
    }

    // Typing in the search box just after a page changed.
    for _ in 0..rounds {
        command(&mut h, "page.save", json!({"path": sibling, "body": "changed just now\n"}))?;
        add("search just after a change", command(&mut h, "search.query", json!({"q": "coffee", "limit": "20"}))?.0);
    }

    // The search command, as an agent or the command line runs it.
    let find = |h: &mut Harness<'_, NoteCraftApp>, words: &str| command(h, "search.query", json!({"q": words, "limit": "20"}));
    // A file is only trusted a few seconds after it last changed, and the actions above changed some.
    std::thread::sleep(Duration::from_secs(4));
    find(&mut h, "zanzibar")?;
    for _ in 0..rounds {
        for (name, words) in [("search: a rare word", "zanzibar"), ("search: a common word", "coffee"), ("search: two words", "coffee river")] {
            add(name, find(&mut h, words)?.0);
        }
    }

    let peak = used().1;
    drop(h);
    for (file, bytes) in before {
        std::fs::write(file, bytes)?;
    }

    let middle = |all: &[f64]| {
        let mut all = all.to_vec();
        all.sort_by(f64::total_cmp);
        (all[all.len() / 2] * 100.0).round() / 100.0
    };
    let report: serde_json::Map<String, Value> = times
        .iter()
        .map(|(name, all)| {
            let first = (all[0] * 100.0).round() / 100.0;
            ((*name).to_string(), json!({"ms": middle(all), "cold": first, "rounds": all.len()}))
        })
        .collect();
    println!("{}", serde_json::to_string_pretty(&json!({"pages": pages, "peak_mb": peak.round(), "times": report}))?);
    Ok(())
}

// ---------- every control ----------

/// Where the controls are looked for: a ribbon tab, or a screen of the File menu.
#[derive(Clone, Copy)]
enum Place {
    Tab(&'static str),
    File(&'static str),
}

const PLACES: &[Place] = &[
    Place::Tab("Home"),
    Place::Tab("Insert"),
    Place::Tab("Draw"),
    Place::Tab("History"),
    Place::Tab("Review"),
    Place::Tab("View"),
    Place::File("Info"),
    Place::File("New"),
    Place::File("Open"),
    Place::File("Save a Copy"),
    Place::File("Print"),
    Place::File("Export"),
    Place::File("Options"),
    Place::File("Account"),
    Place::File("About"),
];

/// A control as a person would name it: what it is and what it says.
type Control = (String, String);

fn is_control(role: egui::accesskit::Role) -> bool {
    use egui::accesskit::Role;
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::ComboBox
            | Role::Tab
            | Role::MenuItem
            | Role::Link
            | Role::Switch
            | Role::TreeItem
            | Role::ListItem
            | Role::ListBoxOption
            | Role::ColorWell
            | Role::TextInput
            | Role::SpinButton
            | Role::Slider
    )
}

fn controls(h: &Harness<'_, NoteCraftApp>) -> Vec<Control> {
    let screen = h.ctx.content_rect();
    let mut found: Vec<Control> = Vec::new();
    for node in h.query_all_by(|n| is_control(n.role()) && !n.is_disabled()) {
        let label = node.accesskit_node().label().unwrap_or_default().replace('\n', " ");
        let control = (format!("{:?}", node.accesskit_node().role()), label);
        if !control.1.trim().is_empty() && screen.contains(node.rect().center()) && !found.contains(&control) {
            found.push(control);
        }
    }
    found
}

/// How the window answered one click.
struct Answer {
    /// The frame that took the click.
    first: f64,
    /// The longest frame until the window was still.
    longest: f64,
    /// From the click until the window was still, waiting included.
    still: f64,
}

/// Draws frames until none is asked for soon, and gives the longest.
fn until_still(h: &mut Harness<'_, NoteCraftApp>, limit: Duration) -> f64 {
    let end = Instant::now() + limit;
    let (mut longest, mut quiet) = (0.0_f64, 0);
    while quiet < 2 && Instant::now() < end {
        longest = longest.max(timed(|| frame(h)).0);
        let next = h.output().viewport_output.get(&egui::ViewportId::ROOT).map_or(Duration::MAX, |v| v.repaint_delay);
        quiet = if next > Duration::from_millis(100) { quiet + 1 } else { 0 };
        std::thread::sleep(next.min(Duration::from_millis(8)));
    }
    longest
}

fn click(h: &mut Harness<'_, NoteCraftApp>, control: &Control) -> Option<Answer> {
    // The newest of several with the same name: what a menu or dialog put on top.
    let at = h
        .query_all_by(|n| {
            is_control(n.role()) && format!("{:?}", n.role()) == control.0 && n.label().unwrap_or_default().replace('\n', " ") == control.1
        })
        .last()?
        .rect()
        .center();
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let start = Instant::now();
    h.event(egui::Event::PointerMoved(at));
    let mut first = timed(|| frame(h)).0;
    h.event(button(true));
    first = first.max(timed(|| frame(h)).0);
    h.event(button(false));
    first = first.max(timed(|| frame(h)).0);
    let longest = until_still(h, Duration::from_millis(800)).max(first);
    Some(Answer { first, longest, still: start.elapsed().as_secs_f64() * 1000.0 })
}

/// Puts everything away and goes to `place`, with the caret in the page.
fn go(h: &mut Harness<'_, NoteCraftApp>, place: Place, page: &Path) {
    let _ = ask(h, "ui.dialog.close", json!({}));
    for _ in 0..2 {
        h.key_press(egui::Key::Escape);
        frame(h);
    }
    h.state_mut().close_backstage();
    if h.state().current_page() != Some(page) {
        h.state_mut().open_path(&page.to_string_lossy());
    }
    until_still(h, Duration::from_millis(800));
    match place {
        Place::Tab(tab) => {
            let _ = ask(h, "ui.caret", json!({"block": 1}));
            click(h, &("Tab".into(), tab.into())).or_else(|| click(h, &("Button".into(), tab.into())));
        }
        Place::File(screen) => h.state_mut().open_backstage_page(screen),
    }
    until_still(h, Duration::from_millis(800));
}

/// Of a long list a click opens (fonts, symbols, emoji), this many are clicked, evenly spread.
const OF_A_LIST: usize = 30;

/// The window over the notebooks in `dir`, 2400 points wide so that the whole ribbon shows, and a
/// page to open.
fn wide_window(dir: &Path) -> Result<(Harness<'static, NoteCraftApp>, PathBuf), Fail> {
    let session = Session::new(&dir.join("notebooks"), settings(dir))?;
    let page = middle_page(&session).ok_or("no page to open")?;
    let app = NoteCraftApp::new(session);
    let size = egui::vec2(2400.0, 1000.0);
    Ok((Harness::builder().with_size(size).build_ui_state(|ui, app: &mut NoteCraftApp| app.show(ui), app), page))
}

/// Clicks again what `clicks` listed, so that two versions can be compared on the same clicks:
/// `list` holds one click a line, as `clicks` names them. Each starts from a new window.
fn replay(dir: &Path, list: &Path, part: usize, parts: usize) -> Result<(), Fail> {
    let text = std::fs::read_to_string(list)?;
    let mut rows = Vec::new();
    for line in text.lines().skip(part).step_by(parts) {
        let mut words: std::collections::VecDeque<&str> = line.split(" > ").collect();
        let first = words.pop_front().unwrap_or_default();
        let named = if first == "File" { words.pop_front().unwrap_or_default() } else { first };
        let place = PLACES.iter().copied().find(|p| match p {
            Place::Tab(tab) => first != "File" && *tab == named,
            Place::File(screen) => first == "File" && *screen == named,
        });
        let Some(place) = place else { continue };
        let (mut h, page) = wide_window(dir)?;
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            go(&mut h, place, &page);
            let mut answer = None;
            for word in words {
                let control = controls(&h).into_iter().rfind(|(_, label)| label == word)?;
                answer = Some(click(&mut h, &control)?);
            }
            answer
        }));
        rows.push(match went {
            Ok(Some(a)) => json!({"click": line, "first": a.first, "longest": a.longest, "still": a.still}),
            Ok(None) => json!({"click": line, "missing": true}),
            Err(_) => json!({"click": line, "panicked": true}),
        });
    }
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}

/// Clicks every `parts`th control of every place, starting at `part`, and what each opens.
fn clicks(dir: &Path, part: usize, parts: usize) -> Result<(), Fail> {
    let quiet = std::panic::take_hook();
    let began = Instant::now();
    let mut rows = Vec::new();
    for &place in PLACES {
        let name = match place {
            Place::Tab(tab) => tab.to_string(),
            Place::File(screen) => format!("File > {screen}"),
        };
        let (mut h, mut page) = wide_window(dir)?;
        go(&mut h, place, &page);
        let here = controls(&h);
        // A control is a path: the click that opened a menu or dialog, then the one inside it.
        let mut left: Vec<Vec<Control>> = here.iter().skip(part).step_by(parts).rev().map(|c| vec![c.clone()]).collect();
        let mut seen: std::collections::HashSet<Control> = here.iter().cloned().collect();
        while let Some(path) = left.pop() {
            if rows.len() % 20 == 0 {
                eprintln!("{:.0} s: {} clicked, {} known to be left in {name}", began.elapsed().as_secs_f64(), rows.len(), left.len() + 1);
            }
            std::panic::set_hook(Box::new(|_| {}));
            let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                go(&mut h, place, &page);
                let (last, before) = path.split_last()?;
                for step in before {
                    click(&mut h, step)?;
                }
                let answer = click(&mut h, last)?;
                Some((answer, controls(&h)))
            }));
            let _ = std::panic::take_hook();
            let words: Vec<&str> = path.iter().map(|c| c.1.as_str()).collect();
            let words = format!("{name} > {}", words.join(" > "));
            match went {
                Ok(Some((answer, now))) => {
                    if path.len() < 3 {
                        let new: Vec<Control> = now.into_iter().filter(|c| seen.insert(c.clone())).collect();
                        let step = new.len().div_ceil(OF_A_LIST).max(1);
                        if step > 1 {
                            eprintln!("{words}: {} of {} controls clicked", new.len().div_ceil(step), new.len());
                        }
                        left.extend(new.into_iter().step_by(step).rev().map(|control| path.iter().cloned().chain([control]).collect()));
                    }
                    rows.push(json!({"click": words, "first": answer.first, "longest": answer.longest, "still": answer.still}));
                }
                Ok(None) => rows.push(json!({"click": words, "missing": true})),
                Err(_) => rows.push(json!({"click": words, "panicked": true})),
            }
            // A control that is not there any more, or a crash, leaves a window not to be trusted.
            if rows.last().is_some_and(|row| row.get("first").is_none()) {
                (h, page) = wide_window(dir)?;
            }
        }
    }
    std::panic::set_hook(quiet);
    println!("{}", serde_json::to_string_pretty(&rows)?);
    Ok(())
}
