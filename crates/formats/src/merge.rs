//! Merges two versions of a page that both started from the same one, block by block.
//!
//! The page being written in and the page on disk can both have moved on from the version
//! that was last read: a synced folder, another window or another person changed it. When they
//! changed different blocks there is nothing to ask about, and this says which block to take
//! from which side. When both changed the same block it says so by returning `None`; it never
//! guesses and never drops words.
//!
//! It works on keys, one per block, so the caller decides what makes two blocks the same.

use std::ops::Range;

/// The largest comparison made, in pairs of blocks, after the parts that did not change are
/// left out. A bigger one is treated as a conflict instead of holding up the window.
const MAX_PAIRS: usize = 4_000_000;

/// Which version a merged block is taken from, and where it stands there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ours(usize),
    Theirs(usize),
}

/// One block of the merged page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pick {
    pub from: Side,
    /// The block of our version this one stands for, so a caret can follow it.
    pub ours: Option<usize>,
}

/// The merged page as picks from the two versions, or `None` when both changed the same place.
/// Blocks both sides added in one place are all kept, theirs first.
pub fn merge<T: PartialEq>(base: &[T], ours: &[T], theirs: &[T]) -> Option<Vec<Pick>> {
    let mut our_changes = changes(base, ours)?.into_iter().peekable();
    let mut their_changes = changes(base, theirs)?.into_iter().peekable();
    let mut out = Vec::with_capacity(ours.len().max(theirs.len()));
    // How far the merged page has come, in the base and in our version.
    let (mut b, mut o) = (0, 0);
    loop {
        let ours_next = match (our_changes.peek(), their_changes.peek()) {
            (None, None) => break,
            (Some(a), Some(t)) if a.base == t.base && ours[a.new.clone()] == theirs[t.new.clone()] => {
                // Both did the same: once is enough.
                their_changes.next();
                true
            }
            // Where both added blocks, theirs come first.
            (Some(a), Some(t)) => (a.base.start, a.base.end) < (t.base.start, t.base.end),
            (ours_left, _) => ours_left.is_some(),
        };
        let change = if ours_next { our_changes.next()? } else { their_changes.next()? };
        // It starts before the other side's last change ends: both changed the same blocks.
        let untouched = change.base.start.checked_sub(b)?;
        out.extend((o..o + untouched).map(|at| Pick { from: Side::Ours(at), ours: Some(at) }));
        o += untouched;
        b = change.base.end;
        if ours_next {
            out.extend(change.new.clone().map(|at| Pick { from: Side::Ours(at), ours: Some(at) }));
            o = change.new.end;
        } else {
            // A block rewritten in place is still the block it was.
            let rewritten = change.base.len() == 1 && change.new.len() == 1;
            out.extend(change.new.clone().map(|at| Pick { from: Side::Theirs(at), ours: rewritten.then_some(o) }));
            o += change.base.len();
        }
    }
    out.extend((o..ours.len()).map(|at| Pick { from: Side::Ours(at), ours: Some(at) }));
    Some(out)
}

/// Blocks of the base that one side replaced: with nothing when they were removed, and an empty
/// place in the base when blocks were only added.
struct Change {
    base: Range<usize>,
    new: Range<usize>,
}

/// What `other` changed, in order. As many blocks as there were, in the same place, are blocks
/// rewritten one by one.
fn changes<T: PartialEq>(base: &[T], other: &[T]) -> Option<Vec<Change>> {
    let mut out = Vec::new();
    let (mut b, mut n) = (0, 0);
    let kept = matches(base, other)?.into_iter().enumerate().filter_map(|(at, found)| Some((at, found?)));
    for (b_end, n_end) in kept.chain([(base.len(), other.len())]) {
        if b_end - b == n_end - n {
            out.extend((0..b_end - b).map(|i| Change { base: b + i..b + i + 1, new: n + i..n + i + 1 }));
        } else {
            out.push(Change { base: b..b_end, new: n..n_end });
        }
        (b, n) = (b_end + 1, n_end + 1);
    }
    Some(out)
}

/// For each block of `base`, where it is in `other`: the longest run of blocks they share, in
/// order. `None` when the two are too large to compare.
fn matches<T: PartialEq>(base: &[T], other: &[T]) -> Option<Vec<Option<usize>>> {
    let mut found = vec![None; base.len()];
    let head = base.iter().zip(other).take_while(|(a, b)| a == b).count();
    let tail = base[head..].iter().rev().zip(other[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    for (i, at) in found.iter_mut().enumerate().take(head) {
        *at = Some(i);
    }
    for i in 0..tail {
        found[base.len() - 1 - i] = Some(other.len() - 1 - i);
    }
    let (a, b) = (&base[head..base.len() - tail], &other[head..other.len() - tail]);
    if a.len().checked_mul(b.len()).is_none_or(|pairs| pairs > MAX_PAIRS) {
        return None;
    }
    // longest[i][j]: how many blocks `a[i..]` and `b[j..]` share.
    let width = b.len() + 1;
    let mut longest = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * width + j] =
                if a[i] == b[j] { longest[(i + 1) * width + j + 1] + 1 } else { longest[(i + 1) * width + j].max(longest[i * width + j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            found[head + i] = Some(head + j);
            (i, j) = (i + 1, j + 1);
        } else if longest[(i + 1) * width + j] >= longest[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each letter is a block.
    fn merged(base: &str, ours: &str, theirs: &str) -> Option<String> {
        let [base, ours, theirs] = [base, ours, theirs].map(|s| s.chars().collect::<Vec<_>>());
        let picks = merge(&base, &ours, &theirs)?;
        Some(
            picks
                .iter()
                .map(|p| match p.from {
                    Side::Ours(i) => ours[i],
                    Side::Theirs(i) => theirs[i],
                })
                .collect(),
        )
    }

    #[test]
    fn changes_to_different_blocks_are_all_kept() {
        for (base, ours, theirs, want) in [
            ("abc", "abc", "abc", "abc"),
            ("abc", "Xbc", "abc", "Xbc"),
            ("abc", "abc", "abY", "abY"),
            ("abc", "Xbc", "abY", "XbY"),
            ("abc", "Xbc", "aYc", "XYc"),
            ("abc", "abcX", "Yabc", "YabcX"),
            ("abc", "ac", "abcY", "acY"),
            ("abc", "abX", "abcY", "abXY"),
            ("abc", "abcX", "abY", "abYX"),
            ("abc", "Xbc", "Xbc", "Xbc"),
            ("ab", "aX", "YZb", "YZX"),
            ("ab", "Xb", "aYZ", "XYZ"),
            ("abc", "XYc", "abc", "XYc"),
            ("abc", "XYc", "aZbc", "XZYc"),
            ("", "X", "", "X"),
        ] {
            assert_eq!(merged(base, ours, theirs).as_deref(), Some(want), "{base} -> {ours} and {theirs}");
        }
    }

    #[test]
    fn blocks_added_in_the_same_place_are_both_kept() {
        assert_eq!(merged("abc", "abcX", "abcY").as_deref(), Some("abcYX"));
        assert_eq!(merged("", "X", "Y").as_deref(), Some("YX"));
    }

    #[test]
    fn the_same_block_changed_twice_is_a_conflict() {
        for (base, ours, theirs) in [("abc", "aXc", "aYc"), ("abc", "ac", "aYc"), ("abc", "aXc", "ac"), ("a", "X", "Y")] {
            assert_eq!(merged(base, ours, theirs), None, "{base} -> {ours} and {theirs}");
        }
    }

    /// Every way to change a short page twice: whatever one side added is in the merged page, and
    /// a block neither side touched stays.
    #[test]
    fn no_added_block_is_ever_lost() {
        let versions = |new: [char; 2]| {
            let mut all = vec![String::new()];
            for _ in 0..4 {
                let longer: Vec<_> = all.iter().flat_map(|s| ['a', 'b', 'c', new[0], new[1]].map(|c| format!("{s}{c}"))).collect();
                all.extend(longer);
                all.sort();
                all.dedup();
            }
            all.retain(|s| {
                let mut seen = s.chars().collect::<Vec<_>>();
                let old: String = seen.iter().filter(|c| "abc".contains(**c)).collect();
                seen.sort_unstable();
                seen.dedup();
                seen.len() == s.chars().count() && ["", "a", "b", "c", "ab", "ac", "bc", "abc"].contains(&old.as_str())
            });
            all
        };
        let mut kept = 0;
        for ours in versions(['X', 'Z']) {
            for theirs in versions(['Y', 'W']) {
                let Some(out) = merged("abc", &ours, &theirs) else { continue };
                kept += 1;
                for c in ours.chars().chain(theirs.chars()).filter(|c| !"abc".contains(*c)) {
                    assert_eq!(out.matches(c).count(), 1, "{ours} and {theirs} gave {out}");
                }
                for c in "abc".chars().filter(|c| ours.contains(*c) && theirs.contains(*c)) {
                    assert_eq!(out.matches(c).count(), 1, "{ours} and {theirs} gave {out}");
                }
                assert!(merged("abc", &theirs, &ours).is_some(), "both sides see a conflict, or neither: {ours} and {theirs}");
            }
        }
        assert!(kept > 1000, "only {kept} merged");
    }

    #[test]
    fn a_caret_can_follow_its_block() {
        let [base, ours, theirs] = ["abc", "abX", "Yabc"].map(|s| s.chars().collect::<Vec<_>>());
        let picks = merge(&base, &ours, &theirs).unwrap();
        assert_eq!(picks.iter().position(|p| p.ours == Some(2)), Some(3), "the block being written in moved down");
        assert_eq!(picks[3].from, Side::Ours(2));
    }

    #[test]
    fn pages_too_large_to_compare_are_a_conflict() {
        let ours: Vec<usize> = (0..3000).collect();
        let base: Vec<usize> = (10_000..13_000).collect();
        assert_eq!(merge(&base, &ours, &base), None);
    }
}
