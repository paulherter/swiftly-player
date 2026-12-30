# One settings row, all files

Follow the switch `technikschild` ("Technical data in the player"). It is off by default and synced between a person's devices. `grep -rn "technikschild"` with the folders below shows every place; do the same for your key.

## Core, once for all systems

| Step | File | What |
|---|---|---|
| 1 | `crates/swiftly-settings/src/keys.rs` | the key: name, default, scope (`Synced` follows the person, `Device` stays here), and where it is used. The name is saved on people's devices and never changes again. The existing names are German; yours can be English |
| 2 | `crates/swiftly-vm/src/settings_tree.rs` | the row in the function of its page, and its symbol in the list of symbols |
| 3 | `crates/swiftly-vm/src/settings_vm.rs` | the key in `bool_key` (without it nobody can switch it) and in the list of its section |
| 4 | `translations/de/app.json`, `translations/en/app.json` | the title. No second line that explains |
| 5, only `Synced` | `crates/swiftly-settings/src/sync.rs`, `crates/swiftly-sync/src/settings.rs`, `Packages/JellyfinKit/Sources/JellyfinKit/SettingsSync.swift`, `Android/rustcore/src/main/kotlin/de/paulherter/swiftly/rustcore/host/AndroidSettingsStore.kt`, `Documentation/settings-sync.md` | all five, or two devices disagree |

A row that only some systems have: `shows_on` in step 2.

## Each system

| System | File | What |
|---|---|---|
| iPhone, iPad, Mac | the page, here `Sources/Shared/PlaybackSettingsView.swift` | `switchRow("<key>")` in the right group. Title and state come from the core |
| | `Sources/Shared/SettingsRowsFeed.swift` | the symbol |
| | `Packages/SwiftlyCore/Sources/SwiftlyCore/SettingsWording.swift` | the title for the older list |
| Apple TV | `Sources/tvOS/ProfileView.swift` | the key in the list of its group (`pic`, `flow`). Only the last group shows new rows by itself. `Sources/tvOS/TVSettingsTree.swift` is not used by any page yet |
| Android | `Android/phone/src/main/java/de/paulherter/swiftly/Settings.kt` | a property with `remembered("<key>", …)` |
| | `Android/phone/src/main/java/de/paulherter/swiftly/ProfilePage.kt` | the symbol, and the key in the list of its group |
| Android TV | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvProfile.kt` | the key in the list of its group (`pick(…)`), and the symbol. It draws title and value by itself |
| Windows, Linux | `crates/swiftly-desktop/src/settings_screen.rs` | the symbol |
| | `crates/swiftly-desktop/src/settings_window.rs` | the key in the list of its section |

Then use the value where it does something: a row that changes nothing fails a test. Build the row and its effect in one pull request. If that is too big, the effect comes first; a gap that must stay for a while is a `KnownGap` in `settings_effect.rs`, with its reason, and is named in the pull request. In the core if you can. Otherwise Apple reads it like `Sources/Shared/PlayerMenuLayer.swift`, Android through `Settings.kt`, desktop like `crates/swiftly-desktop/src/live.rs`.

## Tests that must know it

| File | What |
|---|---|
| `crates/swiftly-vm/tests/it/settings_effect.rs` | which systems read the key |
| `crates/swiftly-vm/tests/it/settings_tree_snapshots.rs` | the row in the expected list. Then `UPDATE_SNAPSHOTS=1 cargo test -p swiftly-vm --test it settings_tree` and **read the difference**: your row, only where you wanted it |
| `crates/swiftly-settings/tests/it/sync.rs`, `crates/swiftly-vm/tests/it/pv_secret_scope.rs` | a synced key, and the number of them |
| `crates/swiftly-l10n/tests/it/catalog.rs` | the number of texts, for every new text |
| `Packages/SwiftlyCore/Tests/SwiftlyCoreTests/SettingsRowsParityTests.swift`, `Packages/SwiftlyCore/Tests/SwiftlyCoreTests/SettingsRowsParityTvMacTests.swift` | the rows on Apple |

And one test of your own that turns it on and sees the effect. `cargo test -p swiftly-vm -p swiftly-settings -p swiftly-sync` runs the core part. On Windows PowerShell set the variable first: `$env:UPDATE_SNAPSHOTS=1`.
