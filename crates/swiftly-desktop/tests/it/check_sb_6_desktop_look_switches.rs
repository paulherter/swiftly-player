//! sB-6: the desktop Settings page shows the switches "Fortschritt auf Kacheln" (fortschritt), "Alphabetische Suche in Listen"
//! (alphabetAn) and "Titel als Logo" (titelAlsLogo). A visible switch must do something on the desktop: either a desktop
//! source file reads it (the icon table in settings_screen.rs does not count), or the real desktop page does not show the
//! row. Changed with "reference is now Catalyst build 61": Catalyst shows "Titel als Logo", so the desktop shows it and
//! `live::title_logo_shown` (read by the title page hero) is its reader; the test itself is unchanged.
#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use swiftly_desktop::live::Core;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const SWITCHES: [(&str, &str); 3] = [
    ("fortschritt", "FORTSCHRITT"),
    ("alphabetAn", "ALPHABET_AN"),
    ("titelAlsLogo", "TITEL_ALS_LOGO"),
];

/// Every `.rs` file under `dir`, with its text.
fn files(dir: &Path) -> Vec<(PathBuf, String)> {
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in read.flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(files(&p));
        } else if p.extension().and_then(|x| x.to_str()) == Some("rs")
            && let Ok(t) = std::fs::read_to_string(&p)
        {
            out.push((p, t));
        }
    }
    out
}

#[test]
fn every_shown_look_switch_has_a_desktop_reader() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        // The real Core writes into the user's config folder: run again in a private one.
        let dir = std::env::temp_dir().join(format!("swiftly-check-sb6-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &swiftly_test_support::test_name(
                    module_path!(),
                    "every_shown_look_switch_has_a_desktop_reader",
                ),
                "--nocapture",
                "--test-threads=1",
            ])
            .env("SWIFTLY_CONFIG_DIR", &dir)
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        swiftly_test_support::assert_one_test_ran(&out);
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        println!("{text}");
        assert!(out.status.success(), "{text}");
        return;
    }
    let core = Arc::new(Core::open().unwrap());
    let env = Env::new(Size::new(1280.0, 2600.0), 1.0, Idiom::Desktop);
    let mut page = SettingsScreen::live(env, Cx::deterministic(), &core, true);
    page.open_page("general");
    let shown: Vec<String> = page
        .vm()
        .sections()
        .sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .map(|r| r.key.to_string())
        .collect();
    assert!(
        shown.iter().any(|k| k == "fortschritt"),
        "the real desktop page no longer lists the look switches: {shown:?}"
    );

    let all = files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    let mut missing = Vec::new();
    for (name, konst) in SWITCHES {
        let quoted = format!("\"{name}\"");
        let read = all
            .iter()
            .filter(|(p, _)| p.file_name().and_then(|n| n.to_str()) != Some("settings_screen.rs"))
            .any(|(_, t)| t.contains(&quoted) || t.contains(konst));
        if !read && shown.iter().any(|k| k == name) {
            missing.push(name);
        }
    }
    assert!(
        missing.is_empty(),
        "switches shown on the desktop Settings page that nothing reads: {missing:?}"
    );
}
