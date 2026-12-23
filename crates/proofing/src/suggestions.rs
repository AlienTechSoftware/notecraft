//! The pane can poll for its selected word. A menu that needs the answer
//! immediately can still use the same result through `suggest`.

#[cfg(not(target_arch = "wasm32"))]
use super::{Checker, Engine};
use super::{Proofer, TextKey, text_key};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Suggestions {
    ready: HashMap<TextKey, Vec<String>>,
    bytes: usize,
    #[cfg(not(target_arch = "wasm32"))]
    pending: Option<(TextKey, std::thread::JoinHandle<Vec<String>>)>,
}

impl Suggestions {
    fn remember(&mut self, key: TextKey, mut choices: Vec<String>) {
        choices.dedup();
        choices.retain(|s| text_key(s) != key);
        // Keep at least the current selection across frames.
        let bytes = 112 + choices.capacity() * size_of::<String>() + choices.iter().map(String::capacity).sum::<usize>();
        if self.bytes + bytes > 256 * 1024 {
            self.ready.clear();
            self.bytes = 0;
        }
        self.bytes += bytes;
        self.ready.insert(key, choices);
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn finish(&mut self) {
        if let Some((word, worker)) = self.pending.take()
            && let Ok(choices) = worker.join()
        {
            self.remember(word, choices);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Suggestions {
    fn drop(&mut self) {
        // Do not leave a word from a locked section in a detached worker.
        if let Some((_, worker)) = self.pending.take() {
            let _ = worker.join();
        }
    }
}

impl Proofer {
    /// Request only the visible word. While the result is pending, repaint
    /// and poll again with the current selection. No queue of skipped words.
    /// Web, native platform checkers and custom engines answer inline.
    pub fn poll_suggestions(&self, word: &str, max: usize) -> Option<Vec<String>> {
        #[cfg(not(target_arch = "wasm32"))]
        if max > 0
            && let Some(Checker::Dictionary(dictionary)) = &self.engine
        {
            let key = text_key(word);
            let mut suggestions = self.suggestions.borrow_mut();
            if let Some(found) = suggestions.ready.get(&key) {
                return Some(found.iter().take(max).cloned().collect());
            }
            if let Some((_, worker)) = &suggestions.pending {
                if !worker.is_finished() {
                    return None;
                }
                suggestions.finish();
                if let Some(found) = suggestions.ready.get(&key) {
                    return Some(found.iter().take(max).cloned().collect());
                }
            }
            let dictionary = dictionary.clone();
            let selected = word.to_string();
            if let Ok(worker) = std::thread::Builder::new().spawn(move || dictionary.suggest(&selected)) {
                self.count_suggestion();
                suggestions.pending = Some((key, worker));
                return None;
            }
        }
        Some(self.suggest(word, max))
    }

    fn count_suggestion(&self) {
        self.work.update(|mut work| {
            work.suggestions += 1;
            work
        });
    }

    /// Words `word` may have been meant to be, best first, at most `max`.
    pub fn suggest(&self, word: &str, max: usize) -> Vec<String> {
        let Some(engine) = &self.engine else { return Vec::new() };
        if max == 0 {
            return Vec::new();
        }
        let key = text_key(word);
        let mut suggestions = self.suggestions.borrow_mut();
        #[cfg(not(target_arch = "wasm32"))]
        if suggestions.pending.as_ref().is_some_and(|(selected, _)| *selected == key) {
            suggestions.finish();
        }
        if !suggestions.ready.contains_key(&key) {
            self.count_suggestion();
            suggestions.remember(key, engine.as_engine().suggest(word));
        }
        suggestions.ready.get(&key).into_iter().flatten().take(max).cloned().collect()
    }
}
