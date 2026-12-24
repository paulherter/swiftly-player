//! The Windows uninstaller's promises, checked on the script text (`makensis` only runs on the build machines): the lock
//! file always goes, the user's data and the stored sign-ins only on request, and the vault entries are found by the
//! service name the app writes them under.
#![allow(clippy::expect_used)]

const NSI: &str = include_str!("../../../../Distribution/desktop/swiftly-player.nsi");
const STORE: &str = include_str!("../../src/store.rs");

fn uninstall_section() -> &'static str {
    let from = NSI
        .find("Section \"Uninstall\"")
        .expect("uninstall section");
    &NSI[from..]
}

#[test]
fn the_lock_file_is_always_removed_and_the_data_only_on_request() {
    let sec = uninstall_section();
    let purge_at = sec.find("${If} $Purge == 1").expect("a purge branch");
    let lock_at = sec
        .find("Delete \"$LOCALAPPDATA\\Swiftly\\swiftly-desktop.lock\"")
        .expect("the lock file is deleted");
    assert!(lock_at < purge_at, "the lock goes whatever the box says");
    let branch = &sec[purge_at..];
    assert!(branch.contains("RMDir /r \"$APPDATA\\Swiftly\""));
    assert!(
        branch.contains("cmdkey /delete"),
        "the vault entries go with the data"
    );
    let before = &sec[..purge_at];
    assert!(!before.contains("$APPDATA"), "settings stay unless asked");
}

#[test]
fn the_choice_is_off_by_default_and_a_silent_uninstall_needs_the_flag() {
    assert!(NSI.contains("UninstPage custom un.PurgePage un.PurgeLeave"));
    assert!(NSI.contains("Auch Anmeldungen, Einstellungen und Downloads entfernen"));
    assert!(NSI.contains("\"/PURGE\""));
    let init = NSI.find("Function un.onInit").expect("un.onInit");
    assert!(
        NSI[init..].starts_with("Function un.onInit\n  StrCpy $Purge 0"),
        "off by default"
    );
}

#[test]
fn the_vault_entries_are_found_by_the_service_name_the_app_uses() {
    assert!(STORE.contains("const SERVICE: &str = \"de.swiftly.player\";"));
    assert!(uninstall_section().contains(r"\.de\.swiftly\.player"));
}

/// F-88: the 1.0.x app runs from a folder of its own. Setup waits for it before it removes it, and a removal that did not run
/// to the end keeps its uninstaller and its entry in "Apps & features".
#[test]
fn the_old_app_is_waited_for_and_stays_removable_when_its_removal_fails() {
    let install = &NSI[NSI.find("Section \"Install\"").expect("install section")..];
    let wait = install
        .find("Call WaitUntilOldClosed")
        .expect("waits for the old app");
    let remove = install
        .find("!insertmacro RemoveOld")
        .expect("removes the old app");
    assert!(wait < remove, "first closed, then removed");
    // The name the old setup and the old app use.
    const OLD: &str = include_str!("../../../../Windows/Install/Swiftly.iss");
    assert!(OLD.contains("AppMutex=SwiftlyPlayer,"));
    assert!(NSI.contains("OpenMutex(i 0x100000, i 0, t \"SwiftlyPlayer\")"));
    let old = &NSI[NSI.find("!macro RemoveOld").expect("the macro")..];
    let old = &old[..old.find("!macroend").expect("its end")];
    let (done, failed) = old.split_once("${Else}").expect("both ends of the removal");
    let ok = done.find("${If} $1 == 0").expect("asks for the exit code");
    let gone = done.find("Delete \"$2\\unins000.exe\"").expect("tidies up");
    assert!(ok < gone, "only after a removal that ran to the end");
    assert!(!failed.contains("Delete"), "else nothing of it goes");
    assert!(failed.contains("$(OldStaysText)"), "and setup says so");
}
