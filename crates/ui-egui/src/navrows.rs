//! The rows of the navigation pane as a list, and which of them are drawn.
//!
//! A list of ten thousand pages shows some thirty at a time. Laying every row out, with its name
//! measured and its tooltips written, took longer with every page. The list is made first, from
//! the tree in memory; then only the lines in view are drawn, with those the keyboard, a drag or
//! an open menu still needs, and the rest leave the room they would have taken.

use notecraft_model::NodeKind;
use notecraft_store::tree::Node;
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

pub const ROW_HEIGHT: f32 = 24.0;
pub const GAP_HEIGHT: f32 = 10.0;

/// How many lines on each side of the view, and of a line that is kept, are drawn too: the next
/// one for Tab and for the arrow keys has to be there to be gone to.
const NEAR: usize = 6;

/// One line of the pane.
#[derive(Clone, Copy)]
pub enum Line<'a> {
    Row {
        node: &'a Node,
        depth: usize,
        /// Whether it holds rows of its own, shown or not.
        has_kids: bool,
        open: bool,
    },
    /// The gap between two pages, where one can be added: into what, and the orders of the pages
    /// on either side.
    Gap { into: &'a Path, before: Option<u32>, after: Option<u32> },
}

impl Line<'_> {
    pub fn height(&self) -> f32 {
        match self {
            Line::Row { .. } => ROW_HEIGHT,
            Line::Gap { .. } => GAP_HEIGHT,
        }
    }

    pub fn is_row_of(&self, path: &Path) -> bool {
        // Compared as written: far cheaper than part by part, and both come from the same tree.
        matches!(self, Line::Row { node, .. } if node.path.as_os_str() == path.as_os_str())
    }
}

/// A line to find again in the next frame's list. A gap has no name of its own: it is the one at
/// the same place, as its egui id is.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    Row(PathBuf),
    Gap(usize),
}

impl Kept {
    pub fn of(line: &Line<'_>, at: usize) -> Kept {
        match line {
            Line::Row { node, .. } => Kept::Row(node.path.clone()),
            Line::Gap { .. } => Kept::Gap(at),
        }
    }

    pub fn place(&self, lines: &[Line<'_>]) -> Option<usize> {
        match self {
            Kept::Row(path) => lines.iter().position(|l| l.is_row_of(path)),
            Kept::Gap(at) => matches!(lines.get(*at), Some(Line::Gap { .. })).then_some(*at),
        }
    }
}

/// Adds the row of `node`, and of what it holds when it is open. With `pages` false the pages are
/// left out, and with them the gaps between them.
pub fn add_node<'a>(node: &'a Node, depth: usize, pages: bool, opened: &HashSet<PathBuf>, out: &mut Vec<Line<'a>>) {
    let has_kids = if pages { !node.children.is_empty() } else { node.children.iter().any(|c| c.info.kind != NodeKind::Page) };
    // Most rows hold nothing, and need not be looked up.
    let open = has_kids && opened.contains(&node.path);
    out.push(Line::Row { node, depth, has_kids, open });
    if !open {
        return;
    }
    if pages {
        // Sub-pages get the same gaps as top-level pages: one before each, one after the last. A
        // gap that is dropped here becomes a child of this page.
        add_between(&node.path, node.children.iter(), depth + 1, opened, out);
    } else {
        for child in node.children.iter().filter(|c| c.info.kind != NodeKind::Page) {
            add_node(child, depth + 1, pages, opened, out);
        }
    }
}

/// Adds `nodes`, held by `into`, with a gap before each and after the last.
pub fn add_between<'a>(into: &'a Path, nodes: impl Iterator<Item = &'a Node>, depth: usize, opened: &HashSet<PathBuf>, out: &mut Vec<Line<'a>>) {
    let mut last = None;
    for node in nodes {
        out.push(Line::Gap { into, before: last, after: Some(node.info.order) });
        add_node(node, depth, true, opened, out);
        last = Some(node.info.order);
    }
    out.push(Line::Gap { into, before: last, after: None });
}

/// Where each line starts below the first, with `spacing` between them, and where one after the
/// last would.
pub fn starts(lines: &[Line<'_>], spacing: f32) -> Vec<f32> {
    let mut at = 0.0;
    let mut out = Vec::with_capacity(lines.len() + 1);
    out.push(at);
    for line in lines {
        at += line.height() + spacing;
        out.push(at);
    }
    out
}

/// The runs of lines to draw: those between `top` and `bottom`, each in `keep`, with a few on
/// either side, and the first and the last, which the keyboard comes into the list by.
pub fn to_draw(starts: &[f32], top: f32, bottom: f32, keep: &[usize]) -> Vec<Range<usize>> {
    let count = starts.len().saturating_sub(1);
    if count == 0 {
        return Vec::new();
    }
    let around = |from: usize, to: usize| from.saturating_sub(NEAR)..(to + 1 + NEAR).min(count);
    let first = starts.partition_point(|at| *at <= top).saturating_sub(1).min(count - 1);
    let last = starts.partition_point(|at| *at < bottom).saturating_sub(1).clamp(first, count - 1);
    let mut runs = vec![0..1, around(first, last), count - 1..count];
    runs.extend(keep.iter().filter(|at| **at < count).map(|at| around(*at, *at)));
    runs.sort_by_key(|run| run.start);
    let mut out: Vec<Range<usize>> = Vec::new();
    for run in runs {
        match out.last_mut() {
            Some(before) if run.start <= before.end => before.end = before.end.max(run.end),
            _ => out.push(run),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::NodeInfo;

    fn node(kind: NodeKind, path: &str, order: u32, children: Vec<Node>) -> Node {
        let title = path.rsplit('/').next().unwrap_or_default().to_string();
        let info = NodeInfo {
            kind,
            id: title.clone(),
            title,
            color: None,
            format: None,
            order,
            read_only: false,
            updated: None,
            protected: None,
            unreadable: false,
        };
        Node { path: PathBuf::from(path), info, children }
    }

    fn said(lines: &[Line<'_>]) -> Vec<String> {
        lines
            .iter()
            .map(|l| match l {
                Line::Row { node, depth, .. } => format!("{depth} {}", node.info.title),
                Line::Gap { before, after, .. } => format!("{before:?}..{after:?}"),
            })
            .collect()
    }

    #[test]
    fn an_open_page_shows_its_subpages_with_gaps_and_a_closed_one_does_not() {
        let page = node(NodeKind::Page, "/s/p", 10, vec![node(NodeKind::Page, "/s/p/sub", 10, Vec::new())]);
        let mut closed = Vec::new();
        add_node(&page, 0, true, &HashSet::new(), &mut closed);
        assert_eq!(said(&closed), ["0 p"]);
        let mut open = Vec::new();
        add_node(&page, 0, true, &HashSet::from([page.path.clone()]), &mut open);
        assert_eq!(said(&open), ["0 p", "None..Some(10)", "1 sub", "Some(10)..None"]);
    }

    #[test]
    fn without_pages_a_section_holds_nothing_to_open() {
        let section = node(NodeKind::Section, "/nb/s", 10, vec![node(NodeKind::Page, "/nb/s/p", 10, Vec::new())]);
        let notebook = node(NodeKind::Notebook, "/nb", 10, vec![section]);
        let mut out = Vec::new();
        add_node(&notebook, 0, false, &HashSet::from([PathBuf::from("/nb"), PathBuf::from("/nb/s")]), &mut out);
        assert_eq!(said(&out), ["0 nb", "1 s"]);
        assert!(matches!(out[1], Line::Row { has_kids: false, .. }));
    }

    #[test]
    fn only_the_lines_in_view_are_drawn_with_the_ends_and_the_kept_one() {
        let starts: Vec<f32> = (0..=1000).map(|i| i as f32 * 10.0).collect();
        // Lines 500 to 519 are in view.
        let runs = to_draw(&starts, 5000.0, 5200.0, &[100]);
        assert_eq!(runs, [0..1, 94..107, 494..526, 999..1000]);
        assert_eq!(to_draw(&starts, 0.0, 200.0, &[]), [0..26, 999..1000], "at the top");
        assert_eq!(to_draw(&starts, -900.0, -500.0, &[]), [0..7, 999..1000], "scrolled away above the list");
        assert_eq!(to_draw(&starts, 20_000.0, 21_000.0, &[]), [0..1, 993..1000], "and below it");
        assert!(to_draw(&[0.0], 0.0, 100.0, &[]).is_empty());
    }

    #[test]
    fn a_short_list_is_drawn_whole() {
        let starts: Vec<f32> = (0..=12).map(|i| i as f32 * 20.0).collect();
        assert_eq!(to_draw(&starts, 0.0, 400.0, &[3]).len(), 1);
    }
}
