//! Search as the window makes it, away from its own thread. All the asking of the store is in
//! [`SearchAsk::find`]; when it is made and which answer is shown is for the window.

use crate::changed::{Changed, WATCHED};
use notecraft_store::search::{Changes, Ranked};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// What the search of all notebooks knows, and the folders that changed since: a letter typed
/// when nothing did asks the disk for nothing.
#[derive(Clone, Default)]
pub struct Feed {
    index: Arc<Mutex<Changes>>,
    /// Apart from the index, which is held for as long as a search takes.
    changed: Arc<Mutex<Changed>>,
}

impl Feed {
    /// Notes folders that changed; none named means that anything may have.
    pub fn note(&self, folders: &[PathBuf]) {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner).note(folders);
    }

    /// What was noted since the last search.
    #[cfg(test)]
    pub fn noted(&self) -> Option<Vec<PathBuf>> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn ranked(&self, ask: &SearchAsk) -> Vec<Ranked> {
        let mut index = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        // Taken with the index held, so no later search goes by it before this one has.
        let changed = self.changed.lock().unwrap_or_else(PoisonError::into_inner).take();
        let changed = match changed {
            None => Vec::new(),
            Some(folders) if folders.is_empty() => std::iter::once(&ask.root).chain(&ask.elsewhere).cloned().collect(),
            Some(folders) => folders,
        };
        index.ranked(&ask.root, &ask.elsewhere, &ask.words, ask.limit, &changed)
    }

    /// How many pages the last search looked at on disk.
    #[cfg(test)]
    pub(crate) fn checked(&self) -> usize {
        self.index.lock().unwrap_or_else(PoisonError::into_inner).checked
    }
}

/// One search, with all it needs to be made away from the window's thread.
#[derive(Clone)]
pub struct SearchAsk {
    pub words: String,
    pub limit: usize,
    /// The page or folder looked in. `None` inside is a place that is not there any more.
    pub scope: Option<Option<PathBuf>>,
    pub root: PathBuf,
    pub elsewhere: Vec<PathBuf>,
    /// Whether recordings are searched too (issue #550).
    pub spoken: bool,
    pub newest_first: bool,
    pub feed: Feed,
}

#[derive(Default)]
pub struct SearchFound {
    pub hits: Vec<Ranked>,
    pub spoken: notecraft_store::spoken::Found,
}

impl SearchAsk {
    /// What `search.query` and `search.spoken` give: the engine itself stays with the window.
    pub fn find(self) -> SearchFound {
        use notecraft_store::{search, spoken};
        let mut found = match &self.scope {
            Some(None) => return SearchFound::default(),
            Some(Some(scope)) => SearchFound { hits: search::ranked_under(scope, &self.words, self.limit), ..Default::default() },
            None if WATCHED => SearchFound { hits: self.feed.ranked(&self), ..Default::default() },
            None => SearchFound { hits: search::ranked(&self.root, &self.elsewhere, &self.words, self.limit), ..Default::default() },
        };
        if self.spoken {
            found.spoken = match self.scope.flatten() {
                Some(scope) => spoken::search([scope], &self.words, self.limit),
                None => {
                    let roots = notecraft_store::tree::child_dirs(&self.root).into_iter().chain(self.elsewhere);
                    spoken::search(roots, &self.words, self.limit)
                }
            };
        }
        if self.newest_first {
            // When each was changed, as Recent Edits reads it: the stamp the page keeps, which a
            // sync tool copying the folder does not move, else its file's time.
            found.hits.sort_by_cached_key(|hit| std::cmp::Reverse(notecraft_store::recent::changed_at(&hit.path).unwrap_or(i64::MIN)));
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_store::testing::TempDir;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    /// Writes a page as if a while ago: one just written is always looked at again.
    fn write(page: &Path, words: &str) {
        std::fs::create_dir_all(page).expect("page folder");
        let file = page.join("index.md");
        std::fs::write(&file, format!("# Page\n\n{words}\n")).expect("page");
        let old = SystemTime::now() - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&file).and_then(|f| f.set_modified(old)).expect("time");
    }

    // Elsewhere nobody says what changed, and every search looks at each page.
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    #[test]
    fn a_letter_typed_when_nothing_changed_looks_at_no_page() {
        let t = TempDir::new("search-feed");
        let pages: Vec<PathBuf> = (0..5).map(|n| t.path().join(format!("book/section/page-{n}"))).collect();
        for page in &pages {
            write(page, "early words");
        }
        let feed = Feed::default();
        let find = |words: &str| {
            let ask = SearchAsk {
                words: words.into(),
                limit: 50,
                scope: None,
                root: t.path().to_path_buf(),
                elsewhere: Vec::new(),
                spoken: false,
                newest_first: false,
                feed: feed.clone(),
            };
            (ask.find().hits.len(), feed.checked())
        };
        assert_eq!(find("early"), (5, 5));
        assert_eq!(find("words"), (5, 0), "nothing changed");
        write(&pages[2], "later addition to it");
        feed.note(std::slice::from_ref(&pages[2]));
        assert_eq!(find("later"), (1, 1), "only the page that changed");
        assert_eq!(find("early"), (4, 0));
        feed.note(&[]);
        assert_eq!(find("early"), (4, 5), "every page, when anything may have changed");
    }
}
