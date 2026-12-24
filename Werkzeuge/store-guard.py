#!/usr/bin/env python3
"""Does a store build carry anything that points to paying outside the store?

**Why this exists.** Store builds take tips through the App Store only. The
direct builds (Linux, Windows, the APK from GitHub) sell supporter keys on the
website, and that code lives in its own module (`SupportKeyKit`) which store
builds must not link. A wrong dependency, a copied text or a shared file is
enough to bring a link or the word into the store binary, and App Review rejects
that (guideline 3.1.1). No build and no test notices it: the app runs fine.

So this reads the built bundles themselves, every file in them: executables,
frameworks, compiled string tables, plists, asset catalogs. Strings are searched
as UTF-8 and UTF-16, since compiled `.strings` files may hold either.

The string tables are also read as tables: no text may name another system (Windows,
Linux, Android), see `store_words.py`. The same holds for `translations/`, which the
texts of the core come from.

    Werkzeuge/store-guard.py                 newest Apple builds from DerivedData
    Werkzeuge/store-guard.py <bundle> ...    these bundles
    Werkzeuge/store-guard.py --texts         only the source of the texts, no build needed
    Werkzeuge/store-guard.py --self-test     planted texts must be found, a clean bundle must stay clean

Exit code 0: nothing found. 1: something found. 2: no bundle to check.
"""
import pathlib
import plistlib
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import store_words  # noqa: E402

# (text, case-sensitive). "Stripe" only as written: "stripe" appears in video
# filter names of the media framework and means something else there.
FORBIDDEN = [
    ("pay.paulherter", False),
    ("swiftlyplayer.com/supporter", False),
    ("Stripe", True),
    ("supporter key", False),
    ("SupporterKey", False),
    ("SupportKeyKit", False),
    # The receiving side of connecting devices: Apple devices only give, so nothing of it may be in their core.
    ("/transfer/open", False),
    ("/transfer/poll", False),
    ("support.licence", False),
] + [(text, True) for text in store_words.receiving_texts()]

# Test hooks that may exist in a developer build and nowhere else: the app drawing its own window into pictures (WindowFrames.swift).
# `apple-debug-hook-guard.py` checks every hook on Release builds; this one is named here too, so no store check can miss it.
# Case-sensitive. A bundle out of an Xcode `Debug…` products folder may carry it, any other bundle (Release, archive, copy) may not.
# `[Lage]` and TurnReport.swift are the turn log of the test build for one device (`DEVLOG`), never of a store or TestFlight build.
DEBUG_ONLY = ["SwiftlyTestWindowFrames", "[Lage]", "TurnReport"]

# The three Apple app bundles, as Xcode names the products.
APPLE_PRODUCTS = ["Swiftly-iOS.app", "Swiftly-tvOS.app", "Swiftly.app"]


def is_debug_build(bundle):
    """True for a bundle straight out of an Xcode `Debug` or `Debug-<platform>` products folder."""
    folder = bundle.resolve().parent.name
    return folder == "Debug" or folder.startswith("Debug-")


def needles(debug_build=False):
    """Every forbidden text in every encoding, with its case rule."""
    result = []
    for text, sensitive in FORBIDDEN + ([] if debug_build else [(t, True) for t in DEBUG_ONLY]):
        for encoding in ("utf-8", "utf-16-le", "utf-16-be"):
            raw = text.encode(encoding)
            result.append((text, raw if sensitive else raw.lower(), sensitive))
    return result


def newest_apple_bundles():
    """The most recently built bundle per product, from Xcode's DerivedData."""
    derived = pathlib.Path.home() / "Library/Developer/Xcode/DerivedData"
    found = []
    for product in APPLE_PRODUCTS:
        candidates = [p for p in derived.glob(f"Swiftly-*/Build/Products/*/{product}")
                      if p.is_dir()]
        if candidates:
            found.append(max(candidates, key=lambda p: p.stat().st_mtime))
    return found


def string_table(path, data):
    """A compiled string table as a dictionary; `None` when nothing can read it, so it cannot be judged."""
    try:
        return plistlib.loads(data)
    except Exception:  # noqa: BLE001 - whatever the parser raises, the system's own reader gets a try
        pass
    # Old text tables and XML in UTF-16 (the frameworks have both).
    done = subprocess.run(["plutil", "-convert", "xml1", "-o", "-", str(path)], capture_output=True)
    return plistlib.loads(done.stdout) if done.returncode == 0 else None


def check_apple(bundles):
    """Searches every file in each bundle. Returns a list of (bundle, file, text)."""
    hits = []
    for bundle in bundles:
        patterns = needles(is_debug_build(bundle))
        for path in sorted(bundle.rglob("*")):
            if not path.is_file() or path.is_symlink():
                continue
            try:
                data = path.read_bytes()
            except OSError:
                continue
            lowered = data.lower()
            for text, raw, sensitive in patterns:
                if raw in (data if sensitive else lowered):
                    hits.append((bundle, path.relative_to(bundle), text))
            if path.suffix in (".strings", ".stringsdict"):
                table = string_table(path, data)
                if table is None:
                    hits.append((bundle, path.relative_to(bundle), "unreadable string table"))
                    continue
                hits += [(bundle, path.relative_to(bundle), f"names {system}: {key[:60]}")
                         for key, system in store_words.foreign_in(table, "apple", True)]
    # One line per file and text, whatever the encoding was.
    return sorted(set(hits), key=lambda h: (str(h[0]), str(h[1]), h[2]))


def self_test():
    """Plants every forbidden text in a bundle of its own; the clean bundle has words that only look alike."""
    missed = []
    with tempfile.TemporaryDirectory() as folder:
        def bundle(name, data):
            made = pathlib.Path(folder) / name / "Swiftly-iOS.app"
            made.mkdir(parents=True)
            (made / "Swiftly-iOS").write_bytes(b"\x00\x01" + data + b"\x00")
            return made

        texts = [text for text, _ in FORBIDDEN] + DEBUG_ONLY
        for i, text in enumerate(texts):
            for encoding in ("utf-8", "utf-16-le", "utf-16-be"):
                hits = check_apple([bundle(f"{i}-{encoding}", text.encode(encoding))])
                if text not in [h[2] for h in hits]:
                    missed.append(f"{text} ({encoding}) not found")
        # The giving side, and a video filter named "stripe".
        clean = bundle("clean", b"/transfer/peek /transfer/approve support.deviceKey stripe Swiftly unterst\xc3\xbctzen")
        (clean / "en.lproj").mkdir()
        (clean / "en.lproj/Localizable.strings").write_bytes(plistlib.dumps({
            "Hol dir deine Looks und Icons auch auf deinen anderen Geräten.": "Get your looks and icons on your other devices too.",
            "Fenster": "Windowsill, Androidin", "Swiftly Player spielt mit AetherEngine und FFmpeg (Apple).": "Media3 (Android)",
        }, fmt=plistlib.FMT_BINARY))
        missed += [f"false finding: {h[2]}" for h in check_apple([clean])]
        # The sentence that was in the app until 22.12., named only in a translation, and in a plural form.
        for i, (table, name) in enumerate([
            ({"Hol dir deine Looks und Icons auch auf Windows, Linux oder Android.": "x"}, "Localizable.strings"),
            ({"Hol dir deine Looks": "Get your looks on Android too."}, "Share.strings"),
            ({"%lld": {"n": {"one": "one", "other": "%lld on Linux"}}}, "Localizable.stringsdict"),
        ]):
            made = bundle(f"foreign-{i}", b"")
            (made / name).write_bytes(plistlib.dumps(table, fmt=plistlib.FMT_BINARY))
            if not any(h[2].startswith("names ") for h in check_apple([made])):
                missed.append(f"foreign system not found in {name}")
    print("store-guard self-test:", "; ".join(missed) if missed else "every probe as expected")
    return 1 if missed else 0


def main(arguments):
    if arguments == ["--self-test"]:
        return self_test()
    named = store_words.foreign_in_sources("apple")
    for file, key, system in named:
        print(f"{file}: names {system}: {key}")
    if arguments == ["--texts"]:
        print("Store-Texte: " + (f"{len(named)} Funde" if named else "sauber"))
        return 1 if named else 0
    bundles = [pathlib.Path(a) for a in arguments] if arguments else newest_apple_bundles()
    bundles = [b for b in bundles if b.is_dir()]
    if not bundles:
        print("Kein Apple-Bundle gefunden (erst bauen).")
        return 1 if named else 2
    hits = check_apple(bundles)
    for bundle in bundles:
        mine = [h for h in hits if h[0] == bundle]
        state = f"{len(mine)} Funde" if mine else "sauber"
        print(f"{bundle.name:<20} {state}")
        for _, file, text in mine:
            print(f"      {file}: {text}")
    return 1 if hits or named else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
