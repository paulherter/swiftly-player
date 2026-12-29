# Roadmap

Swiftly Player is a free, native Jellyfin client for iPhone, iPad, Mac, Apple TV, Android, Android TV, Windows and Linux.
This page lists everything that is in progress, planned or done for the player, small things included, in one table.
Finished items name the release that brought them. Nothing has a date: things ship when they work.
Each item names who asked for it: a Discord user name, a GitHub handle, or the team.

Last reviewed: 2026-12-29 22:09 UTC

## In progress: 1.2.0 on every device

1.2.0 Beta 11 is on TestFlight for iPhone, iPad, Mac and Apple TV and brings fixes only.

1.2.0 Beta 12 for Windows and Linux is on GitHub. It has the new design and fixes for the first PC beta.

The finished new design for Android and Android TV is not out yet; it comes with the next 1.2.0 beta for each of them.

1.2.0 gets one more design round before the release: one look on phone, tablet, desktop and TV, built from the same parts. It also brings a few new things: settings in a window on the Mac, the switch for Swiftly Connect, and what you are watching in Discord.

After that only fixes go in. Everything else in this list comes after 1.2.0.

## How to read the table

Items are sorted by priority, then by rank inside a priority. The priorities are:

1. In progress: 1.2.0, device by device.
2. Next, after the redesign: translation and the focus on TV.
3. Next: open bugs.
4. Next: playback, subtitles and downloads.
5. Next: library, Home, Seerr, settings and platforms.
6. Wanted, not scheduled yet.
7. Done: shipped in a release.

Status is one of `planned`, `in progress` or `done`. `in progress` is part of 1.2.0. `planned` comes later. `done` without a release means finished and waiting for the next update of that platform. The app collects no data; progress goes only to your own server.

## Give feedback

- Bugs: [open an issue](https://github.com/paulherter/swiftly-player/issues/new/choose).
- Ideas: post them in [Discord](https://discord.gg/MeGwfv3UwN). Describe the problem you have before the solution you want.
- Questions and chat: [Discord](https://discord.gg/MeGwfv3UwN).
- To build something yourself, open an issue first so nobody works twice on the same thing, then follow
  [CONTRIBUTING.md](CONTRIBUTING.md).

## The list

| ID | Priority | Area | Item | Status |
| --- | --- | --- | --- | --- |
| SP-087 | 1 | Mac | The redesigned Mac app is in TestFlight (1.2.0 Beta 11, build 64). A last check of playback, full screen, scrolling and the update from 1.1.1 follows before the release. (requested by the team) | in progress |
| SP-088 | 1 | Apple TV | The redesigned Apple TV app is in TestFlight (1.2.0 Beta 11). A last check of the remote, playback and Live TV follows before the release. (requested by the team) | in progress |
| SP-089 | 1 | Android | The next 1.2.0 beta for Android phones and tablets gets the final design round before it goes out. Playback goes on after the server was away. (requested by the team) | in progress |
| SP-091 | 1 | Windows | The redesigned Windows app is out as a beta on GitHub (1.2.0 Beta 12). So far it was tested only in a virtual machine, so reports from real PCs help most before the release. (requested by the team) | in progress |
| SP-092 | 1 | Linux | The redesigned Linux app is out as a beta on GitHub (1.2.0 Beta 12). It shares its pages with Windows. Reports from different distributions and desktops help before the release. (requested by the team) | in progress |
| SP-078 | 1 | Settings | The welcome and sign-in pages have a new look on iPhone, iPad, Mac and Apple TV (1.2.0 Beta 9). On Android some sign-in pages still follow; Windows and Linux are being rebuilt. (requested by the team) | in progress |
| SP-143 | 1 | Mac | On the Mac, the profile picture in the top bar is as large as the Movies, Series and Search bar, the page gradient has no visible edges from the background picture, and the Watchlist opened from the sidebar has its cover colour at the top and no back button. (requested by the team) | in progress |
| SP-144 | 1 | Mac | On the Mac, the remote player opens from the bottom and closes downward as on iPhone and iPad (1.2.0 Beta 9). The menu behind "Add season" is still being checked. (requested by the team) | in progress |
| SP-168 | 1 | Android TV | The 1.2.0 beta for Android TV gets the same final design as Apple TV, right after Apple TV is done. (requested by the team) | in progress |
| SP-139 | 1 | Apple TV | The "Who is watching" page and the search page on Apple TV use the same parts as the other devices. It is in 1.2.0 Beta 9 and still being checked. (requested by the team) | in progress |
| SP-142 | 1 | Apple TV | Corners on Apple TV match the other devices (1.2.0 Beta 9). Opening a title page from Home and going back as one movement is still being checked. (requested by the team) | in progress |
| SP-238 | 1 | Apple | One look on every device: round corners, glass and controls come from the same parts on iPhone, iPad, Mac, Apple TV, Android, Android TV, Windows and Linux. The iPhone comes first, the others follow it. (requested by the team) | in progress |
| SP-239 | 1 | Apple TV | The top bar on Apple TV is one bar of glass, and covers, posters and buttons are as round as on the iPhone. The film player stays as it is. (requested by the team) | in progress |
| SP-240 | 1 | Mac | Settings on the Mac open as a window over the app instead of a page of their own. Windows and Linux follow. (requested by the team) | in progress |
| SP-241 | 1 | Settings | The support page gets a new design, and new app icons go with the looks. (requested by the team) | in progress |
| SP-242 | 1 | Settings | Swiftly Connect is the name for seeing what plays on your other devices and going on with it here. A switch in the settings turns it off for a device. (requested by the team) | in progress |
| SP-243 | 1 | Playback | On the iPhone, pausing in the Picture in Picture window stays paused. The fix comes with the next beta. (requested by the team) | in progress |
| SP-244 | 1 | Desktop | Discord can show what you are watching, with picture, title and place, on Windows, Linux and the Mac app from the download. It is off until you turn it on and never shows the address of your server. (requested by the team) | in progress |
| SP-245 | 1 | Distribution | The Mac app is also offered as a download outside the App Store, and every beta on GitHub carries the files for Mac, Windows, Linux and Android. (requested by the team) | in progress |
| SP-246 | 1 | Playback | AVI files with H.264 should play smoothly on iPhone, iPad, Mac and Apple TV. The change comes with the next beta and waits for a check by the person who reported it. (reported on Discord) | in progress |
| SP-247 | 1 | Library | On an upright iPad, episodes stand one below the other, with the whole title and the description. It comes with the next beta. (requested by the team) | in progress |
| SP-250 | 1 | Mac | With a mouse connected, no scroll bars lie over the titles in the rows any more. Shift and the wheel, or the arrows, move a row. (reported on Discord) | in progress |
| SP-251 | 1 | Settings | For supporters, the look and the connected devices stand together in one card in the profile. (requested by the team) | in progress |
| SP-086 | 1 | Apple | The iPad app has the new design, laid out for the larger screen: sidebar, pages beside the sidebar, Profile as a sheet with the list on the left and settings in the same split. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-077 | 1 | Settings | The settings are simpler and easier to scan, Home customization included; on the iPad they use a list and a page side by side. (1.2.0 Beta, on TestFlight) (requested by the team, `rocoooking`) | done |
| SP-024 | 1 | Settings | The Home settings are cleaner and easier to find. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-085 | 1 | Apple | The iPhone app has the new design on every page, with new animations. (requested by the team) | done |
| SP-161 | 1 | Apple | The iPhone Duo (foldable) has its own layout: the outer screen uses the iPhone layout, the inner screen the iPad layout with the sidebar. (requested by the team) | done |
| SP-163 | 1 | Android | On Android, a subtitle you seek into shows at once, Adjust timing moves in steps of 0.1 s, and the end of a film after a seek no longer shows a connection message. (requested by the team) | done |
| SP-164 | 1 | Mac | On the Mac, full screen leaves room for the title bar, resizing the window takes the new size at once, and Esc closes sheets, covers and pages. (requested by the team) | done |
| SP-135 | 1 | Apple TV | Apple TV Home and detail pages use the same fonts, weights, glass buttons and icons as iPhone, iPad and Mac, so the apps look like one family. (1.2.0 Beta 9) (requested by the team) | done |
| SP-136 | 1 | Apple TV | On the Apple TV detail page the colours follow the title's picture, long episode names are shortened, and Watchlist, Watched and More sit in the same row as Play. (1.2.0 Beta 9) (requested by the team) | done |
| SP-137 | 1 | Apple TV | The Apple TV top bar shows icons with Home, Movies, Series and Search, and a soft blur appears behind it when you scroll Movies, Series or Search. (1.2.0 Beta 9) (requested by the team) | done |
| SP-138 | 1 | Apple TV | Apple TV settings look like the iPad: categories on the left, the settings on the right, with the same cards and nearly the same order. (1.2.0 Beta 9) (requested by the team) | done |
| SP-140 | 1 | Apple TV | The Apple TV player has the new design: title at the top, the same glass look, and pages for settings, audio, subtitles and episodes. (1.2.0 Beta 9) (requested by the team) | done |
| SP-141 | 1 | Apple TV | Live TV on Apple TV shows a program guide with the current time marked, and holding Up or Down moves through the channels faster. (1.2.0 Beta 9) (requested by the team) | done |
| SP-147 | 1 | Home | On iPhone, iPad and Mac, title pages open with a zoom from their cover and close back into it. (1.2.0 Beta 9) (requested by the team) | done |
| SP-093 | 2 | Languages | Every text of the app comes from one place in every language, so all platforms show the same words in the language you chose. (requested by the team, `@augustinpasq`, `kadn.`, `rocoooking`) | in progress |
| SP-052 | 2 | Languages | More app languages: French comes next, then the most used languages. English, German and Russian are in. (requested by `@augustinpasq`) | planned |
| SP-094 | 2 | Android TV | On Android TV the focused item is clearer, moving down on a series page goes to the episodes, and Right enters the settings. It comes with the next Android TV 1.2.0 beta. (requested by `@code-by-gunnar`, `@whereareiam`) | in progress |
| SP-026 | 2 | Languages | Times, durations and ratings follow the chosen app language on every platform. (requested by `kadn.`, `rocoooking`) | done |
| SP-036 | 2 | Apple TV | The selected item on Apple TV grows, so it is easier to see. (requested by `zqqqx`, `@whereareiam`) | done |
| SP-200 | 2 | Languages | Counted phrases such as movies left, episodes, the sleep timer and days ago follow the plural rule of the chosen language, and the Mac menu titles, including Go to > Requests, show in English and Russian. (requested by the team) | done |
| SP-095 | 2 | Apple TV | In the TV settings, pressing Right enters the list, the side without focus is dimmed, and Back returns to where you were. (1.2.0 Beta 9) (requested by `@whereareiam`) | done |
| SP-063 | 3 | Android TV | The audio track menu on Android and Android TV lists every audio track of the file, and AC-3 audio in MKV files plays with sound. It comes with the next Android 1.2.0 beta and still needs a check on a device. (requested by `@andrey-lysikov`, `@Oxulyss`) | in progress |
| SP-097 | 3 | Playback | Playback comes back with picture and sound after a pause with the screen off. Built; it still needs a check on a device. (requested by `bybrooklyn`) | in progress |
| SP-005 | 3 | Subtitles | Subtitles are sharp, always appear when selected, and look the same on every platform. The thin letters on Android and Android TV are fixed and come with the next Android 1.2.0 beta. (requested by the team) | in progress |
| SP-011 | 3 | Android TV | Opening a large series no longer crashes Android TV devices with little memory. A change that needs less memory comes with the next Android TV 1.2.0 beta; whether it is enough still needs a check. (requested by `@yaead777-jpg`, `__veyro__`) | in progress |
| SP-109 | 3 | Android TV | A downloaded movie plays at its full frame rate, and the quality label shows what is actually played. A fix is built and comes with the next Android TV 1.2.0 beta. (requested by `rocoooking`) | in progress |
| SP-008 | 3 | Apple TV | Autoplay stops when the Apple TV goes to sleep, so it no longer starts the next episode and wakes the TV. In the app since 1.1.1; we are waiting for confirmation. (requested by `@JamesTweak`) | in progress |
| SP-009 | 3 | Apple TV | Sound from another app no longer starts again after an episode ends. In 1.2.0 Beta 9; we are waiting for feedback. (requested by `mwansing`) | in progress |
| SP-103 | 3 | Android | The picture no longer flickers when you change pages, open or close the settings, or leave the player. A fix is built and comes with the next Android 1.2.0 beta. (requested by `@GamarraDiazOscar`) | in progress |
| SP-099 | 3 | Windows | Seerr sign-in and the Requests page work on Windows. A check with a live server is pending. (requested by `rocoooking`) | in progress |
| SP-030 | 3 | Seerr | The season picker sheet has even spacing and clean rounded corners at the bottom, also on phones. The change is built and is being checked. (requested by the team) | in progress |
| SP-148 | 3 | Reliability | A crash right when the first 1.2.0 beta was opened on iPhone. Two reports came in for that build; we are checking the later betas. (requested by the team) | in progress |
| SP-150 | 3 | Mac | Scrolling, hover and typing in the search field feel smooth on the Mac. The Live TV guide already scrolls better; the rest is being worked on. (requested by the team) | in progress |
| SP-170 | 3 | Library | Faster start: Continue Watching and Home load sooner after opening the app, measured and fixed where the time is lost. (requested by the team) | planned |
| SP-173 | 3 | Playback | Joining a Watch Together group works on Jellyfin 12.4 and no longer stops after a few seconds. In 1.2.0 Beta 9 on Apple devices; we are waiting for confirmation. (reported by `privateloris`, GitHub issue #106) | in progress |
| SP-174 | 3 | Apple TV | Left and right edge presses on the first-generation Siri Remote seek again. In 1.2.0 Beta 9; we are waiting for feedback from that remote. (reported by `andrey-lysikov`, GitHub issue #107) | in progress |
| SP-175 | 3 | Android | On Android and Android TV, voices stay audible when a 5.1 sound track plays on stereo speakers or headphones. The fix comes with the next Android 1.2.0 beta. (reported by `@malte9799`, `sosjaosh223823`, `blissinterface`, `ponchofreedo`) | in progress |
| SP-176 | 3 | Playback | The Live TV guide shows programmes on every row of a long channel list. Fixed on Apple TV in 1.2.0 Beta 9; iPhone, iPad and Mac get it with the next beta. (reported by `2i60p`) | in progress |
| SP-177 | 3 | Home | Title logos show on Apple TV Home when the option is on; a title without a logo shows its name as text. In 1.2.0 Beta 9; we are waiting for feedback. (reported by `2i60p`) | in progress |
| SP-178 | 3 | Apple | Channels should not disappear from the results while you search on iPhone. (reported by `2i60p`) | planned |
| SP-204 | 3 | Library | On iPad and Mac, your Downloads open from the profile, with Live TV on or off. (requested by the team) | in progress |
| SP-179 | 3 | Apple TV | The seek bar and its times stand still when you pause and play on Apple TV. In 1.2.0 Beta 9; we are waiting for feedback. (reported by `2i60p`) | in progress |
| SP-180 | 3 | Playback | While you scrub on Apple TV, the preview picture and the time stay steady. A first fix is in 1.2.0 Beta 9, but the picture still jumps for some; a second one follows. (reported by `2i60p`) | in progress |
| SP-181 | 3 | Desktop | Seasonal looks on Windows and Linux: the right picture, their own colour, and calm snowfall behind the content. (reported by the team during Linux testing) | in progress |
| SP-182 | 3 | Desktop | Headers, blur, window controls and page transitions on Windows and Linux match the Mac on Home, Films, Series, Live TV and Requests. (reported by the team during Linux testing) | in progress |
| SP-183 | 3 | Desktop | The Windows and Linux player matches the Mac: menus for episodes, chapters, audio, subtitles and settings, Adjust timing, Watch Together and Report a Problem. (reported by the team during Linux testing) | in progress |
| SP-184 | 3 | Desktop | Seerr sign-in on Windows and Linux stays in the profile pane and matches the other settings. (reported by the team during Linux testing) | in progress |
| SP-185 | 3 | Apple TV | The fast-scrolling indicator stays clear of the alphabet index. A new fix is in 1.2.0 Beta 9; we are waiting for feedback. (reported by `andrey-lysikov`, GitHub issue #96) | in progress |
| SP-188 | 3 | Languages | Use the chosen app language for the active download count on iPhone and the description and device picker actions on Apple TV. The current Apple TV build was checked against the English catalog. The active download count showed English on the iPhone and iPad simulators and Russian on the iPhone simulator. The iPhone also used English when the device language was unsupported. Android menu and loading accessibility labels now use the shared catalog. (reported by the team during beta testing) | in progress |
| SP-189 | 3 | Apple | Snowfall is rebuilt on every platform: calm, smooth, and only on Home, Movies, Series, Live TV and Requests. In 1.2.0 Beta 9 on Apple devices; Android, Windows and Linux follow with their next beta. (reported by the team during beta testing) | in progress |
| SP-190 | 3 | Settings | Deeper settings pages open on the right beside the list instead of full screen, and Back returns to the page you came from. In 1.2.0 Beta 9 on iPad and Mac; the desktop follows. (reported by the team during beta testing) | in progress |
| SP-191 | 3 | Apple | Every top-level page has the same glow and background. In 1.2.0 Beta 9 on iPad and Apple TV; Linux follows. (reported by the team during beta testing) | in progress |
| SP-192 | 3 | Desktop | Selecting items in the sidebar and in the profile works the same as on the Mac, and moving between pages no longer hangs for about two seconds. (reported by the team during Linux testing) | in progress |
| SP-193 | 3 | Desktop | The window bar and frame look like the Mac: the sidebar colour matches, the profile opens without a cross-fade, the display scaling option from 1.1 returns, and rows and genre tiles have the same rounded corners on Mac, Linux and Windows. (reported by the team during beta testing) | in progress |
| SP-194 | 3 | Settings | Seasonal looks behave the same everywhere. In 1.2.0 Beta 9 on Apple devices; the other platforms follow with their next beta. (reported by the team during beta testing) | in progress |
| SP-195 | 3 | Playback | Player controls feel the same everywhere: Escape on the Mac closes one layer at a time, and the iPhone player opens sideways right away. In 1.2.0 Beta 9 on Apple devices; the desktop follows. (reported by the team during beta testing) | in progress |
| SP-197 | 3 | Settings | The same behaviour on every platform: the hint that the app is free appears only after two weeks of use, and Requests shows only with a valid Seerr sign-in. In 1.2.0 Beta 9 on Apple devices; the other platforms follow with their next beta. (reported by the team during beta testing) | in progress |
| SP-199 | 3 | Reliability | After an update the app keeps you signed in. This is checked by installing the update over a signed-in app on each platform. (reported by the team during beta testing) | in progress |
| SP-105 | 3 | Playback | Downloaded titles show their length and can be seeked. In the 1.2.0 beta on iPhone and iPad; Android follows with its next beta. (requested by `@malte9799`) | in progress |
| SP-108 | 3 | Android TV | Opening the Seerr search no longer crashes when a title appears twice in the results. It comes with the next Android TV 1.2.0 beta. (requested by `@dzsayow`, `justtdan`) | in progress |
| SP-100 | 3 | Windows | When adding a server on Windows, the Header value field can be clicked and typed into. It is in 1.2.0 Beta 11. (requested by `@taagada`) | in progress |
| SP-064 | 3 | Subtitles | SRT subtitles stay in sync after seeking on Android TV with Direct Play. Lines no longer go missing after a seek; whether the drift is gone still needs a check on a device. (requested by `@Stavros75`, `rocoooking`) | in progress |
| SP-207 | 3 | Apple | The bar for another device should show on iPhone whenever an Apple TV is playing. It works for us; we need the log of the Apple TV from the reported setup. (reported by `2i60p`) | planned |
| SP-208 | 3 | Desktop | Opening a title works again when the app is set to Russian on Windows and Linux. The fix comes with the first 1.2.0 beta. (requested by the team) | in progress |
| SP-209 | 3 | Android | After a long pause, playback continues without a "connection interrupted" message, and pictures that failed to load are asked for again. Both come with the next Android 1.2.0 beta. (requested by the team) | in progress |
| SP-210 | 3 | Android | Signing in to Emby on phones and tablets, and to Plex or Emby on Android TV, uses the same pages as on Apple devices. So does adding an account. (requested by the team) | in progress |
| SP-211 | 3 | Desktop | Signing in with Plex works again on Windows and Linux, on the same pages as the Mac. (requested by the team) | in progress |
| SP-212 | 3 | Apple TV | After a film ends, the title page shows the watched mark right away. (requested by the team) | planned |
| SP-213 | 3 | Linux | The apt, dnf and pacman package sources get the current version again. They still offer 1.0.9. (requested by the team) | in progress |
| SP-217 | 3 | Mac | The mouse pointer hides together with the player controls. A first fix is in 1.2.0 Beta 9, but it does not work for everyone yet. (reported by `2i60p`) | in progress |
| SP-218 | 3 | Home | Genre rows you choose always show on Home, also when many other rows are on. (reported by `2i60p`) | in progress |
| SP-220 | 3 | Mac | The Mac display stays on while a video plays, also on battery. This is still being checked. (reported by `__veyro__`) | in progress |
| SP-221 | 3 | Apple TV | The scroll bar no longer covers the list in Edit channels. (reported by `2i60p`) | in progress |
| SP-222 | 3 | Desktop | Double-clicking a word in a text field selects it on Windows and Linux. It comes with the first 1.2.0 beta. (reported by `ponchofreedo`) | in progress |
| SP-224 | 3 | Android TV | Edit channels comes to Android TV, and My requests and server administration look as on Apple TV. (requested by the team) | in progress |
| SP-110 | 3 | Subtitles | The subtitle appearance page in the player shows a live preview next to the settings. It is in 1.2.0 Beta 9 and still being checked. (requested by the team) | in progress |
| SP-205 | 3 | Apple TV | While the Apple TV player controls are showing, every left or right press seeks, and fast presses add up (1.2.0 Beta 9). The new picture while paused is still being checked. (requested by the team) | in progress |
| SP-223 | 3 | Subtitles | Subtitles can follow the caption style from the system settings on Apple devices. On Apple TV you choose it in the player. It is in 1.2.0 Beta 9 and still being checked. (requested by `2i60p`) | in progress |
| SP-236 | 3 | Settings | Custom headers entered while signing in stay saved after the app restarts, on iPhone, iPad, Mac and Apple TV. It is in 1.2.0 Beta 10. (requested by the team) | in progress |
| SP-237 | 3 | Seerr | With several accounts, signing in to one of them again keeps its Seerr sign-in, on iPhone, iPad, Mac and Apple TV. It comes with 1.2.0 Beta 11. (requested by the team) | in progress |
| SP-187 | 3 | Mac | Winter snowfall stays behind the profile, and a seasonal look you claimed can glow in its own colour. It is in 1.2.0 Beta 9 and still being checked. (reported by the team during Mac testing) | in progress |
| SP-198 | 3 | Apple | On the iPad episode list the description no longer runs into the remaining-time label. The fix is in 1.2.0 Beta 9 and still being checked. (reported by the team during beta testing) | in progress |
| SP-006 | 3 | Subtitles | Subtitles that follow each other directly show without a gap or flicker in between. (requested by the team) | done |
| SP-106 | 3 | Subtitles | Subtitles on Mac and iPad show in the subtitle look you chose in the settings. (requested by `2i60p`) | done |
| SP-027 | 3 | Settings | The End time in the player setting stays in sync between devices when settings sync is on. (requested by `kadn.`) | done |
| SP-012 | 3 | Apple | Handoff and AirPlay show up right away instead of after 10 to 60 seconds. (requested by the team) | done |
| SP-151 | 3 | Apple | The playback bar of another device shows at the bottom of the screen; tap it to steer that device, pause, resume or seek it, or continue here. The player of the other device closes when its playback ends. (1.2.0 Beta on iPhone, iPad and Mac) (requested by the team) | done |
| SP-104 | 3 | Playback | With Direct Play, choosing an audio or subtitle track by hand picks the right one, also when external subtitle files sit next to the video. (requested by `@udondan`) | done |
| SP-007 | 3 | Reliability | Leaving the player while a downloaded film plays offline and other downloads are running no longer crashes. (1.1.0) (requested by the team) | done |
| SP-096 | 3 | Apple TV | The sound starts together with the picture when the TV switches its frame rate, with no sound behind the loading circle. (requested by `@whereareiam`) | done |
| SP-101 | 3 | Apple TV | Posters show in Similar Movies and in collection rows on detail pages. (requested by `@andrey-lysikov`) | done |
| SP-098 | 3 | Windows | The screen and the system stay awake during playback on Windows. (requested by `@MukaanDE`) | done |
| SP-031 | 3 | Windows | Fullscreen on Windows covers the whole screen without taskbar, and the thin light border is gone. It is in 1.2.0 Beta 11. (requested by `@sml345`) | done |
| SP-065 | 3 | Library | Opening a movie collection lists its movies, also when movies are grouped into collections. Windows gets it with its first 1.2.0 beta. (requested by `@sml345`, `speedy7437`) | done |
| SP-067 | 3 | Mac | Home, Library, Genre, Search and Watchlist on the Mac show the right entries when a server lists the same title twice. (requested by the team) | done |
| SP-068 | 3 | Home | Home on Apple TV and Mac uses the same loader as the other platforms, so Next Up and the rows match everywhere. (requested by the team) | done |
| SP-069 | 3 | Library | Titles without a picture tag still show their poster on iPhone, iPad, Apple TV and Mac, as on the other platforms. (requested by the team) | done |
| SP-107 | 3 | Mac | The title and artwork of a video show in Control Center on the Mac again. (requested by `@augustinpasq`) | done |
| SP-033 | 3 | Linux | Search and request pages scroll smoothly on Linux. (requested by the team) | done |
| SP-066 | 3 | Reliability | A rare crash on iPhone when a screen is opened very deep in a navigation chain is found and fixed. (requested by the team) | done |
| SP-165 | 3 | Library | On Android, series pages open complete after a restart, seasons without episodes stay out of the list, and search says "1 Season" for a single season. (requested by the team) | done |
| SP-166 | 3 | Playback | Live TV lists update by themselves when a programme ends, and rows no longer stay empty when programmes overlap. (requested by the team) | done |
| SP-172 | 3 | Settings | On Windows and Linux, library covers, subtitle files and the Seerr check work with Jellyfin 12.4 and later. (requested by the team) | done |
| SP-201 | 3 | Android TV | On Android TV, Up, Down and OK move the focus as on Apple TV, the focus is white, and the time bar marks intro and outro. (requested by the team) | done |
| SP-202 | 3 | Home | Home keeps no empty space after the last card on Start is dismissed. (requested by the team) | done |
| SP-203 | 3 | Settings | Android remembers the Requests switch correctly again. (requested by the team) | done |
| SP-149 | 3 | Library | Series tiles show the number of unwatched episodes correctly, also when the server reports the number of seasons there. (requested by the team) | done |
| SP-196 | 3 | Apple TV | Apple TV transitions and focus are smoother: no black flash on title pages, no text before the title logo, and steady settings rows. (1.2.0 Beta 9) (reported by the team during beta testing) | done |
| SP-002 | 4 | Playback | The buffer size can be set on every device, and the buffer keeps filling while a video is paused. (requested by `sbly_ssuwance`) | in progress |
| SP-003 | 4 | Playback | Picture in Picture on the Mac uses the native system player window. (requested by `_jasminemilktea`) | in progress |
| SP-114 | 4 | Library | Downloaded titles show on Home while you are offline, and the download settings are easier to find. In the 1.2.0 beta on TestFlight for iPhone and iPad, and done on Android; the other platforms follow. (requested by `@robocrax`) | in progress |
| SP-162 | 4 | Library | A Downloads row sits at the top of the Profile, and the Downloads page is reworked. In the 1.2.0 beta on iPhone; iPad and Mac follow with the next beta, the desktop with its first beta. (requested by the team) | in progress |
| SP-227 | 4 | Playback | On Android, swiping across the picture seeks from where you are, as on iPhone. (requested by `tihu1407`) | planned |
| SP-228 | 4 | Playback | A setting stops a tap on the time bar from jumping, so only dragging seeks. (requested by `tihu1407`) | planned |
| SP-230 | 4 | Library | The language of a download can be chosen. (requested by `gaetan20`) | planned |
| SP-231 | 4 | Subtitles | Subtitles you added can be removed again, and Apple TV can search for subtitles. (requested by `rocoooking`) | planned |
| SP-112 | 4 | Playback | On iPhone and iPad, swiping across the picture seeks from where you are. It is in 1.2.0 Beta 9 and still being checked. (requested by `tihu1407`) | in progress |
| SP-115 | 4 | Playback | Ad segments that the server marks are skipped automatically, like intros, when automatic skipping is on. It is in 1.2.0 Beta 9 and still being checked. (requested by `@skoch13`) | in progress |
| SP-171 | 4 | Playback | The skip button for intros and credits: with auto-skip on it fills and skips at the end, with auto-skip off it shows full and fades out after a few seconds, and stays reachable while the player controls are open. (1.2.0 Beta 3 on iPhone and iPad, on TestFlight) (requested by the team) | done |
| SP-041 | 4 | Playback | The Next Episode button in the player can be hidden in the settings. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-167 | 4 | Playback | When Next Episode does not start by itself, it shows above the picture and fades out after a while, the same way on every platform. (requested by the team) | done |
| SP-004 | 4 | Playback | Pressing and holding plays at double speed on every platform. (1.1.1) (requested by the team, `_ishowprime_`) | done |
| SP-111 | 4 | Playback | A preview picture shows while you drag along the time bar on iPhone, iPad, Mac and Apple TV, if your server has preview pictures. (1.2.0 Beta 9) (requested by `2i60p`) | done |
| SP-029 | 5 | Seerr | Seerr signs in with your Jellyfin account without asking again. In 1.2.0 Beta 9 on iPhone, iPad and Mac; the other platforms follow with their next beta. (requested by `blissinterface`, `_ishowprime_`) | in progress |
| SP-076 | 5 | Seerr | Seerr signs in with your Plex account, so no separate Seerr login is needed. (requested by `blissinterface`) | in progress |
| SP-117 | 5 | Seerr | Seerr gets a Discover place of its own on phones and Apple TV. On iPad and Mac, popular and recommended titles already show under Requests, on iPhone in Search. (requested by `__veyro__`, `zqqqx`, `111izanagi`) | planned |
| SP-118 | 5 | Seerr | Requests show their download progress, as in Seerr. (requested by `rocoooking`) | planned |
| SP-119 | 5 | Seerr | You get a notification when a request is added or ready. (requested by `rocoooking`) | planned |
| SP-074 | 5 | Settings | A setting changed on one device is the same on all your other devices, in both directions, also the order of the Home rows. With Plex this does not work on Android yet. (requested by `rocoooking`) | in progress |
| SP-123 | 5 | Settings | Swiftly switches automatically between a local and an external address of the same server, for example at home and away through a VPN. (requested by `__veyro__`, `melvin`, `.c0rerv`) | planned |
| SP-082 | 5 | Settings | Jellyfin and Emby profiles can be protected with a four-digit PIN on this device, like a Plex profile PIN. (requested by the team) | planned |
| SP-126 | 5 | Library | Collections from the Jellyfin Home Sections plugin show on Home. (requested by `gaetan20`) | planned |
| SP-127 | 5 | Library | Watching progress can be synced to AniList. (requested by `@whereareiam`) | planned |
| SP-021 | 5 | Apple TV | Opening a series page from Home on Apple TV is one smooth movement. In 1.2.0 Beta 9; we are waiting for feedback. (requested by `mwansing`) | in progress |
| SP-022 | 5 | Home | On a cold start, Home gets the visible rows and their pictures ready before it appears. Built; the effect still needs a check on a device. (requested by the team) | in progress |
| SP-025 | 5 | Languages | The audio and subtitle language you picked for a series is remembered on all your devices. Built; it still needs a check with two devices. (requested by the team) | in progress |
| SP-037 | 5 | Admin | More server administration for admins on Mac, iPad, Apple TV and Android. The first pages are in. (requested by the team) | planned |
| SP-038 | 5 | Distribution | 1.2.0 is available in the stores and as a download for every platform. (requested by the team) | in progress |
| SP-053 | 5 | Linux | An AUR package for Arch Linux and CachyOS. (requested by the team, `bybrooklyn`) | planned |
| SP-071 | 5 | Mac | The director line on the Mac detail page matches the iPhone in size and spacing. (requested by the team) | planned |
| SP-159 | 5 | Distribution | Store pages and screenshots show the new design and Live TV, and describe Swiftly as a player for Jellyfin, Plex and Emby. (requested by the team) | in progress |
| SP-121 | 5 | Android TV | Seerr is available on Android TV when you sign in through Plex. Built, and still to be checked with a Plex account. (requested by `@alvarop1`) | in progress |
| SP-153 | 5 | Mac | A double-click on the title bar of the Mac window zooms or minimises it, as the system setting says. The first version was taken out again; a new one is written and being checked. The translated menu bar is in 1.2.0 Beta 9. (reported by `@vincelegithub`, GitHub issues #102 and #103) | in progress |
| SP-214 | 5 | Library | Detail pages can be customised: choose which buttons show on each device, shuffle included. Planned for 1.2.1. (requested by `@andrey-lysikov`) | planned |
| SP-215 | 5 | Apple TV | Similar titles on Apple TV also show titles you can request in Seerr, as on iPhone. (requested by the team) | planned |
| SP-226 | 5 | Seerr | Withdrawing your own Seerr request works on Apple TV too. (requested by `sosjaosh223823`) | planned |
| SP-229 | 5 | Apple TV | Libraries can be sorted ascending or descending on Apple TV. (requested by `zachorybinks`) | planned |
| SP-233 | 5 | Seerr | A server administrator sets Seerr up once for everyone on the server. (requested by `_ishowprime_`) | planned |
| SP-160 | 5 | Home | Continue Watching and Next Up can be shown as one row, sorted by when you last watched. Off by default, switch it on in the Home settings. (requested by `2i60p`, `gaetan20`) | in progress |
| SP-124 | 5 | Library | Libraries can be sorted ascending or descending on iPhone, iPad and Mac, and the choice is remembered after a restart. It is in 1.2.0 Beta 9 and still being checked. (requested by `zachorybinks`) | in progress |
| SP-125 | 5 | Settings | On iPhone, iPad and Mac, deleting from the server can be locked in the settings, for example on devices used by children. It is in 1.1.1; that the lock stays on after a restart is still being checked. (requested by `stormbreaker976`) | in progress |
| SP-084 | 5 | Settings | Live TV can be switched off in the Profile; the tab then disappears. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-083 | 5 | Settings | The subtitle look can be reset to its defaults. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-120 | 5 | Seerr | Seerr sign-in works without a password where the server allows it, and the button stays inactive until the fields are filled. (requested by `@djandrew2005`) | done |
| SP-072 | 5 | Home | Pinned library names on Home follow a rename on the server. (1.1.2) (requested by `@andrey-lysikov`) | done |
| SP-075 | 5 | Playback | Very long episode and version titles, for example in the version picker after pressing and holding Play, are shortened so the list stays readable, and the full title is still one tap away. (requested by the team) | done |
| SP-073 | 5 | Playback | Live TV: watch the TV channels of your server and browse the program guide. (requested by `@ionuttbara`, `blissinterface`) | done |
| SP-042 | 5 | Library | A switch shows missing episodes. (requested by the team) | done |
| SP-043 | 5 | Home | New in Series and New in Anime are separate rows on Home. (requested by `@WimWamWom`) | done |
| SP-070 | 5 | Library | Episodes in lists can show their own episode image instead of the series poster. (requested by `moeamen1`) | done |
| SP-156 | 5 | Settings | The support note is smaller, appears later and less often, and goes away with one tap (issue #78). (requested by the team) | done |
| SP-157 | 5 | Desktop | On Windows and Linux the size of the interface can be set (90, 100, 115 or 130 percent), and the mouse wheel over the picture changes the volume on Linux. (requested by the team) | done |
| SP-015 | 5 | Library | Libraries can be switched off in the Appearance settings on iPhone, iPad and Mac, so they no longer show up in the app. (1.2.0 Beta 9) (requested by the team, `kadn.`) | done |
| SP-028 | 5 | Settings | The player menus are simpler: Settings, Subtitles & Audio, and Episodes and Chapters. On iPhone, iPad and Mac each has one close button; on Apple TV the Back button closes them. (1.2.0 Beta 9) (requested by the team) | done |
| SP-154 | 5 | Settings | A free Winter look until 15 January, with calm snowfall that can be switched off (idea by `@andrey-lysikov`). Seasonal looks come and go by date. (1.2.0 Beta 9) (requested by the team) | done |
| SP-155 | 5 | Settings | A new list of looks with new names and colours. (1.2.0 Beta 9) (requested by the team) | done |
| SP-040 | 6 | Library | Mac, Windows and Linux let you choose and reorder the libraries in the sidebar by dragging. (requested by the team) | planned |
| SP-046 | 6 | Library | Theme music plays quietly on the series page on Apple TV and Android TV. (requested by the team) | planned |
| SP-048 | 6 | Settings | The quality can depend on the network, and the Home sections can be chosen and ordered. (requested by the team) | planned |
| SP-051 | 6 | Home | A media bar at the top of Home shows featured titles, possibly with Seerr. (requested by `kadn.`) | planned |
| SP-128 | 6 | Apple | The iPad can act as a touch remote while a video plays on an external display. (requested by `stormbreaker976`) | planned |
| SP-186 | 6 | Playback | An optional setting limits handover to devices on the same local network. (reported by `andrey-lysikov`, GitHub issue #105) | planned |
| SP-216 | 6 | Library | The same movie in two libraries, for example in 1080p and 4K, offers a choice of version. (requested by `ponchofreedo`) | planned |
| SP-232 | 6 | Library | Collections can use landscape covers on Apple TV, Windows and Linux. (requested by `mcasillas916`) | planned |
| SP-234 | 6 | Playback | An option asks for the version every time you press Play. (requested by `moncop_01`, `@eio-2`) | planned |
| SP-235 | 6 | Library | Collections get a place of their own in the navigation and in search, and can be shown as cards on Home. (requested by `ponchofreedo`, `2i60p`) | planned |
| SP-044 | 6 | Apple TV | Apple TV can share the app log through a QR code. It is in 1.2.0 Beta 9 and still being checked. Android TV follows with its next beta. (requested by the team) | in progress |
| SP-045 | 6 | Android | After a crash the app offers to share the report. It comes with the next Android 1.2.0 beta. (requested by the team) | in progress |
| SP-049 | 6 | Library | Collections can use landscape covers on iPhone, iPad, Mac and Android, and each episode shows its own description and rating. (requested by `mcasillas916`) | done |
| SP-001 | 7 | Subtitles | Subtitles move up while the player controls are showing, so the controls never cover them. (1.1.1) (requested by the team) | done |
| SP-013 | 7 | Playback | Chapters and more subtitle languages are available in the player. (requested by `stormbreaker976`) | done |
| SP-057 | 7 | Reliability | When a server refuses your sign-in, the page says so and offers Sign in again, with the address and user name already filled in. (1.1.1) (requested by the team) | done |
| SP-058 | 7 | Reliability | Downloads wait out a bad connection or a server that is down and carry on afterwards. (1.1.1) (requested by the team) | done |
| SP-079 | 7 | Reliability | Showing the password no longer brings up a save-password prompt that blocks sign-in. (requested by the team) | done |
| SP-080 | 7 | Reliability | Password managers can fill in the sign-in fields on Android. (requested by the team) | done |
| SP-081 | 7 | Reliability | Entering a Plex profile PIN no longer offers to save it as a password. (requested by the team) | done |
| SP-061 | 7 | Playback | Autoplay asks "Still watching?" and pauses after three episodes in a row with no input, on every platform. (1.1.1) (requested by the team) | done |
| SP-016 | 7 | Home | Next Up includes series you watch again, with a maximum-days setting like Jellyfin Web. Off by default; resumable titles already show in Continue Watching. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-017 | 7 | Home | Pinned libraries and collections on Home show posters instead of placeholders. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-018 | 7 | Library | The Watched by list shows profile pictures instead of initials. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-019 | 7 | Library | The alphabet index is available on the iPhone again, controlled by its setting. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-020 | 7 | Admin | The server administration screen opens at once and loads the slow library details afterwards. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-023 | 7 | Library | On iPhone, iPad and Mac you can filter by year and language, hide empty series and delete from the server. The year and language filter is on Apple TV too. (1.1.1) (requested by `@PutzJimmy`, `nicestdan`) | done |
| SP-056 | 7 | Library | Save on a Plex title adds it to your Plex Watchlist, and the Watchlist keeps its sorting and filters. (1.1.1) (requested by the team) | done |
| SP-062 | 7 | Languages | The Russian remaining-time text reads correctly. (1.1.1) (requested by `@andrey-lysikov`) | done |
| SP-034 | 7 | Desktop | The interface can be scrolled by touch on Linux. (1.1.0) (requested by `@imhemish`) | done |
| SP-032 | 7 | Desktop | On the detail page of a series or film the description has room below it and More can be clicked, on Linux and Windows. (1.1.1) (requested by the team) | done |
| SP-059 | 7 | Desktop | Pages open smoothly on Linux and Windows, and the window returns to its previous state after fullscreen. (1.1.1) (requested by the team) | done |
| SP-060 | 7 | Mac | The menu bar commands on the Mac open the right page. (1.1.1) (requested by the team) | done |
| SP-010 | 7 | Android | The Next Episode button starts the episode and does not mark it as watched. (1.1.0) (requested by `@kishyxd`, `@GamarraDiazOscar`, `zqqqx`) | done |
| SP-039 | 7 | Subtitles | Subtitle font, size, colors and background can be styled. (1.1.0) (requested by `@skoch13`, `rocoooking`) | done |
| SP-047 | 7 | Settings | Custom HTTP headers can be set per server, for example for Cloudflare Access or Authelia. (requested by `@dxmoc`) | done |
| SP-055 | 7 | Subtitles | The subtitle delay can be adjusted during playback. (1.0.5) (requested by the team) | done |
| SP-129 | 7 | Playback | Watch Together: start a SyncPlay group from a title's More menu and everyone's playback stays in sync. (1.0.5) (requested by `nicestdan`) | done |
| SP-130 | 7 | Apple | AirPlay works from the player on iPhone, iPad and Mac. (1.1.0) (requested by `jeanluce`) | done |
| SP-131 | 7 | Apple TV | Each Apple TV user can have their own Jellyfin account and picks the profile at start. (requested by `@PutzJimmy`, `willimac`) | done |
| SP-132 | 7 | Library | Downloads can be made in a lower quality. (requested by `rocoooking`) | done |
| SP-133 | 7 | Apple TV | Playback no longer shows a black screen, and Dolby Vision profile 5 and TrueHD play correctly. (1.1.0) (requested by `@Thamer03x`, `@beveradb`) | done |
| SP-134 | 7 | Android | The app no longer crashes right after launch on some 64-bit Android devices. (1.1.1.1) (requested by `@code-by-gunnar`) | done |
| SP-054 | 7 | Subtitles | Subtitles can be searched and added from the player on iPhone, iPad, Android, Windows and Linux. Not for Plex. (1.1.1) Mac follows with 1.2.0. (requested by `rocoooking`) | done |
| SP-113 | 7 | Library | The original language can be picked as the playback language. (1.1.1) (requested by `gaetan20`) | done |
| SP-116 | 7 | Android TV | The app can be installed on 32-bit Android TV devices. (1.1.1.1) (requested by `foxypuma_`) | done |
| SP-122 | 7 | Seerr | Each profile can use its own Seerr account. (1.1.1) (requested by `blissinterface`) | done |
| SP-014 | 7 | Home | Next Up no longer repeats a series that is already in Continue Watching. (1.1.1) (requested by the team) | done |
| SP-225 | 7 | Seerr | You can withdraw your own Seerr request while it is still waiting, on iPhone, iPad, Mac and Android. (1.1.1) (requested by `sosjaosh223823`) | done |

## Not planned

- Apps for Samsung Tizen and LG webOS.
- Trakt.
- Music playback inside the player.
- Accounts with us and tracking: never.
