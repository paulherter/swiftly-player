//! The last answer of every Seerr read, kept in the core's cache, so a Seerr screen paints what it last saw at once
//! and the live read then replaces it (stale while revalidate, like the Jellyfin lists).

use std::sync::Arc;

use swiftly_cache::Scope;
use swiftly_seerr::BodyStash;

use crate::ViewCache;

/// The kind the answers are stored under.
const KIND: &str = "seerr-body";
/// The scopes of every connection begin with it.
const SCOPE: &str = "seerr-of:";
/// Another beginning, not used for new names; what is stored under it goes.
pub(crate) const OLD_SCOPE: &str = "seerr:";

/// The scope of a connection. The session tells two profiles apart, but only a number made of it stands in the file: the
/// session cannot be made of that number again.
fn scope_of(address: &str, cookie: &str) -> Scope {
    let number = cookie.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    });
    Scope(format!("{SCOPE}{address}:{number:016x}"))
}

/// The stash of one Seerr connection over the core's cache; the scope is the connection's own (address and session),
/// so two profiles on one Seerr never see each other's answers.
pub struct SeerrStash {
    cache: ViewCache,
    scope: Scope,
}

impl SeerrStash {
    /// The stash of the connection `address` / `cookie` over `cache`.
    pub fn for_connection(cache: ViewCache, address: &str, cookie: &str) -> Arc<dyn BodyStash> {
        Arc::new(Self {
            cache,
            scope: scope_of(address, cookie),
        })
    }

    /// Deletes the answers of that connection (its session ended on this device).
    pub fn forget(cache: &ViewCache, address: &str, cookie: &str) {
        cache.entity_cache().drop_scope(&scope_of(address, cookie));
    }

    /// Deletes the answers of every connection, also of sessions that ended long ago.
    pub fn forget_all(cache: &ViewCache) {
        cache.entity_cache().drop_scopes_from(SCOPE);
    }
}

impl BodyStash for SeerrStash {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        let row = self
            .cache
            .entity_cache()
            .get_entity(&self.scope, KIND, key)?;
        Some(row.data.to_vec())
    }

    fn put(&self, key: &str, body: &[u8]) {
        let cache = self.cache.entity_cache();
        let ticket = cache.ticket(&self.scope);
        let _ = cache.put_entities(&ticket, KIND, &[(key.to_owned(), body.to_vec())]);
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
