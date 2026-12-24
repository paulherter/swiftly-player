//! The error sentences of the JellyfinKit package go through its catalogue: `readableError` shows the text of a
//! `JellyfinError.transport` as it is, so a plain German literal there stays German in every language.

use std::path::{Path, PathBuf};
use swiftly_l10n::{Locale, Translator};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn swift_files(dir: &Path, out: &mut Vec<PathBuf>) {
    // A folder that cannot be read leaves too few sentences, which fails the test below.
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            swift_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "swift") {
            out.push(path);
        }
    }
}

#[test]
fn every_transport_error_of_the_package_is_translated() {
    const CALL: &str = "JellyfinError.transport(";
    let package = std::fs::read_to_string(root().join(swiftly_l10n::apple::PACKAGE_KEYS))
        .expect("the package keys");
    let mut files = Vec::new();
    swift_files(
        &root().join("Packages/JellyfinKit/Sources/JellyfinKit"),
        &mut files,
    );
    let (mut raw, mut missing, mut seen) = (Vec::new(), Vec::new(), 0);
    for file in files {
        let text = std::fs::read_to_string(&file).expect("the source");
        for (at, _) in text.match_indices(CALL) {
            let rest = text[at + CALL.len()..].trim_start();
            let place = format!(
                "{}:{}",
                file.file_name().unwrap_or_default().to_string_lossy(),
                text[..at].lines().count()
            );
            if rest.starts_with('"') {
                raw.push(place);
                continue;
            }
            let Some(key) = rest
                .strip_prefix("translated(\"")
                .and_then(|r| r.split('"').next())
            else {
                continue;
            };
            seen += 1;
            if !package.contains(&format!("\"{key}\"\t")) {
                missing.push(format!("{place}: {key} (package-keys.txt)"));
            }
            for language in ["en", "ru"] {
                if Translator::new(Locale::parse(language)).t_package(key) == key {
                    missing.push(format!("{place}: {key} ({language})"));
                }
            }
        }
    }
    assert!(
        raw.is_empty(),
        "German literals past the catalogue: {raw:?}"
    );
    assert!(
        missing.is_empty(),
        "not in the package catalogue: {missing:?}"
    );
    assert!(
        seen >= 20,
        "only {seen} sentences found: did the call change?"
    );
}
