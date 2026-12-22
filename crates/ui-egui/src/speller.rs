//! The spell checker, on a thread of its own: reading a dictionary takes half a second or more
//! on a slow computer, and finding what a word may have been meant to be a quarter of one.
//!
//! The thread makes the checker and keeps it, as the system's own may only be used on the thread
//! it was made on. In the browser, and where no thread can be had, the work is done in place.

use crate::spelling::{Found, Line, check_lines};
use notecraft_proofing::{Catalog, Personal, Proofer, Status};
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
// std's own Instant panics in the browser, which has no clock.
use web_time::Instant;

/// How many corrections are asked for.
const SUGGESTIONS: usize = 6;

/// All that is needed to make a checker.
#[derive(Clone)]
pub struct Opening {
    pub catalog: Catalog,
    pub tag: String,
    /// The person's own words. The window writes them down; the checker only knows them.
    pub personal: Vec<String>,
    pub ignored: Vec<String>,
}

impl Opening {
    fn open(self) -> (Proofer, Told) {
        let mut personal = Personal::default();
        for word in &self.personal {
            // With no file of its own there is nothing to fail.
            let _ = personal.add(word);
        }
        let (mut proofer, problem) = Proofer::open(&self.catalog, &self.tag, personal);
        for word in &self.ignored {
            proofer.ignore(word);
        }
        let told = Told::Opened { tag: proofer.tag().to_string(), status: proofer.status(), problem };
        (proofer, told)
    }
}

enum Ask {
    Ignore(String),
    Add(String),
    Check(u64, Vec<Line>),
    Suggest(String),
}

enum Told {
    Opened { tag: String, status: Status, problem: Option<String> },
    Checked(u64, Found),
    Suggested(String, Vec<String>),
}

fn answer(proofer: &mut Proofer, ask: Ask) -> Option<Told> {
    match ask {
        Ask::Ignore(word) => proofer.ignore(&word),
        Ask::Add(word) => {
            let _ = proofer.add(&word);
        }
        Ask::Check(number, lines) => return Some(Told::Checked(number, check_lines(&lines, proofer))),
        Ask::Suggest(word) => {
            let found = proofer.suggest(&word, SUGGESTIONS);
            return Some(Told::Suggested(word, found));
        }
    }
    None
}

/// Which of `waiting` to do next: a check before corrections, which take long, and of those the
/// word asked for last, which is the one looked at.
fn next(waiting: &mut VecDeque<Ask>) -> Option<Ask> {
    // Only the newest state of the page is of use.
    let newest = waiting.iter().filter_map(|ask| if let Ask::Check(number, _) = ask { Some(*number) } else { None }).max();
    waiting.retain(|ask| !matches!(ask, Ask::Check(number, _) if Some(*number) != newest));
    let first = waiting.iter().position(|ask| !matches!(ask, Ask::Suggest(_)));
    waiting.remove(first.unwrap_or(waiting.len().saturating_sub(1)))
}

fn work(opening: Opening, asks: Receiver<Ask>, tell: Sender<Told>) {
    let (mut proofer, opened) = opening.open();
    if tell.send(opened).is_err() {
        return;
    }
    let mut waiting = VecDeque::new();
    loop {
        if waiting.is_empty() {
            // The window has let this checker go.
            let Ok(ask) = asks.recv() else { return };
            waiting.push_back(ask);
        }
        waiting.extend(asks.try_iter());
        if let Some(told) = next(&mut waiting).and_then(|ask| answer(&mut proofer, ask))
            && tell.send(told).is_err()
        {
            return;
        }
    }
}

enum Way {
    Thread(Sender<Ask>, Receiver<Told>),
    Here(Box<Proofer>),
}

/// The checker as the window has it.
pub struct Speller {
    way: Way,
    /// The language found, what can be done for it, and why not when it cannot; once it is open.
    opened: Option<(String, Status, Option<String>)>,
    /// The number of the last check asked for, and whether it is still being made.
    asked: u64,
    checking: bool,
    found: Option<Found>,
    /// What each word may have been meant to be; `None` while it is looked for.
    suggested: HashMap<String, Option<Vec<String>>>,
}

impl Speller {
    pub fn open(opening: Opening) -> Speller {
        let (asks, asked) = channel();
        let (tell, told) = channel();
        let theirs = opening.clone();
        let threads = !cfg!(target_arch = "wasm32");
        let started = threads && std::thread::Builder::new().name("notecraft-spelling".into()).spawn(move || work(theirs, asked, tell)).is_ok();
        let (way, opened) = if started {
            (Way::Thread(asks, told), None)
        } else {
            let (proofer, opened) = opening.open();
            (Way::Here(Box::new(proofer)), Some(opened))
        };
        let mut speller = Speller { way, opened: None, asked: 0, checking: false, found: None, suggested: HashMap::new() };
        if let Some(opened) = opened {
            speller.hear(opened);
        }
        speller
    }

    pub fn opened(&self) -> Option<&(String, Status, Option<String>)> {
        self.opened.as_ref()
    }

    /// Whether the page is still being checked, or a word's corrections looked for.
    pub fn busy(&self) -> bool {
        self.checking || self.suggested.values().any(Option::is_none)
    }

    pub fn checking(&self) -> bool {
        self.checking
    }

    fn ask(&mut self, ask: Ask) {
        let told = match &mut self.way {
            Way::Thread(asks, _) => {
                if asks.send(ask).is_err() {
                    self.stopped();
                }
                None
            }
            Way::Here(proofer) => answer(proofer, ask),
        };
        if let Some(told) = told {
            self.hear(told);
        }
    }

    fn hear(&mut self, told: Told) {
        match told {
            Told::Opened { tag, status, problem } => {
                if let Some(problem) = &problem {
                    log::warn!("proofing: {problem}");
                }
                self.opened = Some((tag, status, problem));
            }
            // An answer about the page as it was before the last change says nothing of it now.
            Told::Checked(number, found) if number == self.asked => {
                self.checking = false;
                self.found = Some(found);
            }
            Told::Checked(..) => {}
            Told::Suggested(word, found) => {
                self.suggested.insert(word, Some(found));
            }
        }
    }

    /// The thread is gone, so nothing asked of it will be answered.
    fn stopped(&mut self) {
        self.checking = false;
        self.suggested.values_mut().for_each(|found| {
            found.get_or_insert_with(Vec::new);
        });
        self.opened.get_or_insert_with(|| (String::new(), Status::NoDictionary, Some("the spell checker stopped".into())));
    }

    /// Checks these lines, in place of any asked for before, waiting `wait` for the answer unless
    /// the checker is at something that takes longer.
    pub fn check(&mut self, lines: Vec<Line>, wait: Duration) {
        let free = !self.busy();
        self.asked += 1;
        self.checking = true;
        self.found = None;
        self.ask(Ask::Check(self.asked, lines));
        let until = Instant::now() + wait;
        while free && self.checking && self.hear_next(Some(until)) {}
    }

    /// Hears the next answer, waiting till `until`, or with `None` for as long as it takes. False
    /// when there was none.
    fn hear_next(&mut self, until: Option<Instant>) -> bool {
        let Way::Thread(_, told) = &self.way else { return false };
        let told = match until {
            Some(until) => told.recv_timeout(until.saturating_duration_since(Instant::now())),
            None => told.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match told {
            Ok(told) => self.hear(told),
            Err(RecvTimeoutError::Timeout) => return false,
            Err(RecvTimeoutError::Disconnected) => {
                self.stopped();
                return false;
            }
        }
        true
    }

    /// What the last check found, once: after that, and while it is made, `None`.
    pub fn take_found(&mut self) -> Option<Found> {
        while self.busy() && self.hear_next(Some(Instant::now())) {}
        self.found.take()
    }

    /// Waits until everything asked has been answered.
    pub fn finish(&mut self) {
        while self.busy() && self.hear_next(None) {}
    }

    /// What `word` may have been meant to be, best first; `None` while it is looked for.
    pub fn suggest(&mut self, word: &str) -> Option<&[String]> {
        if !self.suggested.contains_key(word) {
            self.suggested.insert(word.to_string(), None);
            self.ask(Ask::Suggest(word.to_string()));
        }
        self.suggested.get(word).and_then(|found| found.as_deref())
    }

    /// The same, waited for.
    pub fn suggest_now(&mut self, word: &str) -> Vec<String> {
        while self.suggest(word).is_none() && self.hear_next(None) {}
        self.suggest(word).map(<[String]>::to_vec).unwrap_or_default()
    }

    pub fn ignore(&mut self, word: &str) {
        self.ask(Ask::Ignore(word.to_string()));
    }

    pub fn add(&mut self, word: &str) {
        self.ask(Ask::Add(word.to_string()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use notecraft_formats::markdown::parse;
    use std::path::PathBuf;

    fn speller() -> Speller {
        let dicts = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../proofing/tests/fixtures/dicts");
        Speller::open(Opening { catalog: Catalog::scan(&[dicts]), tag: "en-US".into(), personal: Vec::new(), ignored: Vec::new() })
    }

    fn lines(text: &str) -> Vec<Line> {
        crate::spelling::lines(&parse(text), "")
    }

    fn words(found: Option<Found>) -> Option<Vec<String>> {
        found.map(|f| f.places.into_iter().map(|p| p.word).collect())
    }

    #[test]
    fn a_page_is_checked_and_its_words_are_corrected() {
        let mut s = speller();
        s.check(lines("teh lazy dog\n"), Duration::ZERO);
        s.finish();
        assert_eq!(s.opened().map(|(tag, status, _)| (tag.as_str(), status.clone())), Some(("en-US", Status::Checking { native: false })));
        assert_eq!(words(s.take_found()), Some(vec!["teh".to_string()]));
        assert_eq!(s.take_found(), None, "told once");
        assert!(s.suggest_now("teh").contains(&"the".to_string()));
        s.ignore("teh");
        s.check(lines("teh lazy dog\n"), Duration::ZERO);
        s.finish();
        assert_eq!(words(s.take_found()), Some(Vec::new()));
    }

    #[test]
    fn only_the_newest_state_of_a_page_is_answered_for() {
        let mut s = speller();
        for text in ["teh\n", "teh lazy\n", "lazy dogg\n"] {
            s.check(lines(text), Duration::ZERO);
        }
        s.finish();
        assert_eq!(words(s.take_found()), Some(vec!["dogg".to_string()]));
    }

    #[test]
    fn a_check_comes_before_corrections_and_the_last_word_before_the_others() {
        let named = |ask: &Ask| match ask {
            Ask::Suggest(word) => word.clone(),
            Ask::Check(number, _) => number.to_string(),
            Ask::Ignore(word) | Ask::Add(word) => format!("+{word}"),
        };
        let mut waiting = VecDeque::from([
            Ask::Suggest("a".into()),
            Ask::Check(1, Vec::new()),
            Ask::Suggest("b".into()),
            Ask::Add("c".into()),
            Ask::Check(2, Vec::new()),
        ]);
        let order: Vec<String> = std::iter::from_fn(|| next(&mut waiting)).map(|ask| named(&ask)).collect();
        assert_eq!(order, ["+c", "2", "b", "a"]);
    }

    #[test]
    fn a_checker_that_stopped_is_not_waited_for() {
        let mut s = speller();
        let (asks, _) = channel();
        let (_, told) = channel();
        s.way = Way::Thread(asks, told);
        s.check(lines("teh\n"), Duration::from_secs(60));
        assert!(s.suggest_now("teh").is_empty());
        s.finish();
        assert!(!s.busy());
    }
}
