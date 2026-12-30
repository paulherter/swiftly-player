# 🛠️ Building

## Run the app

```bash
./dev doctor    # says what is missing on this computer, and how to get it
./dev run       # builds and starts the real app
./dev demo      # the same without a server, with invented films
```

[Contributing](../CONTRIBUTING.md) leads through it step by step. This page has what lies behind it.

**The first build takes long:** a few minutes on a fast computer, half an hour or more on an old one, and it needs about 10 GB of free space. Later builds take seconds. A build of your own keeps its settings and sign-ins apart from an installed Swiftly Player; the terminal names the folder.

**On Windows start it only with `.\dev`,** as above; `.\dev doctor` prints the `winget` lines for what is missing. If you use the plain `cargo run` anyway, the app builds, but closes right at the start with "has overflowed its stack": nothing is broken, run `.\dev run` instead.

**By hand, without `./dev`, on Linux and Mac:** install the packages of your system and [Rust](https://rustup.rs), then run the last command.

| System | Packages |
|---|---|
| Fedora | `sudo dnf install -y git curl gcc gcc-c++ cmake pkgconf-pkg-config fontconfig-devel mpv-libs` |
| Ubuntu, Debian | `sudo apt install -y git curl build-essential cmake pkg-config libfontconfig1-dev libmpv2` (Ubuntu 22.04: `libmpv1`) |
| Arch | `sudo pacman -S --needed git curl base-devel cmake pkgconf fontconfig mpv` |
| Mac | `xcode-select --install`, then `brew install cmake mpv` |

```bash
cargo run -p swiftly-desktop --features mpv -- --app
```

The finished file is `target/debug/swiftly-desktop`, on Windows after `.\dev run` it is `target\debug\swiftly-desktop.exe`. Start it with `--app`; without it a small demo opens. On Windows, films need `libmpv-2.dll` next to that file: copy it from the portable zip on the [releases page](https://github.com/paulherter/swiftly-player/releases).

**Android** needs a Mac or Linux (on Windows use WSL) and [Android Studio](https://developer.android.com/studio), with "NDK (Side by side)" in version 27 from its SDK Manager. `./dev android` builds the core and the app and opens it on the connected phone, TV or emulator.

**iPhone, iPad, Apple TV and Mac** need a Mac with an Apple chip and Xcode 26 or newer. `./dev iphone`, `./dev ipad` and `./dev appletv` open the app in the simulator, `./dev mac` opens the Mac app (close an installed one first). These commands build for the simulator and for this Mac, not for an iPhone, iPad or Apple TV of your own.

## If it does not start

`./dev doctor` finds missing programs by itself. The words on the left are what the terminal or the app says.

| You see | Do |
|---|---|
| "swiftly-desktop: stopped, no folder of its own was chosen (thread 'main'). Tests and check runs never use the profile of the person at this computer: set SWIFTLY_CONFIG_DIR to a fresh folder, or open the core with store::open_in_config_dir." | Your copy of the code is older: get the newest with `git pull`. The app then starts without it. Only runs that work by themselves, like the ones with `--frames` or `--script`, still need `SWIFTLY_CONFIG_DIR=build/profile` in front of the command; in PowerShell run `$env:SWIFTLY_CONFIG_DIR = "build/profile"` first |
| "this is the demo with built-in content, not the real app" | You want the real app: `./dev run`. By hand, `-- --app` is missing at the end of the command |
| `cargo build` is done, but where is the app? | It only builds. The file is `target/debug/swiftly-desktop` (`target\debug\swiftly-desktop.exe`), with `--release` it is in `target/release`. Start it with `--app` |
| "`cargo run` could not determine which binary to run" | `-p swiftly-desktop` is missing |
| "could not find `Cargo.toml`" | You are not in the folder of the code: `cd swiftly-player` |
| "cargo: command not found" | Rust is missing, or this terminal is older than Rust: open a new one |
| "rustc … is not supported by the following packages" | This is the Rust of your distribution. Install Rust with [rustup](https://rustup.rs); the right version then comes by itself |
| "linker `cc` not found", "The pkg-config command could not be found" or "The system library `fontconfig` required by crate `yeslogic-fontconfig-sys` was not found" | The packages for your system are missing, see the table above |
| "linker `link.exe` not found" (Windows) | The Visual Studio Build Tools are missing or have no C++ part, `.\dev doctor` prints the line that installs them |
| "has overflowed its stack" (Windows) | You started it with `cargo run`, or built it with `cargo build`. Windows gives such a build too little room. Use `.\dev run` or `.\dev demo`, they take care of it |
| "this build cannot play video" | `--features mpv` is missing in the command |
| "no video, libmpv not found" | Linux: install `mpv-libs` (Fedora), `libmpv2` (Ubuntu, Debian), `libmpv1` (Ubuntu 22.04) or `mpv` (Arch). Mac: `brew install mpv`. Windows: put `libmpv-2.dll` next to the `.exe`, it is in the portable zip on the [releases page](https://github.com/paulherter/swiftly-player/releases) |
| "Failed to create surface for any enabled backend" or "no GPU adapter" | There is no graphics driver with Vulkan or OpenGL: install `mesa-vulkan-drivers` (`vulkan-swrast` on Arch) |
| "neither WAYLAND_DISPLAY nor WAYLAND_SOCKET nor DISPLAY is set" | You are in a terminal without a desktop, for example over SSH. Start it on the computer itself |
| "No space left on device" | Free about 10 GB. `cargo clean` empties `target/` |
| "Permission denied" for `./dev` | The file lost its right to be started, for example in a downloaded zip: `sh dev doctor`, and so on |
| The app speaks German | Start it with `./dev`, or write `SWIFTLY_LANGUAGE=en` in front of the command |

Something else? Ask in an [issue](https://github.com/paulherter/swiftly-player/issues/new/choose) or on [Discord](https://discord.gg/MeGwfv3UwN), with the last twenty lines of the terminal and the name of your system.

<br>

## What is built with what

The shared core and the Windows and Linux app are Rust. The Apple apps are
SwiftUI on top of the Rust core, and the Android app is Kotlin on top of it.
Rust 1.99.0 is pinned in `rust-toolchain.toml`; `rustup` installs it on the
first `cargo` call.

<br>

## Rust: tests and checks

```bash
cargo test --workspace        # the whole core and both desktop UIs, no device needed
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
```

On Linux, `pkg-config` and the fontconfig development headers
(`libfontconfig1-dev` on Debian and Ubuntu) must be installed; the text engine
links fontconfig.

<br>

## Desktop (Windows and Linux)

The app is `crates/swiftly-desktop`: its own Rust UI in a winit window, drawn
with wgpu, and video through libmpv. libmpv is loaded at run time, so it is not
needed to build, only to play. Without the `mpv` feature the app builds but has
no video.

```bash
cargo build -p swiftly-desktop --release --features mpv
```

The binary is `target/release/swiftly-desktop`.

- **Linux:** install libmpv (`libmpv2` on Debian and Ubuntu, `mpv-libs` on
  Fedora, `mpv` on Arch). The app looks for `libmpv.so.2`; set `SWIFTLY_LIBMPV`
  to a full path to use another one.
- **Windows:** put `libmpv-2.dll` next to the `.exe`. The build used for the
  releases is named in [Players](Players.md). Build on Windows with the command
  above, or cross-compile from Linux with
  [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin):

  ```bash
  cargo xwin build --release --target x86_64-pc-windows-msvc -p swiftly-desktop --features mpv
  ```

### Packages

```bash
SWIFTLY_FINAL=1 Werkzeuge/package-desktop.sh   # the finished version
SWIFTLY_BETA=9 Werkzeuge/package-desktop.sh    # beta 9 of it
```

One of the two is required: a beta is packed as `<version>~beta9`, so that the
finished version replaces it later.

Run on Linux, it writes to `target/desktop-dist`:

- `.tar.gz`, `.deb` and `.rpm` for Linux (needs `dpkg-deb` and `rpmbuild`). With
  Podman installed, the binary is built in an Ubuntu 22.04 container so it runs
  on older glibc; `SWIFTLY_NATIVE_LINUX_BUILD=1` builds on the host instead.
  `SWIFTLY_LINUX_ONLY=1` stops after these three.
- A Windows `Setup.exe` (NSIS) and a portable `.zip`, cross-compiled with
  `cargo xwin` (needs `makensis` and `zip`). `libmpv-2.dll` is read from
  `SWIFTLY_LIBMPV_DLL` (default `~/swiftly-vendor/libmpv-2.dll`); without it the
  Windows packages are skipped.

The script stops if `MARKETING_VERSION` in `project.yml` and the version in
`crates/swiftly-desktop/Cargo.toml` differ.

### A server for development

```bash
cargo xtask fixture-server --port 8096 --real-shapes
```

starts a small Jellyfin-shaped server (user `demo`, password `demo`) with libraries, films, series, pictures and a short playable
clip. Sign in to it from any build. `--real-shapes` adds the odd cases a real
server has, such as a missing film or two libraries with the same titles. The
other switches (`--big`, `--mode`, `--latency-ms`) are listed at the top of
`xtask/src/fixture_server.rs`.

<br>

## Apple (iPhone, iPad, Apple TV, Mac)

A Mac with an Apple chip, Xcode 26 or newer, and `xcodegen` (`brew install xcodegen`).
The `.xcodeproj` is generated, not checked in. The apps link the Rust core as a
binary framework (`Packages/SwiftlyCore/SwiftlyCoreFFI.xcframework`), which is not
checked in either. One command makes all of it, builds the app and opens it:

```bash
./dev doctor apple   # says what is missing
./dev iphone         # or: ipad, appletv, mac
```

Afterwards you can open `Swiftly.xcodeproj` in Xcode. After a change under `crates/`
run the command again.

The Apple player is AetherEngine, an LGPL component. `Packages/AetherEngine`
holds our modified copy of release 7.58.0 and is compiled with the app; what
differs from upstream is in `Packages/AetherEngine/SWIFTLY-CHANGES.md`. To use
your own version, change that folder, or name the original package in
`Packages/SwiftlyAether/Package.swift`, and build the app again. Its FFmpeg
frameworks are Swift packages that Xcode resolves on the first build.
`cd Packages/SwiftlyAether && swift test` runs the tests of the player part. The Swift package tests run with `cd Packages/JellyfinKit && swift test`; they need a Mac, as only the Apple apps use that package.

<br>

## Android

JDK, the Android SDK and NDK 27 are needed; `Werkzeuge/android-environment.sh`
sets them up for the shell (the scripts below are written for a Mac). The Rust core is built first, as
`libswiftly_uniffi.so` for each ABI plus the Kotlin bindings, into
`build/android-core`:

```bash
Werkzeuge/rust-kern-android.sh          # needs cargo-ndk and the Android Rust targets
cd Android && ./gradlew :phone:assembleDirectDebug
```

Android uses Media3 with an FFmpeg audio decoder that
`Werkzeuge/media3-ffmpeg-bauen.sh` builds. Which engine plays on which system
is in [Players](Players.md).

<br>

## Where the code lives

```
crates/                 The Rust core (server access, playback rules, view models) and the UI crates
crates/swiftly-desktop/ Windows and Linux app
xtask/                  Build helpers: Apple framework, packaging, the fixture server
Packages/SwiftlyCore/   Swift wrapper around the Rust core
Packages/JellyfinKit/   Swift logic and tests used by the Apple apps
Sources/Shared/         SwiftUI shared by the Apple platforms
Sources/iOS/, tvOS/, macOS/  Entry points and views per platform
Android/                Kotlin app and the bindings to the core
Linux/, Windows/        Install scripts and the earlier desktop app (being retired)
```

Anything that decides *behaviour* belongs in the shared core, not in a view,
including rules that look like presentation: what a player does at the end of an
episode, how a resume position is chosen, which file counts as played. The core
has tests that run without a simulator or a device.

The Jellyfin OpenAPI description is not included; fetch it from any server at
`/openapi.json` if you need it.
