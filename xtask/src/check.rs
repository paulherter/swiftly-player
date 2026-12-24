//! `cargo xtask check-all`: the release checks that can run on this machine, one line per
//! target. Each check runs once and is shared by the targets that use it; smoke runs that need a device or a remote
//! PC are marked `not run`, never green. Exit code is non-zero when a check that ran failed.

use std::path::Path;
use std::process::{Command, Output};

/// A local check: a name and the cargo test arguments that run it.
struct Check {
    name: &'static str,
    args: &'static [&'static str],
}

const MODEL_VM: Check = Check {
    name: "model+vm",
    args: &["test", "-q", "-p", "swiftly-model", "-p", "swiftly-vm"],
};
/// Tests of `swiftly-desktop`'s one integration test binary (`tests/it`), by their full names: every named test has to run.
macro_rules! desktop {
    ($name:expr, $($test:literal),+ $(,)?) => {
        Check {
            name: $name,
            args: &["test", "-q", "-p", "swiftly-desktop", "--test", "it", "--", "--exact", $($test),+],
        }
    };
}
/// Text input (gate G2): the editor state machine (graphemes, RTL, ja/zh/ko composition, paste, undo) and the field's
/// frame goldens, blink, candidate window and accessibility node.
const TEXT_INPUT: Check = Check {
    name: "text-input",
    args: &[
        "test",
        "-q",
        "-p",
        "swiftly-text",
        "-p",
        "swiftly-desktop",
        "--test",
        "it",
        "--",
        "edit::",
        "text_field_golden::",
    ],
};
/// Gesture tests of the shared UI (touch, scroll, press, edge pan).
const GESTURES: Check = Check {
    name: "gestures",
    args: &["test", "-q", "-p", "swiftly-ui", "--lib", "--test", "it"],
};
/// The unit tests of the desktop crate (wheel and shell among them).
const DESKTOP_UNITS: Check = Check {
    name: "desktop units",
    args: &["test", "-q", "-p", "swiftly-desktop", "--lib"],
};
/// The Apple core builds `swiftly-desktop` without its window (winit has no iOS or tvOS backend). A module that needs winit
/// but sits outside the `window` feature breaks only that build, so it is checked on its own, then through the Apple core.
const APPLE_NO_WINDOW: Check = Check {
    name: "desktop crate without window",
    args: &[
        "check",
        "-q",
        "-p",
        "swiftly-desktop",
        "--no-default-features",
        "--lib",
    ],
};
const APPLE_CORE: Check = Check {
    name: "apple core (swiftly-ios)",
    args: &["check", "-q", "-p", "swiftly-ios"],
};
/// Focus-plan tests of the shared focus engine (pure plans over hand-built maps) and its use in the `Ui`
/// (keys over the laid-out tv scene, spring lift, scroll-into-view, long press). Run for every target with a D-pad or a
/// keyboard; the phones and tablets are touch only.
const FOCUS_PLAN: Check = Check {
    name: "focus-plan",
    args: &[
        "test",
        "-q",
        "-p",
        "swiftly-ui",
        "-p",
        "swiftly-desktop",
        "--test",
        "it",
        "--",
        "focus_plan::",
        "focus::",
    ],
};
const GOLDEN_TOUCH: Check = desktop!("goldens(touch)", "golden::g1_frames_touch_phone");
const GOLDEN_DESKTOP: Check = desktop!("goldens(desktop)", "golden::g1_frames_desktop");
const GOLDEN_TV: Check = desktop!("goldens(tv)", "golden::g1_frames_tv");
const HOME_TOUCH: Check = desktop!(
    "home goldens(touch)",
    "golden::home_frames::home_frames_touch_phone"
);
const HOME_DESKTOP: Check = desktop!(
    "home goldens(desktop)",
    "golden::home_frames::home_frames_desktop"
);
const HOME_TV: Check = desktop!("home goldens(tv)", "golden::home_frames::home_frames_tv");
const BROWSE_TOUCH: Check = desktop!(
    "library+search goldens(touch)",
    "browse_golden::lib_t::library_frames_touch_phone",
    "browse_golden::search_t::search_frames_touch_phone",
);
const BROWSE_DESKTOP: Check = desktop!(
    "library+search goldens(desktop)",
    "browse_golden::lib_t::library_frames_desktop",
    "browse_golden::search_t::search_frames_desktop",
);
const BROWSE_TV: Check = desktop!(
    "library+search goldens(tv)",
    "browse_golden::lib_t::library_frames_tv",
    "browse_golden::lib_t::tv_focus_plan",
    "browse_golden::search_t::search_frames_tv",
    "browse_golden::search_t::search_tv_keyboard_per_language",
    "browse_golden::search_t::tv_focus_plan",
);
const FORMS_TOUCH: Check = desktop!(
    "settings+downloads+login goldens(touch)",
    "forms_golden::forms_frames_touch_phone"
);
const FORMS_DESKTOP: Check = desktop!(
    "settings+downloads+login goldens(desktop)",
    "forms_golden::forms_frames_desktop"
);
const FORMS_TV: Check = desktop!(
    "settings+downloads+login goldens+focus(tv)",
    "forms_golden::forms_frames_tv",
    "forms_golden::tv_focus_plan",
);
/// The forms check of the same form factor as the browse check.
fn forms_for(browse: &Check) -> &'static Check {
    if browse.name.contains("(tv)") {
        &FORMS_TV
    } else if browse.name.contains("(desktop)") {
        &FORMS_DESKTOP
    } else {
        &FORMS_TOUCH
    }
}
const TITLE_TOUCH: Check = desktop!("detail+series goldens(touch)", "detail_frames::touch_phone");
const TITLE_DESKTOP: Check = desktop!("detail+series goldens(desktop)", "detail_frames::desktop");
const TITLE_TV: Check = desktop!("detail+series goldens(tv)", "detail_frames::tv");
const APP_TOUCH: Check = desktop!("app flow(touch)", "app_flow::touch_flow");
const APP_DESKTOP: Check = desktop!("app flow(desktop)", "app_flow::desktop_flow");
const APP_TV: Check = desktop!("app flow(tv)", "app_flow::tv_flow");
const PLAYER_TOUCH: Check = desktop!(
    "player goldens+gestures(touch)",
    "player_frames::touch_phone",
    "player_flow::touch_player_flow",
);
const PLAYER_DESKTOP: Check = desktop!(
    "player goldens+keys(desktop)",
    "player_frames::desktop",
    "player_frames::desktop_keys",
    "player_frames::desktop_escape_order_and_volume_keys",
    "player_flow::desktop_player_flow",
);
const PLAYER_TV: Check = desktop!(
    "player goldens+focus(tv)",
    "player_frames::tv",
    "player_frames::tv_focus_plan_and_remote_rules",
    "player_flow::tv_player_flow",
);

/// A target and what runs for it.
struct Target {
    name: &'static str,
    golden: &'static Check,
    /// The Home screen frames of the same form factor.
    home: &'static Check,
    /// The Library and Search screen frames and focus plans of the same form factor.
    browse: &'static Check,
    /// The focus-plan check; `None` for touch-only targets.
    focus: Option<&'static Check>,
    /// What its smoke run needs; `None` for the remote machines (decided at run time).
    smoke_needs: Option<&'static str>,
    remote: Option<&'static str>,
}

const TARGETS: [Target; 8] = [
    Target {
        name: "iphone",
        golden: &GOLDEN_TOUCH,
        home: &HOME_TOUCH,
        browse: &BROWSE_TOUCH,
        focus: None,
        smoke_needs: Some("iPhone via devicectl"),
        remote: None,
    },
    Target {
        name: "ipad",
        golden: &GOLDEN_TOUCH,
        home: &HOME_TOUCH,
        browse: &BROWSE_TOUCH,
        focus: None,
        smoke_needs: Some("iPad via devicectl"),
        remote: None,
    },
    Target {
        name: "mac",
        golden: &GOLDEN_DESKTOP,
        home: &HOME_DESKTOP,
        browse: &BROWSE_DESKTOP,
        focus: Some(&FOCUS_PLAN),
        smoke_needs: Some("a window session on the Mac"),
        remote: None,
    },
    Target {
        name: "appletv",
        golden: &GOLDEN_TV,
        home: &HOME_TV,
        browse: &BROWSE_TV,
        focus: Some(&FOCUS_PLAN),
        smoke_needs: Some("Apple TV via devicectl"),
        remote: None,
    },
    Target {
        name: "android-phone",
        golden: &GOLDEN_TOUCH,
        home: &HOME_TOUCH,
        browse: &BROWSE_TOUCH,
        focus: None,
        smoke_needs: Some("a phone via ADB"),
        remote: None,
    },
    Target {
        name: "android-tv",
        golden: &GOLDEN_TV,
        home: &HOME_TV,
        browse: &BROWSE_TV,
        focus: Some(&FOCUS_PLAN),
        smoke_needs: Some("emulator-5556"),
        remote: None,
    },
    Target {
        name: "windows",
        golden: &GOLDEN_DESKTOP,
        home: &HOME_DESKTOP,
        browse: &BROWSE_DESKTOP,
        focus: Some(&FOCUS_PLAN),
        smoke_needs: None,
        remote: Some("windows"),
    },
    Target {
        name: "linux",
        golden: &GOLDEN_DESKTOP,
        home: &HOME_DESKTOP,
        browse: &BROWSE_DESKTOP,
        focus: Some(&FOCUS_PLAN),
        smoke_needs: None,
        remote: Some("linux"),
    },
];

/// Result of one check run.
enum Outcome {
    Ok,
    Failed(String),
}

fn cargo(root: &Path, args: &[&str]) -> Result<Output, String> {
    Command::new("cargo")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("cargo: {e}"))
}

/// cargo is content when a filter matches nothing, so a renamed or moved test left its check green without running. A check with
/// full names (`--exact`) needs every one of them, one with module filters a test in every test binary it starts.
fn enough_ran(args: &[&str], stdout: &str) -> Result<(), String> {
    if args.first() != Some(&"test") {
        return Ok(());
    }
    let passed: Vec<usize> = stdout
        .lines()
        .filter_map(|l| l.strip_prefix("test result: ok. "))
        .filter_map(|l| l.split_whitespace().next()?.parse().ok())
        .collect();
    let total: usize = passed.iter().sum();
    let named = args
        .iter()
        .position(|a| *a == "--exact")
        .map(|i| args.len() - i - 1);
    let enough = match named {
        Some(n) => total == n,
        None if args.contains(&"--") => !passed.is_empty() && passed.iter().all(|n| *n > 0),
        None => total > 0,
    };
    if enough {
        Ok(())
    } else {
        Err(format!(
            "the tests it names did not all run (passed per test binary: {passed:?}, named: {named:?}): {}",
            args.join(" ")
        ))
    }
}

fn run_check(root: &Path, check: &Check) -> Outcome {
    eprintln!("xtask: {} ...", check.name);
    match cargo(root, check.args) {
        Ok(o) if o.status.success() => {
            match enough_ran(check.args, &String::from_utf8_lossy(&o.stdout)) {
                Ok(()) => Outcome::Ok,
                Err(e) => Outcome::Failed(e),
            }
        }
        Ok(o) => {
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            );
            let tail: Vec<&str> = text.lines().rev().take(25).collect();
            Outcome::Failed(tail.into_iter().rev().collect::<Vec<_>>().join("\n"))
        }
        Err(e) => Outcome::Failed(e),
    }
}

/// Smoke text for a remote target: `windows` or `linux`. With `--remote` and a machine that is on, the golden test
/// runs on it (so the frames are also proven byte-equal on another host).
fn remote_smoke(root: &Path, os: &str, allow_remote: bool, failed: &mut bool) -> String {
    // Windows is parked until the Windows VM exists; Linux runs natively on a Linux build host.
    if os == "windows" {
        return "smoke: parked (Windows runs wait for the Windows VM; cross-compile only)"
            .to_owned();
    }
    if !crate::desktop::linux_machine_ready() {
        return "smoke: not run (no Linux build host connected)".to_owned();
    }
    if !allow_remote {
        return "smoke: not run (a Linux build host is on; pass --remote)".to_owned();
    }
    let sm = crate::desktop::smoke_for_check(root, os);
    *failed |= sm.failed;
    sm.line
}

/// Runs everything and prints one line per target. `Err` when a check that ran failed.
pub fn check_all(root: &Path, args: &[String]) -> Result<(), String> {
    let allow_remote = args.iter().any(|a| a == "--remote");
    let start_emulator = args.iter().any(|a| a == "--start-emulator");
    if let Some(bad) = args
        .iter()
        .find(|a| *a != "--remote" && *a != "--start-emulator")
    {
        return Err(format!("unknown option {bad}"));
    }
    let mut results: Vec<(&'static str, Outcome)> = vec![];
    let mut run_once = |check: &'static Check| -> bool {
        if !results.iter().any(|(n, _)| *n == check.name) {
            results.push((check.name, run_check(root, check)));
        }
        matches!(
            results.iter().find(|(n, _)| *n == check.name),
            Some((_, Outcome::Ok))
        )
    };
    let mut any_failed = false;
    let mut lines = vec![];
    let mut android_build: Option<String> = None;
    let mut android_apk: Option<std::path::PathBuf> = None;
    for t in &TARGETS {
        let mut parts = vec![];
        let titles = if t.home.name.ends_with("(tv)") {
            &TITLE_TV
        } else if t.home.name.ends_with("(desktop)") {
            &TITLE_DESKTOP
        } else {
            &TITLE_TOUCH
        };
        let app = if t.home.name.ends_with("(tv)") {
            &APP_TV
        } else if t.home.name.ends_with("(desktop)") {
            &APP_DESKTOP
        } else {
            &APP_TOUCH
        };
        let player = if t.home.name.ends_with("(tv)") {
            &PLAYER_TV
        } else if t.home.name.ends_with("(desktop)") {
            &PLAYER_DESKTOP
        } else {
            &PLAYER_TOUCH
        };
        for check in [
            &MODEL_VM,
            t.golden,
            t.home,
            t.browse,
            forms_for(t.browse),
            titles,
            app,
            &GESTURES,
            &DESKTOP_UNITS,
            player,
            &TEXT_INPUT,
        ] {
            let ok = run_once(check);
            any_failed |= !ok;
            parts.push(format!(
                "{} {}",
                check.name,
                if ok { "ok" } else { "FAILED" }
            ));
        }
        if matches!(t.name, "iphone" | "ipad" | "appletv") {
            for check in [&APPLE_NO_WINDOW, &APPLE_CORE] {
                let ok = run_once(check);
                any_failed |= !ok;
                parts.push(format!(
                    "{} {}",
                    check.name,
                    if ok { "ok" } else { "FAILED" }
                ));
            }
        }
        parts.push(match t.focus {
            Some(check) => {
                let ok = run_once(check);
                any_failed |= !ok;
                format!("{} {}", check.name, if ok { "ok" } else { "FAILED" })
            }
            None => "focus-plan: n/a (touch only)".to_owned(),
        });
        if t.name.starts_with("android") {
            let build =
                android_build.get_or_insert_with(|| match crate::android::build(root, false) {
                    Ok(crate::android::Built::Ok(apk)) => {
                        android_apk = Some(apk);
                        "build ok (arm64-v8a + x86_64 APK)".to_owned()
                    }
                    Ok(crate::android::Built::Missing(need)) => {
                        format!("build: not run (needs {need})")
                    }
                    Err(e) => {
                        eprintln!("--- android build failed ---\n{e}");
                        "build FAILED".to_owned()
                    }
                });
            any_failed |= build.ends_with("FAILED");
            parts.push(build.clone());
        }
        if let Some(which) = match t.name {
            "iphone" => Some("ios"),
            "appletv" => Some("tvos"),
            _ => None,
        } {
            parts.push(match crate::ios::build(root, which) {
                Ok(crate::ios::Built::Ok(_, size)) => format!("build ok (comparison app, {size})"),
                Ok(crate::ios::Built::Missing(need)) => format!("build: not run (needs {need})"),
                Err(e) => {
                    eprintln!("--- {which} build failed ---\n{e}");
                    any_failed = true;
                    "build FAILED".to_owned()
                }
            });
        }
        parts.push(match (t.smoke_needs, t.remote) {
            (Some(_), _) if t.name.starts_with("android") && android_apk.is_some() => {
                let form = if t.name == "android-tv" {
                    "tv"
                } else {
                    "phone"
                };
                let sm = crate::smoke::smoke(root, form, start_emulator, android_apk.clone());
                any_failed |= sm.failed;
                sm.line
            }
            (Some(needs), _) => format!("smoke: not run (needs {needs})"),
            (None, Some(os)) => remote_smoke(root, os, allow_remote, &mut any_failed),
            (None, None) => "smoke: not run".to_owned(),
        });
        lines.push(format!("{:<14} {}", t.name, parts.join(" | ")));
    }
    for (name, outcome) in &results {
        if let Outcome::Failed(tail) = outcome {
            eprintln!("--- {name} failed, last lines ---\n{tail}");
        }
    }
    // Extra column: the machine hardening pass (oracle, properties, fuzz in quick mode).
    let (hardening_ok, hardening_line) = crate::hardening::column(root);
    any_failed |= !hardening_ok;
    let (security_ok, security_line) = crate::security::column(root);
    any_failed |= !security_ok;
    for l in lines {
        println!("{l}");
    }
    println!("{hardening_line}");
    println!("{security_line}");
    println!("{}", crate::parity::summary(root));
    let (components_ok, components_line) = crate::components::summary(root);
    any_failed |= !components_ok;
    println!("{components_line}");
    if any_failed {
        Err("at least one check failed".to_owned())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// cargo exits with success when a name matches no test: the check must not.
    #[test]
    fn a_check_whose_tests_did_not_run_fails() {
        let none = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 545 filtered out\n";
        let two = "test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 543 filtered out\n";
        assert!(enough_ran(APP_TV.args, none).is_err());
        assert!(enough_ran(BROWSE_TOUCH.args, two).is_ok());
        assert!(enough_ran(BROWSE_TV.args, two).is_err(), "two of five");
        assert!(enough_ran(FOCUS_PLAN.args, &format!("{two}{none}")).is_err());
        assert!(enough_ran(FOCUS_PLAN.args, &format!("{two}{two}")).is_ok());
        assert!(enough_ran(MODEL_VM.args, &format!("{two}{none}")).is_ok());
        assert!(enough_ran(APPLE_CORE.args, "").is_ok());
    }
}
