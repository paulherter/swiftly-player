#![cfg(feature = "supporter-key")]
#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Test vectors copied by script from the Swift package tests (the Kotlin test reads the same files).
pub const V1: &[(&str, &str)] = &[
    (
        "vectorSequenceStudio",
        "SS1-AEAAEUIIAERUKZ4JVPG66WTPYOVSATJOII2WK2NMFNM37V6KE4X4YMOOISMZS6NKFSRIJOM6SYNN34YKVYCUQA4GWIHGKYC4YE7ZPGJT2QTAWYGPZTBZFW2X5537IMULGSYGUCQ",
    ),
    (
        "vectorTestNoName",
        "SS1-AEAQCUII73OLVGDWKQZBBJP7SXWSHCM5FD24Z52JS344LP2I7IDQ4BSWAUFQ5I5H37GMARLXTSJWOTHCWQ2MXYWXVVRELN7J2GVKWHFIR77CCPNHJTX2AELO3ECA",
    ),
    (
        "swiftlyNamed",
        "SS1-AEAACUIIAERUKZ4JVPG66WTPYOVSATJOHT74FE6ZQWPVOTNBNRAGYEYWF3FYDXEAILFQHKMFHXC4FJM6UR7GZE7RD5EXKJAWARVEV3WB7NO3QHNLW3RMZ6WG6FPGJE3G2D7CUDY",
    ),
    (
        "swiftlyNoName",
        "SS1-AEAACUII73OLVGDWKQZBADOQ45NZ2ZMFV5WXBR2ATF4RDQZ76ELHWKSRRBY27BTOXLHVLCVWCEUNKLWGMBXXY4FMHYY5EHMZZPGOAQ5PWEZNVV674XKP26UWMAGQ",
    ),
    (
        "swiftlyTest",
        "SS1-AEAQCUIIAAAAAAAAAAAP7PN7NFXJNTY6XH2E7HVUU7XJEG3RRKDN6LNYO64UY4XCPN5TDQCZUTACXRCVL6CFN4DCU3FRANOK6F2CGOOZKNLW6JCPTNHDG5EHX4DQ",
    ),
    (
        "swiftlyDayZero",
        "SS1-AEAACAAA7777777777776MIT5BJNB5POZ5EHNXMZ3LAXULVFU2OKWPOKCBAUKF4GIWONQ5GOEJ2SFUI6IEQ3U2LMWO2RF2XFIQYTNYZM5RVIMU62XHOAED44GAFQ",
    ),
    (
        "swiftlyLongName",
        "SS1-AEAACUIIAERUKZ4JVPG67Q5JYOU4HKODVHB2TQ5JYOU4HKODVHB2TQ5JYOU4HKODVHB2TQ5JYOU4HKODVHB2TQ5JYOU4HKODVFNMZCVNJTHY4HCU7GNHM7MRTRERWWGMPPLUCXFCC6KU77GGOPQ3RJZ5RGVQDBV3MFDGBT64VS5Z64BQDFAQP24NABENTXPFLWWK2MIB",
    ),
    (
        "sequenceStudio",
        "SS1-AEAAEUIIAERUKZ4JVPG66QLON36ICZIEVBI2ZSG3TWDIGAM3F674LN32XVPLS4MRXKV5UXT6D2Q2FECX4HSYBYPA6P6V6RXTUK2H4JYVQ3URDQU7YFJ5GOLO5HYDHVAI",
    ),
    (
        "version2",
        "SS1-AIAACUIIAERUKZ4JVPG67CYL7MW6SX7VV6TRTBETNXVADAWF44UDCB52ZBBGLCAIJ76Q6XI56RNDJSO5PZEIFTZUQGQFRIL4QGPKITIXSDZGCIH6SGFMMPNNEQDQ",
    ),
    (
        "unknownApp",
        "SS1-AEAASUIIAERUKZ4JVPG674UWNT3YOQTW4JWS7CFGIL5UMGAGXZ4PLARVXFTMTKDOZ3O4ST22H723L6PFH2WSZF6GNSXQV4GUO2P362YPUUAHAJ46E4CSJBYRNQAA",
    ),
    (
        "badUTF8Name",
        "SS1-AEAACUIIAERUKZ4JVPG67776AXSI4PE6Z6WO3I3QY2SGEU5JFHEB7X47MFJI3KIDULB6D426IGCN4ZJUM5Q43COCK2K2TIXG33U4H6GCV4TC5KAXDAMISBEE34GZSDI",
    ),
    (
        "nameTooLong",
        "SS1-AEAACUIIAERUKZ4JVPG666DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4HQ6DYPB4MQRXNEZYOIMXNBQFAXSZTTAVP2KHMJP3KENMS6QQUGOBSC6QQPSVJ6METPVH6GWQMDK7SLT2B7RZLSZTKCSCMRFXF3KLQ6D5MDXCRBY",
    ),
    (
        "headOnly",
        "SS1-AEAACUIIAERUKZ4JVPGTSS75FL3JWBFD2SXL7K3BU22X63RFUV7U55FYGQFFRG6GIPKX6KKFYJOVZHP6YFOL3HNGCKTSORJ7CQX6NXXRGN2S2BB3BVJUZS4LBM",
    ),
];
pub const V2: &[(&str, &str)] = &[
    (
        "monthly",
        "SS2-AIAACAKRBBISOAAREIZUIVLGO6EJTKV3ZTO65722N7B2WICNF3VXWHLLDQOVVU6UNFIEFEBC2EJZ7HTDYFTQ63RSH5W55ZLFZZL5AY2GQEBGUIFKT5DSDMC7WI4FHJSAAXDLBFOKR2DH2NC5565OHLIP",
    ),
    (
        "monthlyLater",
        "SS2-AIAACAKRBBIUMAAREIZUIVLGO6EJTKV3ZTO65722N7B2WICNFZQPX5RFPZNR7F2QXLFUGUIWZ4KDBFBREJNBTKLXJBIX35NN3C6RDKFN25MTNWSDRGPBAQ3INH2TIOGXKUOOR5WE7DUVKBQJ5G4YX6QB",
    ),
    (
        "lifetime",
        "SS2-AIAACASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAAHDD6WZNFCPGHPSRYLTY46EOCMCQPD7HWRLPQ2ALYGOGHETIIDG2WKJXHZOG6ZXT6CNFHISLXS5C7QNROB6W3CRGYQYTKLEVSSJ4UAS",
    ),
    (
        "lifetimeTest",
        "SS2-AIAQCASRBAAAB77O3XGLXKUZRB3WMVKEGMRBCAFEKIVZPSPBPNLQIYYZKR4IB6RODDCCFVB3P7NC5ARBF2ROUZ3TDJGNURUP2Z53XUZLXPD36X7BZL4JX5BJWM2G6JVBTYEZOWCASE5Q6",
    ),
    (
        "otherApp",
        "SS2-AIAAEASRBAAAAAAREIZUIVLGO6EJTKV3ZTO6574WLEGQ2BL33KQDBU5LMGRMF4S3TQO3TVNLLKZ6HEXJA3X66OUNIES53NNXBWBEEMK5JQZOKNXMYTHAT2CYEIDMPEXWJQVYGHESCVNQQ",
    ),
];

use swiftly_support::supporter_key::*;

const ISSUED: i64 = 1_792_281_600_000; // 2026-10-18
const EXPIRES: i64 = 1_794_960_000_000; // 2026-11-18

fn v1(name: &str) -> &'static str {
    V1.iter().find(|(k, _)| *k == name).unwrap().1
}
fn v2(name: &str) -> &'static str {
    V2.iter().find(|(k, _)| *k == name).unwrap().1
}
fn test_key() -> [u8; 32] {
    decode_public_key(TEST_PUBLIC_KEY_BASE64).unwrap()
}
fn check(text: &str, app: u8, allow_test: bool) -> Result<License, Failure> {
    verify(text, &test_key(), app, allow_test, ISSUED)
}
fn fail(text: &str) -> Failure {
    check(text, 1, false).unwrap_err()
}

#[test]
fn valid_keys_read_like_kotlin() {
    let l = check(v1("swiftlyNamed"), 1, false).unwrap();
    assert_eq!(
        (l.issued_at_ms, l.id.as_str(), l.name.as_deref()),
        (ISSUED, "0123456789abcdef", Some("Zoë M."))
    );
    assert!(l.is_legacy && l.plan == "lifetime" && l.expires_at_ms.is_none());
    let l = check(v1("swiftlyNoName"), 1, false).unwrap();
    assert_eq!((l.id.as_str(), l.name), ("fedcba9876543210", None));
    assert_eq!(
        check(v1("swiftlyDayZero"), 1, false).unwrap().issued_at_ms,
        0
    );
    assert_eq!(
        check(v1("swiftlyLongName"), 1, false)
            .unwrap()
            .name
            .unwrap(),
        "é".repeat(24)
    );
}

#[test]
fn app_test_and_malformed_rules() {
    assert_eq!(fail(v1("vectorSequenceStudio")), Failure::WrongApp);
    assert_eq!(check(v1("vectorSequenceStudio"), 2, false).unwrap().app, 2);
    assert_eq!(fail(v1("sequenceStudio")), Failure::WrongApp);
    assert_eq!(fail(v1("swiftlyTest")), Failure::TestKey);
    assert_eq!(fail(v1("vectorTestNoName")), Failure::TestKey);
    assert!(check(v1("swiftlyTest"), 1, true).unwrap().is_test);
    assert_eq!(fail(v1("version2")), Failure::UnsupportedVersion);
    assert_eq!(fail(v1("unknownApp")), Failure::UnknownApp);
    assert_eq!(fail(v1("badUTF8Name")), Failure::BadName);
    assert_eq!(fail(v1("nameTooLong")), Failure::BadName);
    assert_eq!(fail(v1("headOnly")), Failure::TooShort);
}

#[test]
fn forgiving_paste() {
    let key = v1("swiftlyNamed");
    let expected = check(key, 1, false).unwrap();
    let groups: Vec<String> = key.as_bytes()[4..]
        .chunks(5)
        .map(|c| String::from_utf8(c.to_vec()).unwrap())
        .collect();
    assert_eq!(
        check(
            &format!("  ss1-{}\n", groups.join("-").to_lowercase()),
            1,
            false
        )
        .unwrap(),
        expected
    );
    assert_eq!(
        check(&format!("\tSS1-{}  ", groups.join(" ")), 1, false).unwrap(),
        expected
    );
    assert_eq!(
        check(&format!("Ss1-{}", groups.join("\n")), 1, false).unwrap(),
        expected
    );
    assert_eq!(check(&key.to_lowercase(), 1, false).unwrap(), expected);
    assert_eq!(check(&format!("{key}\0"), 1, false).unwrap(), expected);
    assert_eq!(check(&format!("{key} "), 1, false).unwrap(), expected); // trim() removes spaces
}

#[test]
fn tampering_and_truncation_fail() {
    let key = v1("swiftlyNamed");
    let mut chars: Vec<char> = key.chars().collect();
    for i in (4..chars.len() - 1).step_by(23) {
        let old = chars[i];
        chars[i] = if old == 'A' { 'B' } else { 'A' };
        assert!(
            check(&chars.iter().collect::<String>(), 1, false).is_err(),
            "position {i}"
        );
        chars[i] = old;
    }
    for bad in [&key[..key.len() - 1], &key[..key.len() - 8], &key[..40]] {
        assert!(check(bad, 1, false).is_err());
    }
    assert!(check(&format!("{key}A"), 1, false).is_err());
    assert!(check(&format!("{key}AAAAAAAA"), 1, false).is_err());
    assert_eq!(fail(""), Failure::Empty);
    assert_eq!(fail("   \n "), Failure::Empty);
    assert_eq!(fail("SS1-"), Failure::TooShort);
    assert_eq!(fail("SS1-AAAA"), Failure::TooShort);
    assert!(check(&format!("SS2-{}", &key[4..]), 1, false).is_err());
    assert_eq!(fail(&format!("SS1{}", &key[4..])), Failure::WrongPrefix);
    assert_eq!(fail(&format!("SS1-{}0", &key[4..])), Failure::BadEncoding);
    assert_eq!(fail(&format!("SS1-{}!", &key[4..])), Failure::BadEncoding);
    assert_eq!(fail(&format!("SS1-{}", "A".repeat(500))), Failure::TooLong);
    assert_eq!(fail(&format!("ſs1-{}", &key[4..])), Failure::WrongPrefix);
    assert_eq!(
        fail(&format!("SS1-{}", key[4..].replace('A', "Ａ"))),
        Failure::BadEncoding
    );
}

#[test]
fn ss2_plans_and_expiry() {
    let monthly = read(v2("monthly"), &test_key(), 1, false).unwrap();
    assert_eq!(
        (monthly.plan, monthly.issued_at_ms, monthly.expires_at_ms),
        ("monthly", ISSUED, Some(EXPIRES))
    );
    assert_eq!(
        (monthly.id.as_str(), monthly.name.as_deref()),
        ("00112233445566778899aabbccddeeff", Some("Zoë M."))
    );
    assert!(monthly.is_active(EXPIRES - 1) && !monthly.is_active(EXPIRES));
    assert!(verify(v2("monthly"), &test_key(), 1, false, EXPIRES - 60_000).is_ok());
    assert_eq!(
        verify(v2("monthly"), &test_key(), 1, false, EXPIRES),
        Err(Failure::Expired)
    );
    let life = read(v2("lifetime"), &test_key(), 1, false).unwrap();
    assert!(life.plan == "lifetime" && life.expires_at_ms.is_none() && life.name.is_none());
    assert_eq!(life.id, "ffeeddccbbaa99887766554433221100");
    assert!(verify(v2("lifetime"), &test_key(), 1, false, i64::MAX / 2).is_ok());
    assert_eq!(
        read(v2("lifetimeTest"), &test_key(), 1, false),
        Err(Failure::TestKey)
    );
    assert!(
        read(v2("lifetimeTest"), &test_key(), 1, true)
            .unwrap()
            .is_test
    );
    assert_eq!(
        read(v2("otherApp"), &test_key(), 1, false),
        Err(Failure::WrongApp)
    );
    assert!(
        read(
            &format!("SS1-{}", &v2("monthly")[4..]),
            &test_key(),
            1,
            false
        )
        .is_err()
    );
    // Production key refuses a key signed by the test pair.
    assert!(verify_now(v2("monthly"), ISSUED).is_err());
    assert_eq!(
        read(
            &format!("  {}\n", v2("lifetime").to_lowercase()),
            &test_key(),
            1,
            false
        )
        .unwrap()
        .id,
        life.id
    );
    let mut chars: Vec<char> = v2("monthly").chars().collect();
    for i in (4..chars.len() - 1).step_by(17) {
        let old = chars[i];
        chars[i] = if old == 'A' { 'B' } else { 'A' };
        assert!(
            check(&chars.iter().collect::<String>(), 1, false).is_err(),
            "position {i}"
        );
        chars[i] = old;
    }
}

#[test]
fn keys_and_base32() {
    assert!(verify(v1("swiftlyNamed"), &[7; 32], 1, false, 0).is_err());
    assert_eq!(
        read(v1("swiftlyNamed"), &[], 1, false),
        Err(Failure::BadPublicKey)
    );
    assert!(decode_public_key("broken").is_none());
    assert!(decode_public_key("AAAA").is_none());
    assert_eq!(public_key().len(), 32);
    assert_eq!(base32_decode(b"MY"), Some(vec![0x66]));
    assert_eq!(base32_decode(b"MZ"), None);
    assert_eq!(base32_decode(b"M"), None);
    assert_eq!(base32_decode(b"my-"), Some(vec![0x66]));
}

// ---- the keeper: what a pasted key leaves on the device -------------------------------------------------------------

mod keeper {
    use super::*;
    use std::sync::Arc;
    use swiftly_settings::{KeyValueStore, MemoryStore, StoreError, Value};
    use swiftly_support::support::{Source, SupportPlan, SupportStatus, SupportStore};
    use swiftly_support::supporter_keeper::{CHECKED, KEY, KeyKeeper, Refresh, question};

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

    fn keeper(store: &Shared) -> KeyKeeper<Shared> {
        KeyKeeper::with_public_key(store.clone(), test_key().to_vec(), false)
    }

    #[test]
    fn a_good_key_makes_a_supporter_that_survives_a_restart() {
        let store = Shared::default();
        let l = keeper(&store).activate(v2("lifetime"), ISSUED).unwrap();
        assert_eq!(l.plan, "lifetime");
        let support = SupportStore::new(store.clone());
        assert!(support.status().is_supporter());
        assert_eq!(support.plan(), Some(SupportPlan::Lifetime));
        assert_eq!(
            support.status(),
            SupportStatus::Supporter {
                source: Source::Key,
                since: Some(ISSUED as f64 / 1000.0)
            }
        );
        // A new keeper over the same store (the next start) still knows the key and the licence.
        let again = keeper(&store);
        assert_eq!(again.stored_key().as_deref(), Some(v2("lifetime")));
        assert_eq!(again.license().unwrap().id, l.id);
        again.apply_expiry(ISSUED + 1000);
        assert!(support.status().is_supporter());
    }

    #[test]
    fn a_refused_key_changes_nothing() {
        let store = Shared::default();
        assert_eq!(
            keeper(&store).activate("SS2-AAAA", ISSUED).unwrap_err(),
            Failure::TooShort
        );
        assert_eq!(
            keeper(&store).activate("", ISSUED).unwrap_err(),
            Failure::Empty
        );
        assert_eq!(
            keeper(&store)
                .activate(v2("lifetimeTest"), ISSUED)
                .unwrap_err(),
            Failure::TestKey
        );
        assert_eq!(
            keeper(&store).activate(v2("monthly"), EXPIRES).unwrap_err(),
            Failure::Expired
        );
        assert!(keeper(&store).stored_key().is_none());
        assert!(!SupportStore::new(store).status().is_supporter());
    }

    /// A settings file on a full disk: the values are kept for this run, every write says no while `full` is set.
    #[derive(Clone, Default)]
    struct FullDisk {
        values: Arc<MemoryStore>,
        full: Arc<std::sync::atomic::AtomicBool>,
    }
    impl FullDisk {
        fn written(&self) -> Result<(), StoreError> {
            if self.full.load(std::sync::atomic::Ordering::SeqCst) {
                Err(std::io::Error::from(std::io::ErrorKind::StorageFull).into())
            } else {
                Ok(())
            }
        }
    }
    impl KeyValueStore for FullDisk {
        fn get(&self, key: &str) -> Option<Value> {
            self.values.get(key)
        }
        fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
            self.values.set(key, value)?;
            self.written()
        }
        fn remove(&self, key: &str) -> Result<(), StoreError> {
            self.values.remove(key)?;
            self.written()
        }
        fn keys(&self) -> Vec<String> {
            self.values.keys()
        }
    }

    #[test]
    fn a_key_on_a_full_disk_makes_no_supporter_and_leaves_the_one_before() {
        let store = FullDisk::default();
        let keeper = KeyKeeper::with_public_key(store.clone(), test_key().to_vec(), false);
        let full = |on| store.full.store(on, std::sync::atomic::Ordering::SeqCst);
        full(true);
        assert_eq!(
            keeper.activate(v2("lifetime"), ISSUED).unwrap_err(),
            Failure::DiskFull
        );
        assert!(keeper.stored_key().is_none());
        assert!(!SupportStore::new(store.clone()).status().is_supporter());
        full(false);
        keeper.activate(v2("monthly"), ISSUED).unwrap();
        full(true);
        assert_eq!(
            keeper.activate(v2("lifetime"), ISSUED).unwrap_err(),
            Failure::DiskFull
        );
        assert_eq!(keeper.stored_key().as_deref(), Some(v2("monthly")));
        let support = SupportStore::new(store.clone());
        assert_eq!(support.plan(), Some(SupportPlan::Monthly));
    }

    #[test]
    fn a_monthly_key_that_ran_out_withdraws_only_a_key_status() {
        let store = Shared::default();
        keeper(&store).activate(v2("monthly"), ISSUED).unwrap();
        let support = SupportStore::new(store.clone());
        assert_eq!(support.plan(), Some(SupportPlan::Monthly));
        keeper(&store).apply_expiry(EXPIRES - 1);
        assert!(support.status().is_supporter());
        keeper(&store).apply_expiry(EXPIRES);
        assert!(!support.status().is_supporter());
        assert_eq!(support.plan(), None);
        // A status that came from a store is never touched by a key.
        support
            .set_status(SupportStatus::Supporter {
                source: Source::Store,
                since: None,
            })
            .unwrap();
        keeper(&store).apply_expiry(EXPIRES + 10_000_000_000);
        assert!(support.status().is_supporter());
    }

    const DAY: i64 = 86_400_000;
    const HOUR: i64 = 3_600_000;
    const LATER: i64 = 1_797_638_400_000;
    const MONTHLY_ID: &str = "00112233445566778899aabbccddeeff";

    /// Asks when it is time, with the shop's `answer` (`None`: no network), as a host does.
    fn refresh(store: &Shared, now: i64, answer: Option<(u16, &str)>) -> Refresh {
        let Some(id) = keeper(store).due(now) else {
            return Refresh::NotDue;
        };
        match answer {
            Some((status, body)) => keeper(store).answered(&id, status, body, now),
            None => Refresh::Failed,
        }
    }
    fn active(key: &str) -> String {
        format!(r#"{{"state":"active","key":"{}"}}"#, v2(key))
    }
    fn with(key: &str) -> Shared {
        let store = Shared::default();
        keeper(&store).activate(v2(key), ISSUED).unwrap();
        store
    }
    fn supporter(store: &Shared) -> bool {
        SupportStore::new(store.clone()).status().is_supporter()
    }
    fn holds(store: &Shared, key: &str) -> bool {
        keeper(store).stored_key().as_deref() == Some(v2(key))
    }

    #[test]
    fn a_renewal_near_the_last_day_replaces_the_key() {
        let store = with("monthly");
        assert_eq!(keeper(&store).due(ISSUED + HOUR), None, "just pasted");
        assert_eq!(
            keeper(&store).due(ISSUED + 5 * DAY),
            None,
            "far from the day"
        );
        let soon = EXPIRES - 5 * DAY;
        assert_eq!(keeper(&store).due(soon).as_deref(), Some(MONTHLY_ID));
        assert_eq!(question(MONTHLY_ID), format!("id={MONTHLY_ID}"));
        let answer = active("monthlyLater");
        assert_eq!(
            refresh(&store, soon, Some((200, answer.as_str()))),
            Refresh::Renewed
        );
        assert!(holds(&store, "monthlyLater"));
        assert_eq!(keeper(&store).license().unwrap().expires_at_ms, Some(LATER));
        assert_eq!(keeper(&store).due(soon + HOUR), None);
        // The day the first key ran out passes without a word.
        keeper(&store).apply_expiry(EXPIRES + DAY);
        assert!(supporter(&store));
    }

    #[test]
    fn a_clock_that_was_wrong_once_does_not_stop_the_renewal() {
        let store = with("monthly");
        let wrong = (EXPIRES + 60 * DAY) / 1000;
        store.set(CHECKED, Value::Str(wrong.to_string())).unwrap();
        let answer = active("monthlyLater");
        assert_eq!(
            refresh(&store, EXPIRES - 5 * DAY, Some((200, answer.as_str()))),
            Refresh::Renewed
        );
    }

    #[test]
    fn a_late_renewal_brings_the_status_back() {
        let store = with("monthly");
        keeper(&store).apply_expiry(EXPIRES);
        assert!(!supporter(&store));
        assert_eq!(refresh(&store, EXPIRES, None), Refresh::Failed);
        assert!(holds(&store, "monthly") && !supporter(&store));
        let answer = active("monthlyLater");
        assert_eq!(
            refresh(&store, EXPIRES + DAY, Some((200, answer.as_str()))),
            Refresh::Renewed
        );
        assert!(supporter(&store));
        assert_eq!(SupportStore::new(store).plan(), Some(SupportPlan::Monthly));
    }

    #[test]
    fn a_refund_removes_the_key_and_a_cancelled_one_runs_to_its_day() {
        let store = with("lifetime");
        let revoked = Some((200, r#"{"state":"revoked"}"#));
        assert_eq!(refresh(&store, ISSUED + 10 * DAY, revoked), Refresh::NotDue);
        assert_eq!(
            refresh(&store, ISSUED + 31 * DAY, revoked),
            Refresh::Revoked
        );
        assert!(store.get(KEY).is_none() && !supporter(&store));

        let store = with("monthly");
        let ended = Some((200, r#"{"state":"ended"}"#));
        assert_eq!(refresh(&store, EXPIRES - DAY, ended), Refresh::Ended);
        assert!(holds(&store, "monthly") && supporter(&store));
        assert_eq!(refresh(&store, EXPIRES, ended), Refresh::Ended);
        assert!(!supporter(&store));
    }

    /// The desktop lost the looks at every start and every hour, until the connection was asked again.
    #[test]
    fn a_support_from_another_device_is_not_the_keys_to_end() {
        fn received(store: &Shared) -> bool {
            store.get("held").is_some()
        }
        let beside = |store: &Shared| keeper(store).beside(received);
        for state in ["ended", "revoked", "active"] {
            let store = with("monthly");
            store.set("held", Value::Bool(true)).unwrap();
            let own = SupportStore::new(store.clone());
            own.set_plan(Some(SupportPlan::Lifetime)).unwrap();
            let untouched = || supporter(&store) && own.plan() == Some(SupportPlan::Lifetime);
            beside(&store).apply_expiry(EXPIRES + DAY);
            assert!(untouched(), "{state}: at start");
            let body = match state {
                "active" => active("monthly"),
                _ => format!(r#"{{"state":"{state}"}}"#),
            };
            let id = beside(&store).due(EXPIRES + DAY).unwrap();
            beside(&store).answered(&id, 200, &body, EXPIRES + DAY);
            assert!(untouched(), "{state}: after the answer");
            // The key itself follows the shop all the same.
            assert_eq!(store.get(KEY).is_none(), state == "revoked");
            // Without the other device the key that ran out ends its support as ever.
            store.remove("held").unwrap();
            if state != "revoked" {
                beside(&store).apply_expiry(EXPIRES + DAY);
                assert!(!supporter(&store), "{state}: alone again");
            }
        }
    }

    #[test]
    fn foreign_older_and_damaged_keys_are_ignored() {
        for (own, end, answer) in [
            ("monthly", EXPIRES, active("lifetime")),
            ("monthlyLater", LATER, active("monthly")),
            ("monthly", EXPIRES, active("monthly")),
            (
                "monthly",
                EXPIRES,
                r#"{"state":"active","key":"SS2-AAAA"}"#.into(),
            ),
            ("monthly", EXPIRES, r#"{"state":"active"}"#.into()),
        ] {
            let store = with(own);
            assert_eq!(
                refresh(&store, end - DAY, Some((200, answer.as_str()))),
                Refresh::Unchanged
            );
            assert!(holds(&store, own) && supporter(&store));
        }
    }

    #[test]
    fn errors_and_unknown_answers_change_nothing() {
        let now = ISSUED + 40 * DAY;
        for (status, body, asked_again) in [
            (500, r#"{"state":"revoked"}"#, true),
            (200, "not json", true),
            (200, r#"{"key":"x"}"#, true),
            (200, r#"{"state":"unknown"}"#, false),
        ] {
            let store = with("lifetime");
            refresh(&store, now, Some((status, body)));
            assert!(holds(&store, "lifetime") && supporter(&store));
            assert_eq!(keeper(&store).due(now + HOUR).is_some(), asked_again);
        }
    }

    #[test]
    fn an_answer_about_a_key_that_was_replaced_meanwhile_is_dropped() {
        let store = with("monthly");
        let id = keeper(&store).due(EXPIRES - DAY).unwrap();
        keeper(&store)
            .activate(v2("lifetime"), EXPIRES - DAY)
            .unwrap();
        assert_eq!(
            keeper(&store).answered(&id, 200, r#"{"state":"revoked"}"#, EXPIRES - DAY),
            Refresh::Unchanged
        );
        assert!(holds(&store, "lifetime") && supporter(&store));
    }

    #[test]
    fn a_key_of_another_app_never_replaces_a_stored_one() {
        let store = Shared::default();
        assert!(!keeper(&store).adopt("SS2-AAAA", ISSUED));
        assert!(!keeper(&store).adopt(v2("otherApp"), ISSUED));
        assert!(store.get(KEY).is_none());
        // One that has run out comes along and can be renewed at once.
        assert!(keeper(&store).adopt(v2("monthly"), EXPIRES + DAY));
        assert!(!supporter(&store));
        assert!(keeper(&store).due(EXPIRES + DAY).is_some());
        assert!(!keeper(&store).adopt(v2("lifetime"), EXPIRES + DAY));
        assert!(holds(&store, "monthly"));
    }
}
