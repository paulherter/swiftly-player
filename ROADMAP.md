# Swiftly Player roadmap

One table, one line per entry. The website and GitHub read this file.

**Want to build or fix something?** Take an entry with the status `planned`. Say on [Discord](https://discord.gg/MeGwfv3UwN) or in an issue that you’re on it, so nobody does it twice, then follow [CONTRIBUTING.md](CONTRIBUTING.md).

- Type: `feature`, `bug` or `change`. A bug is named by what goes wrong, everything else by what you can do.
- Status: `idea` (not planned yet, people can vote; ask us before you build it), `planned` (**nobody has started on it, you can take it**), `building` (someone is on it, or it’s built and we’re still checking it), `beta` (in a beta people can install), `released`.
- Version: the release that brings it, or the first beta we know has it. Empty for ideas, and for planned entries without a release.
- Devices: where it is or will be. Text: one short sentence, or empty. By: who asked for it or reported it.
- Open entries stand first. Within one status, the order is the order on the page. Ideas are sorted by votes.

## Sections

| Section | Label | Title | Text |
| --- | --- | --- | --- |
| released | Now | 1.2.0 is out | Live TV, a new design and Swiftly Connect, on every device. The stores can take a few days longer. |
| building | Next | In the works | We’re on these, or they’re built and we’re still checking them. |
| planned | Open | Not started yet | Nobody is working on these. Pick one and build it if you like. |
| idea | Later | Your ideas | Tap what you’d like to have. It helps us choose. |

## Entries

| ID | Type | Status | Version | Devices | Title | Text | By |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SP-295 | bug | building | 1.2.1 | Windows, Linux | The selected entry in the side bar has the wrong corners |  | the team |
| SP-294 | feature | building | 1.2.1 | all devices | Delete movies and series from Swiftly Engine as an administrator |  | the team |
| SP-293 | feature | building | 1.2.1 | all devices | Ask for a movie or series to be deleted | With Swiftly Engine. The administrator says yes or no. | the team |
| SP-296 | bug | building | 1.2.1 | iPhone | Low Power Mode breaks the see-through effects | Menus and layers turn fully transparent, and the snow stands still. | the team |
| SP-248 | change | building | 1.2.1 | Android, Windows, Linux | AVI films play smoothly | On Windows and Linux only some files stutter. | the team |
| SP-249 | feature | building | 1.2.1 | Mac | Use Live TV with the keyboard |  | the team |
| SP-253 | bug | building | 1.2.1 | Linux | The bar with Back and search is missing on a request |  | ponchofreedo |
| SP-262 | feature | building | 1.2.1 | iPhone, iPad | Clearer display for volume and brightness | When you swipe up or down in the player. | DKz |
| SP-263 | bug | building | 1.2.1 | all devices | Home counts episodes as seasons | When the episodes aren’t in season folders. | 2i60p |
| SP-264 | bug | building | 1.2.1 | all devices | Title logos sit wrong or have the wrong color | Until then you can switch to plain titles. | 2i60p |
| SP-273 | feature | building | 1.2.1 | iPhone, iPad | Swipe to delete a recent search |  | 2i60p |
| SP-276 | bug | building | 1.2.1 | Linux | The language filter in Series stays empty | It only shows three dots. | ponchofreedo |
| SP-277 | bug | building | 1.2.1 | Linux | The filters in Requests highlight the wrong one | An empty filter can show up, too. | ponchofreedo |
| SP-282 | change | building | 1.2.1 | all devices | Request cards show who asked and when | The same cards as in Swiftly Engine. A series shows up once. | the team |
| SP-284 | change | building | 1.2.1 | all devices | Faster with Swiftly Engine | Fewer calls to the server for search, long series and big libraries. | the team |
| SP-285 | bug | building | 1.2.1 | all devices | You can't sign in without a password if you type your name | Picking yourself from the list already works. | @Ky-0 |
| SP-287 | bug | building | 1.2.1 | all devices | Signing in with a code says Jellyfin when your server is Swiftly Engine |  | 2160p |
| SP-288 | bug | building | 1.2.1 | all devices | “Server unreachable” stays on screen after your server was found |  | @Ky-0 |
| SP-289 | bug | building | 1.2.1 | all devices | The quality menu shows a lower quality although the original keeps playing | Happens when conversion is switched off on the server. | Fix.IT |
| SP-290 | bug | building | 1.2.1 | Windows, Linux | A new right to transcode only counts after a restart | Until then the quality you pick has no effect. | the team |
| SP-291 | bug | building | 1.2.1 | Windows, Linux | A paused film starts playing when you change the quality | It should stay paused. | the team |
| SP-297 | bug | building | 1.2.1 | all devices | Swiftly Engine is treated as Jellyfin after signing in through Jellyfin | The app finds out later and changes only the name. It should switch over completely, with the right version number. | the team |
| SP-298 | bug | building | 1.2.1 | Linux, iPhone | Chapter marks on the progress bar are the same on every device | Some films show dozens of marks on the phone and none on Linux. | the team |
| SP-299 | bug | building | 1.2.1 | Windows, Linux | Pointing at the progress bar shows nothing | The preview picture and the chapter only appear after a click. | the team |
| SP-052 | feature | building | 1.2.1 | all devices | The app in more languages | There is a pull request for Dutch. French comes next. | @augustinpasq |
| SP-175 | bug | building |  | Android, Android TV | Voices are hard to hear with 5.1 sound on headphones | There’s a new mix in 1.2.0. Tell us how it sounds. | @malte9799, sosjaosh223823, blissinterface, ponchofreedo |
| SP-103 | bug | building |  | Android | The picture flickers when you change pages | There’s a change in 1.2.0. Tell us if it still flickers. | @GamarraDiazOscar |
| SP-254 | bug | building | 1.2.1 | all devices | The Collections library shows no row on Home | There is a pull request for it. | @JamesTweak |
| SP-096 | bug | building |  | Apple TV | The sound starts before the picture | When the TV changes its frame rate. We’re still on it. | @whereareiam |
| SP-063 | bug | building |  | Android, Android TV | Some audio tracks are missing from the menu | Built, but not confirmed yet. | @andrey-lysikov, @Oxulyss |
| SP-153 | feature | building |  | Mac | Double-click the title bar to zoom or minimize the window | It’s in 1.2.0. Tell us whether it works for you. | @vincelegithub |
| SP-097 | bug | building |  | all devices | No picture or sound after a pause with the screen off | Built, but not confirmed yet. | bybrooklyn |
| SP-005 | bug | building |  | Android, Android TV | Subtitles look too thin | A new outline is in 1.2.0. We’re waiting for feedback. | @kalzEOS |
| SP-099 | bug | building |  | Windows | Seerr sign-in and Requests don’t work | Built, but not confirmed yet. | rocoooking |
| SP-204 | bug | building |  | iPad, Mac | Downloads don’t open from the profile | Built, but not confirmed yet. | the team |
| SP-181 | bug | building |  | Windows, Linux | Seasonal looks show the wrong picture or color | Built, but not confirmed yet. | the team |
| SP-182 | change | building |  | Windows, Linux | Headers, blur and page changes match the Mac | Built, but not confirmed yet. | the team |
| SP-183 | change | building |  | Windows, Linux | The player matches the Mac | Built, but not confirmed yet. | the team |
| SP-192 | bug | building |  | Windows, Linux | Changing pages hangs for about two seconds | Built, but not confirmed yet. | the team |
| SP-193 | change | building |  | Windows, Linux | The window looks like on the Mac | Built, but not confirmed yet. | the team |
| SP-108 | bug | building |  | Android TV | The Seerr search crashes when a title comes up twice | Built, but not confirmed yet. | @dzsayow, justtdan |
| SP-064 | bug | building |  | Android TV | Subtitles run out of sync after you seek | Missing lines are fixed. The rest isn’t confirmed yet. | @Stavros75, rocoooking |
| SP-210 | change | building |  | Android, Android TV | The same Plex and Emby sign-in as on Apple devices | Built, but not confirmed yet. | the team |
| SP-221 | bug | building |  | Apple TV | The scroll bar covers the list in Edit channels | Built, but not confirmed yet. | 2i60p |
| SP-022 | change | building |  | all devices | Home appears with its pictures already there | Built, but not confirmed yet. | the team |
| SP-025 | feature | building |  | all devices | A series remembers your audio and subtitles everywhere | Built, but not confirmed yet. | the team |
| SP-121 | feature | building |  | Android TV | Seerr when you sign in with Plex | Built, but not confirmed yet. | @alvarop1 |
| SP-207 | bug | building |  | iPhone | The bar for another device doesn’t show for an Apple TV | It works for us. A log from your Apple TV would help. | 2i60p |
| SP-300 | feature | planned | 1.2.1 | all devices | Quality that follows your connection | On Automatic, the picture quality goes down and up with your internet, also between files of the same movie. | the team |
| SP-292 | bug | planned | 1.2.1 | Windows, Linux | Changing the quality takes longer than needed | The player loads the start of the film first, then your place. | the team |
| SP-283 | change | planned | 1.2.1 | all devices | One page for every movie and series | It looks the same whether it’s on your server or not. | the team |
| SP-281 | bug | planned | 1.2.1 | Mac | Back and Share turn white under the pointer | The back arrow also moves to the middle of its circle. | the team |
| SP-275 | feature | planned | 1.2.1 | iPad, Mac, Android, Windows, Linux | Your libraries in the sidebar | On tablets and computers: a Libraries entry that folds open. You turn it on if you want it. | the team |
| SP-268 | bug | planned |  | Mac | Jellyfin shows your Mac as an iPad |  | 2i60p |
| SP-267 | bug | planned |  | Linux | “Not connected” shows for a moment when the app starts | We couldn’t make it happen here yet. | ponchofreedo |
| SP-266 | bug | planned |  | Linux | The last title in a row is cut off in a narrow window |  | ponchofreedo |
| SP-265 | bug | planned | 1.2.1 | Windows, Linux | The search field shrinks when you click it | A double-click beside the text should select it, too. | ponchofreedo |
| SP-257 | bug | planned |  | Android | The log can’t be saved as a file |  | the team |
| SP-256 | bug | planned |  | iPhone | The menu closes when you pick a color |  | rocoooking |
| SP-255 | bug | planned |  | iPhone | Live TV channels show up as movies |  | 2i60p |
| SP-252 | bug | planned | 1.2.1 | Android | Downloads show no length and freeze when you skip | We don’t know the cause yet. | @malte9799 |
| SP-214 | feature | planned | 1.2.1 | all devices | Choose which buttons a title page shows | Shuffle is one of them. | @andrey-lysikov |
| SP-011 | bug | planned |  | Android TV | The app crashes when you open a very long series | Happens on TVs with little memory. | @yaead777-jpg, __veyro__ |
| SP-093 | change | planned |  | all devices | The same words on every device, in your language |  | the team, @augustinpasq, kadn., rocoooking |
| SP-109 | bug | planned |  | Android TV | A downloaded movie doesn’t play smoothly | The quality label was wrong too. | rocoooking |
| SP-030 | change | planned |  | iPhone | Tidier corners when you pick a season |  | the team |
| SP-150 | bug | planned |  | Mac | Scrolling and typing in the search don’t feel smooth | The Live TV guide is already better. | the team |
| SP-184 | change | planned |  | Windows, Linux | Seerr sign-in stays inside the profile |  | the team |
| SP-188 | bug | planned |  | all devices | Some words ignore the app language |  | the team |
| SP-213 | bug | planned |  | Linux | apt, dnf and pacman still install 1.0.9 |  | the team |
| SP-003 | change | planned |  | Mac | Picture in Picture in the Mac’s own window |  | _jasminemilktea |
| SP-076 | feature | planned |  | all devices | Seerr signs in with your Plex account |  | blissinterface |
| SP-074 | feature | planned |  | all devices | A setting you change is the same on all your devices | With Plex it doesn’t work on Android yet. | rocoooking |
| SP-178 | bug | planned |  | iPhone | Channels disappear from the results while you search |  | 2i60p |
| SP-212 | bug | planned |  | Apple TV | The watched mark comes late after a film ends |  | the team |
| SP-170 | change | planned |  | all devices | Home loads faster after you open the app |  | the team |
| SP-071 | change | planned |  | Mac | The director line looks like on the iPhone |  | the team |
| SP-123 | feature | idea |  | all devices | Find your server at home and on the go | One server, two addresses. Swiftly picks the one that works. | __veyro__, melvin, .c0rerv |
| SP-119 | feature | idea |  | all devices | Get a notification when a request is ready |  | rocoooking |
| SP-082 | feature | idea |  | all devices | Lock a profile with a PIN |  | the team |
| SP-216 | feature | idea |  | all devices | Pick between 1080p and 4K when a film is there twice |  | ponchofreedo |
| SP-235 | feature | idea |  | all devices | A place of their own for collections | Easy to find on every device, without filling the menu. | ponchofreedo, 2i60p, @JamesTweak |
| SP-127 | feature | idea |  | all devices | Sync what you’ve watched to AniList |  | @whereareiam |
| SP-053 | feature | idea |  | Linux | Install it from the AUR on Arch and CachyOS |  | the team, bybrooklyn |
| SP-046 | feature | idea |  | Apple TV, Android TV | Quiet theme music on series pages |  | the team |
| SP-227 | feature | idea |  | Android | Swipe across the picture to seek | Like on the iPhone. | tihu1407 |
| SP-228 | feature | idea |  | all devices | Stop a tap on the time bar from jumping | Then only dragging seeks. | tihu1407 |
| SP-230 | feature | idea |  | all devices | Choose the language of a download |  | gaetan20 |
| SP-231 | feature | idea |  | all devices | Remove subtitles you added | And search for subtitles on Apple TV. | rocoooking |
| SP-117 | feature | idea |  | iPhone, Android, Apple TV | A page to discover new titles with Seerr |  | __veyro__, zqqqx, 111izanagi |
| SP-118 | feature | idea |  | all devices | See how far a request has downloaded |  | rocoooking |
| SP-126 | feature | idea |  | all devices | Collections from the Home Sections plugin |  | gaetan20 |
| SP-037 | feature | idea |  | iPad, Mac, Apple TV, Android | More server settings for admins | The first pages are in. | the team |
| SP-215 | feature | idea |  | Apple TV | Similar titles also show what you can request | Like on the iPhone. | the team |
| SP-226 | feature | idea |  | Apple TV | Withdraw your own request |  | sosjaosh223823 |
| SP-229 | feature | idea |  | Apple TV | Sort libraries up or down |  | zachorybinks |
| SP-233 | feature | idea |  | all devices | Set up Seerr once for everyone on your server |  | _ishowprime_ |
| SP-040 | feature | idea |  | Mac, Windows, Linux | Sort the libraries in the sidebar by dragging |  | the team |
| SP-048 | feature | idea |  | all devices | A different quality for each network |  | the team |
| SP-051 | feature | idea |  | all devices | Featured titles at the top of Home |  | kadn. |
| SP-128 | feature | idea |  | iPad | Use the iPad as a remote for an external display |  | stormbreaker976 |
| SP-186 | feature | idea |  | all devices | Go on only on devices in the same network |  | @andrey-lysikov |
| SP-232 | feature | idea |  | Apple TV, Windows, Linux | Wide pictures for collections |  | mcasillas916 |
| SP-234 | feature | idea |  | all devices | Ask for the version every time you press Play |  | moncop_01, @eio-2 |
| SP-002 | feature | idea |  | all devices | Set how much of a video loads ahead |  | sbly_ssuwance |
| SP-258 | feature | idea |  | all devices | Show only forced subtitles |  | @Ky-0 |
| SP-259 | feature | idea |  | all devices | Several libraries together in one entry | Like anime, cartoons and shows. | @ionuttbara |
| SP-260 | feature | idea |  | iPad | Control the player with a keyboard | Skip with the arrow keys. | professor416 |
| SP-261 | feature | idea |  | all devices | Play your server’s intros before a film |  | @NoelBank |
| SP-269 | feature | idea |  | all devices | Extras like deleted scenes and behind the scenes |  | SilentKiller |
| SP-270 | feature | idea |  | iPad | A better layout in portrait |  | ponchofreedo |
| SP-271 | feature | idea |  | all devices | See the frame rate of a file, like PAL or NTSC |  | ponchofreedo |
| SP-272 | feature | idea |  | all devices | See who is in the scene while you watch |  | 2i60p |
| SP-274 | feature | idea |  | Linux, Windows | Make all text larger |  | ponchofreedo |
| SP-278 | feature | idea |  | Windows, Linux | Jump through long lists from A to Z |  | ponchofreedo |
| SP-279 | feature | idea |  | all devices | Choose how big the covers in your library are | Bigger covers with fewer in a row, or the other way round. | ponchofreedo |
| SP-280 | feature | idea |  | Android TV | Get the app from the Amazon Appstore | For Fire TV. | blissinterface |
| SP-073 | feature | released | 1.2.0 | all devices | Watch live TV from your server | With a program guide. Your server needs Live TV for it. | @ionuttbara, blissinterface |
| SP-242 | feature | released | 1.2.0 | all devices | See what plays on your other devices and go on with it here | Called Swiftly Connect. It works with Jellyfin and Swiftly Engine, and you can turn it off. | the team |
| SP-238 | change | released | 1.2.0 | all devices | One look on every device |  | the team |
| SP-244 | feature | released | 1.2.0 | Mac, Windows, Linux | Show in Discord what you’re watching | Off until you turn it on. Your server’s address is never shown. On the Mac it’s in the download outside the App Store. | the team |
| SP-085 | change | released | 1.2.0 | iPhone | A new design on every page | With new animations. | the team |
| SP-086 | change | released | 1.2.0 | iPad | The new design on the iPad | Laid out for the big screen, with a sidebar and settings beside the list. | the team |
| SP-087 | change | released | 1.2.0 | Mac | The new design on the Mac | With a sidebar, and settings in their own window. | the team |
| SP-088 | change | released | 1.2.0 | Apple TV | The new design on Apple TV | Home, title pages, the player and settings are new. | the team |
| SP-089 | change | released | 1.2.0 | Android | The new design on Android phones and tablets |  | the team |
| SP-168 | change | released | 1.2.0 | Android TV | The new design on Android TV | Like on Apple TV. | the team |
| SP-091 | change | released | 1.2.0 | Windows | The new design on Windows | We tested it in a virtual machine only, not on a real PC. Tell us if something looks wrong on yours. | the team |
| SP-092 | change | released | 1.2.0 | Linux | The new design on Linux | It shares its pages with Windows, which we tested in a virtual machine only. Tell us if something looks wrong on your distribution. | the team |
| SP-240 | change | released | 1.2.0 | Mac, Windows, Linux | Settings open as a window over the app |  | the team |
| SP-241 | change | released | 1.2.0 | all devices | A new support page | With new app icons for the looks. | the team |
| SP-245 | feature | released | 1.2.0 | Mac | Download the Mac app without the App Store |  | the team |
| SP-112 | feature | released | 1.2.0 | iPhone, iPad | Swipe across the picture to seek |  | tihu1407 |
| SP-154 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV, Android, Windows, Linux | A free Winter look with snow | Until January 15. You can switch the snow off. | the team |
| SP-141 | feature | released | 1.2.0 | Apple TV | A program guide for Live TV | Holding up or down moves through the channels faster. | the team |
| SP-078 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | New welcome and sign-in pages |  | the team |
| SP-139 | change | released | 1.2.0 | Apple TV | “Who’s watching?” and Search look like on your other devices |  | the team |
| SP-142 | change | released | 1.2.0 | Apple TV | Corners are as round as on your other devices |  | the team |
| SP-144 | change | released | 1.2.0 | Mac | The remote player opens from below and closes downward |  | the team |
| SP-161 | feature | released | 1.2.0 | iPhone, iPad | A layout of its own for the foldable iPhone Duo | Outside like the iPhone, inside like the iPad. | the team |
| SP-135 | change | released | 1.2.0 | Apple TV | Home and title pages look like on iPhone, iPad and Mac |  | the team |
| SP-136 | change | released | 1.2.0 | Apple TV | Title pages take their colors from the picture | Watchlist, Watched and More sit in one row with Play. | the team |
| SP-137 | change | released | 1.2.0 | Apple TV | The top bar shows icons |  | the team |
| SP-138 | change | released | 1.2.0 | Apple TV | Settings with the categories on the left | Like on the iPad. | the team |
| SP-140 | change | released | 1.2.0 | Apple TV | A new player | With pages for settings, audio, subtitles and episodes. | the team |
| SP-147 | change | released | 1.2.0 | iPhone, iPad, Mac | Title pages open out of their cover | And close back into it. | the team |
| SP-077 | change | released | 1.2.0 | iPhone, iPad, Mac | Simpler settings | On the iPad and Mac a list and its page sit side by side. | the team, rocoooking |
| SP-024 | change | released | 1.2.0 | iPhone, iPad, Mac | The Home settings are easier to find |  | the team |
| SP-036 | change | released | 1.2.0 | Apple TV | What you select grows, so it’s easier to see |  | zqqqx, @whereareiam |
| SP-095 | change | released | 1.2.0 | Apple TV | Right opens the settings list, Back returns to where you were |  | @whereareiam |
| SP-189 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV, Windows, Linux | Calmer snow | Only on Home, Movies, Series, Live TV and Requests. | the team |
| SP-190 | change | released | 1.2.0 | iPad, Mac, Windows, Linux | Deeper settings open beside the list | Back returns to the page you came from. | the team |
| SP-191 | change | released | 1.2.0 | iPad, Apple TV | The same glow behind every page |  | the team |
| SP-194 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV, Windows, Linux | Seasonal looks work the same on every device |  | the team |
| SP-195 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Player controls feel the same on every device | On the iPhone the player opens sideways right away. | the team |
| SP-197 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | The app says less about supporting it | The note only comes after two weeks of use. | the team |
| SP-110 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | See your subtitle style while you change it |  | the team |
| SP-223 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Subtitles in the caption style of your system | On Apple TV you pick it in the player. | 2i60p |
| SP-151 | feature | released | 1.2.0 | iPhone, iPad, Mac | A bar shows what plays on another device | Tap it to pause, seek or go on here. | the team |
| SP-068 | change | released | 1.2.0 | Mac, Apple TV | Home shows the same rows as on your other devices |  | the team |
| SP-162 | change | released | 1.2.0 | iPhone, iPad | Downloads sit at the top of your profile |  | the team |
| SP-114 | feature | released | 1.2.0 | iPhone, iPad, Mac, Android, Windows, Linux | Your downloads show on Home without a connection |  | @robocrax |
| SP-115 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Skip ads that your server has marked | When automatic skipping is on. | @skoch13 |
| SP-171 | change | released | 1.2.0 | iPhone, iPad | The skip button fades out after a few seconds | With automatic skipping on, it fills up and skips at the end. | the team |
| SP-041 | feature | released | 1.2.0 | iPhone, iPad, Mac | Hide the Next Episode button |  | the team |
| SP-167 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | The next episode shows above the picture | And fades out after a while. | the team |
| SP-111 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | See a preview picture while you seek | Your server needs preview pictures for it. | 2i60p |
| SP-029 | feature | released | 1.2.0 | iPhone, iPad, Mac | Seerr signs in with your Jellyfin account |  | blissinterface, _ishowprime_ |
| SP-021 | change | released | 1.2.0 | Apple TV | Opening a series from Home is one smooth movement | Tell us how it feels for you. | mwansing |
| SP-160 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Continue Watching and Next Up in one row | Off by default. You’ll find it in the Home settings. | 2i60p, gaetan20 |
| SP-124 | feature | released | 1.2.0 | iPhone, iPad, Mac | Sort libraries up or down |  | zachorybinks |
| SP-084 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Switch off Live TV | The tab then disappears. | the team |
| SP-083 | feature | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Reset the subtitle style |  | the team |
| SP-042 | feature | released | 1.2.0 | iPhone, iPad, Mac | Show episodes you’re missing |  | the team |
| SP-043 | feature | released | 1.2.0 | iPhone, iPad, Mac | “New in Series” and “New in Anime” as separate rows |  | @WimWamWom |
| SP-070 | feature | released | 1.2.0 | iPhone, iPad, Mac | Episodes with their own picture instead of the series poster |  | moeamen1 |
| SP-156 | change | released | 1.2.0 | iPhone, iPad, Mac | The support note is smaller and comes less often |  | the team |
| SP-157 | feature | released | 1.2.0 | Windows, Linux | Set the size of everything in the app | On Linux the mouse wheel also changes the volume. | the team |
| SP-015 | feature | released | 1.2.0 | iPhone, iPad, Mac | Hide whole libraries |  | the team, kadn. |
| SP-028 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Simpler player menus | Settings, Subtitles & Audio, Episodes and Chapters. | the team |
| SP-155 | change | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | New looks with new names and colors |  | the team |
| SP-049 | feature | released | 1.2.0 | iPhone, iPad, Mac | Wide pictures for collections | Each episode also shows its own description and rating. | mcasillas916 |
| SP-044 | feature | released | 1.2.0 | Apple TV | Share the app’s log with a QR code |  | the team |
| SP-094 | change | released | 1.2.0 | Android TV | It’s easier to see what is selected |  | @code-by-gunnar, @whereareiam |
| SP-143 | change | released | 1.2.0 | Mac | Tidier top bar and Watchlist |  | the team |
| SP-239 | change | released | 1.2.0 | Apple TV | The top bar is one bar of glass |  | the team |
| SP-224 | feature | released | 1.2.0 | Android TV | Choose which channels you see |  | the team |
| SP-201 | change | released | 1.2.0 | Android TV | The remote works like on Apple TV | The time bar also marks intro and outro. | the team |
| SP-038 | feature | released | 1.2.0 | all devices | 1.2.0 in every store and as a download | Apple and Google review it first, so the stores can take a few days longer. | the team |
| SP-159 | change | released | 1.2.0 | all devices | New pictures and texts in the stores |  | the team |
| SP-045 | feature | released | 1.2.0 | Android | Send us a report after a crash | The app asks you first. | the team |
| SP-251 | change | released | 1.2.0 | all devices | Your look and your connected devices stand in one card | In the profile, for supporters. | the team |
| SP-247 | change | released | 1.2.0 | iPad | Episodes stand one below the other when you hold the iPad upright | With the whole title and the description. | the team |
| SP-164 | bug | released | 1.2.0 | Mac | The title bar covers the picture in full screen | Esc now closes sheets and pages too. | the team |
| SP-026 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV, Windows, Linux | Times, durations and ratings ignore the app language |  | kadn., rocoooking |
| SP-200 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Numbers and words don’t fit together in some languages | Like “1 episodes”. The Mac menu bar is translated too. | the team |
| SP-173 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Watch Together stops after a few seconds on Jellyfin 12.4 | Tell us whether it’s gone for you. | privateloris |
| SP-174 | bug | released | 1.2.0 | Apple TV | Left and right don’t seek on the first Siri Remote | If you have this remote, tell us whether it works again. | andrey-lysikov |
| SP-176 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | The Live TV guide stays empty further down the list |  | 2i60p |
| SP-177 | bug | released | 1.2.0 | Apple TV | Title logos are missing on Home | Tell us whether they show for you now. | 2i60p |
| SP-179 | bug | released | 1.2.0 | Apple TV | The time bar moves when you pause and play | Tell us whether it’s gone for you. | 2i60p |
| SP-180 | bug | released | 1.2.0 | Apple TV | The preview picture jumps while you seek |  | 2i60p |
| SP-185 | bug | released | 1.2.0 | Apple TV | The fast-scroll sign covers the letters at the side | Tell us whether it’s gone for you. | andrey-lysikov |
| SP-105 | bug | released | 1.2.0 | iPhone, iPad | Downloaded titles show no length and can’t be seeked |  | @malte9799 |
| SP-100 | bug | released | 1.2.0 | Windows | The Header value field can’t be clicked when adding a server |  | @taagada |
| SP-208 | bug | released | 1.2.0 | Windows, Linux | Titles don’t open when the app is in Russian |  | the team |
| SP-211 | bug | released | 1.2.0 | Windows, Linux | Signing in with Plex doesn’t work |  | the team |
| SP-222 | bug | released | 1.2.0 | Windows, Linux | A double-click doesn’t select the word in a text field |  | ponchofreedo |
| SP-217 | bug | released | 1.2.0 | Mac | The mouse pointer stays over the picture |  | 2i60p |
| SP-218 | bug | released | 1.2.0 | iPhone, iPad, Apple TV | Genre rows are missing on Home when many rows are on |  | 2i60p |
| SP-220 | bug | released | 1.2.0 | Mac | The display goes to sleep while a video plays | Tell us whether it’s gone for you. | __veyro__ |
| SP-205 | bug | released | 1.2.0 | Apple TV | Fast presses left and right get lost | Now every press seeks, and they add up. | the team |
| SP-236 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Custom headers from the sign-in are gone after a restart | If yours are missing, add them once more under Server and sync, Advanced. | the team |
| SP-237 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Signing in to one account again takes away its Seerr access |  | the team |
| SP-187 | bug | released | 1.2.0 | Mac | It snows over the profile | Seasonal looks can glow in their own color too. | the team |
| SP-198 | bug | released | 1.2.0 | iPad | The description runs into the remaining time in the episode list |  | the team |
| SP-006 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Subtitles flicker when one follows another |  | the team |
| SP-106 | bug | released | 1.2.0 | iPad, Mac | Subtitles ignore the style you picked |  | 2i60p |
| SP-012 | bug | released | 1.2.0 | iPhone, iPad, Mac | AirPlay and other devices take up to a minute to show |  | the team |
| SP-104 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Picking an audio or subtitle track plays the wrong one | Happened with subtitle files next to the video. | @udondan |
| SP-101 | bug | released | 1.2.0 | Apple TV | Posters are missing under Similar and in collections |  | @andrey-lysikov |
| SP-098 | bug | released | 1.2.0 | Windows | The screen turns off while a video plays |  | @MukaanDE |
| SP-031 | bug | released | 1.2.0 | Windows | The taskbar and a thin border show in full screen | A thin line can still show at the top. That comes in 1.2.1. | @sml345 |
| SP-065 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV, Windows, Linux | A movie collection opens empty |  | @sml345, speedy7437 |
| SP-067 | bug | released | 1.2.0 | Mac | Wrong titles show when your server lists one twice |  | the team |
| SP-069 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Some titles have no poster |  | the team |
| SP-107 | bug | released | 1.2.0 | Mac | Title and picture are missing in Control Center |  | @augustinpasq |
| SP-033 | bug | released | 1.2.0 | Linux | Search and Requests stutter while you scroll |  | the team |
| SP-066 | bug | released | 1.2.0 | iPhone | A rare crash when you open many pages in a row |  | the team |
| SP-166 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Live TV lists stand still when a program ends |  | the team |
| SP-172 | bug | released | 1.2.0 | Windows, Linux | Covers, subtitle files and Seerr don’t load on Jellyfin 12.4 |  | the team |
| SP-202 | bug | released | 1.2.0 | iPhone, iPad, Mac | An empty gap stays on Home after you close the last note |  | the team |
| SP-149 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Series show the wrong number of unwatched episodes |  | the team |
| SP-196 | bug | released | 1.2.0 | Apple TV | The screen flashes black when a title page opens |  | the team |
| SP-120 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Seerr asks for a password where none is needed |  | @djandrew2005 |
| SP-072 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | A pinned library keeps its old name on Home |  | @andrey-lysikov |
| SP-075 | bug | released | 1.2.0 | iPhone, iPad, Mac, Apple TV | Very long titles make lists hard to read | The full title is one tap away. | the team |
| SP-243 | bug | released | 1.2.0 | iPhone | Pausing in Picture in Picture starts again by itself |  | the team |
| SP-163 | bug | released | 1.2.0 | Android | Subtitles show late after you seek | Adjust timing moves in steps of 0.1 seconds. | the team |
| SP-148 | bug | released | 1.2.0 | iPhone | The first 1.2.0 beta crashes when it opens | Two people had this. | the team |
| SP-199 | bug | released | 1.2.0 | iPhone, Apple TV, Android, Windows, Linux | You’re signed out after an update |  | the team |
| SP-209 | bug | released | 1.2.0 | Android | A connection message shows after a long pause |  | the team |
| SP-165 | bug | released | 1.2.0 | Android | Series pages open incomplete after a restart |  | the team |
| SP-203 | bug | released | 1.2.0 | Android | The Requests switch forgets what you picked |  | the team |
| SP-080 | bug | released | 1.2.0 | Android | Password managers can’t fill in the sign-in |  | the team |
| SP-079 | bug | released | 1.2.0 | iPhone, iPad, Mac | A save-password question blocks the sign-in |  | the team |
| SP-081 | bug | released | 1.2.0 | iPhone, iPad, Mac | A Plex PIN gets offered as a password to save |  | the team |
| SP-246 | bug | released | 1.2.0 | iPhone, iPad, Apple TV | AVI films with H.264 stutter |  | from Discord |
| SP-250 | bug | released | 1.2.0 | Mac | With a mouse, scroll bars lie over the titles | Shift and the wheel, or the arrows, move a row. Tell us whether it’s gone for you. | from Discord |
| SP-009 | bug | released | 1.1.1 | Apple TV | Sound from another app starts again after an episode ends | Tell us whether it’s gone for you. | mwansing |
| SP-027 | bug | released | 1.1.1 | iPhone, iPad, Mac, Apple TV | “End time in the player” isn’t the same on all your devices | Tell us whether it’s gone for you. | kadn. |
| SP-004 | feature | released | 1.1.1 | all devices | Press and hold for double speed |  | the team, _ishowprime_ |
| SP-054 | feature | released | 1.1.1 | iPhone, iPad, Android, Windows, Linux | Search for subtitles in the player | Not for Plex. | rocoooking |
| SP-001 | change | released | 1.1.1 | all devices | Subtitles move up while the controls are showing |  | the team |
| SP-134 | bug | released | 1.1.1.1 | Android | The app crashes right after launch on some phones |  | @code-by-gunnar |
| SP-057 | change | released | 1.1.1 | all devices | Sign in again when your server refuses you | Address and name are already filled in. | the team |
| SP-058 | change | released | 1.1.1 | all devices | Downloads wait when the connection is bad | And carry on afterwards. | the team |
| SP-061 | feature | released | 1.1.1 | all devices | “Still watching?” after three episodes |  | the team |
| SP-016 | feature | released | 1.1.1 | all devices | Next Up with series you watch again | Off by default. | @andrey-lysikov |
| SP-017 | bug | released | 1.1.1 | all devices | Pinned libraries show empty tiles instead of posters |  | @andrey-lysikov |
| SP-018 | change | released | 1.1.1 | all devices | “Watched by” shows profile pictures |  | @andrey-lysikov |
| SP-019 | bug | released | 1.1.1 | iPhone | The letters at the side of a library are gone |  | @andrey-lysikov |
| SP-020 | change | released | 1.1.1 | all devices | Server administration opens at once |  | @andrey-lysikov |
| SP-023 | feature | released | 1.1.1 | iPhone, iPad, Mac, Apple TV | Filter by year and language | On iPhone, iPad and Mac you can also delete from the server. | @PutzJimmy, nicestdan |
| SP-125 | feature | released | 1.1.1 | iPhone, iPad, Mac | Lock deleting from the server | For devices your kids use. | stormbreaker976 |
| SP-056 | feature | released | 1.1.1 | all devices | Save Plex titles to your Plex Watchlist |  | the team |
| SP-062 | bug | released | 1.1.1 | all devices | The remaining time reads wrong in Russian |  | @andrey-lysikov |
| SP-032 | bug | released | 1.1.1 | Windows, Linux | The full description doesn’t open |  | the team |
| SP-059 | change | released | 1.1.1 | Windows, Linux | Pages open smoothly | The window also comes back the way it was after full screen. | the team |
| SP-060 | bug | released | 1.1.1 | Mac | The menu bar opens the wrong page |  | the team |
| SP-113 | feature | released | 1.1.1 | all devices | Pick the original language for playback |  | gaetan20 |
| SP-122 | feature | released | 1.1.1 | all devices | A Seerr account for each profile |  | blissinterface |
| SP-014 | bug | released | 1.1.1 | all devices | Next Up repeats what’s in Continue Watching |  | the team |
| SP-225 | feature | released | 1.1.1 | iPhone, iPad, Mac, Android | Withdraw your own request | While it’s still waiting. | sosjaosh223823 |
| SP-131 | feature | released | 1.1.1 | Apple TV | A Jellyfin account for each Apple TV user | You pick the profile at the start. | @PutzJimmy, willimac |
| SP-132 | feature | released | 1.1.1 | all devices | Download in a lower quality |  | rocoooking |
| SP-116 | feature | released | 1.1.1.1 | Android TV | Runs on 32-bit TVs |  | foxypuma_ |
| SP-007 | bug | released | 1.1.0 | all devices | A crash when you leave a downloaded film | While other downloads were running. | the team |
| SP-010 | bug | released | 1.1.0 | Android | Next Episode marks the episode as watched |  | @kishyxd, @GamarraDiazOscar, zqqqx |
| SP-034 | feature | released | 1.1.0 | Linux | Scroll by touch |  | @imhemish |
| SP-039 | feature | released | 1.1.0 | all devices | Your own font, size and colors for subtitles |  | @skoch13, rocoooking |
| SP-130 | feature | released | 1.1.0 | iPhone, iPad, Mac | AirPlay from the player |  | jeanluce |
| SP-133 | bug | released | 1.1.0 | Apple TV | A black screen instead of the film | Dolby Vision and TrueHD play too. | @Thamer03x, @beveradb |
| SP-013 | feature | released | 1.1.0 | all devices | Chapters and more subtitle languages |  | stormbreaker976 |
| SP-055 | feature | released | 1.0.5 | all devices | Adjust the timing of subtitles |  | the team |
| SP-129 | feature | released | 1.0.5 | all devices | Watch together with friends | Start it from the More menu of a title. | nicestdan |
| SP-047 | feature | released | 1.0.4 | all devices | Custom headers for your server | For Cloudflare Access or Authelia, for example. | @dxmoc |
| SP-008 | bug | released | 1.2.0 | Apple TV | The next episode starts by itself and wakes the TV |  | @JamesTweak |

## Not planned

- Apps for Samsung Tizen and LG webOS.
- Trakt.
- Music playback inside the player.
- Accounts with us and tracking: never.
