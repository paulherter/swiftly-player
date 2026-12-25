//! Whose server an address belongs to, and where a server has moved to when the check of a typed address was led on.

use url::Url;

/// The same scheme, name and port, or the same name moving from http to https on any port (`vouched`: the certificate of
/// `to` is checked, or the user accepted it for this host); never from https to http.
pub fn same_server(from: &Url, to: &Url, vouched: bool) -> bool {
    from.host_str() == to.host_str()
        && if from.scheme() == to.scheme() {
            from.port_or_known_default() == to.port_or_known_default()
        } else {
            from.scheme() == "http" && to.scheme() == "https" && vouched
        }
}

/// The address a server answers under now, when it is another one than the address that was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerMove {
    /// The address that was asked, without a slash at the end.
    pub from: String,
    /// The address that answered, without a slash at the end.
    pub to: String,
    /// Another name: the user decides before anything is typed for it. `false`: the same name, the new address is taken
    /// without a question.
    pub ask: bool,
    /// The own server by [`same_server`]: the user's own headers go along to the new address. Otherwise they do not.
    pub own: bool,
}

/// Scheme, name, port and path of a server address; no user, query or fragment.
fn base_text(url: &Url) -> String {
    let mut plain = url.clone();
    let _ = plain.set_username("");
    let _ = plain.set_password(None);
    plain.set_query(None);
    plain.set_fragment(None);
    plain.as_str().trim_end_matches('/').to_owned()
}

impl ServerMove {
    /// The move from one server address to another. `None` when both are the same, when one is no http(s) address, and
    /// always from https to http.
    pub fn between(from: &str, to: &str) -> Option<Self> {
        let (old, new) = (Url::parse(from).ok()?, Url::parse(to).ok()?);
        let web = |u: &Url| matches!(u.scheme(), "http" | "https") && u.host_str().is_some();
        if !web(&old) || !web(&new) || (old.scheme() == "https" && new.scheme() == "http") {
            return None;
        }
        let (from, to) = (base_text(&old), base_text(&new));
        if from == to {
            return None;
        }
        let name = |u: &Url| {
            u.host_str()
                .unwrap_or_default()
                .trim_end_matches('.')
                .to_ascii_lowercase()
        };
        Some(Self {
            ask: name(&old) != name(&new),
            // The answer has come from there, so its certificate has passed.
            own: same_server(&old, &new, true),
            from,
            to,
        })
    }

    /// The move an answer tells of: `asked` is a request under `base`, `answered` the address its answer came from. `None`
    /// also when the answer came from another path than the one asked for: it names no server address then.
    pub fn of_answer(base: &Url, asked: &Url, answered: &Url) -> Option<Self> {
        let path = asked
            .path()
            .strip_prefix(base.path().trim_end_matches('/'))?;
        let at = answered.path().len().checked_sub(path.len())?;
        let (before, end) = answered.path().split_at_checked(at)?;
        if path.len() < 2 || !end.eq_ignore_ascii_case(path) {
            return None;
        }
        let mut to = answered.clone();
        to.set_path(before);
        Self::between(base.as_str(), to.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(s: &str) -> Url {
        Url::parse(s).expect("url")
    }

    fn told(base: &str, answered: &str) -> Option<(String, bool, bool)> {
        let asked = format!("{}/System/Info/Public", base.trim_end_matches('/'));
        ServerMove::of_answer(&url(base), &url(&asked), &url(answered))
            .map(|m| (m.to, m.ask, m.own))
    }

    #[test]
    fn the_same_name_is_taken_and_another_one_is_asked_for() {
        const PATH: &str = "/System/Info/Public";
        for (base, answered, to, ask, own) in [
            (
                "http://a.test",
                "https://a.test",
                "https://a.test",
                false,
                true,
            ),
            (
                "http://a.test:8096",
                "https://a.test:8920",
                "https://a.test:8920",
                false,
                true,
            ),
            (
                "http://a.test/",
                "http://a.test/jelly",
                "http://a.test/jelly",
                false,
                true,
            ),
            (
                "https://a.test",
                "https://a.test:8920",
                "https://a.test:8920",
                false,
                false,
            ),
            (
                "http://a.test",
                "https://tv.a.test",
                "https://tv.a.test",
                true,
                false,
            ),
            (
                "https://a.test/old",
                "https://b.test/new",
                "https://b.test/new",
                true,
                false,
            ),
            (
                "http://192.168.1.5:8096",
                "https://a.test",
                "https://a.test",
                true,
                false,
            ),
        ] {
            assert_eq!(
                told(base, &format!("{answered}{PATH}")),
                Some((to.to_owned(), ask, own)),
                "{base} {answered}"
            );
        }
    }

    #[test]
    fn no_move_without_another_address_of_a_server() {
        for (base, answered) in [
            ("https://a.test", "https://a.test/System/Info/Public"),
            ("https://A.test:443/", "https://a.test/system/info/public"),
            // Never from https to http, whatever the name.
            ("https://a.test", "http://a.test/System/Info/Public"),
            ("https://a.test", "http://b.test:8096/System/Info/Public"),
            // Another page than the one asked for.
            ("http://a.test", "https://login.test/start"),
            ("http://a.test", "https://b.test/"),
        ] {
            assert_eq!(told(base, answered), None, "{base} {answered}");
        }
        assert_eq!(ServerMove::between("http://a.test", "file:///etc"), None);
        assert_eq!(ServerMove::between("http://a.test", "nothing"), None);
    }

    #[test]
    fn the_new_address_holds_no_access_and_no_query() {
        let to = told(
            "http://a.test",
            "https://user:made-up@b.test/x/System/Info/Public?token=made-up#part",
        );
        assert_eq!(to, Some(("https://b.test/x".to_owned(), true, false)));
    }
}
