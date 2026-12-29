//! Where somebody stopped without network in the old Linux and Windows app (up to 1.0.9), as far as the server was not told.
//!
//! `nachmeldungen.json` lies in the folder of the settings and has the form this app keeps its own in ([`PendingReport`]),
//! but names the account by its user id alone. The entries join the waiting ones of this app, where the newer of two wins,
//! and go out the same way: the server is asked first, and what it knows from later stays.
//!
//! An account is done once (a note of its own in [`TAKEN`](crate::old_app_settings::TAKEN)), so nothing is sent again. An
//! entry whose user id is not signed in, or is on two servers, waits in the old file.

use crate::old_app_settings::{Places, key_for, read_small};
use swiftly_jellyfin::{PendingReport, PostReportRules};
use swiftly_settings::{KeyValueStore, StoreError};

const FILE: &str = "nachmeldungen.json";

/// 2025-01-01: the old app is younger, so a time before that comes from a wrong clock.
const EARLIEST: f64 = 1_735_689_600.0;

/// Takes the waiting stops over; `now` is seconds since 1970 and `done` the notes. `None`: no file, an unreadable one, or
/// some of it still waits for its account.
pub(crate) fn take<S: KeyValueStore + ?Sized>(
    p: &Places<'_, S>,
    done: &mut Vec<String>,
    now: f64,
) -> Option<Result<(), StoreError>> {
    let old: Vec<PendingReport> =
        serde_json::from_slice(&read_small(&p.config.join(FILE))?).ok()?;
    let mut waits = false;
    let mut mine = Vec::new();
    let mut notes = Vec::new();
    for mut report in old {
        let note = format!("stops|{}", report.account);
        if done.contains(&note) {
            continue;
        }
        let Some(key) = key_for(&report.account, p.accounts) else {
            waits = true;
            continue;
        };
        if !notes.contains(&note) {
            notes.push(note);
        }
        report.account = key;
        report.taken_over = true;
        if !(EARLIEST..=now).contains(&report.moment) {
            report.moment = PendingReport::UNKNOWN_MOMENT;
        }
        mine.push(report);
    }
    if !mine.is_empty() {
        let joined = crate::live_play::try_change_pending(p.settings, |all| {
            mine.into_iter()
                .fold(all, |all, report| PostReportRules::record(report, &all))
        });
        if let Err(e) = joined {
            return Some(Err(e));
        }
    }
    done.extend(notes);
    (!waits).then_some(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::old_app_settings::{Part, TAKEN, run};
    use crate::testdir::TestDir;
    use std::path::Path;
    use swiftly_library::MemoryKeyValue;
    use swiftly_settings::{MemoryStore, Value};

    const A: (&str, &str) = ("https://a.example", "u1");
    const B: (&str, &str) = ("https://b.example", "u2");
    /// 2026-02-01, as the old app wrote it: seconds since 2001.
    const FEBRUARY: f64 = 791_596_800.0;
    const SINCE_1970: f64 = 978_307_200.0;

    /// The file as the old app wrote it: title, user id, position, time.
    fn lay(dir: &Path, all: &[(&str, &str, i64, f64)]) {
        let rows: Vec<_> = all
            .iter()
            .map(|(id, user, ticks, at)| {
                serde_json::json!({ "itemID": id, "konto": user, "ticks": ticks, "wann": at })
            })
            .collect();
        std::fs::write(dir.join(FILE), serde_json::to_string(&rows).unwrap()).unwrap();
    }

    fn start(dir: &Path, store: &MemoryStore, signed_in: &[(&str, &str)]) -> Vec<Part> {
        let signed_in: Vec<(String, String)> = signed_in
            .iter()
            .map(|(server, user)| ((*server).to_owned(), (*user).to_owned()))
            .collect();
        run(&Places {
            old_home: dir,
            config: dir,
            tracks: &dir.join("none.plist"),
            settings: store,
            lists: &MemoryKeyValue::default(),
            accounts: &signed_in,
        })
    }

    /// The waiting stops: account, title, position, time since 1970.
    fn waiting(store: &MemoryStore) -> Vec<(String, String, i64, f64)> {
        let text = store.get_string("pending.reports").unwrap_or("[]".into());
        serde_json::from_str::<Vec<PendingReport>>(&text)
            .unwrap()
            .into_iter()
            .map(|r| (r.account, r.item_id, r.ticks, r.moment))
            .collect()
    }

    fn stop(account: &str, id: &str, ticks: i64, at: f64) -> (String, String, i64, f64) {
        (account.into(), id.into(), ticks, at)
    }

    #[test]
    fn a_stop_joins_the_waiting_ones_once_also_after_the_rest_was_taken() {
        let dir = TestDir::new("swiftly-old-stops");
        lay(&dir, &[("film", "u1", 700, FEBRUARY)]);
        let was = std::fs::read(dir.join(FILE)).unwrap();
        let store = MemoryStore::new();
        let before = ["look", "choices", "downloads", "subtitleDefault"];
        let before = before.map(str::to_owned).to_vec();
        store.set(TAKEN, Value::StrList(before)).unwrap();
        assert_eq!(start(&dir, &store, &[A]), [Part::Stops]);
        let at = FEBRUARY + SINCE_1970;
        assert_eq!(
            waiting(&store),
            [stop("https://a.example|u1", "film", 700, at)]
        );
        let kept = store.get_string("pending.reports").unwrap();
        assert!(
            serde_json::from_str::<Vec<PendingReport>>(&kept).unwrap()[0].taken_over,
            "it gives way to a server without a time"
        );
        // Sent since: it does not come back.
        store.remove("pending.reports").unwrap();
        assert!(start(&dir, &store, &[A]).is_empty());
        assert!(waiting(&store).is_empty());
        assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), was);
    }

    #[test]
    fn a_newer_stop_of_this_app_stays() {
        let dir = TestDir::new("swiftly-old-stops-newer");
        lay(
            &dir,
            &[("film", "u1", 700, FEBRUARY), ("show", "u1", 5, FEBRUARY)],
        );
        let store = MemoryStore::new();
        let (key, at) = ("https://a.example|u1", FEBRUARY + SINCE_1970);
        let here = [
            PendingReport::new("film", key, 900, at + 60.0),
            PendingReport::new("show", key, 1, at - 60.0),
        ];
        let text = serde_json::to_string(&here).unwrap();
        store.set("pending.reports", Value::Str(text)).unwrap();
        start(&dir, &store, &[A]);
        assert_eq!(
            waiting(&store),
            [stop(key, "film", 900, at + 60.0), stop(key, "show", 5, at)]
        );
    }

    #[test]
    fn each_account_gets_its_own_and_an_unknown_one_waits() {
        let dir = TestDir::new("swiftly-old-stops-two");
        lay(
            &dir,
            &[("film", "u1", 1, FEBRUARY), ("film", "u2", 2, FEBRUARY)],
        );
        let store = MemoryStore::new();
        let at = FEBRUARY + SINCE_1970;
        // The second user id is on two servers: not guessed.
        let twice = [A, B, ("https://c.example", "u2")];
        assert!(start(&dir, &store, &twice).is_empty());
        let first = stop("https://a.example|u1", "film", 1, at);
        assert_eq!(waiting(&store), [first]);
        // The first one is through by now and is not taken again with the second.
        store.remove("pending.reports").unwrap();
        assert_eq!(start(&dir, &store, &[A, B]), [Part::Stops]);
        assert_eq!(
            waiting(&store),
            [stop("https://b.example|u2", "film", 2, at)]
        );
    }

    #[test]
    fn a_time_that_cannot_be_right_is_no_time() {
        let dir = TestDir::new("swiftly-old-stops-clock");
        lay(&dir, &[("early", "u1", 1, 5.0), ("late", "u1", 2, 9e9)]);
        let store = MemoryStore::new();
        start(&dir, &store, &[A]);
        let key = "https://a.example|u1";
        assert_eq!(
            waiting(&store),
            [
                stop(key, "early", 1, PendingReport::UNKNOWN_MOMENT),
                stop(key, "late", 2, PendingReport::UNKNOWN_MOMENT)
            ]
        );
    }

    #[test]
    fn a_file_that_cannot_be_read_is_looked_at_again() {
        let dir = TestDir::new("swiftly-old-stops-damaged");
        let store = MemoryStore::new();
        std::fs::write(dir.join(FILE), "[{\"itemID\":").unwrap();
        assert!(start(&dir, &store, &[A]).is_empty());
        lay(&dir, &[("film", "u1", 1, FEBRUARY)]);
        assert_eq!(start(&dir, &store, &[A]), [Part::Stops]);
        assert_eq!(waiting(&store).len(), 1);
    }
}
