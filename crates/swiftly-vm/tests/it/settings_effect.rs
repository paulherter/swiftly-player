//! B-4 (settings-effect matrix): for every key in `keys::ALL` and every shell (Apple, Android, desktop), one of two things
//! holds. Either the core hides the row on that shell (its visibility flags), or flipping the key changes an observable
//! output: the core's own (Settings page and Home view), or, for a key only a host reads, a reader in that shell's source
//! (the sB-6 / u3-1 way: the player and the page need a device, so a source scan is the proof there).
//! A new key without a row in `EFFECTS`, a row that appears on a shell that does not read it, and a key whose reader
//! disappears all fail here with the name of the key.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use swiftly_l10n::Locale;
use swiftly_settings::keys::ALL;
use swiftly_settings::{KeyValueStore, MemoryStore, StoreError, Value, ValueType};
use swiftly_vm::{Capabilities, Platform, SettingsContext, SettingsIntent, SettingsVm};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shell {
    Apple,
    Android,
    Desktop,
}
const SHELLS: [Shell; 3] = [Shell::Apple, Shell::Android, Shell::Desktop];

#[derive(Clone, Copy)]
#[allow(dead_code)]
enum Effect {
    /// Flipping the key changes the core's own output (Settings page without its own row, or the Home view).
    Core,
    /// The core reads it somewhere a page probe cannot see; the named test file (in `crates/*/tests`) proves it and must
    /// name the key.
    CoreProof(&'static str),
    /// Only hosts read it. Every listed shell shows a reader in its source; a shell not listed must not show the row.
    Host(&'static [Shell]),
    /// State or bookkeeping: no row on any shell, changes no behaviour by design.
    Bookkeeping(&'static str),
    /// A known gap, written down so it cannot grow: the row is shown on these shells and nothing reads the key there.
    /// The test fails the day the gap is closed, so the entry is turned into a normal one then.
    KnownGap(&'static [Shell], &'static str),
    /// Read by the core where no page probe sees it; `effect_assertions` below flips the key and checks the result (the
    /// guard needs the key named in that test's source).
    Asserted,
}
use Effect::{Asserted, Bookkeeping, Core, CoreProof, Host, KnownGap};
#[allow(unused_imports)]
use Shell::{Android as An, Apple as Ap, Desktop as De};

const EFFECTS: &[(&str, Effect)] = &[
    ("technikschild", Host(&[Ap, An, De])),
    ("technikschildMessen", Host(&[Ap, An])),
    ("naechsteWiederschauen", Host(&[Ap, An, De])),
    ("naechsteMaxTage", Host(&[Ap, An, De])),
    ("introAbspannAuto", Host(&[Ap, An, De])),
    ("naechsteKnopfAus", Host(&[Ap, An, De])),
    // Apple and desktop pass it in `HomePrefs.one_row`; Android passes it to `legacy_home` (`LegacyHomeOptions.one_row`).
    ("weiterschauenEineReihe", Host(&[Ap, An, De])),
    ("endzeitImPlayer", Host(&[Ap, An, De])),
    ("bildfuellend", Host(&[Ap, An, De])),
    ("bildformat", Host(&[Ap, An, De])),
    ("querformatFest", Host(&[Ap, An])),
    ("zurueckSek", Host(&[Ap, An, De])),
    ("vorSek", Host(&[Ap, An, De])),
    ("playerLautstaerke", Host(&[Ap, De])),
    ("playerLautstaerkeDavor", Host(&[Ap, De])),
    ("immerDirectPlay", Core),
    ("bitratenGrenze", Host(&[Ap, An, De])),
    ("bitratenGrenzeMobil", Host(&[Ap, An])),
    ("bildrateAnpassen", Host(&[Ap, An])),
    ("startmessung", Host(&[Ap])),
    ("utAussehen", Host(&[Ap, An, De])),
    ("utAuto", Host(&[Ap, An, De])),
    ("utAutoNachgezogen", Host(&[Ap])),
    ("utAutoAusFuer", Host(&[De])),
    ("tonSprache", Host(&[Ap, An, De])),
    ("utSprache", Host(&[Ap, An, De])),
    ("naechsteAuto", Host(&[Ap, An, De])),
    ("utJeTitel", Host(&[Ap, An])),
    ("tonJeTitel", Host(&[Ap, An])),
    ("pufferstufe", Host(&[Ap, An, De])),
    ("titelAlsLogo", Host(&[Ap, An, De])),
    ("fortschritt", Host(&[Ap, An, De])),
    ("merklisteAn", Host(&[Ap, An, De])),
    ("alphabetAn", Host(&[Ap, An, De])),
    ("gesehenVonAn", Host(&[Ap, An, De])),
    ("gesehenVonServer", Host(&[Ap])),
    ("neuGetrennt", Core),
    ("seerrArrivalHint", Core),
    ("seerrRequestsRail", Core),
    ("seerrArrivalDismissed", Host(&[Ap, An, De])),
    ("seerrArrivalExpanded", Host(&[Ap, De])),
    ("startReihen", Host(&[Ap, An, De])),
    ("startAus", Host(&[Ap, An, De])),
    ("startGenres", Core),
    ("startLive", Core),
    ("genreChips", Host(&[Ap, An, De])),
    ("startBibliotheken", Host(&[Ap, An, De])),
    ("bibliothekenAus", Host(&[Ap, An, De])),
    (
        "seitenleisteBibliotheken",
        Bookkeeping(
            "sidebar library order: core rule only (`sidebar_libraries`), no sidebar section yet; see SP-040",
        ),
    ),
    ("seerrServer", Host(&[Ap])),
    ("seerrModus", Host(&[Ap])),
    (
        "anfragenAn",
        Bookkeeping(
            "the \"Anfragen\" switch of the profile's Funktionen group is drawn by each shell's own profile page, not by a core tree row; off hides the Seerr entry of \"Server und Abgleich\" (desktop: `requests_on` and the test `feat:anfragen` in settings_screen.rs, Apple: `showsSeerrSettings`)",
        ),
    ),
    (
        "appearance.cover_tint",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "droppedneedleServer",
        Bookkeeping(
            "the Dropped Needle server address, read by the Music core (swiftly-music-vm droppedneedle); no row in the shared Settings page",
        ),
    ),
    (
        "offline.wifi_only",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.crossfade_s",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.eq_custom",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.eq_preset",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.loudness_levelling",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.lyrics",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.lyrics_online",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "playback.scrobble",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "quality.cellular_kbps",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "quality.wifi_kbps",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "smart.budget_gb",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "smart.favourites",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "smart.frequent",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "smart.new",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    (
        "smart.recent",
        Bookkeeping(
            "read and shown by the Music core's own settings view model (swiftly-music-vm, tests/settings.rs); no row in the shared Settings page",
        ),
    ),
    ("liveAktiv", CoreProof("live_settings.rs")),
    (
        "liveVersteckt",
        Bookkeeping("read by the Live TV channel view model; no row before the Live TV screens"),
    ),
    (
        "liveFavoritenZuerst",
        Bookkeeping("read by the Live TV channel view model; no row before the Live TV screens"),
    ),
    (
        "liveStart",
        Bookkeeping("read by the Live TV start rule; no row before the Live TV screens"),
    ),
    (
        "liveLetzterSender",
        Bookkeeping("written by the Live TV session, never shown"),
    ),
    (
        "liveOffenerStream",
        Bookkeeping(
            "the live stream the session holds open, closed on the next start after a crash; never shown",
        ),
    ),
    (
        "liveFavoritenLokal",
        Bookkeeping("read by the Live TV channel view model; no row before the Live TV screens"),
    ),
    (
        "liveGruppe",
        Bookkeeping("the active channel group of the Live TV screen, never shown as a row"),
    ),
    (
        "liveSortierung",
        Bookkeeping("read by the Live TV channel view model; no row before the Live TV screens"),
    ),
    (
        "liveMinZellenMinuten",
        Bookkeeping("the last guide cell width of the Live TV screen, never shown as a row"),
    ),
    ("startReihenfolge", Host(&[Ap, De])),
    ("letzteSuchen", Host(&[Ap])),
    ("askProfileAtLaunch", Host(&[Ap, An])),
    ("serverNamenCache", Host(&[Ap])),
    // Apple and Android hand the Merkliste kind to the core's LibraryVm (set_remember_kind / remembered_kind); the
    // proof that the stored kind is read back is in library_vm.rs.
    ("gattung.merkliste", CoreProof("library_vm.rs")),
    ("downloadsAn", Core),
    // Apple reads it; Android and the desktop follow (then this becomes Host for all three).
    (
        "swiftlyConnect",
        KnownGap(&[An], "Android does not read the switch yet"),
    ),
    ("nurUeberWLAN", Host(&[Ap, An, De])),
    ("naechsteFolgeLaden", Host(&[Ap, An, De])),
    // These three have a real effect assertion in the matrix itself (`the_core_switches_and_the_sync_switch_have_an_effect`).
    ("leereSerienAusblenden", Asserted),
    ("loeschenSperren", Asserted),
    ("fehlendeFolgenAn", Asserted),
    ("folgenbildInListen", Asserted),
    ("sammlungenQuer", Asserted),
    ("einstellungenSync", Asserted),
    ("einstellungenSyncZeit", Asserted),
    ("einstellungenSyncKonto", Host(&[An])),
    ("einstellungenSyncServer", Asserted),
    (
        "einstellungenSyncAbgeglichen",
        Bookkeeping(
            "when a sync run last ended well; written by the core's store and cloud sync, read for the footer",
        ),
    ),
    ("letzterServer", Host(&[Ap, An])),
    ("nachmeldungen", Host(&[An])),
    ("unsichereServer", CoreProof("u7_9_insecure_server.rs")),
    ("discordAnzeigen", Host(&[Ap, De])),
    ("oberflaecheGroesse", Host(&[De])),
    ("discordHinweisGezeigt", Host(&[Ap, An])),
    ("bewertungFassung", Host(&[Ap, An])),
    ("bewertungFertig", Host(&[Ap, An])),
    ("whatsnew.lastSeen", Host(&[Ap, An])),
    ("look.selection", Host(&[Ap, An])),
    ("look.owned", Host(&[Ap, An])),
    ("look.gift.offered", Host(&[Ap, An])),
    ("look.effects", Host(&[Ap, An])),
    ("look.debug.season", Host(&[Ap])),
    ("support.status", Host(&[Ap, An])),
    ("support.usage", Host(&[Ap, An])),
    ("support.promptHistory", Host(&[Ap, An])),
    ("support.plan", Host(&[Ap, An])),
    ("support.key", Host(&[Ap, An])),
    ("support.keyChecked", Host(&[Ap, An])),
    ("support.preview.profileIntroShown", Host(&[An])),
    ("support.debug.simulatePurchases", Host(&[Ap])),
];

/// A store the test and the view model both hold.
#[derive(Clone, Default)]
struct Shared(Arc<MemoryStore>);

impl KeyValueStore for Shared {
    fn get(&self, key: &str) -> Option<Value> {
        self.0.get(key)
    }
    fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
        self.0.set(key, value)
    }
    fn remove(&self, key: &str) -> Result<(), StoreError> {
        self.0.remove(key)
    }
    fn keys(&self) -> Vec<String> {
        self.0.keys()
    }
}

/// The two core switches are process-wide cells that every settings view model fills when it publishes: tests that build
/// one take this lock so they do not overwrite each other's reading.
static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn serial() -> std::sync::MutexGuard<'static, ()> {
    SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(dir: &Path, ext: &str, skip: &[&str]) -> Vec<(String, String)> {
    files_by_path(dir, ext, skip)
        .into_iter()
        .map(|(p, t)| {
            let name = p.file_name().and_then(|n| n.to_str());
            (name.unwrap_or_default().to_owned(), t)
        })
        .collect()
}

fn files_by_path(dir: &Path, ext: &str, skip: &[&str]) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in read.flatten() {
        let p = e.path();
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        if p.is_dir() {
            if !matches!(
                name.as_str(),
                "build"
                    | ".build"
                    | "test"
                    | "tests"
                    | "androidTest"
                    | "Tests"
                    | "uniffi"
                    | "target"
            ) {
                out.extend(files_by_path(&p, ext, skip));
            }
        } else if p.extension().and_then(|x| x.to_str()) == Some(ext)
            && !name.starts_with("Generated")
            && !skip.contains(&name.as_str())
            && let Ok(t) = std::fs::read_to_string(&p)
        {
            out.push((p, t));
        }
    }
    out
}

/// Source of one shell, without the files that only show or store a value (rows, stores, key tables). The shared bridge
/// crates (`swiftly-uniffi` for both phones' shells, `swiftly-android`) count as shell code: they are where the host side
/// of the core reads a key.
fn shell_source(shell: Shell) -> Vec<(String, String)> {
    let r = root();
    let bridge = |c: &str| {
        files(
            &r.join("crates").join(c).join("src"),
            "rs",
            &["settings.rs"],
        )
    };
    match shell {
        Shell::Apple => {
            let table = [
                "Stores.swift",
                "SettingsSync.swift",
                "SettingsSyncRun.swift",
            ];
            let mut v = files(&r.join("Sources"), "swift", &table);
            v.extend(files(&r.join("Packages"), "swift", &table));
            v.extend(bridge("swiftly-uniffi"));
            v
        }
        Shell::Android => {
            let mut v = files(
                &r.join("Android"),
                "kt",
                &[
                    "Settings.kt",
                    "AndroidSettingsStore.kt",
                    "ProfilePage.kt",
                    "TvProfile.kt",
                    "KernRules.kt",
                ],
            );
            v.extend(bridge("swiftly-android"));
            v.extend(bridge("swiftly-uniffi"));
            v
        }
        Shell::Desktop => files(
            &r.join("crates/swiftly-desktop/src"),
            "rs",
            &["settings_screen.rs"],
        ),
    }
}

/// The constant name of a key, read from the registry source (`keys.rs`).
fn ident_of(name: &str) -> String {
    let text = include_str!("../../../swiftly-settings/src/keys.rs");
    let quoted = format!("\"{name}\"");
    text.lines()
        .find(|l| l.contains(&quoted) && l.contains(": "))
        .and_then(|l| l.trim().split(':').next())
        .map(str::to_owned)
        .unwrap_or_default()
}

/// Names under which a host reads a key besides its stored name (the core hands the host a typed value).
const ALIASES: &[(&str, &str)] = &[];

/// The Kotlin property that holds `name` in `Settings.kt` (`var alwaysDirectPlay by RememberValue(a, "immerDirectPlay", ...)`).
fn kotlin_property(name: &str) -> Option<String> {
    let text = std::fs::read_to_string(
        root().join("Android/phone/src/main/java/de/paulherter/swiftly/Settings.kt"),
    )
    .ok()?;
    let quoted = format!("\"{name}\"");
    text.lines()
        .find(|l| l.contains(&quoted) && (l.contains("var ") || l.contains("val ")))
        .and_then(|l| {
            let rest = l.split("var ").nth(1).or_else(|| l.split("val ").nth(1))?;
            Some(
                rest.split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()?
                    .to_owned(),
            )
        })
}

fn has_reader(shell: Shell, name: &str) -> bool {
    let ident = ident_of(name);
    let mut tokens = vec![format!("\"{name}\"")];
    tokens.extend(
        ALIASES
            .iter()
            .filter(|a| a.0 == name)
            .map(|a| a.1.to_owned()),
    );
    if shell == Shell::Android
        && let Some(p) = kotlin_property(name)
    {
        // The player and pages read the property, not the stored name.
        // Only a use through the settings object counts; a bare `.prop` also matches the core's request fields.
        tokens.push(format!("settings.{p}"));
    }
    if !ident.is_empty() {
        tokens.push(format!("keys::{ident}"));
        tokens.push(format!("k::{ident}"));
    }
    let source = shell_source(shell);
    // The Android phone no longer names the synced keys: `SettingsSyncRun.kt` reads the list from the core
    // (`settingsSyncEntries()`), so that call is the reader of every synced key.
    if shell == Shell::Android
        && swiftly_settings::sync::ENTRIES
            .iter()
            .any(|e| e.name == name)
        && source
            .iter()
            .any(|(_, t)| t.contains("settingsSyncEntries()"))
    {
        return true;
    }
    source
        .iter()
        .any(|(_, t)| tokens.iter().any(|k| t.contains(k.as_str())))
}

fn context(shell: Shell, platform: Platform) -> SettingsContext {
    let desktop = shell == Shell::Desktop;
    SettingsContext {
        platform,
        capabilities: Capabilities::ALL,
        server: "|https://jf.test".into(),
        can_convert: true,
        watchers_plugin: true,
        landscape_lock_possible: !desktop,
        seerr_connected: true,
        stored_downloads: 3,
        stored_bytes: 4_000_000,
        // The flags the shells really send: Apple and Android honour both, the Rust desktop the title logo only.
        buffer_level_honoured: !desktop,
        title_logo_honoured: true,
        discord_presence: !desktop && shell == Shell::Apple,
        ..SettingsContext::default()
    }
}

fn platforms(shell: Shell) -> Vec<Platform> {
    match shell {
        Shell::Apple => vec![
            Platform::Phone,
            Platform::Tablet,
            Platform::Tv,
            Platform::Desktop,
        ],
        Shell::Android => vec![Platform::Phone, Platform::Tv],
        Shell::Desktop => vec![Platform::Desktop],
    }
}

fn vm_of(store: Shared, ctx: SettingsContext) -> SettingsVm<Shared> {
    SettingsVm::new(store, Locale::parse("de"), ctx, |_| {})
}

fn row_keys(shell: Shell) -> Vec<&'static str> {
    let mut out = Vec::new();
    for p in platforms(shell) {
        let vm = vm_of(Shared::default(), context(shell, p));
        for s in &vm.sections().sections {
            for r in &s.rows {
                if !out.contains(&r.key) {
                    out.push(r.key);
                }
            }
        }
    }
    out
}

fn shown_on(name: &str) -> Vec<Shell> {
    SHELLS
        .into_iter()
        .filter(|s| row_keys(*s).contains(&name))
        .collect()
}

/// A value that differs from the default for `info`.
fn alt(name: &str, t: ValueType, default: &str) -> Option<Value> {
    Some(match name {
        "pufferstufe" => Value::Str("bad".into()),
        "tonSprache" | "utSprache" => Value::Str("fr".into()),
        "naechsteAuto" => Value::Bool(true),
        "startReihen" | "startAus" | "startGenres" | "startReihenfolge" | "bibliothekenAus" => {
            Value::StrList(vec!["x".into()])
        }
        _ => match t {
            ValueType::Bool => Value::Bool(default != "true"),
            ValueType::Int => Value::Int(default.parse::<i64>().unwrap_or(0) + 7),
            _ => return None,
        },
    })
}

/// The core's own output with `name` at its default and at `alt`; `Some(differs)` or `None` without an alt value.
fn core_probe(name: &'static str, shell: Shell, platform: Platform) -> Option<bool> {
    let info = ALL.iter().find(|k| k.name == name)?;
    let value = alt(name, info.value_type, info.default)?;
    let store = Shared::default();
    let vm = vm_of(store.clone(), context(shell, platform));
    let render = |vm: &SettingsVm<Shared>| {
        let mut s = vm.sections();
        let own = Arc::make_mut(&mut s);
        own.version = 0;
        for sec in &mut own.sections {
            sec.rows.retain(|r| r.key != name);
        }
        format!("{:?}|{:?}", s, vm.home())
    };
    let before = render(&vm);
    let _ = store.set(name, value);
    vm.send(SettingsIntent::Reload).unwrap();
    Some(render(&vm) != before)
}

fn core_test_names(file: &str) -> Option<String> {
    let crates = root().join("crates");
    for c in std::fs::read_dir(crates).ok()?.flatten() {
        let p = c.path().join("tests").join("it").join(file);
        if let Ok(t) = std::fs::read_to_string(p) {
            return Some(t);
        }
    }
    None
}

#[test]
fn every_key_has_exactly_one_effect_row() {
    let mut missing: Vec<&str> = ALL
        .iter()
        .map(|k| k.name)
        .filter(|n| EFFECTS.iter().filter(|e| e.0 == *n).count() != 1)
        .collect();
    missing.sort_unstable();
    assert!(
        missing.is_empty(),
        "add (or de-duplicate) in EFFECTS: Core probe, Host shells, CoreProof or Bookkeeping with a reason: {missing:?}"
    );
    let stale: Vec<&str> = EFFECTS
        .iter()
        .map(|e| e.0)
        .filter(|n| !ALL.iter().any(|k| k.name == *n))
        .collect();
    assert!(
        stale.is_empty(),
        "EFFECTS names a key that no longer exists: {stale:?}"
    );
}

#[test]
fn every_shown_row_has_an_effect_on_its_shell() {
    if swiftly_test_support::alone(module_path!(), "every_shown_row_has_an_effect_on_its_shell") {
        return;
    }
    let _g = serial();
    let mut bad = Vec::new();
    for (name, effect) in EFFECTS {
        let ident = ident_of(name);
        let shown = shown_on(name);
        match effect {
            Bookkeeping(why) => {
                if !shown.is_empty() {
                    bad.push(format!("{name}: has a row on {shown:?} but is listed as bookkeeping ({why}); give it Core or Host"));
                }
            }
            KnownGap(gap, why) => {
                for s in *gap {
                    if !shown.contains(s) || has_reader(*s, name) {
                        bad.push(format!("{name}: the known gap on {s:?} is closed or the row is gone ({why}); make this a normal row"));
                    }
                }
            }
            Asserted => {
                let src = include_str!("settings_effect.rs");
                let body = src
                    .rsplit("fn effect_assertions")
                    .next()
                    .unwrap_or_default();
                // The name must sit in the test body, not in the table above it.
                let body = body.split("\n}\n").next().unwrap_or_default();
                if !body.contains(&format!("\"{name}\"")) {
                    bad.push(format!(
                        "{name}: listed Asserted but `effect_assertions` never names it"
                    ));
                }
            }
            Core => {
                let ok = SHELLS.iter().any(|s| {
                    platforms(*s)
                        .into_iter()
                        .any(|p| core_probe(name, *s, p) == Some(true))
                });
                if !ok {
                    bad.push(format!("{name}: listed Core but flipping it changes neither the Settings page nor the Home view"));
                }
            }
            CoreProof(file) => match core_test_names(file) {
                Some(t) if t.contains(name) || t.contains(&ident) => {}
                Some(_) => bad.push(format!(
                    "{name}: proof file {file} does not mention the key"
                )),
                None => bad.push(format!("{name}: proof file {file} not found")),
            },
            Host(readers) => {
                for s in &shown {
                    if !readers.contains(s) {
                        bad.push(format!("{name}: row is shown on {s:?} but only {readers:?} read it; hide it there (core flag) or add the reader"));
                    }
                }
                for s in *readers {
                    if !has_reader(*s, name) {
                        bad.push(format!(
                            "{name}: no reader of \"{name}\" in the {s:?} source"
                        ));
                    }
                }
            }
        }
    }
    assert!(
        bad.is_empty(),
        "settings that do nothing:\n{}",
        bad.join("\n")
    );
}

/// Discovery for authors: `cargo test -p swiftly-vm --test settings_effect -- --ignored --nocapture`.
#[test]
#[ignore = "prints the matrix"]
fn print_matrix() {
    let _g = serial();
    for k in ALL {
        let shown = shown_on(k.name);
        let probe = SHELLS
            .iter()
            .flat_map(|s| platforms(*s).into_iter().map(move |p| (*s, p)))
            .any(|(s, p)| core_probe(k.name, s, p) == Some(true));
        let rd: Vec<bool> = SHELLS.iter().map(|s| has_reader(*s, k.name)).collect();
        println!(
            "MX\t{}\tshown={:?}\tcore={}\treaders(ap,an,de)={:?}",
            k.name, shown, probe, rd
        );
    }
}

/// Apple twin of the Android `SettingsRowsFromCoreTest`: the settings pages of the iPhone, iPad, Apple TV and Mac draw the
/// core's rows, so no Apple source file may carry a settings title or heading of its own. The titles are read from the
/// core rows (every platform, every capability), not typed here.
#[test]
fn apple_sources_carry_no_settings_titles() {
    let _g = serial();
    let mut titles: Vec<&'static str> = Vec::new();
    for p in [
        Platform::Phone,
        Platform::Tablet,
        Platform::Tv,
        Platform::Desktop,
    ] {
        let vm = vm_of(Shared::default(), context(Shell::Apple, p));
        for s in &vm.sections().sections {
            for t in std::iter::once(s.title_key).chain(s.rows.iter().map(|r| r.title_key)) {
                // Short single words ("Server", "Standard") are ordinary UI words elsewhere; the long ones are settings wording.
                if t.chars().count() >= 12 && !titles.contains(&t) {
                    titles.push(t);
                }
            }
        }
    }
    assert!(
        titles.len() > 10,
        "the core rows gave only {} long titles",
        titles.len()
    );
    let sources = root().join("Sources");
    let mut allowed = KNOWN_APPLE_WORDING.to_vec();
    if sources.join("Music").is_dir() {
        allowed.extend_from_slice(KNOWN_MUSIC_WORDING);
    }
    let apple = files_by_path(&sources, "swift", &[]);
    let mut found = Vec::new();
    for (path, text) in &apple {
        // An entry with a folder in it means that one file; an entry with a bare name means every file of that name.
        let relative = path.strip_prefix(&sources).unwrap().to_string_lossy();
        let name = path.file_name().unwrap().to_string_lossy();
        for t in &titles {
            if text.contains(&format!("\"{t}\"")) {
                let by_path = allowed.contains(&(&*relative, *t));
                let file = if by_path { &relative } else { &name };
                found.push(format!("{file}: \"{t}\""));
            }
        }
    }
    // Ratchet: what the Apple pages still type themselves today (ledger rows B-apple-wording). New wording fails; so does a
    // line that was cleaned up and not removed from the list.
    let known: Vec<String> = allowed
        .iter()
        .map(|(f, t)| format!("{f}: \"{t}\""))
        .collect();
    found.sort();
    found.dedup();
    let new: Vec<&String> = found.iter().filter(|f| !known.contains(f)).collect();
    let gone: Vec<&String> = known.iter().filter(|k| !found.contains(k)).collect();
    assert!(
        new.is_empty(),
        "settings wording typed into Apple sources instead of coming from the core rows: {new:?}"
    );
    assert!(
        gone.is_empty(),
        "cleaned up, remove from KNOWN_APPLE_WORDING: {gone:?}"
    );
}

/// The same for Swiftly Music, whose sources are not in every checkout.
const KNOWN_MUSIC_WORDING: &[(&str, &str)] = &[
    ("MusicMacPanes.swift", "Läuft gerade"),
    (
        "Music/iOS/Settings/MusicSettingsScreen.swift",
        "Verbindung prüfen",
    ),
    ("Music/macOS/MusicMacSettings.swift", "Verbindung prüfen"),
];

/// Settings titles that Apple sources still carry (file, title). Shrinks only. "Nächste Folge" is also the Home/player label.
const KNOWN_APPLE_WORDING: &[(&str, &str)] = &[
    ("AppearanceView.swift", "Läuft gerade"),
    ("HomeView.swift", "Läuft gerade"),
    ("LiveTVView.swift", "Läuft gerade"),
    ("MacLivePlayer.swift", "Läuft gerade"),
    ("MacShared.swift", "Läuft gerade"),
    ("SharedViews.swift", "Läuft gerade"),
    ("TVLiveRail.swift", "Läuft gerade"),
    ("TVShared.swift", "Läuft gerade"),
    ("AdvancedSection.swift", "Eigene Header"),
    ("AppModel.swift", "Nächste Folge"),
    ("AppearanceView.swift", "Filme und Serien"),
    ("AppearanceView.swift", "Nächste Folge"),
    ("DetailView.swift", "Nächste Folge"),
    ("HomePageModel.swift", "Nächste Folge"),
    ("HomeView.swift", "Nächste Folge"),
    ("MacComponents.swift", "Nächste Folge"),
    ("PlayerLayers.swift", "Nächste Folge"),
    ("PlayerScreen.swift", "Nächste Folge"),
    ("ProfilePickerView.swift", "Beim Start fragen, wer schaut"),
    ("SettingsView.swift", "Server und Dienste"),
    ("SettingsView.swift", "Synchronisierung"),
    ("TVAdvanced.swift", "Eigene Header"),
    // Added with the redesign line: a label above an episode card and the Music queue header (not settings rows), and the
    // profile-picker switch of the new profile page and its style board (a settings row still typed in Swift).
    ("EpisodeCardsView.swift", "Nächste Folge"),
    ("ProfileView.swift", "Beim Start fragen, wer schaut"),
    ("StylePlayer.swift", "Beim Start fragen, wer schaut"),
    // Typed there before the core built this row for iPhone and iPad. Music has a settings core of its own, the third file is
    // the old Mac app. By path: the page of today, `Shared/SettingsView.swift`, has the same file name and stays checked.
    ("macOS/SettingsView.swift", "Verbindung prüfen"),
];

// ---- real effect assertions for the keys no page probe can see ------------------------------------------------------

/// A server that answers every read and counts the writes.
struct Counting {
    posts: std::sync::Mutex<u32>,
    doc: &'static str,
}
impl swiftly_net::HttpTransport for Counting {
    async fn send(
        &self,
        r: swiftly_net::HttpRequest,
    ) -> Result<swiftly_net::HttpResponse, swiftly_net::ErrorKind> {
        if r.body.is_none() {
            return Ok(swiftly_net::HttpResponse::new(
                200,
                self.doc.as_bytes().to_vec(),
            ));
        }
        *self.posts.lock().unwrap() += 1;
        Ok(swiftly_net::HttpResponse::new(204, Vec::new()))
    }
}

#[test]
fn effect_assertions() {
    if swiftly_test_support::alone(module_path!(), "effect_assertions") {
        return;
    }
    use swiftly_model::ItemsResponse;
    let _g = serial();
    const LIST: &str = r#"{"Items":[{"Id":"a","Name":"x","Type":"Series","ChildCount":0},{"Id":"c","Name":"y","Type":"Series","ChildCount":2,"RecursiveItemCount":9}],"TotalRecordCount":2}"#;
    let kept = |on: bool| {
        let store = Shared::default();
        // The stored value reaches the core the way a relaunch does: through the start call, no settings page.
        let _ = store.set("leereSerienAusblenden", Value::Bool(on));
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(store));
        serde_json::from_str::<ItemsResponse>(LIST)
            .unwrap()
            .items
            .len()
    };
    assert_eq!(
        (kept(true), kept(false)),
        (1, 2),
        "\"leereSerienAusblenden\" must drop the hollow series from every list"
    );

    let offered = |locked: bool| {
        let store = Shared::default();
        let _ = store.set("loeschenSperren", Value::Bool(locked));
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(store));
        swiftly_vm::delete_offered(true)
    };
    assert!(
        offered(false) && !offered(true),
        "\"loeschenSperren\" must take the server delete entry away"
    );
    let shown = |on: bool| {
        let store = Shared::default();
        let _ = store.set("fehlendeFolgenAn", Value::Bool(on));
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(store));
        swiftly_model::switches::shows_missing_episodes()
    };
    assert!(
        shown(true) && !shown(false),
        "\"fehlendeFolgenAn\" must make the series lists ask for the missing episodes"
    );
    let episode_images = |on: bool| {
        let store = Shared::default();
        let _ = store.set("folgenbildInListen", Value::Bool(on));
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(store));
        swiftly_model::switches::episode_images_in_lists()
    };
    assert!(
        episode_images(true) && !episode_images(false),
        "\"folgenbildInListen\" must make episode tiles show their own image"
    );
    let landscape = |on: bool| {
        let store = Shared::default();
        let _ = store.set("sammlungenQuer", Value::Bool(on));
        swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(store));
        swiftly_model::switches::landscape_collections()
    };
    assert!(
        landscape(true) && !landscape(false),
        "\"sammlungenQuer\" must make the collection cards carry the landscape picture"
    );
    // Leave the cells as a fresh process has them.
    swiftly_vm::apply_stored_settings(&swiftly_settings::Settings::new(Shared::default()));

    let account = || swiftly_vm::AccountRef {
        base_url: "https://jf.test".into(),
        user_id: "user-a".into(),
        token: "t".into(),
        server_kind: swiftly_jellyfin::ServerKind::Jellyfin,
        device_id: "device-1".into(),
        plex_machine_id: None,
        plex_account_token: None,
        plex_is_local: None,
    };
    // "einstellungenSync" off: a run touches neither the store nor the server; on, the same change is pushed.
    let run_with = |on: bool| {
        let server = Arc::new(Counting {
            posts: std::sync::Mutex::new(0),
            doc: r#"{"CustomPrefs":{}}"#,
        });
        let device = Arc::new(MemoryStore::new());
        let account = account();
        let core =
            swiftly_vm::SettingsSyncCore::new(&server, &common::script::host(), &account).unwrap();
        let store: Arc<dyn KeyValueStore> = Arc::clone(&device) as Arc<dyn KeyValueStore>;
        let run = swiftly_vm::StoreSync::new(core, store, "|https://jf.test", &account.key());
        device.set("einstellungenSync", Value::Bool(on)).unwrap();
        device.set("utSprache", Value::Str("fr".into())).unwrap();
        swiftly_vm::stamp_change(&*device, 1000.0);
        let ran = futures_executor::block_on(run.run(1001.0));
        let posts = *server.posts.lock().unwrap();
        (ran, posts)
    };
    assert_eq!(
        run_with(false),
        (swiftly_vm::SyncRan::Off, 0),
        "\"einstellungenSync\" off must stop the run"
    );
    assert_eq!(
        run_with(true),
        (swiftly_vm::SyncRan::Pushed, 1),
        "\"einstellungenSync\" on must push the change"
    );

    // The two times decide a run: the phones' and TVs' hosts no longer read them, the core does (F-405).
    let run_at = |changed_here: f64, server_seen: Option<f64>| {
        let server = Arc::new(Counting {
            posts: std::sync::Mutex::new(0),
            doc: r#"{"CustomPrefs":{"swiftly.changed":"2000000","swiftly.utSprache":"de"}}"#,
        });
        let device = Arc::new(MemoryStore::new());
        let account = account();
        let core =
            swiftly_vm::SettingsSyncCore::new(&server, &common::script::host(), &account).unwrap();
        let store: Arc<dyn KeyValueStore> = Arc::clone(&device) as Arc<dyn KeyValueStore>;
        let run = swiftly_vm::StoreSync::new(core, store, "|https://jf.test", &account.key());
        for owner in ["einstellungenSyncKonto", "einstellungenSyncStandVon"] {
            device.set(owner, Value::Str(account.key())).unwrap();
        }
        device.set("utSprache", Value::Str("fr".into())).unwrap();
        device
            .set("einstellungenSyncZeit", Value::Double(changed_here))
            .unwrap();
        if let Some(ms) = server_seen {
            device
                .set("einstellungenSyncServer", Value::Double(ms))
                .unwrap();
        }
        futures_executor::block_on(run.run(4000.0))
    };
    let met = Some(2_000_000.0);
    assert_eq!(
        [1_000_000.0, 2_000_000.0, 3_000_000.0].map(|here| run_at(here, met)),
        [
            swiftly_vm::SyncRan::Applied,
            swiftly_vm::SyncRan::Nothing,
            swiftly_vm::SyncRan::Pushed
        ],
        "\"einstellungenSyncZeit\" older, equal and newer than the server's copy"
    );
    assert_eq!(
        run_at(3_000_000.0, None),
        swiftly_vm::SyncRan::Applied,
        "without \"einstellungenSyncServer\" the device never met the profile: the server's copy wins"
    );
}
