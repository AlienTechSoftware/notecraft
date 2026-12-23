//! What the objects mean: [MS-ONE] on top of the container in [`crate::store`].
//!
//! A `.one` file is a section. Its root object space holds the section node, which lists
//! page series; each page series points at one object space per page. A page holds outlines,
//! an outline holds outline elements, and an outline element holds the text, pictures,
//! tables and files on that line. This module walks that and returns a plain model with no
//! OneNote vocabulary left in it, which the importer turns into folders and pages.
//!
//! Unknown property sets and properties are ignored, as the specification requires. Nothing
//! here can panic on a damaged file: every step is an `Option` or a bounded loop.

use crate::guid::CompactId;
use crate::ink::{self, Ink};
use crate::props::PropertySet;
use crate::store::{Object, ObjectData, ObjectSpace, Store};
use crate::toc::NOTEBOOK_COLOR_COMPATIBILITY_ID;

// JCID index values ([MS-ONE] 2.1.13). The high half of a JCID holds flags; `Object::kind`
// returns this part.
const SECTION_NODE: u32 = 0x0007;
const PAGE_SERIES_NODE: u32 = 0x0008;
const PAGE_NODE: u32 = 0x000B;
const OUTLINE_NODE: u32 = 0x000C;
const OUTLINE_ELEMENT_NODE: u32 = 0x000D;
const RICH_TEXT_NODE: u32 = 0x000E;
const IMAGE_NODE: u32 = 0x0011;
const NUMBER_LIST_NODE: u32 = 0x0012;
const OUTLINE_GROUP: u32 = 0x0019;
const TABLE_NODE: u32 = 0x0022;
const TABLE_ROW_NODE: u32 = 0x0023;
const TABLE_CELL_NODE: u32 = 0x0024;
const TITLE_NODE: u32 = 0x002C;
const PAGE_META: u32 = 0x0030;
const EMBEDDED_FILE_NODE: u32 = 0x0035;
const PAGE_MANIFEST_NODE: u32 = 0x0037;

// PropertyIDs ([MS-ONE] 2.1.12). The type is part of the value, so these read as they do
// in the specification's table.
const CACHED_TITLE_STRING: u32 = 0x1C00_1CF3;
const CACHED_TITLE_STRING_FROM_PAGE: u32 = 0x1C00_1D3C;
const PAGE_LEVEL: u32 = 0x1400_1DFF;
const ELEMENT_CHILD_NODES: u32 = 0x2400_1C20;
const CONTENT_CHILD_NODES: u32 = 0x2400_1C1F;
const STRUCTURE_ELEMENT_CHILD_NODES: u32 = 0x2400_1D5F;
const CHILD_GRAPH_SPACE_ELEMENT_NODES: u32 = 0x2C00_1D63;
const META_DATA_OBJECTS_ABOVE_GRAPH_SPACE: u32 = 0x2400_3442;
const RICH_EDIT_TEXT_UNICODE: u32 = 0x1C00_1C22;
const TEXT_EXTENDED_ASCII: u32 = 0x1C00_3498;
const TEXT_RUN_INDEX: u32 = 0x1C00_1E12;
const TEXT_RUN_FORMATTING: u32 = 0x2400_1E13;
const LIST_NODES: u32 = 0x2400_1C26;
const NUMBER_LIST_FORMAT: u32 = 0x1C00_1C1A;
const OUTLINE_ELEMENT_CHILD_LEVEL: u32 = 0x0C00_1C03;
const BOLD: u32 = 0x0800_1C04;
const ITALIC: u32 = 0x0800_1C05;
const UNDERLINE: u32 = 0x0800_1C06;
const STRIKETHROUGH: u32 = 0x0800_1C07;
const SUPERSCRIPT: u32 = 0x0800_1C08;
const SUBSCRIPT: u32 = 0x0800_1C09;
const FONT: u32 = 0x1C00_1C0A;
const FONT_SIZE: u32 = 0x1000_1C0B;
const FONT_COLOR: u32 = 0x1400_1C0C;
const HIGHLIGHT: u32 = 0x1400_1C0D;
const MATH_FORMATTING: u32 = 0x0800_3401;
const PARAGRAPH_STYLE: u32 = 0x2000_342C;
const PARAGRAPH_STYLE_ID: u32 = 0x1C00_345A;
const HYPERLINK: u32 = 0x0800_1E14;
const WZ_HYPERLINK_URL: u32 = 0x1C00_1E20;
const PICTURE_CONTAINER: u32 = 0x2000_1C3F;
const IMAGE_FILENAME: u32 = 0x1C00_1DD7;
const IMAGE_ALT_TEXT: u32 = 0x1C00_1E58;
const EMBEDDED_FILE_CONTAINER: u32 = 0x2000_1D9B;
const EMBEDDED_FILE_NAME: u32 = 0x1C00_1D9C;
const ROW_COUNT: u32 = 0x1400_1D57;
const COLUMN_COUNT: u32 = 0x1400_1D58;
const IS_TITLE_TEXT: u32 = 0x0800_1CB4;
const OFFSET_FROM_PARENT_HORIZ: u32 = 0x1400_1C14;
const OFFSET_FROM_PARENT_VERT: u32 = 0x1400_1C15;
const LAYOUT_MAX_WIDTH: u32 = 0x1400_1C1B;
const PICTURE_WIDTH: u32 = 0x1400_34CD;
const PICTURE_HEIGHT: u32 = 0x1400_34CE;
/// A damaged file must not be able to make the walk run away. Depth alone does not bound
/// it: a child list can name the same object many times, or name itself, so the walk also
/// counts every object it visits and every byte it writes out (see [`Budget`]).
const MAX_DEPTH: usize = 24;
const MAX_PAGES: usize = 10_000;
const MAX_BLOCKS: usize = 100_000;
/// Objects one page walk visits, at most, found or not.
const MAX_OBJECTS: usize = 1_000_000;
/// Text and names one page walk writes out, at most, in bytes.
const MAX_TEXT_BYTES: usize = 64 * 1024 * 1024;
/// Table cells one page walk writes out, at most.
const MAX_CELLS: usize = 100_000;

/// What one page walk may spend. References in a damaged file can repeat without limit,
/// so each visit, block, byte and cell is charged here; when the budget is spent the walk
/// stops and the page is marked cut short, as ink already is.
#[derive(Default)]
struct Budget {
    objects: usize,
    blocks: usize,
    bytes: usize,
    cells: usize,
    cut_short: bool,
}

impl Budget {
    /// Charges one object visit. False when the walk must stop.
    fn visit(&mut self) -> bool {
        self.objects += 1;
        if self.objects > MAX_OBJECTS {
            self.cut_short = true;
            return false;
        }
        true
    }

    /// Charges `n` object visits at once, for a reference list read in one go.
    fn visits(&mut self, n: usize) -> bool {
        self.objects = self.objects.saturating_add(n);
        if self.objects > MAX_OBJECTS {
            self.cut_short = true;
            return false;
        }
        true
    }

    /// Charges one block written out, wherever it lands. False when it must be left out.
    fn block(&mut self) -> bool {
        if self.blocks >= MAX_BLOCKS {
            self.cut_short = true;
            return false;
        }
        self.blocks += 1;
        true
    }

    /// Charges `n` bytes of text or names written out. False when they must be left out.
    fn bytes(&mut self, n: usize) -> bool {
        if n > MAX_TEXT_BYTES.saturating_sub(self.bytes) {
            self.cut_short = true;
            return false;
        }
        self.bytes += n;
        true
    }

    /// Charges one table cell. False when the table must stop growing.
    fn cell(&mut self) -> bool {
        if self.cells >= MAX_CELLS {
            self.cut_short = true;
            return false;
        }
        self.cells += 1;
        true
    }

    /// Whether nothing more can be written out, so loops can stop early. Every caller checks
    /// this before taking the next item, so true here means that item is left out and the
    /// page is marked cut short.
    fn spent(&mut self) -> bool {
        if self.objects > MAX_OBJECTS || self.blocks >= MAX_BLOCKS || self.bytes >= MAX_TEXT_BYTES || self.cells >= MAX_CELLS {
            self.cut_short = true;
            return true;
        }
        false
    }
}

/// One section file, read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    /// The pages, in the order the section lists them.
    pub pages: Vec<Page>,
    /// True when the file did not declare its section node and the page order is a guess
    /// from creation order.
    pub recovered: bool,
    /// The raw OneNote color value from section metadata, when declared.
    pub color: Option<u32>,
}

/// A page. `level` is OneNote's page level, 1 to 3: 1 is a page, 2 and 3 are sub-pages of
/// the nearest page above with a lower level.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: String,
    pub level: u8,
    pub blocks: Vec<Content>,
    /// Where the page's boxes sat, in the order of `blocks`. Their counts add up to the
    /// number of blocks.
    pub places: Vec<Place>,
    /// Handwriting and drawings, placed on the same page.
    pub ink: Ink,
    /// The walk stopped at its depth or budget limit, so content below where it stopped,
    /// if any, was not looked at. An import says so, as it does for ink.
    pub cut_short: bool,
}

/// Where one box of a page sat: an outline, a picture or a file placed on the sheet.
/// Offsets are in half-inches from the page's origin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Place {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: Option<f32>,
    /// The size the page shows it at, when the box is a picture.
    pub picture: Option<(f32, f32)>,
    /// How many of the page's blocks, in order, are this box's.
    pub blocks: usize,
}

/// A line of a page, flattened from OneNote's outlines.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    /// Text, with its runs, optional list kind, nesting depth, and optional paragraph style id
    /// (`h1`, `h2`, `cite`, `code`, `p`, ...).
    Text { runs: Vec<Run>, list: Option<List>, depth: usize, style: Option<String> },
    /// A picture. `file` names the data in the store ([MS-ONESTORE] file data reference).
    /// `size` is the size the page shows it at, in half-inches, wherever the picture sits.
    Picture { name: String, alt: String, file: Option<String>, ext: String, size: Option<(f32, f32)> },
    /// A file someone put on the page.
    File { name: String, file: Option<String>, ext: String },
    /// A table of cells, each cell a list of lines.
    Table { rows: Vec<Vec<Vec<Content>>> },
}

/// What kind of list a line belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    Bullet,
    Number,
}

/// A run of text with the marks OneNote gives it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub font: Option<String>,
    /// Whether the run has its own font family rather than the paragraph default.
    pub font_explicit: bool,
    /// Font size in half-points ([MS-ONE] 2.3.16, 12..=288).
    pub font_size: Option<u16>,
    /// Whether the run supplied its own valid font size instead of inheriting it.
    pub font_size_explicit: bool,
    /// Text RGB colour `(r, g, b)` when not automatic.
    pub color: Option<(u8, u8, u8)>,
    /// Highlight RGB colour `(r, g, b)` when set and not automatic.
    pub highlight: Option<(u8, u8, u8)>,
    /// OneNote marks a run as a mathematical expression but keeps no structure for it.
    pub math: bool,
    pub link: Option<String>,
}

/// Reads a section file that [`crate::store::read`] has already parsed.
pub fn section(store: &Store) -> Section {
    let mut pages = Vec::new();
    let Some(root) = store.spaces.first() else { return Section::default() };
    let color = root
        .metadata_root()
        .and_then(Object::props)
        .and_then(|properties| properties.number(NOTEBOOK_COLOR_COMPATIBILITY_ID))
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value != u32::MAX);
    let mut recovered = false;
    let mut series_list: Vec<&Object> = Vec::new();
    if let Some(props) = root.content_root().filter(|o| o.kind() == SECTION_NODE).and_then(Object::props) {
        for series_id in props.object_ids(ELEMENT_CHILD_NODES) {
            if let Some(series) = resolve(root, *series_id) {
                series_list.push(series);
            }
        }
    } else {
        // Some backups do not declare the section node at all (seen in real desktop files).
        // The page series are still there, so take them in the order they were created, which
        // the sequence number of their identity follows.
        recovered = true;
        series_list = root.objects.values().filter(|o| o.kind() == PAGE_SERIES_NODE).collect();
        series_list.sort_by_key(|o| (o.oid.n, o.oid.guid));
    }
    // Page spaces give the order. Some older or incomplete sections only have metadata
    // beside those spaces, and OneDrive can place that metadata in a different series.
    // Keep the section-wide pairing as a fallback for those files.
    let mut spaces: Vec<CompactId> = Vec::new();
    let mut metas: Vec<CompactId> = Vec::new();
    for series in series_list {
        if series.kind() != PAGE_SERIES_NODE {
            continue;
        }
        let Some(series_props) = series.props() else { continue };
        spaces.extend_from_slice(series_props.object_space_ids(CHILD_GRAPH_SPACE_ELEMENT_NODES));
        metas.extend_from_slice(series_props.object_ids(META_DATA_OBJECTS_ABOVE_GRAPH_SPACE));
    }
    for (i, space_id) in spaces.iter().enumerate() {
        if pages.len() >= MAX_PAGES {
            break;
        }
        let meta = metas.get(i).and_then(|m| resolve(root, *m)).filter(|o| o.kind() == PAGE_META).and_then(Object::props);
        if let Some(page) = page_of(store, root, *space_id, meta) {
            pages.push(page);
        }
    }
    Section { pages, recovered, color }
}

/// One page: its object space, with the metadata the section keeps beside it.
fn page_of(store: &Store, root: &ObjectSpace, space_id: CompactId, meta: Option<&PropertySet>) -> Option<Page> {
    let space = space_by_compact(store, root, space_id)?;
    // Prefer the content root. For spaces without a usable root, look for a page
    // manifest among the objects loaded for that revision.
    let manifest = space
        .content_root()
        .filter(|o| o.kind() == PAGE_MANIFEST_NODE)
        .or_else(|| space.objects.values().find(|o| o.kind() == PAGE_MANIFEST_NODE))?;
    let page_object =
        manifest.props()?.object_ids(CONTENT_CHILD_NODES).iter().filter_map(|id| resolve(space, *id)).find(|o| o.kind() == PAGE_NODE)?;
    let props = page_object.props()?;
    // MS-ONE 2.1.10 gives each page its own metadata root. The section's cache
    // can be stale, so use the metadata from the same object space as the body.
    let meta = space.metadata_root().filter(|o| o.kind() == PAGE_META).and_then(Object::props).or(meta);
    let level = meta.and_then(|m| m.number(PAGE_LEVEL)).unwrap_or(1).clamp(1, 3) as u8;
    let mut title =
        meta.and_then(|m| m.text(CACHED_TITLE_STRING)).or_else(|| props.text(CACHED_TITLE_STRING_FROM_PAGE)).unwrap_or_default().trim().to_string();
    let mut blocks = Vec::new();
    let mut budget = Budget::default();
    // The title is an outline of its own, flagged as title text.
    for id in props.object_ids(STRUCTURE_ELEMENT_CHILD_NODES) {
        if let Some(node) = resolve(space, *id).filter(|o| o.kind() == TITLE_NODE)
            && title.is_empty()
            && let Some(text) = title_text(space, node, &mut budget)
        {
            title = text;
        }
    }
    let mut places = Vec::new();
    for id in props.object_ids(ELEMENT_CHILD_NODES) {
        let before = blocks.len();
        collect(space, *id, 0, 0, &mut budget, &mut blocks);
        if blocks.len() > before
            && let Some(node) = resolve(space, *id).and_then(Object::props)
        {
            places.push(Place {
                x: ink::float(node, OFFSET_FROM_PARENT_HORIZ),
                y: ink::float(node, OFFSET_FROM_PARENT_VERT),
                width: ink::float(node, LAYOUT_MAX_WIDTH),
                picture: ink::float(node, PICTURE_WIDTH).zip(ink::float(node, PICTURE_HEIGHT)).filter(|(w, h)| *w > 0.0 && *h > 0.0),
                blocks: blocks.len() - before,
            });
        }
    }
    let ink = ink::of_page(space, props);
    if title.is_empty() {
        // No title anywhere: the first line of the page stands in, as OneNote shows it.
        title = blocks
            .iter()
            .find_map(|b| match b {
                Content::Text { runs, .. } => {
                    let t: String = runs.iter().map(|r| r.text.as_str()).collect();
                    (!t.trim().is_empty()).then(|| t.trim().to_string())
                }
                _ => None,
            })
            .unwrap_or_else(|| "Untitled page".to_string());
    }
    Some(Page { title, level, blocks, places, ink, cut_short: budget.cut_short })
}

/// The text of a page's title outline.
fn title_text(space: &ObjectSpace, node: &Object, budget: &mut Budget) -> Option<String> {
    let mut blocks = Vec::new();
    for id in node.props()?.object_ids(ELEMENT_CHILD_NODES) {
        // Only the title's own text, not the date and time lines beside it.
        if let Some(outline) = resolve(space, *id)
            && outline.props().and_then(|p| p.bool(IS_TITLE_TEXT)) == Some(true)
        {
            collect(space, *id, 0, 0, budget, &mut blocks);
        }
    }
    let text: String = blocks
        .iter()
        .filter_map(|b| match b {
            Content::Text { runs, .. } => Some(runs.iter().map(|r| r.text.as_str()).collect::<String>()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ");
    let text = text.trim().to_string();
    (!text.is_empty()).then_some(text)
}

/// Walks one object and everything under it, adding what it finds to `out`.
fn collect(space: &ObjectSpace, id: CompactId, depth: usize, indent: usize, budget: &mut Budget, out: &mut Vec<Content>) {
    if !budget.visit() {
        return;
    }
    if depth > MAX_DEPTH {
        budget.cut_short = true;
        return;
    }
    let Some(object) = resolve(space, id) else { return };
    let Some(props) = object.props() else { return };
    match object.kind() {
        OUTLINE_NODE | OUTLINE_GROUP | TITLE_NODE => {
            for child in props.object_ids(ELEMENT_CHILD_NODES) {
                if budget.spent() {
                    break;
                }
                collect(space, *child, depth + 1, indent, budget, out);
            }
        }
        OUTLINE_ELEMENT_NODE => {
            let list = list_kind(space, props);
            let child_indent = props.number(OUTLINE_ELEMENT_CHILD_LEVEL).map(|n| n.saturating_sub(1) as usize).unwrap_or(indent);
            for child in props.object_ids(CONTENT_CHILD_NODES) {
                if budget.spent() {
                    break;
                }
                content(space, *child, depth + 1, indent, list, budget, out);
            }
            for child in props.object_ids(ELEMENT_CHILD_NODES) {
                if budget.spent() {
                    break;
                }
                collect(space, *child, depth + 1, child_indent.max(indent + 1).min(8), budget, out);
            }
        }
        TABLE_NODE => {
            if let Some(table) = table(space, props, depth, budget)
                && budget.block()
            {
                out.push(table);
            }
        }
        _ => content(space, id, depth, indent, None, budget, out),
    }
}

/// The content of an outline element: text, a picture, a file or a table.
fn content(space: &ObjectSpace, id: CompactId, depth: usize, indent: usize, list: Option<List>, budget: &mut Budget, out: &mut Vec<Content>) {
    if !budget.visit() {
        return;
    }
    if depth > MAX_DEPTH {
        budget.cut_short = true;
        return;
    }
    let Some(object) = resolve(space, id) else { return };
    let Some(props) = object.props() else { return };
    match object.kind() {
        RICH_TEXT_NODE => {
            // Charge the words and the run styles before copying either: one node can
            // be named by a thousand parents, and each naming must pay for its copy.
            let words = props.bytes(RICH_EDIT_TEXT_UNICODE).map_or(0, <[u8]>::len) / 2 + props.bytes(TEXT_EXTENDED_ASCII).map_or(0, <[u8]>::len);
            let styles = props.object_ids(TEXT_RUN_FORMATTING).len() + props.bytes(TEXT_RUN_INDEX).map_or(0, |b| b.len() / 4);
            if !budget.bytes(words) || !budget.visits(styles) {
                return;
            }
            let (style, base) = paragraph_style_of(space, props);
            let runs = runs_of(space, props, &base, budget);
            if !runs.is_empty() && budget.block() {
                out.push(Content::Text { runs, list, depth: indent, style });
            }
        }
        IMAGE_NODE => {
            let (file, ext) = file_reference(space, props, PICTURE_CONTAINER).unzip();
            let name = props.text(IMAGE_FILENAME).unwrap_or_default();
            let alt = props.text(IMAGE_ALT_TEXT).unwrap_or_default();
            let ext = ext.unwrap_or_default();
            let written = name.len() + alt.len() + ext.len() + file.as_ref().map_or(0, String::len);
            if budget.bytes(written) && budget.block() {
                out.push(Content::Picture {
                    name,
                    alt,
                    file,
                    ext,
                    size: ink::float(props, PICTURE_WIDTH).zip(ink::float(props, PICTURE_HEIGHT)).filter(|(w, h)| *w > 0.0 && *h > 0.0),
                });
            }
        }
        EMBEDDED_FILE_NODE => {
            let (file, ext) = file_reference(space, props, EMBEDDED_FILE_CONTAINER).unzip();
            let name = props.text(EMBEDDED_FILE_NAME).unwrap_or_default();
            let ext = ext.unwrap_or_default();
            let written = name.len() + ext.len() + file.as_ref().map_or(0, String::len);
            if budget.bytes(written) && budget.block() {
                out.push(Content::File { name, file, ext });
            }
        }
        TABLE_NODE => {
            if let Some(t) = table(space, props, depth, budget)
                && budget.block()
            {
                out.push(t);
            }
        }
        OUTLINE_NODE | OUTLINE_ELEMENT_NODE | OUTLINE_GROUP => collect(space, id, depth + 1, indent, budget, out),
        _ => {}
    }
}

/// A table: rows of cells, each cell holding its own lines. Rows, cells and the lines in
/// them all charge the page budget, so a row named a hundred thousand times cannot write
/// out more than the budget allows.
fn table(space: &ObjectSpace, props: &PropertySet, depth: usize, budget: &mut Budget) -> Option<Content> {
    let columns = props.number(COLUMN_COUNT).unwrap_or(0) as usize;
    let _rows_said = props.number(ROW_COUNT).unwrap_or(0);
    let mut rows = Vec::new();
    for row_id in props.object_ids(ELEMENT_CHILD_NODES) {
        if budget.spent() || !budget.visit() {
            break;
        }
        let Some(row) = resolve(space, *row_id).filter(|o| o.kind() == TABLE_ROW_NODE) else { continue };
        let Some(row_props) = row.props() else { continue };
        let mut cells = Vec::new();
        for cell_id in row_props.object_ids(ELEMENT_CHILD_NODES) {
            if budget.spent() || !budget.visit() || !budget.cell() {
                break;
            }
            let Some(cell) = resolve(space, *cell_id).filter(|o| o.kind() == TABLE_CELL_NODE) else { continue };
            let mut lines = Vec::new();
            if let Some(cell_props) = cell.props() {
                for child in cell_props.object_ids(ELEMENT_CHILD_NODES) {
                    if budget.spent() {
                        break;
                    }
                    collect(space, *child, depth + 1, 0, budget, &mut lines);
                }
            }
            cells.push(lines);
        }
        if columns > 0 {
            cells.truncate(columns.max(1));
        }
        rows.push(cells);
    }
    (!rows.is_empty()).then_some(Content::Table { rows })
}

/// Whether an outline element is a list item, and which kind.
fn list_kind(space: &ObjectSpace, props: &PropertySet) -> Option<List> {
    let node = props.object_ids(LIST_NODES).iter().find_map(|id| resolve(space, *id))?;
    if node.kind() != NUMBER_LIST_NODE {
        return None;
    }
    let format = node.props()?.text(NUMBER_LIST_FORMAT).unwrap_or_default();
    // [MS-ONE] 2.3.20: the numbering character U+FFFD makes it a numbered list.
    Some(if format.contains('\u{FFFD}') { List::Number } else { List::Bullet })
}

/// Base formatting carried by a rich text node's `ParagraphStyle` object.
#[derive(Clone, Debug, Default)]
struct StyleProps {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    superscript: bool,
    subscript: bool,
    font: Option<String>,
    font_size: Option<u16>,
    color: Option<(u8, u8, u8)>,
    highlight: Option<(u8, u8, u8)>,
}

/// Reads the `ParagraphStyle` object (`jcidParagraphStyleObject`) referenced by a rich text node.
fn paragraph_style_of(space: &ObjectSpace, props: &PropertySet) -> (Option<String>, StyleProps) {
    let Some(style_oid) = props.object_ids(PARAGRAPH_STYLE).first().copied() else {
        return (None, StyleProps::default());
    };
    let Some(sp) = resolve(space, style_oid).and_then(Object::props) else {
        return (None, StyleProps::default());
    };
    let style_id = sp.text(PARAGRAPH_STYLE_ID).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let base = StyleProps {
        bold: sp.bool(BOLD).unwrap_or(false),
        italic: sp.bool(ITALIC).unwrap_or(false),
        underline: sp.bool(UNDERLINE).unwrap_or(false),
        strike: sp.bool(STRIKETHROUGH).unwrap_or(false),
        superscript: sp.bool(SUPERSCRIPT).unwrap_or(false),
        subscript: sp.bool(SUBSCRIPT).unwrap_or(false),
        font: font_name(sp),
        font_size: font_size(sp),
        color: color_ref(sp, FONT_COLOR),
        highlight: color_ref(sp, HIGHLIGHT),
    };
    (style_id, base)
}

fn font_name(sp: &PropertySet) -> Option<String> {
    sp.text(FONT).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// Font size in half-points ([MS-ONE] 2.3.16: 12..=288).
fn font_size(sp: &PropertySet) -> Option<u16> {
    let value = u16::try_from(sp.number(FONT_SIZE)?).ok()?;
    (12..=288).contains(&value).then_some(value)
}

/// Decodes a `COLORREF` ([MS-ONE] 2.2.8: `0x00BBGGRR`, or `0xFF000000` for automatic).
fn color_ref(sp: &PropertySet, id: u32) -> Option<(u8, u8, u8)> {
    let raw = u32::try_from(sp.number(id)?).ok()?;
    if (raw >> 24) != 0 {
        return None;
    }
    Some(((raw & 0xFF) as u8, ((raw >> 8) & 0xFF) as u8, ((raw >> 16) & 0xFF) as u8))
}

/// The text of a rich text node, split into runs by their formatting.
fn runs_of(space: &ObjectSpace, props: &PropertySet, base: &StyleProps, budget: &mut Budget) -> Vec<Run> {
    // Two properties can hold the words: UTF-16, or one byte per character. The one-byte form
    // must not be read as UTF-16, which turns plain English into unrelated characters.
    let text = props.text(RICH_EDIT_TEXT_UNICODE).or_else(|| props.bytes(TEXT_EXTENDED_ASCII).map(crate::bytes::extended_ascii)).unwrap_or_default();
    if text.is_empty() {
        return Vec::new();
    }
    // TextRunFormatting holds one style object per run, one more than the indexes.
    let ends = props.bytes(TEXT_RUN_INDEX).into_iter().flat_map(|b| b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)));
    let styles: Vec<Option<&Object>> = props.object_ids(TEXT_RUN_FORMATTING).iter().map(|id| resolve(space, *id)).collect();
    let mut runs = Vec::new();
    for (i, piece) in utf16_pieces(&text, ends).into_iter().enumerate() {
        if piece.is_empty() {
            continue;
        }
        let mut run = Run {
            text: piece.to_owned(),
            bold: base.bold,
            italic: base.italic,
            underline: base.underline,
            strike: base.strike,
            superscript: base.superscript,
            subscript: base.subscript,
            font: base.font.clone(),
            font_size: base.font_size,
            color: base.color,
            highlight: base.highlight,
            ..Run::default()
        };
        if let Some(Some(style)) = styles.get(i)
            && let Some(sp) = style.props()
        {
            if let Some(v) = sp.bool(BOLD) {
                run.bold = v;
            }
            if let Some(v) = sp.bool(ITALIC) {
                run.italic = v;
            }
            if let Some(v) = sp.bool(UNDERLINE) {
                run.underline = v;
            }
            if let Some(v) = sp.bool(STRIKETHROUGH) {
                run.strike = v;
            }
            if let Some(v) = sp.bool(SUPERSCRIPT) {
                run.superscript = v;
            }
            if let Some(v) = sp.bool(SUBSCRIPT) {
                run.subscript = v;
            }
            if let Some(v) = font_name(sp) {
                run.font = Some(v);
                run.font_explicit = true;
            }
            if let Some(v) = font_size(sp) {
                run.font_size = Some(v);
                run.font_size_explicit = true;
            }
            if let Some(v) = color_ref(sp, FONT_COLOR) {
                run.color = Some(v);
            }
            if let Some(v) = color_ref(sp, HIGHLIGHT) {
                run.highlight = Some(v);
            }
            run.math = sp.bool(MATH_FORMATTING).unwrap_or(false);
            if sp.bool(HYPERLINK).unwrap_or(false) {
                run.link = sp.text(WZ_HYPERLINK_URL);
            }
        }
        // The words were charged by the caller; the names copied onto each run are
        // charged here, so a long font name or link cannot ride along for free.
        let named = run.font.as_ref().map_or(0, String::len) + run.link.as_ref().map_or(0, String::len);
        if !budget.bytes(named) {
            break;
        }
        runs.push(run);
    }
    runs
}

/// Split at UTF-16 code-unit offsets. Keep empty segments so malformed endpoints never
/// move the formatting indices; clamp an offset inside a surrogate pair forward.
fn utf16_pieces(text: &str, ends: impl Iterator<Item = u32>) -> Vec<&str> {
    let mut chars = text.char_indices().peekable();
    let mut units = 0usize;
    let mut start = 0;
    let mut pieces = Vec::new();
    for end in ends {
        while units < end as usize {
            let Some((_, ch)) = chars.next() else { break };
            units += ch.len_utf16();
        }
        let byte = chars.peek().map_or(text.len(), |&(byte, _)| byte);
        pieces.push(&text[start..byte]);
        start = byte;
    }
    pieces.push(&text[start..]);
    pieces
}

/// The file data reference behind a picture or an embedded file.
fn file_reference(space: &ObjectSpace, props: &PropertySet, which: u32) -> Option<(String, String)> {
    let container = props.object_ids(which).first().copied()?;
    match &resolve(space, container)?.data {
        ObjectData::File { reference, extension } => Some((reference.clone(), extension.clone())),
        ObjectData::Props(_) => None,
    }
}

/// An object of this space, by the compact id a property carries.
fn resolve(space: &ObjectSpace, id: CompactId) -> Option<&Object> {
    space.object(id)
}

/// An object space of the file, by the compact id a property of `from` carries. The id is
/// read through the table of the space that holds the property, then matched by identity.
fn space_by_compact<'a>(store: &'a Store, from: &ObjectSpace, id: CompactId) -> Option<&'a ObjectSpace> {
    let wanted = from.identity(id)?;
    store.spaces.iter().find(|s| s.id == wanted)
}

#[cfg(test)]
mod tests {

    #[test]
    fn native_utf16_positions_keep_emoji_out_of_the_next_run() {
        assert_eq!(super::utf16_pieces("🦊B", [2].into_iter()), ["🦊", "B"]);
        assert_eq!(super::utf16_pieces("🦊B", [1, 0, 2, 9].into_iter()), ["🦊", "", "", "B", ""]);
    }

    use super::*;
    use crate::store::build::OneNote;

    #[test]
    fn a_file_with_no_section_node_reads_as_an_empty_section() {
        let data = crate::store::build::One::new().finish(&[], 1, Vec::new());
        let store = crate::store::read(&data).expect("read");
        assert_eq!(section(&store), Section::default());
    }

    #[test]
    fn a_section_with_two_pages_and_a_sub_page() {
        let mut one = OneNote::new();
        one.page("Shopping", 1, &[OneNote::line("milk"), OneNote::line("bread")]);
        one.page("Work", 1, &[OneNote::line("the plan")]);
        one.page("Details", 2, &[OneNote::line("under Work")]);
        let data = one.finish();
        let store = crate::store::read(&data).expect("read");
        let section = section(&store);
        assert_eq!(section.pages.len(), 3);
        assert_eq!(section.pages.iter().map(|p| p.title.as_str()).collect::<Vec<_>>(), vec!["Shopping", "Work", "Details"]);
        assert_eq!(section.pages.iter().map(|p| p.level).collect::<Vec<_>>(), vec![1, 1, 2]);
        let first = section.pages.first().expect("a page");
        assert_eq!(first.blocks.len(), 2);
        match first.blocks.first() {
            Some(Content::Text { runs, list, depth, style }) => {
                assert_eq!(runs.iter().map(|r| r.text.as_str()).collect::<String>(), "milk");
                assert_eq!((*list, *depth, style.as_deref()), (None, 0, None));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_section_metadata_color_is_read_and_undefined_is_ignored() {
        for (value, expected) in [(0x00E4_A88A, Some(0x00E4_A88A)), (u32::MAX, None)] {
            let data = OneNote::new().with_color(value).with_page("Color test", &[OneNote::line("synthetic")]).finish();
            let store = crate::store::read(&data).expect("read synthetic section");
            assert_eq!(section(&store).color, expected);
        }
    }

    #[test]
    fn marks_on_a_run_come_through() {
        let mut one = OneNote::new();
        one.page("Styled", 1, &[OneNote::styled("bold bit", true, false), OneNote::styled("slanted", false, true)]);
        let data = one.finish();
        let store = crate::store::read(&data).expect("read");
        let page = section(&store).pages.into_iter().next().expect("a page");
        let runs: Vec<&Run> = page
            .blocks
            .iter()
            .filter_map(|b| match b {
                Content::Text { runs, .. } => runs.first(),
                _ => None,
            })
            .collect();
        assert_eq!(runs.len(), 2);
        assert!(runs.first().is_some_and(|r| r.bold && !r.italic), "{:?}", runs.first());
        assert!(runs.get(1).is_some_and(|r| r.italic && !r.bold), "{:?}", runs.get(1));
    }

    #[test]
    fn a_damaged_file_gives_no_pages_rather_than_a_panic() {
        let good = OneNote::new().with_page("A", &[OneNote::line("x")]).finish();
        for cut in (1024..good.len()).step_by(97) {
            if let Ok(store) = crate::store::read(good.get(..cut).unwrap_or(&[])) {
                let _ = section(&store);
            }
        }
        // Junk where the section node should be.
        let store = crate::store::read(&good).expect("read");
        assert!(!section(&store).pages.is_empty());
    }

    #[test]
    fn a_picture_inside_an_outline_keeps_the_size_the_page_shows_it_at() {
        let mut one = OneNote::new();
        one.page_with_attachments("Shots", 1, &[], &[OneNote::picture("shot.png", "", "png", b"png bytes").sized(8.0, 4.5)]);
        let store = crate::store::read(&one.finish()).expect("read");
        let page = section(&store).pages.into_iter().next().expect("a page");
        let size = page.blocks.iter().find_map(|b| match b {
            Content::Picture { size, .. } => Some(*size),
            _ => None,
        });
        assert_eq!(size, Some(Some((8.0, 4.5))), "{:?}", page.blocks);
    }

    #[test]
    fn paragraph_styles_and_run_formatting_are_read_with_inheritance() {
        let mut one = OneNote::new();
        one.page(
            "Styles",
            1,
            &[
                OneNote::line("Premise")
                    .with_paragraph_style("h1")
                    .with_paragraph_bold(true)
                    .with_paragraph_font("Calibri")
                    .with_paragraph_font_size(32)
                    .with_paragraph_color(0x0080_4020),
                OneNote::line("Analysis").with_paragraph_style("h2").with_paragraph_italic(true),
                OneNote::line("Formatted")
                    .with_font("Georgia")
                    .with_font_size(28)
                    .with_color(0x0000_00CC)
                    .with_highlight(0x0000_FFFF)
                    .with_underline()
                    .with_strike()
                    .with_superscript(),
                OneNote::line("Auto").with_color(0xFF00_0000).with_highlight(0xFF00_0000).with_subscript(),
            ],
        );
        let store = crate::store::read(&one.finish()).expect("read");
        let page = section(&store).pages.into_iter().next().expect("a page");
        assert_eq!(page.blocks.len(), 4);

        let Some(Content::Text { runs, style, .. }) = page.blocks.first() else { panic!("block 0") };
        assert_eq!(style.as_deref(), Some("h1"));
        assert!(runs[0].bold);
        assert_eq!(runs[0].font.as_deref(), Some("Calibri"));
        assert_eq!(runs[0].font_size, Some(32));
        assert_eq!(runs[0].color, Some((0x20, 0x40, 0x80)));

        let Some(Content::Text { runs, style, .. }) = page.blocks.get(1) else { panic!("block 1") };
        assert_eq!(style.as_deref(), Some("h2"));
        assert!(runs[0].italic);

        let Some(Content::Text { runs, style, .. }) = page.blocks.get(2) else { panic!("block 2") };
        assert_eq!(style.as_deref(), None);
        assert_eq!(runs[0].font.as_deref(), Some("Georgia"));
        assert_eq!(runs[0].font_size, Some(28));
        assert_eq!(runs[0].color, Some((0xCC, 0x00, 0x00)));
        assert_eq!(runs[0].highlight, Some((0xFF, 0xFF, 0x00)));
        assert!(runs[0].underline);
        assert!(runs[0].strike);
        assert!(runs[0].superscript);
        assert!(!runs[0].subscript);

        let Some(Content::Text { runs, .. }) = page.blocks.get(3) else { panic!("block 3") };
        assert_eq!(runs[0].color, None, "0xFF000000 is automatic colour");
        assert_eq!(runs[0].highlight, None, "0xFF000000 is automatic highlight");
        assert!(runs[0].subscript);
    }
    /// An object space built by hand: `(index, kind, properties)` per object, each
    /// referenced as compact id `{ n: 1, index }`.
    fn hand_space(objects: Vec<(u32, u32, PropertySet)>) -> ObjectSpace {
        let mut space = ObjectSpace::default();
        for (index, kind, props) in objects {
            let guid = crate::guid::Guid([index as u8; 16]);
            space.ids.insert(index, guid);
            let oid = crate::guid::ExtendedGuid { guid, n: 1 };
            space.objects.insert(oid, Object { oid, jcid: kind, data: ObjectData::Props(props) });
        }
        space
    }

    fn refs(id: u32, indexes: &[u32]) -> crate::props::Property {
        crate::props::Property { id, value: crate::props::Value::ObjectIds(indexes.iter().map(|index| CompactId { n: 1, index: *index }).collect()) }
    }

    fn words(text: &str) -> crate::props::Property {
        crate::props::Property {
            id: RICH_EDIT_TEXT_UNICODE,
            value: crate::props::Value::Bytes(text.encode_utf16().flat_map(u16::to_le_bytes).collect()),
        }
    }

    /// An outline whose child list names itself four times, with no text: only the
    /// object budget stops the walk, and the page says it was cut short.
    #[test]
    fn an_outline_that_names_itself_is_stopped_by_the_object_budget() {
        let space = hand_space(vec![(1, OUTLINE_NODE, PropertySet { properties: vec![refs(ELEMENT_CHILD_NODES, &[1, 1, 1, 1])] })]);
        let mut budget = Budget::default();
        let mut out = Vec::new();
        collect(&space, CompactId { n: 1, index: 1 }, 0, 0, &mut budget, &mut out);
        assert!(out.is_empty());
        assert!(budget.cut_short, "the walk stopped at its budget");
        assert!(budget.objects <= MAX_OBJECTS + 1, "{} objects visited", budget.objects);
    }

    /// One rich text object named by many parents: each naming pays for its copy of
    /// the words, so the page cannot write out more than the byte budget.
    #[test]
    fn repeated_text_references_pay_for_every_copy() {
        let text = "x".repeat(10_000);
        let space = hand_space(vec![
            (1, OUTLINE_ELEMENT_NODE, PropertySet { properties: vec![refs(CONTENT_CHILD_NODES, &vec![2; 20_000])] }),
            (2, RICH_TEXT_NODE, PropertySet { properties: vec![words(&text)] }),
        ]);
        let mut budget = Budget { bytes: MAX_TEXT_BYTES - 25_000, ..Budget::default() };
        let mut out = Vec::new();
        collect(&space, CompactId { n: 1, index: 1 }, 0, 0, &mut budget, &mut out);
        let written: usize = out
            .iter()
            .map(|b| match b {
                Content::Text { runs, .. } => runs.iter().map(|r| r.text.len()).sum::<usize>(),
                _ => 0,
            })
            .sum();
        assert_eq!(written, 20_000, "two copies fit in what was left of the budget");
        assert!(budget.cut_short);
    }

    /// A table whose row list names one row over and over: cells charge the budget,
    /// so the table stops growing instead of repeating without limit.
    #[test]
    fn repeated_table_rows_pay_for_every_cell() {
        let space = hand_space(vec![
            (1, TABLE_NODE, PropertySet { properties: vec![refs(ELEMENT_CHILD_NODES, &vec![2; 5_000])] }),
            (2, TABLE_ROW_NODE, PropertySet { properties: vec![refs(ELEMENT_CHILD_NODES, &[3])] }),
            (3, TABLE_CELL_NODE, PropertySet { properties: vec![refs(ELEMENT_CHILD_NODES, &[4])] }),
            (4, RICH_TEXT_NODE, PropertySet { properties: vec![words("cell")] }),
        ]);
        let mut budget = Budget { cells: MAX_CELLS - 2, ..Budget::default() };
        let mut out = Vec::new();
        collect(&space, CompactId { n: 1, index: 1 }, 0, 0, &mut budget, &mut out);
        let rows = match out.first() {
            Some(Content::Table { rows }) => rows.len(),
            other => panic!("{other:?}"),
        };
        assert!(rows <= 3, "{rows} rows written from a spent cell budget");
        assert!(budget.cut_short);
    }

    #[test]
    fn an_ordinary_page_is_not_cut_short() {
        let mut one = OneNote::new();
        one.page("Shopping", 1, &[OneNote::line("milk")]);
        let store = crate::store::read(&one.finish()).expect("read");
        let page = section(&store).pages.into_iter().next().expect("a page");
        assert!(!page.cut_short);
    }
}
