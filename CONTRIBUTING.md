# Contributing to Swiftly Player

Thanks for helping. Swiftly is a Jellyfin client for iPhone, iPad, Apple TV, Mac,
Android, Android TV, Linux and Windows. The goal is simple: **never transcode**.
Every file plays as Direct Play or Direct Stream. A change that makes the server
transcode will not be merged.

Code, comments, file names and documentation are English. The user interface is
translated; all texts live in `translations/` (see "Translations" below).

## Your first contribution

A wrong text needs no build: see [Translations](#translations). For code:

1. **Fork the repository and make a branch from `main`.**

   ```bash
   git clone https://github.com/<your-name>/swiftly-player.git
   cd swiftly-player
   git switch -c fix-short-name
   ```

2. **Build the app you want to change.** You only need the tools of that one system;
   [Building](Documentation/Building.md) lists them.

   | System | Build |
   |---|---|
   | Windows, Linux | `cargo build -p swiftly-desktop --features mpv` |
   | iPhone, iPad, Apple TV, Mac (on a Mac) | `Werkzeuge/rust-kern.sh`, then open `Swiftly.xcodeproj` and run the scheme of your device |
   | Android, Android TV | `Werkzeuge/rust-kern-android.sh`, then `cd Android && ./gradlew :phone:assembleDirectDebug` |

   No media server at hand? `cargo xtask fixture-server --port 8096 --real-shapes`
   starts a small one (user `demo`, password `demo`).

3. **Make one change and run the tests that cover it.**

   | You changed | Run |
   |---|---|
   | `crates/`, `xtask/` | `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` |
   | `Packages/JellyfinKit` | `cd Packages/JellyfinKit && swift test` |
   | `translations/` | the `l10n` command under [Translations](#translations) |
   | screens in `Sources/` or `Android/` | build the app and try the change on a device, simulator or emulator |

4. **Open a pull request against `main`** and fill in the form: what, why, and where you
   tested it. "I could not test it on X" is a fine answer.

After that, GitHub runs the same checks on your branch; for a first pull request a
maintainer has to start them. If one is red and you do not see why, just ask in the
pull request. We review it, merge it under your name, and it ships with the next
beta: [How pull requests are merged](#how-pull-requests-are-merged) has the details.

## Layout

| Path | What lives there |
|---|---|
| `crates/` | The shared Rust core (Jellyfin, Plex and Emby access, playback rules, view models, settings, downloads) and the Rust UI crates. |
| `crates/swiftly-desktop` | The Windows and Linux app: its own Rust UI in a winit window, video through libmpv. |
| `xtask/` | Cargo helpers: the Apple framework, desktop packaging, the fixture server. |
| `Packages/SwiftlyCore` | Swift wrapper around the Rust core, used by the Apple apps. |
| `Packages/JellyfinKit` | Swift logic and tests used by the Apple apps; parts of it are being replaced by the Rust core. |
| `Sources/Shared` | SwiftUI code shared by iOS, iPadOS, tvOS and macOS. |
| `Sources/iOS`, `tvOS`, `macOS`, `TopShelf` | Views and entry points per platform. |
| `Android/` | Kotlin app (`phone`, which also contains the Android TV screens, and `shared`) plus the bindings to the Rust core (`rustcore`). |
| `Werkzeuge/` | Build, check and release scripts. |

**One rule above all:** logic is shared, screens are per platform. If the same
logic exists twice, move it into the shared core (`crates/`) instead of copying it. Behaviour
that differs between platforms needs a reason from input method, distance or
window size.

## Building

The full steps are in [Documentation/Building.md](Documentation/Building.md). In short:

```bash
cargo test --workspace                                      # Rust core and desktop UI
cargo build -p swiftly-desktop --release --features mpv     # Windows and Linux app, needs libmpv to play
cargo xtask fixture-server --port 8096 --real-shapes        # a fake Jellyfin server for development
```

Apple platforms (Xcode 26 or newer): `Werkzeuge/rust-kern.sh` builds the core
framework and runs `xcodegen`; then open `Swiftly.xcodeproj` and build the scheme
for your platform. The build commands for the terminal are in
`Documentation/Building.md`.

Android: `Werkzeuge/rust-kern-android.sh`, then
`cd Android && ./gradlew :phone:assembleDirectDebug` (JDK, Android SDK and NDK;
`Werkzeuge/android-environment.sh` prepares the environment).

Desktop packages: `Werkzeuge/package-desktop.sh`.

## Rules for changes

- **One change per pull request,** with a short description of the problem and how
  you tested it. Screenshots help for visual changes.
- **Persisted data stays compatible.** Do not rename UserDefaults keys, Keychain
  accounts, JSON fields, file names in the app container or messages between
  devices (remote control, hand-over, SyncPlay). Rename the Swift or Kotlin name
  and keep the string.
- **Comments explain why,** not what. No history ("used to be", dates), no names.
- **Standard controls and the accent colour** come from the shared style
  (`Sources/Shared/Style.swift` on Apple, `crates/swiftly-design` in the Rust
  UI); do not hard-code colours or sizes.
- **No new dependency without its licence.** Add it to `LICENSES/components.json`
  and `THIRD-PARTY-NOTICES.md`. Swiftly is MPL-2.0; GPL-only code cannot go in.
  FFmpeg builds must be LGPL (no `--enable-gpl`, no `--enable-nonfree`).
- **Tests:** logic comes with a test. `cargo test --workspace` and, for Swift
  changes, `swift test` in `Packages/JellyfinKit` must stay green.

## How pull requests are merged

1. **Open the pull request against `main`.** `main` always has the code of the newest
   beta: every beta is published here as one commit, tagged `vX.Y.Z-beta.N`.
   Releases are tagged `vX.Y.Z`.
2. **We reply within a few days.** A maintainer fetches your branch, applies it to the
   current development state, builds and tests it, and tells you what we found.
3. **Small fixes are made on your branch.** Please leave **"Allow edits by
   maintainers"** on. If a small change is needed, a maintainer adds it as one
   separate commit on top of yours; your own commits stay as they are. Without that
   setting we ask you for the change, or make it right after the merge.
4. **The merge happens on GitHub,** with a merge commit, so your commits keep your
   name and you show up as a contributor. You stay the author; nothing is copied by
   hand.
5. **It ships with the next beta,** and the pull request or issue gets a "Fixed in"
   note with the beta that has it.

If a pull request touches a path that is not part of the public repository (for
example internal tooling), we say so in the review and ask you to leave it out.

## Translations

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

**Add a text (code contributors).** Add the key to `translations/en/app.json` and
`translations/de/app.json`, use it in the code, then run `generate` (below). The
maintainers fill in the other languages afterwards.

**Add a language.** Copy `translations/en/` to `translations/<code>/` (a BCP 47
code such as `fr` or `pt-BR`), translate the values in all files, give
plural texts the forms your language needs, and open a pull request. The
maintainer decides whether a new language is added.

**The tool.** One command does everything; run it from the repository root:

```
cargo run -q -p swiftly-l10n --features supporter-key --bin l10n -- check --strict
```

Replace `check --strict` with another command:

- `check` reports problems (`--strict` also fails on texts in code that bypass
  translation). Exit code 1 means the gate fails.
- `generate` rewrites the generated files from `translations/`.
- `sync` imports keys that Xcode added to the Apple catalogues into `translations/`.
- `fill` translates missing and stale entries for the maintainers; `--dry-run`
  lists the work.
- `export` is a one-time move of the old Apple sources into `translations/`.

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

Please also read the [Code of Conduct](CODE_OF_CONDUCT.md). Security problems go to
[SECURITY.md](SECURITY.md), not to a public issue.

## Reporting bugs

Open an issue (the form asks for the platform, app version and server type) with the platform, app version, what you did and what happened. For
playback problems, the shared log (Profile, then Share log) is the most useful
attachment.

## Licence

By contributing you agree that your contribution is licensed under the
Mozilla Public License 2.0, like the rest of the project, and you grant Paul
Herter a permanent, worldwide, free right to use, change and license your
contribution under other terms as well (for example a future license of the
project). You keep the copyright of your contribution.
