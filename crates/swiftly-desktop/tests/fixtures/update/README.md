# Profiles of older versions, for the update test

| Folder | Left behind by |
| --- | --- |
| `rust-1.1.1` | the public 1.1.1 for Windows and Linux (already this app) |
| `gtk-1.0.9` | the Swift/GTK app before it, up to 1.0.9 |

Each holds one signed-in account (`test` on `https://jellyfin.example`, which does not exist), a supporter key, the look
"sunset", changed settings and one finished download that plays (filed under the user id by 1.0.9, under
address and user id by 1.1.1). Everything is made up; the key belongs to the public test
pair and counts only in a build with `--features test-support-key`. The files were written after the source of those
versions, not by the old apps themselves. `make.py` writes them again.

By hand: copy one folder to an empty place (never use it here, the app writes into it) and start the new app with
`SWIFTLY_CONFIG_DIR=<the copy>`. With it the app reads both folders of the old app from that one place and keeps the
secrets in a file. To install over a real 1.1.1, copy the content of `rust-1.1.1` to the profile of a test user instead:
`~/.config/swiftly` or `%APPDATA%\Swiftly`. For a server that answers, replace the address in every file.

Expected after the start: signed in as `test`, skip forward 15 s, title as logo, subtitles German, volume 70 %, the film
"Testfilm" under Downloads plays without a server; with the test key build also the look "sunset" and the thanks on the
support page. The same after a second start.
