//! Page templates (issue #173): pages to start from, as OneNote's Insert > Page Templates offers.
//!
//! Two kinds:
//!
//! - **Built in**: a few starting pages kept here as Markdown, with the paper they are drawn on.
//!   A new page from one is an ordinary new page (its own id, order and date) whose words are the
//!   template's, written in whichever format the section uses.
//! - **Saved**: a page someone kept as a template. It is a copy of that page's folder (its words,
//!   boxes, ink, pictures and other files, its paper and its colour; not its subpages) under
//!   `.notecraft/templates/` in the notebooks folder. A dot folder is not a notebook, so the tree
//!   never shows it. A new page from one is a copy of that folder with ids of its own, the way
//!   Copy makes one.
//!
//! Either way the new page goes last in the section and has no title yet, as Add Page does: the
//! template gives the page its contents, not its name. Nothing is ever written over a page that
//! is already there.

use crate::error::{Result, StoreError};
use crate::ops;
use crate::page::{set_appearance, write_atomic};
use crate::settings::Settings;
use crate::tree::{self, page_file, read_node};
use notecraft_formats::{frontmatter, html, markdown, render};
use notecraft_model::{NodeKind, PageFormat, kv, names, time::iso_now};
use std::fs;
use std::path::{Path, PathBuf};

mod calendar;

pub use calendar::{
    CARDS as CALENDAR_CARDS, Card as CalendarCard, Insert as CalendarInsert, Layout as CalendarLayout, Names as CalendarNames,
    Options as CalendarOptions, Size as CalendarSize, Style as CalendarStyle, calendar_body, calendar_body_in, calendar_layout,
    card as calendar_card, insert_into as calendar_insert_into, insert_layout as calendar_insert_layout, insert_words as calendar_insert_words,
};
use calendar::{MONTH_CARD, QUARTER_CARD, YEAR_CARD};

/// A starting page that ships with NoteCraft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltIn {
    /// What `template` names it by: `builtin:<id>`.
    pub id: &'static str,
    pub name: &'static str,
    pub category: Category,
    /// The paper it is drawn on (see `page.paper`), if it has one.
    pub paper: Option<&'static str>,
    /// The background picture it is drawn over (see `page.background`), if it has one.
    pub background: Option<&'static str>,
    /// The page colour it is given (see `page.page-color`), if it has one.
    pub colour: Option<&'static str>,
    /// Its words, as Markdown. Empty for a template that is only paper.
    pub body: &'static str,
}

/// The groups OneNote's gallery sorts its templates into, and one for saved ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Academic,
    Blank,
    Business,
    Planners,
    /// Month and year calendars, made for the month a page is created in.
    Calendars,
    /// Pages with a colour or a picture behind them.
    Decorative,
    /// Pages saved as templates.
    Mine,
}

impl Category {
    pub const ALL: [Category; 7] =
        [Category::Academic, Category::Blank, Category::Business, Category::Planners, Category::Calendars, Category::Decorative, Category::Mine];

    pub fn id(self) -> &'static str {
        match self {
            Category::Academic => "academic",
            Category::Blank => "blank",
            Category::Business => "business",
            Category::Planners => "planners",
            Category::Calendars => "calendars",
            Category::Decorative => "decorative",
            Category::Mine => "mine",
        }
    }

    /// The English name, which the window translates.
    pub fn label(self) -> &'static str {
        match self {
            Category::Academic => "Academic",
            Category::Blank => "Blank",
            Category::Business => "Business",
            Category::Planners => "Planners",
            Category::Calendars => "Calendars",
            Category::Decorative => "Decorative",
            Category::Mine => "My Templates",
        }
    }
}

pub const BUILT_IN: &[BuiltIn] = &[
    BuiltIn {
        id: "lecture-notes",
        name: "Lecture Notes",
        category: Category::Academic,
        colour: None,
        background: None,
        paper: Some("college"),
        body: "## Course and lecture\n\n## Key ideas\n\n- \n\n## Notes\n\n## Questions to follow up\n\n- [ ] \n\n## Summary\n",
    },
    BuiltIn {
        id: "study-guide",
        name: "Study Guide",
        category: Category::Academic,
        colour: None,
        background: None,
        paper: None,
        body: "## Topic\n\n## Terms to know\n\n| Term | Meaning |\n| --- | --- |\n|  |  |\n\n## Main points\n\n1. \n\n## Practice\n\n- [ ] \n",
    },
    BuiltIn {
        id: "college-ruled",
        name: "College Ruled",
        category: Category::Blank,
        colour: None,
        background: None,
        paper: Some("college"),
        body: "",
    },
    BuiltIn { id: "grid", name: "Grid", category: Category::Blank, colour: None, background: None, paper: Some("grid-medium"), body: "" },
    BuiltIn {
        id: "meeting-notes",
        name: "Meeting Notes",
        category: Category::Business,
        colour: None,
        background: None,
        paper: None,
        body: "## Attendees\n\n- \n\n## Agenda\n\n1. \n\n## Notes\n\n## Decisions\n\n- \n\n## Action items\n\n- [ ] \n",
    },
    BuiltIn {
        id: "project-overview",
        name: "Project Overview",
        category: Category::Business,
        colour: None,
        background: None,
        paper: None,
        body: "## Goal\n\n## Scope\n\n## Milestones\n\n| Milestone | Owner | Due |\n| --- | --- | --- |\n|  |  |  |\n\n## Risks\n\n- \n\n## Next steps\n\n- [ ] \n",
    },
    BuiltIn {
        id: "to-do-list",
        name: "To Do List",
        category: Category::Planners,
        colour: None,
        background: None,
        paper: None,
        body: "## Today\n\n- [ ] \n\n## This week\n\n- [ ] \n\n## Later\n\n- [ ] \n",
    },
    BuiltIn {
        id: "weekly-planner",
        name: "Weekly Planner",
        category: Category::Planners,
        colour: None,
        background: None,
        paper: None,
        body: "## Monday\n\n- [ ] \n\n## Tuesday\n\n- [ ] \n\n## Wednesday\n\n- [ ] \n\n## Thursday\n\n- [ ] \n\n## Friday\n\n- [ ] \n\n## Weekend\n\n- [ ] \n",
    },
    // Calendars: the body here is only the card's picture. A new page gets the real months, made
    // when it is created (see `calendar_body`).
    BuiltIn {
        id: "monthly-calendar",
        name: "Monthly Calendar",
        category: Category::Calendars,
        colour: None,
        background: None,
        paper: None,
        body: MONTH_CARD,
    },
    BuiltIn {
        id: "monthly-notes",
        name: "Monthly with Notes",
        category: Category::Calendars,
        colour: None,
        background: None,
        paper: None,
        body: MONTH_CARD,
    },
    BuiltIn {
        id: "yearly-calendar",
        name: "Yearly Calendar",
        category: Category::Calendars,
        colour: None,
        background: None,
        paper: None,
        body: YEAR_CARD,
    },
    BuiltIn { id: "yearly-grid", name: "Yearly Grid", category: Category::Calendars, colour: None, background: None, paper: None, body: YEAR_CARD },
    BuiltIn {
        id: "quarterly-calendar",
        name: "Quarters",
        category: Category::Calendars,
        colour: None,
        background: None,
        paper: None,
        body: QUARTER_CARD,
    },
    BuiltIn {
        id: "fiscal-year",
        name: "Fiscal Year",
        category: Category::Calendars,
        colour: None,
        background: None,
        paper: None,
        body: QUARTER_CARD,
    },
    // Coloured pages: the page itself is the colour, with no lines.
    BuiltIn {
        id: "pale-yellow-page",
        name: "Pale Yellow Page",
        category: Category::Blank,
        colour: Some("#FFF4B8"),
        background: None,
        paper: None,
        body: "",
    },
    BuiltIn { id: "mint-page", name: "Mint Page", category: Category::Decorative, colour: Some("#D8F3E4"), background: None, paper: None, body: "" },
    BuiltIn {
        id: "sky-blue-page",
        name: "Sky Blue Page",
        category: Category::Blank,
        colour: Some("#D6EBFA"),
        background: None,
        paper: None,
        body: "",
    },
    BuiltIn { id: "pink-page", name: "Pink Page", category: Category::Decorative, colour: Some("#FADCE8"), background: None, paper: None, body: "" },
    BuiltIn { id: "grey-page", name: "Grey Page", category: Category::Decorative, colour: Some("#E6E8EB"), background: None, paper: None, body: "" },
    // Pages with a repeating picture behind the words. The picture is a name the app draws.
    BuiltIn {
        id: "leaves-page",
        name: "Leaves",
        category: Category::Decorative,
        colour: None,
        background: Some("leaves-margin-ltr"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "butterflies-page",
        name: "Butterflies",
        category: Category::Decorative,
        colour: None,
        background: Some("butterflies-margin-ltr"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "cats-page",
        name: "Cats",
        category: Category::Decorative,
        colour: None,
        background: Some("cats-margin-ltr"),
        paper: None,
        body: "",
    },
    BuiltIn { id: "dogs-page", name: "Dogs", category: Category::Decorative, colour: None, background: Some("dogs"), paper: None, body: "" },
    BuiltIn { id: "bows-page", name: "Bows", category: Category::Decorative, colour: None, background: Some("bows"), paper: None, body: "" },
    BuiltIn {
        id: "arabesque-page",
        name: "Arabesque",
        category: Category::Decorative,
        colour: None,
        background: Some("arabesque"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "arabesque-edge-ltr-page",
        name: "Arabesque Edge",
        category: Category::Decorative,
        colour: None,
        background: Some("arabesque-edge-margin-ltr"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "arabesque-edge-rtl-page",
        name: "Arabesque Edge (RTL)",
        category: Category::Decorative,
        colour: None,
        background: Some("arabesque-edge-margin-rtl"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "leaves-rtl-page",
        name: "Leaves (RTL)",
        category: Category::Decorative,
        colour: None,
        background: Some("leaves-margin-rtl"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "cats-rtl-page",
        name: "Cats (RTL)",
        category: Category::Decorative,
        colour: None,
        background: Some("cats-margin-rtl"),
        paper: None,
        body: "",
    },
    BuiltIn {
        id: "butterflies-rtl-page",
        name: "Butterflies (RTL)",
        category: Category::Decorative,
        colour: None,
        background: Some("butterflies-margin-rtl"),
        paper: None,
        body: "",
    },
];

/// A template that can be picked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    /// `builtin:<id>` or `saved:<folder>`: what `new_page` and the engine take.
    pub id: String,
    pub name: String,
    pub category: Category,
    pub source: Source,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    BuiltIn(BuiltIn),
    /// The template's folder.
    Saved(PathBuf),
}

/// Where saved templates are kept: `.notecraft/templates` in the notebooks folder.
pub fn folder(root: &Path) -> PathBuf {
    root.join(".notecraft").join("templates")
}

/// Every template: the built-in ones, then the saved ones by name.
pub fn list(root: &Path) -> Vec<Template> {
    let mut all: Vec<_> = BUILT_IN.iter().map(built_in).collect();
    let mut saved: Vec<_> = tree::children(&folder(root)).into_iter().filter_map(|(dir, info)| saved_template(dir, info)).collect();
    saved.sort_by_key(|t| t.name.to_lowercase());
    all.extend(saved);
    all
}

fn built_in(b: &BuiltIn) -> Template {
    Template { id: format!("builtin:{}", b.id), name: b.name.to_string(), category: b.category, source: Source::BuiltIn(*b) }
}

fn saved_template(dir: PathBuf, info: tree::NodeInfo) -> Option<Template> {
    if info.kind != NodeKind::Page {
        return None;
    }
    let name = dir.file_name()?.to_string_lossy();
    let title = if info.title.trim().is_empty() || info.title == tree::UNTITLED_PAGE { name.to_string() } else { info.title };
    Some(Template { id: format!("saved:{name}"), name: title, category: Category::Mine, source: Source::Saved(dir) })
}

/// Look up only the requested template. Match a listed name so an id cannot
/// supply a path outside the template folder.
pub fn find(root: &Path, id: &str) -> Option<Template> {
    let id = id.trim();
    if let Some(name) = id.strip_prefix("builtin:") {
        return BUILT_IN.iter().find(|b| b.id == name).map(built_in);
    }
    let name = id.strip_prefix("saved:")?;
    if name.starts_with('.') || name == "assets" {
        return None;
    }
    let paths = tree::whole_listing(|| fs::read_dir(folder(root))?.map(|e| e.map(|e| e.path())).collect()).ok()?;
    let dir = paths.into_iter().find(|path| tree::folder_name(path) == name)?;
    let info = read_node(&dir)?;
    saved_template(dir, info)
}

/// Keeps the page at `page` as a template called `name`: a copy of its folder, without its
/// subpages. Returns the template's folder. Saving under a name already taken keeps both.
pub fn save(root: &Path, page: &Path, name: &str) -> Result<PathBuf> {
    let name = name.trim();
    if name.is_empty() {
        return Err(StoreError::invalid("a template needs a name"));
    }
    if read_node(page).is_none_or(|n| n.kind != NodeKind::Page) {
        return Err(StoreError::invalid(format!("{} is not a page", page.display())));
    }
    let dir = folder(root);
    fs::create_dir_all(&dir).map_err(|e| StoreError::io("create", &dir, e))?;
    let target = ops::unique_child(&dir, &names::slug(name));
    if let Err(e) = copy_page_only(page, &target) {
        let _ = fs::remove_dir_all(&target);
        return Err(StoreError::io("copy", &target, e));
    }
    if let Err(e) = ops::set_title(&target, name) {
        let _ = fs::remove_dir_all(&target);
        return Err(e);
    }
    // Naming it kept a version of it, as any change to a page does; a template has no history.
    drop_history(&target);
    Ok(target)
}

/// Takes a saved template away. Built-in ones cannot be.
pub fn remove(root: &Path, id: &str) -> Result<()> {
    match find(root, id).map(|t| t.source) {
        Some(Source::Saved(dir)) => ops::remove_tree(&dir).map_err(|e| StoreError::io("remove", &dir, e)),
        Some(Source::BuiltIn(_)) => Err(StoreError::invalid("a built-in template cannot be removed")),
        None => Err(StoreError::NotFound(format!("there is no template {id}"))),
    }
}

/// A new page in `parent` (a section, or a page for a subpage), last there, started from the
/// template. Returns the new page's folder.
pub fn new_page(template: &Template, parent: &Path, settings: &Settings) -> Result<PathBuf> {
    let order = ops::next_order(parent)?;
    new_page_at(template, parent, settings, order)
}

/// Use an order from the caller's tree, including when the numbers have gaps.
pub fn new_page_at(template: &Template, parent: &Path, settings: &Settings, order: u32) -> Result<PathBuf> {
    new_page_at_with(template, parent, settings, order, None)
}

/// [`new_page`], with the month, colours and layout a calendar page is made with. Other
/// templates ignore them; a calendar without them is this month, in the default style.
pub fn new_page_with(template: &Template, parent: &Path, settings: &Settings, calendar: Option<&CalendarOptions>) -> Result<PathBuf> {
    let order = ops::next_order(parent)?;
    new_page_at_with(template, parent, settings, order, calendar)
}

fn new_page_at_with(template: &Template, parent: &Path, settings: &Settings, order: u32, calendar: Option<&CalendarOptions>) -> Result<PathBuf> {
    match &template.source {
        Source::BuiltIn(b) => {
            let page = ops::create_untitled_page(parent, None, Some(order), settings)?;
            let filled = (|| -> Result<()> {
                let options = calendar.copied().unwrap_or_else(CalendarOptions::now);
                if let Some(body) = calendar_body(b.id, &options) {
                    fill(&page, &body)?;
                    calendar::arrange(&page, b.id, &options)?;
                } else if !b.body.is_empty() {
                    fill(&page, b.body)?;
                }
                if let Some(picture) = b.background {
                    crate::page::set_background(&page, Some(picture))?;
                }
                if b.paper.is_some() || b.colour.is_some() {
                    set_appearance(&page, b.paper, b.colour)?;
                }
                Ok(())
            })();
            if let Err(e) = filled {
                let _ = fs::remove_dir_all(&page);
                return Err(e);
            }
            Ok(page)
        }
        Source::Saved(dir) => {
            // save_copy renews ids and drops history without looking up sibling orders.
            let parent = parent.canonicalize().map_err(|e| StoreError::io("open", parent, e))?;
            crate::protect::refuse_if_locked(&parent)?;
            if !read_node(&parent).is_some_and(|n| n.kind.may_contain().contains(&NodeKind::Page)) {
                return Err(StoreError::invalid("the destination cannot hold a page"));
            }
            if page_file(dir).is_none() || crate::protect::is_protected(dir) {
                return Err(StoreError::invalid("a saved template must be a page"));
            }
            let page = ops::save_copy(dir, &parent)?;
            let fresh = (|| -> Result<()> {
                ops::set_title(&page, "")?;
                restamp(&page, order)
            })();
            if let Err(e) = fresh {
                let _ = fs::remove_dir_all(&page);
                return Err(e);
            }
            Ok(page)
        }
    }
}

/// Takes away a page folder's hidden `.notecraft` folder (its versions).
fn drop_history(page: &Path) {
    let hidden = page.join(".notecraft");
    if hidden.is_dir() {
        let _ = ops::remove_tree(&hidden);
    }
}

/// Puts the template's words after the date a new page starts with.
fn fill(page: &Path, body: &str) -> Result<()> {
    let (format, file) = page_file(page).ok_or_else(|| StoreError::NotFound(format!("{} is not a page", page.display())))?;
    let text = fs::read_to_string(&file).map_err(|e| StoreError::io("read", &file, e))?;
    let out = match format {
        PageFormat::Html => {
            let words = render::blocks_to_html(&markdown::parse(body));
            let inner = html::inner(&text);
            html::replace_inner(&text, &format!("{}\n{}", inner.trim_end(), words.trim_end()))
        }
        PageFormat::Cmgfm => format!("{}\n\n{}", text.trim_end(), body.trim_end()) + "\n",
    };
    write_atomic(&file, &out)
}

/// A page copied from a saved template was started now, not when the template was.
fn restamp(page: &Path, order: u32) -> Result<()> {
    let (format, file) = page_file(page).ok_or_else(|| StoreError::NotFound(format!("{} is not a page", page.display())))?;
    let text = fs::read_to_string(&file).map_err(|e| StoreError::io("read", &file, e))?;
    let now = iso_now();
    let out = match format {
        PageFormat::Html => {
            let text = html::set_meta(&text, "notecraft:order", &order.to_string());
            html::set_meta(&html::set_meta(&text, "notecraft:created", &now), "notecraft:updated", &now)
        }
        PageFormat::Cmgfm => {
            let (front, body) = frontmatter::split_front(&text);
            let front = frontmatter::set_value(&front, "order", &order.to_string());
            let front = frontmatter::set_value(&frontmatter::set_value(&front, "created", &now), "updated", &now);
            format!("{front}{body}")
        }
    };
    write_atomic(&file, &out)
}

/// Copies a page's folder without the subpages in it and without its hidden `.notecraft`
/// folder (its versions): its own files, its assets and any other folder that is not a page.
fn copy_page_only(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        // The page's own history (`.notecraft/versions`) is not part of what it looks like.
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            if read_node(&entry.path()).is_none() {
                copy_dir(&entry.path(), &target)?;
            }
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

/// One line per template, as the engine's `page.templates` reports them: id, category, name,
/// separated by tabs.
pub fn describe(templates: &[Template]) -> String {
    templates.iter().map(|t| format!("{}\t{}\t{}", t.id, t.category.id(), kv::quote(&t.name))).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::testing::TempDir;

    #[test]
    fn a_page_from_either_kind_of_template_is_last_when_the_numbers_have_gaps() {
        let t = TempDir::new("template-order");
        let (root, sec, settings) = section(&t, PageFormat::Html);
        let page = ops::create_node_at(&sec, "Page", NodeKind::Page, None, &settings, Some(710)).unwrap();
        save(&root, &page, "Saved").unwrap();
        for (id, order) in [("builtin:grid", 720), ("saved:saved", 730)] {
            let template = find(&root, id).unwrap();
            let new = new_page(&template, &sec, &settings).unwrap();
            assert_eq!(read_node(&new).unwrap().order, order);
            let last = tree::child_dirs(&sec).pop().unwrap();
            assert_eq!(last.canonicalize().unwrap(), new.canonicalize().unwrap());
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn picking_and_creating_only_read_the_selected_template() {
        let t = TempDir::new("templates-reads");
        let (root, sec, settings) = section(&t, PageFormat::Cmgfm);
        let sibling = ops::create_node(&sec, "Existing", NodeKind::Page, None, &settings).unwrap();
        let other = save(&root, &sibling, "Other").unwrap();
        save(&root, &sibling, "Wanted").unwrap();
        let accessed = |path: &Path| fs::metadata(path).unwrap().accessed().unwrap();
        // A new page goes after the ones in its section, so their heads are read, but no other template.
        let files = [other.join("index.md")];
        for path in &files {
            let times = fs::FileTimes::new().set_accessed(std::time::UNIX_EPOCH);
            fs::File::open(path).unwrap().set_times(times).unwrap();
        }
        for id in ["builtin:grid", "saved:wanted"] {
            let template = find(&root, id).unwrap();
            new_page(&template, &sec, &settings).unwrap();
            for path in &files {
                assert_eq!(accessed(path), std::time::UNIX_EPOCH, "{id} read {path:?}");
            }
        }
        assert_eq!(list(&root).len(), BUILT_IN.len() + 2);
    }

    pub(crate) fn section(t: &TempDir, format: PageFormat) -> (PathBuf, PathBuf, Settings) {
        let root = t.path().join("notebooks");
        fs::create_dir_all(&root).expect("root");
        let settings = Settings::at(t.path().join("settings.toml"));
        let nb = ops::create_notebook(&root, "Notes", Some(format), &settings).expect("notebook");
        let sec = ops::create_node(&nb, "School", NodeKind::Section, None, &settings).expect("section");
        (root, sec, settings)
    }

    #[test]
    fn every_built_in_template_makes_a_page_in_either_format() {
        for format in PageFormat::ALL {
            let t = TempDir::new("templates-built-in");
            let (root, sec, settings) = section(&t, format);
            for template in list(&root) {
                let page = new_page(&template, &sec, &settings).expect("new page");
                assert_eq!(read_node(&page).expect("a page").kind, NodeKind::Page);
                assert!(!crate::page::load_page(&page).expect("load").has_title, "{}: a new page has no title yet", template.name);
                let Source::BuiltIn(b) = template.source else { continue };
                let (paper, colour) = crate::page::appearance(&page).expect("appearance");
                assert_eq!(paper.as_deref(), b.paper, "{}", b.name);
                assert_eq!(colour.as_deref(), b.colour, "{}: the page colour the template gives", b.name);
                assert_eq!(crate::page::background(&page).expect("background").as_deref(), b.background, "{}: the picture it gives", b.name);
                let text = crate::page::load_page(&page).expect("load").body;
                if let Some(first) = b.body.lines().find(|l| l.starts_with("## ")) {
                    assert!(text.contains(first.trim_start_matches("## ")), "{} in {format:?}: {text}", b.name);
                }
            }
            assert_eq!(tree::child_dirs(&sec).len(), BUILT_IN.len(), "one page each, nothing overwritten");
        }
    }

    #[test]
    fn planners_and_calendars_are_separate_categories() {
        let names = |category| BUILT_IN.iter().filter(|b| b.category == category).map(|b| b.name).collect::<Vec<_>>();
        assert_eq!(names(Category::Planners), ["To Do List", "Weekly Planner"]);
        assert_eq!(
            names(Category::Calendars),
            ["Monthly Calendar", "Monthly with Notes", "Yearly Calendar", "Yearly Grid", "Quarters", "Fiscal Year"]
        );
    }

    #[test]
    fn a_saved_template_keeps_the_page_and_gives_new_pages_their_own_ids() {
        let t = TempDir::new("templates-saved");
        let (root, sec, settings) = section(&t, PageFormat::Cmgfm);
        let page = ops::create_node(&sec, "Lab report", NodeKind::Page, None, &settings).expect("page");
        crate::page::save_body(&page, "# Lab report\n\n## Method\n\n## Results\n").expect("save");
        set_appearance(&page, Some("grid-small"), Some("yellow")).expect("paper");
        let a5 = notecraft_model::paper::Paper { landscape: true, ..notecraft_model::paper::Paper::new(notecraft_model::paper::Size::A5) };
        crate::page::set_paper_size(&page, Some(a5)).expect("paper size");
        fs::write(page.join("assets").join("diagram.txt"), "a file").expect("asset");
        fs::create_dir_all(page.join(".notecraft").join("versions")).expect("history");
        let sub = ops::create_node(&page, "Subpage", NodeKind::Page, None, &settings).expect("subpage");
        assert!(sub.is_dir());

        let kept = save(&root, &page, "Lab Report").expect("save as template");
        assert!(kept.starts_with(folder(&root)));
        assert!(!kept.join("subpage").exists(), "subpages are not part of a template");
        assert!(!kept.join(".notecraft").exists(), "nor is the page's history");
        let template = find(&root, "saved:lab-report").expect("listed");
        assert_eq!((template.name.as_str(), template.category), ("Lab Report", Category::Mine));
        // The notebooks folder's tree does not show the templates.
        assert!(tree::child_dirs(&root).iter().all(|d| read_node(d).is_none_or(|n| n.kind == NodeKind::Notebook)));

        let one = new_page(&template, &sec, &settings).expect("from template");
        let two = new_page(&template, &sec, &settings).expect("again");
        let (a, b) = (read_node(&one).expect("one"), read_node(&two).expect("two"));
        assert_ne!(a.id, b.id, "each page has its own id");
        assert_ne!(a.id, read_node(&kept).expect("template").id);
        assert!(!crate::page::load_page(&one).expect("load").has_title, "the page is untitled, as Add Page makes it");
        assert!(crate::page::load_page(&one).expect("load").body.contains("## Results"));
        assert_eq!(crate::page::appearance(&one).expect("look"), (Some("grid-small".into()), Some("yellow".into())));
        assert_eq!(crate::page::paper_size(&one).expect("paper size"), Some(a5), "the sheet comes too (issue #269)");
        assert!(one.join("assets").join("diagram.txt").is_file(), "the template's files come too");
        assert!(read_node(&one).expect("one").order > read_node(&page).expect("page").order, "last in the section");

        remove(&root, "saved:lab-report").expect("remove");
        assert!(find(&root, "saved:lab-report").is_none());
        assert!(remove(&root, "builtin:grid").is_err(), "built-in templates stay");
    }

    #[test]
    fn bad_requests_are_refused() {
        let t = TempDir::new("templates-bad");
        let (root, sec, _) = section(&t, PageFormat::Html);
        assert!(save(&root, &sec, "Section").is_err(), "a section is not a page");
        assert!(save(&root, &sec, "  ").is_err(), "a template needs a name");
        assert!(find(&root, "saved:nothing").is_none());
        assert!(describe(&list(&root)).lines().count() == BUILT_IN.len());
    }
}
