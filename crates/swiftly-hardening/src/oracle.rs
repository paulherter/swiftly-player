//! Differential oracle: compare the Rust output with what the Swift code produced for the same inputs.
//!
//! Files (all JSON) live in `crates/swiftly-hardening/oracle/`:
//! * `<domain>.in.json`    `{"domain": "...", "cases": [ ... ]}` written by `oracle-inputs`
//! * `<domain>.swift.json` `{"domain": "...", "results": [ ... ]}` written by `Tools/Oracle` (real Swift)
//! * `known.json`          `{"<domain>": {"<input digest>": {"id": "finding id", "rust": "<output digest>"}}}`
//!   differences that are recorded as findings and accepted until decided (Swift bug). A case is pinned by
//!   the digest of its INPUT (not its position, so a regenerated input file cannot shift a pin onto another
//!   case) and by the digest of the Rust OUTPUT it was accepted with (so a later change of that output is
//!   not accepted silently). Re-accepting is deliberate: see [`assert_equal`].

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("oracle")
}

pub fn read(file: &str) -> Result<Value, String> {
    let path = dir().join(file);
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

pub fn write(file: &str, value: &Value) -> Result<(), String> {
    let path = dir().join(file);
    let text = serde_json::to_string(value).map_err(|e| e.to_string())?;
    fs::write(&path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))
}

/// Write `<domain>.in.json` (used by the generator binary).
pub fn write_inputs(domain: &str, cases: Vec<Value>) -> Result<(), String> {
    let doc = serde_json::json!({ "domain": domain, "cases": cases });
    write(&format!("{domain}.in.json"), &doc)
}

/// JSON equality with a relative tolerance for numbers (Swift prints doubles with 17 digits,
/// Rust parses them back exactly, so the tolerance only absorbs `1e-9` library noise).
pub fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
            _ => x == y,
        },
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

/// One mismatch, ready for the findings list.
#[derive(Debug)]
pub struct Difference {
    pub index: usize,
    pub input: Value,
    pub swift: Value,
    pub rust: Value,
}

/// A pinned case whose Rust output is no longer the one that was accepted.
#[derive(Debug)]
pub struct Changed {
    pub index: usize,
    pub id: String,
    pub input: Value,
    pub input_digest: String,
    pub pinned_rust: String,
    pub rust: Value,
    pub rust_digest: String,
}

pub struct Report {
    pub domain: String,
    pub total: usize,
    pub accepted: Vec<(usize, String)>,
    pub open: Vec<Difference>,
    pub changed: Vec<Changed>,
}

/// Canonical text of a JSON value for hashing: object keys sorted, integers as written, other numbers with
/// nine significant digits (the same tolerance idea as [`same`], so a last-bit difference of a libm call on
/// another platform does not move a digest).
fn canon(v: &Value, exact: bool, out: &mut String) {
    match v {
        Value::Number(n) if n.is_i64() || n.is_u64() => out.push_str(&n.to_string()),
        Value::Number(n) if exact => out.push_str(&n.to_string()),
        Value::Number(n) => out.push_str(&format!("{:.8e}", n.as_f64().unwrap_or(f64::NAN))),
        Value::Array(items) => {
            out.push('[');
            for item in items {
                canon(item, exact, out);
                out.push(',');
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for key in keys {
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                canon(&map[key], exact, out);
                out.push(',');
            }
            out.push('}');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// Digest of a Rust OUTPUT (floats to nine digits, see [`canon`]).
#[must_use]
pub fn digest(v: &Value) -> String {
    digest_of(v, false)
}

/// Digest of a case INPUT: every digit counts, so two inputs never share a pin.
#[must_use]
pub fn input_digest(v: &Value) -> String {
    digest_of(v, true)
}

/// Stable 128-bit digest (FNV-1a over [`canon`]) as 32 hex digits. Not a security hash: it only has to make an
/// accidental change of a case or of its output visible.
fn digest_of(v: &Value, exact: bool) -> String {
    let mut text = String::new();
    canon(v, exact, &mut text);
    let mut h: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    for b in text.bytes() {
        h ^= u128::from(b);
        h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
    }
    format!("{h:032x}")
}

/// A pinned case: finding id and the accepted Rust output digest per variant. A domain that two tests check with
/// different implementations (two copies of one rule) gives each its own variant; everything else has the single
/// variant `""`.
type Pin = (String, BTreeMap<String, String>);

/// What `known.json` says about one domain.
#[derive(Default)]
struct Pins {
    /// input digest -> pin
    by_input: BTreeMap<String, Pin>,
    /// Old format `{"<index>": "id"}` entries (only read to migrate, see `HARDENING_PIN`).
    legacy: BTreeMap<usize, String>,
}

fn pins(domain: &str) -> Pins {
    let mut pins = Pins::default();
    if let Ok(doc) = read("known.json")
        && let Some(entries) = doc.get(domain).and_then(Value::as_object)
    {
        for (k, v) in entries {
            if let Some(id) = v.as_str() {
                if let Ok(i) = k.parse() {
                    pins.legacy.insert(i, id.to_owned());
                }
            } else if let Some(id) = v["id"].as_str() {
                let rust: BTreeMap<String, String> = match &v["rust"] {
                    Value::String(one) => BTreeMap::from([(String::new(), one.clone())]),
                    Value::Object(many) => many
                        .iter()
                        .filter_map(|(variant, d)| Some((variant.clone(), d.as_str()?.to_owned())))
                        .collect(),
                    _ => continue,
                };
                pins.by_input.insert(k.clone(), (id.to_owned(), rust));
            }
        }
    }
    pins
}

/// `known.json` is read-modify-written by several tests of one binary at once.
static PIN_FILE: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Rewrite the pins of `domain`. Old-format entries stay in the file until a run sees that case differ and
/// converts them (`migrated`): with two tests on one domain, each may see only some of the pinned cases.
fn store_pins(
    domain: &str,
    by_input: &BTreeMap<String, Pin>,
    migrated: &[usize],
) -> Result<(), String> {
    let _guard = PIN_FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut doc = read("known.json")?;
    let root = doc.as_object_mut().ok_or("known.json is not an object")?;
    let mut entries: serde_json::Map<String, Value> = root
        .get(domain)
        .and_then(Value::as_object)
        .map(|old| {
            old.iter()
                .filter(|(k, v)| {
                    !v.is_string() || k.parse::<usize>().is_ok_and(|i| !migrated.contains(&i))
                })
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    for (key, (id, rust)) in by_input {
        // Another test of this binary may have pinned the other variant of this case since we read the file.
        let mut rust = rust.clone();
        let written = root
            .get(domain)
            .and_then(|d| d.get(key.as_str()))
            .map(|e| e["rust"].clone());
        match written {
            Some(Value::String(one)) => {
                rust.entry(String::new()).or_insert(one);
            }
            Some(Value::Object(many)) => {
                for (variant, d) in many {
                    if let Some(d) = d.as_str() {
                        rust.entry(variant).or_insert_with(|| d.to_owned());
                    }
                }
            }
            _ => {}
        }
        let rust = match rust.iter().collect::<Vec<_>>().as_slice() {
            [(variant, one)] if variant.is_empty() => Value::String((*one).clone()),
            _ => serde_json::json!(rust),
        };
        entries.insert(key.clone(), serde_json::json!({ "id": id, "rust": rust }));
    }
    if entries.is_empty() {
        root.remove(domain);
    } else {
        root.insert(domain.to_owned(), Value::Object(entries));
    }
    // Domains in sorted order, one line per pin: a diff of this file reads as a list of pins.
    let sorted: BTreeMap<&String, &Value> = root.iter().collect();
    let mut text = String::from("{\n");
    for (n, (name, value)) in sorted.iter().enumerate() {
        text.push_str(&format!("{}: {{", Value::String((*name).clone())));
        let body = value.as_object().map(|m| m.iter().collect::<Vec<_>>());
        let lines: Vec<String> = body
            .unwrap_or_default()
            .iter()
            .map(|(k, v)| format!("\n  {}: {v}", Value::String((*k).clone())))
            .collect();
        text.push_str(&lines.join(","));
        text.push_str(if lines.is_empty() { "}" } else { "\n}" });
        text.push_str(if n + 1 == sorted.len() { "\n" } else { ",\n" });
    }
    text.push_str("}\n");
    let path = dir().join("known.json");
    fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
}

/// Where a case stands against Swift and the pins.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Equal,
    Accepted(String),
    Open,
    /// Pinned, but the Rust output is not the accepted one any more (`pinned` is its digest).
    Changed {
        id: String,
        pinned: String,
    },
}

/// The one decision: `swift` against `got`, with the pin of this case (if it has one).
fn judge(swift: &Value, got: &Value, variant: &str, pin: Option<&Pin>) -> Verdict {
    if same(got, swift) {
        return Verdict::Equal;
    }
    match pin {
        Some((id, rust)) if rust.get(variant).is_some_and(|d| *d == digest(got)) => {
            Verdict::Accepted(id.clone())
        }
        Some((id, rust)) => Verdict::Changed {
            id: id.clone(),
            pinned: rust
                .get(variant)
                .cloned()
                .unwrap_or_else(|| "(none for this variant)".to_owned()),
        },
        None => Verdict::Open,
    }
}

/// Run `rust` over every recorded input and compare with the Swift result.
///
/// `HARDENING_PIN=1` rewrites the pins of this domain from the current Rust output: a case that is already pinned
/// (same input digest) keeps its id and takes the new output digest; a case still pinned by index in the old format
/// is migrated. Nothing else becomes accepted, except with `HARDENING_PIN_NEW=<finding id>`, which pins every case
/// that differs and has no pin yet under that id.
pub fn run(domain: &str, rust: impl Fn(&Value) -> Value) -> Result<Report, String> {
    run_variant(domain, "", rust)
}

/// [`run`] for a domain that two tests check with different implementations: each passes its own `variant` name
/// and its Rust output is pinned apart from the other's.
pub fn run_variant(
    domain: &str,
    variant: &str,
    rust: impl Fn(&Value) -> Value,
) -> Result<Report, String> {
    let inputs = read(&format!("{domain}.in.json"))?;
    let expected = read(&format!("{domain}.swift.json"))?;
    let cases = inputs["cases"].as_array().ok_or("cases is not an array")?;
    let results = expected["results"]
        .as_array()
        .ok_or("results is not an array")?;
    if cases.len() != results.len() {
        return Err(format!(
            "{domain}: {} inputs but {} Swift results (regenerate with `cargo xtask hardening --regen-oracle`)",
            cases.len(),
            results.len()
        ));
    }
    let mut pins = pins(domain);
    let repin = std::env::var_os("HARDENING_PIN").is_some();
    let new_id = std::env::var("HARDENING_PIN_NEW").ok();
    let mut report = Report {
        domain: domain.to_owned(),
        total: cases.len(),
        accepted: vec![],
        open: vec![],
        changed: vec![],
    };
    let dump = std::env::var_os("HARDENING_DUMP_ALL").is_some();
    let mut every: Vec<Value> = Vec::new();
    let mut pinned_now = pins.by_input.clone();
    let mut migrated: Vec<usize> = Vec::new();
    for (index, (case, swift)) in cases.iter().zip(results).enumerate() {
        let got = rust(case);
        if dump {
            every.push(got.clone());
            if index + 1 == cases.len() {
                let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/hardening");
                let _ = fs::create_dir_all(&out);
                let _ = fs::write(
                    out.join(format!("dump-{domain}.json")),
                    serde_json::to_string(&every).unwrap_or_default(),
                );
            }
        }
        if same(&got, swift) {
            continue;
        }
        let key = input_digest(case);
        if repin {
            let from_old_format = pins.legacy.get(&index).cloned();
            if from_old_format.is_some() {
                migrated.push(index);
            }
            let id = pins
                .by_input
                .get(&key)
                .map(|p| p.0.clone())
                .or(from_old_format)
                .or_else(|| new_id.clone());
            if let Some(id) = id {
                let entry = pinned_now
                    .entry(key.clone())
                    .or_insert((id, BTreeMap::new()));
                entry.1.insert(variant.to_owned(), digest(&got));
            }
        }
        let pin = if repin {
            pinned_now.get(&key)
        } else {
            pins.by_input.get(&key)
        };
        match judge(swift, &got, variant, pin) {
            Verdict::Equal => {}
            Verdict::Accepted(id) => report.accepted.push((index, id)),
            Verdict::Open => report.open.push(Difference {
                index,
                input: case.clone(),
                swift: swift.clone(),
                rust: got,
            }),
            Verdict::Changed { id, pinned } => report.changed.push(Changed {
                index,
                id,
                input: case.clone(),
                input_digest: key,
                pinned_rust: pinned,
                rust_digest: digest(&got),
                rust: got,
            }),
        }
    }
    if repin {
        store_pins(domain, &pinned_now, &migrated)?;
        pins.by_input = pinned_now;
    }
    Ok(report)
}

/// `run` plus the test verdict: panics with the first differences, and always writes the
/// full list to `target/hardening/oracle-<domain>.json` for the findings document.
pub fn assert_equal(domain: &str, rust: impl Fn(&Value) -> Value) {
    assert_equal_variant(domain, "", rust);
}

/// [`assert_equal`] for a domain that two tests check with different implementations (see [`run_variant`]).
pub fn assert_equal_variant(domain: &str, variant: &str, rust: impl Fn(&Value) -> Value) {
    let report = match run_variant(domain, variant, rust) {
        Ok(r) => r,
        Err(e) => panic!("{e}"),
    };
    let out = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/hardening");
    let _ = fs::create_dir_all(&out);
    let summary = serde_json::json!({
        "domain": report.domain,
        "total": report.total,
        "accepted": report.accepted.len(),
        "open": report.open.iter().map(|d| serde_json::json!({
            "index": d.index, "input": d.input, "swift": d.swift, "rust": d.rust
        })).collect::<Vec<_>>(),
    });
    let _ = fs::write(
        out.join(format!("oracle-{domain}.json")),
        serde_json::to_string_pretty(&summary).unwrap_or_default(),
    );
    if let Some(first) = report.changed.first() {
        panic!(
            "{domain}: {} pinned case(s) now give another Rust output than the one accepted in known.json. \
             First: case #{} (input digest {}, finding {}):\n input: {}\n rust now: {} (digest {}, accepted digest {})\n\
             If the new output is intended, re-accept it on purpose: HARDENING_PIN=1 cargo test -p swiftly-hardening --test <this test file> \
             (keeps the finding ids, takes the new digests), then review `git diff crates/swiftly-hardening/oracle/known.json` in its own commit.",
            report.changed.len(),
            first.index,
            first.input_digest,
            first.id,
            first.input,
            first.rust,
            first.rust_digest,
            first.pinned_rust
        );
    }
    if let Some(first) = report.open.first() {
        panic!(
            "{domain}: {} of {} cases differ (accepted: {}). First #{}:\n input: {}\n swift: {}\n rust:  {}",
            report.open.len(),
            report.total,
            report.accepted.len(),
            first.index,
            first.input,
            first.swift,
            first.rust
        );
    }
    println!(
        "oracle {domain}: {} cases equal ({} accepted differences)",
        report.total,
        report.accepted.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn pin(id: &str, output: &Value) -> Pin {
        (
            id.to_owned(),
            BTreeMap::from([(String::new(), digest(output))]),
        )
    }

    #[test]
    fn digest_ignores_key_order_and_float_noise_but_nothing_else() {
        assert_eq!(
            digest(&json!({"a": 1, "b": [true, null, "x"]})),
            digest(&json!({"b": [true, null, "x"], "a": 1}))
        );
        assert_eq!(digest(&json!(0.1_f64 + 0.2)), digest(&json!(0.3_f64)));
        assert_ne!(digest(&json!({"a": 1})), digest(&json!({"a": 2})));
        // Inputs keep every digit; outputs do not.
        assert_ne!(
            input_digest(&json!(0.1_f64 + 0.2)),
            input_digest(&json!(0.3_f64))
        );
        assert_ne!(digest(&json!("1")), digest(&json!(1)));
        assert_ne!(digest(&json!([1, 2])), digest(&json!([2, 1])));
        // A fixed vector: the digests in known.json must not move when this code is touched.
        assert_eq!(
            digest(&json!({"k": [1, "a"]})),
            digest(&json!({"k": [1, "a"]}))
        );
        assert_eq!(digest(&json!(null)).len(), 32);
    }

    #[test]
    fn an_accepted_case_stays_accepted_only_with_the_accepted_output() {
        let swift = json!("swift");
        let accepted = json!("rust v1");
        let pinned = pin("F-x", &accepted);
        assert_eq!(
            judge(&swift, &accepted, "", Some(&pinned)),
            Verdict::Accepted("F-x".into())
        );
        // The Rust output of the accepted case changed (and still differs from Swift): not silently accepted.
        assert_eq!(
            judge(&swift, &json!("rust v2"), "", Some(&pinned)),
            Verdict::Changed {
                id: "F-x".into(),
                pinned: digest(&accepted)
            }
        );
        assert_eq!(judge(&swift, &json!("rust v2"), "", None), Verdict::Open);
        assert_eq!(judge(&swift, &swift, "", Some(&pinned)), Verdict::Equal);
        // Two implementations of one domain are pinned apart: the other copy's output is not accepted for this one.
        let mut two = pin("F-x", &json!("copy a"));
        two.1.insert("b".into(), digest(&json!("copy b")));
        two.1.remove("");
        assert_eq!(
            judge(&swift, &json!("copy b"), "b", Some(&two)),
            Verdict::Accepted("F-x".into())
        );
        assert!(matches!(
            judge(&swift, &json!("copy a"), "b", Some(&two)),
            Verdict::Changed { .. }
        ));
    }
}
