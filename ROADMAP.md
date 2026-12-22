# Roadmap

Swiftly Player is a free, native Jellyfin client for iPhone, iPad, Mac, Apple TV, Android, Android TV, Windows and Linux.
This page lists everything that is in progress, planned or done for the player, small things included, in one table.
Finished items name the release that brought them. Nothing has a date: things ship when they work.
Each item names who asked for it: a Discord user name, a GitHub handle, or the team.

Last reviewed: 2026-12-22 12:53 UTC

## In progress: the first 1.2.0 desktop beta

The first Linux and Windows beta is still in testing. It gets the same state as Beta 9 of the Apple apps, and new packages follow once the checks are green.

The iPhone, iPad, Mac and Apple TV betas are on TestFlight. The Android beta is under review on Google Play. The remaining 1.2.0 work on those platforms is focused on bug fixes, performance and reliability. New features are planned for later versions.

## How to read the table

Items are sorted by priority, then by rank inside a priority. The priorities are:

1. In progress: the new design, device by device.
2. Next, after the redesign: translation and the focus on TV.
3. Next: open bugs.
4. Next: playback, subtitles and downloads.
5. Next: library, Home, Seerr, settings and platforms.
6. Wanted, not scheduled yet.
7. Done: shipped in a release.

Status is one of `planned`, `in progress` or `done`. `done` without a release means finished and waiting for the next update. The app collects no data; progress goes only to your own server.

## Give feedback

- Bugs: [open an issue](https://github.com/paulherter/swiftly-player/issues/new/choose).
- Ideas: post them in [Discord](https://discord.gg/MeGwfv3UwN). Describe the problem you have before the solution you want.
- Questions and chat: [Discord](https://discord.gg/MeGwfv3UwN).
- To build something yourself, open an issue first so nobody works twice on the same thing, then follow
  [CONTRIBUTING.md](CONTRIBUTING.md).

## The list

| ID | Priority | Area | Item | Status |
| --- | --- | --- | --- | --- |
| SP-087 | 1 | Mac | The redesigned Mac app is in TestFlight. Release checks cover playback, resizing, full screen and scrolling in a real window. (requested by the team) | in progress |
| SP-088 | 1 | Apple TV | The redesigned Apple TV app is in TestFlight. The remaining work focuses on remote control, focus, playback and Live TV reliability. (requested by the team) | in progress |
| SP-089 | 1 | Android | The 1.2.0 Android beta is under review on Google Play. The remaining work focuses on playback, layout and reliability. (requested by the team) | in progress |
| SP-090 | 1 | Android TV | Check the Android TV beta on a TV once it is available, including remote navigation, playback, subtitles and downloads. (requested by the team) | planned |
| SP-091 | 1 | Windows | The current Windows 1.2.0 Setup passed installation, startup and removal. The portable build passed native navigation, download settings and the film-to-collection route. Playback and window controls passed on the earlier candidate. (requested by the team) | in progress |
| SP-092 | 1 | Linux | The first Linux 1.2.0 candidate passed installation, playback and Downloads checks. Feedback from the hands-on check of Build 9 is being fixed, and a new candidate follows before beta approval. (requested by the team) | in progress |
| SP-078 | 1 | Settings | The welcome and sign-in pages have a new look, with a quiet moving shimmer in the background, and signing in on a new device works with a QR code. (requested by the team) | in progress |
| SP-135 | 1 | Apple TV | Apple TV Home and detail pages use the same fonts, weights, glass buttons and icons as iPhone, iPad and Mac, so the apps look like one family. The glow around the focused tile gets softer, so it shows on bright covers without being too strong on dark ones. (requested by the team) | in progress |
| SP-136 | 1 | Apple TV | On the Apple TV detail page the colours follow the cover again, long episode names are shortened, the description is shorter, and year, length, stars and age rating have balanced sizes. The Watchlist, Watched and More buttons sit in the same row as Play, so moving down goes straight to the episodes. (requested by the team) | in progress |
| SP-137 | 1 | Apple TV | The Apple TV top bar shows an icon with Home, Movies, Series and Search, and the icons stay readable on the focused item. The soft blur sits only behind the buttons, so covers reach the top edge. The Watchlist icon is filled and the profile picture is a little larger. (requested by the team) | in progress |
| SP-138 | 1 | Apple TV | Apple TV settings look like the iPad: categories on the left, the settings on the right, in the same order and with the same cards. Live TV can be switched on and off there; faster stepping through the list is being finished. (requested by the team) | in progress |
| SP-139 | 1 | Apple TV | The "Who is watching" page and the search page on Apple TV use the same parts as the other devices, and the filter buttons are glass buttons like everywhere else. (requested by the team) | planned |
| SP-140 | 1 | Apple TV | The Apple TV player gets the new design: title at the top, the same glass look, and the menus for settings, audio, subtitles and episodes as full-screen pages. (requested by the team) | planned |
| SP-141 | 1 | Apple TV | Live TV on Apple TV shows the program guide with "Now", opens quickly and moves through the list in every direction. Smoother stepping between channels and opening the player from the guide are being finished. (requested by the team) | in progress |
| SP-142 | 1 | Apple TV | Corners on Apple TV are as round as on the other devices, and the "Continue Watching" opening transition returns. The transition is built and is being checked on a device. (requested by the team) | in progress |
| SP-143 | 1 | Mac | On the Mac, the profile picture in the top bar is as large as the Movies, Series and Search bar, the page gradient has no visible edges from the background picture, and the Watchlist opened from the sidebar has its cover colour at the top and no back button. (requested by the team) | in progress |
| SP-144 | 1 | Mac | On the Mac, the remote player opens from the bottom and closes downward as on iPhone and iPad, and "Add season" opens a Mac menu instead of a touch menu. (requested by the team) | planned |
| SP-145 | 1 | Mac | The Mac app (also available as an iPad app on Mac) is checked in a real window page by page: sign-in, search, settings, playback and the menu bar, before the new design update is released. (requested by the team) | in progress |
| SP-146 | 1 | Apple | The iPad and iPhone pages are checked against each other one by one, for example Settings, Live TV and Add server, so every page has the same header, glow and spacing. (requested by the team) | in progress |
| SP-147 | 1 | Home | A new transition for "Continue Watching", and all page and player transitions are reworked for the next version. (requested by the team) | planned |
| SP-168 | 1 | Android TV | After the Android phone and tablet are finished, Android TV is checked on a real TV with the remote, page by page, together with Apple TV's behaviour. (requested by the team) | planned |
| SP-086 | 1 | Apple | The iPad app has the new design, laid out for the larger screen: sidebar, pages beside the sidebar, Profile as a sheet with the list on the left and settings in the same split. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-077 | 1 | Settings | The settings are simpler and easier to scan, Home customization included; on the iPad they use a list and a page side by side. (1.2.0 Beta, on TestFlight) (requested by the team, `rocoooking`) | done |
| SP-024 | 1 | Settings | The Home settings are cleaner and easier to find. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-085 | 1 | Apple | The iPhone app has the new design on every page, with new animations. (requested by the team) | done |
| SP-161 | 1 | Apple | The iPhone Duo (foldable) has its own layout: the outer screen uses the iPhone layout, the inner screen the iPad layout with the sidebar. It is finished and goes out with the next beta. (requested by the team) | done |
| SP-163 | 1 | Android | Android player: subtitles seeked into the middle of a cue show at once, Adjust timing moves by 0.1 s like on iPhone, and the end of a file after a seek is the end instead of a false connection notice. (requested by the team) | done |
| SP-164 | 1 | Mac | The Mac app builds as a Mac app again: full screen keeps the title bar's room, resizing the window takes the new size at once, and Esc closes sheets, covers and pages. (requested by the team) | done |
| SP-093 | 2 | Languages | Translation: one shared language file in the core holds every text of the app in every language, so all platforms show the same words and nothing appears in the wrong language. English is the base language; a check now stops untranslated text before a release. (requested by the team, `@augustinpasq`, `kadn.`, `rocoooking`) | in progress |
| SP-052 | 2 | Languages | More app languages: German and English stay first-class, French comes next, then the most used languages. (requested by `@augustinpasq`) | in progress |
| SP-094 | 2 | Android TV | On Android TV the focused item is clearer and larger, and on a series page moving down goes to the episodes instead of scrolling the page. (requested by `@code-by-gunnar`, `@whereareiam`) | planned |
| SP-095 | 2 | Apple TV | In the TV settings, pressing Right enters the list, the side without focus is dimmed, and Back returns to where you were. (requested by `@whereareiam`) | planned |
| SP-026 | 2 | Languages | Times, durations and ratings follow the chosen app language on every platform. (requested by `kadn.`, `rocoooking`) | done |
| SP-036 | 2 | Apple TV | Apple TV has an optional focus outline that can be switched on or off in the settings, and the selected item is larger than today. (requested by `zqqqx`, `@whereareiam`) | done |
| SP-200 | 2 | Languages | Counted phrases such as movies left, episodes, the sleep timer and days ago follow the plural rule of the chosen language, and the Mac menu titles, including Go to > Requests, show in English and Russian. (requested by the team) | done |
| SP-063 | 3 | Android TV | The audio track menu lists every audio track of the server and switching works, also when the server transcodes. AC-3 audio in MKV files plays with sound and the menu no longer hangs on loading. (requested by `@andrey-lysikov`, `@Oxulyss`, `sosjaosh223823`, `blissinterface`) | in progress |
| SP-097 | 3 | Playback | Playback comes back with picture and sound after a pause with the screen off. The pipeline is rebuilt after a long background; it waits for a check on a device. (requested by `bybrooklyn`) | in progress |
| SP-005 | 3 | Subtitles | Subtitles are sharp and always appear when selected, and look the same on every platform: on Android a thick outline no longer makes the letters look thin. (requested by the team) | in progress |
| SP-110 | 3 | Subtitles | The subtitle appearance page in the player shows a live preview next to the settings. (requested by the team) | planned |
| SP-011 | 3 | Android | Opening a large series no longer crashes on Android TV devices with little memory. (requested by `@yaead777-jpg`, `__veyro__`) | in progress |
| SP-109 | 3 | Android TV | A downloaded movie plays at its full frame rate, and the quality label shows what is actually played. (requested by `rocoooking`) | planned |
| SP-008 | 3 | Apple TV | Autoplay stops when the Apple TV goes to sleep, so it no longer starts the next episode and wakes the TV. The change is built and waits for a check on a real Apple TV. (requested by `@JamesTweak`) | in progress |
| SP-009 | 3 | Apple TV | Sound from another app does not start again inside Swiftly Player after an episode ends. (requested by `mwansing`) | planned |
| SP-103 | 3 | Android | The picture no longer flickers when you change pages, open or close the settings, or leave the player. (requested by `@GamarraDiazOscar`) | planned |
| SP-099 | 3 | Windows | Seerr sign-in and the Requests page passed with a test server in the native Windows candidate. A check with a live server is pending. (requested by `rocoooking`) | in progress |
| SP-030 | 3 | Seerr | The season picker sheet has even spacing and clean rounded corners at the bottom, also on phones. The change is built and is being checked. (requested by the team) | in progress |
| SP-148 | 3 | Reliability | A crash right when the first 1.2 beta is opened on iPhone is being tracked down. Two reports exist; they wait for a crash log. (requested by the team) | planned |
| SP-150 | 3 | Mac | Scrolling on the Mac is smooth on every page. The Live TV guide is much smoother now (late frames in a large window went from 59 % to 14 %); the remaining stutters are being removed. Typing in the search field and hover highlights feel slow in the hands-on check; this is being measured and fixed. (requested by the team) | in progress |
| SP-169 | 3 | Reliability | A polish pass across iPhone, iPad, Mac and Apple TV: every page compared against the others, animation hitches measured at 60 Hz and 30 Hz, and only small fixes, no new designs. (requested by the team) | planned |
| SP-170 | 3 | Library | Faster start: Continue Watching and Home load sooner after opening the app, measured and fixed where the time is lost. (requested by the team) | planned |
| SP-173 | 3 | Playback | Keep Watch Together and remote playback commands on one Apple device connection. A local socket test received the join, play, handover and pause messages on one connection. A device check with Jellyfin 12.4 is pending. (reported by `privateloris`, GitHub issue #106) | in progress |
| SP-174 | 3 | Apple TV | Left and right edge presses on the first-generation Siri Remote jump again during playback, also when the finger slides just before the press. The fix is built and waits for a check with that remote. (reported by `andrey-lysikov`, GitHub issue #107) | in progress |
| SP-175 | 3 | Android | Keep the centre channel audible on stereo headphones. The corrected mix passed signal tests. Streaming and offline playback on Android 16 still need a device check. (reported by `malte9799`, GitHub issue #108) | in progress |
| SP-176 | 3 | Playback | The Live TV guide shows programmes on every row of a long channel list. The cause is found: the app asked only for the first rows, and rows further down stayed empty. The fix is written and being tested, and follows in a later beta. (reported by `2i60p`, Discord message 1583880218454794403) | in progress |
| SP-177 | 3 | Home | Show title logos on Apple TV Home when enabled. The tvOS simulator showed the logo with the option on and the title as text with it off or when no logo exists. A physical Apple TV check is pending. (reported by `2i60p`, Discord message 1583880218454794403) | in progress |
| SP-178 | 3 | Apple TV | Investigate channels disappearing in Apple TV search. A matching channel stayed visible when refining the query in the Live TV guide with a large test list. The original reported setup still needs a check. (reported by `2i60p`, Discord message 1583973206845431900) | in progress |
| SP-204 | 3 | Library | On iPad and Mac, your Downloads open from the profile, with Live TV on or off. (requested by the team) | in progress |
| SP-205 | 3 | Apple TV | Every left or right press seeks, also a second one shortly after the first, several fast presses add up, and skipping while paused shows the new picture. (requested by the team) | in progress |
| SP-179 | 3 | Playback | Investigate the seek bar animation glitch. The platform and build still need to be verified. (reported by `2i60p`, Discord message 1583515408131162204) | planned |
| SP-180 | 3 | Playback | Keep the scrub time in place when a TV preview thumbnail loads. The recording shows the time moving sideways as the thumbnail appears. The fix is in the next beta. (reported by `2i60p`, Discord message 1583515032933634048) | in progress |
| SP-181 | 3 | Desktop | Show the correct seasonal look, make the compact preview reopen and start previews with their own colour. Winter activation and snowfall behind the profile passed in native Linux and Windows builds. Android tests verified restoring the previous look after the season. Apple gift screens now show the end date. Apple and desktop expiry, the Android device check and reopening the compact preview still need verification. Snowfall is being rebuilt on all platforms, see SP-189. (reported by the team during Linux testing) | in progress |
| SP-182 | 3 | Desktop | Fix the scroll headers and blur on Home, Films, Series and Requests. Open Live TV and Requests as normal sections. Keep the profile scale stable and keep the system window bar clear of app controls. Fade detail artwork and its gradient together. The visible edge during series opening is fixed in the Linux test build. Live TV, Requests, window controls and opening and closing the profile passed on both native desktop builds. Both passed the same Home, detail and playback-settings sequence. The download list and options open separately, and the collection link returns to the same film. The collection title needs another layout pass. A separate Windows VM comparison reduced the median frame interval during the profile test from 95 to 47 ms. (reported by the team during Linux testing) | in progress |
| SP-183 | 3 | Desktop | Match the macOS player menus for episodes, chapters, audio, subtitles and settings. The matched episode card width and the running episode's remaining-time label passed on Linux and Windows. Skip Intro passed on native Linux. Linux now starts playback with the saved audio track and passed switching between German AC-3 and English AAC. The latest Windows build passed the navigation and player-settings check. Season picker and More selection are part of the final interaction review. Device handover sent the correct title and position to a test receiver. Playback on a physical receiver still needs checking. The hands-on check also asks for the same player as on the Mac: no size jump when the player opens, matching device icons, coloured selection in the menus, one scroll area per menu, the subtitle look and Adjust timing, episode hover and season picker, and a right-click menu that does not darken the page. (reported by the team during Linux testing) | in progress |
| SP-184 | 3 | Desktop | Keep Seerr sign-in in the profile pane and align its header and form with the other settings. The Back button works in both desktop builds. Windows and native Wayland sign-in passed with password paste and Enter. (reported by the team during Linux testing) | in progress |
| SP-185 | 3 | Apple TV | Keep the fast-scrolling indicator clear of the alphabet index. The latest candidate includes another correction. Fast scrolling in both directions still needs a check with a Siri Remote. (reported by `andrey-lysikov`, GitHub issue #96) | in progress |
| SP-187 | 3 | Mac | Keep Winter snowfall behind the profile and let a claimed seasonal look use its own colour. (reported by the team during Mac testing) | in progress |
| SP-188 | 3 | Languages | Use the chosen app language for the active download count on iPhone and the description and device picker actions on Apple TV. The current Apple TV build was checked against the English catalog. The active download count showed English on the iPhone and iPad simulators and Russian on the iPhone simulator. The iPhone also used English when the device language was unsupported. Android menu and loading accessibility labels now use the shared catalog. (reported by the team during beta testing) | in progress |
| SP-189 | 3 | Apple | Snowfall is rebuilt on every platform. The flakes fall smoothly at the full frame rate, keep falling after a pause, after Live TV and when the profile opens and closes, and show only on Home, Movies, Series, Live TV and Requests. Linux gets the same snowfall in its window. (reported by the team during beta testing) | in progress |
| SP-190 | 3 | Settings | Deeper settings pages, for example Seerr and Appearance > Libraries > All, open on the right beside the list instead of full screen, and Back returns to the page you came from. Checked on Mac, iPad, Linux and Windows. (reported by the team during beta testing) | in progress |
| SP-191 | 3 | Apple TV | Every top-level page has the same glow and background: Requests and Watchlist on Linux, Requests on iPad, no stripes in the gradient, and on Apple TV the blur is still there after scrolling down a series, opening a title and going back. (reported by the team during beta testing) | in progress |
| SP-192 | 3 | Desktop | Selecting items in the sidebar and in the profile works the same as on the Mac, and moving between pages no longer hangs for about two seconds. (reported by the team during Linux testing) | in progress |
| SP-193 | 3 | Desktop | The window bar and frame look like the Mac: the sidebar colour matches, the profile opens without a cross-fade, the display scaling option from 1.1 returns, and rows and genre tiles have the same rounded corners on Mac, Linux and Windows. (reported by the team during beta testing) | in progress |
| SP-194 | 3 | Settings | Seasonal looks behave the same everywhere: the Winter look shows the right picture when you claim it, the snowfall option has its text on the left and its switch on the right and can be switched, Apple TV shows the Pumpkin look instead of Winter and has its app icon, and the Linux window no longer jumps to the centre. (reported by the team during beta testing) | in progress |
| SP-195 | 3 | Playback | Player controls feel the same everywhere: on the Mac, Escape leaves full screen first and each press closes only one layer; on iPhone the player opens sideways right away; on the desktop the mouse pointer and controls hide while you watch; on Apple TV the right end of the time bar stays fixed and a still picture shows while the scrub preview loads. (reported by the team during beta testing) | in progress |
| SP-196 | 3 | Apple TV | Apple TV transitions and focus are smoother: Continue Watching no longer flies in, the detail page does not flash black, the focused settings row is white but not larger, the title logo does not flash its text first and lightens better, Live TV loads, and holding a direction scrolls fast. (reported by the team during beta testing) | in progress |
| SP-197 | 3 | Settings | The same behaviour on every platform: Support Swiftly works the same, the hint that the app is free appears only after two weeks of use, and Requests shows only with a valid Seerr sign-in, also on Android and desktop. (reported by the team during beta testing) | in progress |
| SP-198 | 3 | Apple | On the iPad episode list the description no longer runs into the remaining-time label. (reported by the team during beta testing) | in progress |
| SP-199 | 3 | Reliability | After an update the app keeps you signed in. This is checked by installing the update over a signed-in app on each platform. (reported by the team during beta testing) | in progress |
| SP-006 | 3 | Subtitles | Subtitles that follow each other directly show without a gap or flicker in between. (requested by the team) | done |
| SP-106 | 3 | Subtitles | Subtitles on Mac and iPad show in the subtitle look you chose in the settings. (requested by `2i60p`) | done |
| SP-027 | 3 | Settings | The End time in the player setting stays in sync between devices when settings sync is on. (requested by `kadn.`) | done |
| SP-012 | 3 | Apple | Handoff and AirPlay show up right away instead of after 10 to 60 seconds. (requested by the team) | done |
| SP-151 | 3 | Apple | The playback bar of another device shows at the bottom of the screen; tap it to steer that device, pause, resume or seek it, or continue here. The player of the other device closes when its playback ends. In the 1.2.0 beta for iPhone and iPad; the Mac follows. (requested by the team) | done |
| SP-104 | 3 | Playback | With Direct Play, choosing an audio or subtitle track by hand picks the right one, also when external subtitle files sit next to the video. (requested by `@udondan`) | done |
| SP-007 | 3 | Reliability | Leaving the player while a downloaded film plays offline and other downloads are running no longer crashes. (1.1.0) (requested by the team) | done |
| SP-105 | 3 | Playback | Downloaded titles show their length and can be seeked. (requested by `@malte9799`) | done |
| SP-096 | 3 | Apple TV | The sound starts together with the picture when the TV switches its frame rate, with no sound behind the loading circle. (requested by `@whereareiam`) | done |
| SP-101 | 3 | Apple TV | Posters show in Similar Movies and in collection rows on detail pages. (requested by `@andrey-lysikov`) | done |
| SP-108 | 3 | Android TV | Opening the search no longer crashes when a title appears twice in the Seerr results. (requested by `@dzsayow`) | done |
| SP-100 | 3 | Windows | When adding a server on Windows, the Header value field can be clicked and typed into. (requested by `@taagada`) | done |
| SP-098 | 3 | Windows | The screen and the system stay awake during playback on Windows. (requested by `@MukaanDE`) | done |
| SP-064 | 3 | Subtitles | SRT subtitles stay in sync after seeking on Android TV. (requested by `@Stavros75`, `rocoooking`) | done |
| SP-031 | 3 | Windows | Fullscreen on Windows covers the whole screen without taskbar. A thin light border with rounded corners remains at the edge and is being removed. (requested by `@sml345`) | done |
| SP-102 | 3 | Apple TV | The fast-scroll indicator no longer covers the letter strip. (requested by `@andrey-lysikov`) | done |
| SP-065 | 3 | Library | Opening a movie collection lists its movies, also when movies are grouped into collections. (requested by `@sml345`, `speedy7437`) | done |
| SP-067 | 3 | Mac | Home, Library, Genre, Search and Watchlist on the Mac show the right entries when a server lists the same title twice. (requested by the team) | done |
| SP-068 | 3 | Home | Home on Apple TV and Mac uses the same loader as the other platforms, so Next Up and the rows match everywhere. (requested by the team) | done |
| SP-069 | 3 | Library | Titles without a picture tag still show their poster on iPhone, iPad, Apple TV and Mac, as on the other platforms. (requested by the team) | done |
| SP-107 | 3 | Mac | The title and artwork of a video show in Control Center on the Mac again. (requested by `@augustinpasq`) | done |
| SP-033 | 3 | Linux | Search and request pages scroll smoothly on Linux. (requested by the team) | done |
| SP-066 | 3 | Reliability | A rare crash on iPhone when a screen is opened very deep in a navigation chain is found and fixed. (requested by the team) | done |
| SP-165 | 3 | Library | Series pages open complete after a restart on Android, a series seeds its picture before the answer arrives, and seasons without episodes stay out of the season list. Search says "1 Season" for a single season. (requested by the team) | done |
| SP-166 | 3 | Playback | Live TV lists wake up when the running program ends and ask again at once, so overlapping programs no longer leave a row empty. The Live TV switch reads "Live TV (Beta)" on every platform. (requested by the team) | done |
| SP-172 | 3 | Settings | Newer Jellyfin servers (12.4 and later) no longer reject the app's requests for the Seerr library check, library covers and external subtitle files on Windows and Linux: every platform now sends the sign-in token in one way, built once in the shared core. (requested by the team) | done |
| SP-201 | 3 | Android TV | Android TV works like Apple TV: Up, Down and OK move the focus the same way, focus into the tab bar and the first Live TV cell, white focus, regular tile captions, arrows on Add account and Add server, and intro and outro marks on the time bar. (requested by the team) | done |
| SP-202 | 3 | Home | Home keeps no empty space after the last card on Start is dismissed. (requested by the team) | done |
| SP-203 | 3 | Settings | Android remembers the Requests switch correctly again. (requested by the team) | done |
| SP-149 | 3 | Library | Series tiles show the number of unwatched episodes correctly, also when the server reports the number of seasons there. (requested by the team) | done |
| SP-002 | 4 | Playback | The buffer size can be set on every device, and the buffer keeps filling while a video is paused. (requested by `sbly_ssuwance`) | in progress |
| SP-003 | 4 | Playback | Picture in Picture on the Mac uses the native system player window. (requested by `_jasminemilktea`) | in progress |
| SP-004 | 4 | Playback | Pressing and holding plays at double speed on every platform, with picture and sound in sync. (requested by the team) | in progress |
| SP-111 | 4 | Playback | A preview picture shows while you drag along the time bar, on iPhone, iPad, Mac and Apple TV. It is in the test version. (requested by `2i60p`) | in progress |
| SP-112 | 4 | Playback | Relative seeking: slide anywhere on the screen to move forward or back, instead of tapping the bar. In the 1.2.0 beta on TestFlight for iPhone and iPad; Android follows. (requested by `tihu1407`) | in progress |
| SP-054 | 4 | Subtitles | Subtitles can be searched, added, changed and removed inside the app. (requested by `rocoooking`) | planned |
| SP-113 | 4 | Library | The download language can be chosen, and Original can be picked as the playback language. (requested by `gaetan20`) | planned |
| SP-114 | 4 | Library | Downloaded titles show on Home while you are offline, and the download settings are easier to find. In the 1.2.0 beta on TestFlight for iPhone and iPad, and done on Android; the other platforms follow. (requested by `@robocrax`) | in progress |
| SP-162 | 4 | Library | A Downloads row sits at the top of the Profile, like in video apps you know, and the Downloads page is reworked. (requested by the team) | planned |
| SP-115 | 4 | Playback | Sponsor and ad segments can be skipped automatically, like intros. (requested by `@skoch13`) | planned |
| SP-116 | 4 | Android TV | 32-bit Android TV devices are supported. (requested by `foxypuma_`) | planned |
| SP-152 | 4 | Playback | Skip intro and Next episode follow one rule on every platform: the button shows with a visible focus, with automatic skipping a countdown can be cancelled, without it the button fades out after a few seconds. Automatic intro skipping has its own setting next to the next-episode one. On iPhone the Next episode button also shows at the end chapter without opening the controls. (requested by the team) | planned |
| SP-171 | 4 | Playback | The skip button for intros and credits: with auto-skip on it fills and skips at the end, with auto-skip off it shows full and fades out after a few seconds, and stays reachable while the player controls are open. (1.2.0 Beta 3 on iPhone and iPad, on TestFlight) (requested by the team) | done |
| SP-041 | 4 | Playback | The Next Episode button in the player can be hidden in the settings. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-167 | 4 | Playback | When Next Episode does not start by itself, it shows above the picture and fades out after a while, the same way on every platform. (requested by the team) | done |
| SP-160 | 5 | Home | A Home setting merges "Next Up" into "Continue Watching": one row with both, sorted by when you last watched, so the next episode of a show sits where you left off. Switch it off and "Next Up" is its own row again. Planned for the update after 1.2.0. (requested by `2i60p`) | planned |
| SP-029 | 5 | Seerr | Seerr signs in with your Jellyfin account without asking again. (requested by `blissinterface`, `_ishowprime_`) | in progress |
| SP-076 | 5 | Seerr | Seerr signs in with your Plex account, so no separate Seerr login is needed. (requested by `blissinterface`) | in progress |
| SP-117 | 5 | Seerr | Seerr has a Discover page with popular titles and recommendations. (requested by `__veyro__`, `111izanagi`) | planned |
| SP-118 | 5 | Seerr | Requests show their download progress, as in Seerr. (requested by `rocoooking`) | planned |
| SP-119 | 5 | Seerr | You get a notification when a request is added or ready. (requested by `rocoooking`) | planned |
| SP-122 | 5 | Seerr | Each profile can use its own Seerr account, and a server administrator sets Seerr up once for everyone. (requested by `blissinterface`, `_ishowprime_`) | planned |
| SP-074 | 5 | Settings | A setting changed on one device is the same on all your other devices, with Jellyfin, Emby and Plex, in both directions. The Home row order now travels too. (requested by `rocoooking`) | in progress |
| SP-123 | 5 | Settings | Swiftly switches automatically between a local and an external address of the same server, for example at home and away through a VPN. (requested by `__veyro__`, `melvin`, `.c0rerv`) | planned |
| SP-082 | 5 | Settings | Jellyfin and Emby profiles can be protected with a four-digit PIN on this device, like a Plex profile PIN. (requested by the team) | planned |
| SP-124 | 5 | Library | Sorting can be ascending or descending, and the chosen sorting is remembered after a restart. In the 1.2.0 beta on TestFlight for iPhone and iPad, built for the Mac; the other platforms follow. (requested by `zachorybinks`) | in progress |
| SP-125 | 5 | Settings | Deleting from the server can be switched off, for example on devices used by children. (requested by `stormbreaker976`) | planned |
| SP-126 | 5 | Library | Collections from the Jellyfin Home Sections plugin show on Home. (requested by `gaetan20`) | planned |
| SP-127 | 5 | Library | Watching progress can be synced to AniList. (requested by `@whereareiam`) | planned |
| SP-014 | 5 | Home | Next Up shows one entry per series. (requested by the team) | in progress |
| SP-015 | 5 | Library | Libraries can be switched off in the Appearance settings, so they no longer show up in the app. (requested by the team) | in progress |
| SP-021 | 5 | Apple TV | Page transitions on Apple TV are smooth, for example from Home to a series page. (requested by `mwansing`) | in progress |
| SP-022 | 5 | Home | On a cold start the visible rows (Continue Watching, Next Up, newest series) are ready with their pictures before the first frame. (requested by the team) | planned |
| SP-025 | 5 | Languages | The audio and subtitle language you picked for a series is remembered across devices, with one rule shared by every platform. (requested by the team) | planned |
| SP-028 | 5 | Settings | The player options (settings, episode list, subtitles and audio) are simpler. (requested by the team) | planned |
| SP-035 | 5 | Desktop | The desktop player menu matches the Mac, with the same groups, Watch Together and Report a Problem. (requested by the team) | planned |
| SP-037 | 5 | Admin | Server administration for admins works on Mac, iPad, Apple TV and Android. (requested by the team) | planned |
| SP-038 | 5 | Distribution | The new app is available in every store on all platforms. (requested by the team) | planned |
| SP-053 | 5 | Linux | An AUR package for Arch Linux and CachyOS. The package files are ready and wait for the first upload. (requested by the team) | in progress |
| SP-071 | 5 | Mac | The director line on the Mac detail page matches the iPhone in size and spacing. (requested by the team) | planned |
| SP-154 | 5 | Settings | A free Winter look from 20 December to 15 January, with snowfall on Home (idea by `@andrey-lysikov`, pull request #97). Seasonal looks come and go by date. (requested by the team) | planned |
| SP-155 | 5 | Settings | A new list of looks with new names, colours and app icons, on every platform. (requested by the team) | planned |
| SP-158 | 5 | Distribution | The iPhone, iPad, Mac and Apple TV betas are on TestFlight, and the Android beta is under review on Google Play. The first 1.2.0 desktop beta for Windows and Linux is next. (requested by the team) | in progress |
| SP-159 | 5 | Distribution | Store pages and screenshots show Live TV and describe Swiftly as a player for Jellyfin, Plex and Emby. (requested by the team) | planned |
| SP-084 | 5 | Settings | Live TV can be switched off in the Profile; the tab then disappears. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-083 | 5 | Settings | The Home layout and the subtitle look can each be reset to their defaults, after a confirmation. (1.2.0 Beta, on TestFlight) (requested by the team) | done |
| SP-120 | 5 | Seerr | Seerr sign-in works without a password where the server allows it, and the button stays inactive until the fields are filled. (requested by `@djandrew2005`) | done |
| SP-121 | 5 | Android TV | Seerr is available on Android TV when you sign in through Plex. (requested by `@alvarop1`) | done |
| SP-072 | 5 | Home | Pinned library names on Home follow a rename on the server. (1.1.2) (requested by `@andrey-lysikov`) | done |
| SP-075 | 5 | Playback | Very long episode and version titles, for example in the version picker after pressing and holding Play, are shortened so the list stays readable, and the full title is still one tap away. (requested by the team) | done |
| SP-073 | 5 | Playback | Live TV: watch the TV channels of your server and browse the program guide. (requested by `@ionuttbara`, `blissinterface`) | done |
| SP-042 | 5 | Library | A switch shows missing episodes. (requested by the team) | done |
| SP-043 | 5 | Home | New in Series and New in Anime are separate rows on Home. (requested by `@WimWamWom`) | done |
| SP-070 | 5 | Library | Episodes in lists can show their own episode image instead of the series poster. (requested by `moeamen1`) | done |
| SP-153 | 5 | Mac | Double-clicking the titlebar strip of the Mac window zooms or minimises it, as the system setting says (issue #102). The menu bar of the Mac app is translated completely (issue #103). (requested by the team) | done |
| SP-156 | 5 | Settings | The support note is smaller, appears later and less often, and goes away with one tap (issue #78). (requested by the team) | done |
| SP-157 | 5 | Desktop | On Windows and Linux the size of the interface can be set (90, 100, 115 or 130 percent), and the mouse wheel over the picture changes the volume on Linux. (requested by the team) | done |
| SP-040 | 6 | Library | Mac, Windows and Linux let you choose and reorder the libraries in the sidebar by dragging. (requested by the team) | planned |
| SP-044 | 6 | Apple TV | Apple TV and Android TV can share the app log, for example through a QR code. (requested by the team) | planned |
| SP-045 | 6 | Android | After a crash the app offers to share the report. (requested by the team) | planned |
| SP-046 | 6 | Library | Theme music plays quietly on the series page on Apple TV and Android TV. (requested by the team) | planned |
| SP-048 | 6 | Settings | The quality can depend on the network, and the Home sections can be chosen and ordered. (requested by the team) | planned |
| SP-050 | 6 | Home | Continue Watching and Next Up can be shown as one row. (requested by `gaetan20`) | planned |
| SP-051 | 6 | Home | A media bar at the top of Home shows featured titles, possibly with Seerr. (requested by `kadn.`) | planned |
| SP-128 | 6 | Apple | The iPad can act as a touch remote while a video plays on an external display. (requested by `stormbreaker976`) | planned |
| SP-186 | 6 | Playback | Offer an optional setting to limit handover to devices on the same local network. (reported by `andrey-lysikov`, GitHub issue #105) | planned |
| SP-049 | 6 | Library | Collections can use landscape covers, and each episode shows its own description and rating. (requested by `mcasillas916`) | done |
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
| SP-023 | 7 | Library | Filter by year and language, hide empty series and delete from the server are available. (1.1.1) (requested by `@PutzJimmy`, `nicestdan`) | done |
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

## Not planned

- Apps for Samsung Tizen and LG webOS.
- Trakt.
- Music playback inside the player.
- Subscriptions, accounts with us and telemetry: never.
