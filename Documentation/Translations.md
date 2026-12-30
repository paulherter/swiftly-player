# Translations

All user-visible texts live in `translations/`, one folder per language. You do
not need to know the code to fix or add a language.

```
translations/en/app.json      texts of all apps (English, the source)
translations/en/direct.json   texts that only exist in the direct-download builds
translations/en/share.json    texts for connecting devices to one's support
translations/en/share-receive.json   the same on the device that is connected
translations/en/system.json   texts the system shows (permission prompts, app name)
translations/de/ ru/ ...      the same files per language
translations/notes.json       hints for translators (key -> note)
```

**Format.** Flat JSON, one line per entry, sorted by key, so a pull request shows
exactly the lines that changed. A text is a string. A text with a number is an
object with one value per plural category of the language (CLDR: `zero`, `one`,
`two`, `few`, `many`, `other`). Placeholders (`%@`, `%lld`, `%1$@`, `%2$lld`)
must stay exactly as in the English text; their order may change only when you
use the numbered form (`%1$@`).

**Keys.** The key is a stable ID, not a text to show. Today it is the German
wording of the text. Do not change keys; translate the value from `en/`.
`translations/notes.json` explains keys whose meaning is not clear from the
English text alone.

**Language.** The apps follow the language of the operating system and never
force one. A text that is missing in a language is shown in English.

**Fix a wrong text.** Edit the value in `translations/<lang>/app.json` (or
`direct.json`, `share.json`, `system.json`) and open a pull request. Change only values.
Did an English text change without changing its meaning, a typo for example? Then the
other languages are still right: `./dev texts --unchanged "<key>"` says so and writes
the generated files.

**Add a text (code contributors).** Add the key to `translations/en/app.json` and
`translations/de/app.json`, use it in the code, then run `./dev texts`. Then
mark the German text as read: `fill --mark-fresh de "<key>"` in place of `check --strict` in the
command below. It writes `translations/.state/`; commit that too.
Without the other languages `check` stays red with `missing`. An AI may write
them, into the `app.json` of each language, marked the same way; say so in the
pull request. Or leave them: the maintainers fill them in, and a `check` that
is red only with `missing` is fine.

**Add a language.** Copy `translations/en/` to `translations/<code>/` (a BCP 47
code such as `fr` or `pt-BR`), translate the values in all files, give
plural texts the forms your language needs, and open a pull request. The
maintainer decides whether a new language is added.

**The tool.** After a change, from the root of the repository:

```bash
./dev texts
```

It writes the generated files and then checks everything. The single steps, for
`fill` and the other commands named here:

```bash
cargo run -q -p swiftly-l10n --features supporter-key --bin l10n -- check --strict
```

In place of `check --strict`: `generate` writes the generated files, `fill`
translates missing and outdated entries for the maintainers (`--dry-run` lists
the work), `sync` imports keys that Xcode added to the Apple catalogues.

`check` reports: `missing` (a key of `en/` is absent), `extra` (a key `en/` does
not have), `placeholders` (differ from English), `plural` (a form your language
needs is missing), `german-in-foreign` (a German text in another language),
`stale` (the English text changed after the translation), `generated` (a
generated file is out of date), `code-key` (code uses a text `en/` does not
have) and `untranslated-literal` (a visible string in code that bypasses
translation). The last two only fail with `--strict`.

**Generated files.** Never edit these by hand; `generate` writes them:
`Sources/Shared/*.xcstrings`, the `.lproj` folders of `Packages/JellyfinKit`,
`Android/shared/src/main/assets/texts/*.json`,
`Android/phone/src/direct/assets/texts/*.json` and
`crates/swiftly-l10n/src/catalog_data.rs`. Commit them together with the change
to `translations/`. A pull request that only touches `translations/` is also
fine; the maintainers regenerate the rest.

The CI check (`.github/workflows/check.yml`)
runs `check --strict` on every pull request that touches `translations/` or
`crates/swiftly-l10n/`.
