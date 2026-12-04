//! Dropping points that a line does not need (Ramer, Douglas and Peucker).

/// The longest run looked at as one. The method takes time in the square of a run's length for
/// the worst line, so a long line is worked through in runs; the cost is one point kept per run.
const RUN: usize = 512;

/// Which points of a line to keep so that every dropped one lies within `tolerance` of what is
/// left. The first and last are always kept. Each point has three coordinates, so a caller can
/// weigh pressure beside place; a flat line passes 0 as the third.
pub fn keep(points: &[[f32; 3]], tolerance: f32) -> Vec<bool> {
    let mut keep = vec![false; points.len()];
    let Some(last) = points.len().checked_sub(1) else { return keep };
    let ends: Vec<usize> = (0..last).step_by(RUN).chain([last]).collect();
    for end in &ends {
        if let Some(k) = keep.get_mut(*end) {
            *k = true;
        }
    }
    let mut stack: Vec<(usize, usize)> = ends.iter().zip(ends.iter().skip(1)).map(|(a, b)| (*a, *b)).collect();
    while let Some((a, b)) = stack.pop() {
        let (Some(from), Some(to)) = (points.get(a), points.get(b)) else { continue };
        let along: [f32; 3] = std::array::from_fn(|i| to[i] - from[i]);
        let length: f32 = along.iter().map(|v| v * v).sum();
        let mut far = (tolerance.max(0.0), None);
        for (i, p) in points.iter().enumerate().take(b).skip(a + 1) {
            let off: [f32; 3] = std::array::from_fn(|k| p[k] - from[k]);
            let dot: f32 = off.iter().zip(along).map(|(o, d)| o * d).sum();
            let t = if length > 0.0 { (dot / length).clamp(0.0, 1.0) } else { 0.0 };
            let distance = off.iter().zip(along).map(|(o, d)| (o - t * d).powi(2)).sum::<f32>().sqrt();
            if distance > far.0 {
                far = (distance, Some(i));
            }
        }
        if let Some(i) = far.1 {
            if let Some(k) = keep.get_mut(i) {
                *k = true;
            }
            stack.push((a, i));
            stack.push((i, b));
        }
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_run_keeps_its_ends_and_a_corner_keeps_the_corner() {
        let line = [[0.0, 0.0, 0.0], [1.0, 0.01, 0.0], [2.0, 0.0, 0.0], [2.0, 2.0, 0.0]];
        assert_eq!(keep(&line, 0.1), vec![true, false, true, true]);
    }

    #[test]
    fn the_third_coordinate_counts() {
        let line = [[0.0, 0.0, 1.0], [1.0, 0.0, 5.0], [2.0, 0.0, 1.0]];
        assert_eq!(keep(&line, 0.5), vec![true, true, true]);
    }

    #[test]
    fn a_very_long_jagged_line_is_not_slow() {
        let line: Vec<[f32; 3]> = (0..20_000).map(|i| [i as f32, (i % 2) as f32 * 3.0, 0.0]).collect();
        assert!(keep(&line, 0.1).iter().all(|k| *k));
    }

    #[test]
    fn short_lines_are_left_alone() {
        assert!(keep(&[], 1.0).is_empty());
        assert_eq!(keep(&[[0.0; 3]], 1.0), vec![true]);
    }
}
