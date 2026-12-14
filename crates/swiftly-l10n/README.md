# swiftly-l10n

Localisation for the Swiftly Rust rebuild. **German wording is the key** (a stable ID, English is the default text), like Swift's `String(localized:)`.

## Catalogue

`src/catalog_data.rs` is generated and committed. **The source is `translations/` at the repository root**
(`<lang>/{app,direct,system}.json`, English in `en/` is complete and the fallback); the Apple files
(`Localizable.xcstrings`, `InfoPlist.xcstrings`, JellyfinKit `.lproj`) are generated from it, never edited.

- `app.json` and `direct.json` become the entries; `direct` is emitted behind the `supporter-key` feature.
- `system.json` becomes `Catalog::info_plist`.
- `package-keys.txt` lists the keys the JellyfinKit package ships: `"key"<TAB>both` (also an app key) or
  `<TAB>package` (only the package). It sets `Origin::Both` / `Origin::Package`; every other key is `Origin::App`.
- `translations/.state/<lang>.json` holds the fingerprint of the English text each translation was made from;
  `files::stale` lists the keys whose English changed since.

```sh
export PATH=$HOME/.cargo/bin:$PATH
cargo run -p swiftly-l10n --bin l10n -- generate    # catalog_data.rs, then the Apple files, then the Android tables
cargo run -p swiftly-l10n --bin l10n -- check       # the gate: gaps, stale, generated files current, code scan (--strict, --json)
cargo run -p swiftly-l10n --bin l10n -- sync        # import keys Xcode added
cargo run -p swiftly-l10n --bin l10n -- fill        # AI translation of missing/stale entries (--dry-run, --lang, --mark-fresh)
cargo run -p swiftly-l10n --bin l10n -- init-state  # count every current translation as fresh
```

(`l10n generate` is a bin rather than a `build.rs` so the generated file is reviewable in diffs.)

## Runtime

```rust
use swiftly_l10n::{Arg, Locale, Translator};
let ru = Translator::new(Locale::parse("ru-RU"));
ru.t("Abbrechen");
ru.t_args("%1$@ von %2$@", &["3".into(), "5".into()]);       // positional placeholders
ru.plural("%lld Folgen", 22, &[]);                            // "22 эпизода"; n is argument 1
ru.lookup("Unbekannt").resolution;                            // Resolution::Missing, never a panic
```

- Fallback chain: language, then English (German only when the language is German); a key that is not in the catalogue returns the
  key itself (the German text) and is reported by `lookup` / `try_*`.
- The plural rule follows the language of the text actually used.
- Plural rules (CLDR 44, integers): de en nl sv tr and most others (`one`/`other`), fr pt (0 and 1 are
  `one`, millions `many`), pt-PT, es it ca, ru uk be, pl, cs sk, hr sr bs, sl, lt, lv, ro, ar (all six),
  he, hi bn, ja zh ko vi th id (`other` only). Tests: `tests/plural.rs`.
- Placeholders: `%@ %s %d %i %u %lld %ld %f %.2f %05d %x %c %%` and `%1$@`; a missing argument stays
  visible as written.
- Free functions `t`, `t_args`, `plural` use a process-wide locale (`set_locale`, German by default).

## Checks

`check::findings` compares every language with German: placeholder positions and classes, plural shape
(plain vs plural) and the plural categories each language needs. Violations are reported, not hidden.
