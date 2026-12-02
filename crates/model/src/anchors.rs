//! Paragraphs a link or a note points at, by an id that stays with the paragraph (issues #530
//! and #522).
//!
//! Copy Link to Paragraph needs a name for one paragraph that still finds it after the page
//! around it changes: lines written above it, the page rearranged, the paragraph itself edited.
//! A block number does not survive the first of those, and the words alone do not survive the
//! last. So the page keeps, in its own metadata as it keeps table widths and justification, a
//! short id for each paragraph something points at, with where the paragraph was and a
//! fingerprint of its words:
//!
//! ```text
//! a1b2c3d4@3:9f2c41e07a35b6d1, 77e0ab12@8:03b1...
//! ```
//!
//! Nothing is written into the words, so the page reads the same to any other program, and both
//! page formats carry the same line.
//!
//! Two things keep an id on its paragraph:
//!
//! - **NoteCraft's own saves** ([`Anchors::follow`]): the blocks before and after the save are
//!   compared, paragraph by paragraph, so a paragraph that kept its words is found wherever it
//!   went, and one that was edited is the one that took its place among the others.
//! - **Changes made elsewhere** ([`Anchors::find`]): a page rearranged by another program is
//!   read with the paragraph whose words match the fingerprint, nearest the place it was.
//!
//! A paragraph that was deleted takes its id with it, and a link to it then says so.

/// How many paragraphs of one page keep an id. A page with more than this many links into it was
/// not linked by hand.
const MAX_ANCHORS: usize = 2000;

/// Above this many pairs of paragraphs the full comparison is not made: the paragraphs that
/// begin and end both pages alike are matched, and the rest by their words alone.
const MAX_COMPARE: usize = 4_000_000;

/// One paragraph with an id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anchor {
    /// The id a link names. Letters and digits only.
    pub id: String,
    /// Where the paragraph is among the page's blocks.
    pub block: usize,
    /// A fingerprint of its words: see [`print`].
    pub print: u64,
}

/// The paragraphs of a page that have ids.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anchors {
    list: Vec<Anchor>,
}

/// The fingerprint of a paragraph's words: case, and the spaces between the words, do not
/// count, so a paragraph made bold or reflowed is still the same paragraph.
pub fn print(text: &str) -> u64 {
    // FNV-1a: small, stable across versions and platforms, which a hash map's is not.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut gap = false;
    let mut started = false;
    for c in text.chars() {
        if c.is_whitespace() {
            gap = started;
            continue;
        }
        if gap {
            hash = (hash ^ u64::from(b' ')).wrapping_mul(0x0100_0000_01b3);
            gap = false;
        }
        started = true;
        for lower in c.to_lowercase() {
            let mut buf = [0u8; 4];
            for byte in lower.encode_utf8(&mut buf).bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    hash
}

/// Whether `id` can be an anchor's id: what [`Anchors::add`] makes and a link carries.
pub fn valid_id(id: &str) -> bool {
    (4..=32).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}

impl Anchors {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Anchor> {
        self.list.iter()
    }

    /// The id of the paragraph at `block`, if it has one.
    pub fn id_at(&self, block: usize) -> Option<&str> {
        self.list.iter().find(|a| a.block == block).map(|a| a.id.as_str())
    }

    /// The paragraph `id` names, among blocks whose fingerprints are `prints`: where it was, if
    /// the words there still match; else the nearest paragraph with its words; else, when the page
    /// has as many blocks as the place needs, where it was. `None` when the id is not on this page
    /// or the place is past the end.
    pub fn find(&self, id: &str, prints: &[u64]) -> Option<usize> {
        let anchor = self.list.iter().find(|a| a.id == id)?;
        if prints.get(anchor.block) == Some(&anchor.print) {
            return Some(anchor.block);
        }
        let nearest =
            prints.iter().enumerate().filter(|(_, p)| **p == anchor.print).min_by_key(|(at, _)| at.abs_diff(anchor.block)).map(|(at, _)| at);
        nearest.or_else(|| (anchor.block < prints.len()).then_some(anchor.block))
    }

    /// Gives the paragraph at `block`, with fingerprint `print`, an id, or returns the one it
    /// has. `fresh` makes a candidate id; one already on the page is not used twice. `None` when
    /// the page keeps no more ids.
    pub fn add(&mut self, block: usize, print: u64, mut fresh: impl FnMut() -> String) -> Option<String> {
        if let Some(id) = self.id_at(block) {
            return Some(id.to_string());
        }
        if self.list.len() >= MAX_ANCHORS {
            return None;
        }
        let id = (0..16).map(|_| fresh()).find(|id| valid_id(id) && !self.list.iter().any(|a| a.id == *id))?;
        self.list.push(Anchor { id: id.clone(), block, print });
        self.list.sort_by_key(|a| a.block);
        Some(id)
    }

    /// Takes the id off its paragraph. True when there was one.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|a| a.id != id);
        self.list.len() != before
    }

    /// The page was saved: its blocks had fingerprints `old` and have `new`. Each id moves with
    /// its paragraph; one whose paragraph was deleted goes. Returns the ids that went. The
    /// fingerprints are brought up to date, so an edited paragraph is known by its new words.
    pub fn follow(&mut self, old: &[u64], new: &[u64]) -> Vec<String> {
        let map = block_map(old, new);
        let mut gone = Vec::new();
        let mut kept = Vec::with_capacity(self.list.len());
        for mut anchor in std::mem::take(&mut self.list) {
            // Where the paragraph was before this save: its place, unless something outside
            // NoteCraft moved it since the id was written.
            let was = match self.list_find(&anchor, old) {
                Some(at) => at,
                None => {
                    gone.push(anchor.id);
                    continue;
                }
            };
            match map.get(was).copied().flatten() {
                Some(now) => {
                    anchor.block = now;
                    anchor.print = new[now];
                    if !kept.iter().any(|a: &Anchor| a.block == now) {
                        kept.push(anchor);
                    } else {
                        gone.push(anchor.id);
                    }
                }
                None => gone.push(anchor.id),
            }
        }
        kept.sort_by_key(|a| a.block);
        self.list = kept;
        gone
    }

    fn list_find(&self, anchor: &Anchor, prints: &[u64]) -> Option<usize> {
        let one = Anchors { list: vec![anchor.clone()] };
        one.find(&anchor.id, prints)
    }
}

/// For each block of `old`, where it is in `new`, or `None` when it was deleted.
///
/// Blocks with the same words are matched as the longest common run of the two lists, then a
/// block left over on both sides with the same words is a paragraph that moved. Between two matched
/// blocks, the old blocks still unmatched are paired in order with the new ones: that is a
/// paragraph edited in place. Old blocks left over when the new gap is shorter were deleted.
fn block_map(old: &[u64], new: &[u64]) -> Vec<Option<usize>> {
    let pairs = matched(old, new);
    let mut map = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    for &(o, n) in &pairs {
        map[o] = Some(n);
        taken[n] = true;
    }
    // Moves: the same words, unmatched on both sides, nearest first.
    for o in 0..old.len() {
        if map[o].is_some() {
            continue;
        }
        if let Some(n) = (0..new.len()).filter(|&n| !taken[n] && new[n] == old[o]).min_by_key(|&n| n.abs_diff(o)) {
            map[o] = Some(n);
            taken[n] = true;
        }
    }
    // Edits: between two blocks the comparison matched, what is left pairs up in order.
    let mut bounds: Vec<(usize, usize)> = pairs.clone();
    bounds.push((old.len(), new.len()));
    let (mut o, mut n) = (0usize, 0usize);
    for &(mo, mn) in &bounds {
        let left_old: Vec<usize> = (o..mo).filter(|&i| map[i].is_none()).collect();
        let left_new: Vec<usize> = (n..mn).filter(|&j| !taken[j]).collect();
        for (&i, &j) in left_old.iter().zip(&left_new) {
            map[i] = Some(j);
            taken[j] = true;
        }
        o = mo + 1;
        n = mn + 1;
    }
    map
}

/// The blocks of `new` that were written or changed since `old`: everything but the paragraphs that
/// kept their words, wherever they went. What Linked Notes ties to its source (issue #522).
pub fn written(old: &[u64], new: &[u64]) -> Vec<usize> {
    let mut same = vec![false; new.len()];
    for (o, n) in block_map(old, new).into_iter().enumerate() {
        if let Some(n) = n
            && old[o] == new[n]
        {
            same[n] = true;
        }
    }
    (0..new.len()).filter(|&n| !same[n]).collect()
}

/// The pairs `(old, new)` of blocks matched as equal, in order.
fn matched(old: &[u64], new: &[u64]) -> Vec<(usize, usize)> {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..].iter().rev().zip(new[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (mid_old, mid_new) = (&old[head..old.len() - tail], &new[head..new.len() - tail]);
    let mut pairs: Vec<(usize, usize)> = (0..head).map(|i| (i, i)).collect();
    if mid_old.len().saturating_mul(mid_new.len()) <= MAX_COMPARE {
        pairs.extend(lcs(mid_old, mid_new).into_iter().map(|(a, b)| (a + head, b + head)));
    } else {
        // Too many to compare every pair: a paragraph whose words appear once on each side is
        // matched, in order.
        let mut last = 0usize;
        for (i, p) in mid_old.iter().enumerate() {
            if mid_old.iter().filter(|q| *q == p).count() != 1 {
                continue;
            }
            let mut found = mid_new.iter().enumerate().filter(|(_, q)| *q == p);
            if let (Some((j, _)), None) = (found.next(), found.next())
                && j >= last
            {
                pairs.push((i + head, j + head));
                last = j + 1;
            }
        }
    }
    pairs.extend((0..tail).map(|k| (old.len() - tail + k, new.len() - tail + k)));
    pairs
}

/// The longest common subsequence of two lists, as index pairs.
fn lcs(a: &[u64], b: &[u64]) -> Vec<(usize, usize)> {
    let (n, m) = (a.len(), b.len());
    let mut table = vec![0u32; (n + 1) * (m + 1)];
    let at = |i: usize, j: usize| i * (m + 1) + j;
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[at(i, j)] = if a[i] == b[j] { table[at(i + 1, j + 1)] + 1 } else { table[at(i + 1, j)].max(table[at(i, j + 1)]) };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < n && j < m {
        if a[i] == b[j] {
            out.push((i, j));
            i += 1;
            j += 1;
        } else if table[at(i + 1, j)] >= table[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The line is `id@block:print`, comma separated. Front matter reads `#` as the start of a comment,
/// so the line has none.
/// Reads the line a page keeps. Anything that does not read is dropped: a page must open
/// whatever its metadata says, and the worst a lost id does is make a link say its paragraph is
/// gone.
pub fn parse(text: &str) -> Anchors {
    let mut list: Vec<Anchor> = Vec::new();
    for item in text.split(',') {
        let Some((id, rest)) = item.trim().split_once('@') else { continue };
        let Some((block, print)) = rest.split_once(':') else { continue };
        let (Ok(block), Ok(print)) = (block.trim().parse::<usize>(), u64::from_str_radix(print.trim(), 16)) else { continue };
        if valid_id(id) && !list.iter().any(|a| a.id == id) && list.len() < MAX_ANCHORS {
            list.push(Anchor { id: id.to_string(), block, print });
        }
    }
    list.sort_by_key(|a| a.block);
    Anchors { list }
}

/// The line a page keeps: see [`parse`].
pub fn write(anchors: &Anchors) -> String {
    anchors.list.iter().map(|a| format!("{}@{}:{:016x}", a.id, a.block, a.print)).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prints(words: &[&str]) -> Vec<u64> {
        words.iter().map(|w| print(w)).collect()
    }

    fn counter() -> impl FnMut() -> String {
        let mut n = 0u32;
        move || {
            n += 1;
            format!("id{n:04}")
        }
    }

    #[test]
    fn a_fingerprint_ignores_case_and_spacing_but_not_words() {
        assert_eq!(print("The  quick\nfox"), print("the quick fox"));
        assert_eq!(print("  lead"), print("lead"));
        assert_ne!(print("the quick fox"), print("the quick dog"));
        assert_ne!(print("ab c"), print("a bc"));
    }

    #[test]
    fn the_line_reads_back_and_junk_is_dropped() {
        let mut a = Anchors::default();
        let mut fresh = counter();
        let first = a.add(3, 0xabc, &mut fresh).expect("an id");
        let second = a.add(1, 0x12, &mut fresh).expect("an id");
        assert_eq!(a.add(3, 0xabc, &mut fresh).as_deref(), Some(first.as_str()), "one id per paragraph");
        let line = write(&a);
        assert_eq!(parse(&line), a);
        assert_eq!(a.id_at(1), Some(second.as_str()));
        let junky = format!("{line}, nonsense, x@y:z, bad!id@2:ff, {first}@9:01");
        assert_eq!(parse(&junky), a, "junk, a bad id and a repeated id are dropped");
    }

    #[test]
    fn an_id_survives_lines_written_above_and_the_paragraph_moving() {
        let before = prints(&["Title", "one", "two", "three"]);
        let mut a = Anchors::default();
        let id = a.add(2, before[2], counter()).expect("an id");
        // A line written above it.
        let after = prints(&["Title", "new line", "one", "two", "three"]);
        assert!(a.follow(&before, &after).is_empty());
        assert_eq!(a.find(&id, &after), Some(3));
        // The paragraph moved to the end.
        let moved = prints(&["Title", "new line", "one", "three", "two"]);
        a.follow(&after, &moved);
        assert_eq!(a.find(&id, &moved), Some(4));
    }

    #[test]
    fn an_edited_paragraph_keeps_its_id_and_a_deleted_one_takes_it_away() {
        let before = prints(&["one", "two", "three"]);
        let mut a = Anchors::default();
        let id = a.add(1, before[1], counter()).expect("an id");
        let edited = prints(&["one", "two, said better", "three"]);
        assert!(a.follow(&before, &edited).is_empty());
        assert_eq!(a.find(&id, &edited), Some(1), "edited in place");
        let gone = prints(&["one", "three"]);
        assert_eq!(a.follow(&edited, &gone), vec![id.clone()]);
        assert_eq!(a.find(&id, &gone), None);
    }

    #[test]
    fn a_page_rearranged_elsewhere_is_read_by_the_words() {
        let before = prints(&["one", "two", "three"]);
        let mut a = Anchors::default();
        let id = a.add(2, before[2], counter()).expect("an id");
        // Another program put two lines above it and did not touch the metadata.
        assert_eq!(a.find(&id, &prints(&["x", "y", "one", "two", "three"])), Some(4));
        // Its words changed too: the place is all that is left.
        assert_eq!(a.find(&id, &prints(&["one", "two", "other"])), Some(2));
        assert_eq!(a.find(&id, &prints(&["one"])), None, "past the end");
        assert_eq!(a.find("nosuch", &before), None);
    }

    #[test]
    fn what_was_written_is_the_new_and_the_edited_not_the_moved() {
        let old = prints(&["one", "two", "three"]);
        let new = prints(&["one", "added", "three", "two, edited", "two"]);
        assert_eq!(written(&old, &new), vec![1, 3]);
        assert!(written(&old, &old).is_empty());
    }

    #[test]
    fn a_long_page_is_followed_without_comparing_every_pair() {
        let old: Vec<u64> = (0..3000).collect();
        let mut new = old.clone();
        new.insert(10, 99_999);
        new.swap(1500, 2500);
        let mut a = Anchors::default();
        let id = a.add(2000, 2000, counter()).expect("an id");
        a.follow(&old, &new);
        assert_eq!(a.find(&id, &new), Some(2001));
    }
}
