//! The order of the Start rows from the profile of an older version to the page: what the person had arranged there
//! stands on Start and on the settings page alike, and an order made here goes first.
#![allow(clippy::unwrap_used)]
#![cfg(not(target_os = "macos"))]

use crate::common;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use swiftly_desktop::home_data::{self, Scenario};
use swiftly_desktop::live::{self, Core, Wiring};
use swiftly_desktop::seerr_start;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_settings::{KeyValueStore as _, Value};
use swiftly_vm::{HomeEdit, HomeIntent, SettingsIntent};

const USER: &str = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
const BASIC: [&str; 4] = ["weiterschauen", "naechsteFolge", "neueFilme", "neueSerien"];
const OLD: [&str; 4] = ["neueSerien", "naechsteFolge", "weiterschauen", "neueFilme"];

/// Twelve titles of one kind.
fn titles(kind: &str, id: &str) -> String {
    let all: Vec<String> = (1..=12)
        .map(|i| {
            format!(
                r#"{{"Id":"{id}{i}","Name":"{id} {i}","Type":"{kind}","SeriesId":"{id}-of-{i}","SeriesName":"{id} {i}","DateCreated":"2026-01-{i:02}T00:00:00Z"}}"#
            )
        })
        .collect();
    format!(r#"{{"Items":[{}],"TotalRecordCount":12}}"#, all.join(","))
}

/// A server with something in every fixed row.
fn serve() -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut s in l.incoming().flatten() {
            std::thread::spawn(move || {
                let mut buf = [0u8; 8192];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = head.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let body = if target.contains("Resume") {
                    titles("Movie", "begun")
                } else if target.contains("NextUp") {
                    titles("Episode", "next")
                } else if target.contains("IncludeItemTypes=Movie") || target.contains("=film1") {
                    // The new films are asked for twice: which ones, then these with everything.
                    titles("Movie", "film")
                } else if target.contains("IncludeItemTypes=Series") {
                    titles("Series", "show")
                } else {
                    r#"{"Items":[],"TotalRecordCount":0}"#.to_owned()
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            });
        }
    });
    format!("http://{addr}")
}

/// Runs the test again in a process with its own settings folder; there it gets that folder.
fn alone(name: &str) -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("SWIFTLY_CONFIG_DIR") {
        return Some(dir.into());
    }
    let dir = std::env::temp_dir().join(format!("swiftly-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            &swiftly_test_support::test_name(module_path!(), name),
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SWIFTLY_CONFIG_DIR", &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    swiftly_test_support::assert_one_test_ran(&out);
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    None
}

/// The profile of the GTK app in `dir`, signed in to `servers` (the first is in front), with these choices of the rows.
fn old_profile(dir: &Path, servers: &[&str], order: &[&str], off: &[&str]) {
    let from = common::manifest_dir().join("tests/fixtures/update/gtk-1.0.9");
    std::fs::create_dir_all(dir).unwrap();
    let accounts: Vec<serde_json::Value> = servers
        .iter()
        .map(|s| {
            serde_json::json!({
                "accessToken": "made-up-token", "userID": USER, "userName": "test", "serverURL": s,
            })
        })
        .collect();
    let accounts = serde_json::json!({
        "konten": accounts, "aktiveKennung": format!("{}|{USER}", servers[0]),
    });
    std::fs::write(dir.join("konten.json"), accounts.to_string()).unwrap();
    std::fs::copy(from.join("aktiveArt"), dir.join("aktiveArt")).unwrap();
    let mut choices: serde_json::Value =
        serde_json::from_slice(&std::fs::read(from.join("wahlen.json")).unwrap()).unwrap();
    choices["startReihen"] = serde_json::json!(order);
    choices["startAus"] = serde_json::json!(off);
    choices["neuzugaengeGetrennt"] = true.into();
    std::fs::write(dir.join("wahlen.json"), choices.to_string()).unwrap();
}

fn start() -> Arc<Core> {
    Arc::new(Core::open_with(None).unwrap())
}

/// The fixed rows Start shows, loaded afresh from the stored settings.
fn on_start(core: &Arc<Core>) -> Vec<String> {
    let cx = swiftly_ui::Cx::deterministic();
    let device = swiftly_images::Device::Mac;
    let loader = swiftly_images::ImageLoader::new(Arc::clone(&core.net), None, device);
    let hub = swiftly_desktop::hub::ImageHub::new(Box::new(loader), &cx, 1.0, device);
    let account = core.account().unwrap();
    live::install(Some(Rc::new(Wiring::new(Arc::clone(core), account, hub))));
    let home = home_data::home_vm(Scenario::Ready);
    home.send(HomeIntent::Load);
    home_data::wait_settled(&home);
    let rows = home
        .rails()
        .rails
        .iter()
        .map(|r| r.id.clone())
        .filter(|id| !id.starts_with("genre:"))
        .collect();
    live::install(None);
    rows
}

fn page(core: &Arc<Core>) -> SettingsScreen {
    let env = swiftly_ui::Env::new(
        swiftly_layout::Size::new(1280.0, 800.0),
        1.0,
        swiftly_ui::Idiom::Desktop,
    );
    SettingsScreen::live(env, swiftly_ui::Cx::deterministic(), core, true)
}

/// The fixed rows as the settings page lists them.
fn on_the_page(core: &Arc<Core>) -> Vec<String> {
    page(core)
        .vm()
        .home()
        .rows
        .iter()
        .map(|r| r.id.clone())
        .filter(|id| BASIC.contains(&id.as_str()))
        .collect()
}

/// Puts `source` where `onto` stands, as on the settings page.
fn drop_on(core: &Arc<Core>, source: &str, onto: &str) {
    page(core)
        .vm()
        .send(SettingsIntent::Home(HomeEdit::Drop {
            source: source.into(),
            onto: onto.into(),
        }))
        .unwrap();
}

#[test]
fn the_order_of_the_old_app_stands_on_start_and_on_the_page() {
    let Some(dir) = alone("the_order_of_the_old_app_stands_on_start_and_on_the_page") else {
        return;
    };
    old_profile(&dir, &[&serve()], &OLD, &[]);
    for _ in 0..2 {
        let core = start();
        assert_eq!(on_the_page(&core), OLD);
        assert_eq!(on_start(&core), OLD);
    }
}

#[test]
fn without_an_own_order_the_rows_stand_as_usual() {
    let Some(dir) = alone("without_an_own_order_the_rows_stand_as_usual") else {
        return;
    };
    old_profile(&dir, &[&serve()], &[], &[]);
    let core = start();
    assert_eq!(on_the_page(&core), BASIC);
    assert_eq!(on_start(&core), BASIC);
}

/// Also for a person who arranged the rows in a version that did not show the old order.
#[test]
fn an_order_made_here_goes_before_the_old_one() {
    let Some(dir) = alone("an_order_made_here_goes_before_the_old_one") else {
        return;
    };
    old_profile(&dir, &[&serve()], &OLD, &[]);
    let core = start();
    drop_on(&core, "neueFilme", "neueSerien");
    let own = ["neueFilme", "neueSerien", "naechsteFolge", "weiterschauen"];
    assert_eq!(on_start(&core), own);
    // The old list says something else again.
    let old = OLD.iter().map(|r| (*r).to_owned()).collect();
    core.settings
        .set("startReihen", Value::StrList(old))
        .unwrap();
    drop(core);
    let core = start();
    assert_eq!(on_the_page(&core), own);
    assert_eq!(on_start(&core), own);
}

#[test]
fn a_row_switched_off_stays_off() {
    let Some(dir) = alone("a_row_switched_off_stays_off") else {
        return;
    };
    old_profile(&dir, &[&serve()], &OLD, &["naechsteFolge"]);
    let core = start();
    assert_eq!(
        on_start(&core),
        ["neueSerien", "weiterschauen", "neueFilme"]
    );
}

/// Rows the old list does not name follow in their usual order; a name that is no row any more changes nothing.
#[test]
fn rows_the_old_list_does_not_know_follow_as_usual() {
    let Some(dir) = alone("rows_the_old_list_does_not_know_follow_as_usual") else {
        return;
    };
    old_profile(
        &dir,
        &[&serve()],
        &["gone", "neueSerien", "weiterschauen"],
        &[],
    );
    let core = start();
    let rows = ["neueSerien", "weiterschauen", "naechsteFolge", "neueFilme"];
    assert_eq!(on_the_page(&core), rows);
    assert_eq!(on_start(&core), rows);
}

#[test]
fn every_server_has_the_old_order_until_it_gets_its_own() {
    let Some(dir) = alone("every_server_has_the_old_order_until_it_gets_its_own") else {
        return;
    };
    let (one, two) = (serve(), serve());
    old_profile(&dir, &[&one, &two], &OLD, &[]);
    let core = start();
    let go = |to: &str| {
        let all = core.accounts_list();
        let entry = all.iter().find(|e| e.server == to).unwrap();
        assert!(core.switch_account(&entry.key));
        // As the pages do it for the profile in front.
        seerr_start::start(&core);
    };
    seerr_start::start(&core);
    assert_eq!(on_start(&core), OLD);
    go(&two);
    assert_eq!(on_start(&core), OLD);
    drop_on(&core, "weiterschauen", "neueSerien");
    let own = ["weiterschauen", "neueSerien", "naechsteFolge", "neueFilme"];
    assert_eq!(on_start(&core), own);
    go(&one);
    assert_eq!(on_start(&core), OLD);
    assert_eq!(on_the_page(&core), OLD);
    go(&two);
    assert_eq!(on_start(&core), own);
}
