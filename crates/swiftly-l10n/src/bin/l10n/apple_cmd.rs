//! `generate` for the Apple text files and `sync` (keys Xcode added are imported into `translations/`).

use std::path::Path;
use std::process::ExitCode;
use swiftly_l10n::apple;

/// Writes the catalogues and `.lproj` files.
pub fn generate(root: &Path) -> Result<(), String> {
    let outputs = apple::plan(root)?;
    let changed = apple::differences(root, &outputs);
    apple::write(root, &outputs)?;
    println!(
        "apple: generated {} files, {} changed",
        outputs.len(),
        changed.len()
    );
    for path in changed {
        println!("  {}", path.display());
    }
    Ok(())
}

/// The generated Apple files that differ from disk, relative to the repository root where possible.
pub fn stale_files(root: &Path) -> Result<Vec<String>, String> {
    let outputs = apple::plan(root)?;
    Ok(apple::differences(root, &outputs)
        .into_iter()
        .map(|p| p.strip_prefix(root).unwrap_or(&p).display().to_string())
        .collect())
}

/// `sync`: imports keys Xcode added into `translations/`.
pub fn sync(root: &Path) -> Result<ExitCode, String> {
    let report = apple::sync(root, false)?;
    if report.is_empty() {
        println!("nothing to import");
    }
    for line in report {
        println!("{line}");
    }
    Ok(ExitCode::SUCCESS)
}
