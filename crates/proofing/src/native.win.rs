//! The Windows spell checker (`ISpellCheckerFactory`, Windows 8 and later): every language the
//! person has a Windows dictionary for, with nothing to install. Only the calls are here; what
//! is checked and how is decided in the shared code.

use windows::Win32::Globalization::{ISpellChecker, ISpellCheckerFactory, ISpellingError, SpellCheckerFactory};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString};
use windows::core::{HSTRING, PWSTR};

/// What the list of languages says the check comes from.
pub const NAME: &str = "Windows";

fn factory() -> Option<ISpellCheckerFactory> {
    // SAFETY: Initialises COM for the calling thread with no reserved pointer. On a thread COM
    // is already set up on (the window's own) it returns S_FALSE or RPC_E_CHANGED_MODE, and COM
    // stays usable either way, so the result is not needed.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // SAFETY: SpellCheckerFactory is the documented class of ISpellCheckerFactory, created in
    // process with no outer object; a failure is returned as an error, not undefined behaviour.
    unsafe { CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER) }.ok()
}

/// Every string an enumerator gives, each freed after it is read.
fn strings(list: &IEnumString) -> Vec<String> {
    let mut out = Vec::new();
    loop {
        let mut item = [PWSTR::null()];
        let mut fetched = 0u32;
        // SAFETY: One slot is passed for one string, and `fetched` says whether it was filled.
        let result = unsafe { list.Next(&mut item, Some(&mut fetched)) };
        if result.is_err() || fetched == 0 || item[0].is_null() {
            break;
        }
        // SAFETY: The enumerator filled the slot with a NUL-terminated string it allocated with
        // CoTaskMemAlloc; it is read once here and then freed, and not used again.
        unsafe {
            if let Ok(text) = item[0].to_string() {
                out.push(text);
            }
            CoTaskMemFree(Some(item[0].0 as *const core::ffi::c_void));
        }
    }
    out
}

/// The languages Windows has a spell checker for, as tags (`en-US`).
pub fn languages() -> Vec<String> {
    let Some(factory) = factory() else { return Vec::new() };
    // SAFETY: A plain call on a live factory; the enumerator it returns is owned here.
    match unsafe { factory.SupportedLanguages() } {
        Ok(list) => strings(&list),
        Err(_) => Vec::new(),
    }
}

/// The Windows checker for one language.
pub fn engine(tag: &str) -> Option<Box<dyn super::Engine>> {
    let factory = factory()?;
    let tag = HSTRING::from(tag);
    // SAFETY: A plain call on a live factory with a NUL-terminated tag that outlives it.
    let checker = unsafe { factory.CreateSpellChecker(&tag) }.ok()?;
    Some(Box::new(Native { checker }))
}

struct Native {
    checker: ISpellChecker,
}

impl super::Engine for Native {
    fn check(&self, word: &str) -> bool {
        let text = HSTRING::from(word);
        // SAFETY: A plain call on a live checker with a NUL-terminated word that outlives it.
        let Ok(errors) = (unsafe { self.checker.Check(&text) }) else { return true };
        let mut error: Option<ISpellingError> = None;
        // SAFETY: `error` is a valid place for the one error asked for; S_FALSE leaves it empty.
        let result = unsafe { errors.Next(&mut error) };
        !(result.is_ok() && result.0 == 0 && error.is_some())
    }

    fn suggest(&self, word: &str) -> Vec<String> {
        let text = HSTRING::from(word);
        // SAFETY: A plain call on a live checker with a NUL-terminated word that outlives it.
        match unsafe { self.checker.Suggest(&text) } {
            Ok(list) => strings(&list),
            Err(_) => Vec::new(),
        }
    }
}
