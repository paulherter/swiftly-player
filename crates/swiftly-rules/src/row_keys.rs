//! The key of a list row: a server can name the same title twice in one list, a list on screen needs every key once.

/// Makes `keys` unique within one list: the first use of a key stays as it is, the n-th repeat becomes `key#n`.
/// The order of a list is stable, so a row keeps its key from one answer to the next.
#[must_use]
pub fn unique_keys(keys: Vec<String>) -> Vec<String> {
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(keys.len());
    for key in keys {
        let n = seen.entry(key.clone()).or_insert(0);
        *n += 1;
        let mut candidate = if *n == 1 {
            key.clone()
        } else {
            format!("{key}#{n}")
        };
        // A real id that already looks like `x#2` must not collide with a generated key.
        while *n > 1 && out.contains(&candidate) {
            *n += 1;
            candidate = format!("{key}#{n}");
        }
        out.push(candidate);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::unique_keys;

    #[test]
    fn a_repeat_gets_its_own_key_and_the_first_use_keeps_the_id() {
        let keys = |ids: &[&str]| unique_keys(ids.iter().map(|i| (*i).to_owned()).collect());
        assert_eq!(keys(&["a", "b", "a", "a"]), ["a", "b", "a#2", "a#3"]);
        assert_eq!(keys(&["a#2", "a", "a"]), ["a#2", "a", "a#3"]);
    }
}
