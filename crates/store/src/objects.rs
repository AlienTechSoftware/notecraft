//! Objects: the blocks a page keeps as text and draws as something else. A code block, a
//! Mermaid diagram or chart, or an equation written in TeX. Insert > Object offers each with a
//! small working example to start from, so what goes in is drawn at once and its source is
//! there to change.

use crate::error::{Result, StoreError};
use notecraft_formats::Block;
use std::path::Path;

/// What part of the Object menu a kind is listed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Code,
    Diagram,
    Chart,
    /// An equation, kept as TeX: a block of its own, not a fence.
    Equation,
}

/// One kind of object: what it is called where commands name it, the fence it is written in,
/// and what it starts with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    pub id: &'static str,
    pub group: Group,
    /// The fence's language: empty for code that names none yet, and for an equation.
    pub lang: &'static str,
    pub starter: &'static str,
}

/// Every kind, in the order the menu lists them. Only kinds the page draws are here, so none
/// of them is a dead end.
pub const KINDS: [Kind; 11] = [
    Kind { id: "code", group: Group::Code, lang: "", starter: "" },
    Kind {
        id: "flowchart",
        group: Group::Diagram,
        lang: "mermaid",
        starter: "flowchart TD\n  Start[Start] --> Step[Next step]\n  Step --> Done[Done]",
    },
    Kind { id: "sequence", group: Group::Diagram, lang: "mermaid", starter: "sequenceDiagram\n  Alice->>Bob: Hello\n  Bob-->>Alice: Hi" },
    Kind { id: "state", group: Group::Diagram, lang: "mermaid", starter: "stateDiagram-v2\n  [*] --> Draft\n  Draft --> Done\n  Done --> [*]" },
    Kind { id: "class", group: Group::Diagram, lang: "mermaid", starter: "classDiagram\n  class Notebook\n  class Page\n  Notebook o-- Page" },
    Kind { id: "entity", group: Group::Diagram, lang: "mermaid", starter: "erDiagram\n  NOTEBOOK ||--o{ PAGE : holds" },
    Kind {
        id: "gantt",
        group: Group::Diagram,
        lang: "mermaid",
        starter: "gantt\n  title Plan\n  dateFormat YYYY-MM-DD\n  section Work\n  First task :a1, 2027-01-04, 5d\n  Second task :after a1, 3d",
    },
    Kind { id: "mindmap", group: Group::Diagram, lang: "mermaid", starter: "mindmap\n  root((Idea))\n    One\n    Two\n    Three" },
    Kind { id: "pie", group: Group::Chart, lang: "mermaid", starter: "pie title Time\n  \"Work\" : 50\n  \"Rest\" : 30\n  \"Play\" : 20" },
    Kind { id: "sankey", group: Group::Chart, lang: "mermaid", starter: "sankey-beta\n\nIncome,Rent,40\nIncome,Food,25\nIncome,Savings,35" },
    Kind { id: "equation", group: Group::Equation, lang: "", starter: "x = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}" },
];

/// The kind called `id`, as commands name it.
pub fn kind(id: &str) -> Option<Kind> {
    KINDS.iter().copied().find(|k| k.id == id)
}

/// The block an object of this kind starts as.
pub fn block(kind: Kind) -> Block {
    match kind.group {
        Group::Equation => Block::MathBlock(kind.starter.to_string(), Vec::new()),
        Group::Code | Group::Diagram | Group::Chart => Block::Code { lang: kind.lang.to_string(), text: kind.starter.to_string(), emoji: Vec::new() },
    }
}

/// Puts an object of kind `id` into a page that is already there, after block `after` (the end
/// when `None`). Returns the block it took.
pub fn insert_into(page: &Path, after: Option<usize>, id: &str) -> Result<usize> {
    let names = KINDS.iter().map(|k| k.id).collect::<Vec<_>>().join(", ");
    let kind = kind(id).ok_or_else(|| StoreError::invalid(format!("there is no object called {id}; give one of {names}")))?;
    crate::page::insert_blocks(page, after, vec![block(kind)], "an object", |_, _| {})
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops;
    use crate::page_templates::tests::section;
    use crate::testing::TempDir;
    use notecraft_model::{NodeKind, PageFormat};

    #[test]
    fn every_kind_has_its_own_name_and_the_diagrams_and_charts_say_what_they_are() {
        let mut ids: Vec<&str> = KINDS.iter().map(|k| k.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), KINDS.len(), "no two kinds share a name");
        for k in KINDS {
            match k.group {
                Group::Code => assert_eq!(k.lang, "", "{}: code names no language until one is picked", k.id),
                Group::Equation => {
                    assert_eq!(k.lang, "", "{}: not a fence", k.id);
                    assert!(matches!(block(k), Block::MathBlock(..)), "{}: an equation block", k.id);
                }
                Group::Diagram | Group::Chart => {
                    assert_eq!(k.lang, "mermaid", "{}: kept as Mermaid", k.id);
                    assert!(!k.starter.trim().is_empty(), "{}: starts from an example", k.id);
                }
            }
        }
        assert_eq!(kind("pie").map(|k| k.group), Some(Group::Chart));
        assert_eq!(kind("nothing"), None);
    }

    fn blocks_of(page: &Path) -> Vec<Block> {
        let (format, file) = crate::tree::page_file(page).expect("a page");
        let text = std::fs::read_to_string(file).expect("read");
        notecraft_formats::boxes::read(format, &crate::page::body_of(format, &text)).0
    }

    /// Written into a page and read back, in either format, each is the block it was: the fence
    /// keeps its language and its text.
    #[test]
    fn an_object_goes_into_a_page_after_the_block_asked_for_and_reads_back_as_it_was() {
        for format in PageFormat::ALL {
            let t = TempDir::new("objects-insert");
            let (_root, sec, settings) = section(&t, format);
            let page = ops::create_node(&sec, "Objects", NodeKind::Page, None, &settings).expect("page");
            let body = if format == PageFormat::Html { "<p>one</p>\n<p>two</p>\n" } else { "one\n\ntwo\n" };
            crate::page::save_body(&page, body).expect("two lines");
            let mut widths = crate::page::table_columns(&page).expect("widths");
            widths.set(1, 0, 120.0, &[100.0, 100.0]);
            crate::page::set_table_columns(&page, &widths).expect("a width kept for block 1");
            assert_eq!(insert_into(&page, Some(0), "pie").expect("in"), 1, "{format:?}");
            let blocks = blocks_of(&page);
            assert_eq!(blocks.len(), 3, "{format:?}: {blocks:?}");
            assert_eq!(blocks[1], block(kind("pie").expect("pie")), "{format:?}: right after the first line");
            let moved = crate::page::table_columns(&page).expect("widths");
            assert!(moved.of(2).is_some() && moved.of(1).is_none(), "{format:?}: what was kept for block 1 moved down with it: {moved:?}");
            for k in KINDS {
                let at = insert_into(&page, None, k.id).expect("in");
                assert_eq!(blocks_of(&page)[at], block(k), "{format:?}: {} reads back as it was written", k.id);
            }
            let err = insert_into(&page, None, "nothing").expect_err("no such kind").to_string();
            assert!(err.contains("flowchart") && err.contains("sankey"), "an unknown kind lists the ones there are: {err}");
        }
    }
}
