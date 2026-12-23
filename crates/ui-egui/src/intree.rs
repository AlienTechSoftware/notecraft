//! Finding a node in the notebooks held in memory, by going down its path.
//!
//! The window asks where a page is, what it is called and which section it is in several times a
//! frame. Looking through every node for it took longer with every page in the notebooks: a node's
//! path names the folders above it, so only the nodes beside each of those are looked at.

use notecraft_model::NodeKind;
use notecraft_store::tree::Node;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

#[cfg(test)]
thread_local! {
    static LOOKED_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many nodes were looked at, on this thread, for tests.
#[cfg(test)]
pub(crate) fn looked_at() -> usize {
    LOOKED_AT.with(std::cell::Cell::get)
}

fn look() {
    #[cfg(test)]
    LOOKED_AT.with(|n| n.set(n.get() + 1));
}

/// The nodes from a notebook down to the one at `at`, itself last. Empty when it is not there.
pub fn way_to<'a>(tree: &'a [Node], at: &Path) -> Vec<&'a Node> {
    // A notebook opened from elsewhere can be a folder inside another one, so each notebook the
    // path is in is tried.
    tree.iter().find_map(|notebook| way_in(notebook, at)).unwrap_or_default()
}

fn way_in<'a>(notebook: &'a Node, at: &Path) -> Option<Vec<&'a Node>> {
    look();
    let below = at.strip_prefix(&notebook.path).ok()?;
    let mut way = vec![notebook];
    let mut node = notebook;
    for part in below.components() {
        let Component::Normal(name) = part else { return None };
        node = node.children.iter().inspect(|_| look()).find(|n| is_called(n, name))?;
        way.push(node);
    }
    Some(way)
}

/// Whether the folder of `node` has this name.
fn is_called(node: &Node, name: &OsStr) -> bool {
    // The end of the path as it is written is cheap to compare, and tells nearly all apart.
    node.path.as_os_str().as_encoded_bytes().ends_with(name.as_encoded_bytes()) && node.path.file_name() == Some(name)
}

/// The node at `at`, wherever in the tree it is.
pub fn node_at<'a>(tree: &'a [Node], at: &Path) -> Option<&'a Node> {
    way_to(tree, at).pop()
}

/// The section `at` is in, or is: the nearest one on the way to it.
pub fn section_of<'a>(tree: &'a [Node], at: &Path) -> Option<&'a Node> {
    way_to(tree, at).into_iter().rfind(|n| n.info.kind == NodeKind::Section)
}

/// The section a page is in, from the tree in memory: the nearest section above it.
pub fn section_in_tree(tree: &[Node], page: &Path) -> Option<PathBuf> {
    section_of(tree, page).map(|n| n.path.clone())
}

/// The names of the notebook, groups and section above `page`, joined with " > ".
pub fn search_trail(tree: &[Node], page: &Path) -> String {
    let way = way_to(tree, page);
    let above = way.split_last().map_or(&[][..], |(_, above)| above);
    above.iter().filter(|n| n.info.kind != NodeKind::Page).map(|n| n.info.title.as_str()).collect::<Vec<_>>().join(" > ")
}

/// The first section anywhere in the tree, for a window that has nothing selected.
pub fn first_section(nodes: &[Node]) -> Option<&Node> {
    nodes.iter().find_map(|n| if n.info.kind == NodeKind::Section { Some(n) } else { first_section(&n.children) })
}

/// Every section of the notebooks with where it is, as "Notebook > Group > Section", in the order
/// they are shown. No page is looked at.
pub fn section_places(tree: &[Node]) -> Vec<(PathBuf, String)> {
    fn walk(nodes: &[Node], above: &str, out: &mut Vec<(PathBuf, String)>) {
        for n in nodes {
            let here = if above.is_empty() { n.info.title.clone() } else { format!("{above} > {}", n.info.title) };
            match n.info.kind {
                NodeKind::Section => out.push((n.path.clone(), here)),
                NodeKind::SectionGroup => walk(&n.children, &here, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    for notebook in tree {
        walk(&notebook.children, &notebook.info.title, &mut out);
    }
    out
}

/// Whether the page at `path` has a page just before it or just after it, among the nodes beside
/// it: what it can be moved past, or made a subpage of.
pub fn pages_beside(tree: &[Node], path: &Path) -> (bool, bool) {
    let Some(parent) = path.parent().and_then(|p| node_at(tree, p)) else { return (false, false) };
    let Some(at) = path.file_name().and_then(|name| parent.children.iter().position(|n| is_called(n, name))) else { return (false, false) };
    let page = |i: usize| parent.children.get(i).is_some_and(|n| n.info.kind == NodeKind::Page);
    (at.checked_sub(1).is_some_and(page), page(at + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::NodeInfo;

    fn node(kind: NodeKind, path: String, children: Vec<Node>) -> Node {
        let title = path.rsplit('/').next().unwrap_or_default().to_string();
        let info = NodeInfo {
            kind,
            id: title.clone(),
            title,
            color: None,
            format: None,
            order: 0,
            read_only: false,
            updated: None,
            protected: None,
            unreadable: false,
        };
        Node { path: PathBuf::from(path), info, children }
    }

    /// Two notebooks of twenty sections of fifty pages.
    fn notebooks() -> Vec<Node> {
        let section = |at: &str, s: usize| {
            let pages = (0..50).map(|p| node(NodeKind::Page, format!("{at}/s{s}/p{p}"), Vec::new())).collect();
            node(NodeKind::Section, format!("{at}/s{s}"), pages)
        };
        ["/nb/a", "/nb/b"].iter().map(|at| node(NodeKind::Notebook, (*at).into(), (0..20).map(|s| section(at, s)).collect())).collect()
    }

    #[test]
    fn a_page_is_found_without_looking_through_the_other_sections() {
        let tree = notebooks();
        let page = Path::new("/nb/b/s19/p49");
        let before = looked_at();
        assert_eq!(node_at(&tree, page).map(|n| n.info.title.as_str()), Some("p49"));
        assert!(looked_at() - before <= 2 + 20 + 50, "looked at {} nodes of 2042", looked_at() - before);
        assert_eq!(section_in_tree(&tree, page).as_deref(), Some(Path::new("/nb/b/s19")));
        assert_eq!(search_trail(&tree, page), "b > s19");
    }

    #[test]
    fn what_is_not_in_the_notebooks_is_not_found() {
        let tree = notebooks();
        for path in ["/nb/b/s19/p50", "/nb/b/s1/p4/sub", "/nb/c", "/nb", "/elsewhere/p", ""] {
            assert!(node_at(&tree, Path::new(path)).is_none(), "{path}");
            assert_eq!(search_trail(&tree, Path::new(path)), "");
        }
    }

    #[test]
    fn a_notebook_inside_another_ones_folder_is_found_too() {
        let mut tree = notebooks();
        tree.push(node(NodeKind::Notebook, "/nb/a/kept".into(), vec![node(NodeKind::Section, "/nb/a/kept/s".into(), Vec::new())]));
        assert_eq!(section_of(&tree, Path::new("/nb/a/kept/s")).map(|n| n.info.title.as_str()), Some("s"));
    }

    #[test]
    fn a_section_is_named_with_the_groups_it_is_in() {
        let deep = node(NodeKind::Section, "/nb/a/g/s".into(), Vec::new());
        let tree = [node(NodeKind::Notebook, "/nb/a".into(), vec![node(NodeKind::SectionGroup, "/nb/a/g".into(), vec![deep])])];
        assert_eq!(section_places(&tree), [(PathBuf::from("/nb/a/g/s"), "a > g > s".to_string())]);
    }

    #[test]
    fn the_first_page_has_none_before_it_and_a_section_is_not_a_page() {
        let page = |p: &str| node(NodeKind::Page, format!("/nb/a/{p}"), Vec::new());
        let section = node(NodeKind::Section, "/nb/a/s".into(), Vec::new());
        let tree = [node(NodeKind::Notebook, "/nb/a".into(), vec![page("one"), page("two"), section, page("three")])];
        let beside = |p: &str| pages_beside(&tree, &Path::new("/nb/a").join(p));
        assert_eq!((beside("one"), beside("two"), beside("three"), beside("gone")), ((false, true), (true, false), (false, false), (false, false)));
    }
}
