//! Containers: the level between a page and its paragraphs.
//!
//! A page in OneNote is not one column of text. It is a sheet with boxes on it, each holding
//! paragraphs, pictures and tables, each placed where the writer put it. NoteCraft calls
//! those containers, and this is what one is: a place on the page, a width, and how many of
//! the page's blocks belong to it.
//!
//! **Why only a count.** The blocks themselves stay where they are, in the page's own HTML or
//! Markdown, in reading order. A container says "the next three blocks are mine". So a page
//! read by anything else, or edited in another program, is still the same document in the
//! same order; the boxes are a layer over it, kept in the page's metadata. If the counts and
//! the blocks ever disagree, [`fit`] puts everything in one container rather than losing a
//! word.

/// One box on the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Container {
    /// Points from the left edge of the page.
    pub x: f32,
    /// Points from the top of the page.
    pub y: f32,
    /// How wide the box is, in points.
    pub width: f32,
    /// How many of the page's blocks, in order, are in this box.
    pub blocks: usize,
    /// Whether this box is the page's background (Set Picture as Background): its picture is
    /// drawn behind the page, where a normal click does not reach it. Cleared, the box is an
    /// ordinary one again, in the same place.
    pub background: bool,
    /// The group the box is in (#738), shared with the other boxes and strokes that are picked
    /// up and moved with it; 0 is none. See [`crate::group`].
    pub group: u32,
    /// The paper drawn behind this box's words (one of [`PAPERS`]), over the page's own; none
    /// shows the page's paper through it.
    pub paper: Option<&'static str>,
    /// The colour behind this box's words, over the page's own; none shows the page's colour.
    pub colour: Option<BoxColour>,
    /// How tall the box is drawn at least, in points, so it has room to write before anything is
    /// written in it; it still grows to hold what it holds. None draws it as tall as its words.
    pub min_height: Option<f32>,
}

/// The papers a box can carry: the same names the page's paper (`page.paper`) takes.
pub const PAPERS: [&str; 14] = [
    "narrow",
    "college",
    "standard",
    "wide",
    "grid-small",
    "grid-medium",
    "grid-large",
    "grid-huge",
    "dots-small",
    "dots-medium",
    "dots-large",
    "dots-triangle",
    "lines",
    "grid",
];

/// The paper `text` names, if it is one a box can carry.
pub fn paper_id(text: &str) -> Option<&'static str> {
    let want = text.trim();
    PAPERS.into_iter().find(|p| *p == want)
}

/// The colour behind a box, the two ways a page's own colour is given: one of the named colours,
/// washed into the theme so it reads in light and dark, or an exact colour from More Colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoxColour {
    Named(crate::NodeColor),
    Exact([u8; 3]),
}

/// A box colour as written: a named colour's id, or `#RRGGBB`.
pub fn parse_colour(text: &str) -> Option<BoxColour> {
    if let Some(named) = crate::NodeColor::parse(text) {
        return Some(BoxColour::Named(named));
    }
    let hex = text.trim().strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some(BoxColour::Exact([byte(0)?, byte(2)?, byte(4)?]))
}

/// The way [`parse_colour`] reads a colour: the name, or `#RRGGBB` in capitals.
pub fn write_colour(c: BoxColour) -> String {
    match c {
        BoxColour::Named(named) => named.id().to_string(),
        BoxColour::Exact([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
    }
}

/// The narrowest a container may be, so one cannot be dragged into nothing.
pub const MIN_WIDTH: f32 = 120.0;

impl Container {
    pub fn new(x: f32, y: f32, width: f32, blocks: usize) -> Container {
        Container {
            x: x.max(0.0),
            y: y.max(0.0),
            width: width.max(MIN_WIDTH),
            blocks,
            background: false,
            group: 0,
            paper: None,
            colour: None,
            min_height: None,
        }
    }

    /// The same box put somewhere else: its width, blocks, group and background stay as they are.
    #[must_use]
    pub fn at(self, x: f32, y: f32) -> Container {
        Container { x: x.max(0.0), y: y.max(0.0), ..self }
    }

    /// The same box made this wide, never narrower than [`MIN_WIDTH`].
    #[must_use]
    pub fn sized(self, width: f32) -> Container {
        Container { width: width.max(MIN_WIDTH), ..self }
    }
}

/// Reads the line a page keeps its containers on: `x,y,width,blocks[,background][,gGROUP]` per
/// box, separated by semicolons. The fifth field is `1` for a background box and is left out
/// otherwise; a grouped box ends with `g` and its group (#738). A page with neither reads and
/// writes as it always did. Anything that does not parse is skipped rather than guessed at.
pub fn parse(text: &str) -> Vec<Container> {
    text.split(';')
        .filter_map(|part| {
            let mut fields = part.split(',').map(str::trim);
            let x: f32 = fields.next()?.parse().ok()?;
            let y: f32 = fields.next()?.parse().ok()?;
            let width: f32 = fields.next()?.parse().ok()?;
            let blocks: usize = fields.next()?.parse().ok()?;
            let mut next = fields.next();
            let background = next == Some("1");
            if matches!(next, Some("1" | "0")) {
                next = fields.next();
            }
            let group = match next {
                None => 0,
                Some(g) => g.strip_prefix('g')?.parse().ok()?,
            };
            if fields.next().is_some() || !x.is_finite() || !y.is_finite() || !width.is_finite() {
                return None;
            }
            Some(Container { background, group, ..Container::new(x, y, width, blocks) })
        })
        .collect()
}

/// Writes them back out the same way. Whole points: a page is not a drawing program, and
/// the shorter line is the one a person can read in the file.
pub fn write(containers: &[Container]) -> String {
    containers
        .iter()
        .map(|c| {
            let base = format!("{},{},{},{}", c.x.round() as i64, c.y.round() as i64, c.width.round() as i64, c.blocks);
            let base = if c.background { format!("{base},1") } else { base };
            if c.group == 0 { base } else { format!("{base},g{}", c.group) }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// What Set Picture as Background did to a box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundChange {
    /// The box is now the page's background.
    Set,
    /// The box is an ordinary box again.
    Cleared,
    /// The box holds more than its picture, so it cannot be the background: the words and other
    /// blocks in it would be hidden. Nothing changed.
    NeedsOwnBox,
    /// The block is not in any box. Nothing changed.
    NoBox,
}

/// Toggle the background for a picture or a printout. Its blocks must occupy the whole box
/// so other content stays editable.
pub fn toggle_background(boxes: &mut [Container], content: std::ops::Range<usize>) -> BackgroundChange {
    let Some((at, _)) = place(boxes, content.start) else { return BackgroundChange::NoBox };
    let holds_only_content = blocks_of(boxes, at) == content;
    let b = &mut boxes[at];
    if b.background {
        b.background = false;
        BackgroundChange::Cleared
    } else if !holds_only_content {
        BackgroundChange::NeedsOwnBox
    } else {
        b.background = true;
        BackgroundChange::Set
    }
}

/// The containers to use for a page with `blocks` blocks in it.
///
/// This is where honesty about a count-based layer lives. If the containers account for
/// exactly the blocks there are, they are used as they are. If they do not, because the page
/// was edited somewhere else, everything goes into one container and nothing is lost.
pub fn fit(containers: &[Container], blocks: usize, width: f32) -> Vec<Container> {
    // An empty page has no box until the writer clicks on its paper. Keeping a
    // zero-block placeholder here makes that placeholder claim the click before
    // the page-level hit target can create the first real box.
    if blocks == 0 {
        return containers.to_vec();
    }
    let counted: usize = containers.iter().map(|c| c.blocks).sum();
    if !containers.is_empty() && counted == blocks {
        return containers.to_vec();
    }
    vec![Container::new(0.0, 0.0, width, blocks)]
}

/// Which container a block belongs to, and which block of that container it is.
pub fn place(containers: &[Container], block: usize) -> Option<(usize, usize)> {
    let mut first = 0;
    for (i, c) in containers.iter().enumerate() {
        if block < first + c.blocks {
            return Some((i, block - first));
        }
        first += c.blocks;
    }
    None
}

/// The range of blocks in container `at`.
pub fn blocks_of(containers: &[Container], at: usize) -> std::ops::Range<usize> {
    let first: usize = containers.iter().take(at).map(|c| c.blocks).sum();
    let count = containers.get(at).map(|c| c.blocks).unwrap_or(0);
    first..first + count
}

/// Adds a container of its own for `added` new blocks that were appended to a page that had
/// `blocks_before` blocks. It goes at the left edge, `gap` below `below` (how far down the
/// existing containers reach), or at the top of an empty page.
pub fn append(containers: &[Container], blocks_before: usize, added: usize, width: f32, below: f32, gap: f32) -> Vec<Container> {
    let mut out = fit(containers, blocks_before, width);
    let y = if out.is_empty() { 0.0 } else { below + gap };
    out.push(Container::new(0.0, y, width, added));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_appended_container_sits_below_the_others_and_counts_every_block() {
        let boxes = vec![Container::new(0.0, 0.0, 300.0, 2), Container::new(400.0, 50.0, 200.0, 1)];
        let out = append(&boxes, 3, 4, 300.0, 180.0, 12.0);
        assert_eq!(out.len(), 3);
        assert_eq!(out[..2], boxes[..]);
        assert_eq!((out[2].x, out[2].y, out[2].blocks), (0.0, 192.0, 4));
        assert_eq!(out.iter().map(|c| c.blocks).sum::<usize>(), 7);
    }

    #[test]
    fn appending_to_an_unarranged_page_keeps_its_words_in_one_container_first() {
        let out = append(&[], 5, 2, 360.0, 0.0, 12.0);
        assert_eq!(out.iter().map(|c| c.blocks).collect::<Vec<_>>(), vec![5, 2]);
        assert!(out[1].y > 0.0);
    }

    #[test]
    fn appending_to_an_empty_page_starts_at_the_top() {
        let out = append(&[], 0, 3, 360.0, 0.0, 12.0);
        assert_eq!(out, vec![Container::new(0.0, 0.0, 360.0, 3)]);
    }

    #[test]
    fn a_line_of_containers_round_trips() {
        let boxes = vec![Container::new(0.0, 0.0, 420.0, 3), Container::new(460.0, 24.0, 300.0, 2)];
        let line = write(&boxes);
        assert_eq!(line, "0,0,420,3; 460,24,300,2");
        assert_eq!(parse(&line), boxes);
    }

    #[test]
    fn a_background_box_keeps_its_flag_and_an_ordinary_one_keeps_its_line() {
        let back = Container { background: true, ..Container::new(10.0, 20.0, 300.0, 1) };
        let line = write(&[back, Container::new(0.0, 0.0, 420.0, 2)]);
        assert_eq!(line, "10,20,300,1,1; 0,0,420,2", "only a background box carries the extra field");
        assert_eq!(parse(&line), vec![back, Container::new(0.0, 0.0, 420.0, 2)]);
        assert!(!parse("1,2,3,4,0")[0].background);
        assert!(parse("1,2,3,4,yes").is_empty(), "the flag is 1 or 0, nothing else");
    }

    /// Issue #738: a grouped box keeps its group on the line, after the background flag when it
    /// has one; a box in no group writes the line it always did.
    #[test]
    fn a_grouped_box_keeps_its_group_on_the_line() {
        let grouped = Container { group: 3, ..Container::new(10.0, 20.0, 300.0, 1) };
        let both = Container { background: true, group: 7, ..Container::new(0.0, 0.0, 420.0, 2) };
        let line = write(&[grouped, both, Container::new(5.0, 5.0, 200.0, 1)]);
        assert_eq!(line, "10,20,300,1,g3; 0,0,420,2,1,g7; 5,5,200,1");
        assert_eq!(parse(&line), vec![grouped, both, Container::new(5.0, 5.0, 200.0, 1)]);
        assert!(parse("1,2,300,4,gx").is_empty(), "a group is a number");
        assert!(parse("1,2,300,4,g3,1").is_empty(), "and comes last");
    }

    /// Moving or resizing a box keeps what it is: its group and whether it is the background.
    #[test]
    fn a_box_moved_or_resized_keeps_its_group() {
        let c = Container { group: 5, background: true, ..Container::new(10.0, 20.0, 300.0, 2) };
        let moved = c.at(40.0, 60.0);
        assert_eq!((moved.x, moved.y, moved.width, moved.blocks, moved.group, moved.background), (40.0, 60.0, 300.0, 2, 5, true));
        assert_eq!(c.at(-5.0, -1.0).x, 0.0, "never off the top left of the page");
        let wider = c.sized(500.0);
        assert_eq!((wider.width, wider.group), (500.0, 5));
        assert_eq!(c.sized(1.0).width, MIN_WIDTH);
    }

    #[test]
    fn nonsense_is_skipped_not_guessed_at() {
        assert!(parse("").is_empty());
        assert!(parse("garbage").is_empty());
        assert!(parse("1,2,3").is_empty(), "four fields or nothing");
        assert!(parse("1,2,3,4,5").is_empty());
        assert!(parse("x,y,z,w").is_empty());
        assert!(parse("1,2,NaN,4").is_empty(), "a box of no width is not a box");
        // One good box among the rubbish is still read.
        assert_eq!(parse("junk; 10,20,300,2").len(), 1);
    }

    #[test]
    fn a_box_has_a_floor_under_its_size() {
        let c = Container::new(-50.0, -10.0, 4.0, 1);
        assert_eq!((c.x, c.y), (0.0, 0.0), "a box stays on the page");
        assert_eq!(c.width, MIN_WIDTH, "and stays wide enough to write in");
    }

    #[test]
    fn containers_that_do_not_match_the_page_are_not_trusted() {
        let two = vec![Container::new(0.0, 0.0, 400.0, 2), Container::new(420.0, 0.0, 200.0, 1)];
        assert_eq!(fit(&two, 3, 700.0), two, "three blocks, three accounted for");
        // The page gained a block somewhere else: everything goes in one box instead.
        let fitted = fit(&two, 4, 700.0);
        assert_eq!(fitted.len(), 1);
        assert_eq!(fitted.first().map(|c| (c.blocks, c.width)), Some((4, 700.0)));
        // No containers at all is the same thing: one box holding the page.
        assert_eq!(fit(&[], 2, 700.0), vec![Container::new(0.0, 0.0, 700.0, 2)]);
    }

    #[test]
    fn an_empty_page_has_no_placeholder_box() {
        assert!(fit(&[], 0, 700.0).is_empty());
        assert_eq!(fit(&[Container::new(0.0, 0.0, 400.0, 0)], 0, 700.0).len(), 1);
    }

    #[test]
    fn set_picture_as_background_toggles_a_box_that_holds_only_its_picture() {
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1), Container::new(400.0, 0.0, 300.0, 2)];
        // The first box holds one block, its picture: it becomes the background, and keeps its place.
        assert_eq!(toggle_background(&mut boxes, 0..1), BackgroundChange::Set);
        assert!(boxes[0].background);
        assert_eq!((boxes[0].x, boxes[0].y, boxes[0].width), (0.0, 0.0, 300.0));
        // Choosing it again clears it: an ordinary box, still in the same place.
        assert_eq!(toggle_background(&mut boxes, 0..1), BackgroundChange::Cleared);
        assert!(!boxes[0].background);
        assert_eq!((boxes[0].x, boxes[0].y), (0.0, 0.0));
    }

    #[test]
    fn a_box_with_words_in_it_cannot_become_the_background() {
        // Block 1 shares its box with block 2: making the box a background would hide the words.
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1), Container::new(400.0, 0.0, 300.0, 2)];
        assert_eq!(toggle_background(&mut boxes, 1..2), BackgroundChange::NeedsOwnBox);
        assert!(boxes.iter().all(|c| !c.background), "nothing changed");
    }

    #[test]
    fn a_block_in_no_box_changes_nothing() {
        let mut boxes = vec![Container::new(0.0, 0.0, 300.0, 1)];
        assert_eq!(toggle_background(&mut boxes, 9..10), BackgroundChange::NoBox);
        assert!(!boxes[0].background);
    }

    #[test]
    fn a_block_knows_which_box_it_is_in() {
        let boxes = vec![Container::new(0.0, 0.0, 400.0, 2), Container::new(420.0, 0.0, 200.0, 3)];
        assert_eq!(place(&boxes, 0), Some((0, 0)));
        assert_eq!(place(&boxes, 1), Some((0, 1)));
        assert_eq!(place(&boxes, 2), Some((1, 0)));
        assert_eq!(place(&boxes, 4), Some((1, 2)));
        assert_eq!(place(&boxes, 5), None, "there is no sixth block");
        assert_eq!(blocks_of(&boxes, 0), 0..2);
        assert_eq!(blocks_of(&boxes, 1), 2..5);
        assert_eq!(blocks_of(&boxes, 9), 5..5);
    }
}
