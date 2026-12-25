//! What the files of the old Windows/Linux app ([`crate::legacy_import`]) still hold of an account that signs out: its entry
//! with the token, its Seerr session, and the own headers of a server nobody needs any more. A sign-out clears them
//! there too, so the next take-over does not bring the account back.
//!
//! Only sign-ins go. The downloads, their list and the settings of the old app are not looked at. A file that cannot be read,
//! or does not look like the old app's, stays byte for byte.

use std::io::ErrorKind;
use std::path::Path;

use serde_json::Value as Json;
use swiftly_accounts::{Account, AccountBundle, identity_of_address};
use swiftly_jellyfin::OwnHeaders;
use swiftly_net::Url;
use swiftly_seerr::SeerrAccess;

/// The accounts of the old app, one file per kind of server.
const ACCOUNTS: [&str; 3] = ["konten.json", "konten.emby.json", "konten.plex.json"];
/// The single account from before there were several.
const SINGLE: &str = "sitzung.json";
const SEERR: &str = "seerr.json";
const HEADERS: &str = "eigenkoepfe.json";

/// Every file of the old app that holds a sign-in.
pub(crate) const FILES: [&str; 6] = [
    ACCOUNTS[0],
    ACCOUNTS[1],
    ACCOUNTS[2],
    SINGLE,
    SEERR,
    HEADERS,
];

/// Who signs out.
pub(crate) struct Gone<'a> {
    /// The account's key in the bundles.
    pub(crate) key: &'a str,
    pub(crate) user_id: &'a str,
    /// The address of its server.
    pub(crate) server: &'a str,
    /// Nobody is left on that server: what signed out there earlier goes as well.
    pub(crate) last: bool,
    /// The servers still in use.
    pub(crate) others: &'a [Url],
}

/// Host and folder of an address: the same server also after a move to https or to another port.
fn place(address: &str) -> Option<(String, String)> {
    let url = Url::parse(address).ok()?;
    let folder = url.path().trim_end_matches('/').to_lowercase();
    Some((url.host_str()?.to_lowercase(), folder))
}

/// `emby:` or `plex:` at the front of an account key, nothing for the others.
fn kind_of(key: &str) -> &str {
    ["emby:", "plex:"]
        .into_iter()
        .find(|kind| key.starts_with(kind))
        .unwrap_or_default()
}

impl Gone<'_> {
    fn is_on_its_server(&self, address: &str) -> bool {
        place(address).is_some_and(|at| Some(at) == place(self.server))
    }

    /// Whether the entry of the old app is that account, or one of a server nobody needs any more.
    fn takes(&self, account: &Account) -> bool {
        let (key, address) = (account.account_key(), &account.session.server_url);
        if key == self.key {
            return true;
        }
        if !self.is_on_its_server(address) || kind_of(&key) != kind_of(self.key) {
            return false;
        }
        let used = || {
            let identity = identity_of_address(address);
            self.others
                .iter()
                .any(|url| identity_of_address(url.as_str()) == identity)
        };
        account.session.user_id == self.user_id || self.last && !used()
    }
}

/// The bytes of a file without the byte order mark of a Windows editor. `None`: not there or unreadable.
fn read(file: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(file).ok()?;
    Some(match bytes.strip_prefix(b"\xEF\xBB\xBF") {
        Some(rest) => rest.to_vec(),
        None => bytes,
    })
}

/// Whether the file is gone now.
fn delete(file: &Path) -> bool {
    std::fs::remove_file(file).map_or_else(|e| e.kind() == ErrorKind::NotFound, |()| true)
}

fn write(file: &Path, json: &Json) -> bool {
    serde_json::to_vec(json).is_ok_and(|bytes| swiftly_atomic::write_private(file, &bytes).is_ok())
}

/// Takes the account out of the account files. `false`: a file could not be written, ask again at the next start.
pub(crate) fn forget_account(dir: &Path, gone: &Gone<'_>) -> bool {
    let mut done = true;
    for name in ACCOUNTS {
        let file = dir.join(name);
        let Some(mut json) = read(&file).and_then(|b| serde_json::from_slice::<Json>(&b).ok())
        else {
            continue;
        };
        let Some(accounts) = json.get_mut("konten").and_then(Json::as_array_mut) else {
            continue;
        };
        let parsed = |entry: &Json| serde_json::from_value::<Account>(entry.clone()).ok();
        let mut went = Vec::new();
        accounts.retain(|entry| match parsed(entry) {
            Some(account) if gone.takes(&account) => {
                went.push(account);
                false
            }
            _ => true,
        });
        if went.is_empty() {
            continue;
        }
        let next = accounts.iter().find_map(parsed);
        if accounts.is_empty() {
            done &= delete(&file);
            continue;
        }
        // Another one is in front now, named the way the file names it: by user id, or by the whole key.
        let front = json.get("aktiveKennung").and_then(Json::as_str);
        let named = |a: &Account| front == Some(&a.session.user_id);
        let by_id = went.iter().any(named);
        let by_key = went.iter().any(|a| front == Some(&*a.account_key()));
        if let Some(next) = next
            && (by_id || by_key)
        {
            let name = if by_key {
                next.account_key()
            } else {
                next.session.user_id
            };
            json["aktiveKennung"] = Json::String(name);
        }
        done &= write(&file, &json);
    }
    let single = dir.join(SINGLE);
    if read(&single)
        .and_then(|b| AccountBundle::from_old_gtk_store(&b))
        .is_some_and(|account| gone.takes(&account))
    {
        done &= delete(&single);
    }
    done
}

/// The account in front in the old app is the one the take-over gave its only Seerr session to.
fn was_in_front(dir: &Path, gone: &Gone<'_>) -> bool {
    let all = crate::legacy_import::old_bundles(&|name| read(&dir.join(name)));
    all.active()
        .is_some_and(|bundle| gone.takes(bundle.active()))
}

/// Deletes the only Seerr session of the old app if it is the one of who signs out. The file does not say whose it is:
/// `cookies` are the sessions the account has here, `kept` the ones of the others. Ask before [`forget_account`].
pub(crate) fn forget_seerr(
    dir: &Path,
    gone: &Gone<'_>,
    cookies: &[String],
    kept: &[String],
) -> bool {
    let file = dir.join(SEERR);
    let Some(old) = read(&file).and_then(|b| serde_json::from_slice::<SeerrAccess>(&b).ok()) else {
        return true;
    };
    let theirs = cookies.contains(&old.cookie)
        || gone.last && gone.others.is_empty()
        || was_in_front(dir, gone);
    if !theirs || kept.contains(&old.cookie) {
        return true;
    }
    delete(&file)
}

/// Takes the own headers of a server nobody needs any more out of the old app's table.
pub(crate) fn forget_headers(dir: &Path, server: &Url, others: &[Url]) -> bool {
    let file = dir.join(HEADERS);
    let Some(Json::Object(mut table)) = read(&file).and_then(|b| serde_json::from_slice(&b).ok())
    else {
        return true;
    };
    let gone = OwnHeaders::entries_of_server(table.keys(), server, others);
    if gone.is_empty() {
        return true;
    }
    table.retain(|key, _| !gone.contains(key));
    if table.is_empty() {
        delete(&file)
    } else {
        write(&file, &Json::Object(table))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: &str = "https://home.example.de";
    const AWAY: &str = "https://away.example.de";

    fn dir(name: &str) -> crate::testdir::TestDir {
        crate::testdir::TestDir::new(&format!("swiftly-old-sign-ins-{name}"))
    }

    fn entry(who: &str, server: &str) -> Json {
        serde_json::json!({
            "accessToken": format!("made-up-{who}"), "userID": who, "userName": who,
            "serverURL": server, "etwas": 1,
        })
    }

    fn accounts(dir: &Path, front: &str, all: &[(&str, &str)]) {
        let all: Vec<_> = all.iter().map(|(w, s)| entry(w, s)).collect();
        let json = serde_json::json!({ "konten": all, "aktiveKennung": front, "mehr": [1] });
        std::fs::write(dir.join("konten.json"), json.to_string()).unwrap();
    }

    fn json(dir: &Path, name: &str) -> Json {
        serde_json::from_slice(&std::fs::read(dir.join(name)).unwrap()).unwrap()
    }

    fn gone<'a>(key: &'a str, server: &'a str, last: bool, others: &'a [Url]) -> Gone<'a> {
        Gone {
            key,
            user_id: key.rsplit('|').next().unwrap(),
            server,
            last,
            others,
        }
    }

    #[test]
    fn only_the_entry_of_the_account_goes() {
        let dir = dir("one");
        let home = [Url::parse(HOME).unwrap(), Url::parse(AWAY).unwrap()];
        for (front, next) in [
            ("anna", "ben"),
            (
                "https://home.example.de|anna",
                "https://home.example.de|ben",
            ),
            ("ben", "ben"),
        ] {
            accounts(
                &dir,
                front,
                &[("anna", HOME), ("ben", HOME), ("anna", AWAY)],
            );
            let key = format!("{HOME}|anna");
            assert!(forget_account(&dir, &gone(&key, HOME, false, &home)));
            let left = json(&dir, "konten.json");
            let want = serde_json::json!([entry("ben", HOME), entry("anna", AWAY)]);
            assert_eq!(left["konten"], want);
            assert_eq!(left["aktiveKennung"], next);
            assert_eq!(
                left["mehr"],
                serde_json::json!([1]),
                "what is unknown stays"
            );
        }
    }

    #[test]
    fn the_last_one_takes_who_left_that_server_earlier_along() {
        let dir = dir("last");
        let others = [Url::parse(AWAY).unwrap()];
        // The app moved to https meanwhile.
        let http = "http://home.example.de:8096";
        accounts(
            &dir,
            "anna",
            &[("anna", http), ("dora", http), ("cleo", AWAY)],
        );
        let key = format!("{HOME}|anna");
        assert!(forget_account(&dir, &gone(&key, HOME, true, &others)));
        let left = json(&dir, "konten.json");
        assert_eq!(left["konten"], serde_json::json!([entry("cleo", AWAY)]));
        let key = format!("{AWAY}|cleo");
        assert!(forget_account(&dir, &gone(&key, AWAY, true, &[])));
        assert!(!dir.join("konten.json").exists());
    }

    #[test]
    fn the_single_account_of_an_old_version_goes_too() {
        let dir = dir("single");
        let single = r#"{"serverURL":"https://home.example.de","token":"made-up","benutzerID":"anna","benutzername":"anna"}"#;
        std::fs::write(dir.join(SINGLE), single).unwrap();
        let ben = format!("{HOME}|ben");
        assert!(forget_account(&dir, &gone(&ben, HOME, false, &[])));
        assert!(dir.join(SINGLE).exists());
        let anna = format!("{HOME}|anna");
        assert!(forget_account(&dir, &gone(&anna, HOME, false, &[])));
        assert!(!dir.join(SINGLE).exists());
    }

    #[test]
    fn the_seerr_session_goes_with_its_owner() {
        let dir = dir("seerr");
        let others = [Url::parse(HOME).unwrap()];
        let there = |cookies: &[&str], kept: &[&str], who: &str, last: bool, others: &[Url]| {
            accounts(&dir, "anna", &[("anna", HOME), ("ben", HOME)]);
            let old = r#"{"adresse":"https://seerr.example.de","keks":"made-up"}"#;
            std::fs::write(dir.join(SEERR), old).unwrap();
            let own = |all: &[&str]| all.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>();
            let key = format!("{HOME}|{who}");
            let gone = gone(&key, HOME, last, others);
            assert!(forget_seerr(&dir, &gone, &own(cookies), &own(kept)));
            dir.join(SEERR).exists()
        };
        assert!(there(&[], &[], "ben", false, &others), "it may be anna's");
        assert!(!there(&["made-up"], &[], "ben", false, &others));
        assert!(!there(&["newer"], &[], "anna", false, &others), "in front");
        assert!(there(&[], &["made-up"], "anna", false, &others), "in use");
        assert!(!there(&[], &[], "ben", true, &[]), "nobody is left");
    }

    #[test]
    fn the_headers_of_the_other_servers_stay() {
        let dir = dir("headers");
        let table = serde_json::json!({
            "https://home.example.de": [{"name": "X-Gate", "wert": "made-up"}],
            "http://home.example.de:80": [{"name": "X-Gate", "wert": "made-up"}],
            "https://away.example.de:443": [{"name": "X-Gate", "wert": "theirs"}],
        });
        std::fs::write(dir.join(HEADERS), table.to_string()).unwrap();
        let (home, away) = (Url::parse(HOME).unwrap(), Url::parse(AWAY).unwrap());
        assert!(forget_headers(&dir, &home, std::slice::from_ref(&away)));
        let left = json(&dir, HEADERS);
        assert_eq!(left.as_object().unwrap().len(), 1);
        assert_eq!(left["https://away.example.de:443"][0]["wert"], "theirs");
        assert!(forget_headers(&dir, &away, &[]));
        assert!(!dir.join(HEADERS).exists());
    }

    #[test]
    fn what_is_not_understood_stays_to_the_byte() {
        let dir = dir("unknown");
        let texts = [
            "",
            "{\"konten\":",
            "[]",
            "{\"konten\":[{\"wer\":\"?\"}]}",
            "\u{1}x",
        ];
        let (home, key) = (Url::parse(HOME).unwrap(), format!("{HOME}|anna"));
        for text in texts {
            for name in FILES {
                std::fs::write(dir.join(name), text).unwrap();
            }
            let gone = gone(&key, HOME, true, &[]);
            assert!(forget_seerr(&dir, &gone, &[], &[]));
            assert!(forget_account(&dir, &gone));
            assert!(forget_headers(&dir, &home, &[]));
            for name in FILES {
                let left = std::fs::read_to_string(dir.join(name)).unwrap();
                assert_eq!(left, text, "{name}");
            }
        }
    }
}
