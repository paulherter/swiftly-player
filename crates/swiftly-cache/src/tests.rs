use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use swiftly_library::Store;

use super::*;

fn mem() -> EntityCache {
    EntityCache::in_memory(CacheConfig::default()).expect("cache")
}
fn scope() -> Scope {
    Scope::new("https://jf.test", "u1")
}
fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_string()).collect()
}
fn item(id: &str) -> (String, Vec<u8>) {
    (id.to_string(), format!("{{\"Id\":\"{id}\"}}").into_bytes())
}

#[test]
fn entity_and_list_round_trip_with_total_and_order() {
    let c = mem();
    let t = c.ticket(&scope());
    c.put_entities(&t, "item", &[item("a"), item("b")])
        .expect("put");
    let d = c
        .put_list(&t, "movies", &ids(&["b", "a"]), Some(2))
        .expect("list");
    assert_eq!(d.inserted.len(), 2);
    let l = c.get_list(&scope(), "movies").expect("list");
    assert_eq!(
        (l.ids, l.total, l.stale),
        (ids(&["b", "a"]), Some(2), false)
    );
    assert_eq!(
        &*c.get_entity(&scope(), "item", "a").expect("a").data,
        b"{\"Id\":\"a\"}"
    );
    assert!(c.get_entity(&scope(), "item", "zz").is_none());
}

#[test]
fn diff_names_inserts_removals_and_moves() {
    let d = diff_ids(&ids(&["a", "b", "c", "d"]), &ids(&["b", "a", "c", "x"]));
    assert_eq!(d.inserted, vec![(3, "x".to_string())]);
    assert_eq!(d.removed, ids(&["d"]));
    assert_eq!(
        d.moved.len(),
        1,
        "one of a/b moved, the rest keeps order: {d:?}"
    );
    assert!(diff_ids(&ids(&["a"]), &ids(&["a"])).is_empty());
}

#[test]
fn page_merge_keeps_later_pages_and_cuts_to_total() {
    let c = mem();
    let t = c.ticket(&scope());
    c.put_list_page(&t, "k", 0, &ids(&["1", "2"]), Some(6))
        .expect("p1");
    c.put_list_page(&t, "k", 2, &ids(&["3", "4"]), Some(6))
        .expect("p2");
    c.put_list_page(&t, "k", 0, &ids(&["0", "2"]), Some(6))
        .expect("refresh p1");
    assert_eq!(
        c.get_list(&scope(), "k").expect("l").ids,
        ids(&["0", "2", "3", "4"])
    );
    c.put_list_page(&t, "k", 0, &ids(&["0", "2"]), Some(3))
        .expect("shrink");
    assert_eq!(c.get_list(&scope(), "k").expect("l").ids.len(), 3);
}

#[test]
fn events_mark_stale_delete_removed_and_notify() {
    let c = mem();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = Arc::clone(&heard);
    c.subscribe(move |ch| h.lock().expect("lock").push(ch.clone()));
    let t = c.ticket(&scope());
    c.put_entities(&t, "item", &[item("a"), item("b")])
        .expect("put");
    c.put_list(&t, "k", &ids(&["a", "b"]), Some(2))
        .expect("list");
    let ev = parse_ws(r#"{"MessageType":"LibraryChanged","Data":{"ItemsAdded":["n"],"ItemsUpdated":["a"],"ItemsRemoved":["b"]}}"#).expect("event");
    c.apply_event(&scope(), &ev);
    assert!(c.get_list(&scope(), "k").expect("l").stale);
    assert!(c.get_entity(&scope(), "item", "a").expect("a").stale);
    assert!(
        c.get_entity(&scope(), "item", "b").is_none(),
        "removed item is gone"
    );
    assert_eq!(heard.lock().expect("lock").len(), 2);
    let ud =
        parse_ws(r#"{"MessageType":"UserDataChanged","Data":{"UserDataList":[{"ItemId":"a"}]}}"#)
            .expect("ud");
    assert_eq!(
        ud,
        Invalidation::UserDataChanged {
            item_ids: ids(&["a"])
        }
    );
    assert!(parse_ws(r#"{"MessageType":"KeepAlive"}"#).is_none());
}

#[test]
fn fetch_that_started_before_an_event_is_stored_stale() {
    let c = mem();
    let t = c.ticket(&scope());
    c.apply_event(
        &scope(),
        &Invalidation::UserDataChanged {
            item_ids: ids(&["a"]),
        },
    );
    c.put_list(&t, "k", &ids(&["a"]), Some(1)).expect("list");
    assert!(
        c.get_list(&scope(), "k").expect("l").stale,
        "old fetch must not look fresh"
    );
    let t2 = c.ticket(&scope());
    c.put_list(&t2, "k", &ids(&["a"]), Some(1)).expect("list");
    assert!(!c.get_list(&scope(), "k").expect("l").stale);
}

#[test]
fn dropped_scope_rejects_late_writes_and_other_scopes_are_untouched() {
    let c = mem();
    let other = Scope::new("https://jf.test", "u2");
    let t_old = c.ticket(&scope());
    let t_other = c.ticket(&other);
    c.put_entities(&t_other, "item", &[item("a")])
        .expect("other");
    c.put_entities(&t_old, "item", &[item("a")]).expect("mine");
    c.drop_scope(&scope());
    assert_eq!(
        c.put_entities(&t_old, "item", &[item("late")]),
        Err(CacheError::StaleTicket)
    );
    assert_eq!(
        c.put_list(&t_old, "k", &ids(&["late"]), None),
        Err(CacheError::StaleTicket)
    );
    assert!(c.get_entity(&scope(), "item", "a").is_none());
    assert!(c.get_entity(&scope(), "item", "late").is_none());
    assert!(c.get_entity(&other, "item", "a").is_some());
    let fresh = c.ticket(&scope());
    c.put_entities(&fresh, "item", &[item("a")])
        .expect("after re-login");
}

#[test]
fn size_cap_evicts_least_recently_used() {
    let mut cfg = CacheConfig {
        max_bytes: 1000,
        memory_budget: 100,
        ..CacheConfig::default()
    };
    let clock = Arc::new(Mutex::new(1000.0));
    let c2 = Arc::clone(&clock);
    cfg.now = Arc::new(move || {
        let mut g = c2.lock().expect("lock");
        *g += 1.0;
        *g
    });
    let c = EntityCache::in_memory(cfg).expect("cache");
    let t = c.ticket(&scope());
    for i in 0..30 {
        c.put_entities(&t, "item", &[(format!("i{i}"), vec![b'x'; 100])])
            .expect("put");
    }
    assert!(c.disk_bytes() <= 1000, "cap held: {}", c.disk_bytes());
    assert!(
        c.get_entity(&scope(), "item", "i0").is_none(),
        "oldest evicted"
    );
    assert!(
        c.get_entity(&scope(), "item", "i29").is_some(),
        "newest kept"
    );
}

#[test]
fn memory_budget_is_respected() {
    let cfg = CacheConfig {
        memory_budget: 1000,
        ..CacheConfig::default()
    };
    let c = EntityCache::in_memory(cfg).expect("cache");
    let t = c.ticket(&scope());
    for i in 0..50 {
        c.put_entities(&t, "item", &[(format!("i{i}"), vec![b'x'; 100])])
            .expect("put");
    }
    assert!(c.memory_bytes() <= 1000);
    assert!(
        c.get_entity(&scope(), "item", "i0").is_some(),
        "still on disk"
    );
}

#[test]
fn survives_restart_and_garbage_file_is_rebuilt() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    {
        let c = EntityCache::open(&path, CacheConfig::default()).expect("open");
        let t = c.ticket(&scope());
        c.put_entities(&t, "item", &[item("a")]).expect("put");
        c.put_list(&t, "k", &ids(&["a"]), Some(1)).expect("list");
    }
    let c = EntityCache::open(&path, CacheConfig::default()).expect("reopen");
    assert!(
        c.get_entity(&scope(), "item", "a").is_some(),
        "offline start keeps data"
    );
    assert_eq!(c.recoveries(), 0);
    drop(c);
    std::fs::write(
        &path,
        b"this is not a database at all, just text".repeat(50),
    )
    .expect("garbage");
    let c = EntityCache::open(&path, CacheConfig::default()).expect("rebuilt");
    assert_eq!(c.recoveries(), 1);
    assert!(c.get_entity(&scope(), "item", "a").is_none());
    let t = c.ticket(&scope());
    c.put_entities(&t, "item", &[item("b")])
        .expect("works again");
}

#[test]
fn damaged_pages_are_detected_on_open() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    {
        let c = EntityCache::open(&path, CacheConfig::default()).expect("open");
        let t = c.ticket(&scope());
        let rows: Vec<_> = (0..400)
            .map(|i| (format!("i{i}"), vec![b'y'; 500]))
            .collect();
        c.put_entities(&t, "item", &rows).expect("put");
    }
    let mut bytes = std::fs::read(&path).expect("read");
    let n = bytes.len();
    for b in &mut bytes[n / 3..n / 3 + 8192] {
        *b = 0xA5;
    }
    std::fs::write(&path, &bytes).expect("damage");
    let _ = std::fs::remove_file(dir.path().join("cache.sqlite-wal"));
    let c = EntityCache::open(&path, CacheConfig::default()).expect("open damaged");
    let t = c.ticket(&scope());
    c.put_entities(&t, "item", &[item("z")]).expect("usable");
    assert!(c.get_entity(&scope(), "item", "z").is_some());
}

#[test]
fn unknown_newer_schema_is_rebuilt() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    {
        let conn = Connection::open(&path).expect("raw");
        conn.execute_batch("CREATE TABLE entity(x); PRAGMA user_version = 99;")
            .expect("old");
    }
    let c = EntityCache::open(&path, CacheConfig::default()).expect("open");
    let t = c.ticket(&scope());
    c.put_entities(&t, "item", &[item("a")])
        .expect("schema usable");
    let v: i64 = c
        .with_db(|c| c.query_row("PRAGMA user_version", [], |r| r.get(0)))
        .expect("v");
    assert_eq!(v, SCHEMA_VERSION);
}

#[test]
fn concurrent_writers_two_handles_one_file() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    let a = EntityCache::open(&path, CacheConfig::default()).expect("a");
    let b = EntityCache::open(&path, CacheConfig::default()).expect("b");
    let done = Arc::new(AtomicUsize::new(0));
    let mut threads = Vec::new();
    for n in 0..8 {
        let c = if n % 2 == 0 { a.clone() } else { b.clone() };
        let done = Arc::clone(&done);
        threads.push(std::thread::spawn(move || {
            let t = c.ticket(&scope());
            for i in 0..50 {
                c.put_entities(&t, "item", &[item(&format!("t{n}-{i}"))])
                    .expect("write");
                c.put_list(&t, &format!("l{n}"), &[format!("t{n}-{i}")], Some(1))
                    .expect("list");
            }
            done.fetch_add(1, Ordering::SeqCst);
        }));
    }
    for t in threads {
        t.join().expect("thread");
    }
    assert_eq!(done.load(Ordering::SeqCst), 8);
    let c = EntityCache::open(&path, CacheConfig::default()).expect("verify");
    for n in 0..8 {
        assert!(
            c.get_entity(&scope(), "item", &format!("t{n}-49"))
                .is_some()
        );
    }
}

#[test]
fn blob_store_is_the_library_store_and_keeps_the_preview_offline() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    let store_scope = Scope("store".into());
    {
        let c = EntityCache::open(&path, CacheConfig::default()).expect("open");
        let s = c.blob_store(&store_scope);
        s.write("home-acc1.json", b"{\"rails\":[]}");
        assert_eq!(
            s.read("home-acc1.json").as_deref(),
            Some(b"{\"rails\":[]}".as_slice())
        );
    }
    let c = EntityCache::open(&path, CacheConfig::default()).expect("reopen");
    let s = c.blob_store(&store_scope);
    assert!(s.read("home-acc1.json").is_some());
    s.remove("home-acc1.json");
    assert!(s.read("home-acc1.json").is_none());
}

/// A page that still stands loads again while its account signs out: that fetch starts after the drop, with a ticket of its own.
#[test]
fn a_closed_scope_takes_nothing_until_it_opens() {
    let c = mem();
    let before = c.ticket(&scope());
    c.put_entities(&before, "item", &[item("a")]).expect("put");
    let blobs = c.blob_store(&scope());
    blobs.write("home", b"{}");
    c.close_scope(&scope());
    for t in [before, c.ticket(&scope())] {
        let entity = c.put_entities(&t, "item", &[item("a")]);
        assert_eq!(entity, Err(CacheError::StaleTicket));
        let list = c.put_list(&t, "k", &ids(&["a"]), Some(1));
        assert_eq!(list, Err(CacheError::StaleTicket));
    }
    blobs.write("home", b"{}");
    assert!(blobs.read("home").is_none());
    assert!(c.get_entity(&scope(), "item", "a").is_none());
    assert!(c.get_list(&scope(), "k").is_none());

    let other = Scope::new("https://jf.test", "u2");
    c.put_entities(&c.ticket(&other), "item", &[item("a")])
        .expect("another person");
    c.open_scope(&scope());
    c.put_entities(&c.ticket(&scope()), "item", &[item("a")])
        .expect("signed in again");
}

/// Also a connection nothing was stored of yet loses its answer on the way; what is kept goes on.
#[test]
fn scopes_dropped_by_name_void_their_fetches_and_the_kept_ones_go_on() {
    let c = mem();
    let [gone, new, kept, else_] = ["s:gone", "s:new", "s:kept", "other"].map(|n| Scope(n.into()));
    let t = [&gone, &new, &kept, &else_].map(|s| c.ticket(s));
    for n in [0, 2, 3] {
        c.put_entities(&t[n], "item", &[item("a")]).expect("put");
    }
    let mut names = c.scopes_from("s:");
    names.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(names, [gone.clone(), kept.clone(), new.clone()]);
    names.retain(|s| *s != kept);
    // Begun after the names were read: it is nobody's leftover.
    let young = Scope("s:young".into());
    let first = c.ticket(&young);
    assert_eq!(c.drop_scopes(&names), 1);
    c.put_entities(&first, "item", &[item("a")]).expect("young");
    let put = |n: usize| c.put_entities(&t[n], "item", &[item("b")]);
    assert_eq!(put(0), Err(CacheError::StaleTicket));
    assert_eq!(put(1), Err(CacheError::StaleTicket));
    assert_eq!((put(2), put(3)), (Ok(()), Ok(())));
    assert!(c.get_entity(&gone, "item", "a").is_none());
    assert!(c.get_entity(&kept, "item", "a").is_some());
}

#[test]
fn quiet_list_change_marks_stale_but_tells_nobody() {
    let c = mem();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let h = Arc::clone(&heard);
    c.subscribe(move |ch| h.lock().expect("lock").push(ch.clone()));
    let t = c.ticket(&scope());
    c.put_list(&t, "k", &ids(&["a"]), Some(1)).expect("list");
    c.lists_changed_quietly(&scope());
    assert!(c.get_list(&scope(), "k").expect("l").stale);
    assert!(heard.lock().expect("lock").is_empty(), "a screen was told");
    // A fetch that started before is still stored stale, like after a loud change.
    let t2 = c.ticket(&scope());
    c.lists_changed_quietly(&scope());
    c.put_list(&t2, "k", &ids(&["a"]), Some(1)).expect("list");
    assert!(c.get_list(&scope(), "k").expect("l").stale);
    c.lists_changed(&scope());
    assert_eq!(heard.lock().expect("lock").len(), 1);
}

// ------------------------------------------------------------ live tv tables (schema v2)

fn livetv_tables(conn: &Connection) -> Vec<String> {
    let mut st = conn
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'livetv_%' ORDER BY name")
        .expect("prepare");
    st.query_map([], |r| r.get(0))
        .expect("query")
        .map(|r| r.expect("row"))
        .collect()
}

fn user_version(conn: &Connection) -> i64 {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
        .expect("version")
}

const LIVETV_NAMES: [&str; 3] = ["livetv_channel", "livetv_program", "livetv_slot"];

fn insert_livetv_rows(conn: &Connection, scope: &str) {
    conn.execute_batch(&format!(
        "INSERT INTO livetv_channel VALUES('{scope}','c1',x'00','0',1.0);
         INSERT INTO livetv_program VALUES('{scope}','c1','p1',0,10,x'00',1);
         INSERT INTO livetv_slot VALUES('{scope}','c1',0,1.0,1);"
    ))
    .expect("rows");
}

fn livetv_rows(conn: &Connection) -> i64 {
    LIVETV_NAMES
        .iter()
        .map(|t| {
            conn.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| {
                r.get::<_, i64>(0)
            })
            .expect("count")
        })
        .sum()
}

#[test]
fn v1_file_migrates_to_v2_and_keeps_its_entities() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    {
        let conn = Connection::open(&path).expect("raw");
        conn.execute_batch(SCHEMA).expect("v1 tables");
        conn.execute(
            "INSERT INTO entity VALUES('s','item','a',x'7b7d',1.0,1.0,2,0)",
            [],
        )
        .expect("row");
        conn.pragma_update(None, "user_version", 1).expect("v1");
    }
    let c = EntityCache::open(&path, CacheConfig::default()).expect("open");
    assert_eq!(c.recoveries(), 0);
    let (names, version, entities) = c
        .with_db(|c| {
            Ok((
                livetv_tables(c),
                user_version(c),
                c.query_row("SELECT count(*) FROM entity", [], |r| r.get::<_, i64>(0))?,
            ))
        })
        .expect("db");
    assert_eq!(names, LIVETV_NAMES);
    assert_eq!((version, entities), (2, 1));
}

#[test]
fn schema_v1_v2_v1_v2_roundtrip() {
    let dir = tempfile::tempdir().expect("dir");
    let path = dir.path().join("cache.sqlite");
    // v1 file (what the shipping build wrote).
    {
        let conn = Connection::open(&path).expect("raw");
        conn.execute_batch(SCHEMA).expect("v1 tables");
        conn.pragma_update(None, "user_version", 1).expect("v1");
    }
    // v2: migrate and store guide rows.
    {
        let c = EntityCache::open(&path, CacheConfig::default()).expect("v2 open");
        c.with_db(|c| {
            insert_livetv_rows(c, "s");
            assert_eq!(user_version(c), 2);
            Ok(())
        })
        .expect("db");
    }
    // An older build (schema constant 1) opens the v2 file: it rebuilds and sets v1. The new wipe also
    // drops the guide tables.
    {
        let conn = open_connection_as(Some(&path), 1, &[]).expect("v1 build");
        assert_eq!(user_version(&conn), 1);
        assert!(livetv_tables(&conn).is_empty());
    }
    // The shipping v1 build has the old wipe: guide tables survive with stale rows.
    {
        let conn = Connection::open(&path).expect("raw");
        conn.execute_batch(
            "DROP TABLE IF EXISTS entity; DROP TABLE IF EXISTS list; DROP TABLE IF EXISTS blob;",
        )
        .expect("old wipe");
        conn.execute_batch(SCHEMA).expect("v1 tables");
        conn.execute_batch(LIVETV_SCHEMA).expect("leftover tables");
        insert_livetv_rows(&conn, "s");
        conn.pragma_update(None, "user_version", 1).expect("v1");
    }
    // v2 again: no error, no full wipe, no stale guide rows.
    let c = EntityCache::open(&path, CacheConfig::default()).expect("v2 reopen");
    assert_eq!(c.recoveries(), 0);
    c.with_db(|c| {
        assert_eq!(user_version(c), 2);
        assert_eq!(livetv_tables(c), LIVETV_NAMES);
        assert_eq!(livetv_rows(c), 0);
        Ok(())
    })
    .expect("db");
}

#[test]
fn drop_scope_and_wipe_remove_livetv_rows() {
    let c = mem();
    c.with_db(|c| {
        insert_livetv_rows(c, &scope().0);
        insert_livetv_rows(c, "other|scope");
        Ok(())
    })
    .expect("rows");
    c.drop_scope(&scope());
    let (total, other) = c
        .with_db(|c| {
            Ok((
                livetv_rows(c),
                c.query_row(
                    "SELECT count(*) FROM livetv_program WHERE scope='other|scope'",
                    [],
                    |r| r.get::<_, i64>(0),
                )?,
            ))
        })
        .expect("count");
    assert_eq!((total, other), (3, 1), "only the dropped scope goes");
    c.with_db(|c| {
        wipe(c)?;
        assert!(livetv_tables(c).is_empty());
        Ok(())
    })
    .expect("wipe");
}
