# A settings page behind a row, all files

Follow the page "Subtitles" (`PageId::SubtitleLook`), which hangs under Playback behind the row `utAussehen`. Its rows are ordinary rows: do each one as in [settings-row.md](settings-row.md). This page lists only what the page itself needs.

Subtitles is a special page with a preview. For a page of plain rows take the places from Subtitles and the content from these: `Sources/Shared/PlaybackSettingsView.swift` with `SettingsRowsFeed` (iPhone, iPad, Mac), `TvCorePage` (Android TV), `tree_sections` and the page `HomeLibraries` (Windows, Linux).

`grep -rln --include="*.rs" --include="*.swift" --include="*.kt" "SubtitleLook\|utAussehen\|ntertitelaussehen" crates Sources Android Packages` shows every place; your page needs nearly all of them.

## Core, once for all systems

The settings exist twice, and a new row must be in both. `settings_tree.rs` says what is **drawn**. `settings_vm.rs` says what can be **changed**; a row that is only in the tree shows up and refuses every change.

| Step | File | What |
|---|---|---|
| 1 | `crates/swiftly-vm/src/settings_tree.rs` | the entry in `PageId` with its `key()`, a function with its sections, its place in `build_tree` and `build_page`, and the link row on the page above, with a short value ("3 episodes"). The key of the link row is the `key()` of its page |
| 2 | `crates/swiftly-uniffi/src/settings_tree.rs` | the same entry in `PageId`. Then write the bindings again (`.agents/skills/build-and-run/SKILL.md`) |
| 3 | `crates/swiftly-vm/src/settings_vm.rs` | the rows of the page: a switch in `bool_key`, a choice with its options and in the place that takes a new value |

If your page replaces a row that was a choice, make that row the link, take its old options out of `settings_vm.rs`, and keep the saved names, so nobody loses a setting.

A row that depends on another keeps its place and is dimmed (`enabled`), it does not disappear.

## Each system

| System | File | What |
|---|---|---|
| iPhone, iPad, Mac | `Sources/Shared/Routes.swift` | a route for the page |
| | `Sources/Shared/MainView.swift` | the page for that route, beside `SubtitleLookRoute` |
| | `Sources/Shared/PlaybackSettingsView.swift` | the row that opens it |
| | `Sources/Shared/SettingsRowsFeed.swift` | the symbols |
| | a new file beside them | the page: `SettingGroup` with `SwiftlyRow`, title and state from the core |
| Apple TV | `Sources/tvOS/ProfileView.swift` | the row in the list of its group, and what opens it. The groups are fixed lists of keys, and a link row there opens Subtitles unless you say otherwise. The core's page comes from `tree(…)` there; hand it to your page |
| | a new file beside it | the page, `TVSpec.formWidth` wide. Back closes an open choice first, then the page |
| Android | `Android/phone/src/main/java/de/paulherter/swiftly/ProfilePage.kt` | the symbol, the key in `playbackKeys`, the click, and the page. The row above keeps its old value after going back unless the stored values are keys of its `remember(…)` |
| | `Android/phone/src/main/java/de/paulherter/swiftly/MainView.kt` | the name of the page in `Subpage` |
| Android TV | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvProfile.kt` | the key in the list of its group, in the set of link rows that are shown, the click, the symbol, and the page with `TvCorePage` |
| | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvMain.kt` | the name twice: in the list of settings pages and in the choice of the page |
| Windows, Linux | `crates/swiftly-desktop/src/settings_screen.rs` | the entry in `Page`. The compiler shows the places that must know it, except these: the symbols, the name in `open_page`, and the page a click on the row opens. It does not show these either, and without them the page is empty or its menus do nothing: `tree_pages`, `tree_choice_options`, and the list in the test `every_page_below_an_area_opens_in_the_window` |
| | `crates/swiftly-desktop/src/settings_window.rs` | its section and its content |

## See it without opening a window

`--png` shows Home only. For a settings page write a small test like `crates/swiftly-desktop/tests/it/subtitle_look_page.rs` with its line in `main.rs` there: it opens the page by the name from `open_page` and writes a picture when `SWIFTLY_TEST_PNG_DIR` is set.

```
SWIFTLY_TEST_PNG_DIR="$PWD/build/pictures" cargo test -p swiftly-desktop --test it <name of your test>
```

The tests draw German. For English pictures call `swiftly_l10n::set_thread_locale(Some(Locale::parse("en")))` first. Take the "before" pictures of the page above in a second clone without your change.

Let the same test click: open the page, change a value, go back. That is the test the pull request needs.

## Tests that must know it

- The snapshots and lists named in [settings-row.md](settings-row.md).
- The pictures of the page above have changed, because it has one more row. How to renew them: `.agents/skills/build-and-run/SKILL.md`, "Pictures the tests compare".
