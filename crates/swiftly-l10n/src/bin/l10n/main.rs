//! The one translation tool: `l10n <command> [--root <repo>] ...`.
//!
//! ```text
//! l10n generate [--out <dir>]   # catalog_data.rs, the Apple files, the Android tables (in that order)
//! l10n check [flags]            # the gate: translation files, code scan, generated files current, stale entries
//! l10n sync                     # import keys Xcode added into translations/
//! l10n fill [flags]             # translate missing and stale entries with the AI translator
//! l10n export                   # one-time move of the old Apple sources into translations/ (kept for history)
//! l10n init-state               # count every current translation as fresh
//! ```
//! `--root <dir>` points at the repository root (default: two levels above this crate). Each command lives in its own
//! module; this file only parses the first argument and dispatches.

mod android_cmd;
mod apple_cmd;
mod catalog;
mod check;
mod fill;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str =
    "usage: l10n generate|check|sync|fill|export|init-state [--root <repo>] [command flags]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some((command, rest)) = args.split_first() else {
        eprintln!("l10n: {USAGE}");
        return ExitCode::from(2);
    };
    let root = rest
        .iter()
        .position(|a| a == "--root")
        .and_then(|i| rest.get(i + 1))
        .map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
            PathBuf::from,
        );
    let result = match command.as_str() {
        "generate" => generate(&root, rest),
        "check" => check::run(&root, rest),
        "sync" => apple_cmd::sync(&root),
        "fill" => fill::run(&root, rest),
        "export" => catalog::export_command(&root),
        "init-state" => catalog::init_state(&root),
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("l10n {command}: {e}");
            ExitCode::from(2)
        }
    }
}

/// `generate`: the Rust catalogue, then Apple, then Android.
fn generate(root: &std::path::Path, args: &[String]) -> Result<ExitCode, String> {
    let out = args
        .iter()
        .position(|a| a == "--out")
        .and_then(|i| args.get(i + 1))
        .map(PathBuf::from);
    if out.is_none() {
        catalog::generate(root)?;
        apple_cmd::generate(root)?;
    }
    android_cmd::generate(root, out.as_deref())?;
    Ok(ExitCode::SUCCESS)
}
