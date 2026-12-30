---
name: every-device
description: Take a change to all systems of Swiftly Player. Shows which file is the same page on iPhone, iPad, Mac, Apple TV, Android, Android TV, Windows and Linux, what can be built on which computer, when a difference is allowed, and how to report what could not be tested. Use when a page or behavior exists on more than one system.
---

# Every device

The same words, the same behavior, the same look everywhere. The core gives you most of it. What is left is what each system draws itself.

## What your computer can build

| Computer | Desktop app | Android, Android TV | iPhone, iPad, Mac, Apple TV |
|---|---|---|---|
| Windows | yes | yes | no |
| Linux | yes | yes | no |
| Mac | to look at it | yes | yes |

You do not need all of them. **Change what you can run; for the rest you have two honest ways:**

- write the other systems too, following the neighbour code exactly, and say in the pull request "written, not built". GitHub does not build the Apple and Android apps for you, a maintainer will;
- or leave them and write "still missing on …". A maintainer adds it.

Never write "works on" for something you did not see.

## The same page

iPhone, iPad and Mac share their files.

| Page | Core | iPhone, iPad, Mac | Apple TV | Android | Android TV | Windows, Linux |
|---|---|---|---|---|---|---|
| Start | `crates/swiftly-vm/src/home.rs` | `Sources/Shared/HomeView.swift` | `Sources/tvOS/HomeView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/StartPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvStart.kt` | `crates/swiftly-desktop/src/home.rs` |
| Library | `crates/swiftly-vm/src/library.rs` | `Sources/Shared/MainView.swift` | `Sources/tvOS/LibraryView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/LibraryPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvPages.kt` | `crates/swiftly-desktop/src/library_screen.rs` |
| Film | `crates/swiftly-vm/src/detail.rs` | `Sources/Shared/BrowseViews.swift` | `Sources/tvOS/DetailView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/TitlePage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvTitle.kt` | `crates/swiftly-desktop/src/detail_screen.rs` |
| Series | `crates/swiftly-vm/src/series.rs` | `Sources/Shared/SeriesView.swift` | `Sources/tvOS/SeriesView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/SeriesPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvSeries.kt` | `crates/swiftly-desktop/src/series_screen.rs` |
| Search | `crates/swiftly-vm/src/search.rs` | `Sources/Shared/SearchView.swift` | `Sources/tvOS/SearchView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/SearchPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvSearch.kt` | `crates/swiftly-desktop/src/search_screen.rs` |
| Player | `crates/swiftly-vm/src/player.rs` | `Sources/iOS/PlayerScreen.swift` | `Sources/tvOS/PlayerScreen.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/PlayerPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvPlayer.kt` | `crates/swiftly-desktop/src/player_screen.rs` |
| Downloads | `crates/swiftly-vm/src/downloads_vm.rs` | `Sources/Shared/DownloadsView.swift` | – | `Android/phone/src/main/java/de/paulherter/swiftly/DownloadsPage.kt` | – | `crates/swiftly-desktop/src/downloads_screen.rs` |
| Live TV | `crates/swiftly-vm/src/livetv_vm.rs` | `Sources/Shared/LiveTVView.swift` | `Sources/tvOS/TVLiveGuide.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/LiveTvPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvLive.kt` | `crates/swiftly-desktop/src/live_tv.rs` |
| Sign-in | `crates/swiftly-vm/src/login_flow.rs` | `Sources/Shared/LoginFlowView.swift` | `Sources/tvOS/TVLoginFlow.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/LoginFlowPage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvLoginFlow.kt` | `crates/swiftly-desktop/src/login_flow.rs` |
| Settings | `crates/swiftly-vm/src/settings_tree.rs` | `Sources/Shared/ProfileView.swift` `Sources/Shared/SettingsView.swift` `Sources/Shared/PlaybackSettingsView.swift` | `Sources/tvOS/ProfileView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/ProfilePage.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvProfile.kt` | `crates/swiftly-desktop/src/settings_window.rs` |
| Navigation | `crates/swiftly-vm/src/app_tabs.rs` | `Sources/Shared/MainView.swift` | `Sources/tvOS/MainView.swift` | `Android/phone/src/main/java/de/paulherter/swiftly/MainView.kt` | `Android/phone/src/main/java/de/paulherter/swiftly/tv/TvMain.kt` | `crates/swiftly-desktop/src/shell.rs` |

## When systems may differ

Only for one of three reasons: **input** (thumb, pointer, remote), **distance** (hand, desk, sofa), **window size**. "It was easier" is not one. Which layout has what is in [DESIGN.md](../../../DESIGN.md), section 11.

A settings row that a system does not have is decided in the core (`shows_on` in `crates/swiftly-vm/src/settings_tree.rs`), not hidden in a screen.

## Take a change over

1. Finish it on one system, the one from the issue or the one you can run. Do not carry over something unproven.
2. Is part of it a rule, a text or a condition? Move that into the core first.
3. Find the same page in the table. Search for what the old code did: the key, the text, the name of the component.
4. Build it with that system's own components from [COMPONENTS.md](../../../COMPONENTS.md). Do not copy numbers from another system.
5. Compare the pictures side by side: same order, same words, same states, same result of every press. On the TV also: can the remote reach everything, and does "back" return to the same place?
6. List in the pull request: seen on, built only, not touched.
