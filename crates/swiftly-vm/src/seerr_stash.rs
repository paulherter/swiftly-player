//! The last answer of every Seerr read, kept in the core's cache, so a Seerr screen paints what it last saw at once
//! and the live read then replaces it (stale while revalidate, like the Jellyfin lists).

use std::collections::HashMap;
use std::sync::{Arc, PoisonError};

use swiftly_accounts::ServerBundles;
use swiftly_cache::{EntityCache, Scope, Ticket};
use swiftly_seerr::{BodyStash, SeerrAccess, SessionOwner};

use crate::ViewCache;

/// The kind the answers are stored under.
const KIND: &str = "seerr-body";
/// The answer that names the user of the session.
const ACCOUNT: &str = "auth/me";
/// The scopes of every connection begin with it.
const SCOPE: &str = "seerr-of:";
/// Another beginning, not used for new names: the session itself stands in them. What is stored under it goes.
const OLD_SCOPE: &str = "seerr:";

/// The one answer of an old connection that is still of use, by the old name: whose account its session is.
pub(crate) type OldAnswers = HashMap<String, Vec<u8>>;

/// Deletes everything under the old names, whoever is signed in. The answers that name the user of a session are handed back; they
/// are in memory only until [`SeerrStash::keep_only`] knows whether the connection is still somebody's.
pub(crate) fn take_old(cache: &EntityCache) -> OldAnswers {
    let scopes = cache.scopes_from(OLD_SCOPE);
    let answers = scopes.iter().filter_map(|scope| {
        let row = cache.get_entity(scope, KIND, ACCOUNT)?;
        Some((scope.0.clone(), row.data.to_vec()))
    });
    let answers = answers.collect();
    cache.drop_scopes(&scopes);
    answers
}

fn old_name(address: &str, cookie: &str) -> String {
    format!("{OLD_SCOPE}{address}:{cookie}")
}

/// The scope of a connection. The session tells two profiles apart, but only a number made of it stands in the file: the
/// session cannot be made of that number again.
fn scope_of(address: &str, cookie: &str) -> Scope {
    Scope(format!("{SCOPE}{address}:{}", number_of(cookie)))
}

fn number_of(cookie: &str) -> String {
    let number = cookie.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    format!("{number:016x}")
}

/// The stash of one Seerr connection over the core's cache; the scope is the connection's own (address and session),
/// so two profiles on one Seerr never see each other's answers.
pub struct SeerrStash {
    cache: ViewCache,
    /// Taken with the connection, not with the answer: one that comes after the session ended is not written back.
    ticket: Ticket,
}

impl SeerrStash {
    /// The stash of the connection `address` / `cookie` over `cache`.
    pub fn for_connection(cache: ViewCache, address: &str, cookie: &str) -> Arc<dyn BodyStash> {
        let ticket = cache.ticket(&scope_of(address, cookie));
        Arc::new(Self { cache, ticket })
    }

    /// Whose account the session of that connection is, by the last answer that named its user; nothing is asked.
    /// [`SessionOwner::Unknown`] when none is stored or it cannot be read. `media_user`: the id of the Jellyfin account here.
    pub fn owner_of(
        cache: &ViewCache,
        address: &str,
        cookie: &str,
        media_user: &str,
    ) -> SessionOwner {
        Self::account_answer(cache, address, cookie).map_or(SessionOwner::Unknown, |body| {
            swiftly_seerr::session_owner(&body, media_user)
        })
    }

    fn account_answer(cache: &ViewCache, address: &str, cookie: &str) -> Option<Vec<u8>> {
        // Held over both looks: `keep_only` moves an answer from one place to the other.
        let old = Self::old_of(cache);
        let row = cache
            .entity_cache()
            .get_entity(&scope_of(address, cookie), KIND, ACCOUNT);
        row.map(|row| row.data.to_vec())
            .or_else(|| old.get(&old_name(address, cookie)).cloned())
    }

    fn old_of(cache: &ViewCache) -> std::sync::MutexGuard<'_, OldAnswers> {
        cache
            .old_seerr
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// What an earlier version kept goes under the new name when the connection, address and session, is one of `kept`; the rest
    /// is forgotten. An answer that came since is newer and stays.
    fn settle_old(cache: &ViewCache, kept: &[(String, String)]) {
        let mut old = Self::old_of(cache);
        for (address, cookie) in kept {
            let Some(body) = old.remove(&old_name(address, cookie)) else {
                continue;
            };
            let entities = cache.entity_cache();
            let scope = scope_of(address, cookie);
            if entities.get_entity(&scope, KIND, ACCOUNT).is_none() {
                let row = (ACCOUNT.to_owned(), body);
                let _ = entities.put_entities(&entities.ticket(&scope), KIND, &[row]);
            }
        }
        old.clear();
    }

    /// Deletes the answers of that connection (its session ended on this device).
    pub fn forget(cache: &ViewCache, address: &str, cookie: &str) {
        Self::old_of(cache).remove(&old_name(address, cookie));
        cache.entity_cache().drop_scope(&scope_of(address, cookie));
    }

    /// Keeps the answers of the connections with these sessions (address and session); everybody else's go, also of sessions that ended long ago, and
    /// an answer still on its way to one of them is not written back. How many connections went. The one rule of every
    /// platform: after a sign-out, and at the start for what an earlier version left. `sessions` is asked after the connections
    /// are listed, so one that signs in meanwhile is left alone; `None` (something could not be read) keeps everything.
    pub fn keep_only(
        cache: &ViewCache,
        sessions: impl FnOnce() -> Option<Vec<(String, String)>>,
    ) -> Option<usize> {
        let mut gone = cache.entity_cache().scopes_from(SCOPE);
        let kept = sessions()?;
        Self::settle_old(cache, &kept);
        let kept: Vec<String> = kept
            .iter()
            .map(|(_, cookie)| format!(":{}", number_of(cookie)))
            .collect();
        gone.retain(|scope| kept.iter().all(|number| !scope.0.ends_with(number)));
        Some(cache.entity_cache().drop_scopes(&gone))
    }

    /// Every connection that is still somebody's here, address and session: those in the secure store (`stored`, any text; what is no session is left
    /// out) and the ones a Swiftly Engine knows its accounts by.
    pub fn sessions_of(all: &ServerBundles, stored: &[String]) -> Vec<(String, String)> {
        let accounts = all.kinds().into_iter().filter_map(|kind| all.bundle(kind));
        accounts
            .flat_map(|bundle| bundle.accounts())
            .filter(|a| !a.session.access_token.is_empty())
            .map(|a| {
                let cookie = format!("connect.sid={}", a.session.access_token);
                (a.session.server_url.clone(), cookie)
            })
            .chain(stored.iter().filter_map(|text| {
                let access = serde_json::from_str::<SeerrAccess>(text).ok()?;
                Some((access.address, access.cookie))
            }))
            .collect()
    }
}

impl BodyStash for SeerrStash {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let row = self
            .cache
            .entity_cache()
            .get_entity(self.ticket.scope(), KIND, key)?;
        Some(row.data.to_vec())
    }

    fn put(&self, key: &str, body: &[u8]) {
        let row = (key.to_owned(), body.to_vec());
        let _ = self
            .cache
            .entity_cache()
            .put_entities(&self.ticket, KIND, &[row]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_cache::{CacheConfig, EntityCache};

    /// Everything the cache keeps on the disk, its log included.
    fn on_disk(dir: &std::path::Path) -> Vec<u8> {
        let files = std::fs::read_dir(dir).unwrap().flatten();
        files
            .flat_map(|f| std::fs::read(f.path()).unwrap())
            .collect()
    }

    fn holds(bytes: &[u8], text: &str) -> bool {
        bytes.windows(text.len()).any(|w| w == text.as_bytes())
    }

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_session_is_not_in_the_cache_file() {
        let dir = dir("stash-session");
        let open = || ViewCache::open_in(Some(&dir), |why| panic!("{why}")).unwrap();
        let of = |cache: &ViewCache, cookie: &str| {
            SeerrStash::for_connection(cache.clone(), "https://s.test", cookie)
        };
        // Names with the other beginning.
        let cache = open();
        let old = Scope("seerr:https://s.test:connect.sid=made-up-one".into());
        let entities = cache.entity_cache();
        let row = ("movie/1".to_owned(), b"old answer".to_vec());
        entities
            .put_entities(&entities.ticket(&old), KIND, &[row])
            .unwrap();
        drop(cache);
        assert!(holds(&on_disk(&dir), "made-up-one"), "premise");

        let cache = open();
        assert!(
            !holds(&on_disk(&dir), "made-up-one"),
            "cleared at the start"
        );
        of(&cache, "connect.sid=made-up-two").put("movie/9", b"mine");
        of(&cache, "connect.sid=made-up-three").put("movie/9", b"theirs");
        drop(cache);
        assert!(!holds(&on_disk(&dir), "made-up-"), "no session");

        let cache = open();
        assert_eq!(
            of(&cache, "connect.sid=made-up-two")
                .get("movie/9")
                .unwrap(),
            b"mine"
        );
        SeerrStash::forget(&cache, "https://s.test", "connect.sid=made-up-two");
        assert_eq!(of(&cache, "connect.sid=made-up-two").get("movie/9"), None);
        assert_eq!(
            of(&cache, "connect.sid=made-up-three")
                .get("movie/9")
                .unwrap(),
            b"theirs"
        );
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Who is still here keeps their answers, at whatever address; everybody else's go, and one that comes late stays out.
    #[test]
    fn only_the_answers_of_those_who_are_here_stay() {
        let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
        let of = |address: &str, cookie: &str| {
            SeerrStash::for_connection(cache.clone(), address, cookie)
        };
        let anna = of("https://s.test", "sid=anna");
        let [ben, moved, engine] = [
            of("https://s.test", "sid=ben"),
            of("https://other.test:5055", "sid=ben"),
            of("https://e.test", "connect.sid=token"),
        ];
        let waits = of("https://s.test", "sid=waits");
        for stash in [&anna, &ben, &moved, &engine] {
            stash.put("movie/9", b"{}");
        }
        let account = swiftly_accounts::Account::new(swiftly_jellyfin::Session {
            access_token: "token".into(),
            user_id: "u".into(),
            user_name: "cleo".into(),
            server_url: "https://e.test".into(),
            kind: swiftly_jellyfin::ServerKind::Swiftly,
        });
        let mut all = ServerBundles::default();
        swiftly_accounts::add_account(&mut all, account);
        let stored = [
            r#"{"adresse":"https://s.test","keks":"sid=ben"}"#,
            "a password",
        ];
        assert_eq!(SeerrStash::keep_only(&cache, || None), None);
        assert!(anna.get("movie/9").is_some(), "nobody knows whose it is");
        // Signs in while the sessions are read: too late for the list, so it is no leftover.
        let mut young = None;
        let went = SeerrStash::keep_only(&cache, || {
            let here = SeerrStash::sessions_of(&all, &stored.map(str::to_owned));
            young = Some(of("https://s.test", "sid=young"));
            Some(here)
        });
        assert_eq!(went, Some(1));
        let young = young.unwrap();
        young.put("movie/9", b"{}");
        assert!(young.get("movie/9").is_some());
        assert_eq!(anna.get("movie/9"), None);
        for stash in [&ben, &moved, &engine] {
            assert!(stash.get("movie/9").is_some());
            stash.put("movie/10", b"{}");
            assert!(stash.get("movie/10").is_some(), "goes on");
        }
        // Both had asked before: one had answers already, the other none yet.
        for late in [&anna, &waits] {
            late.put("movie/11", b"{}");
            assert_eq!(late.get("movie/11"), None);
        }
        // The same session signed in once more.
        let again = of("https://s.test", "sid=anna");
        again.put("movie/9", b"{}");
        assert!(again.get("movie/9").is_some());
    }

    /// The cache file as 1.1.1 made it (schema 1, the tables of that version), with these answers: address, session, path, body.
    fn file_of_1_1_1(dir: &std::path::Path, answers: &[(&str, &str, &str, &str)]) {
        let file = rusqlite::Connection::open(dir.join("core-cache.sqlite")).unwrap();
        file.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE entity(
               scope TEXT NOT NULL, kind TEXT NOT NULL, id TEXT NOT NULL, data BLOB NOT NULL,
               fetched REAL NOT NULL, accessed REAL NOT NULL, bytes INTEGER NOT NULL, stale INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY(scope, kind, id)) WITHOUT ROWID;
             CREATE TABLE list(
               scope TEXT NOT NULL, key TEXT NOT NULL, ids BLOB NOT NULL, total INTEGER,
               fetched REAL NOT NULL, accessed REAL NOT NULL, bytes INTEGER NOT NULL, stale INTEGER NOT NULL DEFAULT 0,
               PRIMARY KEY(scope, key)) WITHOUT ROWID;
             CREATE TABLE blob(
               scope TEXT NOT NULL, name TEXT NOT NULL, data BLOB NOT NULL, saved REAL NOT NULL,
               PRIMARY KEY(scope, name)) WITHOUT ROWID;
             PRAGMA user_version=1;",
        )
        .unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs_f64();
        for (address, cookie, path, body) in answers {
            file.execute(
                "INSERT INTO entity(scope,kind,id,data,fetched,accessed,bytes) VALUES(?1,'seerr-body',?2,?3,?4,?4,?5)",
                rusqlite::params![
                    format!("seerr:{address}:{cookie}"),
                    path,
                    body.as_bytes(),
                    now,
                    i64::try_from(body.len()).unwrap()
                ],
            )
            .unwrap();
        }
    }

    const SEERR: &str = "https://s.test";
    fn me(id: &str) -> String {
        format!(r#"{{"id":7,"userType":3,"jellyfinUserId":"{id}"}}"#)
    }

    /// 1.1.1 kept Seerr's `auth/me`. After the update it says whose an ended session was, for every profile about its own one only,
    /// also at the next start. Nothing else of the old names stays, and no session comes back to the file.
    /// Red: without `settle_old` in `keep_only` the second start knows nobody; without the `or_else` in `account_answer` the first.
    #[test]
    fn what_1_1_1_kept_says_whose_the_session_was() {
        let dir = dir("stash-1-1-1");
        let (anna, ben) = ("connect.sid=made-up-anna", "connect.sid=made-up-ben");
        let (gone, moved) = ("connect.sid=made-up-gone", "connect.sid=made-up-moved");
        file_of_1_1_1(
            &dir,
            &[
                (SEERR, anna, "auth/me", &me("a1")),
                (SEERR, anna, "movie/9", "made-up-film"),
                (SEERR, ben, "auth/me", &me("somebody")),
                (SEERR, gone, "auth/me", &me("made-up-stranger")),
                ("https://elsewhere.test", moved, "auth/me", &me("m1")),
            ],
        );
        assert!(holds(&on_disk(&dir), "made-up-anna"), "premise");
        let open = || ViewCache::open_in(Some(&dir), |why| panic!("{why}")).unwrap();
        let owner = |cache: &ViewCache, cookie: &str, user: &str| {
            SeerrStash::owner_of(cache, SEERR, cookie, user)
        };
        let cache = open();
        assert!(!holds(&on_disk(&dir), "made-up-"), "off the disk at once");
        let known = |cache: &ViewCache| {
            assert_eq!(owner(cache, anna, "a1"), SessionOwner::MediaAccount);
            assert_eq!(owner(cache, ben, "b1"), SessionOwner::Another);
            assert_eq!(owner(cache, moved, "m1"), SessionOwner::Unknown);
        };
        known(&cache);
        let stored: Vec<String> = [anna, ben, moved]
            .map(|cookie| format!(r#"{{"adresse":"{SEERR}","keks":"{cookie}"}}"#))
            .into();
        let here = || Some(SeerrStash::sessions_of(&ServerBundles::default(), &stored));
        SeerrStash::keep_only(&cache, here);
        known(&cache);
        assert_eq!(
            owner(&cache, gone, "made-up-stranger"),
            SessionOwner::Unknown
        );
        drop(cache);
        assert!(!holds(&on_disk(&dir), "made-up-"), "nobody else's");

        let cache = open();
        known(&cache);
        // Anna signs out: hers goes like every answer.
        SeerrStash::keep_only(&cache, || Some(vec![(SEERR.into(), ben.into())]));
        assert_eq!(owner(&cache, anna, "a1"), SessionOwner::Unknown);
        assert_eq!(owner(&cache, ben, "b1"), SessionOwner::Another);
        drop(cache);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// No answer kept, or one that cannot be read: nobody knows, and the page asks once. The same when nobody is signed in.
    #[test]
    fn without_a_readable_answer_of_1_1_1_nobody_knows() {
        let dir = dir("stash-1-1-1-none");
        let (cut, none, signed_out) = ("connect.sid=cut", "connect.sid=none", "connect.sid=out");
        file_of_1_1_1(
            &dir,
            &[
                (SEERR, cut, "auth/me", r#"{"id":7,"jellyfinUs"#),
                (SEERR, none, "movie/9", "{}"),
                (SEERR, signed_out, "auth/me", &me("made-up-stranger")),
            ],
        );
        let cache = ViewCache::open_in(Some(&dir), |why| panic!("{why}")).unwrap();
        for cookie in [cut, none] {
            let owner = SeerrStash::owner_of(&cache, SEERR, cookie, "a1");
            assert_eq!(owner, SessionOwner::Unknown, "{cookie}");
        }
        SeerrStash::keep_only(&cache, || Some(Vec::new()));
        let owner = SeerrStash::owner_of(&cache, SEERR, signed_out, "made-up-stranger");
        assert_eq!(owner, SessionOwner::Unknown);
        drop(cache);
        assert!(!holds(&on_disk(&dir), "made-up-"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_token_in_an_address_does_not_reach_the_cache_file() {
        let dir = dir("cache-token");
        let cache = ViewCache::open_in(Some(&dir), |why| panic!("{why}")).unwrap();
        let scope = Scope("https://m.test|u".into());
        let item: swiftly_model::Item = serde_json::from_value(serde_json::json!({
            "Id": "i1", "Name": "Film", "Type": "Movie",
            "Overview": "Q&A? api_key is a word",
            "MediaSources": [{
                "Id": "s1",
                "TranscodingUrl": "/videos/i1/master.m3u8?a=1&api_key=made-up-token&b=2",
                "MediaStreams": [{"Type": "Subtitle", "Index": 2,
                    "DeliveryUrl": "/Videos/i1/s1/Subtitles/2/0/Stream.srt?ApiKey=made-up-token"}]
            }]
        }))
        .unwrap();
        cache.write_title(&cache.ticket(&scope), &item);
        cache.write_page(
            &cache.ticket(&scope),
            "list",
            std::slice::from_ref(&item),
            None,
        );
        cache.note_tiles(&cache.ticket(&scope), std::slice::from_ref(&item));
        cache.write_json(&cache.ticket(&scope), "shape", "i1", &item);
        let kept = cache.read_title(&scope, "i1").unwrap();
        drop(cache);
        assert!(!holds(&on_disk(&dir), "made-up-token"));
        assert_eq!(kept.name, item.name);
        assert_eq!(kept.overview, item.overview, "a text is not an address");
        let source = &kept.media_sources.unwrap()[0];
        assert_eq!(
            source.transcoding_url.as_deref(),
            Some("/videos/i1/master.m3u8?a=1&b=2")
        );
        assert_eq!(
            source.media_streams.as_ref().unwrap()[0]
                .delivery_url
                .as_deref(),
            Some("/Videos/i1/s1/Subtitles/2/0/Stream.srt")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn answers_round_trip_per_connection_and_an_empty_body_is_kept() {
        let cache = ViewCache::new(EntityCache::in_memory(CacheConfig::default()).unwrap());
        let a = SeerrStash::for_connection(cache.clone(), "https://s.test", "sid=1");
        let b = SeerrStash::for_connection(cache, "https://s.test", "sid=2");
        assert_eq!(a.get("request?take=20"), None);
        a.put("request?take=20", b"{\"x\":1}");
        a.put("movie/9", b"");
        assert_eq!(a.get("request?take=20").unwrap(), b"{\"x\":1}");
        assert_eq!(a.get("movie/9"), Some(Vec::new()));
        assert_eq!(b.get("request?take=20"), None);
    }
}
