//! Search as the window makes it, away from its own thread. All the asking of the store is in
//! [`SearchAsk::find`]; when it is made and which answer is shown is for the window.

use notecraft_store::search::Ranked;
use std::path::PathBuf;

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
