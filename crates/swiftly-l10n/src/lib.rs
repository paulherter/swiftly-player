//! Localisation for Swiftly. **German wording is the key**, exactly as with Swift's
//! `String(localized:)`. The catalogue in `catalog_data.rs` is generated from the Apple
//! sources (`cargo run -p swiftly-l10n --bin l10n -- generate`, `l10n check` in CI) so
//! `Localizable.xcstrings` stays the single source of truth.
//!
//! ```
//! use swiftly_l10n::{Locale, Translator};
//! let ru = Translator::new(Locale::parse("ru"));
//! assert_eq!(ru.plural("%lld Folgen", 5, &[]), "5 эпизодов");
//! ```

// The generator, the checks and the source scanner belong to the `l10n` tool, which runs on a computer. The iPhone, iPad,
// Apple TV and Mac (Catalyst counts as iOS) apps never call them, so their core is built without them and their word lists.
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod android;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod apple;
pub mod catalog;
#[rustfmt::skip]
mod catalog_data;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod check;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod codegen;
pub mod error_text;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod files;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod fill;
pub mod format;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod lint;
pub mod locale;
pub mod plural;
#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
pub mod source;
pub mod update;
pub mod version_number;
pub mod whats_new;

pub use catalog::{Catalog, Entry, Lookup, MissingKey, Origin, Resolution, Text};
pub use format::Arg;
pub use locale::Locale;
pub use plural::PluralCategory;

use std::sync::RwLock;

/// Package wording that differs from the merged catalogue's (app) wording: `(key, language, text)`. A test compares it
/// with `Localizable.strings` of the package, so it cannot go stale.
pub const PACKAGE_WORDING: [(&str, &str, &str); 1] = [("Normal", "ru", "Обычная")];

/// A catalogue bound to a locale.
#[derive(Clone, Debug)]
pub struct Translator {
    locale: Locale,
    catalog: &'static Catalog,
}

impl Translator {
    /// A translator over the built-in catalogue.
    pub fn new(locale: Locale) -> Self {
        Self {
            locale,
            catalog: Catalog::builtin(),
        }
    }

    /// The locale in use.
    pub fn locale(&self) -> &Locale {
        &self.locale
    }

    /// How the key resolves; use it to report missing keys.
    pub fn lookup(&self, key: &str) -> Lookup {
        self.catalog.lookup(&self.locale, key)
    }

    /// Translates a key. A missing key returns the key (its German wording).
    pub fn t(&self, key: &str) -> String {
        self.catalog.t(&self.locale, key)
    }

    /// Translates a key the way the JellyfinKit package (`translated(...)`, the `.lproj` files) shows it.
    /// The merged catalogue keeps the app wording where app and package disagree on one key; the package wording
    /// differs today only for "Normal" in Russian (buffer level, feminine "Обычная", against the subtitle size,
    /// masculine "Обычный"). See [`PACKAGE_WORDING`].
    pub fn t_package(&self, key: &str) -> String {
        let lang = self.catalog.lookup(&self.locale, key).lang;
        PACKAGE_WORDING
            .iter()
            .find(|(k, l, _)| *k == key && *l == lang)
            .map_or_else(|| self.t(key), |(_, _, text)| (*text).to_owned())
    }

    /// Translates and substitutes `%@`/`%lld`/`%1$@` placeholders from `args`.
    pub fn t_args(&self, key: &str, args: &[Arg]) -> String {
        self.catalog.t_args(&self.locale, key, args)
    }

    /// Like [`Translator::t_args`] but a missing key is an error.
    pub fn try_t_args(&self, key: &str, args: &[Arg]) -> Result<String, MissingKey> {
        self.catalog.try_t_args(&self.locale, key, args)
    }

    /// Counted phrase; `n` selects the CLDR category and is argument 1, `args` are 2 and up.
    pub fn plural(&self, key: &str, n: i64, args: &[Arg]) -> String {
        self.catalog.plural(&self.locale, key, n, args)
    }

    /// Like [`Translator::plural`] but a missing key is an error.
    pub fn try_plural(&self, key: &str, n: i64, args: &[Arg]) -> Result<String, MissingKey> {
        self.catalog.try_plural(&self.locale, key, n, args)
    }
}

static CURRENT: RwLock<Option<Locale>> = RwLock::new(None);

thread_local! {
    /// A language of this one thread that wins over the process-wide one (tests only: they run in parallel in one process).
    static THREAD_LOCALE: std::cell::RefCell<Option<Locale>> = const { std::cell::RefCell::new(None) };
}

/// Sets (or clears, with `None`) the language of the calling thread only; every text read on this thread uses it before
/// the process-wide language. Tests that need another language use this, so the parallel tests of the same process keep
/// the process-wide language they read.
pub fn set_thread_locale(locale: Option<Locale>) {
    THREAD_LOCALE.with(|l| *l.borrow_mut() = locale);
}

/// Sets the process-wide locale used by the free functions [`t`], [`t_args`], [`plural`].
pub fn set_locale(locale: Locale) {
    let mut guard = CURRENT
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    *guard = Some(locale);
}

/// Starts the process in the language of the device: sets the process-wide locale from the device's language tag
/// ([`Locale::for_device`]: the device's language, English when it names none) and returns it. Every app calls this once at
/// start, before the first text; [`current_locale`] is English until this is called.
pub fn set_device_locale(tag: Option<&str>) -> Locale {
    let locale = Locale::for_device(tag);
    set_locale(locale.clone());
    locale
}

/// The process-wide locale; English until set (the fallback language is always English; the German key language is
/// only used when a device asks for it).
pub fn current_locale() -> Locale {
    if let Some(l) = THREAD_LOCALE.with(|l| l.borrow().clone()) {
        return l;
    }
    CURRENT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_else(unset_locale)
}

/// The language before any app has set one: English, the fallback language. `SWIFTLY_DEFAULT_LOCALE` (a language tag)
/// overrides it; `.cargo/config.toml` sets it to `de` for `cargo test` and `cargo run` only, because the screen tests and
/// goldens of this repository are German. An installed app never sees that variable.
fn unset_locale() -> Locale {
    locale_from_env(std::env::var("SWIFTLY_DEFAULT_LOCALE").ok().as_deref())
}

fn locale_from_env(tag: Option<&str>) -> Locale {
    tag.and_then(Locale::try_parse)
        .unwrap_or_else(Locale::english)
}

/// A fixed screen text of the source (the German wording, which is the key) in the process-wide language, as the
/// catalogue's own static text: no allocation, so it stands wherever a `&'static str` literal stood. German (the key
/// language), a key the catalogue does not know and a key that is a counted phrase come back as the key itself; texts
/// with arguments go through [`t_args`] / [`plural`] instead.
pub fn tr(key: &'static str) -> &'static str {
    let thread = THREAD_LOCALE.with(|l| l.borrow().clone());
    let guard = CURRENT
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let unset;
    let locale = match thread.as_ref().or(guard.as_ref()) {
        Some(l) => l,
        None => {
            unset = unset_locale();
            &unset
        }
    };
    if locale.language() == Locale::SOURCE_LANGUAGE {
        // A key with a context suffix ("Anfragen (Bereich)") carries its own German text.
        return match Catalog::builtin()
            .get(key)
            .and_then(|e| e.langs.iter().find(|(l, _)| *l == Locale::SOURCE_LANGUAGE))
        {
            Some((_, Text::Simple(text))) => text,
            _ => key,
        };
    }
    match Catalog::builtin().lookup(locale, key).text {
        Some(Text::Simple(text)) => text,
        _ => key,
    }
}

/// Translates with the process-wide locale.
pub fn t(key: &str) -> String {
    Translator::new(current_locale()).t(key)
}

/// Translates with arguments using the process-wide locale.
pub fn t_args(key: &str, args: &[Arg]) -> String {
    Translator::new(current_locale()).t_args(key, args)
}

/// Counted phrase with the process-wide locale.
pub fn plural(key: &str, n: i64, args: &[Arg]) -> String {
    Translator::new(current_locale()).plural(key, n, args)
}

#[cfg(test)]
mod default_language_tests {
    use super::*;

    #[test]
    fn a_process_without_a_language_reads_english() {
        assert_eq!(locale_from_env(None).language(), "en");
        assert_eq!(locale_from_env(Some("")).language(), "en");
        assert_eq!(locale_from_env(Some("de")).language(), "de");
    }
}
