//! What every binding module shares (ARCHITECTURE.md §6, §7): library refusals as the JavaScript
//! errors a page catches, with the stable `code` as a read-only property; secret arguments read
//! from `JsValue`s by Rust, so the glue copies nothing it could leave behind; the browser's
//! randomness behind the `Random` port; and the stack scrub after each secret call.

use std::fmt;

use mnemocode::refusal::{Refusal, RefusalKind};
use mnemocode::secret::scrub_stack;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    /// JavaScript's `Error`.
    #[wasm_bindgen(js_name = Error)]
    type JsPlainError;

    /// `new Error(message)`.
    #[wasm_bindgen(constructor, js_class = "Error")]
    fn new(message: &str) -> JsPlainError;

    /// JavaScript's `RangeError`.
    #[wasm_bindgen(js_name = RangeError)]
    type JsRangeError;

    /// `new RangeError(message)`.
    #[wasm_bindgen(constructor, js_class = "RangeError")]
    fn new(message: &str) -> JsRangeError;

    /// JavaScript's `TypeError`.
    #[wasm_bindgen(js_name = TypeError)]
    type JsTypeError;

    /// `new TypeError(message)`.
    #[wasm_bindgen(constructor, js_class = "TypeError")]
    fn new(message: &str) -> JsTypeError;

    /// `JSON.parse(text)`, which makes the property descriptor without js-sys.
    #[wasm_bindgen(js_namespace = JSON, js_name = parse)]
    fn json_parse(text: &str) -> JsValue;

    /// `Object.defineProperty(target, key, descriptor)`.
    #[wasm_bindgen(js_namespace = Object, js_name = defineProperty)]
    fn define_property(target: &JsValue, key: &str, descriptor: &JsValue) -> JsValue;
}

/// `refusal` as the error a binding entry throws: of TS's kind for the condition, its `message` the
/// refusal's message, and `code` its stable code, which the page cannot change or delete, as TS
/// defines it (`src/core/error-catalog.ts`).
pub fn refused(refusal: &impl Refusal) -> JsValue {
    let message = refusal.to_string();
    let error: JsValue = match refusal.kind() {
        RefusalKind::Error => JsPlainError::new(&message).into(),
        RefusalKind::Range => JsRangeError::new(&message).into(),
        RefusalKind::Type => JsTypeError::new(&message).into(),
    };
    // A code is static program data of letters, digits, dots and hyphens: no JSON escape needed.
    // As TS's catalog defines it: enumerable, so that JSON.stringify and Object.keys keep it, and
    // neither writable nor configurable, which a property descriptor leaves out by default.
    let descriptor = json_parse(&format!(
        "{{\"value\":\"{}\",\"enumerable\":true}}",
        refusal.code()
    ));
    define_property(&error, "code", &descriptor);
    error
}

/// What `call` gives, with the stack below the entry scrubbed once it returns, since the libraries
/// leave copies on the stack that no owner wipes. `call` runs in its own frame, never inlined, so
/// its locals lie below the scrubbing frame (as zeroize's `zeroize_stack` requires). `T` must not
/// hold a secret by value; a secret result is an owner that keeps its bytes on the heap.
#[cfg_attr(feature = "browser-probe", track_caller)]
pub fn after_secret<T>(call: impl FnOnce() -> T) -> T {
    // The probe's file lists each entry that reached here, for the gate's inventory.
    #[cfg(feature = "browser-probe")]
    reached(std::panic::Location::caller());
    let result = run_apart(call);
    scrub_stack();
    result
}

/// The place of each call of `after_secret` that ran, once: the secret entries reached.
#[cfg(feature = "browser-probe")]
static REACHED: std::sync::Mutex<Vec<(&'static str, u32)>> = std::sync::Mutex::new(Vec::new());

/// Records that the secret entry whose call of `after_secret` lies `at` ran.
#[cfg(feature = "browser-probe")]
fn reached(at: &'static std::panic::Location<'static>) {
    let mut reached = REACHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let site = (at.file(), at.line());
    if !reached.contains(&site) {
        reached.push(site);
    }
}

/// The places of the secret entries reached so far, for the probe's inventory.
#[cfg(feature = "browser-probe")]
pub(crate) fn reached_sites() -> Vec<(&'static str, u32)> {
    REACHED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

/// Runs `call` in a frame of its own.
#[inline(never)]
fn run_apart<T>(call: impl FnOnce() -> T) -> T {
    call()
}

/// The browser's cryptographically secure randomness (`crypto.getRandomValues`, through
/// getrandom's `wasm_js` backend) behind the library's `Random` port; the system's in a native
/// build.
pub struct BrowserRandom;

impl mnemocode::random::Random for BrowserRandom {
    fn fill(&mut self, bytes: &mut [u8]) -> Result<(), mnemocode::random::RandomError> {
        getrandom::fill(bytes).map_err(|_| mnemocode::random::RandomError::Unavailable)
    }
}

/// Runs the rows of `part` of this build, the startup cases or with `full` every case; throws the
/// first difference, as the library words it.
pub fn self_check(part: mnemocode::checks::Part, full: bool) -> Result<(), JsValue> {
    use mnemocode::self_check::{Check, Tier};
    let tier = if full { Tier::Full } else { Tier::Startup };
    mnemocode::checks::part_rows(part)
        .try_for_each(|row| row.run(tier))
        .map_err(|failure| refused(&failure))
}

/// A whole number that a page passes, as the library reads one: a value that is no whole number
/// from 0 becomes the largest, which every range of the library refuses with its own words.
pub fn whole(value: f64) -> u64 {
    if value.is_finite() && value >= 0.0 && value.fract() == 0.0 && value < 9_007_199_254_740_992.0
    {
        value as u64
    } else {
        u64::MAX
    }
}

/// A secret argument that is not text, refused as TS refuses secret storage of another type.
#[derive(Debug)]
struct NotText;

impl fmt::Display for NotText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret text storage needs text.")
    }
}

impl std::error::Error for NotText {}

impl Refusal for NotText {
    fn code(&self) -> &'static str {
        "core.secret-value.text"
    }

    fn kind(&self) -> RefusalKind {
        RefusalKind::Type
    }
}

// A secret entry takes its text as `JsValue`s, read here inside the call: the glue copies a `&str`
// argument into the instance's memory before it checks the next argument or the receiver, and only
// since wasm-bindgen 0.2.130 frees that copy when it throws there (ARCHITECTURE.md §6). Reading the
// text here copies it into a Rust `String`, which the zeroing allocator wipes when it is dropped.

/// The secret text `value`; refused unless it is text.
pub fn text(value: &JsValue) -> Result<String, JsValue> {
    value.as_string().ok_or_else(|| refused(&NotText))
}

/// The secret text `value`, empty when it is undefined, as TS's default of an optional secret.
pub fn optional_text(value: &JsValue) -> Result<String, JsValue> {
    if value.is_undefined() {
        Ok(String::new())
    } else {
        text(value)
    }
}

/// The name `value`, empty when it is no text, which the library refuses with its own words.
pub fn name(value: &JsValue) -> String {
    value.as_string().unwrap_or_default()
}

/// A place from 0 that a page passes: as [`whole`] reads it, the largest where it is none.
pub fn place(value: f64) -> usize {
    usize::try_from(whole(value)).unwrap_or(usize::MAX)
}

/// The dates typed in `text` for a phrase of `words` words, as the command line reads a typed line
/// of dates: apart at white space, commas or semicolons, a refused one named by its place. Blank
/// text is no date.
pub fn dates_of(text: &str, words: usize) -> Result<Vec<mnemocode::dates::Date>, JsValue> {
    if mnemocode::text::space::trim(text).is_empty() {
        return Ok(Vec::new());
    }
    mnemocode::dates::answer::DatesAnswer::parse(text, Some(words), false)
        .map(|answer| answer.known().iter().collect())
        .map_err(|refusal| refused(&refusal))
}

/// The phrase `phrase` and the dates typed in `dates` for it, refused as the library refuses them.
pub fn phrase_and_dates(
    phrase: &str,
    dates: &str,
) -> Result<
    (
        mnemocode::bip39::phrase::Phrase,
        Vec<mnemocode::dates::Date>,
    ),
    JsValue,
> {
    let phrase =
        mnemocode::bip39::phrase::Phrase::parse(phrase).map_err(|refusal| refused(&refusal))?;
    let dates = dates_of(dates, phrase.len())?;
    Ok((phrase, dates))
}
