//! The stored answer to "this server is not encrypted, connect anyway?" (u7-9): per server
//! (`host[:port]`), on the device only. A tiny JSON map, so every host (the login model, the
//! legacy sign-in, the desktop backend) keeps it in whatever device-local store it has.

use std::collections::BTreeMap;

use swiftly_net::{InsecureChoice, Url, starts_on_http};

/// The key of a server: `host` or `host:port`, lower case.
pub fn insecure_key(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    })
}

/// Does an address that a server says about itself (network search) need the `InsecureServer` question first? Nobody typed its
/// `http://`, so only a home address goes without one. `Some`: the address without its scheme, for the field after a no.
pub fn found_needs_asking(address: &str) -> Option<String> {
    let url = Url::parse(address).ok()?;
    if url.scheme() != "http" || starts_on_http(url.host_str()?) {
        return None;
    }
    address.split_once("://").map(|(_, rest)| rest.to_owned())
}

/// The host of an address, without port and brackets.
pub fn insecure_host(url: &str) -> Option<String> {
    let host = Url::parse(url).ok()?.host_str()?.to_owned();
    Some(host.trim_matches(['[', ']']).to_owned())
}

fn decode(raw: &str) -> BTreeMap<String, String> {
    serde_json::from_str(raw).unwrap_or_default()
}

/// The stored answer for `url`, if any.
pub fn choice_get(raw: &str, url: &str) -> Option<InsecureChoice> {
    match decode(raw).get(&insecure_key(url)?)?.as_str() {
        "allow" => Some(InsecureChoice::Allow),
        // A stored "decline" from an older version is ignored: a cancel is not an answer, so it asks again.
        _ => None,
    }
}

/// `raw` with the answer for `url` set (only `Allow` is kept, `Decline` removes the entry); `raw` unchanged when the address has no host.
pub fn choice_put(raw: &str, url: &str, choice: InsecureChoice) -> String {
    let Some(key) = insecure_key(url) else {
        return raw.to_owned();
    };
    let mut all = decode(raw);
    match choice {
        InsecureChoice::Allow => {
            all.insert(key, "allow".to_owned());
        }
        // Only "allow" is stored. A cancel is never remembered (it would end every later try without the
        // question and no screen could undo it), and it withdraws anything stored for that server.
        InsecureChoice::Decline => {
            all.remove(&key);
        }
    }
    serde_json::to_string(&all).unwrap_or_else(|_| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_per_server_and_round_trip() {
        let raw = choice_put("", "http://Media.Example.com:8096", InsecureChoice::Allow);
        let raw = choice_put(&raw, "https://other.example.com", InsecureChoice::Allow);
        assert_eq!(
            choice_get(&raw, "http://media.example.com:8096/x"),
            Some(InsecureChoice::Allow)
        );
        assert_eq!(choice_get(&raw, "http://media.example.com:9"), None);
        assert_eq!(
            choice_get(&raw, "http://other.example.com"),
            Some(InsecureChoice::Allow)
        );
        assert_eq!(choice_get("garbage", "http://a.test"), None);
        assert_eq!(
            insecure_host("http://[fe80::1]:8096").as_deref(),
            Some("fe80::1")
        );
    }
}
