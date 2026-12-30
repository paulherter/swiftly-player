# Swiftly Player on Linux

Download the package for your distribution from the
**[releases page](https://github.com/paulherter/swiftly-player/releases)**
(the newest version is at the top; betas are marked *Pre-release*) and install
it. Check the download with the `SHA256SUMS` file of the release.

| Distribution | File | Install |
|---|---|---|
| Debian, Ubuntu, Linux Mint, Pop!_OS, elementary, Zorin | `swiftly-jellyfin_<version>_amd64.deb` | `sudo apt install ./swiftly-jellyfin_<version>_amd64.deb` |
| Fedora, Nobara, and RHEL, Rocky, AlmaLinux from version 10 | `swiftly-jellyfin-<version>-1.x86_64.rpm` | `sudo dnf install ./swiftly-jellyfin-<version>-1.x86_64.rpm` (RHEL and its relatives need the EPEL and CRB repositories for libmpv) |
| Arch, CachyOS, Manjaro, openSUSE and everything else | `swiftly-player-<version>-linux-x64.tar.gz` | unpack it and run `./install.sh` (for your user, no root; `./install.sh --uninstall` removes it). It then shows up as "Swiftly Player" in the app menu and the search. `./swiftly-player` starts it without installing. |

The packages keep the name `swiftly-jellyfin` from the time the app was called
Swiftly for Jellyfin, so a new package replaces an older one in place.

To build it yourself with Cargo, see [Building](Building.md).
`Werkzeuge/package-desktop.sh` makes the same `.deb`, `.rpm` and `.tar.gz`.

**Updates:** Settings → Check for updates asks GitHub for a newer version, only
when you click it. If there is one, the next click opens the releases page.
Install the new file the same way.

**Requirements: libmpv (package `libmpv2` on Debian, Ubuntu and openSUSE,
`libmpv1` on Ubuntu 22.04, `mpv-libs` on Fedora, `mpv` on Arch), glibc 2.35 or
newer, and a graphics driver with Vulkan or OpenGL.** The `.deb` and `.rpm` pull
libmpv in; with the `.tar.gz` you install it yourself. Debian 12, Ubuntu 22.04
and everything newer have glibc 2.35 or newer. RHEL 9 and its relatives do not.

<details>
<summary>Package source for apt, dnf, pacman and zypper</summary>

**The package source still carries the old app, version 1.0.9.** The commands
below install that one. For the current version take the file from the releases
page as described above.

> **Renamed in September 2026.** The app used to be called Swiftly for
> Jellyfin. The packages keep the name `swiftly-jellyfin`, so the commands
> below are unchanged.
>
> **If you added the package source before the rename**, the address moved.
> Point it at the new one, it is one line:
>
> ```sh
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/apt/sources.list.d/swiftly.list   # apt
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/yum.repos.d/swiftly.repo          # dnf
> sudo sed -i 's|swiftly-for-jellyfin|swiftly-player|' /etc/pacman.conf                       # pacman
> ```
>
> The old address still answers, but it stays at version 1.0.0. Your package
> manager shows no error, you just get no updates.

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

There is no Flatpak. The packages use the libmpv of your system.
