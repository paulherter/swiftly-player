# Changelog

All notable changes to Swiftly Player. The newest version is at the top; a version
that is still in beta is marked as such. Dates are on the releases page.

## 1.2.0 (beta)

In beta on iPhone, iPad, Mac and Apple TV (TestFlight) and on Windows and Linux (releases
page). Not yet in the stores.

### New design

- One quiet glass style for buttons, chips, menus and sheets, with the same type sizes and spacing on every page.
- A soft blur at the top and bottom edge of each page, and a glow from the cover at the top.
- The new tab bar sits like the system one; on iPad the sidebar follows the same style.
- Movie and series pages open with a zoom out of the tapped cover and close back into it.
- Detail pages have round glass Back and Share buttons, and the page colour comes from the cover.
- Profile and Watchlist open as a large sheet from below. Pull down to close it.
- "Who's watching?" is a full screen with round pictures, grouped by server.
- Start: "Next episode" shows as wide episode tiles like Continue Watching, and both can be shown as one row.
- Search shows genre cards with covers and clear Seerr status badges on results.
- "Add server" shows the server types as brand tiles.
- Live TV has a calmer page: a "Now playing" list, and the programme guide sits behind a chip.
- Simpler settings, Home customization included; on the iPad a list and a page side by side.

### Player

- The player menus are rebuilt: Settings, Subtitles & Audio, and Episodes and Chapters, with one close button, a back arrow on deeper levels, and swipe down to close.
- The control bar is tidier: smaller buttons, a larger title, and the timeline right above the buttons.
- Skip forward is 10 seconds, like skip back.
- Picture format: Original, Zoom or Fill.
- AirPlay and hand-over have their own button.
- A stream that stalls or fails shows its own loading and error screen.
- iPhone: Swiping seeks from the current position, instead of tapping the bar.
- iPhone: Adjust timing moves the subtitles while the video plays.
- The Play button is a menu: tap to play, long press to pick a version.
- Choosing audio or an embedded subtitle by hand picks the right track when a title has external subtitle files.
- The Next Episode button can be hidden in the settings.

### Library and downloads

- Libraries sort ascending or descending. Direction, filter and Watchlist genre are still there after a restart.
- Without a connection, Start shows a "Downloaded" row first, and tapping a title plays the file from the device.
- Downloaded titles show their length.
- Long press a title to add it to or remove it from the Watchlist. Pull down on Movies and Shows to refresh.

### Profile and settings

- Profile: the "Images" row shows how much space saved pictures use, and one tap clears them.
- Settings: the "Connection" row shows how fast your server answers.
- Live TV can be switched off in the Profile; the Home layout and the subtitle look can each be reset to their defaults.
- Texts follow the app language, also for error messages. A missing text falls back to English.

### Fixed

- Taps no longer land on the page behind after a movie or series page closes, and Play reacts right after a sheet closes.
- Signing in with a second account no longer replaces the first.
- Back swipe works from anywhere on a page.

## 1.1.1

### Playback

- Autoplay now asks "Still watching?" and pauses after three episodes in a row with no input.
- Subtitles now sit above the time bar and the controls.
- Sleep timer: "End of episode" now stops autoplay, and the menu counts down the minutes left.
- The next episode follows season and episode number, also for downloads without a connection.
- Android and Android TV: The "Still watching?" question stays up until you press Play.
- Windows and Linux: Umlauts in Latin-1 subtitles read correctly, and a dead subtitle link no longer holds up the others.
- Windows and Linux: The window returns to its previous state after fullscreen.

### Home and library

- Pinned libraries and collections on Start now show posters instead of empty tiles.
- The letter strip is back on iPhone.
- "Watched by" shows profile pictures instead of initials.
- Jumping to a letter reaches the right title even far into a large library.
- Emby: The filters for year and language load again.
- The server administration page opens at once; slow details load afterwards.
- Windows and Linux: Pages open more smoothly, and the description opens again with "More".

### Accounts and servers

- When your server refuses a sign-in, the page says "Anmeldung abgelehnt" with "Neu anmelden". Address and user name are already filled in.
- A server without encryption now asks before Swiftly connects. A public address typed without http or https starts on https.
- Plex: Save puts the title on your Plex Watchlist, and the Watchlist keeps its sorting and filters.
- Android: A refused sign-in token now signs out only the account it belongs to.

### Downloads

- Downloads wait out a bad connection or a server that is down and carry on afterwards. A refused file or a full disk stops at once and says why.
- Download files that belong to no entry any more are listed and can be deleted.

### Settings and languages

- Settings that did nothing now work, and settings stay with their own profile when you switch.
- Russian: The remaining time "Ещё" reads correctly.

### Stability

- Android: Duplicate entries in playlists or cast lists no longer crash the app.
- Android: A paused player no longer keeps the device busy, and seek previews use less memory.

### Mac

- Mac: The menu bar commands open the right page.

Earlier versions are described on the What's New page of the website.
