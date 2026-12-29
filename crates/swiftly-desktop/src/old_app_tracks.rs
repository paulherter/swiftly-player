//! The sound and the subtitles picked per series in the old Linux and Windows app (up to 1.0.9).
//!
//! It kept them with Foundation's `UserDefaults(suiteName: "de.paulherter.swiftly")`: a property list beside its own folder on
//! Linux (`$XDG_CONFIG_HOME`, else `~/.config`), in `%LOCALAPPDATA%` on Windows. The tables `utJeTitel` and `tonJeTitel` hold
//! what this app holds under the same names, but by the id of the series alone: a pick counted for every account of the old
//! app. So each of those accounts that is signed in here gets it, and nobody else.
//!
//! The old picks stay in a place of their own ([`place`]) and only fill in where this app knows no pick ([`fill`]). A pick
//! made here or on another device always goes before them, whenever it arrives, and the settings sync never sees them: they
//! are no change of this person's, and must not reach the server as one.

use crate::old_app_plist::{Node, read};
use crate::old_app_settings::{Places, read_small};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use swiftly_accounts::{AccountBundle, identity_of_address};
use swiftly_jellyfin::ServerKind;
use swiftly_playback::track_rule::{AUDIO_KEY, SUBTITLE_KEY, title_key};
use swiftly_settings::{KeyValueStore, StoreError, Value};

/// The name of the old file.
pub(crate) const FILE: &str = "de.paulherter.swiftly.plist";

/// Where the old picks of the table `key` are kept.
fn place(key: &str) -> String {
    format!("oldAppTracks.{key}")
}

/// Adds the old picks to `all`, the picks of this app under `key`, for the titles that have none there.
pub(crate) fn fill<S: KeyValueStore + ?Sized>(
    store: &S,
    key: &str,
    all: &mut HashMap<String, String>,
) {
    let Some(Value::StrMap(old)) = store.get(&place(key)) else {
        return;
    };
    for (title, pick) in old {
        // Another device may have sent the pick under the id alone; it counts for every account.
        let known = title
            .rsplit_once('|')
            .is_some_and(|(_, id)| all.contains_key(id));
        if !known {
            all.entry(title).or_insert(pick);
        }
    }
}

/// An account of the old app.
struct Old {
    /// Its server.
    server: String,
    /// The server counts its titles from one, so another server has the same ids.
    counts: bool,
    /// The key of the same account here (`AccountRef::key`), if it is signed in.
    here: Option<String>,
}

fn old_accounts(config: &Path, signed_in: &[(String, String)]) -> Vec<Old> {
    let all = crate::legacy_import::old_bundles(&|name: &str| read_small(&config.join(name)));
    all.kinds()
        .into_iter()
        .filter_map(|kind| all.bundle(kind))
        .flat_map(AccountBundle::accounts)
        .map(|account| {
            let session = &account.session;
            let server = identity_of_address(&session.server_url);
            let here = signed_in
                .iter()
                .find(|(address, user)| {
                    *user == session.user_id && identity_of_address(address) == server
                })
                .map(|(address, user)| format!("{address}|{user}"));
            Old {
                server,
                counts: matches!(session.kind, ServerKind::Emby | ServerKind::Plex),
                here,
            }
        })
        .collect()
}

/// Takes the old picks over. `None`: no file, an unreadable one, or an account of the old app is not signed in here (yet).
pub(crate) fn take<S: KeyValueStore + ?Sized>(p: &Places<'_, S>) -> Option<Result<(), StoreError>> {
    let file = read(&read_small(p.tracks)?)?;
    let accounts = old_accounts(p.config, p.accounts);
    if accounts.is_empty() {
        return None;
    }
    for key in [SUBTITLE_KEY, AUDIO_KEY] {
        if let Err(e) = take_table(p.settings, key, file.get(key), &accounts) {
            return Some(Err(e));
        }
    }
    accounts.iter().all(|a| a.here.is_some()).then_some(Ok(()))
}

fn take_table<S: KeyValueStore + ?Sized>(
    store: &S,
    key: &str,
    table: Option<&Node>,
    accounts: &[Old],
) -> Result<(), StoreError> {
    let Some(Node::Table(picks)) = table else {
        return Ok(());
    };
    let before = match store.get(&place(key)) {
        Some(Value::StrMap(all)) => all,
        _ => BTreeMap::new(),
    };
    let mut all = before.clone();
    for (id, pick) in picks {
        let Node::Text(pick) = pick else {
            continue;
        };
        // Jellyfin's ids are 32 characters long and name one title everywhere.
        let counted = id.len() < 32;
        let theirs: Vec<&Old> = accounts.iter().filter(|a| a.counts == counted).collect();
        // The same number on two servers is not the same title: which one was meant is not guessed.
        if counted && theirs.iter().any(|a| a.server != theirs[0].server) {
            continue;
        }
        for account in theirs.iter().filter_map(|a| a.here.as_deref()) {
            all.insert(title_key(None, id, Some(account)), pick.clone());
        }
    }
    if all == before {
        return Ok(());
    }
    store.set(&place(key), Value::StrMap(all))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live_play::SettingsMemory;
    use crate::old_app_settings::{Part, TAKEN, run};
    use crate::testdir::TestDir;
    use std::sync::Arc;
    use swiftly_library::MemoryKeyValue;
    use swiftly_playback::track_rule::Choice;
    use swiftly_settings::JsonFileStore;
    use swiftly_vm::TrackMemoryStore as _;

    const SHOW: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const FILM: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const HOME: &str = "https://Home.example";

    fn list(subtitles: &[(&str, &str)]) -> String {
        let rows: String = subtitles
            .iter()
            .map(|(id, pick)| format!("<key>{id}</key><string>{pick}</string>"))
            .collect();
        format!(
            "<plist version=\"1.0\"><dict><key>tonJeTitel</key><dict><key>{SHOW}</key><string>Ton</string></dict>\
             <key>utJeTitel</key><dict>{rows}</dict></dict></plist>"
        )
    }

    /// Account files of the old app: kind of the file, address and user.
    fn accounts(dir: &Path, file: &str, kind: &str, all: &[(&str, &str)]) {
        let rows: Vec<_> = all
            .iter()
            .map(|(server, user)| {
                serde_json::json!({ "accessToken": "t", "userID": user, "userName": user,
                    "serverURL": server, "kind": kind })
            })
            .collect();
        let front = all[0].1;
        let text = serde_json::json!({ "konten": rows, "aktiveKennung": front }).to_string();
        std::fs::write(dir.join(file), text).unwrap();
    }

    fn start(dir: &Path, store: &JsonFileStore, signed_in: &[(&str, &str)]) -> Vec<Part> {
        let signed_in: Vec<(String, String)> = signed_in
            .iter()
            .map(|(server, user)| ((*server).to_owned(), (*user).to_owned()))
            .collect();
        run(&Places {
            old_home: dir,
            config: dir,
            tracks: &dir.join(FILE),
            settings: store,
            lists: &MemoryKeyValue::default(),
            accounts: &signed_in,
        })
    }

    /// The settings after a version that took over everything it knew of.
    fn open(dir: &Path) -> Arc<JsonFileStore> {
        let store = JsonFileStore::open(dir.join("settings.json")).unwrap();
        let before = ["look", "choices", "downloads", "subtitleDefault"];
        let before = before.map(str::to_owned).to_vec();
        store.set(TAKEN, Value::StrList(before)).unwrap();
        Arc::new(store)
    }

    /// What the player reads, sorted.
    fn picks(store: &Arc<JsonFileStore>, key: &str) -> Vec<(String, String)> {
        let mut all: Vec<_> = SettingsMemory::new(Arc::clone(store))
            .load(key)
            .into_iter()
            .collect();
        all.sort();
        all
    }

    fn pairs(all: &[(&str, &str, &str)]) -> Vec<(String, String)> {
        all.iter()
            .map(|(account, id, pick)| (format!("{account}|{id}"), (*pick).to_owned()))
            .collect()
    }

    #[test]
    fn the_picks_come_along_also_after_the_rest_did_and_the_sync_does_not_see_them() {
        let dir = TestDir::new("swiftly-old-tracks");
        accounts(
            &dir,
            "konten.json",
            "jellyfin",
            &[("https://home.example", "u1")],
        );
        std::fs::write(dir.join(FILE), list(&[(SHOW, ""), (FILM, "Deutsch")])).unwrap();
        let store = open(&dir);
        assert_eq!(start(&dir, &store, &[(HOME, "u1")]), [Part::Tracks]);
        let me = "https://Home.example|u1";
        let want = pairs(&[(me, SHOW, ""), (me, FILM, "Deutsch")]);
        assert_eq!(picks(&store, SUBTITLE_KEY), want);
        assert_eq!(picks(&store, AUDIO_KEY), pairs(&[(me, SHOW, "Ton")]));
        assert!(swiftly_vm::synced_values(&*store, "").is_empty());
        assert!(start(&dir, &store, &[(HOME, "u1")]).is_empty(), "once");
    }

    #[test]
    fn a_pick_made_here_or_come_from_the_server_goes_before_the_old_one() {
        let dir = TestDir::new("swiftly-old-tracks-newer");
        accounts(&dir, "konten.json", "jellyfin", &[(HOME, "u1")]);
        std::fs::write(dir.join(FILE), list(&[(SHOW, "old"), (FILM, "old")])).unwrap();
        let store = open(&dir);
        let me = "https://Home.example|u1";
        let here = BTreeMap::from([(format!("{me}|{SHOW}"), "here".to_owned())]);
        store.set(SUBTITLE_KEY, Value::StrMap(here)).unwrap();
        start(&dir, &store, &[(HOME, "u1")]);
        let now = |show: &str, film: &str| pairs(&[(me, SHOW, show), (me, FILM, film)]);
        assert_eq!(picks(&store, SUBTITLE_KEY), now("here", "old"));
        // A pick in the player keeps that one only: the old ones are still not the person's own.
        let memory = SettingsMemory::new(Arc::clone(&store));
        let title = format!("{me}|{SHOW}");
        memory.remember(SUBTITLE_KEY, &title, &Choice::Name("again".into()));
        assert_eq!(picks(&store, SUBTITLE_KEY), now("again", "old"));
        let own = BTreeMap::from([(title, "again".to_owned())]);
        assert_eq!(store.get(SUBTITLE_KEY), Some(Value::StrMap(own.clone())));
        // Later the sync brings one for the film, under the id alone as some devices write it.
        let mut synced = own;
        synced.insert(FILM.to_owned(), "server".to_owned());
        store.set(SUBTITLE_KEY, Value::StrMap(synced)).unwrap();
        let mut want = pairs(&[(me, SHOW, "again")]);
        want.insert(0, (FILM.to_owned(), "server".to_owned()));
        assert_eq!(picks(&store, SUBTITLE_KEY), want);
    }

    #[test]
    fn every_account_of_the_old_app_gets_them_and_nobody_else() {
        let dir = TestDir::new("swiftly-old-tracks-two");
        accounts(
            &dir,
            "konten.json",
            "jellyfin",
            &[(HOME, "u1"), (HOME, "u2")],
        );
        std::fs::write(dir.join(FILE), list(&[(SHOW, "old")])).unwrap();
        let store = open(&dir);
        // The same user id on another server, and somebody the old app did not know.
        let others = [("https://b.example", "u2"), (HOME, "u3")];
        assert!(start(&dir, &store, &others).is_empty());
        assert!(picks(&store, SUBTITLE_KEY).is_empty());
        assert!(start(&dir, &store, &[(HOME, "u1"), (HOME, "u3")]).is_empty());
        let (one, two) = ("https://Home.example|u1", "https://Home.example|u2");
        assert_eq!(picks(&store, SUBTITLE_KEY), pairs(&[(one, SHOW, "old")]));
        // The second one signs in later.
        let both = [(HOME, "u1"), (HOME, "u2")];
        assert_eq!(start(&dir, &store, &both), [Part::Tracks]);
        let want = pairs(&[(one, SHOW, "old"), (two, SHOW, "old")]);
        assert_eq!(picks(&store, SUBTITLE_KEY), want);
    }

    #[test]
    fn a_number_goes_to_its_server_and_to_none_when_two_could_be_meant() {
        let (a, b) = ("https://a.example", "https://b.example");
        for two in [false, true] {
            let dir = TestDir::new("swiftly-old-tracks-numbers");
            accounts(&dir, "konten.json", "jellyfin", &[(HOME, "u1")]);
            let emby = [(a, "e1"), (b, "e2")];
            accounts(
                &dir,
                "konten.emby.json",
                "emby",
                &emby[..1 + usize::from(two)],
            );
            std::fs::write(dir.join(FILE), list(&[("17", "old")])).unwrap();
            let store = open(&dir);
            start(&dir, &store, &[(HOME, "u1"), (a, "e1"), (b, "e2")]);
            let want = pairs(&[("https://a.example|e1", "17", "old")]);
            let want = if two { Vec::new() } else { want };
            assert_eq!(picks(&store, SUBTITLE_KEY), want);
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_looked_at_again() {
        let dir = TestDir::new("swiftly-old-tracks-damaged");
        accounts(&dir, "konten.json", "jellyfin", &[(HOME, "u1")]);
        let whole = list(&[(SHOW, "old")]);
        std::fs::write(dir.join(FILE), &whole[..whole.len() - 9]).unwrap();
        let store = open(&dir);
        assert!(start(&dir, &store, &[(HOME, "u1")]).is_empty());
        std::fs::write(dir.join(FILE), whole).unwrap();
        assert_eq!(start(&dir, &store, &[(HOME, "u1")]), [Part::Tracks]);
    }
}
