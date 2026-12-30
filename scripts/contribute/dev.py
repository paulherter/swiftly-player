#!/usr/bin/env python3
"""One command for everything. `./dev` (Windows: `.\\dev`) shows the list; the file dev.json beside this one says what is in it.

It calls the scripts and cargo commands of the project and shows each one before it runs, so nothing is hidden.
It never installs anything: `doctor` names the command, you run it. Needs Python 3.9 or newer and nothing else.
"""
import difflib
import json
import os
import re
import shlex
import shutil
import socket
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
WINDOWS, MAC = os.name == "nt", sys.platform == "darwin"
DEV = ".\\dev" if WINDOWS else "./dev"
RUSTUP = "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y"
NVM = ("curl -fsSL https://raw.githubusercontent.com/nvm-sh/nvm/v0.42.0/install.sh | bash; "
       "export NVM_DIR=\"$HOME/.nvm\"; . \"$NVM_DIR/nvm.sh\"; nvm install 24")
VS_TOOLS = ('winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--wait --passive '
            '--add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"')


class Stop(Exception):
    """Ends the command; the text says what to do."""


def say(text=""):
    print(text, flush=True)


# ---- this computer ------------------------------------------------------------------------------------------------

def system():
    """(family, name to show). Families: fedora, ubuntu, arch, mac, windows, linux (any other)."""
    if WINDOWS:
        return "windows", "Windows"
    if MAC:
        return "mac", "Mac"
    info = {}
    try:
        with open("/etc/os-release", encoding="utf-8") as f:
            for line in f:
                key, _, value = line.strip().partition("=")
                info[key] = value.strip("\"'")
    except OSError:
        pass
    like = [info.get("ID", "")] + info.get("ID_LIKE", "").split()
    name = info.get("PRETTY_NAME", "Linux")
    for family, ids in (("fedora", ("fedora", "rhel")), ("ubuntu", ("ubuntu", "debian")), ("arch", ("arch",))):
        if any(i in like for i in ids):
            return family, name
    return "linux", name


FAMILY, SYSTEM = system()


def find_tools():
    """Programs a fresh installer put where this terminal does not look yet."""
    home, places = os.path.expanduser("~"), []
    places.append(os.path.join(home, ".cargo", "bin"))
    if MAC:
        places += ["/opt/homebrew/bin", "/usr/local/bin", "/opt/homebrew/opt/rustup/bin", "/usr/local/opt/rustup/bin"]
    # Node.js from nvm, when this terminal is older than it. The highest version wins.
    nvm = os.path.join(home, ".nvm", "versions", "node")
    if not WINDOWS and os.path.isdir(nvm):
        places += [os.path.join(nvm, max(os.listdir(nvm), key=numbers, default=""), "bin")]
    if WINDOWS:
        files = os.environ.get("ProgramFiles", r"C:\Program Files")
        places += [os.path.join(files, "Git", "cmd"), os.path.join(files, "CMake", "bin"), os.path.join(files, "NASM"),
                   os.path.join(os.environ.get("LOCALAPPDATA", home), "bin", "NASM")]
    have = os.environ.get("PATH", "").split(os.pathsep)
    # Rust goes first: the one of a Linux distribution is often too old and may stay installed.
    first = [p for p in places[:1] if os.path.isdir(p)]
    rest = [p for p in places[1:] if os.path.isdir(p) and p not in have]
    os.environ["PATH"] = os.pathsep.join(first + [p for p in have if p not in first] + rest)


def answer(*command):
    """What a program prints, or None when it is missing or fails."""
    try:
        run = subprocess.run(command, cwd=ROOT, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=60)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return run.stdout.strip() if run.returncode == 0 else None


def numbers(text):
    return tuple(int(n) for n in re.findall(r"\d+", text or "")[:3])


# ---- what can be missing ------------------------------------------------------------------------------------------
# Each check returns None when all is well, or a few words on what is wrong.

def has(*names):
    def look():
        gone = [n for n in names if not shutil.which(n)]
        return "not found" if gone else None
    return look


def compiler():
    if MAC:
        return None if answer("xcode-select", "-p") else "not found"
    if WINDOWS:
        where = os.path.join(os.environ.get("ProgramFiles(x86)", r"C:\Program Files (x86)"),
                             "Microsoft Visual Studio", "Installer", "vswhere.exe")
        found = answer(where, "-products", "*", "-latest", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                       "-property", "installationPath")
        return None if found or shutil.which("link.exe") else "not found"
    return has("cc", "c++")()


def rust():
    if not shutil.which("cargo"):
        return "not found"
    if shutil.which("rustup"):
        return None  # it fetches the version of rust-toolchain.toml by itself
    with open(os.path.join(ROOT, "rust-toolchain.toml"), encoding="utf-8") as f:
        wanted = re.search(r'channel *= *"([\d.]+)"', f.read())
    mine = answer("cargo", "--version")
    if wanted and numbers(mine) < numbers(wanted[1]):
        return "%s is too old, %s is needed" % (mine or "cargo", wanted[1])
    return None


def fontconfig():
    if shutil.which("pkg-config") is None:
        return "pkg-config not found"
    return None if answer("pkg-config", "--exists", "fontconfig") is not None else "not found"


def mpv():
    import ctypes
    own = os.environ.get("SWIFTLY_LIBMPV")
    if WINDOWS:
        near = [os.path.join(ROOT, "target", "debug", "libmpv-2.dll")] + ([own] if own else [])
        return None if any(os.path.isfile(p) for p in near) else "not found"
    names = ["/opt/homebrew/lib/libmpv.dylib", "/usr/local/lib/libmpv.dylib"] if MAC else ["libmpv.so.2", "libmpv.so", "libmpv.so.1"]
    for name in ([own] if own else []) + names:
        try:
            ctypes.CDLL(name)
            return None
        except OSError:
            pass
    return "not found"


def node():
    """The versions Vite and the tests accept are in dev.json: a fixed line needs its last number, the newest any."""
    found = answer("node", "--version")
    if not found or not shutil.which("npm"):
        return "not found"
    mine, lines = numbers(found), CONFIG["node"]
    fits = any(mine[0] == line[0] and list(mine) >= line for line in lines[:-1]) or list(mine) >= lines[-1]
    return None if fits else "%s does not fit, version %d does" % (found, lines[-2][0])


def space():
    if os.path.isdir(os.path.join(ROOT, "target", "debug")):
        return None
    free, need = shutil.disk_usage(ROOT).free / 1e9, CONFIG.get("space_gb", 10)
    return None if free >= need else "%.0f GB free, the build needs about %d" % (free, need)


def screen():
    if WINDOWS or MAC or os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY"):
        return None
    return "this terminal has none"


def android_home():
    for place in (os.environ.get("ANDROID_HOME"), "~/Library/Android/sdk" if MAC else "~/Android/Sdk"):
        if place and os.path.isdir(os.path.join(os.path.expanduser(place), "platform-tools")):
            return os.path.expanduser(place)
    return None


def java_home():
    mac_java = answer("/usr/libexec/java_home", "-v", "21") if MAC else None
    studio = [mac_java] if mac_java else []
    studio += ["/Applications/Android Studio.app/Contents/jbr/Contents/Home"] if MAC else \
             ["~/android-studio/jbr", "/opt/android-studio/jbr", "/snap/android-studio/current/jbr"]
    for place in [os.environ.get("JAVA_HOME")] + studio:
        if place and os.path.isfile(os.path.join(os.path.expanduser(place), "bin", "java")):
            return os.path.expanduser(place)
    return None


def ndk():
    folder = os.path.join(android_home() or "", "ndk")
    found = [n for n in os.listdir(folder) if n.startswith("27.")] if os.path.isdir(folder) else []
    return None if found else "version 27 not found"


APPLE_TARGETS = ["aarch64-apple-ios-sim", "aarch64-apple-tvos-sim", "aarch64-apple-ios-macabi"]
ANDROID_TARGETS = ["aarch64-linux-android", "armv7-linux-androideabi", "x86_64-linux-android"]


def targets(wanted):
    def look():
        have = (answer("rustup", "target", "list", "--installed") or "").split()
        return None if all(t in have for t in wanted) else "not installed"
    return look


def a_mac():
    if not MAC:
        return "Apple's tools only run on a Mac"
    return None if answer("sysctl", "-n", "hw.optional.arm64") == "1" else "this one has an Intel processor, the core is built for Apple's own only"


def xcode():
    found = answer("xcodebuild", "-version")
    if not found:
        return "not found, or never opened"
    return None if numbers(found)[0] >= 26 else "%s is too old, 26 is needed" % found.splitlines()[0]


def pack(fedora=None, ubuntu=None, arch=None, mac=None, windows=None, linux=None):
    """The way to get a part: package names for Linux and Homebrew, whole commands for the others."""
    return {"fedora": fedora, "ubuntu": ubuntu, "arch": arch, "mac": mac, "windows": windows, "linux": linux}


STUDIO = "Android Studio, https://developer.android.com/studio"
# name: (what it is, check, how to get it, True when the app also starts without it)
PARTS = {
    "git": ("git", has("git"), pack("git", "git", "git", "$ xcode-select --install", "$ winget install --id Git.Git -e"), False),
    "compiler": ("C and C++ compiler", compiler,
                 pack("gcc gcc-c++", "build-essential", "base-devel", "$ xcode-select --install", "$ " + VS_TOOLS), False),
    "cmake": ("CMake", has("cmake"), pack("cmake", "cmake", "cmake", "cmake", "$ winget install --id Kitware.CMake -e"), False),
    "nasm": ("NASM", has("nasm"), pack(windows="$ winget install --id NASM.NASM -e"), False),
    "fontconfig": ("fontconfig, to find fonts", fontconfig,
                   pack("pkgconf-pkg-config fontconfig-devel", "pkg-config libfontconfig1-dev", "pkgconf fontconfig"), False),
    "alsa": ("ALSA, for sound", lambda: None if answer("pkg-config", "--exists", "alsa") is not None else "not found",
             pack("alsa-lib-devel", "libasound2-dev", "alsa-lib"), False),
    "curl": ("curl", has("curl"), pack("curl", "curl", "curl"), False),
    "rust": ("Rust", rust, pack("$ " + RUSTUP, "$ " + RUSTUP, "$ " + RUSTUP, "$ " + RUSTUP,
                                "$ winget install --id Rustlang.Rustup -e", "$ " + RUSTUP), False),
    "mpv": ("libmpv, to play films", mpv,
            pack("mpv-libs", "libmpv2", "mpv", "mpv", "only for films, after the first build: copy libmpv-2.dll from the newest portable zip on the releases page to target\\debug"), True),
    "node": ("Node.js", node, pack("nodejs npm", "$ " + NVM, "nodejs npm", "node", "$ winget install --id OpenJS.NodeJS.LTS -e", "$ " + NVM), False),
    "ffmpeg": ("ffmpeg", has("ffmpeg", "ffprobe"),
               pack("ffmpeg-free", "ffmpeg", "ffmpeg", "ffmpeg", "$ winget install --id Gyan.FFmpeg -e"), False),
    "space": ("free space", space, "make room, or put the folder on another disk", False),
    "screen": ("a desktop", screen, "open a terminal on the desktop of this computer, not over SSH", False),
    "sdk": ("Android SDK", lambda: None if android_home() else "not found", STUDIO + " (open it once, it fetches the SDK)", False),
    "java": ("Java", lambda: None if java_home() else "not found", STUDIO + " (it is part of it)", False),
    "ndk": ("Android NDK", ndk, 'Android Studio, SDK Manager, SDK Tools, "Show Package Details", NDK (Side by side), 27', False),
    "android-targets": ("Rust for Android", targets(ANDROID_TARGETS), "$ rustup target add " + " ".join(ANDROID_TARGETS), False),
    "cargo-ndk": ("cargo-ndk", has("cargo-ndk"), "$ cargo install cargo-ndk --locked", False),
    "apple-targets": ("Rust for Apple", targets(APPLE_TARGETS), "$ rustup target add " + " ".join(APPLE_TARGETS), False),
    "a-mac": ("a Mac with an Apple chip", a_mac, "change the other parts here and say so in the pull request", False),
    "xcode": ("Xcode", xcode, "install Xcode from the App Store and open it once", False),
    "xcodegen": ("XcodeGen", has("xcodegen"), pack(mac="xcodegen"), False),
    "brew": ("Homebrew", has("brew"), "see https://brew.sh", False),
}
ONLY = {"nasm": ("windows",), "alsa": ("fedora", "ubuntu", "arch", "linux"), "fontconfig": ("fedora", "ubuntu", "arch", "linux"), "curl": ("fedora", "ubuntu", "arch", "linux"), "brew": ("mac",)}
INSTALL = {"fedora": "sudo dnf install -y ", "ubuntu": "sudo apt install -y ", "arch": "sudo pacman -S --needed ", "mac": "brew install "}


def missing(names):
    """[(name, what is wrong)] of the parts this computer needs and does not have."""
    out = []
    for name in names:
        if FAMILY in ONLY.get(name, (FAMILY,)):
            wrong = PARTS[name][1]()
            if wrong:
                out.append((name, wrong))
    return out


def way(name):
    """(kind, text): a package, a command to copy, or words."""
    how = PARTS[name][2]
    if isinstance(how, dict):
        how = how[FAMILY]
        if how is None:
            return "words", "install it with the tool of your system"
        if name == "node" and shutil.which("node") and not WINDOWS:
            how = "$ " + NVM  # the one of the system does not fit
        if name == "mpv" and re.search(r"Ubuntu 22|Mint 21", SYSTEM):
            how = "libmpv1"
        if FAMILY in INSTALL and not how.startswith("$ "):
            return "package", how
    return ("command", how[2:]) if how.startswith("$ ") else ("words", how)


def report(gone):
    """Each missing part with its command, then all of them to copy at once."""
    width = max(len(PARTS[n][0]) for n, _ in gone)
    packages, commands, words = [], [], []
    for name, wrong in gone:
        kind, text = way(name)
        full = INSTALL[FAMILY] + text if kind == "package" else text
        say("  missing  %s  %s%s" % (PARTS[name][0].ljust(width), wrong, " (the app starts without it)" if PARTS[name][3] else ""))
        say("           %s  %s" % (" " * width, full))
        if kind == "package":
            packages += [p for p in text.split() if p not in packages]
        elif kind == "command" and text not in commands:
            commands.append(text)
        elif kind == "words":
            words.append("%s: %s" % (PARTS[name][0], text))
    lines = ([INSTALL[FAMILY] + " ".join(packages)] if packages else []) + commands
    if FAMILY == "ubuntu" and packages:
        lines[0] = "sudo apt update && " + lines[0]
    if lines:
        say("\nCopy %s into this terminal:\n" % ("this line" if len(lines) == 1 else "these lines, one after the other,"))
        for line in lines:
            say("  " + line)
    if FAMILY == "mac" and packages and not shutil.which("brew"):
        say("\nThe `brew` line needs Homebrew, which is not on this Mac either. Install it first: https://brew.sh. At its end it shows"
            "\n\"Next steps\": copy those lines too.")
    if words:
        say("\nBy hand:\n")
        for line in words:
            say("  " + line)


def doctor(args):
    groups = CONFIG["needs"]
    for name in args:
        if name not in groups:
            raise Stop("There is no part \"%s\". Use one of: %s" % (name, ", ".join(groups)))
    first = CONFIG.get("first_on", {}).get(FAMILY) or next(iter(groups))
    asked = args or [first]
    say("%s on %s\n" % (CONFIG["name"], SYSTEM))
    gone, seen = [], []
    for group in asked:
        parts = [p for p in groups[group]["parts"] if FAMILY in ONLY.get(p, (FAMILY,)) and p not in seen]
        seen += parts
        found = missing(parts)
        gone += found
        for name in parts:
            if name not in dict(found):
                say("  ok       " + PARTS[name][0])
    must = [g for g in gone if not PARTS[g[0]][3]]
    if gone:
        say()
        report(gone)
    if must:
        say("\nThen run %s again." % " ".join([DEV, "doctor"] + args))
        return 1
    say("\n%s Next: %s" % ("Everything else is there." if gone else "Everything is there.", groups[asked[-1]]["next"].replace("./dev", DEV)))
    if not args:
        for name, group in groups.items():
            if name != first and (name != "apple" or MAC) and (name != "app" or not CONFIG.get("first_on", {}).get(FAMILY)):
                say("For %s: %s doctor %s" % (group["say"], DEV, name))
    return 0


def need(names):
    gone = [g for g in missing(names) if not PARTS[g[0]][3]]
    if gone:
        say("Something is missing on this computer (%s):\n" % SYSTEM)
        report(gone)
        raise Stop("\nThen run the same command again.")


# ---- running things -----------------------------------------------------------------------------------------------

def shown(command):
    return subprocess.list2cmdline(command) if WINDOWS else " ".join(shlex.quote(c) for c in command)


def run(command, folder=".", env=None):
    """Shows a command and runs it. Returns its exit code."""
    say("\n> %s%s" % ("" if folder == "." else "cd %s; " % folder, shown(command)))
    where, program = os.path.join(ROOT, folder), command[0]
    if program.startswith("./"):
        program = os.path.join(where, program[2:] + (".bat" if WINDOWS and program == "./gradlew" else ""))
    elif program.startswith("target" + os.sep):
        program = os.path.join(ROOT, program)
    else:
        program = shutil.which(program) or program
    child = None
    try:
        child = subprocess.Popen([program] + command[1:], cwd=where, env=dict(os.environ, **(env or {})))
        return child.wait()
    except KeyboardInterrupt:
        if child:
            child.wait()
        return 130
    except OSError as error:
        raise Stop("%s could not be started: %s\nLook with %s doctor whether something is missing." % (command[0], error, DEV))


HINTS = [
    (r"No space left on device|os error 112", "The disk is full. `cargo clean` empties the folder target, then make more room."),
    (r"[Cc]ould not resolve host|failed to download|failed to fetch|network failure|[Tt]imeout was reached",
     "The internet did not answer while a library was fetched. Run the same command again; what is there stays."),
    (r"is not supported by the following package|requires rustc", "This Rust is too old. `{dev} doctor` says how to get the right one."),
    (r"linker `|link\.exe` not found|failed to find tool|pkg-config|fontconfig", "A program for building is missing. `{dev} doctor` says which."),
    (r"signal: 9|SIGKILL|out of memory|cannot allocate memory|STATUS_NO_MEMORY",
     "The computer ran out of memory. Close other programs and run it with fewer steps at once: `cargo build -j 2`, then the same command."),
    (r"-->\s+(?:\./)?(?:crates|xtask)[/\\]\S+",
     "The message above names the file and the line, after the arrow -->. Is it a file you changed? Look there. "
     "If not, `git status` shows what is different from the original."),
]


def build(command, env=None):
    """A cargo build. When it fails it is asked again for its message (all finished parts stay), to say what helps."""
    code = run(command, env=env)
    if code in (0, 130):
        return code
    say()
    again = subprocess.run([shutil.which(command[0]) or command[0]] + command[1:], cwd=ROOT, env=dict(os.environ, **(env or {})),
                           capture_output=True, text=True, encoding="utf-8", errors="replace")
    if again.returncode == 0:
        say("The second try worked.")
        return 0
    for pattern, hint in HINTS:
        if re.search(pattern, again.stderr):
            raise Stop("The build stopped. " + hint.format(dev=DEV))
    raise Stop("The build stopped. The last lines above say why. No idea? Ask with the last twenty lines and your system (%s):\n  %s"
               % (SYSTEM, CONFIG["ask"]))


def with_room(entry):
    """Windows gives the main thread 1 MB of stack, Linux and the Mac give 8. A build for development needs more than 1 and
    would end at the start with "has overflowed its stack". So on Windows the program is linked with 8 MB, and started as
    the file it is: `cargo run` would link it again without."""
    build_line = entry.get("build")
    if not WINDOWS or not build_line or build_line[:3] != ["cargo", "build", "-p"]:
        return entry
    name = CONFIG.get("program", build_line[3])
    start_line = entry["run"][-1]
    if start_line[:2] == ["cargo", "run"]:
        rest = start_line[start_line.index("--") + 1:] if "--" in start_line else []
        start_line = [os.path.join("target", "debug", name + ".exe")] + rest
    return dict(entry, build=["cargo", "rustc", "-p", build_line[3], "--bin", name] + build_line[4:] + ["--", "-C", "link-arg=/STACK:8388608"],
                run=entry["run"][:-1] + [start_line])


def desktop(entry, args):
    """A command of dev.json: what it needs, what it builds, what it starts."""
    if FAMILY in entry.get("not_on", {}):
        raise Stop(entry["not_on"][FAMILY])
    need(entry.get("needs", []))
    entry = with_room(entry)
    env = {k: v for k, v in dict(CONFIG.get("env", {}), **entry.get("env", {})).items() if k not in os.environ}
    if entry.get("build"):
        if not os.path.isdir(os.path.join(ROOT, "target", "debug", "deps")):
            say(CONFIG["first_build"])
        code = build(entry["build"], env)
        if code:
            return code
    helper = None
    if entry.get("beside") and not listening(entry["beside_port"]):
        helper = subprocess.Popen([sys.executable if c == "{python}" else c for c in entry["beside"]], cwd=ROOT,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        for _ in range(50):
            if listening(entry["beside_port"]) or helper.poll() is not None:
                break
            time.sleep(0.2)
    try:
        return start(entry, args, env)
    finally:
        if helper:
            helper.terminate()
            helper.wait()


def listening(port):
    with socket.socket() as probe:
        probe.settimeout(0.5)
        return probe.connect_ex(("127.0.0.1", port)) == 0


def start(entry, args, env):
    for line in entry.get("say_before", []):
        say(line.replace("./dev", DEV))
    name = ""
    if entry.get("file_argument"):
        name = args.pop(0) if args and not args[0].startswith("-") else entry["file_argument"]
        if not os.path.dirname(name):  # a bare name goes where git does not look
            name = os.path.join("build", name)
        os.makedirs(os.path.dirname(os.path.join(ROOT, name)), exist_ok=True)
        env = {k: v.replace("{file}", name) for k, v in env.items()}
    code = 0
    for command in entry["run"]:
        last = command is entry["run"][-1]
        command = [sys.executable if c == "{python}" else name if c == "{file}" else c for c in command]
        code = run(command + (args if last else []), entry.get("in", "."), env)
        if code == 130:
            return 0
        if code:
            raise Stop("\nIt ended with an error (%d). The lines above say why; the most common ones are explained here:\n  %s"
                       % (code, CONFIG["help_page"]))
    for line in entry.get("say_after", []):
        say(line.replace("./dev", DEV).replace("{file}", name))
    return code


def texts_unchanged(entry, keys):
    """An English text was changed and still means the same: the other languages stay right and are marked as read."""
    if not keys:
        raise Stop("Name the keys, each in quotes: %s texts --unchanged \"Alle Filme\" \"Alle Serien\"" % DEV)
    need(entry["needs"])
    for language in sorted(d for d in os.listdir(os.path.join(ROOT, "translations"))
                           if d not in ("en", ".state") and os.path.isdir(os.path.join(ROOT, "translations", d))):
        if run([language if c == "{language}" else c for c in entry["mark"]] + keys):
            raise Stop("The texts could not be marked. The lines above say why; a key has to be written exactly as in translations/en.")
    return []


def newest(folders):
    """The time of the last change below some folders."""
    last = 0.0
    for top in folders:
        for folder, dirs, files in os.walk(os.path.join(ROOT, top)):
            dirs[:] = [d for d in dirs if d not in ("target", "tests", "golden", ".git")]
            last = max([last] + [os.path.getmtime(os.path.join(folder, f)) for f in files])
    return last


def older(made, folders):
    path = os.path.join(ROOT, made)
    return not os.path.exists(path) or os.path.getmtime(path) < newest(folders)


def android(args):
    if WINDOWS:
        raise Stop("The core for Android is built by a script for Linux and Mac. On Windows use WSL (wsl --install), and there ./dev android.")
    settings = CONFIG["android"]
    need(CONFIG["needs"]["android"]["parts"])
    home = android_home()
    env = {"ANDROID_HOME": home, "ANDROID_SDK_ROOT": home, "JAVA_HOME": java_home()}
    adb = os.path.join(home, "platform-tools", "adb")
    devices = [l.split("\t")[0] for l in (answer(adb, "devices") or "").splitlines()[1:] if l.endswith("\tdevice")]
    if not devices:
        emulator = os.path.join(home, "emulator", "emulator")
        have = (answer(emulator, "-list-avds") or "").split()
        raise Stop("No phone, TV or emulator is connected.\n" + (
            "Start an emulator in a second terminal, wait for its home screen, and run this again:\n  %s -avd %s" % (shlex.quote(emulator), have[-1])
            if have else "Create an emulator in Android Studio (Device Manager) and start it, or connect a phone with USB debugging on."))
    device = os.environ.get("ANDROID_SERIAL") or devices[0]
    if len(devices) > 1 and not os.environ.get("ANDROID_SERIAL"):
        say("Connected: %s. Taking %s; another one: ANDROID_SERIAL=<name> %s android" % (", ".join(devices), device, DEV))
    env["ANDROID_SERIAL"] = device
    abi = answer(adb, "-s", device, "shell", "getprop", "ro.product.cpu.abi") or "arm64-v8a"
    if older(settings["core_file"].format(abi=abi), settings["core_from"]):
        say("The shared core is built first. This takes some minutes, and again after each change in crates/.")
        if run(settings["core"], env=dict(env, ANDROID_ABIS=abi)):
            raise Stop("The core for Android was not built. The lines above say why; `%s doctor android` shows what is missing." % DEV)
    if run(settings["install"], "Android", env):
        raise Stop("The app was not built or not installed. The lines above say why.")
    for kind in ("LAUNCHER", "LEANBACK_LAUNCHER"):
        if "No activities found" not in (answer(adb, "-s", device, "shell", "monkey", "-p", settings["app"], "-c", "android.intent.category." + kind, "1") or "No activities found"):
            say("\nThe app is open on %s." % device)
            return 0
    say("\nThe app is installed on %s. Open it there." % device)
    return 0


def mac():
    need(CONFIG["needs"]["apple"]["parts"])
    say("The first time this builds the core and the whole app for the Mac. That takes a while; later only what changed."
        "\nXcode prints many warnings on the way. Also \"failed with exit code 0\" is one: only \"BUILD FAILED\" at the end counts.")
    sys.path.insert(0, HERE)
    sys.dont_write_bytecode = True
    import mac_app
    try:
        app = mac_app.build(ROOT, dict(CONFIG["apple"]["mac"], cores=CONFIG["apple"]["cores"]), older, run)
    except mac_app.Failed as why:
        raise Stop(str(why))
    say("\nThe app is %s" % os.path.relpath(app, ROOT))
    return run(["open", "-n", app])


def apple(kind, args=()):
    settings = CONFIG["apple"][kind]
    need(CONFIG["needs"]["apple"]["parts"])
    say("The shared core is built first when something changed in crates/. The first time this takes some minutes."
        "\nXcode prints many warnings on the way. Also \"failed with exit code 0\" is one: only \"BUILD FAILED\" at the end counts.")
    sys.path.insert(0, HERE)
    sys.dont_write_bytecode = True
    import mac_app
    try:
        mac_app.cores(ROOT, CONFIG["apple"], settings["core"], settings["part"], older, run)
    except mac_app.Failed as why:
        raise Stop(str(why))
    if run(CONFIG["apple"]["make_project"]):
        raise Stop("The Xcode project was not written. The lines above say why.")
    base = ["xcodebuild", "-project", CONFIG["apple"]["project"], "-scheme", settings["scheme"], "-derivedDataPath", "build/apple", "-quiet"]
    products = os.path.join(ROOT, "build", "apple", "Build", "Products")
    if "--build" in args:  # for ./dev test: only look whether it builds, without a simulator
        return run(base + ["-destination", "generic/platform=%s Simulator" % ("tvOS" if kind == "appletv" else "iOS"), "ARCHS=arm64", "build"])
    listed = json.loads(answer("xcrun", "simctl", "list", "devices", "available", "--json") or '{"devices": {}}')["devices"]
    fits = [(numbers(runtime.split("SimRuntime.")[-1]), d["state"] == "Booted", -at, d) for runtime, some in listed.items()
            for at, d in enumerate(some) if d["name"].startswith(settings["device"])]
    if not fits:
        raise Stop("There is no %s simulator. In Xcode: Settings, Components, get the simulator, then run this again." % settings["device"])
    device = max(fits, key=lambda f: (f[1], f[0], f[2]))[3]
    code = run(base + ["-destination", "id=" + device["udid"], "build"])
    folder = settings["products"]
    if code:
        raise Stop("The app was not built. The lines above say why.")
    folder = os.path.join(products, folder)
    apps = sorted(a for a in os.listdir(folder) if a.endswith(".app") and "Test" not in a and "Runner" not in a) if os.path.isdir(folder) else []
    if not apps:
        raise Stop("The build is done, but there is no app in %s." % folder)
    app = os.path.join(folder, apps[0])
    if device["state"] != "Booted":
        run(["xcrun", "simctl", "boot", device["udid"]])
    run(["open", "-a", "Simulator"])
    identifier = answer("/usr/libexec/PlistBuddy", "-c", "Print CFBundleIdentifier", os.path.join(app, "Info.plist"))
    return run(["xcrun", "simctl", "install", device["udid"], app]) or run(["xcrun", "simctl", "launch", device["udid"], identifier or ""])


# ---- check and test -----------------------------------------------------------------------------------------------

def checker():
    sys.path.insert(0, HERE)
    sys.dont_write_bytecode = True
    import check as module
    return module


def before_commit():
    """What would spoil the commit: files in git that every build writes again, and a git that does not know its person."""
    made = [f for f in checker().changed_files() if f in CONFIG.get("leave_out", [])]
    if made:
        say("\nMade by the build, not by you. Before you commit:  git restore --staged --worktree " + " ".join(made))
    if any(not (checker().git("config", key) or "").strip() for key in ("user.name", "user.email")):
        say("\nGit does not know you yet. Once, before your first commit, with your own name and address (both are public in the project):\n"
            "  git config --global user.name \"Your Name\"\n"
            "  git config --global user.email \"you@example.com\"")


def check(args):
    code = subprocess.call([sys.executable, os.path.join(HERE, "check.py")] + args, cwd=ROOT)
    if args:
        return code
    changed = checker().changed_files()
    if any(f.endswith(".rs") for f in changed):
        if not shutil.which("cargo"):
            say("Rust layout: not looked at, Rust is missing (%s doctor)" % DEV)
        else:
            listed = subprocess.run(["cargo", "fmt", "--all", "--", "--check", "-l"], cwd=ROOT, capture_output=True, text=True,
                                    encoding="utf-8", errors="replace")
            files = {os.path.relpath(f, os.path.realpath(ROOT)).replace(os.sep, "/") for f in listed.stdout.splitlines() if f.endswith(".rs")}
            mine = sorted(files & set(changed))
            if mine:
                say("Rust layout: failed. This repairs it:  cargo fmt --all\n  " + "\n  ".join(mine))
                code = 1
            elif listed.returncode and not files:
                say("Rust layout: failed\n" + listed.stderr.strip()[-1500:])
                code = 1
            else:
                say("Rust layout: ok")
    else:
        say("Rust layout: nothing to look at, you changed no Rust file")
    before_commit()
    say("\nGreen. Next, the tests for your change: %s test" % DEV if code == 0 else "\nNot green yet. Fix what is named above and run %s check again." % DEV)
    return code


def test(args):
    module = checker()
    with open(module.CONFIG, encoding="utf-8") as f:
        steps, look = module.steps(json.load(f), module.changed_files())
    if not steps and not look:
        say("Nothing you changed has tests of its own. GitHub runs all of them for your pull request.")
        return 0
    red, skipped = [], []
    for step in steps:
        only = step.get("only")
        closed = [c for c in CONFIG.get("not_built_on", {}).get(FAMILY, []) if c in step["run"]]
        if closed:
            skipped.append("%s (it does not build on %s)" % (shown(step["run"]), "a Mac" if MAC else "this system"))
            continue
        gone = missing(CONFIG["needs"].get(only, {}).get("parts", [])) if only else []
        if gone:
            skipped.append("%s (%s: %s)" % (shown(step["run"]), PARTS[gone[0][0]][0], gone[0][1]))
            continue
        if "--list" in args:
            say("  " + ("" if step["in"] == "." else "cd %s; " % step["in"]) + shown(step["run"]))
            continue
        env = {"ANDROID_HOME": android_home() or "", "JAVA_HOME": java_home() or ""} if only == "android" else None
        code = run(step["run"], step["in"], env)
        if code == 130:
            return 130
        if code:
            red.append(shown(step["run"]))
    if skipped:
        say("\nNot possible on this computer. Write that in the pull request, a maintainer runs them:")
        for line in skipped:
            say("  " + line)
    # Where the desktop app does not build, the first simulator is the way to look.
    look = [("./dev iphone" if FAMILY in CONFIG["commands"].get(l[6:], {}).get("not_on", {}) else l) for l in look]
    if look:
        say("\nAnd look at it: %s" % ", ".join(l.replace("./dev", DEV) for l in look))
    if "--list" not in args:
        before_commit()
    if red:
        say("\nRed:")
        for line in red:
            say("  " + line)
        known = CONFIG.get("red_on", {}).get(FAMILY, [])
        if known:
            say("Always red on this system, also without your change. Leave these: " + ", ".join(known))
        say("Its lines above say what it expected. Red without your change too? Then name it in the pull request and leave it.")
        return 1
    if "--list" not in args:
        say("\nThe tests for your change are green." if len(skipped) < len(steps) else "\nNo test for your change can run here.")
    return 0


# ---- the list -----------------------------------------------------------------------------------------------------

def commands():
    """[(name, words)] in the order of the list."""
    return [(n, e["say"]) for n, e in CONFIG["commands"].items()]


def overview():
    say("%s: one command for everything.\n" % CONFIG["name"])
    for title, names in CONFIG["groups"].items():
        say(title)
        for name in names:
            if name in ("iphone", "ipad", "appletv") and not MAC:
                continue
            say("  %s %s %s" % (DEV, name.ljust(9), CONFIG["commands"][name]["say"]))
        say()
    say("New here? CONTRIBUTING.md leads you through it, from the first start to the pull request.")


def main():
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")
    args = sys.argv[1:]
    if not args or args[0] in ("help", "-h", "--help", "list"):
        overview()
        return 0
    name, rest = args[0], args[1:]
    entry = CONFIG["commands"].get(name)
    if entry is None:
        near = difflib.get_close_matches(name, CONFIG["commands"], 1)
        overview()
        raise Stop("\nThere is no \"%s\"." % name + (" Did you mean: %s %s" % (DEV, near[0]) if near else ""))
    if "-h" in rest or "--help" in rest:
        say("%s %s    %s" % (DEV, name, entry["say"]))
        for line in entry.get("options", []):
            say("  " + line.replace("./dev", DEV))
        return 0
    find_tools()
    if name in ("doctor", "check", "test"):
        return {"doctor": doctor, "check": check, "test": test}[name](rest)
    if name == "android":
        return android(rest)
    if entry.get("stop"):
        raise Stop(entry["stop"].replace("./dev", DEV))
    if name == "mac":
        return mac()
    if name in ("iphone", "ipad", "appletv"):
        return apple(name, rest)
    if name == "texts" and rest[:1] == ["--unchanged"]:
        rest = texts_unchanged(entry, rest[1:])
    return desktop(entry, [a for a in rest if a != "--"])


with open(os.path.join(HERE, "dev.json"), encoding="utf-8") as settings_file:
    CONFIG = json.load(settings_file)

if __name__ == "__main__":
    try:
        sys.exit(main())
    except Stop as stop:
        say(str(stop))
        sys.exit(1)
    except KeyboardInterrupt:
        sys.exit(130)
    except BrokenPipeError:  # the reader has seen enough, as in `| head`: end quietly, but never as green
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())
        sys.exit(141)
