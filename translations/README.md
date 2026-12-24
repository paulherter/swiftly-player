# Translations

The public source of all texts in the apps. You can fix or add a language by pull
request without knowing the code. The full rules are in
[CONTRIBUTING.md](../CONTRIBUTING.md#translations).

## Files

- `<lang>/app.json`: texts of all apps
- `<lang>/direct.json`: texts only used in the direct-download builds
- `<lang>/share.json`, `<lang>/share-receive.json`: texts for connecting devices to one's support
- `<lang>/system.json`: texts the system shows (permission prompts, app name)
- `notes.json`: hints for translators (key -> note)

`en/` is the source and always complete. Flat JSON, one line per entry, sorted.
Plural texts are objects with CLDR categories (`one`, `other`, ...). Keep
placeholders (`%@`, `%lld`, `%1$@`) exactly as in English. The key is a stable ID
(today the German wording): never change it, translate the value from `en/`.

## Fix a text

Edit the value in `<lang>/app.json` and open a pull request.

## Add a language

Copy `en/` to `<code>/`, translate the values in all files, open a pull
request. The checks reject missing keys, placeholder mismatches, missing plural
forms and untranslated text.

Do not edit generated files (`Sources/Shared/*.xcstrings`, `.lproj`, Android
`assets/texts`, `catalog_data.rs`); they are produced from this folder.

## Languages

| Language | app | direct | share | share-receive | system |
|---|---|---|---|---|---|
| `de` | 2073 | 27 | 32 | 5 | 3 |
| `en` | 2073 | 27 | 32 | 5 | 3 |
| `ru` | 2073 | 27 | 32 | 5 | 3 |
