<a href="https://swiftlyplayer.com"><picture><source media="(max-width: 600px)" srcset=".github/images/header-narrow.webp"><img src=".github/images/header.webp" alt="Swiftly Player, the player for your home cinema" width="100%"></picture></a>

<div align="center">

<br>

**A free, native player for your own server: Swiftly Engine, Jellyfin, Plex and Emby.**<br>
iPhone, iPad, Apple TV, Mac, Android, Android TV, Windows and Linux.

<a href="https://apps.apple.com/app/id6806824067"><img src=".github/images/app-store-badge.svg" alt="Download on the App Store" height="48"></a>&nbsp;&nbsp;<a href="https://play.google.com/store/apps/details?id=de.paulherter.swiftly"><img src=".github/images/google-play-badge.svg" alt="Get it on Google Play" height="48"></a>

[Website](https://swiftlyplayer.com) · [Windows and Linux](#download) · [Beta](#beta) · [Roadmap](ROADMAP.md) · [Discord](https://discord.gg/MeGwfv3UwN)

</div>

**Want to help build it?** [CONTRIBUTING.md](CONTRIBUTING.md) leads you from nothing to your first change, one command at a time. With an AI tool: give it [docs/contributing/START.md](docs/contributing/START.md) as the first thing to read, then say what you want to build.

<br>

## Download

<img src=".github/images/devices.webp" alt="Swiftly Player on a television, a Mac and an iPhone" width="100%">

<br>

<!-- store note -->
> **1.2.0 is out.** In the App Store and on Google Play it shows up as soon as Apple and Google approve it, that can take a few days. Windows, Linux, the Mac download and the APK are [here on GitHub](https://github.com/paulherter/swiftly-player/releases).
<!-- store note end -->

| Platform | Get it | Needs |
|---|---|---|
| iPhone, iPad, Apple TV | [App Store](https://apps.apple.com/app/id6806824067) | iOS 18, tvOS 18 |
| Mac | [App Store](https://apps.apple.com/app/id6806824067) or [.dmg](https://github.com/paulherter/swiftly-player/releases) | macOS 15, Apple silicon |
| Android, Android TV | [Google Play](https://play.google.com/store/apps/details?id=de.paulherter.swiftly) or [APK](https://github.com/paulherter/swiftly-player/releases) | Android 9 |
| Windows | [Installer or portable zip](https://github.com/paulherter/swiftly-player/releases) · [Guide](Documentation/Windows.md) | Windows 10, 64-bit |
| Linux | [.deb, .rpm or .tar.gz](https://github.com/paulherter/swiftly-player/releases) · [Guide](Documentation/Linux.md) | glibc 2.35, libmpv |

On an Intel Mac, 1.1.1 is the last version.

<details>
<summary>Which APK?</summary>

| File | What it is |
|---|---|
| `Swiftly-<version>.apk` | The build that is on Google Play. Use this one with [Obtainium](https://obtainium.imranr.dev). |
| `Swiftly-Player-<version>-Android-without-Google-Play.apk` | The same app without any Google Play component. |

They are signed with different keys: uninstall one before installing the other.

</details>

### Beta

New versions come here first: [TestFlight](https://testflight.apple.com/join/BKtrBmbz) · [Google Play beta](https://play.google.com/apps/testing/de.paulherter.swiftly) · [Windows and Linux](https://github.com/paulherter/swiftly-player/releases) · [Changelog](CHANGELOG.md)

<br>

## What it can do

<table>
<tr>
<td width="50%" valign="top"><img src=".github/images/home.webp" alt="Home on an iPhone" width="100%"><br><b>Home</b><br>Continue watching, the next episode and what is new, in the order you like.</td>
<td width="50%" valign="top"><img src=".github/images/playback.webp" alt="A movie playing on an iPhone" width="100%"><br><b>Direct Play</b><br>Swiftly plays the file as it is, with HDR and Dolby Vision where the device can.</td>
</tr>
<tr>
<td width="50%" valign="top"><img src=".github/images/subtitles.webp" alt="The subtitle settings on an iPhone" width="100%"><br><b>Subtitles</b><br>SRT, ASS and PGS. Font, size, colors and background, with a preview.</td>
<td width="50%" valign="top"><img src=".github/images/library.webp" alt="The movies page on a Mac" width="100%"><br><b>Your library</b><br>Filters, sorting, collections, watchlist and search.</td>
</tr>
</table>

| Feature | |
|---|---|
| **Live TV** (beta) | The channels of your server, what is on now, and the guide |
| **Swiftly Connect** | Start on the Apple TV, carry on with the phone. One tap takes over the running movie at the same spot. Works with Jellyfin and Swiftly Engine. |
| **Watch together** | Watch in a group, with everyone's playback in sync. Works with Jellyfin. |
| **In the player** | Skip intro and recap, chapters, next episode, playback speed, sleep timer. Picture in Picture on iPhone, iPad and Android phones and tablets. |
| **Downloads** | Keep movies and episodes on the device, in original quality. Not on Apple TV and Android TV. |
| **Requests** | Ask for missing movies and shows through Seerr, with Jellyfin or Plex |
| **Several accounts** | Several servers and accounts, all signed in at once. On the Apple TV, every tvOS profile keeps its own login. |
| **Privacy** | No ads, no tracking, no account with us |
| **Free** | Everything for watching is free. Supporters get looks and app icons. |

<br>

## Set up

1. Install the app, open it and type the address of your server. On most devices, servers in your network also show up by themselves.
2. Sign in: name and password, Quick Connect for Jellyfin, a code for Plex.
3. That is all. A server behind Cloudflare Access, Authelia or Pangolin takes custom HTTP headers.

You need your own server with movies and shows on it. Swiftly Player brings none.

<br>

## Works with

- **[Swiftly Engine](https://github.com/paulherter/swiftly-engine)**, our own server, in beta
- **Jellyfin**, 10.8 or newer
- **Plex**, in beta
- **Emby**, in beta

<br>

## Contribute

You do not have to be a programmer.

- **Something is broken?** Open an [issue](https://github.com/paulherter/swiftly-player/issues/new/choose) or tell us on [Discord](https://discord.gg/MeGwfv3UwN). If your server transcodes, add the container, codecs and subtitle format of the file.
- **You want to build something?** [CONTRIBUTING.md](CONTRIBUTING.md) leads you step by step from the first start to the pull request, [DESIGN.md](DESIGN.md) describes the look.
- **You work with an AI tool?** Give it [docs/contributing/START.md](docs/contributing/START.md) first, then say what you want. Tools that read [AGENTS.md](AGENTS.md) find it on their own. The guides are in [.agents/skills](.agents/skills).
- **No idea yet?** Say "I want to help" to your tool, or pick a [starter issue](https://github.com/paulherter/swiftly-player/issues?q=is%3Aopen+label%3A%22good+first+issue%22).

### Contributors

Thank you to everyone who sends code, not only reports.

- **[Jens de Rond](https://github.com/Jensderond)** built chapters on the player timeline: the bar is split per chapter, the scrub preview shows the chapter name, and scrubbing snaps to chapter cuts ([#11](https://github.com/paulherter/swiftly-player/pull/11)).
- **[dzsayow](https://github.com/dzsayow)** made Dolby Vision files play in Dolby Vision on Android: they now go through the device's own Dolby Vision decoder instead of showing only the base layer ([#14](https://github.com/paulherter/swiftly-player/pull/14)), and Android TV shows each Seerr title only once in a row ([#91](https://github.com/paulherter/swiftly-player/pull/91)).
- **[Andrey Lysikov](https://github.com/andrey-lysikov)** brought the Russian translation up to date, added finding Jellyfin servers on the local network, the alphabetical strip beside sorted lists, and a heading on Home that opens the library ([#35](https://github.com/paulherter/swiftly-player/pull/35), [#36](https://github.com/paulherter/swiftly-player/pull/36), [#37](https://github.com/paulherter/swiftly-player/pull/37), [#41](https://github.com/paulherter/swiftly-player/pull/41)).
- **[MukaanDE](https://github.com/MukaanDE)** keeps the screen and the PC awake on Windows while a movie plays ([#99](https://github.com/paulherter/swiftly-player/pull/99)).

<br>

## More from Swiftly

<table>
<tr>
<td width="50%" valign="top"><a href="https://github.com/paulherter/swiftly-music"><img src=".github/images/swiftly-music.webp" alt="Swiftly Music" width="100%"></a><br><b><a href="https://github.com/paulherter/swiftly-music">Swiftly Music</a></b><br>The player for your own music, on the same devices. In beta.</td>
<td width="50%" valign="top"><a href="https://github.com/paulherter/swiftly-engine"><img src=".github/images/swiftly-engine.webp" alt="Swiftly Engine" width="100%"></a><br><b><a href="https://github.com/paulherter/swiftly-engine">Swiftly Engine</a></b><br>A light media server for both apps. In beta.</td>
</tr>
</table>

<br>

## License

The code is licensed under the **Mozilla Public License 2.0**, see [LICENSE](LICENSE). In short: you may use, change and redistribute it, and if you change these files you publish your changes too. A version you change and ship needs its own name, icon and look.

The Swiftly design files are licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/): you may use, change and share them, also commercially, if you credit "Swiftly" with a link to https://swiftlyplayer.com and say what you changed. This covers `DESIGN.md`, its pictures and the design files published with the project.

**Not included** are the Swiftly name, the logo, the app icons and the looks; they stay protected ([TRADEMARKS.md](TRADEMARKS.md)). The code, including the components and tokens, stays under the Mozilla Public License 2.0. The typeface and the icons keep their own licenses.

Playback uses [AetherEngine](https://github.com/superuser404notfound/AetherEngine) (LGPL-3.0 with an App Store exception) with FFmpeg from [FFmpegBuild](https://github.com/superuser404notfound/FFmpegBuild) (LGPL-2.1-or-later), libdovi (MIT) and LibTrueHD (MIT, Apache-2.0) on Apple devices, Media3 (Apache-2.0) with an FFmpeg audio decoder (LGPL) on Android, and libmpv (LGPL) on Windows and Linux. Details and source locations are in [Documentation/Players.md](Documentation/Players.md).

Earlier versions used a different player engine under the **LGPL-2.1-or-later**. The written offer for the source of those versions stays valid: see "Earlier versions" in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). That file and [LICENSES/](LICENSES/) also list the bundled libraries, their license texts and the source offer for the LGPL parts.

The pictures show films by the [Blender Foundation](https://studio.blender.org/films/) (*Spring*, *Sprite Fright*, *Cosmos Laundromat*, *Coffee Run* and others), released under Creative Commons Attribution.

Swiftly Player is an independent project and not affiliated with Jellyfin, Plex or Emby.
