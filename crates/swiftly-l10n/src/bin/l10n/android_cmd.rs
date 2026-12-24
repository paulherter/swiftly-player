//! `generate` for the Android text tables (`assets/texts`, plus without `--out` those of the direct flavor and of connecting devices).

use std::path::Path;
use swiftly_l10n::{android, files};

const MAIN_DIR: &str = "Android/shared/src/main/assets/texts";
const DIRECT_DIR: &str = "Android/phone/src/direct/assets/texts";
const SHARE_DIR: &str = "Android/phone/src/share/assets/texts";

fn write(dir: &Path, suffix: &str, tables: &android::Files) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for (lang, text) in tables {
        let file = dir.join(format!("{lang}{suffix}.json"));
        std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        println!("android {lang}: {} bytes -> {}", text.len(), file.display());
    }
    Ok(())
}

/// Writes the tables; with `out` only the shared ones, into that folder.
pub fn generate(root: &Path, out: Option<&Path>) -> Result<(), String> {
    let output = android::generate(&files::load(root)?);
    match out {
        Some(dir) => write(dir, "", &output.main),
        None => {
            write(&root.join(MAIN_DIR), "", &output.main)?;
            write(&root.join(DIRECT_DIR), ".direct", &output.direct)?;
            write(&root.join(SHARE_DIR), ".share", &output.share)
        }
    }
}

/// The committed tables that differ from the generator output.
pub fn stale_files(root: &Path) -> Result<Vec<String>, String> {
    let output = android::generate(&files::load(root)?);
    let mut stale = Vec::new();
    for (dir, suffix, tables) in [
        (MAIN_DIR, "", &output.main),
        (DIRECT_DIR, ".direct", &output.direct),
        (SHARE_DIR, ".share", &output.share),
    ] {
        for (lang, text) in tables {
            let file = root.join(dir).join(format!("{lang}{suffix}.json"));
            if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
                stale.push(format!("{dir}/{lang}{suffix}.json"));
            }
        }
    }
    Ok(stale)
}
