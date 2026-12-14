#!/usr/bin/env python3
"""Android text tables from translations/ -- thin wrapper around the Rust tool `l10n generate` (crates/swiftly-l10n).

    python3 Werkzeuge/texts-to-android.py [target-folder]

Without an argument: writes Android/shared/src/main/assets/texts/<lang>.json and the direct flavor's
Android/phone/src/direct/assets/texts/<lang>.direct.json. With a folder: only the shared tables, into that folder.
The logic lives in `crates/swiftly-l10n/src/android.rs`; this file only keeps the old command line working.
"""
import os, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
cmd = ["cargo", "run", "-q", "-p", "swiftly-l10n", "--bin", "l10n", "--", "generate", "--root", str(ROOT)]
if len(sys.argv) > 1:
    cmd += ["--out", sys.argv[1]]
sys.exit(subprocess.call(cmd, cwd=ROOT, env={**os.environ, "PATH": f"{pathlib.Path.home()}/.cargo/bin:{os.environ['PATH']}"}))
