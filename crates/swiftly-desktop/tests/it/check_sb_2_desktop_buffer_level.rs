//! sB-2: the real desktop Settings > Wiedergabe page (`SettingsScreen::live`) offers "Puffer" (`pufferstufe`), but every desktop
//! play request is built with `BufferLevel::Normal` (live_play.rs), so the choice changes nothing. The demo page hides the row
//! on purpose ("no row that does nothing"); the live page must do the same until the level is read.
#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use swiftly_desktop::live::Core;
use swiftly_desktop::settings_screen::SettingsScreen;
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

#[test]
fn live_settings_page_shows_no_puffer_row_while_the_player_ignores_it() {
    if std::env::var_os("SWIFTLY_CONFIG_DIR").is_none() {
        // The real Core writes into the user's config folder: run again in a private one.
        let dir = std::env::temp_dir().join(format!("swiftly-check-sb2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                &swiftly_test_support::test_name(
                    module_path!(),
                    "live_settings_page_shows_no_puffer_row_while_the_player_ignores_it",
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
    page.open_page("playback");
    let has_row = page
        .vm()
        .sections()
        .sections
        .iter()
        .flat_map(|s| s.rows.iter())
        .any(|r| r.key == "pufferstufe");
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/live_play.rs"),
    )
    .unwrap();
    let fixed_normal = src.contains("buffer_level: BufferLevel::Normal");
    assert!(
        !(has_row && fixed_normal),
        "the live Settings > Wiedergabe page shows the Puffer row, live_play.rs always plays with BufferLevel::Normal"
    );
}
