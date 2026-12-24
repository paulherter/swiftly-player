//! The Plex side of `cargo xtask fixture-server`: just enough of a Plex Media Server (JSON) for the old-against-new
//! comparisons of the Android facade (Home, Library, Search, Detail, Series). Every answer is deterministic. Paths that
//! no Jellyfin route uses (`/library/...`, `/hubs/...`, `/identity`, `/playlists`) belong here.

use crate::fixture_server::Reply;
use std::path::PathBuf;

/// The bench media folder (`SWIFTLY_FIXTURE_MEDIA_DIR`, made by `Werkzeuge/pruefstand-medien.py` + `pruefstand-plex.py`).
fn media_dir() -> Option<PathBuf> {
    std::env::var_os("SWIFTLY_FIXTURE_MEDIA_DIR")
        .map(PathBuf::from)
        .filter(|d| d.is_dir())
}

fn read(dir: &std::path::Path, name: &str) -> Option<Vec<u8>> {
    if name.contains('/') || name.contains("..") {
        return None;
    }
    std::fs::read(dir.join(name)).ok()
}

/// The bench titles in the Plex shape (rating keys 9001..): the metadata, the part files and the external subtitle files
/// of real media. Like a Plex server, a file is only served with an `X-Plex-Token` in the query (a player cannot set
/// headers). `None` for everything else (the caller goes on with the older routes); without the media folder always `None`.
pub(crate) fn bench(path: &str, query: &str) -> Option<Reply> {
    let dir = media_dir()?;
    let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
    let token = query.split('&').any(|p| {
        p.split_once('=')
            .is_some_and(|(k, v)| k == "X-Plex-Token" && !v.is_empty())
    });
    let missing = || Reply(404, "text/plain", Vec::new());
    let denied = || Reply(401, "text/plain", b"token missing".to_vec());
    match parts.as_slice() {
        ["library", "metadata", key] if key.starts_with("90") => {
            let body = read(&dir, &format!("plex-{key}.json"))?;
            let inner = String::from_utf8(body).ok()?;
            Some(Reply(200, "application/json", meta(&[inner]).into_bytes()))
        }
        ["library", "metadata", "80", "allLeaves"] => {
            // The file is a JSON array of the episodes' metadata objects.
            let text = String::from_utf8(read(&dir, "plex-leaves-80.json")?).ok()?;
            let inner = text
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_owned();
            Some(Reply(200, "application/json", meta(&[inner]).into_bytes()))
        }
        ["library", "parts", key, _, _file] if key.starts_with("90") => {
            if !token {
                return Some(denied());
            }
            let media = String::from_utf8(read(&dir, &format!("plex-{key}.media"))?).ok()?;
            let kind = match media.rsplit('.').next().unwrap_or("") {
                "mp4" => "video/mp4",
                "mkv" => "video/x-matroska",
                _ => "application/octet-stream",
            };
            Some(read(&dir, &media).map_or_else(missing, |b| Reply(200, kind, b)))
        }
        ["library", "streams", id] => {
            let prefix = format!("plex-stream-{id}.");
            let name = std::fs::read_dir(&dir)
                .ok()?
                .flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|n| n.starts_with(&prefix))?;
            if !token {
                return Some(denied());
            }
            Some(read(&dir, &name).map_or_else(missing, |b| Reply(200, "text/plain", b)))
        }
        _ => None,
    }
}

pub fn handles(path: &str) -> bool {
    path.starts_with("/library/")
        || path.starts_with("/hubs/")
        || path == "/identity"
        || path.starts_with("/playlists")
        || path.starts_with("/:/")
}

fn container(inner: &str) -> String {
    format!(r#"{{"MediaContainer":{{{inner}}}}}"#)
}

fn meta(rows: &[String]) -> String {
    container(&format!(
        r#""size":{n},"totalSize":{n},"offset":0,"Metadata":[{r}]"#,
        n = rows.len(),
        r = rows.join(",")
    ))
}

const NAMES: [&str; 3] = ["Plex Eins", "Plex Zwei", "Plex Drei"];

fn movie_row(k: usize) -> String {
    let n = k - 10;
    let offset = if n == 1 {
        r#","viewOffset":600000,"lastViewedAt":1700000000"#
    } else {
        ""
    };
    format!(
        r#"{{"ratingKey":"{k}","guid":"{}","type":"movie","title":"{}","year":{},"duration":5400000,"thumb":"/library/metadata/{k}/thumb/1","art":"/library/metadata/{k}/art/1","addedAt":{}{offset}}}"#,
        guid_of(k),
        NAMES[n],
        2018 + n,
        1700000000 + n * 1000
    )
}

/// The Plex guid of bench movie `k` (what plex.tv's watchlist knows it by; the last part is the watchlist key).
fn guid_of(k: usize) -> String {
    format!("plex://movie/5d776b59ad5437001f79c6{k:02x}")
}

fn show_row() -> String {
    r#"{"ratingKey":"20","type":"show","title":"Plex Serie","year":2019,"leafCount":3,"viewedLeafCount":1,"childCount":1,"thumb":"/library/metadata/20/thumb/1","art":"/library/metadata/20/art/1","addedAt":1700004000}"#.into()
}

fn season_row() -> String {
    r#"{"ratingKey":"21","type":"season","title":"Staffel 1","index":1,"parentRatingKey":"20","parentTitle":"Plex Serie","leafCount":3,"viewedLeafCount":1,"thumb":"/library/metadata/21/thumb/1"}"#.into()
}

fn episode_row(n: usize) -> String {
    let viewed = if n == 1 {
        r#","viewCount":1,"lastViewedAt":1700000500"#
    } else {
        ""
    };
    format!(
        r#"{{"ratingKey":"3{n}","type":"episode","title":"Plex Folge {n}","index":{n},"parentIndex":1,"parentRatingKey":"21","grandparentRatingKey":"20","grandparentTitle":"Plex Serie","parentTitle":"Staffel 1","duration":1800000,"thumb":"/library/metadata/3{n}/thumb/1","grandparentThumb":"/library/metadata/20/thumb/1","Media":[{{"id":{n},"duration":1800000,"container":"mkv","Part":[{{"id":{n},"key":"/library/parts/3{n}/1/file.mkv","container":"mkv","size":900000,"Stream":[{{"id":{n}1,"streamType":1,"codec":"h264","index":0,"height":720,"width":1280}},{{"id":{n}2,"streamType":2,"selected":true,"codec":"aac","index":1,"channels":2,"languageCode":"eng","displayTitle":"English (AAC Stereo)"}}]}}]}}]{viewed}}}"#
    )
}

/// The full movie from the Plex tests (one Metadata object with media, streams, people, markers), under another key
/// and with the title and year of the list row (`movie_row`), so a list and its detail page agree.
fn movie_full_row(k: usize) -> String {
    let n = k - 10;
    let obj = include_str!("../../crates/swiftly-plex/tests/fixtures/movie.json");
    let inner = obj
        .split_once(r#""Metadata":["#)
        .map_or("", |(_, r)| r)
        .trim_end()
        .trim_end_matches('}')
        .trim_end_matches('}')
        .trim_end_matches(']')
        .to_owned();
    inner
        .replacen(
            r#""ratingKey":"1""#,
            &format!(r#""ratingKey":"{k}","guid":"{}""#, guid_of(k)),
            1,
        )
        .replace("/library/metadata/1/", &format!("/library/metadata/{k}/"))
        .replacen(
            r#""title":"Testfilm""#,
            &format!(r#""title":"{}""#, NAMES[n]),
            1,
        )
        .replacen(
            r#""titleSort":"Testfilm""#,
            &format!(r#""titleSort":"{}""#, NAMES[n]),
            1,
        )
        .replacen(r#""year":"2020""#, &format!(r#""year":{}"#, 2018 + n), 1)
}

fn show_full() -> String {
    meta(&[r#"{"ratingKey":"20","type":"show","title":"Plex Serie","year":2019,"summary":"Eine Serie.","leafCount":3,"viewedLeafCount":1,"childCount":1,"thumb":"/library/metadata/20/thumb/1","art":"/library/metadata/20/art/1","Genre":[{"id":"5","tag":"Drama"}]}"#.into()])
}

fn collection_row() -> String {
    r#"{"ratingKey":"40","type":"collection","title":"Plex Sammlung","subtype":"movie","childCount":3,"thumb":"/library/collections/40/thumb/1","addedAt":1700005000}"#.into()
}

fn playlist_row() -> String {
    r#"{"ratingKey":"41","type":"playlist","title":"Plex Liste","playlistType":"video","leafCount":3,"composite":"/playlists/41/composite/1","addedAt":1700006000}"#.into()
}

fn search() -> String {
    container(&format!(
        r#""size":2,"Hub":[{{"type":"movie","title":"Movies","size":3,"Metadata":[{}]}},{{"type":"show","title":"Shows","size":1,"Metadata":[{}]}}]"#,
        (10..13).map(movie_row).collect::<Vec<_>>().join(","),
        show_row()
    ))
}

/// A Plex answer for `path`, or `None` for a path this fixture does not know (the caller answers 404).
pub fn answer(path: &str, query: &str) -> Option<String> {
    let key = |p: &str| {
        path.strip_prefix(p)
            .and_then(|r| r.split('/').next())
            .map(str::to_owned)
    };
    Some(match path {
        "/identity" => identity(&machine()),
        "/library/sections" => container(
            r#""size":2,"Directory":[{"key":"1","type":"movie","title":"Filme","uuid":"u1"},{"key":"2","type":"show","title":"Serien","uuid":"u2"}]"#,
        ),
        "/library/sections/1/all" => meta(&filtered_movies(query)),
        "/library/sections/1/recentlyAdded" => meta(&(10..13).map(movie_row).collect::<Vec<_>>()),
        "/library/sections/2/all" | "/library/sections/2/recentlyAdded" => meta(&[show_row()]),
        "/library/sections/1/genre" | "/library/sections/2/genre" => {
            container(r#""size":1,"Directory":[{"key":"5","title":"Drama"}]"#)
        }
        "/library/sections/1/collections" => meta(&[collection_row()]),
        "/library/sections/2/collections" => container(r#""size":0"#),
        "/playlists" => meta(&[playlist_row()]),
        "/library/collections/40/children" | "/playlists/41/items" => {
            meta(&(10..13).map(movie_row).collect::<Vec<_>>())
        }
        "/hubs/continueWatching/items" => meta(&[movie_row(11), episode_row(1)]),
        "/library/onDeck" => meta(&[episode_row(2)]),
        "/hubs/search" => search(),
        "/library/metadata/20" => show_full(),
        "/library/metadata/20/children" => meta(&[season_row()]),
        "/library/metadata/21/children" | "/library/metadata/20/allLeaves" => {
            meta(&(1..4).map(episode_row).collect::<Vec<_>>())
        }
        p if p.ends_with("/similar") || p.ends_with("/extras") => container(r#""size":0"#),
        p if p.starts_with("/library/metadata/") && p.matches('/').count() == 3 => {
            // One key, or a comma-separated batch in the order asked (python-plexapi base.py / playlist.py).
            let keys = key("/library/metadata/")?;
            let rows: Vec<String> = keys
                .split(',')
                .filter_map(|k| match k.parse::<usize>().ok()? {
                    n @ 10..=12 => Some(movie_full_row(n)),
                    n @ 31..=33 => Some(episode_row(n - 30)),
                    21 => Some(season_row()),
                    _ => None,
                })
                .collect();
            if rows.is_empty() {
                return None;
            }
            meta(&rows)
        }
        _ => return None,
    })
}

/// A query value, percent-decoded.
fn decoded(v: &str) -> String {
    let b = v.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => match u8::from_str_radix(&v[i + 1..i + 3], 16) {
                Ok(x) => {
                    out.push(x);
                    i += 3;
                }
                Err(_) => {
                    out.push(b'%');
                    i += 1;
                }
            },
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|p| {
        p.split_once('=')
            .filter(|(k, _)| *k == key)
            .map(|(_, v)| decoded(v))
    })
}

/// The film library with the filters the Merkliste lookups send: `guid=a,b` and `id=k1,k2` pick titles, `unwatched=1`
/// and `inProgress=1` filter them (film 11 is the one in progress). Without any of them: all three films.
fn filtered_movies(query: &str) -> Vec<String> {
    let guids = param(query, "guid");
    let ids = param(query, "id");
    (10..13)
        .filter(|k| {
            guids
                .as_deref()
                .is_none_or(|l| l.split(',').any(|g| g == guid_of(*k)))
                && ids
                    .as_deref()
                    .is_none_or(|l| l.split(',').any(|i| i == k.to_string()))
                && (param(query, "inProgress").as_deref() != Some("1") || *k == 11)
                && (param(query, "unwatched").as_deref() != Some("1") || *k != 11)
        })
        .map(movie_row)
        .collect()
}

// ---- plex.tv watchlist (discover and metadata provider hosts) -----------------------------------------------------

/// The account watchlist: guids, newest first (`None` = not touched yet, the seed), and whether plex.tv is "down".
static WATCHLIST: std::sync::Mutex<(Option<Vec<String>>, bool)> =
    std::sync::Mutex::new((None, false));

/// What the account has on its watchlist at the start: film 12, a title this server does not have, film 11.
fn seed() -> Vec<String> {
    vec![
        guid_of(12),
        "plex://movie/5d776b59ad5437001f79c6ff".to_owned(),
        guid_of(11),
    ]
}

fn watch_row(guid: &str) -> String {
    let key = guid.rsplit('/').next().unwrap_or_default();
    let title = (10..13)
        .find(|k| guid_of(*k) == guid)
        .map_or("Nur bei Plex", |k| NAMES[k - 10]);
    format!(
        r#"{{"ratingKey":"{key}","guid":"{guid}","type":"movie","title":"{title}","year":2019}}"#
    )
}

/// The plex.tv watchlist routes of the discover/metadata provider (`SWIFTLY_PLEX_FIXTURE` points both hosts here), in the
/// shapes `crates/swiftly-plex/tests/watchlist.rs` and python-plexapi (myplex.py:924-1017) use:
/// `GET /library/sections/watchlist/all`, `PUT /actions/addToWatchlist|removeFromWatchlist?ratingKey=<key>` (empty 200),
/// `GET /library/metadata/<key>/userState`. Test switches: `POST /__plextv/down` (every route above answers 503),
/// `/__plextv/up`, `/__plextv/reset` (seed list, up).
pub(crate) fn watchlist(method: &str, path: &str, query: &str) -> Option<Reply> {
    let mut state = WATCHLIST.lock().ok()?;
    match path {
        "/__plextv/down" => {
            state.1 = true;
            return Some(Reply(200, "text/plain", b"plex.tv down".to_vec()));
        }
        "/__plextv/up" => {
            state.1 = false;
            return Some(Reply(200, "text/plain", b"plex.tv up".to_vec()));
        }
        "/__plextv/reset" => {
            *state = (None, false);
            return Some(Reply(200, "text/plain", b"reset".to_vec()));
        }
        _ => {}
    }
    let is_state = path.starts_with("/library/metadata/") && path.ends_with("/userState");
    if !(path == "/library/sections/watchlist/all"
        || path.starts_with("/actions/") && path.ends_with("Watchlist")
        || is_state)
    {
        return None;
    }
    if state.1 {
        return Some(Reply(503, "text/plain", b"plex.tv is down".to_vec()));
    }
    let list = state.0.get_or_insert_with(seed);
    let json = |s: String| Some(Reply(200, "application/json", s.into_bytes()));
    match (method, path) {
        ("GET", "/library/sections/watchlist/all") => {
            let rows: Vec<String> = list.iter().map(|g| watch_row(g)).collect();
            json(meta(&rows))
        }
        ("PUT" | "POST", "/actions/addToWatchlist" | "/actions/removeFromWatchlist") => {
            let guid = format!("plex://movie/{}", param(query, "ratingKey")?);
            list.retain(|g| *g != guid);
            if path.ends_with("addToWatchlist") {
                list.insert(0, guid);
            }
            Some(Reply(200, "application/json", Vec::new()))
        }
        ("GET", p) if is_state => {
            let key = p.split('/').nth(3).unwrap_or_default();
            let on = list.iter().any(|g| g.ends_with(&format!("/{key}")));
            json(container(if on {
                r#""UserState":[{"watchlistedAt":1700000000}]"#
            } else {
                r#""UserState":[{}]"#
            }))
        }
        _ => Some(Reply(405, "text/plain", b"not a watchlist route".to_vec())),
    }
}

// ---- plex.tv (live sign-in runs) ---------------------------------------------------------------------------------

/// When the code was made; the account "confirms" it six seconds later, so a run can look at the waiting page first.
static PIN_MADE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);

/// The two servers of the account; both address this fixture itself (`base`), so the sign-in ends on a server that answers.
fn resources(base: &str) -> String {
    let base = if base.is_empty() {
        "http://127.0.0.1:9"
    } else {
        base
    };
    format!(
        r#"[{{"clientIdentifier":"plexfx","name":"Wohnzimmer","provides":"server","owned":true,"presence":true,"connections":[{{"uri":"{base}","local":true}}]}},{{"clientIdentifier":"m2","name":"Kino","provides":"server","owned":false,"sourceTitle":"Oma","presence":true,"connections":[{{"uri":"{base}","local":false}}]}}]"#
    )
}

/// Who the server says it is (`GET /identity`). `SWIFTLY_FIXTURE_PLEX_MACHINE=<id>`: another device than the one the account
/// knows (`plexfx`), as when a router gave the remembered home address away; plex.tv's list keeps naming `plexfx`.
fn machine() -> String {
    std::env::var("SWIFTLY_FIXTURE_PLEX_MACHINE").unwrap_or_else(|_| "plexfx".to_owned())
}

fn identity(machine: &str) -> String {
    container(&format!(
        r#""size":0,"claimed":false,"machineIdentifier":"{machine}","version":"1.43.0.0""#
    ))
}

/// plex.tv's list for `SWIFTLY_FIXTURE_PLEX_ADDRESSES=https://127.0.0.1:18443,http://127.0.0.1:18443`: one server
/// (`plexfx`) with these public addresses. `SWIFTLY_FIXTURE_PLEX_HTTPS_ONLY=1`: the server demands https.
fn resources_at(addresses: &str, https_only: bool) -> String {
    let connections: Vec<String> = addresses
        .split(',')
        .map(str::trim)
        .filter(|a| !a.is_empty())
        .map(|uri| {
            let protocol = uri.split(':').next().unwrap_or("http");
            format!(r#"{{"protocol":"{protocol}","uri":"{uri}","local":false,"relay":false}}"#)
        })
        .collect();
    format!(
        r#"[{{"clientIdentifier":"plexfx","name":"Wohnzimmer","provides":"server","owned":true,"presence":true,"httpsRequired":{https_only},"connections":[{}]}}]"#,
        connections.join(",")
    )
}

/// The short code of the `made`th sign-in of this run (from 1): a new one looks different (F-10).
fn pin_code(made: usize) -> String {
    let letter = char::from(b'M' + u8::try_from(made.saturating_sub(1) % 12).unwrap_or(0));
    format!("K7Q{letter}XXXX")
}

static PINS_MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The address of a server that takes every connection and never answers (one per run, only on this machine).
fn silent_base() -> &'static str {
    static BASE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
            return "http://127.0.0.1:9".to_owned();
        };
        let port = listener.local_addr().map(|a| a.port()).unwrap_or(9);
        std::thread::spawn(move || {
            let held: Vec<_> = listener.incoming().collect();
            drop(held);
        });
        format!("http://127.0.0.1:{port}")
    })
}

/// The plex.tv routes the sign-in asks (`SWIFTLY_PLEX_FIXTURE` points every Plex host at this server): the code
/// (`expiresIn` 900), the confirmation, the Home profiles (Mama has a PIN, "1234"), the profile switch and two servers.
///
/// `SWIFTLY_FIXTURE_PLEX_MODE` (one word) shapes the account for the state runs: `expired` (the code poll answers 404),
/// `empty` (no servers), `unreachable` (the servers' address refuses connections), `silent` (the servers' address takes a
/// connection and never answers), `silent-account` (plex.tv itself takes the question for the servers and never answers). A protected profile switch answers
/// 401 unless the query carries the right PIN, like plex.tv does.
pub(crate) fn account(method: &str, path: &str, query: &str) -> Option<Reply> {
    let mode = std::env::var("SWIFTLY_FIXTURE_PLEX_MODE").unwrap_or_default();
    let json = |s: &str| Some(Reply(200, "application/json", s.as_bytes().to_vec()));
    match (method, path) {
        ("POST", "/api/v2/pins") => {
            *PIN_MADE.lock().ok()? = Some(std::time::Instant::now());
            let made = PINS_MADE.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            json(&format!(
                r#"{{"id":7,"code":"{}","expiresIn":900}}"#,
                pin_code(made)
            ))
        }
        ("GET", "/api/v2/pins/7") if mode == "expired" => Some(Reply(
            404,
            "application/json",
            br#"{"errors":[{"code":1020,"message":"Code not found or expired"}]}"#.to_vec(),
        )),
        ("GET", "/api/v2/pins/7") => {
            let ready = PIN_MADE
                .lock()
                .ok()?
                .is_some_and(|t| t.elapsed() >= std::time::Duration::from_secs(6));
            let code = pin_code(PINS_MADE.load(std::sync::atomic::Ordering::SeqCst));
            let token = if ready {
                r#","authToken":"acct-token""#
            } else {
                ""
            };
            json(&format!(
                r#"{{"id":7,"code":"{code}","expiresIn":900{token}}}"#
            ))
        }
        ("GET", "/api/v2/user") => {
            json(r#"{"id":1,"uuid":"u1","title":"paul@plex.test","username":"paul"}"#)
        }
        ("GET", "/api/v2/home/users") => {
            let base = std::env::var("SWIFTLY_PLEX_FIXTURE").unwrap_or_default();
            json(&format!(
                r#"{{"users":[{{"id":"1","uuid":"u1","title":"Paul","protected":false,"admin":true,"thumb":"{base}/Users/u1/Images/Primary"}},{{"id":"2","uuid":"u2","title":"Mama","protected":true}}]}}"#
            ))
        }
        ("POST", p)
            if p.starts_with("/api/v2/home/users/u2/switch") && !query.contains("pin=1234") =>
        {
            Some(Reply(401, "application/json", b"{}".to_vec()))
        }
        ("POST", p) if p.starts_with("/api/v2/home/users/") && p.ends_with("/switch") => {
            json(r#"{"authToken":"mama-token"}"#)
        }
        ("GET", "/api/v2/resources") => {
            let base = std::env::var("SWIFTLY_PLEX_FIXTURE").unwrap_or_default();
            match mode.as_str() {
                "empty" => json("[]"),
                "unreachable" => json(&resources("http://127.0.0.1:9")),
                "silent" => json(&resources(silent_base())),
                "silent-account" => {
                    std::thread::sleep(std::time::Duration::from_secs(600));
                    None
                }
                _ => match std::env::var("SWIFTLY_FIXTURE_PLEX_ADDRESSES") {
                    Ok(addresses) => json(&resources_at(
                        &addresses,
                        std::env::var("SWIFTLY_FIXTURE_PLEX_HTTPS_ONLY").is_ok_and(|v| v == "1"),
                    )),
                    Err(_) => json(&resources(&base)),
                },
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_protected_profile_switch_needs_the_pin() {
        let wrong = super::account("POST", "/api/v2/home/users/u2/switch", "pin=0000").unwrap();
        assert_eq!(wrong.0, 401);
        let right = super::account("POST", "/api/v2/home/users/u2/switch", "pin=1234").unwrap();
        assert_eq!(right.0, 200);
        let open = super::account("POST", "/api/v2/home/users/u1/switch", "").unwrap();
        assert_eq!(open.0, 200);
    }

    #[test]
    fn every_new_code_looks_different() {
        assert_eq!(super::pin_code(1), "K7QMXXXX");
        assert_eq!(super::pin_code(2), "K7QNXXXX");
        assert_eq!(super::pin_code(12), "K7QXXXXX");
        assert_eq!(super::pin_code(13), "K7QMXXXX");
    }

    #[test]
    fn a_server_can_name_two_public_addresses_and_be_another_device() {
        let list = super::resources_at("https://127.0.0.1:18443, http://127.0.0.1:18443", true);
        assert!(
            list.contains(r#"{"protocol":"https","uri":"https://127.0.0.1:18443","local":false"#),
            "{list}"
        );
        assert!(
            list.contains(r#"{"protocol":"http","uri":"http://127.0.0.1:18443","local":false"#),
            "{list}"
        );
        assert!(
            list.contains(r#""clientIdentifier":"plexfx""#)
                && list.contains(r#""httpsRequired":true"#),
            "{list}"
        );
        assert!(super::identity("fremd").contains(r#""machineIdentifier":"fremd""#));
    }

    #[test]
    fn a_silent_server_takes_the_connection_and_says_nothing() {
        use std::io::{Read, Write};
        let address = super::silent_base().trim_start_matches("http://");
        let mut stream = std::net::TcpStream::connect(address).unwrap();
        stream.write_all(b"GET /identity HTTP/1.1\r\n\r\n").unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_millis(400)))
            .unwrap();
        assert!(stream.read(&mut [0_u8; 8]).is_err(), "it must not answer");
        assert_eq!(super::silent_base(), format!("http://{address}"));
    }

    #[test]
    fn the_watchlist_adds_removes_lists_and_can_go_down() {
        let _ = super::watchlist("POST", "/__plextv/reset", "");
        let body = |r: crate::fixture_server::Reply| String::from_utf8(r.2).unwrap();
        let list =
            |g: &str| body(super::watchlist("GET", "/library/sections/watchlist/all", g).unwrap());
        let seed = list("");
        assert!(
            seed.contains("Plex Drei")
                && seed.contains("Nur bei Plex")
                && seed.contains("Plex Zwei"),
            "{seed}"
        );
        let k = super::guid_of(10);
        let key = k.rsplit('/').next().unwrap().to_owned();
        let state = |key: &str| {
            body(
                super::watchlist("GET", &format!("/library/metadata/{key}/userState"), "").unwrap(),
            )
        };
        assert!(state(&key).contains("{}"), "{}", state(&key));
        let add = super::watchlist(
            "PUT",
            "/actions/addToWatchlist",
            &format!("ratingKey={key}"),
        )
        .unwrap();
        assert_eq!(add.0, 200);
        assert!(state(&key).contains("watchlistedAt"));
        assert!(list("").starts_with(&format!("{{\"MediaContainer\":{{\"size\":4,\"totalSize\":4,\"offset\":0,\"Metadata\":[{{\"ratingKey\":\"{key}\"")));
        super::watchlist(
            "PUT",
            "/actions/removeFromWatchlist",
            &format!("ratingKey={key}"),
        )
        .unwrap();
        assert!(state(&key).contains("{}"));
        super::watchlist("POST", "/__plextv/down", "").unwrap();
        for (m, p) in [
            ("GET", "/library/sections/watchlist/all"),
            ("PUT", "/actions/addToWatchlist"),
        ] {
            assert_eq!(super::watchlist(m, p, "ratingKey=x").unwrap().0, 503, "{p}");
        }
        assert!(super::watchlist("GET", "/library/sections/1/all", "").is_none());
        super::watchlist("POST", "/__plextv/reset", "").unwrap();
        assert_eq!(
            super::watchlist("GET", "/library/sections/watchlist/all", "")
                .unwrap()
                .0,
            200
        );
    }

    #[test]
    fn the_film_library_answers_the_merkliste_lookups() {
        let g = super::guid_of(11).replace(':', "%3A").replace('/', "%2F");
        let guid_ask = format!(
            "guid={g}%2C{}",
            super::guid_of(12).replace(':', "%3A").replace('/', "%2F")
        );
        let n = |q: &str| super::filtered_movies(q).len();
        assert_eq!(n(""), 3);
        assert_eq!(n(&guid_ask), 2);
        assert_eq!(n("id=10%2C12"), 2);
        assert_eq!(n("inProgress=1"), 1);
        assert_eq!(n("unwatched=1"), 2);
        assert_eq!(n(&format!("{guid_ask}&inProgress=1")), 1);
    }

    #[test]
    fn a_batch_of_keys_answers_like_a_real_server_and_the_detail_year_is_the_list_year() {
        // A real PMS answers `/library/metadata/12,10,11` (python-plexapi base.py/playlist.py join keys with commas).
        let batch =
            super::answer("/library/metadata/12,10,11", "").expect("a batch of keys is answered");
        assert_eq!(batch.matches(r#""ratingKey":""#).count(), 3, "{batch}");
        let pos = |t: &str| batch.find(t).unwrap_or(usize::MAX);
        assert!(
            pos("Plex Drei") < pos("Plex Eins") && pos("Plex Eins") < pos("Plex Zwei"),
            "requested order: {batch}"
        );
        // Eins 2018, Zwei 2019, Drei 2020: the detail row says what the list row says.
        for (k, year) in [(10, 2018), (11, 2019), (12, 2020)] {
            let one = super::answer(&format!("/library/metadata/{k}"), "").unwrap();
            assert!(
                one.contains(&format!(r#""year":{year}"#))
                    || one.contains(&format!(r#""year":"{year}""#)),
                "{k}: {one}"
            );
            assert!(
                !one.contains(r#""year":"2020""#) || year == 2020,
                "{k}: {one}"
            );
        }
        assert!(
            super::answer("/library/metadata/99,98", "").is_none(),
            "no known key: 404"
        );
    }

    #[test]
    fn the_sign_in_servers_point_at_the_fixture_itself() {
        let list = super::resources("http://127.0.0.1:4242");
        assert_eq!(list.matches("http://127.0.0.1:4242").count(), 2, "{list}");
        assert!(!list.contains("127.0.0.1:9\""), "{list}");
    }
}
