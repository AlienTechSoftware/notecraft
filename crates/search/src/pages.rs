//! BM25 over independently replaceable pages. Postings are ordered by page and
//! piece so a query can finish a page before moving on to the next one.
use super::{B, K1, token_ranges};
use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BinaryHeap, HashMap};
use std::sync::Arc;

/// Term counts for one page, prepared independently of the rest of the index.
pub struct PageTerms(Vec<HashMap<String, u32>>);

impl PageTerms {
    pub fn new<'a>(pieces: impl Iterator<Item = &'a str>) -> Self {
        Self(
            pieces
                .map(|text| {
                    let mut counts = HashMap::new();
                    for (_, word) in token_ranges(text) {
                        *counts.entry(word).or_default() += 1;
                    }
                    counts
                })
                .collect(),
        )
    }
}

struct Piece {
    length: usize,
    // Share the dictionary spelling. These keys let an edit remove just its own postings.
    words: Box<[Arc<str>]>,
}

type Positions = BTreeMap<(usize, usize), u32>;

/// Page numbers are stable across edits. The caller supplies current display order at query time.
#[derive(Default)]
pub struct PageIndex {
    pages: HashMap<usize, Vec<Piece>>,
    postings: HashMap<Arc<str>, Positions>,
    units: usize,
    total: usize,
    entries: usize,
    spelling_bytes: usize,
}

impl PageIndex {
    /// Remove a page and any words that occurred only there.
    pub fn remove(&mut self, page: usize) {
        let Some(pieces) = self.pages.remove(&page) else { return };
        self.units -= pieces.len();
        for (i, piece) in pieces.into_iter().enumerate() {
            self.total -= piece.length;
            self.entries -= piece.words.len();
            for word in piece.words {
                if let Some(list) = self.postings.get_mut(&word) {
                    list.remove(&(page, i));
                    if list.is_empty() {
                        self.spelling_bytes -= word.len();
                        self.postings.remove(&word);
                    }
                }
            }
        }
    }

    /// Replace all units of a single page, including the corpus statistics used by BM25.
    pub fn replace(&mut self, page: usize, terms: PageTerms) {
        self.remove(page);
        let mut pieces = Vec::with_capacity(terms.0.len());
        self.units += terms.0.len();
        for (i, counts) in terms.0.into_iter().enumerate() {
            let mut length = 0;
            let mut words = Vec::with_capacity(counts.len());
            for (word, count) in counts {
                let key = match self.postings.get_key_value(word.as_str()) {
                    Some((key, _)) => Arc::clone(key),
                    None => {
                        self.spelling_bytes += word.len();
                        Arc::from(word)
                    }
                };
                self.postings.entry(Arc::clone(&key)).or_default().insert((page, i), count);
                words.push(key);
                length += count as usize;
            }
            self.total += length;
            self.entries += words.len();
            pieces.push(Piece { length, words: words.into_boxed_slice() });
        }
        self.pages.insert(page, pieces);
    }

    /// Approximate retained bytes on a 64-bit host, including tree nodes and shared spellings.
    pub fn estimated_bytes(&self) -> usize {
        self.pages.capacity() * 40
            + self.units * 32
            + self.entries * 56
            + self.postings.capacity() * 56
            + self.postings.len() * 272
            + self.spelling_bytes
    }

    /// Best piece per page that contains all the sorted, distinct query words.
    /// The result holds (page number, piece number, score). Ties follow display order.
    pub fn best(&self, words: &[String], limit: usize, order: impl Fn(usize) -> usize) -> Vec<(usize, usize, f64)> {
        if limit == 0 || self.units == 0 || words.is_empty() {
            return Vec::new();
        }
        let n = self.units as f64;
        let average = (self.total as f64 / n).max(f64::MIN_POSITIVE);
        let mut cursors = Vec::new();
        let mut pending = BinaryHeap::new();
        for (word, term) in words.iter().enumerate() {
            let Some(list) = self.postings.get(term.as_str()) else { return Vec::new() };
            let df = list.len() as f64;
            let idf = ((n - df + 0.5) / (df + 0.5) + 1.0).ln();
            let mut positions = list.iter();
            if let Some((&position, &tf)) = positions.next() {
                pending.push(Reverse((position, word, tf)));
            }
            cursors.push((positions, idf, None));
        }
        // Merge in (page, piece, word) order. Adding contributions in query word order
        // keeps even the last bit of the score the same as in the flat index.
        let mut winners = BinaryHeap::new();
        let mut matched = 0;
        let mut score = 0.0;
        let mut best = None;
        while let Some(Reverse(((page, piece), word, tf))) = pending.pop() {
            let (positions, idf, last_page) = &mut cursors[word];
            if last_page.replace(page) != Some(page) {
                matched += 1;
            }
            if let Some((&position, &next_tf)) = positions.next() {
                pending.push(Reverse((position, word, next_tf)));
            }
            let tf = f64::from(tf);
            let length = self.pages[&page][piece].length as f64;
            let norm = K1 * (1.0 - B + B * length / average);
            score += *idf * tf * (K1 + 1.0) / (tf + norm);
            let next = pending.peek().map(|Reverse((pos, _, _))| *pos);
            if next == Some((page, piece)) {
                continue;
            }
            if best.is_none_or(|(_, high)| score > high) {
                best = Some((piece, score));
            }
            score = 0.0;
            if next.is_some_and(|(p, _)| p == page) {
                continue;
            }
            if let Some((piece, score)) = best.take()
                && matched == words.len()
            {
                let hit = Winner { page, piece, score, order: order(page) };
                if winners.len() < limit {
                    winners.push(hit);
                } else if let Some(mut worst) = winners.peek_mut()
                    && hit < *worst
                {
                    *worst = hit;
                }
            }
            matched = 0;
        }
        winners.into_sorted_vec().into_iter().map(|w| (w.page, w.piece, w.score)).collect()
    }
}

// The worst hit sits at the top, ready to be replaced.
struct Winner {
    page: usize,
    piece: usize,
    order: usize,
    score: f64,
}

impl Ord for Winner {
    fn cmp(&self, other: &Self) -> Ordering {
        other.score.total_cmp(&self.score).then(self.order.cmp(&other.order)).then(self.page.cmp(&other.page))
    }
}

impl PartialOrd for Winner {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Winner {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Winner {}
