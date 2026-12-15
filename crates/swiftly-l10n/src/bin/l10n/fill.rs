//! `fill`: translates missing and stale entries with an AI translator.
//!
//! ```text
//! l10n fill                       # translate for every language
//! l10n fill --lang fr             # one language; creates it when new
//! l10n fill --dry-run             # list the work, exit 1 if there is any
//! l10n fill --mark-fresh de [key ...]   # reviewed by a human, no translation
//! ```
//! The translator is `claude -p --model sonnet --output-format json`; the environment variable `L10N_FILL_CMD`
//! replaces it with any shell command that reads the prompt on stdin. `--limit N` (testing) translates at most N
//! entries per language.

use std::path::Path;
use std::process::ExitCode;
use swiftly_l10n::files;
use swiftly_l10n::fill::{self, Options};

/// Runs `fill` for the arguments after the command.
pub fn run(root: &Path, args: &[String]) -> Result<ExitCode, String> {
    let mut opts = Options {
        cmd: std::env::var("L10N_FILL_CMD")
            .ok()
            .filter(|c| !c.trim().is_empty()),
        ..Options::default()
    };
    let mut dry_run = false;
    let mut mark: Option<(String, Vec<String>)> = None;
    let mut iter = args.iter().peekable();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--root" => {
                iter.next();
            }
            "--lang" => opts
                .langs
                .push(iter.next().ok_or("--lang needs a code")?.clone()),
            "--dry-run" => dry_run = true,
            "--limit" => {
                let n = iter.next().ok_or("--limit needs a number")?;
                opts.limit = Some(
                    n.parse()
                        .map_err(|_| format!("--limit: {n:?} is not a number"))?,
                );
            }
            "--mark-fresh" => {
                let lang = iter.next().ok_or("--mark-fresh needs a language")?.clone();
                let mut keys = Vec::new();
                while let Some(k) = iter.next_if(|k| !k.starts_with("--")) {
                    keys.push(k.clone());
                }
                mark = Some((lang, keys));
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    if let Some((lang, keys)) = mark {
        let n = fill::mark_fresh(root, &lang, &keys)?;
        println!("marked {n} entries of {lang} as fresh");
        return Ok(ExitCode::SUCCESS);
    }
    if dry_run {
        let t = files::load(root)?;
        let state = files::load_state(root)?;
        let mut total = 0;
        for lang in fill::languages(&t, &opts)? {
            let mut jobs = fill::plan(&t, &state, &lang);
            if let Some(limit) = opts.limit {
                jobs.truncate(limit);
            }
            for job in &jobs {
                println!(
                    "{lang}\t{}\t{}\t{}",
                    job.group.file(),
                    job.reason.name(),
                    job.key
                );
            }
            total += jobs.len();
        }
        println!("{total} entries to translate");
        return Ok(ExitCode::from(u8::from(total > 0)));
    }
    let reports = fill::run_real(root, &opts)?;
    let mut failed = false;
    for r in &reports {
        println!(
            "{}: wrote {}, rejected {}",
            r.lang,
            r.written,
            r.rejected.len()
        );
        for (key, why) in &r.rejected {
            eprintln!("  rejected {key:?}: {why}");
            failed = true;
        }
    }
    Ok(ExitCode::from(u8::from(failed)))
}
