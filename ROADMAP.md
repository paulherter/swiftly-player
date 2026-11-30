# Roadmap

Swiftly Player is a free, native Jellyfin client for iPhone, iPad, Mac, Apple TV, Android, Android TV, Windows and Linux.
This page lists everything that is planned or still to do, small things included, in one table sorted by priority.
Finished items name the release that brought them. Nothing has a date: things ship when they work.

Last reviewed: 2026-11-29

## How to read the table

Items are sorted by priority, then by rank inside a priority. Finished items sit at the end of their priority group.
The priorities are:

1. Playback and reliability: subtitles, buffering, crashes and everything that must simply work.
2. Home, library and navigation.
3. Settings and languages.
4. Requests through Seerr.
5. Platform work: desktop, Android TV, Apple TV and distribution.
6. Wanted, not scheduled yet.
7. Later: low priority.

Status is one of `planned`, `in progress` or `done`. The app collects no data; progress goes only to your own server.

## Give feedback

- Bugs: [open an issue](https://github.com/paulherter/swiftly-player/issues/new/choose).
- Ideas: post them in [Discord](https://discord.gg/MeGwfv3UwN). Describe the problem you have before the solution you want.
- Questions and chat: [Discord](https://discord.gg/MeGwfv3UwN).
- To build something yourself, open an issue first so nobody works twice on the same thing, then follow
  [CONTRIBUTING.md](CONTRIBUTING.md).

## Next update

Planned for the next update: Live TV (SP-073), long titles in episode and version lists (SP-075), settings that
sync between devices (SP-074), simpler settings (SP-077, SP-024), a new welcome and sign-in page (SP-078) and Seerr sign-in with your Jellyfin or Plex account
(SP-029, SP-076).

## The list

| ID | Priority | Area | Item | Status |
| --- | --- | --- | --- | --- |
| SP-002 | 1 | Playback | The buffer size can be set on every device, and the buffer keeps filling while a video is paused. | in progress |
| SP-003 | 1 | Playback | Picture in Picture on the Mac uses the native system player window. | in progress |
| SP-004 | 1 | Playback | Pressing and holding plays at double speed on every platform, with picture and sound in sync. | in progress |
| SP-005 | 1 | Subtitles | Subtitles are sharp and always appear when selected. | planned |
| SP-006 | 1 | Subtitles | Subtitles that follow each other directly show without a gap or flicker in between. | planned |
| SP-007 | 1 | Reliability | Leaving the player while a downloaded film plays offline and other downloads are running no longer crashes. | planned |
| SP-008 | 1 | Apple TV | Autoplay stops when the Apple TV goes to sleep, so it no longer starts the next episode and wakes the TV. The change is built and waits for a check on a real Apple TV. | in progress |
| SP-009 | 1 | Apple TV | Sound from another app does not start again inside Swiftly Player after an episode ends. | planned |
| SP-010 | 1 | Android | The Next Episode button starts the episode and does not mark it as watched. | planned |
| SP-011 | 1 | Android | Opening a large series no longer crashes on Android TV devices with little memory. | planned |
| SP-012 | 1 | Apple | Handoff and AirPlay show up right away instead of after 10 to 60 seconds. | planned |
| SP-063 | 1 | Android TV | The audio track menu lists every audio track of the server, and switching works, also when the server transcodes. | planned |
| SP-064 | 1 | Subtitles | SRT subtitles stay in sync after seeking on Android TV. | planned |
| SP-066 | 1 | Reliability | A rare crash on iPhone when a screen is opened very deep in a navigation chain is found and fixed. | planned |
| SP-001 | 1 | Subtitles | Subtitles move up while the player controls are showing, so the controls never cover them. (1.1.1) | done |
| SP-013 | 1 | Playback | Chapters and more subtitle languages are available in the player. | done |
| SP-057 | 1 | Reliability | When a server refuses your sign-in, the page says so and offers Sign in again, with the address and user name already filled in. (1.1.1) | done |
| SP-058 | 1 | Reliability | Downloads wait out a bad connection or a server that is down and carry on afterwards. (1.1.1) | done |
| SP-079 | 1 | Reliability | Showing the password no longer brings up a save-password prompt that blocks sign-in. | done |
| SP-080 | 1 | Reliability | Password managers can fill in the sign-in fields on Android. | done |
| SP-081 | 1 | Reliability | Entering a Plex profile PIN no longer offers to save it as a password. | done |
| SP-061 | 1 | Playback | Autoplay asks "Still watching?" and pauses after three episodes in a row with no input, on every platform. (1.1.1) | done |
| SP-073 | 2 | Playback | Live TV: watch the TV channels of your server and browse the program guide. | in progress |
| SP-075 | 2 | Playback | Very long episode and version titles, for example in the version picker after pressing and holding Play, are shortened so the list stays readable, and the full title is still one tap away. | planned |
| SP-014 | 2 | Home | Next Up shows one entry per series. | in progress |
| SP-015 | 2 | Library | Libraries can be switched off in the Appearance settings, so they no longer show up in the app. | in progress |
| SP-021 | 2 | Apple TV | Page transitions on Apple TV are smooth, for example from Home to a series page. | in progress |
| SP-022 | 2 | Home | On a cold start the visible rows (Continue Watching, Next Up, newest series) are ready with their pictures before the first frame. | planned |
| SP-065 | 2 | Library | Opening a movie collection lists its movies, also when movies are grouped into collections. | planned |
| SP-072 | 2 | Home | Pinned library names on Home follow a rename on the server. | planned |
| SP-067 | 2 | Mac | Home, Library, Genre, Search and Watchlist on the Mac show the right entries when a server lists the same title twice. | planned |
| SP-068 | 2 | Home | Home on Apple TV and Mac uses the same loader as the other platforms, so Next Up and the rows match everywhere. | planned |
| SP-069 | 2 | Library | Titles without a picture tag still show their poster on iPhone, iPad, Apple TV and Mac, as on the other platforms. | planned |
| SP-016 | 2 | Home | Next Up includes series you watch again, with a maximum-days setting like Jellyfin Web. Off by default; resumable titles already show in Continue Watching. (1.1.1) | done |
| SP-017 | 2 | Home | Pinned libraries and collections on Home show posters instead of placeholders. (1.1.1) | done |
| SP-018 | 2 | Library | The Watched by list shows profile pictures instead of initials. (1.1.1) | done |
| SP-019 | 2 | Library | The alphabet index is available on the iPhone again, controlled by its setting. (1.1.1) | done |
| SP-020 | 2 | Admin | The server administration screen opens at once and loads the slow library details afterwards. (1.1.1) | done |
| SP-023 | 2 | Library | Filter by year and language, hide empty series and delete from the server are available. (1.1.1) | done |
| SP-056 | 2 | Library | Save on a Plex title adds it to your Plex Watchlist, and the Watchlist keeps its sorting and filters. (1.1.1) | done |
| SP-074 | 3 | Settings | A setting changed on one device is the same on all your other devices, with Jellyfin, Emby and Plex. | planned |
| SP-077 | 3 | Settings | The settings are simpler and easier to scan, Home customization included. | in progress |
| SP-078 | 3 | Settings | The welcome and sign-in pages have a new look, with a quiet moving shimmer in the background, and signing in on a new device works with a QR code. | in progress |
| SP-082 | 3 | Settings | Jellyfin and Emby profiles can be protected with a four-digit PIN on this device, like a Plex profile PIN. | planned |
| SP-083 | 3 | Settings | The Home layout and the subtitle look can each be reset to their defaults, after a confirmation. | in progress |
| SP-084 | 3 | Settings | Live TV can be switched off in the settings; the tab then disappears. | in progress |
| SP-024 | 3 | Settings | The Home settings are cleaner and easier to find. | in progress |
| SP-025 | 3 | Languages | The audio and subtitle language you picked for a series is remembered across devices, with one rule shared by every platform. | planned |
| SP-026 | 3 | Languages | Times, durations and ratings follow the chosen app language on every platform. | planned |
| SP-027 | 3 | Settings | The End time in the player setting stays in sync between devices when settings sync is on. | planned |
| SP-028 | 3 | Settings | The player options (settings, episode list, subtitles and audio) are simpler. | planned |
| SP-062 | 3 | Languages | The Russian remaining-time text reads correctly. (1.1.1) | done |
| SP-029 | 4 | Seerr | Seerr signs in with your Jellyfin account without asking again. | in progress |
| SP-076 | 4 | Seerr | Seerr signs in with your Plex account, so no separate Seerr login is needed. | in progress |
| SP-030 | 4 | Seerr | The season picker sheet has even spacing and clean rounded corners at the bottom, also on phones. | planned |
| SP-031 | 5 | Windows | Fullscreen on Windows covers the whole screen, without taskbar or border. The fix is in 1.1.1 and waits for a check on a real Windows machine. | in progress |
| SP-033 | 5 | Linux | Search and request pages scroll smoothly on Linux. | planned |
| SP-035 | 5 | Desktop | The desktop player menu matches the Mac, with the same groups, Watch Together and Report a Problem. | planned |
| SP-036 | 5 | Android TV | The focus highlight on Android TV and Apple TV is clearer, without a white border. | planned |
| SP-037 | 5 | Admin | Server administration for admins works on Mac, iPad, Apple TV and Android. | planned |
| SP-038 | 5 | Distribution | The new app is available in every store on all platforms. | planned |
| SP-034 | 5 | Desktop | The interface can be scrolled by touch on Linux. (1.1.0) | done |
| SP-032 | 5 | Desktop | On the detail page of a series or film the description has room below it and More can be clicked, on Linux and Windows. (1.1.1) | done |
| SP-059 | 5 | Desktop | Pages open smoothly on Linux and Windows, and the window returns to its previous state after fullscreen. (1.1.1) | done |
| SP-060 | 5 | Mac | The menu bar commands on the Mac open the right page. (1.1.1) | done |
| SP-039 | 6 | Subtitles | Subtitle font, background and colors can be styled. | planned |
| SP-040 | 6 | Library | Mac, Windows and Linux let you choose and reorder the libraries in the sidebar by dragging. | planned |
| SP-041 | 6 | Playback | The Next Episode button in the player can be hidden in the settings. | planned |
| SP-042 | 6 | Library | A switch shows missing episodes. | planned |
| SP-043 | 6 | Home | New in Series and New in Anime are separate rows on Home. | planned |
| SP-044 | 6 | Apple TV | Apple TV and Android TV can share the app log, for example through a QR code. | planned |
| SP-045 | 6 | Android | After a crash the app offers to share the report. | planned |
| SP-046 | 6 | Library | Theme music plays quietly on the series page on Apple TV and Android TV. | planned |
| SP-047 | 6 | Settings | Custom HTTP headers can be set per server, for example for Cloudflare Access or Authelia. | planned |
| SP-048 | 6 | Settings | The quality can depend on the network, and the Home sections can be chosen and ordered. | planned |
| SP-049 | 6 | Library | Collections can use landscape covers, and each episode shows its own description and rating. | planned |
| SP-050 | 6 | Home | Continue Watching and Next Up can be shown as one row. | planned |
| SP-070 | 6 | Library | Episodes in lists can show their own episode image instead of the series poster. | planned |
| SP-051 | 7 | Home | A media bar at the top of Home shows featured titles, possibly with Seerr. | planned |
| SP-052 | 7 | Languages | More app languages: German and English stay first-class, French comes next, then the most used languages. | planned |
| SP-053 | 7 | Linux | An AUR package for Arch Linux and CachyOS. The package files are ready and wait for the first upload. | in progress |
| SP-054 | 7 | Subtitles | Subtitles can be searched and downloaded inside the app. | planned |
| SP-055 | 7 | Subtitles | The subtitle offset can be adjusted during playback. | planned |
| SP-071 | 7 | Mac | The director line on the Mac detail page matches the iPhone in size and spacing. | planned |

## Not planned

- A music page in Swiftly Player. Swiftly Music is its own app.
- Trakt.
- Subscriptions, accounts with us and telemetry: never.
