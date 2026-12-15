//! Automatic translation of missing and stale entries.
//!
//! For every non-English language (or one named language, which may be new) the entries that are missing against
//! `en/` or whose English text changed since they were translated are sent to a translator command in batches.
//! Every answer is validated with the lint rules (same placeholders, required plural forms, not German, not empty);
//! invalid answers are retried once and otherwise reported, never written. Accepted answers are saved in the
//! canonical format and their English fingerprint is recorded in the state, so they are not stale.

use crate::files::{self, Group, State, Table, Translations};
use crate::format;
use crate::lint::{self, Allow};
use crate::plural::{self, PluralCategory};
use crate::source::RawText;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Entries per request to the translator.
pub const BATCH: usize = 40;
/// Existing translations shown to the translator as style examples.
const EXAMPLES: usize = 30;

/// Why an entry has to be translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    /// The language has no usable text for the key.
    Missing,
    /// The English text changed after the translation was made.
    Stale,
}

impl Reason {
    /// The word used in reports.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::Stale => "stale",
        }
    }
}

/// One entry to translate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Job {
    /// The file group the key belongs to.
    pub group: Group,
    /// The key.
    pub key: String,
    /// Why it is translated.
    pub reason: Reason,
}

/// Options of one run.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Languages to fill; empty means every language folder except English.
    pub langs: Vec<String>,
    /// Translate at most this many entries per language (testing).
    pub limit: Option<usize>,
    /// Shell command that reads the prompt on stdin and prints the answer; `None` runs `claude -p`.
    pub cmd: Option<String>,
}

/// What a run did for one language.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LangReport {
    /// The language.
    pub lang: String,
    /// Entries written.
    pub written: usize,
    /// Entries still untranslated with the reason they were rejected: (key, why).
    pub rejected: Vec<(String, String)>,
}

/// The entries `lang` needs: keys missing (or empty) against `en/`, and stale ones. Sorted.
pub fn plan(t: &Translations, state: &State, lang: &str) -> Vec<Job> {
    let mut jobs = BTreeSet::new();
    for group in Group::ALL {
        let Some(en) = t.table(files::SOURCE_LANG, group) else {
            continue;
        };
        let own = t.table(lang, group);
        for (key, text) in en {
            let missing = match own.and_then(|o| o.get(key)) {
                None => true,
                Some(v) => v.other().trim().is_empty() && !text.other().trim().is_empty(),
            };
            if missing {
                jobs.insert(Job {
                    group,
                    key: key.clone(),
                    reason: Reason::Missing,
                });
            }
        }
    }
    let missing: BTreeSet<String> = jobs.iter().map(|j| j.key.clone()).collect();
    for key in files::stale(t, state, lang) {
        if missing.contains(&key) {
            continue;
        }
        for group in Group::ALL {
            if t.table(files::SOURCE_LANG, group)
                .is_some_and(|en| en.contains_key(&key))
            {
                jobs.insert(Job {
                    group,
                    key: key.clone(),
                    reason: Reason::Stale,
                });
                break;
            }
        }
    }
    jobs.into_iter().collect()
}

/// The languages to look at: the named ones, else every folder except English.
pub fn languages(t: &Translations, opts: &Options) -> Result<Vec<String>, String> {
    if opts.langs.is_empty() {
        Ok(t.languages()
            .into_iter()
            .filter(|l| *l != files::SOURCE_LANG)
            .map(str::to_owned)
            .collect())
    } else {
        opts.langs.iter().try_for_each(|l| check_lang(l))?;
        Ok(opts.langs.clone())
    }
}

/// A language code is used as a folder name, so it must be a plain code like `fr` or `pt-BR`
/// (`^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$`); anything else (`../x`, `a/b`) is rejected.
pub fn check_lang(lang: &str) -> Result<(), String> {
    let mut parts = lang.split('-');
    let first = parts.next().unwrap_or("");
    let ok = (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && parts
            .all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "{lang:?} is not a language code like `fr` or `pt-BR`"
        ))
    }
}

/// Validates one answer for `key` and returns the text to store.
pub fn validate(
    lang: &str,
    key: &str,
    en: &RawText,
    answer: &serde_json::Value,
    allow: &Allow,
) -> Result<RawText, String> {
    let text = match (en, answer) {
        (RawText::Simple(_), serde_json::Value::String(s)) => RawText::Simple(s.clone()),
        (RawText::Plural(_), serde_json::Value::Object(forms)) => {
            let mut map = BTreeMap::new();
            for (name, form) in forms {
                let category = PluralCategory::parse(name)
                    .ok_or_else(|| format!("unknown plural form {name:?}"))?;
                let form = form
                    .as_str()
                    .ok_or_else(|| format!("plural form {name:?} is not a string"))?;
                map.insert(category, form.to_owned());
            }
            let missing: Vec<&str> = plural::categories(lang)
                .iter()
                .filter(|c| !map.contains_key(*c))
                .map(|c| c.as_str())
                .collect();
            if !missing.is_empty() {
                return Err(format!("missing plural forms: {}", missing.join(", ")));
            }
            if let Some(extra) = map.keys().find(|c| !plural::categories(lang).contains(c)) {
                return Err(format!(
                    "plural form {:?} is not used by {lang}",
                    extra.as_str()
                ));
            }
            RawText::Plural(map)
        }
        (RawText::Simple(_), _) => return Err("expected a string".to_owned()),
        (RawText::Plural(_), _) => return Err("expected an object of plural forms".to_owned()),
    };
    let forms: Vec<&str> = match &text {
        RawText::Simple(s) => vec![s.as_str()],
        RawText::Plural(m) => m.values().map(String::as_str).collect(),
    };
    let wanted = format::signature(en.other());
    for form in &forms {
        if form.trim().is_empty() && !en.other().trim().is_empty() {
            return Err("empty text".to_owned());
        }
        if matches!(text, RawText::Simple(_)) {
            let got = format::signature(form);
            if got != wanted {
                return Err(format!(
                    "placeholders {got:?} differ from English {wanted:?}"
                ));
            }
        } else if format::signature(form).iter().any(|p| !wanted.contains(p)) {
            return Err(format!(
                "placeholders {:?} are not in English {wanted:?}",
                format::signature(form)
            ));
        }
    }
    if let RawText::Plural(m) = &text
        && let Some(other) = m.get(&PluralCategory::Other)
        && format::signature(other) != wanted
    {
        return Err(format!(
            "placeholders of \"other\" {:?} differ from English {wanted:?}",
            format::signature(other)
        ));
    }
    // German-looking text is wrong everywhere but in German, unless English itself looks German (a brand, a loan word).
    if lang != "de" && !allow.allows(key) && german_free(en) {
        for form in &forms {
            if let Some(reason) = lint::german_reason(form, lang) {
                return Err(format!("looks German: {reason}"));
            }
        }
    }
    Ok(text)
}

fn german_free(en: &RawText) -> bool {
    match en {
        RawText::Simple(s) => lint::german_reason(s, "en").is_none(),
        RawText::Plural(m) => m.values().all(|s| lint::german_reason(s, "en").is_none()),
    }
}

fn text_json(t: &RawText) -> serde_json::Value {
    match t {
        RawText::Simple(s) => serde_json::Value::String(s.clone()),
        RawText::Plural(m) => m
            .iter()
            .map(|(c, s)| (c.as_str().to_owned(), serde_json::Value::String(s.clone())))
            .collect(),
    }
}

/// Every ~n-th short translation of the language as `{english, translation}` pairs.
fn examples(t: &Translations, lang: &str) -> Vec<serde_json::Value> {
    let mut pool = Vec::new();
    for group in Group::ALL {
        let Some(own) = t.table(lang, group) else {
            continue;
        };
        for (key, text) in own {
            if let Some(en) = t.table(files::SOURCE_LANG, group).and_then(|e| e.get(key))
                && matches!(en, RawText::Simple(_))
                && en.other().len() < 80
                && en.other() != text.other()
            {
                pool.push(serde_json::json!({"english": en.other(), "translation": text.other()}));
            }
        }
    }
    let step = (pool.len() / EXAMPLES).max(1);
    pool.into_iter().step_by(step).take(EXAMPLES).collect()
}

/// The prompt for one batch. The entries are on one line after `ENTRIES:` so a test double can read them.
pub fn prompt(
    t: &Translations,
    lang: &str,
    batch: &[&Job],
    hint: &BTreeMap<String, String>,
) -> String {
    let entries: Vec<serde_json::Value> = batch
        .iter()
        .filter_map(|job| {
            let en = t.get(files::SOURCE_LANG, &job.key)?;
            let mut e = serde_json::json!({"key": job.key, "english": text_json(en)});
            if matches!(en, RawText::Plural(_)) {
                e["plural_categories"] = plural::categories(lang)
                    .iter()
                    .map(|c| c.as_str())
                    .collect();
            }
            if let Some(note) = t.notes.get(&job.key) {
                e["note"] = note.clone().into();
            }
            if let Some(why) = hint.get(&job.key) {
                e["previous_answer_was_rejected"] = why.clone().into();
            }
            Some(e)
        })
        .collect();
    let examples = serde_json::to_string(&examples(t, lang)).unwrap_or_default();
    let entries = serde_json::to_string(&entries).unwrap_or_default();
    format!(
        "You translate the user interface of a media player app for Jellyfin, Plex and Emby servers.\n\
         Target language: {lang} (BCP 47 code). Source language: English.\n\
         The texts are short UI labels, buttons, messages and settings. Keep them short, natural and consistent with \
         the existing translations of this language below; keep the tone of the examples. Do not translate brand and \
         product names (Jellyfin, Plex, Emby, Swiftly). Use the usual word of this language for media terms.\n\
         Placeholders such as %@, %lld, %1$@, %2$lld must stay exactly as they are (same count, same positions, same \
         numbering); you may reorder them only with positional placeholders. Keep line breaks (\\n) and punctuation \
         conventions of the language.\n\
         An entry whose english is an object has plural forms: answer with an object that has exactly the \
         plural_categories listed for the entry (CLDR names), each a full text. Other entries are answered with a \
         string. If an entry has a note, it explains the context; if previous_answer_was_rejected is set, fix that.\n\
         Existing translations of this language, as style examples (JSON list):\n{examples}\n\
         Answer with ONE JSON object only, no prose, no code fence: every entry key mapped to its translation.\n\
         ENTRIES:{entries}\n"
    )
}

/// Runs the translator command with the prompt on stdin and returns its stdout.
fn run_command(cmd: Option<&str>, prompt: &str) -> Result<String, String> {
    let mut command = match cmd {
        Some(c) => {
            let mut s = Command::new("sh");
            s.args(["-c", c]);
            s
        }
        None => {
            let mut s = Command::new("claude");
            s.args(["-p", "--model", "sonnet", "--output-format", "json"]);
            s
        }
    };
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start the translator: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let input = prompt.to_owned();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child
        .wait_with_output()
        .map_err(|e| format!("translator failed: {e}"))?;
    let _ = writer.join();
    if !out.status.success() {
        return Err(format!(
            "translator exited with {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Extracts the answer object from the command output: the `result` of a `claude --output-format json` envelope or
/// the raw output, with an optional code fence or prose around the object.
pub fn parse_answer(output: &str) -> Result<serde_json::Map<String, serde_json::Value>, String> {
    let mut text = output.trim().to_owned();
    if let Ok(serde_json::Value::Object(o)) = serde_json::from_str::<serde_json::Value>(&text)
        && o.get("type").and_then(|v| v.as_str()) == Some("result")
    {
        if o.get("is_error").and_then(serde_json::Value::as_bool) == Some(true) {
            return Err(format!(
                "translator reported an error: {}",
                o.get("result").and_then(|v| v.as_str()).unwrap_or("")
            ));
        }
        text = o
            .get("result")
            .and_then(|v| v.as_str())
            .ok_or("envelope without a result")?
            .trim()
            .to_owned();
    }
    let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) else {
        return Err("the answer contains no JSON object".to_owned());
    };
    match serde_json::from_str::<serde_json::Value>(&text[start..=end]) {
        Ok(serde_json::Value::Object(o)) => Ok(o),
        Ok(_) => Err("the answer is not a JSON object".to_owned()),
        Err(e) => Err(format!("the answer is not valid JSON: {e}")),
    }
}

/// A function that answers a prompt (the real command, or a test double).
pub type Runner<'a> = dyn Fn(&str) -> Result<String, String> + 'a;

/// Translates what the languages need and writes it. Returns one report per language.
pub fn run(root: &Path, opts: &Options, runner: &Runner<'_>) -> Result<Vec<LangReport>, String> {
    let allow_path = root.join("crates/swiftly-l10n/lint-allow.txt");
    let allow = match std::fs::read_to_string(&allow_path) {
        Ok(text) => Allow::parse(&text).map_err(|e| format!("{}: {e}", allow_path.display()))?,
        Err(_) => Allow::default(),
    };
    let mut reports = Vec::new();
    for lang in languages(&files::load(root)?, opts)? {
        let t = files::load(root)?;
        let mut state = files::load_state(root)?;
        let mut jobs = plan(&t, &state, &lang);
        if let Some(limit) = opts.limit {
            jobs.truncate(limit);
        }
        let mut accepted: BTreeMap<String, (Group, RawText)> = BTreeMap::new();
        let mut hint: BTreeMap<String, String> = BTreeMap::new();
        let mut todo: Vec<&Job> = jobs.iter().collect();
        let mut fatal = None;
        for round in 0..2 {
            let mut rejected = Vec::new();
            for batch in todo.chunks(BATCH) {
                let answer =
                    runner(&prompt(&t, &lang, batch, &hint)).and_then(|o| parse_answer(&o));
                let answer = match answer {
                    Ok(a) => a,
                    Err(e) => {
                        for job in batch {
                            hint.insert(job.key.clone(), e.clone());
                        }
                        rejected.extend(batch.iter().copied());
                        if round == 1 {
                            fatal = Some(e);
                        }
                        continue;
                    }
                };
                for job in batch {
                    let Some(en) = t.get(files::SOURCE_LANG, &job.key) else {
                        continue;
                    };
                    let verdict = answer
                        .get(&job.key)
                        .ok_or_else(|| "no answer for the key".to_owned())
                        .and_then(|v| validate(&lang, &job.key, en, v, &allow));
                    match verdict {
                        Ok(text) => {
                            hint.remove(&job.key);
                            accepted.insert(job.key.clone(), (job.group, text));
                        }
                        Err(why) => {
                            hint.insert(job.key.clone(), why);
                            rejected.push(job);
                        }
                    }
                }
            }
            todo = rejected;
            if todo.is_empty() {
                break;
            }
        }
        // Save what was accepted, even when a later batch failed.
        let mut tables: BTreeMap<Group, Table> = Group::ALL
            .iter()
            .map(|g| (*g, t.table(&lang, *g).cloned().unwrap_or_default()))
            .collect();
        let fingerprints = state.entry(lang.clone()).or_default();
        for (key, (group, text)) in &accepted {
            if let Some(table) = tables.get_mut(group) {
                table.insert(key.clone(), text.clone());
            }
            if let Some(en) = t.get(files::SOURCE_LANG, key) {
                fingerprints.insert(key.clone(), files::fingerprint(en));
            }
        }
        if !accepted.is_empty() {
            for group in Group::ALL {
                let touched = accepted.values().any(|(g, _)| *g == group);
                if touched && let Some(table) = tables.get(&group) {
                    files::save(root, &lang, group, table)?;
                }
            }
            files::save_state(
                root,
                &BTreeMap::from([(lang.clone(), state[&lang].clone())]),
            )?;
        }
        let mut report = LangReport {
            lang: lang.clone(),
            written: accepted.len(),
            rejected: Vec::new(),
        };
        for job in todo {
            report.rejected.push((
                job.key.clone(),
                hint.get(&job.key).cloned().unwrap_or_default(),
            ));
        }
        if let Some(e) = fatal {
            report.rejected.push(("(translator)".to_owned(), e));
        }
        reports.push(report);
    }
    Ok(reports)
}

/// Runs with the real translator: `cmd` (or `claude -p`) on a shell.
pub fn run_real(root: &Path, opts: &Options) -> Result<Vec<LangReport>, String> {
    run(root, opts, &|p| run_command(opts.cmd.as_deref(), p))
}

/// Records today's English fingerprint for `keys` of `lang` (all its keys when `keys` is empty) without translating.
/// Returns how many fingerprints were written; a key the language does not have is an error.
pub fn mark_fresh(root: &Path, lang: &str, keys: &[String]) -> Result<usize, String> {
    check_lang(lang)?;
    let t = files::load(root)?;
    let mut fresh = files::fresh_state(&t, lang);
    if !keys.is_empty() {
        if let Some(bad) = keys.iter().find(|k| !fresh.contains_key(*k)) {
            return Err(format!("{bad:?} is not translated in {lang}"));
        }
        fresh.retain(|k, _| keys.contains(k));
    }
    let mut state = files::load_state(root)?;
    let n = fresh.len();
    state.entry(lang.to_owned()).or_default().extend(fresh);
    files::save_state(
        root,
        &BTreeMap::from([(lang.to_owned(), state[lang].clone())]),
    )?;
    Ok(n)
}
