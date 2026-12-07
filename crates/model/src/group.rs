//! Groups: things on a page that are picked up, moved and let go of as one (#738).
//!
//! A box and the ink drawn on it, or the letters of a word written stroke by stroke, belong
//! together. Grouped, picking up any one of them picks up the rest, so they cannot be pulled
//! apart by accident. A group is a number kept on each member, boxes and strokes alike; 0 is no
//! group. The number means nothing beyond "the same as the others": it is not shown, and a page
//! numbers its groups as it likes.

use std::collections::HashSet;

/// What a selection becomes once every group it touches is taken whole: the boxes and strokes
/// picked, and every other box and stroke that shares a group with any of them. `box_groups` and
/// `stroke_groups` give each box's and each stroke's group, by its place on the page. Both
/// lists come back sorted, without repeats; a place past the end of the page is dropped.
pub fn expand(box_groups: &[u32], stroke_groups: &[u32], boxes: &[usize], strokes: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let touched: HashSet<u32> = boxes
        .iter()
        .filter_map(|&i| box_groups.get(i))
        .chain(strokes.iter().filter_map(|&i| stroke_groups.get(i)))
        .copied()
        .filter(|&g| g != 0)
        .collect();
    let whole = |groups: &[u32], picked: &[usize]| -> Vec<usize> {
        let picked: HashSet<usize> = picked.iter().copied().collect();
        groups.iter().enumerate().filter_map(|(i, g)| (picked.contains(&i) || touched.contains(g)).then_some(i)).collect()
    };
    (whole(box_groups, boxes), whole(stroke_groups, strokes))
}

/// A group number no box or stroke on the page has yet.
pub fn fresh(box_groups: &[u32], stroke_groups: &[u32]) -> u32 {
    let groups = || box_groups.iter().chain(stroke_groups).copied();
    let max = groups().max().unwrap_or_default();
    if let Some(next) = max.checked_add(1) {
        return next;
    }
    let occupied: HashSet<_> = groups().collect();
    (1..u32::MAX).find(|g| !occupied.contains(g)).unwrap_or(0)
}

/// Whether grouping these would make a group worth having: two things or more.
pub fn can_group(boxes: usize, strokes: usize) -> bool {
    boxes + strokes >= 2
}

/// Whether any of the picked boxes or strokes is in a group, so Ungroup has something to do.
pub fn any_grouped(box_groups: &[u32], stroke_groups: &[u32], boxes: &[usize], strokes: &[usize]) -> bool {
    boxes.iter().filter_map(|&i| box_groups.get(i)).chain(strokes.iter().filter_map(|&i| stroke_groups.get(i))).any(|&g| g != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_one_member_takes_the_whole_group_boxes_and_strokes_alike() {
        // Boxes 0 and 2 and strokes 1 and 3 are group 4; box 1 and stroke 0 are on their own.
        let (boxes, strokes) = (vec![4, 0, 4], vec![0, 4, 7, 4]);
        assert_eq!(expand(&boxes, &strokes, &[2], &[]), (vec![0, 2], vec![1, 3]), "a box brings its group's ink");
        assert_eq!(expand(&boxes, &strokes, &[], &[3]), (vec![0, 2], vec![1, 3]), "and a stroke its group's boxes");
        assert_eq!(expand(&boxes, &strokes, &[1], &[0]), (vec![1], vec![0]), "things in no group stay as picked");
        assert_eq!(expand(&boxes, &strokes, &[1], &[2]), (vec![1], vec![2]), "a group of one stroke is that stroke");
    }

    #[test]
    fn two_groups_picked_are_both_taken_and_nothing_is_counted_twice() {
        let (boxes, strokes) = (vec![1, 2, 1], vec![2, 1, 2, 1]);
        assert_eq!(expand(&boxes, &strokes, &[0, 0, 1], &[]), (vec![0, 1, 2], vec![0, 1, 2, 3]));
    }

    #[test]
    fn a_place_past_the_end_of_the_page_is_dropped() {
        assert_eq!(expand(&[0], &[0], &[0, 5], &[9]), (vec![0], vec![]));
        assert_eq!(expand(&[], &[], &[], &[]), (vec![], vec![]));
    }

    #[test]
    fn a_fresh_group_is_one_no_one_has_yet() {
        assert_eq!(fresh(&[], &[]), 1);
        assert_eq!(fresh(&[0, 3], &[5, 0]), 6);
        assert_eq!(fresh(&[u32::MAX, 1], &[2]), 3, "does not reuse an occupied group on overflow");
    }

    #[test]
    fn group_and_ungroup_are_offered_only_when_they_would_do_something() {
        assert!(!can_group(1, 0) && !can_group(0, 1) && !can_group(0, 0));
        assert!(can_group(2, 0) && can_group(1, 1) && can_group(0, 2));
        assert!(any_grouped(&[0, 2], &[0], &[1], &[]));
        assert!(!any_grouped(&[0, 2], &[0], &[0], &[0]));
    }
}
