#!/usr/bin/env python3
"""Writes the two old profiles next to this file: `rust-1.1.1` (what the public 1.1.1 of Windows and Linux leaves) and
`gtk-1.0.9` (what the Swift/GTK app before it leaves). Everything in them is made up: the server does not exist, the
tokens are words, the supporter key belongs to the public test pair of `swiftly-support`. Needs ffmpeg for the short film.

`make.py <new folder> <server> "<Name>: <value>"` writes only the GTK profile, to that folder, signed in on that test server and
with that own header for it (the first start behind a gate, `SWIFTLY_FIXTURE_NEED_HEADER` of the fixture server)."""
import base64, json, pathlib, re, shutil, subprocess, sys

HERE = pathlib.Path(__file__).resolve().parent
SERVER = "https://jellyfin.example"
USER, TITLE = "0a1b2c3d4e5f60718293a4b5c6d7e8f9", "f00dfeed00000000000000000000beef"
KEY = "SS2-AIAACASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAAHDD6WZNFCPGHPSRYLTY46EOCMCQPD7HWRLPQ2ALYGOGHETIIDG2WKJXHZOG6ZXT6CNFHISLXS5C7QNROB6W3CRGYQYTKLEVSSJ4UAS"
ISSUED = 1_792_281_600


def text(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def b64(value):
    raw = value if isinstance(value, str) else text(value)
    return base64.b64encode(raw.encode()).decode()


def write(path, value):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text((value if isinstance(value, str) else json.dumps(value, ensure_ascii=False, indent=1)) + "\n")


def film(folder, account):
    folder.mkdir(parents=True, exist_ok=True)
    name = re.sub("[^A-Za-z0-9_-]", "_", account) + f"-{TITLE}"
    out, cover = folder / f"{name}.mkv", folder / f"{name}.jpg"
    quiet = ["ffmpeg", "-v", "error", "-y", "-f", "lavfi"]
    exact = ["-fflags", "+bitexact", "-flags:v", "+bitexact", "-map_metadata", "-1"]
    subprocess.run([*quiet, "-i", "testsrc2=s=320x180:r=12:d=6", "-c:v", "libx264", "-preset", "veryslow",
                    "-crf", "38", "-pix_fmt", "yuv420p", *exact, str(out)], check=True)
    subprocess.run([*quiet, "-i", "testsrc2=s=160x240:r=1:d=1", "-frames:v", "1", "-q:v", "12", *exact, str(cover)],
                   check=True)
    # One finished title, with the point it was left at; dates count from 2001.
    return [{
        "id": TITLE, "konto": account, "art": "film", "titel": "Testfilm", "laufzeitTicks": 60_000_000,
        "container": "mkv", "quelle": TITLE, "bytes": out.stat().st_size, "qualitaet": "original",
        "geladen": out.stat().st_size, "stand": "fertig", "gesehen": False, "angelegt": 818_000_000.0,
        "nochAufDemServer": True, "stelleTicks": 20_000_000, "zuletzt": 818_000_600.0,
    }]


ACCOUNTS = {
    "konten": [{"accessToken": "made-up-token", "userID": USER, "userName": "test", "serverURL": SERVER}],
    "aktiveKennung": f"{SERVER}|{USER}",
}
LOOK = {"look": "sunset"}
STATUS = {"kind": "supporter", "since": ISSUED, "source": "key"}


def rust(root):
    write(root / "secrets.json", {"aktiveArt": "jellyfin", "konten": text(ACCOUNTS)})
    write(root / "settings.json", {
        "device.id": "00000000-0000-4000-8000-000000000111",
        "support.key": KEY, "support.keyChecked": str(ISSUED), "support.plan": {"$data": b64("lifetime")},
        "support.status": {"$data": b64(STATUS)},
        "look.selection": {"$data": b64(LOOK)}, "look.owned": ["sunset"],
        "vorSek": 15, "titelAlsLogo": True, "utSprache": "ger", "playerLautstaerke": 0.7,
        "startGenres": ["Drama"], "oberflaecheGroesse": 115,
        f"immerDirectPlay|{SERVER}": False, f"bitratenGrenze|{SERVER}": 8,
    })
    write(root / "library.json", {"sortierung.movies": "neueste", f"letzteSuchen.{SERVER}|{USER}": "Testfilm"})
    write(root / "downloads/liste.json", film(root / "downloads", f"{SERVER}|{USER}"))


def gtk(root):
    write(root / "konten.json", ACCOUNTS)
    (root / "aktiveArt").write_text("jellyfin")
    write(root / "support.json", {
        "support.key": b64(KEY), "support.keyChecked": b64(str(ISSUED)), "support.plan": b64("lifetime"),
        "support.status": b64(STATUS), "look.selection": b64(LOOK), "look.owned": b64(["sunset"]),
    })
    write(root / "wahlen.json", {
        "immerDirectPlay": True, "bitratenGrenze": 0,
        "wiedergabeJeServer": {SERVER: {"immerDirectPlay": False, "bitratenGrenze": 8}},
        "tonSprache": "", "untertitelSprache": "ger", "untertitelAutomatisch": False,
        "neuzugaengeGetrennt": False, "zurueckSekunden": 10, "vorSekunden": 15,
        "fortschrittAufKacheln": False, "merklisteAn": True, "alphabetAn": True, "titelAlsLogo": True,
        "bildfuellend": False, "restzeitAlsEnde": True, "lautstaerke": 0.7, "lautstaerkeDavor": 1,
        "technikschild": False, "introAbspannAuto": True, "downloadsAn": True, "nurUeberWLAN": True,
        "pufferstufe": "normal", "discordAnzeigen": False, "suchverlauf": "",
        "suchverlaufJeKonto": {f"letzteSuchen.{SERVER}|{USER}": "Testfilm"},
        "fertigGeschaut": 3, "discordHinweisGezeigt": False, "merkgattung": "filme",
        "startReihen": ["naechsteFolge", "weiterschauen", "neueFilme", "neueSerien"], "startAus": [],
        "startGenres": ["Drama"], "genreChips": False, "startBibliothekenJeServer": {},
        "sortierungJeOrt": {"filme": "neueste"}, "filterJeOrt": {"serien": "ungesehen"},
        "bibliothekJeGattung": {}, "fensterBreite": 1280, "fensterHoehe": 800, "fensterMaximiert": False,
        "oberflaeche": 1.1,
    })
    write(root / "downloads.json", film(root / "Downloads", USER))


if len(sys.argv) > 1:
    folder, SERVER, header = pathlib.Path(sys.argv[1]), sys.argv[2].rstrip("/"), sys.argv[3]
    if folder.exists():
        sys.exit(f"{folder} exists already")
    ACCOUNTS["konten"][0]["serverURL"], ACCOUNTS["aktiveKennung"] = SERVER, f"{SERVER}|{USER}"
    name, _, value = header.partition(":")
    gtk(folder)
    write(folder / "eigenkoepfe.json", {SERVER: [{"name": name.strip(), "value": value.strip()}]})
    sys.exit(0)
for name, make in (("rust-1.1.1", rust), ("gtk-1.0.9", gtk)):
    shutil.rmtree(HERE / name, ignore_errors=True)
    make(HERE / name)
