# Swiftly Player on Windows

**[Download the installer](https://github.com/paulherter/swiftly-player/releases)**
(`Swiftly-Player-<version>-win-x64-Setup.exe`), Windows 10 and 11, 64-bit. The
newest version is at the top of the page; betas are marked *Pre-release*. It installs over an
older version and removes the 1.0 app if it is still there.

**Updates:** Settings → Check for updates asks GitHub for a newer version, only
when you click it. If there is one, the next click opens the releases page. Close
Swiftly Player, then run the new installer. It does not update by itself.

Prefer no installation? `Swiftly-Player-<version>-win-x64-portable.zip` holds the
same program: unzip it anywhere and run it.

The installer needs no admin rights. It puts Swiftly Player in
`%LOCALAPPDATA%\Programs\Swiftly Player`, or in a folder you pick, and adds a
Start menu entry. The uninstaller keeps your sign-ins, settings and downloads
unless you tick the box to remove them.

**Windows will warn you the first time.** SmartScreen shows a blue box saying
the publisher is unknown: click **More info**, then **Run anyway**. The
installer carries no paid code-signing certificate, which is all that warning
says. Check the download with the `SHA256SUMS` file of the release.

It is the same program as on Linux, built from the same Rust code. libmpv ships
inside the installer and the zip as `libmpv-2.dll`. You can replace that file with
your own build. Where ours comes from is in [Players](Players.md).

To build it yourself, see [Building](Building.md).
