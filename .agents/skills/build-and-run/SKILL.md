---
name: build-and-run
description: Set up, build, run and test Swiftly Player on Windows, Linux, iPhone, iPad, Mac, Apple TV, Android and Android TV, only the part that changed, with a test server and free content. Use before the first build, to see a change running, to take pictures, or when a build fails.
---

# Build and run

Run everything from the repository root. `./dev` (Windows: `.\dev`) lists the commands; each one shows what it calls before it runs. The Rust version is pinned; `rustup` fetches it on the first build.

Before the first build: `./dev doctor`, for the phones and TVs `./dev doctor android` or `./dev doctor apple`. It installs nothing. Show the person the lines it prints.

**The cheapest proof first:** `./dev check` (seconds) → `./dev test` → `./dev demo` → the app of the system you changed.

## A server to test with

```
./dev server
```

A small server on this computer with invented titles and free pictures. User `demo`, password `demo`. Address: `http://localhost:8096`, from the Android emulator `http://10.0.2.2:8096`. More options, like an empty or huge library: `.agents/skills/break-the-ui/SKILL.md`. Leave it running while you work. Never use a real server.

## Which part

| You changed | See it with |
|---|---|
| anything in `crates/`, whatever system it is for | `./dev demo`: the core is the same everywhere, and this is the fastest way to look at it |
| `translations/` | `./dev texts`, then `./dev demo` |
| `Sources/`, `Packages/SwiftlyDesign` | `./dev iphone`, `./dev ipad`, `./dev appletv` |
| `Android/` | `./dev android` |

`./dev test` runs the tests for your change, `./dev test --list` only names them.

## Core

One crate, or one test of it: `cargo test -p swiftly-vm`, `cargo test -p swiftly-vm <part of the name>`. `cargo test --workspace` runs everything; GitHub does that for you. A test you did not touch is red? Run it once in a clone without your change. Red there too: name it in the pull request and leave it. `unwrap()` and `expect()` are not allowed, in tests neither: `let … else { panic!("…") }`.

## Windows and Linux

`./dev demo` opens the whole app with built-in content, `./dev run` the real app with the page to sign in. Both keep a folder of their own, apart from the installed app. The app speaks the language of your computer, `SWIFTLY_LANGUAGE=en` in front changes that; the invented film titles stay German. On Windows start the app only with `.\dev`: after a plain `cargo run` it closes at once with "has overflowed its stack".

**A picture without a window**, also on a Mac and also of the phone and TV form of this app:

```
./dev picture page.png
./dev picture tv.png --form tv --size 1920x1080
```

All options: `cargo run -q -p swiftly-desktop --features mpv -- --help`. A run of your own with `--frames`, `--script` or `--quit-after` needs `SWIFTLY_CONFIG_DIR=build/profile` in front; `./dev picture` sets it.

**Pictures the tests compare** (the `golden` folder in `crates/swiftly-ui/tests`): one that shows your change turns red. First run without the variable and read which ones; then

```
SWIFTLY_BLESS=1 cargo test -p swiftly-desktop --test it forms_golden    # pages of the settings; or the name of your red test, with its crate
```

writes them again. The test stops at the first picture that differs, so run it again afterwards and compare the whole folder with `git status`. Look at every new picture. One that has nothing to do with your change must not change: `git restore` it and find out why.

The desktop app on a Mac is only a quick way to look at that code. The real Mac app is the next section.

## iPhone, iPad, Apple TV, Mac

Needs a Mac with an Apple chip, Xcode and `xcodegen`; `./dev doctor apple` says what is missing. `./dev iphone`, `./dev ipad` and `./dev appletv` build the core when it changed, then the app, and open it in the simulator. `./dev mac` builds the Mac app, which is the iPad app built for the Mac, and opens it. These commands build for the simulator and for this Mac, not for an iPhone, iPad or Apple TV of your own.

Run the command again after every change; it builds the core only when something in `crates/` changed. It also writes `Swiftly.xcodeproj`, so after the first time you can work in Xcode or build by hand:

```
xcrun simctl list devices available  # choose a simulator you have
xcodebuild -project Swiftly.xcodeproj -scheme Swiftly-iOS -destination 'platform=iOS Simulator,name=<your iPhone or iPad>' -quiet build
xcodebuild -project Swiftly.xcodeproj -scheme Swiftly-tvOS -destination 'platform=tvOS Simulator,name=<your Apple TV>' -quiet build
```

Or open `Swiftly.xcodeproj` and press Run. Leave the simulator open between builds; starting it takes longer than the app. The project file is generated and stays out of commits.

After changing an exported type in `crates/swiftly-uniffi`: `cargo run --locked -p xtask -- swift-bindings --features share --write`, and commit the result.

A picture: `xcrun simctl io booted screenshot page.png`.

## Android and Android TV

Needs Android Studio with its SDK and NDK 27, and `cargo-ndk`; `./dev doctor android` says what is missing. `./dev android` builds the core when it changed, then the app, and opens it on the connected device or emulator. The single steps, after `source Werkzeuge/android-environment.sh`:

```
Werkzeuge/rust-kern-android.sh       # the core; again after every change in crates/
cd Android
./gradlew :phone:installDirectDebug
./gradlew :phone:testDirectDebugUnitTest
```

One app for phone, tablet and TV. Use a TV emulator for the TV screens. A picture: `adb exec-out screencap -p > page.png`.

## Texts

`./dev texts` writes the files the apps read and checks all of them; commit them with your change. Only for a new text, once before it:

```
cargo run --locked -q -p swiftly-l10n --features supporter-key --bin l10n -- fill --mark-fresh de "<key>"
```

## When it does not build

| You see | Do |
|---|---|
| Apple: missing symbols or types from the core | delete the folder `Packages/SwiftlyCore/SwiftlyCoreFFI.xcframework`, then the same `./dev` command again |
| Kotlin: missing `rustcore` types | `Werkzeuge/rust-kern-android.sh` |
| `swift-bindings … --check` fails | the same command with `--write` |
| "no folder of its own was chosen" on desktop | a run for pictures or a script needs `SWIFTLY_CONFIG_DIR=build/profile` in front |
| "No media engine" on desktop | libmpv is missing: `./dev doctor` |
| A test fails that you did not touch | run it once in a clone without your change; if it is red there too, name it in the pull request |
| Pictures of tests differ in German and English | run through `cargo`: it sets the language of the tests |
