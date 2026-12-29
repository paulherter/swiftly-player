//! What the old Linux and Windows app (Swift with GTK, up to 1.0.9) kept besides its sign-ins ([`crate::legacy_import`]):
//! the look, the settings, the finished downloads, the tracks picked per series ([`crate::old_app_tracks`]) and the stops its
//! server was not told of ([`crate::old_app_stops`]). Taken over once.
//!
//! The old app wrote `support.json` (a table of names to Base64 data) and `wahlen.json` to `~/.config/swiftly`, and
//! `downloads.json` with the folder `Downloads` to the folder the new app uses as well. The old files are only read. A value
//! chosen in the new app always wins: only what has no value there is set, and only when the person had changed it in the old
//! app. Each [`Part`] is done once, on its own terms: people who updated earlier have their sign-ins already and still get
//! the rest. A part whose file is not there, cannot be read or could not be stored is looked at again by the next start.
//!
//! The old app filed a download under the user id alone, this one files it under address and user id ([`key_for`]). Entries
//! that came over with the user id alone get their account at a later start ([`name_accounts`]).

use std::path::Path;
use swiftly_downloads::{DownloadItem, DownloadState, encode_list, load_list};
use swiftly_library::{KeyValue, LibraryFilter, RememberGenre, SortingExt as _, StartLibraries};
use swiftly_settings::{KeyValueStore, Settings, StoreError, Value, keys, options};
use swiftly_support::look::{LookSelection, storage_key as look_key};
use swiftly_support::subtitle::SubtitleLook;
use swiftly_support::support::storage_key as support_key;

/// Which parts were taken over (a list of [`Part::name`]).
pub const TAKEN: &str = "oldAppTaken";

/// The entry of [`TAKEN`] that says the subtitles went through [`subtitle_default`].
const SUBTITLE_DEFAULT: &str = "subtitleDefault";

/// One thing that is taken over on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The look and what the support page remembers (`support.json`).
    Look,
    /// The settings (`wahlen.json`).
    Choices,
    /// The finished downloads (`downloads.json`).
    Downloads,
    /// The sound and the subtitles picked per series (`de.paulherter.swiftly.plist`).
    Tracks,
    /// Where somebody stopped without network (`nachmeldungen.json`).
    Stops,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Self::Look => "look",
            Self::Choices => "choices",
            Self::Downloads => "downloads",
            Self::Tracks => "tracks",
            Self::Stops => "stops",
        }
    }
}

/// Where the old files are and what they go into.
pub struct Places<'a, S: KeyValueStore + ?Sized> {
    /// The folder with `support.json` and `wahlen.json`.
    pub old_home: &'a Path,
    /// The folder of the settings, with `downloads.json` and `Downloads`.
    pub config: &'a Path,
    /// The file with the tracks picked per series.
    pub tracks: &'a Path,
    /// The new settings.
    pub settings: &'a S,
    /// The new list memory (`library.json`).
    pub lists: &'a dyn KeyValue,
    /// The signed-in accounts: address and user id.
    pub accounts: &'a [(String, String)],
}

/// The JSON of a file; a byte order mark of a Windows editor is no damage. `None`: not there or damaged.
fn json(file: &Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(file).ok()?;
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    serde_json::from_slice(text).ok()
}

/// The bytes of a small file, without a byte order mark. `None`: not there, not readable, or far larger than the old app
/// ever made one.
pub(crate) fn read_small(file: &Path) -> Option<Vec<u8>> {
    use std::io::Read as _;
    const LIMIT: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    let file = std::fs::File::open(file).ok()?;
    file.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    if bytes.starts_with(b"\xEF\xBB\xBF") {
        bytes.drain(..3);
    }
    Some(bytes)
}

/// Takes over every part that was not taken yet. Returns the ones taken now.
pub fn run<S: KeyValueStore + ?Sized>(p: &Places<'_, S>) -> Vec<Part> {
    let mut done = match p.settings.get(TAKEN) {
        Some(Value::StrList(list)) => list,
        _ => Vec::new(),
    };
    let before = done.len();
    let mut now = Vec::new();
    for part in [
        Part::Look,
        Part::Choices,
        Part::Downloads,
        Part::Tracks,
        Part::Stops,
    ] {
        if done.iter().any(|d| d == part.name()) {
            continue;
        }
        let taken = match part {
            Part::Look => json(&p.old_home.join("support.json")).map(|t| look(p.settings, &t)),
            Part::Choices => old_choices(p).map(|t| choices(p, &t)),
            Part::Downloads => downloads(p.config, p.accounts),
            Part::Tracks => crate::old_app_tracks::take(p),
            Part::Stops => crate::old_app_stops::take(p, &mut done, seconds_now()),
        };
        match taken {
            None => {}
            Some(Ok(())) => {
                done.push(part.name().to_owned());
                now.push(part);
            }
            Some(Err(e)) => crate::crash::note_error(
                "old app not taken over",
                &format!("{}: {e}; tried again with the next start", part.name()),
            ),
        }
    }
    let mut noted = done.len() > before;
    // Not a part of its own: it only puts right what an earlier version took over.
    if done.iter().any(|d| d == Part::Choices.name())
        && !done.iter().any(|d| d == SUBTITLE_DEFAULT)
        && let Some(old) = old_choices(p)
    {
        match subtitle_default(p, &old) {
            Ok(()) => {
                done.push(SUBTITLE_DEFAULT.to_owned());
                noted = true;
            }
            Err(e) => crate::crash::note_error(
                "old app not taken over",
                &format!("{SUBTITLE_DEFAULT}: {e}; tried again with the next start"),
            ),
        }
    }
    if noted {
        crate::store::set_logged(p.settings, TAKEN, Value::StrList(done));
    }
    if let Err(e) = name_accounts(&p.config.join("downloads"), p.accounts) {
        crate::crash::note_error(
            "old downloads without their account",
            &format!("{e}; tried again with the next start"),
        );
    }
    now
}

/// Seconds since 1970.
fn seconds_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The old settings. The old app wrote them with the first change: signed in there and no such file, everything was as it came.
fn old_choices<S: KeyValueStore + ?Sized>(p: &Places<'_, S>) -> Option<serde_json::Value> {
    let file = p.old_home.join("wahlen.json");
    // The sign-ins are in the other folder.
    let signed_in = || {
        [
            "konten.json",
            "konten.emby.json",
            "konten.plex.json",
            "sitzung.json",
        ]
        .iter()
        .any(|name| p.config.join(name).is_file())
    };
    json(&file).or_else(|| (!file.exists() && signed_in()).then(|| serde_json::json!({})))
}

/// Sets `key` unless it has a value.
fn put<S: KeyValueStore + ?Sized>(store: &S, key: &str, value: Value) -> Result<(), StoreError> {
    if store.get(key).is_some() {
        return Ok(());
    }
    store.set(key, value)
}

// ---- The look ---------------------------------------------------------------------------------------------------------

fn look<S: KeyValueStore + ?Sized>(store: &S, table: &serde_json::Value) -> Result<(), StoreError> {
    let data = |key: &str| {
        let text = table.get(key)?.as_str()?;
        // The settings read Base64 data in this form.
        match swiftly_settings::store::value_from_json(&serde_json::json!({ "$data": text }))? {
            Value::Data(raw) => Some(raw),
            _ => None,
        }
    };
    let worn = LookSelection::decoded(data(look_key::SELECTION).as_deref());
    if worn != LookSelection::original() {
        put(store, look_key::SELECTION, Value::Data(worn.encoded()))?;
    }
    if let Some(owned) = data(look_key::OWNED)
        .and_then(|d| serde_json::from_slice::<Vec<String>>(&d).ok())
        .filter(|l| !l.is_empty())
    {
        put(store, look_key::OWNED, Value::StrList(owned))?;
    }
    for key in [support_key::USAGE, support_key::PROMPT_HISTORY] {
        if let Some(raw) = data(key)
            && serde_json::from_slice::<serde_json::Value>(&raw).is_ok_and(|j| j.is_object())
        {
            put(store, key, Value::Data(raw))?;
        }
    }
    Ok(())
}

// ---- The settings -----------------------------------------------------------------------------------------------------

/// The switches: the old name, the new name, the old app's default.
const SWITCHES: [(&str, &str, bool); 19] = [
    ("immerDirectPlay", keys::IMMER_DIRECT_PLAY.name, true),
    ("merklisteAn", keys::MERKLISTE_AN.name, true),
    ("gesehenVonAn", keys::GESEHEN_VON_AN.name, true),
    ("alphabetAn", keys::ALPHABET_AN.name, true),
    ("titelAlsLogo", keys::TITEL_ALS_LOGO.name, false),
    ("bildfuellend", keys::BILDFUELLEND.name, false),
    ("endzeitImPlayer", keys::ENDZEIT_IM_PLAYER.name, false),
    // The name of the same switch up to 1.0.9.
    ("restzeitAlsEnde", keys::ENDZEIT_IM_PLAYER.name, false),
    ("technikschild", keys::TECHNIKSCHILD.name, false),
    ("introAbspannAuto", keys::INTRO_ABSPANN_AUTO.name, false),
    ("downloadsAn", keys::DOWNLOADS_AN.name, false),
    ("nurUeberWLAN", keys::NUR_UEBER_WLAN.name, true),
    ("naechsteFolgeLaden", keys::NAECHSTE_FOLGE_LADEN.name, false),
    ("einstellungenSync", keys::EINSTELLUNGEN_SYNC.name, true),
    ("discordAnzeigen", keys::DISCORD_ANZEIGEN.name, false),
    (
        "discordHinweisGezeigt",
        keys::DISCORD_HINWEIS_GEZEIGT.name,
        false,
    ),
    ("genreChips", keys::GENRE_CHIPS.name, false),
    ("neuzugaengeGetrennt", keys::NEU_GETRENNT.name, true),
    ("fortschrittAufKacheln", keys::FORTSCHRITT.name, true),
];

/// The texts: the old name, the new name, the old app's default.
const TEXTS: [(&str, &str, &str); 3] = [
    ("tonSprache", keys::TON_SPRACHE.name, ""),
    ("untertitelSprache", keys::UT_SPRACHE.name, ""),
    ("pufferstufe", keys::PUFFERSTUFE.name, "normal"),
];

/// The lists: the old name, the new name.
const LISTS: [(&str, &str); 4] = [
    ("gesehenVonServer", keys::GESEHEN_VON_SERVER.name),
    ("startReihen", keys::START_REIHEN.name),
    ("startAus", keys::START_AUS.name),
    ("startGenres", keys::START_GENRES.name),
];

/// The old app's switch for automatic subtitles.
const OLD_AUTOMATIC: &str = "untertitelAutomatisch";

/// The keys the settings know the accounts of the old app under (`Account::account_key`). Its files say who was signed in;
/// without them it is who is signed in now.
fn came_along<S: KeyValueStore + ?Sized>(p: &Places<'_, S>) -> Vec<String> {
    use swiftly_accounts::{Account, AccountBundle, identity_of_address};
    let all = crate::legacy_import::old_bundles(&|name: &str| read_small(&p.config.join(name)));
    let old: Vec<String> = all
        .kinds()
        .into_iter()
        .filter_map(|kind| all.bundle(kind))
        .flat_map(AccountBundle::accounts)
        .map(Account::account_key)
        .collect();
    if old.is_empty() {
        let key =
            |(address, user): &(String, String)| format!("{}|{user}", identity_of_address(address));
        return p.accounts.iter().map(key).collect();
    }
    old
}

/// An earlier version of this app kept the old app's default "off" as if a person had chosen it, for every profile. It
/// becomes the default of those accounts on this device: nothing changes here, and the next change of another setting does not
/// carry it to the account. Whoever switched them off here loses nothing either: they stay off here, and the account knows it
/// already.
fn subtitle_default<S: KeyValueStore + ?Sized>(
    p: &Places<'_, S>,
    old: &serde_json::Value,
) -> Result<(), StoreError> {
    let store = p.settings;
    let key = keys::UT_AUTO.name;
    if old.get(OLD_AUTOMATIC).and_then(serde_json::Value::as_bool) == Some(true) {
        return Ok(());
    }
    let front = store
        .get_string(keys::PROFILE_IN_FRONT)
        .filter(|who| !who.is_empty());
    let (mut off, mut slots) = (Vec::new(), Vec::new());
    for who in came_along(p) {
        let parked = format!("{key}Parked|{who}");
        // Before a profile is noted, the value is the one of everybody who has none put aside.
        let here = match &front {
            Some(front) => *front == who,
            None => store.get(&parked).is_none(),
        };
        let slot = if here { key.to_owned() } else { parked };
        if store.get(&slot) == Some(Value::Bool(false)) {
            off.push(who);
            slots.push(slot);
        }
    }
    if off.is_empty() {
        return Ok(());
    }
    // First what applies then: a start that ends in between leaves them off.
    store.set(keys::UT_AUTO_AUS_FUER.name, Value::StrList(off))?;
    for slot in slots {
        store.remove(&slot)?;
    }
    Ok(())
}

fn choices<S: KeyValueStore + ?Sized>(
    p: &Places<'_, S>,
    old: &serde_json::Value,
) -> Result<(), StoreError> {
    let store = p.settings;
    let flag = |name: &str| old.get(name).and_then(serde_json::Value::as_bool);
    let number = |name: &str| old.get(name).and_then(serde_json::Value::as_i64);
    let amount = |name: &str| old.get(name).and_then(serde_json::Value::as_f64);
    let text = |name: &str| old.get(name).and_then(serde_json::Value::as_str);
    let table = |name: &str| {
        old.get(name)
            .and_then(serde_json::Value::as_object)
            .into_iter()
            .flatten()
    };

    // Off in the old app until switched on, on in this one: what applied there goes on. Off was how it came there and
    // nobody's choice, so it becomes the default of these accounts here, which the settings sync never sends. Only right from the old
    // app: every start of this one, since its first version, notes that the switch is settled, and from then on what applies
    // here counts. The note comes last, so that a start that could not write it is made up for.
    let note = keys::UT_AUTO_NACHGEZOGEN.name;
    if store.get(note).is_none() && store.get(keys::UT_SPRACHE.name).is_none() {
        if flag(OLD_AUTOMATIC).unwrap_or(false) {
            put(store, keys::UT_AUTO.name, Value::Bool(true))?;
        } else {
            put(
                store,
                keys::UT_AUTO_AUS_FUER.name,
                Value::StrList(came_along(p)),
            )?;
        }
        store.set(note, Value::Bool(true))?;
    }
    for (name, key, default) in SWITCHES {
        if let Some(on) = flag(name).filter(|on| *on != default) {
            put(store, key, Value::Bool(on))?;
        }
    }
    for (name, key, default) in TEXTS {
        if let Some(word) = text(name).filter(|w| *w != default) {
            put(store, key, Value::Str(word.to_owned()))?;
        }
    }
    for (name, key) in LISTS {
        let list = old
            .get(name)
            .and_then(|l| serde_json::from_value::<Vec<String>>(l.clone()).ok());
        if let Some(list) = list.filter(|l| !l.is_empty()) {
            put(store, key, Value::StrList(list))?;
        }
    }
    // The old app wrote its default of 30 s forward to the file as well, so that one is no choice.
    for (name, key, defaults) in [
        ("zurueckSekunden", keys::ZURUECK_SEK.name, &[10][..]),
        ("vorSekunden", keys::VOR_SEK.name, &[10, 30][..]),
    ] {
        if let Some(seconds) = number(name)
            && options::SKIP_SECONDS_LEVELS.contains(&seconds)
            && !defaults.contains(&seconds)
        {
            put(store, key, Value::Int(seconds))?;
        }
    }
    for (name, key) in [
        ("lautstaerke", keys::PLAYER_LAUTSTAERKE.name),
        ("lautstaerkeDavor", keys::PLAYER_LAUTSTAERKE_DAVOR.name),
    ] {
        if let Some(v) = amount(name).filter(|v| (0.0..1.0).contains(v)) {
            put(store, key, Value::Double(v))?;
        }
    }
    let limit = |n: Option<i64>| n.filter(|n| *n != 0 && options::BITRATE_LEVELS.contains(n));
    if let Some(n) = limit(number("bitratenGrenze")) {
        put(store, keys::BITRATEN_GRENZE.name, Value::Int(n))?;
    }
    // A choice of its own since 1.0.5; before, only "off" was one.
    let next = flag("naechsteAutomatischGewaehlt")
        .or_else(|| flag("naechsteAutomatisch").filter(|automatic| !automatic));
    if let Some(on) = next {
        put(store, keys::NAECHSTE_AUTO.name, Value::Bool(on))?;
    }
    if let Some(raw) = old
        .get("utAussehen")
        .and_then(|l| serde_json::to_vec(l).ok())
    {
        let look = SubtitleLook::read(Some(&raw));
        if !look.is_standard() {
            put(store, keys::UT_AUSSEHEN.name, Value::Data(look.encoded()))?;
        }
    }
    if let Some(factor) = amount("oberflaeche").filter(|f| f.is_finite()) {
        let away = |level: &i64| ((*level as f64) - factor * 100.0).abs();
        let nearest = options::UI_SCALE_LEVELS
            .into_iter()
            .min_by(|a, b| away(a).total_cmp(&away(b)));
        if let Some(size) = nearest.filter(|size| *size != 100) {
            put(store, keys::OBERFLAECHE_GROESSE.name, Value::Int(size))?;
        }
    }

    // What was chosen for one server. An unset slot follows the choice for all servers, so a value equal to that one is not
    // worth a slot, but a different one is, also when it is the default.
    let settings = Settings::new(Borrowed(store));
    for (server, own) in table("wiedergabeJeServer") {
        let slot = |name: &str| swiftly_settings::server_key(name, server);
        if let Some(on) = own
            .get("immerDirectPlay")
            .and_then(serde_json::Value::as_bool)
            && on != settings.get(&keys::IMMER_DIRECT_PLAY)
        {
            put(store, &slot(keys::IMMER_DIRECT_PLAY.name), Value::Bool(on))?;
        }
        if let Some(n) = own
            .get("bitratenGrenze")
            .and_then(serde_json::Value::as_i64)
            && options::BITRATE_LEVELS.contains(&n)
            && n != settings.get(&keys::BITRATEN_GRENZE)
        {
            put(store, &slot(keys::BITRATEN_GRENZE.name), Value::Int(n))?;
        }
    }
    for (server, rows) in table("startBibliothekenJeServer") {
        let rows = StartLibraries::read(rows.as_str().map(str::as_bytes));
        if let Some(data) = StartLibraries::data(&rows).filter(|_| !rows.is_empty()) {
            let key = swiftly_settings::server_key(keys::START_BIBLIOTHEKEN.name, server);
            put(store, &key, Value::Data(data))?;
        }
    }
    lists(p, old);
    Ok(())
}

/// Sort order, filter, the kind of the watchlist and the recent searches.
fn lists<S: KeyValueStore + ?Sized>(p: &Places<'_, S>, old: &serde_json::Value) {
    use swiftly_library::search_history::{KEY, key_for};
    let keep = |key: &str, value: &str| {
        if p.lists.get(key).is_none() {
            p.lists.set(key, value);
        }
    };
    let entry = |table: &str, name: &str| {
        old.get(table)
            .and_then(|t| t.get(name))
            .and_then(serde_json::Value::as_str)
    };
    for (place, name) in [
        ("filme", "movies"),
        ("serien", "tvshows"),
        ("merkliste", "merkliste"),
    ] {
        if let Some(order) = entry("sortierungJeOrt", place)
            .and_then(swiftly_library::library_filter::Sorting::from_raw)
        {
            keep(&format!("sortierung.{name}"), order.raw_value());
        }
        if let Some(filter) = entry("filterJeOrt", place).and_then(LibraryFilter::from_raw) {
            keep(&format!("filter.{name}"), filter.raw_value());
        }
    }
    if let Some(art) = old
        .get("merkgattung")
        .and_then(serde_json::Value::as_str)
        .and_then(RememberGenre::from_raw)
        .and_then(RememberGenre::art)
    {
        keep("gattung.merkliste", art);
    }
    if let Some(words) = old
        .get("suchverlauf")
        .and_then(serde_json::Value::as_str)
        .filter(|w| !w.is_empty())
    {
        keep(KEY, words);
    }
    for (server, user) in p.accounts {
        // The old app wrote the address in small letters and without a slash at the end.
        let address = server.to_lowercase();
        let account = format!("{}|{user}", address.trim_end_matches('/'));
        if let Some(words) =
            entry("suchverlaufJeKonto", &key_for(Some(&account))).filter(|w| !w.is_empty())
        {
            keep(&key_for(Some(&format!("{server}|{user}"))), words);
        }
    }
}

/// A store for as long as it is borrowed.
struct Borrowed<'a, S: ?Sized>(&'a S);

impl<S: KeyValueStore + ?Sized> KeyValueStore for Borrowed<'_, S> {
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
    fn is_unreadable(&self, key: &str) -> bool {
        self.0.is_unreadable(key)
    }
}

// ---- The downloads ----------------------------------------------------------------------------------------------------

/// The finished downloads. The old app's files stay: the new folder gets a second name for the same file (a hard link), which
/// takes no space. Unfinished ones are left out, the new app cannot continue them. `None`: no list, or a damaged one.
fn downloads(config: &Path, accounts: &[(String, String)]) -> Option<Result<(), StoreError>> {
    let bytes = std::fs::read(config.join("downloads.json")).ok()?;
    let old = load_list(Some(&bytes));
    if old.items.is_empty() && old.broken.is_some() {
        return None;
    }
    Some(take_downloads(config, old.items, accounts).map_err(StoreError::Io))
}

fn take_downloads(
    config: &Path,
    old: Vec<DownloadItem>,
    accounts: &[(String, String)],
) -> std::io::Result<()> {
    // With the slash: the old folder, not the word of the Downloads page.
    let (from, to) = (config.join("Downloads/"), config.join("downloads"));
    let ready: Vec<DownloadItem> = old
        .into_iter()
        .filter(|i| i.state == DownloadState::Done && from.join(i.file_name()).is_file())
        .collect();
    if ready.is_empty() {
        return Ok(());
    }
    std::fs::create_dir_all(&to)?;
    // Where upper and lower case are the same (Windows) both names are one folder.
    let one_folder = from.canonicalize()? == to.canonicalize()?;
    let mut all = crate::live_downloads::read_list(&to);
    let before = all.len();
    for old in ready {
        let mut item = old.clone();
        if let Some(key) = key_for(&old.account, accounts) {
            item.account = key;
        }
        let there = |account: &str| all.iter().any(|i| i.account == account && i.id == old.id);
        if there(&old.account) || there(&item.account) {
            continue;
        }
        // In one folder a file whose name stays is where it belongs.
        if (one_folder && item.account == old.account) || link_title(&from, &to, &old, &item)? {
            all.push(item);
        }
    }
    if all.len() == before {
        return Ok(());
    }
    write_list(&to, &all)
}

/// Gives the finished downloads that are listed under a user id alone their account. The marker [`TAKEN`] does not count
/// here: whoever has it may have such entries. Files only get a second name, and the list is written last, so a start that
/// was cut off is simply repeated. Without exactly one account for the user id the entry waits as it is.
fn name_accounts(folder: &Path, accounts: &[(String, String)]) -> std::io::Result<()> {
    if !folder.join("liste.json").is_file() {
        return Ok(());
    }
    let all = crate::live_downloads::read_list(folder);
    let mut named: Vec<DownloadItem> = Vec::with_capacity(all.len());
    let mut changed = false;
    for old in &all {
        let key = key_for(&old.account, accounts)
            .filter(|_| old.state == DownloadState::Done && folder.join(old.file_name()).is_file());
        let Some(key) = key else {
            named.push(old.clone());
            continue;
        };
        // Loaded again under the account since: that one counts. Kept, this entry would come back once that one is removed.
        if all
            .iter()
            .chain(&named)
            .any(|i| i.account == key && i.id == old.id)
        {
            changed = true;
            continue;
        }
        let mut item = old.clone();
        item.account = key;
        if link_title(folder, folder, old, &item)? {
            named.push(item);
            changed = true;
        } else {
            named.push(old.clone());
        }
    }
    if changed {
        write_list(folder, &named)?;
    }
    Ok(())
}

/// The key this app files downloads under (`AccountRef::key`) for a user id of the old app. Only if exactly one signed-in
/// account has that id: which server a title is from is not guessed.
pub(crate) fn key_for(user: &str, accounts: &[(String, String)]) -> Option<String> {
    let mut keys: Vec<String> = accounts
        .iter()
        .filter(|(_, id)| id == user)
        .map(|(server, id)| format!("{server}|{id}"))
        .collect();
    keys.sort();
    keys.dedup();
    if keys.len() == 1 { keys.pop() } else { None }
}

fn write_list(folder: &Path, all: &[DownloadItem]) -> std::io::Result<()> {
    swiftly_atomic::write(&folder.join("liste.json"), &encode_list(all)?)
}

/// The files of `old` in `from` get the names of `new` in `to`; the old names stay. `false`: another film has that name
/// already, and it stays.
fn link_title(
    from: &Path,
    to: &Path,
    old: &DownloadItem,
    new: &DownloadItem,
) -> std::io::Result<bool> {
    let (film, name) = (from.join(old.file_name()), to.join(new.file_name()));
    link(&film, &name)?;
    if std::fs::metadata(&film)?.len() != std::fs::metadata(&name)?.len() {
        return Ok(false);
    }
    // The pictures and the subtitles are no reason to leave the title behind.
    let mut pictures = vec![old.id.clone()];
    if let Some(series) = &old.series_identifier {
        pictures.extend([series.clone(), format!("{series}-kopf")]);
    }
    for id in pictures {
        let _ = link(
            &from.join(DownloadItem::image_name(&old.account, &id)),
            &to.join(DownloadItem::image_name(&new.account, &id)),
        );
    }
    let _ = link_folder(
        &from.join(old.subtitle_folder_name()),
        &to.join(new.subtitle_folder_name()),
    );
    Ok(true)
}

/// A second name `to` for the file `from`. A file that is there stays.
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(from, to) {
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
        other => other,
    }
}

fn link_folder(from: &Path, to: &Path) -> std::io::Result<()> {
    let entries = std::fs::read_dir(from)?;
    std::fs::create_dir_all(to)?;
    for entry in entries {
        let name = entry?.file_name();
        link(&from.join(&name), &to.join(&name))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use swiftly_library::MemoryKeyValue;
    use swiftly_settings::{JsonFileStore, MemoryStore};

    fn go<S: KeyValueStore>(dir: &Path, settings: &S, lists: &MemoryKeyValue) -> Vec<Part> {
        run(&Places {
            old_home: dir,
            config: dir,
            tracks: &dir.join("none.plist"),
            settings,
            lists,
            accounts: &[("https://Jf.example/".into(), "u1".into())],
        })
    }
    fn b64(json: &str) -> serde_json::Value {
        let v = swiftly_settings::store::value_to_json(&Value::Data(json.into())).unwrap();
        v["$data"].clone()
    }

    #[test]
    fn a_choice_made_here_wins_and_old_defaults_are_not_choices() {
        let dir = TestDir::new("swiftly-old-choices");
        let old = r#"{"immerDirectPlay":true,"titelAlsLogo":true,"alphabetAn":false,"vorSekunden":30,
            "zurueckSekunden":15,"oberflaeche":1.0,"bitratenGrenze":7,"naechsteAutomatisch":false,
            "lautstaerke":1,"restzeitAlsEnde":true,"startReihen":[],"pufferstufe":"schlecht",
            "wiedergabeJeServer":{"https://a.example":{"immerDirectPlay":true,"bitratenGrenze":20}},
            "startBibliothekenJeServer":{"https://a.example":"[{\"id\":\"f1\"}]","https://b.example":"?"}}"#;
        std::fs::write(dir.join("wahlen.json"), old).unwrap();
        let store = MemoryStore::new();
        store.set("titelAlsLogo", Value::Bool(false)).unwrap();
        assert_eq!(
            go(&dir, &store, &MemoryKeyValue::default()),
            [Part::Choices]
        );
        let mut keys = store.keys();
        keys.retain(|k| k != TAKEN);
        assert_eq!(
            keys,
            [
                "alphabetAn",
                "bitratenGrenze|https://a.example",
                "endzeitImPlayer",
                "naechsteAuto",
                "pufferstufe",
                "startBibliotheken|https://a.example",
                "titelAlsLogo",
                "utAutoAusFuer",
                "utAutoNachgezogen",
                "zurueckSek",
            ]
        );
        assert_eq!(store.get_bool("titelAlsLogo"), Some(false));
        assert_eq!(store.get_bool("naechsteAuto"), Some(false));
        assert_eq!(store.get_int("zurueckSek"), Some(15));
        let raw = store.get_data("startBibliotheken|https://a.example");
        assert_eq!(StartLibraries::read(raw.as_deref()).len(), 1);
    }

    /// Settings that cannot write the note about the subtitles.
    struct NoNote(MemoryStore);

    impl KeyValueStore for NoNote {
        fn get(&self, key: &str) -> Option<Value> {
            self.0.get(key)
        }
        fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
            if key == keys::UT_AUTO_NACHGEZOGEN.name {
                return Err(StoreError::Io(std::io::Error::other("full")));
            }
            self.0.set(key, value)
        }
        fn remove(&self, key: &str) -> Result<(), StoreError> {
            self.0.remove(key)
        }
        fn keys(&self) -> Vec<String> {
            self.0.keys()
        }
    }

    #[test]
    fn subtitles_stay_off_when_the_first_start_could_not_finish() {
        let dir = TestDir::new("swiftly-old-subtitles");
        std::fs::write(dir.join("wahlen.json"), r#"{"untertitelSprache":"ger"}"#).unwrap();
        let lists = MemoryKeyValue::default();
        // The rest of that start notes it itself, or cannot either.
        for noted in [true, false] {
            let half = NoNote(MemoryStore::new());
            assert!(go(&dir, &half, &lists).is_empty());
            let settings = Settings::new(half.0);
            if noted {
                settings.migrate_subtitle_auto().unwrap();
            }
            assert_eq!(go(&dir, settings.store(), &lists), [Part::Choices]);
            assert!(!settings.migrate_subtitle_auto().unwrap(), "{noted}");
            assert_eq!(settings.get(&keys::UT_SPRACHE), "ger");
        }
    }

    /// What the settings sync would send, and whether subtitles come by themselves.
    fn sent_and_shown(store: MemoryStore) -> (Option<String>, bool) {
        let sent = swiftly_vm::synced_values(&store, "")
            .into_iter()
            .find_map(|(name, text)| (name == "utAuto").then_some(text));
        (sent, Settings::new(store).get(&keys::UT_AUTO))
    }

    #[test]
    fn the_default_of_the_old_app_is_not_sent_to_the_account_and_a_choice_is() {
        let lists = MemoryKeyValue::default();
        for (old, sent, on) in [
            ("{}", None, false),
            (r#"{"untertitelAutomatisch":false}"#, None, false),
            (r#"{"untertitelAutomatisch":true}"#, Some("true"), true),
        ] {
            let dir = TestDir::new("swiftly-old-subtitle-default");
            std::fs::write(dir.join("wahlen.json"), old).unwrap();
            let store = MemoryStore::new();
            go(&dir, &store, &lists);
            assert_eq!(
                sent_and_shown(store),
                (sent.map(str::to_owned), on),
                "{old}"
            );
        }
        // Switched off here afterwards, that is a choice.
        let dir = TestDir::new("swiftly-old-subtitle-choice");
        std::fs::write(dir.join("wahlen.json"), "{}").unwrap();
        let store = MemoryStore::new();
        go(&dir, &store, &lists);
        for on in [true, false] {
            store.set("utAuto", Value::Bool(on)).unwrap();
            go(&dir, &store, &lists);
        }
        assert_eq!(sent_and_shown(store), (Some("false".into()), false));
    }

    #[test]
    fn a_default_an_earlier_version_kept_as_a_choice_is_put_right_once() {
        let dir = TestDir::new("swiftly-old-subtitle-repair");
        std::fs::write(dir.join("wahlen.json"), "{}").unwrap();
        let lists = MemoryKeyValue::default();
        let two = [("a".to_owned(), "u1".to_owned()), ("a".into(), "u2".into())];
        let start = |store: &MemoryStore| {
            run(&Places {
                old_home: &dir,
                config: &dir,
                tracks: &dir.join("none.plist"),
                settings: store,
                lists: &lists,
                accounts: &two,
            })
        };
        let in_front =
            |store: &MemoryStore, who: &str| swiftly_vm::scope_profile_slots(store, "", who);
        let earlier = || {
            let store = MemoryStore::new();
            let taken = Value::StrList(vec!["choices".into()]);
            store.set(TAKEN, taken).unwrap();
            store.set("utAutoNachgezogen", Value::Bool(true)).unwrap();
            store.set("utAuto", Value::Bool(false)).unwrap();
            in_front(&store, "a|u1");
            store
        };
        let store = earlier();
        store.set("utAutoParked|a|u2", Value::Bool(false)).unwrap();
        assert!(start(&store).is_empty());
        for who in ["a|u2", "a|u1"] {
            in_front(&store, who);
            assert_eq!(store.get("utAuto"), None, "{who}");
            assert!(!swiftly_settings::automatic_subtitles(&store), "{who}");
        }
        // Somebody who signs in later has them on.
        in_front(&store, "a|u3");
        assert!(swiftly_settings::automatic_subtitles(&store));
        in_front(&store, "a|u1");
        // What is chosen from then on stays.
        store.set("utAuto", Value::Bool(false)).unwrap();
        start(&store);
        assert_eq!(sent_and_shown(store), (Some("false".into()), false));

        // The other profile has no value: they are on there and stay on.
        let store = earlier();
        start(&store);
        assert_eq!(store.get("utAuto"), None);
        assert!(!swiftly_settings::automatic_subtitles(&store));
        in_front(&store, "a|u2");
        assert_eq!(sent_and_shown(store), (None, true));
    }

    /// The old files say who came along: a person who signed in here since does not get what applied in the old app.
    #[test]
    fn the_subtitle_default_is_for_the_accounts_of_the_old_app_alone() {
        let dir = TestDir::new("swiftly-old-subtitle-accounts");
        std::fs::write(dir.join("wahlen.json"), "{}").unwrap();
        std::fs::write(
            dir.join("konten.json"),
            r#"{"konten":[{"accessToken":"made-up","userID":"u1","userName":"anna","serverURL":"https://A.example/"}],"aktiveKennung":"u1"}"#,
        )
        .unwrap();
        let store = MemoryStore::new();
        run(&Places {
            old_home: &dir,
            config: &dir,
            tracks: &dir.join("none.plist"),
            settings: &store,
            lists: &MemoryKeyValue::default(),
            accounts: &[
                ("https://A.example/".into(), "u1".into()),
                ("https://a.example".into(), "u2".into()),
            ],
        });
        for (who, on) in [
            ("https://a.example|u1", false),
            ("https://a.example|u2", true),
        ] {
            swiftly_vm::scope_profile_slots(&store, "", who);
            assert_eq!(swiftly_settings::automatic_subtitles(&store), on, "{who}");
            assert_eq!(store.get("utAuto"), None, "no choice of anybody's");
        }
    }

    #[test]
    fn the_look_comes_along_after_the_sign_ins_did_and_never_twice() {
        let dir = TestDir::new("swiftly-old-look");
        std::fs::write(dir.join(crate::legacy_import::MARKER), "imported").unwrap();
        let table = serde_json::json!({
            "look.selection": b64(r#"{"look":"sunset"}"#), "look.owned": b64(r#"["sunset"]"#),
            "support.usage": b64("7"), "support.status": b64(r#"{"kind":"none"}"#),
        });
        std::fs::write(dir.join("support.json"), table.to_string()).unwrap();
        let (store, lists) = (MemoryStore::new(), MemoryKeyValue::default());
        assert_eq!(go(&dir, &store, &lists), [Part::Look]);
        let worn = LookSelection::decoded(store.get_data("look.selection").as_deref());
        assert_eq!(worn.look_id, "sunset");
        assert!(store.get("support.usage").is_none(), "not its form");
        assert!(store.get("support.status").is_none(), "comes from the key");
        store.remove("look.selection").unwrap();
        assert!(go(&dir, &store, &lists).is_empty());
        assert!(store.get("look.selection").is_none());

        let own = MemoryStore::new();
        let mine = LookSelection::of("winter").encoded();
        own.set("look.selection", Value::Data(mine.clone()))
            .unwrap();
        go(&dir, &own, &lists);
        assert_eq!(own.get_data("look.selection"), Some(mine));
    }

    #[test]
    fn nothing_damaged_or_unsaved_counts_as_taken() {
        let dir = TestDir::new("swiftly-old-damaged");
        let lists = MemoryKeyValue::default();
        for name in ["wahlen.json", "support.json", "downloads.json"] {
            std::fs::write(dir.join(name), "{\"a\":").unwrap();
        }
        let store = MemoryStore::new();
        assert!(go(&dir, &store, &lists).is_empty());
        assert!(store.keys().is_empty());

        // A folder in the place of the settings file: nothing can be written. Later it can.
        std::fs::write(dir.join("wahlen.json"), r#"{"titelAlsLogo":true}"#).unwrap();
        let file = dir.join("settings.json");
        let full = JsonFileStore::open(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        assert!(go(&dir, &full, &lists).is_empty());
        std::fs::remove_dir(&file).unwrap();
        let next = JsonFileStore::open(&file).unwrap();
        assert_eq!(go(&dir, &next, &lists), [Part::Choices]);
        assert_eq!(next.get_bool("titelAlsLogo"), Some(true));
    }

    #[test]
    fn the_searches_find_the_account_whatever_way_its_address_is_written() {
        let dir = TestDir::new("swiftly-old-searches");
        let old = r#"{"suchverlauf":"alt","suchverlaufJeKonto":{"letzteSuchen.https://jf.example|u1":"neu"},
            "sortierungJeOrt":{"filme":"bewertung","serien":"?"},"merkgattung":"serien"}"#;
        std::fs::write(dir.join("wahlen.json"), old).unwrap();
        let lists = MemoryKeyValue::default();
        lists.set("sortierung.movies", "name");
        go(&dir, &MemoryStore::new(), &lists);
        let get = |k: &str| lists.get(k).unwrap_or_default();
        assert_eq!(get("letzteSuchen"), "alt");
        assert_eq!(get("letzteSuchen.https://Jf.example/|u1"), "neu");
        assert_eq!(get("sortierung.movies"), "name");
        assert_eq!(get("sortierung.tvshows"), "");
        assert_eq!(get("gattung.merkliste"), "tvshows");
    }

    #[test]
    fn only_finished_downloads_with_their_file_join_the_new_list() {
        use swiftly_downloads::Art;
        let dir = TestDir::new("swiftly-old-downloads");
        let item = |id: &str, state| {
            let mut i = DownloadItem::new(id, "u1", Art::Film, id, 1, 1.0);
            i.container = Some("mkv".into());
            i.state = state;
            i
        };
        let old = [
            item("done", DownloadState::Done),
            item("gone", DownloadState::Done),
            item("half", DownloadState::Halted),
            item("both", DownloadState::Done),
        ];
        let from = dir.join("Downloads");
        std::fs::create_dir(&from).unwrap();
        for i in old.iter().filter(|i| i.id != "gone") {
            std::fs::write(from.join(i.file_name()), b"x").unwrap();
        }
        std::fs::write(dir.join("downloads.json"), encode_list(&old).unwrap()).unwrap();
        let to = dir.join("downloads");
        std::fs::create_dir_all(&to).unwrap();
        let mut mine = item("both", DownloadState::Done);
        mine.title = "mine".into();
        mine.account = KEY.into();
        std::fs::write(to.join("liste.json"), encode_list(&[mine]).unwrap()).unwrap();

        let (store, lists) = (MemoryStore::new(), MemoryKeyValue::default());
        assert_eq!(go(&dir, &store, &lists), [Part::Downloads]);
        let now = crate::live_downloads::read_list(&to);
        let titles: Vec<&str> = now.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["mine", "done"]);
        assert!(now.iter().all(|i| i.account == KEY));
        assert!(to.join(now[1].file_name()).is_file());
        assert!(from.join(old[0].file_name()).is_file(), "the old one stays");
        std::fs::remove_file(to.join("liste.json")).unwrap();
        assert!(go(&dir, &store, &lists).is_empty());
        assert!(!to.join("liste.json").exists(), "never twice");
    }

    /// `AccountRef::key` of the account [`go`] is signed in with.
    const KEY: &str = "https://Jf.example/|u1";

    fn episode(account: &str) -> DownloadItem {
        let mut i = DownloadItem::new("e1", account, swiftly_downloads::Art::Episode, "e1", 3, 1.0);
        i.container = Some("mkv".into());
        i.series_identifier = Some("s1".into());
        i.state = DownloadState::Done;
        i
    }

    /// The episode `i` with its pictures and a subtitle in `folder`; returns the names.
    fn lay(folder: &Path, i: &DownloadItem) -> Vec<String> {
        let subtitles = i.subtitle_folder_name();
        std::fs::create_dir_all(folder.join(&subtitles)).unwrap();
        let names = vec![
            i.file_name(),
            DownloadItem::image_name(&i.account, "e1"),
            DownloadItem::image_name(&i.account, "s1"),
            DownloadItem::image_name(&i.account, "s1-kopf"),
            format!("{subtitles}/2.srt"),
        ];
        for (n, name) in names.iter().enumerate() {
            std::fs::write(folder.join(name), format!("{n:03}")).unwrap();
        }
        names
    }

    fn read(folder: &Path, names: &[String]) -> Vec<String> {
        names
            .iter()
            .map(|n| std::fs::read_to_string(folder.join(n)).unwrap_or_default())
            .collect()
    }

    fn list(folder: &Path) -> Vec<(String, String)> {
        crate::live_downloads::read_list(folder)
            .into_iter()
            .map(|i| (i.account, i.id))
            .collect()
    }

    fn put_list(folder: &Path, all: &[DownloadItem]) {
        std::fs::create_dir_all(folder).unwrap();
        std::fs::write(folder.join("liste.json"), encode_list(all).unwrap()).unwrap();
    }

    fn taken() -> MemoryStore {
        let store = MemoryStore::new();
        let all = ["look", "choices", "downloads"].map(String::from).to_vec();
        store.set(TAKEN, Value::StrList(all)).unwrap();
        store
    }

    #[test]
    fn downloads_taken_under_the_user_id_alone_get_their_account_later() {
        let dir = TestDir::new("swiftly-old-named-later");
        let (to, lists, store) = (dir.join("downloads"), MemoryKeyValue::default(), taken());
        let (old, new) = (episode("u1"), episode(KEY));
        let names = lay(&to, &old);
        let was = read(&to, &names);
        put_list(&to, std::slice::from_ref(&old));
        // Two starts: the second finds nothing left to do.
        for _ in 0..2 {
            assert!(go(&dir, &store, &lists).is_empty());
            assert_eq!(list(&to), [(KEY.to_owned(), "e1".to_owned())]);
            let other = TestDir::new("swiftly-old-named-later-names");
            assert_eq!(read(&to, &lay(&other, &new)), was, "under the new names");
            assert_eq!(read(&to, &names), was, "and still under the old ones");
        }
        // Removed by the person: it does not come back.
        put_list(&to, &[]);
        go(&dir, &store, &lists);
        assert!(list(&to).is_empty());
    }

    #[test]
    fn a_start_that_was_cut_off_before_the_list_is_repeated() {
        let dir = TestDir::new("swiftly-old-cut-off");
        let to = dir.join("downloads");
        let (old, new) = (episode("u1"), episode(KEY));
        let names = lay(&to, &old);
        put_list(&to, std::slice::from_ref(&old));
        std::fs::hard_link(to.join(old.file_name()), to.join(new.file_name())).unwrap();
        go(&dir, &taken(), &MemoryKeyValue::default());
        assert_eq!(list(&to), [(KEY.to_owned(), "e1".to_owned())]);
        assert_eq!(read(&to, &names)[0], "000");
        let picture = DownloadItem::image_name(KEY, "e1");
        assert!(to.join(picture).is_file(), "the rest came after");
    }

    #[test]
    fn a_user_id_with_no_account_or_with_two_is_not_guessed() {
        let two = [
            ("https://a.example".to_owned(), "u1".to_owned()),
            ("https://b.example".to_owned(), "u1".to_owned()),
        ];
        for accounts in [&two[..], &[]] {
            let dir = TestDir::new("swiftly-old-ambiguous");
            let (from, to) = (dir.join("Downloads"), dir.join("downloads"));
            let old = episode("u1");
            let names = lay(&from, &old);
            let was = read(&from, &names);
            let raw = encode_list(std::slice::from_ref(&old)).unwrap();
            std::fs::write(dir.join("downloads.json"), raw).unwrap();
            let (store, lists) = (MemoryStore::new(), MemoryKeyValue::default());
            let start = |accounts: &[(String, String)]| {
                run(&Places {
                    old_home: &dir,
                    config: &dir,
                    tracks: &dir.join("none.plist"),
                    settings: &store,
                    lists: &lists,
                    accounts,
                })
            };
            for _ in 0..2 {
                start(accounts);
                assert_eq!(list(&to), [("u1".to_owned(), "e1".to_owned())]);
                assert_eq!(read(&from, &names), was);
            }
            // As soon as one account is left for it, it belongs there.
            start(&two[1..]);
            assert_eq!(
                list(&to),
                [("https://b.example|u1".to_owned(), "e1".to_owned())]
            );
            assert_eq!(read(&from, &names), was);
        }
    }

    #[test]
    fn another_file_with_the_new_name_is_never_replaced() {
        let dir = TestDir::new("swiftly-old-in-the-way");
        let to = dir.join("downloads");
        let (old, new) = (episode("u1"), episode(KEY));
        lay(&to, &old);
        put_list(&to, std::slice::from_ref(&old));
        std::fs::write(to.join(new.file_name()), "another film").unwrap();
        go(&dir, &taken(), &MemoryKeyValue::default());
        assert_eq!(list(&to), [("u1".to_owned(), "e1".to_owned())]);
        let text = |i: &DownloadItem| std::fs::read_to_string(to.join(i.file_name())).unwrap();
        assert_eq!(
            (text(&old), text(&new)),
            ("000".into(), "another film".into())
        );

        // Loaded again under the account: one entry stays, both files too.
        put_list(&to, &[old.clone(), new.clone()]);
        go(&dir, &taken(), &MemoryKeyValue::default());
        assert_eq!(list(&to), [(KEY.to_owned(), "e1".to_owned())]);
        assert_eq!(
            (text(&old), text(&new)),
            ("000".into(), "another film".into())
        );
    }

    /// Windows: `Downloads` and `downloads` are one folder. A link stands in for it here.
    #[cfg(unix)]
    #[test]
    fn in_one_folder_the_files_get_the_new_names_next_to_the_old_ones() {
        let dir = TestDir::new("swiftly-old-one-folder");
        let to = dir.join("downloads");
        let (old, new) = (episode("u1"), episode(KEY));
        let names = lay(&to, &old);
        let was = read(&to, &names);
        // On a disk that ignores case the folder is there under both names already.
        if !dir.join("Downloads").exists() {
            std::os::unix::fs::symlink(&to, dir.join("Downloads")).unwrap();
        }
        let raw = encode_list(std::slice::from_ref(&old)).unwrap();
        std::fs::write(dir.join("downloads.json"), raw).unwrap();
        let taken = go(&dir, &MemoryStore::new(), &MemoryKeyValue::default());
        assert_eq!(taken, [Part::Downloads]);
        assert_eq!(list(&to), [(KEY.to_owned(), "e1".to_owned())]);
        assert!(to.join(new.file_name()).is_file());
        assert_eq!(read(&to, &names), was);
    }
}
