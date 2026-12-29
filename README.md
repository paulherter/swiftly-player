<div align="center">

<a href="https://swiftlyplayer.com"><img src=".github/images/banner.webp" alt="Swiftly Player: your player for Jellyfin, Plex and Emby" width="100%"></a>

<p>
For iPhone, iPad, Apple TV, Mac, Android, Android TV, Linux and Windows.<br>
Every file plays as Direct Play or Direct Stream, never transcoded.
</p>

<p>
<a href="https://apps.apple.com/app/id6806824067"><img src=".github/images/app-store-badge.svg" alt="Download on the App Store" width="144" height="48"></a>&nbsp;&nbsp;<a href="https://play.google.com/store/apps/details?id=de.paulherter.swiftly"><img src=".github/images/google-play-badge.svg" alt="Get it on Google Play" width="161" height="48"></a><br>
<a href="https://swiftlyplayer.com/supporter/"><img src=".github/images/support-button.png" alt="Buy us a coffee" width="314" height="48"></a>
</p>

<p>
<sub>Swiftly is free and open source. <a href="https://swiftlyplayer.com/supporter/">Become a Supporter</a> to help keep it going.</sub>
</p>

<p>
<sub><a href="https://testflight.apple.com/join/BKtrBmbz">Beta for iPhone, iPad, Mac and Apple TV</a> · <a href="https://play.google.com/apps/testing/de.paulherter.swiftly">Android beta</a> · <a href="ROADMAP.md">Roadmap</a> · <a href="#android">Android</a> · <a href="#windows">Windows</a> · <a href="#linux">Linux</a> · <a href="https://discord.gg/MeGwfv3UwN">Discord</a></sub>
</p>

</div>

<br>

**Swiftly Player is a free, native client for your own media server:
Jellyfin, and in beta also Plex and Emby. It is meant to be plain, and to
just work.**

It opens, it finds your library, it plays. Most of it is the ordinary things
done properly, instead of a hundred switches nobody ever touches. Underneath,
it works to **never make your server transcode**, so the picture stays
untouched and your server stays cool.

It is one app for iPhone, iPad, Apple TV, Mac, Android, Android TV, Linux and
Windows, with the same look on every one of them: Direct Play, Picture in
Picture, several accounts on one server, and a running film that follows you
from one device to the next.

<img src=".github/images/05-platforms.webp" alt="Swiftly Player on the Mac and the iPhone" width="100%">

<br>

## Screenshots

<table>
<tr>
<td width="25%"><img src=".github/images/screens-home.webp" alt="Home"></td>
<td width="25%"><img src=".github/images/screens-movie.webp" alt="Film page"></td>
<td width="25%"><img src=".github/images/screens-look.webp" alt="Choose your look"></td>
<td width="25%"><img src=".github/images/screens-profile.webp" alt="Profile and servers"></td>
</tr>
<tr>
<td align="center"><sub>Home</sub></td>
<td align="center"><sub>Film page</sub></td>
<td align="center"><sub>Looks</sub></td>
<td align="center"><sub>Profile and servers</sub></td>
</tr>
</table>

<br>

## What is new: the 1.2.0 beta

Version 1.2.0 is in beta. The new design arrives device by device: each finished
platform goes out as a beta first, and the stores follow together.

| Platform | 1.2.0 beta |
|---|---|
| iPhone, iPad, Apple TV | in beta on [TestFlight](https://testflight.apple.com/join/BKtrBmbz) |
| Mac | in beta on [TestFlight](https://testflight.apple.com/join/BKtrBmbz), the same link: open it on the Mac |
| Windows, Linux | in beta on the [releases page](https://github.com/paulherter/swiftly-player/releases), marked *Pre-release* |
| Android, Android TV | the [Google Play beta](https://play.google.com/apps/testing/de.paulherter.swiftly) is open; the new design follows |

- **New design.** One quiet glass style for buttons, menus and sheets, a new tab
  bar, detail pages that open with a zoom from the cover, and simpler settings.
- **Rebuilt player menus** (Settings, Subtitles and Audio, Episodes and Chapters)
  and a tidier control bar. On the iPhone, swiping seeks from where you are.
- **Sort libraries ascending or descending**; the choice stays after a restart.
- **Offline:** without a connection, Start shows your downloads first.
- **Settings** for hiding the Next Episode button, switching Live TV off, and
  resetting the Home layout or the subtitle look.

The full list is in the [changelog](CHANGELOG.md); everything planned and done
is in the [roadmap](ROADMAP.md). Version 1.1.1 is the current release in the stores.

<br>

## Three things you will not find elsewhere

### Continue on this device

<img src=".github/images/01-continue.webp" alt="Hand a running film over to another device" width="100%">

You are watching on the Apple TV. You get up, take your phone, and there is a
badge next to your profile picture. **Tap it, and the film carries on here,
from the same second.** The television stops on its own; you do not pause
anything, you do not scroll to find where you were.

It works in every direction: TV to phone, phone to Mac, Mac to TV, Android
included. If two of your devices are playing, Swiftly asks which one you meant.
Only your own account is offered, and only devices that are reachable.

### Several accounts on one server

Your household has one server and several accounts on it. Swiftly holds **all
of them at once**. Above "Sign out" there is "Add another account", and a strip
at the top of your profile switches between them: **no password, no signing
out, no waiting.** Continue Watching, Next Up and everything else change with
the account. Signing out affects only the account you are on.

### Every Apple TV profile keeps its own login

Switch the tvOS profile, and Swiftly is in that person's account: their
Continue Watching, their watched marks, their Top Shelf. Nobody signs anything
in or out; the television already asked who is watching.

<br>

## Everything else

### Watching

<img src=".github/images/02-direct-play.webp" alt="Direct Play mark on the film page" width="100%">

- **Never transcode.** The device profile declares containers, codecs and every
  subtitle format, so the server has no reason to re-encode. Undeclared
  subtitles are the most common cause of a needless transcode.
- **Resume** where you stopped, with the next episode following on its own.
- **Skip intro and recap** where your server knows about them.
- **Audio and subtitle tracks** switch while the film keeps running.
- **Playback speed**, with the position reported back to the server as you
  watch.

<img src=".github/images/03-subtitles.webp" alt="Subtitles and audio menu in the player" width="100%">

### Finding things

<img src=".github/images/04-seerr.webp" alt="Requesting a missing film through Seerr" width="100%">

- **Several libraries** of the same kind; the app remembers which one you were in.
- **Search** across your libraries, with the season and episode you meant.
- **Collections** next to your libraries.
- **Requests through Seerr** for movies and shows that are missing.
- **Top Shelf**<sup>1</sup>: what you were watching sits above the app icon.

### On your devices

- **Picture in Picture**<sup>2</sup>, **lock screen and Control Centre**<sup>2</sup>
  with artwork and controls, and **media keys**<sup>3</sup>.
- **Quick Connect**, so you never type a password with a television remote.
- **Custom HTTP headers** per server, for Cloudflare Access, Authelia or
  Pangolin in front of your server. They go with every request to that server
  and nowhere else.
- **Downloads** in the quality you choose, for watching offline.

### Yours

- **No account with us, no ads, no tracking.** Nothing leaves your device
  except the requests to the server you enter yourself.
- **Free and open source**, MPL-2.0. All features are free, for everyone.

<sub>1 Apple TV · 2 iPhone, iPad, Android · 3 Linux, Windows, Mac</sub>

<br>

## Platforms and downloads

One app, one design, sized for the screen you are on. The logic (server access,
device profile, playback rules, settings, downloads) is one Rust core shared by
all eight platforms; only the views differ, and only where distance, input or
window size demand it.

| Platform | Where to get it |
|---|---|
| iPhone, iPad, Mac, Apple TV | [App Store](https://apps.apple.com/app/id6806824067), one download for all four. The newest version lands first on [TestFlight](https://testflight.apple.com/join/BKtrBmbz). |
| Android, Android TV | [Google Play](https://play.google.com/store/apps/details?id=de.paulherter.swiftly), or an APK from the [releases page](https://github.com/paulherter/swiftly-player/releases), see [Android](#android) |
| Linux | `.deb`, `.rpm` and `.tar.gz` from the [releases page](https://github.com/paulherter/swiftly-player/releases), see [Linux](#linux) |
| Windows | installer and portable zip from the [releases page](https://github.com/paulherter/swiftly-player/releases), see [Windows](#windows) |

<br>

## Android

For phones and Android TV, Android 9 or newer. Same app as on the iPhone:
Direct Play through Media3, downloads, continue on this device, several
accounts, Seerr, skip intro, Picture in Picture and Quick Connect. Android TV
follows the Apple TV app screen by screen.

**Google Play** is the easiest way: search for Swiftly Player in the Play Store
on your phone or on your TV, or open the
[store page](https://play.google.com/store/apps/details?id=de.paulherter.swiftly).

**Rather install it yourself?** Each release on the
[releases page](https://github.com/paulherter/swiftly-player/releases) carries
two APKs, each for phones and Android TV. On a TV without a browser, use an app
like Downloader or `adb install`.

| File | What it is |
|---|---|
| `Swiftly-Player-<version>-Android-Google-Play-version.apk` | The build that is on Google Play, with Google Play Billing for the Supporter subscription. Use this one with [Obtainium](https://obtainium.imranr.dev). |
| `Swiftly-Player-<version>-Android-without-Google-Play.apk` | The same app without any Google Play component and without the BILLING permission. A Supporter key from the website unlocks the Supporter extras. |

Both are the same app with the same package name, signed with different keys,
so they cannot be installed over each other: uninstall one before installing
the other.

<br>

## Linux

Download the package for your distribution from the
**[releases page](https://github.com/paulherter/swiftly-player/releases)**
(the newest version is at the top; betas are marked *Pre-release*) and install
it. The checksums are listed with each release.

| Distribution | File | Install |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS, elementary, Zorin | `swiftly-jellyfin_<version>_amd64.deb` | `sudo apt install ./swiftly-jellyfin_<version>_amd64.deb` |
| Fedora, Nobara, RHEL, Rocky, AlmaLinux, openSUSE | `swiftly-jellyfin-<version>-1.x86_64.rpm` | `sudo dnf install ./swiftly-jellyfin-<version>-1.x86_64.rpm` (openSUSE: `sudo zypper install ./…`) |
| Arch, CachyOS, Manjaro and everything else | `swiftly-player-<version>-linux-x64.tar.gz` | unpack it and run `./install.sh` (for your user, no root; `./install.sh --uninstall` removes it). It then shows up as "Swiftly Player" in the app menu and the search. `./swiftly-player` starts it without installing. |

The packages keep the name `swiftly-jellyfin` from the time the app was called
Swiftly for Jellyfin, so a new package replaces an older one in place.

To build it yourself with Cargo, see [Building](Documentation/Building.md).
`Werkzeuge/package-desktop.sh` makes the same `.deb`, `.rpm` and `.tar.gz`.

**Requirements: libmpv (package `libmpv2` or `mpv-libs`, depending on the
distribution), glibc 2.35 or newer, and a graphics driver with Vulkan or
OpenGL.** The `.deb` and `.rpm` pull libmpv in; with the `.tar.gz` you install
it yourself. glibc 2.35 means Debian 12, Ubuntu 22.04 and everything newer.

<details>
<summary>Package source for apt, dnf, pacman and zypper</summary>

The package source still carries the earlier 1.0.x release line and is not
updated for 1.1. Install 1.1 from the releases page as described above.

> **Renamed in September 2026.** The app used to be called Swiftly for
> Jellyfin. The packages keep the name `swiftly-jellyfin`, so the commands
> below are unchanged.
>
> **If you added the package source before the rename**, the address moved.
> Point it at the new one — it is one line, and updates keep arriving with your
> normal system update:
>
> ```sh
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/apt/sources.list.d/swiftly.list   # apt
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/yum.repos.d/swiftly.repo          # dnf
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/pacman.conf                       # pacman
> ```
>
> The old address still answers, but it is no longer this project — it is a
> separate repository that lives on. Nothing will fail, and that is the
> awkward part: your package manager keeps getting valid replies, just from
> somewhere else, and you stop receiving updates without ever seeing an
> error.

**Debian, Ubuntu, Linux Mint, Pop!_OS, elementary, Zorin**

```sh
sudo install -d -m755 /etc/apt/keyrings
curl -fsSL https://paulherter.github.io/swiftly-player/swiftly.gpg | sudo tee /etc/apt/keyrings/swiftly.asc >/dev/null
echo "deb [arch=amd64 signed-by=/etc/apt/keyrings/swiftly.asc] https://paulherter.github.io/swiftly-player/deb ./" | sudo tee /etc/apt/sources.list.d/swiftly.list
sudo apt update && sudo apt install swiftly-jellyfin
```

**Fedora, Nobara, RHEL, Rocky, AlmaLinux**

```sh
sudo tee /etc/yum.repos.d/swiftly.repo <<'EOF'
[swiftly]
name=Swiftly Player
baseurl=https://paulherter.github.io/swiftly-player/rpm
enabled=1
gpgcheck=1
gpgkey=https://paulherter.github.io/swiftly-player/swiftly.gpg
EOF
sudo dnf install swiftly-jellyfin
```

**Arch, CachyOS, Manjaro, EndeavourOS, Garuda**

```sh
curl -fsSL https://paulherter.github.io/swiftly-player/swiftly.gpg | sudo pacman-key --add -
sudo pacman-key --lsign-key 5F31DEC1EAFF1AFFEA267E50B2ACD5E1D4945099
sudo tee -a /etc/pacman.conf <<'EOF'

[swiftly]
SigLevel = Required DatabaseOptional
Server = https://paulherter.github.io/swiftly-player/arch
EOF
sudo pacman -Sy swiftly-jellyfin
```

**openSUSE Tumbleweed**

```sh
sudo rpm --import https://paulherter.github.io/swiftly-player/swiftly.gpg
sudo zypper addrepo -f https://paulherter.github.io/swiftly-player/rpm swiftly
sudo zypper install swiftly-jellyfin
```

The packages are signed; the key's fingerprint is
`5F31 DEC1 EAFF 1AFF EA26  7E50 B2AC D5E1 D494 5099`.

</details>

**Why packages and not a Flatpak.** Measured, not assumed: the GNOME 48
runtime carries not a single libmpv library. A Flatpak would have to build mpv
and its FFmpeg itself.

<br>

## Windows

**[Download the installer](https://github.com/paulherter/swiftly-player/releases)**
(`Swiftly-Player-<version>-win-x64-Setup.exe`), Windows 10 and 11, 64-bit. The
newest version is at the top of the page; betas are marked *Pre-release*. It installs over an
older version and updates itself: Settings → Check for updates asks GitHub for a
newer version, downloads the installer and runs it.

Prefer no installation? `Swiftly-Player-<version>-win-x64-portable.zip` holds the
same program: unzip it anywhere and run it.

The installer puts Swiftly in Program Files (or your own folder if you run it
without admin rights), adds a Start menu entry and an optional desktop icon,
and comes with a proper uninstall.

**Windows will warn you the first time.** SmartScreen shows a blue box saying
the publisher is unknown: click **More info**, then **Run anyway**. The
installer carries no paid code-signing certificate, which is all that warning
says. Jellyfin's own desktop app is in the same position. The checksum is
listed with each release so you can verify the download.

It is the same program as on Linux, built from the same Rust code. libmpv ships
inside the installer and the zip.

<br>

## Building from source

```bash
git clone https://github.com/paulherter/swiftly-player.git
cd swiftly-player
cargo test --workspace                                   # the Rust core and the desktop UI
cargo build -p swiftly-desktop --release --features mpv  # the Windows and Linux app, libmpv is needed to play
```

- **Windows and Linux:** `crates/swiftly-desktop`, built with Cargo as above;
  `Werkzeuge/package-desktop.sh` makes the `.deb`, `.rpm`, `.tar.gz`,
  installer and zip.
- **Apple:** Xcode 26 or newer and `xcodegen`. `Werkzeuge/rust-kern.sh` builds
  the Rust core framework and generates `Swiftly.xcodeproj`; then build the
  `Swiftly-iOS`, `Swiftly-tvOS` or `Swiftly-macOS` scheme.
- **Android:** JDK, Android SDK and NDK 27. `Werkzeuge/rust-kern-android.sh`
  builds the core for Android, then `cd Android && ./gradlew :phone:assembleDirectDebug`
  (or `assemblePlayDebug` for the Google Play flavor).

Rust 1.99.0 is pinned in `rust-toolchain.toml`. The steps in full, including a
fake Jellyfin server for development, are in
[Documentation/Building.md](Documentation/Building.md).

<br>

## Contributing

Bug reports, translations and pull requests are welcome. The one rule: **a
change that makes the server transcode will not be merged.** Keep one change
per pull request, put logic in the shared core (`crates/`) rather than copying
it into a platform, and say how you tested it.
**New here? Start with
[Your first contribution](CONTRIBUTING.md#your-first-contribution)**: branch, build,
test, and what happens to your pull request. [CONTRIBUTING.md](CONTRIBUTING.md) also
has the layout of the repository and the rules for changes.

Pull requests are merged on GitHub as they are, so your commits and your name stay
in the history, and we answer within a few days. `main` always has the code of
the newest beta: every beta lands here as its own commit, tagged `vX.Y.Z-beta.N`
and listed as a pre-release. Please also read the
[Code of Conduct](CODE_OF_CONDUCT.md); security problems go to the address in
[SECURITY.md](SECURITY.md), not to a public issue.

<br>

## Translations

The apps follow the language of your system and fall back to English. All texts
are plain JSON files in `translations/`, so you can fix a text or add a language
without touching code. See [CONTRIBUTING.md](CONTRIBUTING.md#translations).

<br>

## Documentation

- [Building](Documentation/Building.md): build the apps, run the tests, package the desktop app
- [Players](Documentation/Players.md): which player engine runs on which system, and where its source is
- [VLCKit (earlier versions)](Documentation/VLCKit.md): the patched VLCKit build that earlier versions shipped, with the measurements and the source offer
- [Device profile](Packages/JellyfinKit/Sources/JellyfinKit/DeviceProfile.swift): the file that decides whether your server transcodes, with the reasoning in its comments

<br>

## Requirements

- Your own server: Jellyfin **10.8 or newer**, or Plex or Emby (beta). Swiftly
  Player hosts nothing and has no account of its own.
- iOS 18, tvOS 18, macOS 15, Android 9, Windows 10, or a Linux desktop with
  glibc 2.35 or newer and libmpv, which the `.deb` and `.rpm` pull in.

<br>

## Reporting bugs

Open an [issue](https://github.com/paulherter/swiftly-player/issues/new/choose)
(bug or feature form), or ask on the Discord: **https://discord.gg/MeGwfv3UwN**,
with channels for bug reports, feature requests and a beta chat.

On a beta build, reports against the changes named in the release notes are
worth the most, because they trace to a specific change. The single most useful
report is one where **the server transcoded when it should not have.** If your
dashboard says *Transcoding* instead of *Direct Play* or *Direct Stream*, include
the container, video codec, audio codec and subtitle format of that file.

<br>

## Sister app: Swiftly Music

[Swiftly Music](https://github.com/paulherter/swiftly-music) is the music app
for Jellyfin and Navidrome on the iPhone: Direct Play with FLAC, timed lyrics,
downloads, and Sonos with the iPhone as the remote. Its `JellyfinKit` is a copy
from this repository. The beta is open on
[TestFlight](https://testflight.apple.com/join/Ws5snXzX).

<br>

## Support Swiftly

All the features you need are free, for everyone: no account, no ads, no tracking. It is built together, with bug reports, translations and pull requests from people like you. If you would like to say thanks, **[become a Supporter](https://swiftlyplayer.com/supporter/)**: €1.99 a month, or €19.99 once for good. Supporters get a few small extras on top (personalization such as extra app icons and looks, a heart in About, your name in the credits). The features themselves stay free for everyone.

<br>

## Contributors

Thank you to everyone who sends code, not only reports.

- **[Jens de Rond](https://github.com/Jensderond)** built chapters on the player timeline: the bar is split per chapter, the scrub preview shows the chapter name, and scrubbing snaps to chapter cuts ([#11](https://github.com/paulherter/swiftly-player/pull/11)).
- **[dzsayow](https://github.com/dzsayow)** made Dolby Vision files play in Dolby Vision on Android: they now go through the device's own Dolby Vision decoder instead of showing only the base layer ([#14](https://github.com/paulherter/swiftly-player/pull/14)).
- **[Andrey Lysikov](https://github.com/andrey-lysikov)** brought the Russian translation up to date, added finding Jellyfin servers on the local network, the alphabetical strip beside sorted lists, and a heading on Home that opens the library ([#35](https://github.com/paulherter/swiftly-player/pull/35), [#36](https://github.com/paulherter/swiftly-player/pull/36), [#37](https://github.com/paulherter/swiftly-player/pull/37), [#41](https://github.com/paulherter/swiftly-player/pull/41)).

<br>

## License

The code is licensed under the **Mozilla Public License 2.0** — see
[LICENSE](LICENSE). In short: you may use, change and redistribute it, and if
you change these files you publish your changes too.

**The name and the artwork are not covered by that license.** "Swiftly
Player" (formerly "Swiftly for Jellyfin"), the wordmark and the app icon remain the author's, all rights reserved; the license grants no rights to
them (MPL-2.0 section 2.3). A version you change and ship needs its own name,
icon and look, and must not be presented as Swiftly Player or as made by its
author.

See [TRADEMARKS.md](TRADEMARKS.md) for the trademark notice.

Playback uses
[AetherEngine](https://github.com/superuser404notfound/AetherEngine)
(LGPL-3.0 with an App Store exception) with FFmpeg from
[FFmpegBuild](https://github.com/superuser404notfound/FFmpegBuild)
(LGPL-2.1-or-later), libdovi (MIT) and LibTrueHD (MIT, Apache-2.0) on Apple
devices, Media3 (Apache-2.0) with an FFmpeg audio decoder (LGPL) on Android, and
libmpv (LGPL) on Windows and Linux. Details and source locations are in
[Documentation/Players.md](Documentation/Players.md).

Earlier versions of Swiftly Player played with
[VLCKit](https://code.videolan.org/videolan/VLCKit) and libVLC under the
**LGPL-2.1-or-later**. The written offer for the source of those versions stays
valid: see [Documentation/VLCKit.md](Documentation/VLCKit.md) and the "Earlier
versions" sections of [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

The libraries bundled with the apps keep their own licenses (LGPL for FFmpeg,
libmpv and several others, plus BSD, MIT, Apache-2.0 and the SIL OFL for
the Inter font). The list, the license texts and the source offer for the LGPL
parts are in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) and
[LICENSES/](LICENSES/).

The screenshots show films by the [Blender
Foundation](https://studio.blender.org/films/) — *Big Buck Bunny*, *Sintel*,
*Agent 327*, *Sprite Fright* and others — released under Creative Commons
Attribution.
