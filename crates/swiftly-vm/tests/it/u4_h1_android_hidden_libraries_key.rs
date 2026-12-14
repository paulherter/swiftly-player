//! Check u4-h1: Android keeps the hidden libraries under the same per-server key as the core (`bibliothekenAus|<server>`,
//! scoped to the profile by `scope_profile_slots`), never under one device-wide key that every profile shares.

use std::fs;
use std::path::Path;

#[test]
fn android_never_reads_the_hidden_libraries_from_a_device_wide_key() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Android/phone/src/main/java/de/paulherter/swiftly");
    for file in ["Settings.kt", "SettingsSyncRun.kt"] {
        let text = fs::read_to_string(root.join(file)).expect("Android source");
        for (n, line) in text.lines().enumerate() {
            // The name as a synced name (`names`, the server's value map) is fine; a device key read or write is not.
            for reader in [
                "list(\"bibliothekenAus\")",
                "RememberValue(a, \"bibliothekenAus\"",
                "rememberValue(\"bibliothekenAus\")",
                "remember(\"bibliothekenAus\"",
            ] {
                assert!(
                    !line.contains(reader),
                    "{file}:{}: device-wide key: {line}",
                    n + 1
                );
            }
            if line.contains("for (n in lists)") {
                assert!(
                    !text.contains("\"startGenres\", \"bibliothekenAus\""),
                    "{file}: `lists` still reads it as a device key"
                );
            }
        }
    }
}
