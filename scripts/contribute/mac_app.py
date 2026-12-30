#!/usr/bin/env python3
"""The Mac app for `./dev mac`: the iPad app, built for the Mac (Mac Catalyst). dev.json, "apple"."mac", names what is built.

Two things are not ready made for this kind of app, so they are made here, below build/mac:
  1. The shared core, built for aarch64-apple-ios-macabi, in the framework that the project links.
  2. Copies of the playback libraries. Their packages hold a part for the Mac and none for Mac Catalyst. The code of both is the
     same; only the note "made for macOS" in each file has to say "Mac Catalyst".
"""
import json, os, plistlib, re, shutil, struct, subprocess, sys

TRIPLE, SLICE, OLDEST = "aarch64-apple-ios-macabi", "ios-arm64-maccatalyst", 18 << 16
MACOS, CATALYST, BUILD_VERSION, MACHO64 = 1, 6, 0x32, 0xFEEDFACF
PERSONALITY, HIDDEN = b"_rust_eh_personality\0", b"_rust_eh_personalitX\0"


class Failed(Exception):
    """Ends the build. The text says what to do."""


def macho_for_catalyst(data, at, end):
    """Marks one Mach-O file inside `data` as made for Mac Catalyst. Returns how many notes were changed."""
    if end - at < 32 or struct.unpack_from("<I", data, at)[0] != MACHO64:
        return 0
    commands, done, here = struct.unpack_from("<I", data, at + 16)[0], 0, at + 32
    for _ in range(commands):
        kind, size = struct.unpack_from("<II", data, here)
        if kind == BUILD_VERSION and struct.unpack_from("<I", data, here + 8)[0] == MACOS:
            struct.pack_into("<III", data, here + 8, CATALYST, OLDEST, OLDEST)
            done += 1
        here += size
    return done


def members(data):
    """The files of an `ar` archive as (name, start, end)."""
    at = 8
    while at + 60 <= len(data):
        name, size = data[at:at + 16].decode("latin-1").strip(), int(data[at + 48:at + 58])
        start, end = at + 60, at + 60 + size
        if name.startswith("#1/"):  # a long name stands in front of the content
            length = int(name[3:])
            name, start = data[start:start + length].rstrip(b"\0").decode("latin-1"), start + length
        yield name, start, end
        at = end + end % 2


def for_catalyst(path):
    """Marks a library, static or dynamic, as made for Mac Catalyst."""
    with open(path, "rb") as f:
        data = bytearray(f.read())
    if data[:8] == b"!<arch>\n":
        done = sum(macho_for_catalyst(data, start, end) for _, start, end in members(data))
    else:
        done = macho_for_catalyst(data, 0, len(data))
    if not done:
        raise Failed("No Mac part was found in %s." % path)
    with open(path, "wb") as f:
        f.write(data)


def hide_personality(path):
    """LibDovi and the core both carry Rust's `_rust_eh_personality`, and the linker refuses two. The core's gets another name."""
    with open(path, "rb") as f:
        data = bytearray(f.read())
    done = 0
    for name, start, end in members(data):
        if name.startswith("std-") and name.endswith(".o") and data.count(PERSONALITY, start, end) == 1:
            at = data.index(PERSONALITY, start, end)
            data[at:at + len(HIDDEN)] = HIDDEN
            done += 1
    if done != 1:
        raise Failed("The core has %d places with _rust_eh_personality, expected 1." % done)
    with open(path, "wb") as f:
        f.write(data)


def add_slice(framework):
    """Adds the part for Mac Catalyst to one xcframework, made from its part for the Mac."""
    listing = os.path.join(framework, "Info.plist")
    with open(listing, "rb") as f:
        info = plistlib.load(f)
    mac = next(p for p in info["AvailableLibraries"] if p["SupportedPlatform"] == "macos" and "arm64" in p["SupportedArchitectures"])
    source, target = os.path.join(framework, mac["LibraryIdentifier"]), os.path.join(framework, SLICE)
    shutil.copytree(source, target, symlinks=True, ignore=shutil.ignore_patterns("dSYMs"))
    binary = os.path.realpath(os.path.join(target, mac.get("BinaryPath", mac["LibraryPath"])))
    if os.path.isdir(binary):
        binary = os.path.realpath(os.path.join(binary, os.path.basename(binary).rsplit(".", 1)[0]))
    if len(mac["SupportedArchitectures"]) > 1:
        subprocess.run(["lipo", binary, "-thin", "arm64", "-output", binary + ".arm64"], check=True)
        os.replace(binary + ".arm64", binary)
    for_catalyst(binary)
    part = {k: v for k, v in mac.items() if k != "DebugSymbolsPath"}
    part.update(LibraryIdentifier=SLICE, SupportedArchitectures=["arm64"], SupportedPlatform="ios", SupportedPlatformVariant="maccatalyst")
    info["AvailableLibraries"].append(part)
    with open(listing, "wb") as f:
        plistlib.dump(info, f)
    if mac["LibraryPath"].endswith(".framework"):
        subprocess.run(["codesign", "--force", "--sign", "-", os.path.join(target, mac["LibraryPath"])], check=True, capture_output=True)


def libraries(root, settings, run):
    """The packages with a part for Mac Catalyst, in exactly the versions the project uses. Returns {name: folder}."""
    folders = {}
    if not settings.get("packages"):
        return folders
    saved = subprocess.run(["git", "show", "HEAD:" + settings["versions"]], cwd=root, capture_output=True, check=True).stdout
    pins = {p["identity"]: p for p in json.loads(saved)["pins"]}
    for name in settings["packages"]:
        pin = pins[name.lower()]
        revision, folder = pin["state"]["revision"], os.path.join("build", "mac", "packages", name)
        full, mark = os.path.join(root, folder), os.path.join(root, folder, ".made-from")
        folders[name] = folder
        if os.path.exists(mark) and open(mark, encoding="utf-8").read() == revision:
            continue
        if os.path.isdir(full):
            shutil.rmtree(full)
        os.makedirs(full)
        for command in (["git", "init", "-q", folder], ["git", "-C", folder, "fetch", "-q", "--depth", "1", pin["location"], revision],
                        ["git", "-C", folder, "checkout", "-q", "FETCH_HEAD"]):
            if run(command):
                raise Failed("%s could not be fetched. Is this computer online? Then run the same command again." % name)
        for where, inside, _ in os.walk(full):
            for found in [d for d in inside if d.endswith(".xcframework")]:
                add_slice(os.path.join(where, found))
            inside[:] = [d for d in inside if not d.endswith(".xcframework") and d != ".git"]
        with open(mark, "w", encoding="utf-8") as f:
            f.write(revision)
    return folders


PROFILE = {"CARGO_INCREMENTAL": "0", "CARGO_PROFILE_RELEASE_LTO": "off", "CARGO_PROFILE_RELEASE_CODEGEN_UNITS": "16",
           "MACOSX_DEPLOYMENT_TARGET": "15.0", "IPHONEOS_DEPLOYMENT_TARGET": "18.0", "TVOS_DEPLOYMENT_TARGET": "18.0"}


def core(root, spec, triple, run):
    """One shared core for one kind of device, as the framework the project links. The apps need the feature `share`, and
    a build to try things needs no slow last optimization: so this calls cargo itself."""
    target = os.path.join(root, "target")
    env = dict(PROFILE, CARGO_TARGET_DIR=target)
    module = os.path.basename(spec["framework"]).rsplit(".", 1)[0]
    if run(["cargo", "run", "-q", "-p", "xtask", "--", "swift-bindings"] + spec.get("which", []) + ["--features", "share", "--write"],
           env={"CARGO_TARGET_DIR": target, "CARGO_INCREMENTAL": "0"}) \
            or run(["cargo", "build", "--release", "-p", spec["crate"], "--features", "share", "--target", triple], env=env):
        raise Failed("The shared core was not built. The lines above say why.")
    # The header of the core. In a folder named like the module: Xcode puts the headers of all frameworks into one place.
    headers = os.path.join(root, "build", "core", module, "headers")
    if os.path.isdir(headers):
        shutil.rmtree(headers)
    os.makedirs(os.path.join(headers, module))
    written = os.path.join(target, "uniffi-swift-host")
    for name in os.listdir(written):
        if name.endswith(".h"):
            with open(os.path.join(written, name), encoding="utf-8") as f:
                text = re.sub(r"`(\w+)`;", r"\1;", f.read())  # names in Swift's quotes, which C does not know
            with open(os.path.join(headers, module, name), "w", encoding="utf-8") as f:
                f.write(text)
        elif name.endswith(".modulemap"):
            shutil.copyfile(os.path.join(written, name), os.path.join(headers, module, "module.modulemap"))
    made = os.path.join(root, "build", "core", module, spec["library"])
    shutil.copyfile(os.path.join(target, triple, "release", spec["library"]), made)
    if triple == TRIPLE and spec.get("hide_personality"):
        hide_personality(made)
    if run(["ranlib", made]):
        raise Failed("The shared core could not be prepared. The lines above say why.")
    framework = os.path.join(root, spec["framework"])
    if os.path.isdir(framework):
        shutil.rmtree(framework)
    if run(["xcodebuild", "-create-xcframework", "-library", made, "-headers", headers, "-output", spec["framework"]]):
        raise Failed("The shared core could not be packed. The lines above say why.")


def cores(root, settings, triple, part, older, run):
    """All cores the project links, each only when something changed. `part` is the name of the device's folder in a framework."""
    for spec in settings["cores"]:
        there = os.path.isdir(os.path.join(root, spec["framework"]))
        # Xcode wants to see an `only_there` framework, the app does not use it.
        if not there or not spec.get("only_there") and older(os.path.join(spec["framework"], part), ["crates"]):
            swift = os.path.join(root, os.path.dirname(spec["framework"]), "Sources", os.path.basename(os.path.dirname(spec["framework"])), "Generated.swift")
            with open(swift, "rb") as f:
                before = f.read()
            core(root, spec, triple, run)
            if spec.get("only_there"):  # not part of anybody's change
                with open(swift, "wb") as f:
                    f.write(before)


def project(root, settings, folders, run):
    """The Xcode project for this one build. The next `./dev iphone` writes the usual one again."""
    own = {"PRODUCT_BUNDLE_IDENTIFIER[sdk=macosx*]": settings["identifier"], "CODE_SIGN_IDENTITY[sdk=macosx*]": "-",
           "CODE_SIGN_STYLE[sdk=macosx*]": "Manual", "DEVELOPMENT_TEAM[sdk=macosx*]": "", "CODE_SIGN_ENTITLEMENTS[sdk=macosx*]": ""}
    spec = {"include": [settings["spec"]], "packages": {name: {"path": folder} for name, folder in folders.items()},
            "targets": {settings["scheme"]: {"settings": {"base": own}}}}
    path = os.path.join(root, "project-mac-local.json")  # XcodeGen reads its paths from the folder of this file
    with open(path, "w", encoding="utf-8") as f:
        json.dump(spec, f)
    try:
        if run(["xcodegen", "generate", "--quiet", "--spec", os.path.basename(path)]):
            raise Failed("The Xcode project was not written. The lines above say why.")
    finally:
        os.remove(path)


def build(root, settings, older, run):
    """Builds the app and returns its folder. `run` shows and runs a command, `older` says whether something has to be made again."""
    folders = libraries(root, settings, run)
    cores(root, settings, TRIPLE, SLICE, older, run)
    project(root, settings, folders, run)
    versions = os.path.join(root, settings["versions"]) if settings.get("versions") else None
    before = open(versions, "rb").read() if versions else None
    try:
        failed = run(["xcodebuild", "-project", settings["project"], "-scheme", settings["scheme"], "-derivedDataPath", "build/mac/xcode",
                      "-destination", "platform=macOS,variant=Mac Catalyst,arch=arm64", "-quiet", "build"])
    finally:
        if versions:  # Xcode leaves out the packages that come from build/mac
            with open(versions, "wb") as f:
                f.write(before)
    if failed:
        raise Failed("The app was not built. The lines above say why.")
    products = os.path.join(root, "build", "mac", "xcode", "Build", "Products", "Debug-maccatalyst")
    apps = sorted(a for a in os.listdir(products) if a.endswith(".app") and "Test" not in a and "Runner" not in a)
    if not apps:
        raise Failed("The build is done, but there is no app in %s." % products)
    return os.path.join(products, apps[0])
