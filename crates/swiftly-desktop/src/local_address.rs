//! 127.0.0.1 never goes to a proxy.
//!
//! The player opens some titles at an address of the app itself ([`crate::stream_relay`]). A proxy named in the environment
//! (`http_proxy`, `all_proxy`) would get that request too: neither FFmpeg nor curl, one of
//! which libmpv loads with, makes an exception for 127.0.0.1. Both read `no_proxy`, so the address is added there.

/// The address as the relay writes it.
const LOCAL: &str = "127.0.0.1";

/// The `no_proxy` that also names 127.0.0.1; `None` when there is nothing to change. `lower` and `upper` are the values of
/// `no_proxy` and `NO_PROXY`.
fn with_local(lower: Option<&str>, upper: Option<&str>) -> Option<String> {
    let filled = |n: Option<&'_ str>| {
        n.map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
    };
    let named = filled(lower).or_else(|| filled(upper));
    let Some(named) = named else {
        return Some(LOCAL.to_owned());
    };
    let there = named == "*" || named.split([',', ' ']).any(|n| n == LOCAL);
    let whole = if there {
        named
    } else {
        format!("{named},{LOCAL}")
    };
    (lower.map(str::trim) != Some(whole.as_str())).then_some(whole)
}

/// Adds 127.0.0.1 to `no_proxy` in a run whose environment names a proxy. It does not wait for own headers: the first ones may
/// be entered at any time, and by then other threads read the environment. Every other address goes the way it went.
///
/// Known limit: on Windows the exceptions of the system (`ProxyOverride`) count for the app's requests only while no
/// `no_proxy` is there. Where that is so they stay in force until own headers are saved ([`waits`]); the first own headers
/// of such a profile count here from the next start on, and the exceptions no longer do.
///
/// Only for the start of `main`: no other thread may run yet.
pub fn keep_from_the_proxy() {
    keep(system_has_exceptions);
}

/// The same with the answer to whether the system names exceptions: a test gives its own, else it would hang on the computer.
fn keep(system_has_exceptions: impl FnOnce() -> bool) {
    let var = |name: &str| std::env::var(name).ok();
    let filled = |name: &&str| var(name).is_some_and(|v| !v.trim().is_empty());
    if !["http_proxy", "HTTP_PROXY", "all_proxy", "ALL_PROXY"]
        .iter()
        .any(filled)
        || waits(
            ["no_proxy", "NO_PROXY"].iter().any(filled),
            system_has_exceptions(),
            || own_headers_saved() || crate::stream_relay::relays_sign_ins(),
        )
    {
        return;
    }
    if let Some(value) = with_local(var("no_proxy").as_deref(), var("NO_PROXY").as_deref()) {
        set_no_proxy(&value);
    }
}

/// Whether a new `no_proxy` would only switch off exceptions of the system: there are some, the environment names none
/// itself, and no title comes from an address of the app so far (`relayed`).
fn waits(named: bool, system: bool, relayed: impl FnOnce() -> bool) -> bool {
    system && !named && !relayed()
}

/// Whether the system names addresses that go past its proxy, read as the app's transport reads them.
#[cfg(windows)]
fn system_has_exceptions() -> bool {
    windows_registry::CURRENT_USER
        .open(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .is_ok_and(|s| {
            s.get_u32("ProxyEnable").unwrap_or(0) != 0
                && s.get_string("ProxyOverride")
                    .is_ok_and(|v| !v.trim().is_empty())
        })
}

/// Elsewhere the transport knows no such list.
#[cfg(not(windows))]
fn system_has_exceptions() -> bool {
    false
}

/// Whether the settings hold own headers of any server. Only reads the file: it is too early for the store.
fn own_headers_saved() -> bool {
    // A run that still has to be given a folder of its own is stopped later, where it asks for it.
    if crate::own_dir::is_required() && !crate::store::config_dir_is_chosen() {
        return false;
    }
    let json = |text: &str| serde_json::from_str::<serde_json::Value>(text).ok();
    std::fs::read_to_string(crate::store::config_dir().join("settings.json"))
        .ok()
        .and_then(|text| json(&text))
        .and_then(|all| {
            let table = all.get(swiftly_vm::OWN_HEADERS_KEY)?.as_str()?;
            // Kept in the protected place: there is an entry only while some server has headers.
            if table == swiftly_settings::MARK {
                return Some(true);
            }
            // The table itself.
            json(table)?.as_object().map(|t| !t.is_empty())
        })
        .unwrap_or(false)
}

#[cfg(not(windows))]
#[allow(unsafe_code)]
fn set_no_proxy(value: &str) {
    // SAFETY: called before the first thread of the process starts, so nobody reads the environment meanwhile.
    unsafe { std::env::set_var("no_proxy", value) }
}

/// Through the C runtime: FFmpeg reads the copy of the environment that it keeps, which `set_var` would not reach. The
/// runtime passes the change on to the process.
#[cfg(windows)]
#[allow(unsafe_code)]
fn set_no_proxy(value: &str) {
    unsafe extern "C" {
        fn _wputenv_s(name: *const u16, value: *const u16) -> i32;
    }
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (name, value) = (wide("no_proxy"), wide(value));
    // SAFETY: both are zero-terminated and outlive the call, which copies them; no other thread runs yet.
    let _ = unsafe { _wputenv_s(name.as_ptr(), value.as_ptr()) };
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::{keep, own_headers_saved, waits, with_local};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::process::Command;
    use swiftly_net::{HttpRequest, HttpTransport, Method, ReqwestTransport, Url};

    /// A service on 127.0.0.1 that answers every request with `body`; its port.
    fn answers(body: &'static str) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            while let Ok((mut s, _)) = listener.accept() {
                let _ = s.read(&mut [0u8; 4096]);
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        port
    }

    /// The other half of [`only_the_own_address_goes_past_the_proxy`], in a process whose environment names the proxy.
    #[test]
    fn asks_in_a_run_with_a_proxy() {
        let Ok(local) = std::env::var("SWIFTLY_TEST_LOCAL") else {
            return;
        };
        let exceptions = std::env::var_os("SWIFTLY_TEST_EXCEPTIONS").is_some();
        keep(|| exceptions);
        println!("NAMED {:?}", std::env::var("no_proxy").ok());
        println!("HEADERS {}", own_headers_saved());
        if exceptions {
            // Made up, so the transport of this process does not know them.
            return;
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .unwrap();
        for url in [local.as_str(), "http://server.invalid/film"] {
            let request = HttpRequest::new(Method::Get, Url::parse(url).unwrap());
            let net = ReqwestTransport::new().unwrap();
            let answer = rt.block_on(net.send(request)).unwrap();
            println!("GOT {}", String::from_utf8_lossy(&answer.body));
        }
    }

    #[test]
    fn only_the_own_address_goes_past_the_proxy() {
        let proxy = format!("http://127.0.0.1:{}", answers("proxy"));
        let local = format!("http://127.0.0.1:{}/film", answers("direct"));
        let dir = std::env::temp_dir().join(format!("swiftly-f475-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Also before the first own headers are saved: they may be entered while the app runs.
        let gate = r#"{"net.ownHeaders":"{\"http://nas.lan\":[{\"name\":\"X-Gate\",\"wert\":\"made-up\"}]}"}"#;
        let none = r#"{"net.ownHeaders":"{}"}"#;
        let marked = r#"{"net.ownHeaders":"swiftly:protected"}"#;
        let (own, both) = (r#"Some("127.0.0.1")"#, r#"Some("nas.lan,127.0.0.1")"#);
        for (text, headers, kept, exceptions, named) in [
            (Some(gate), true, None, false, own),
            (Some(gate), true, Some("nas.lan"), false, both),
            (Some(marked), true, None, false, own),
            (Some(none), false, None, false, own),
            (None, false, None, false, own),
            (None, false, Some("nas.lan"), false, both),
            // Exceptions of the system stay in force until there are own headers.
            (None, false, None, true, "None"),
            (Some(gate), true, None, true, own),
            (None, false, Some("nas.lan"), true, both),
        ] {
            let file = dir.join("settings.json");
            match text {
                Some(text) => std::fs::write(&file, text).unwrap(),
                None => drop(std::fs::remove_file(&file)),
            }
            let mut child = Command::new(std::env::current_exe().unwrap());
            for name in [
                "HTTP_PROXY",
                "ALL_PROXY",
                "all_proxy",
                "NO_PROXY",
                "no_proxy",
            ] {
                child.env_remove(name);
            }
            if let Some(kept) = kept {
                child.env("no_proxy", kept);
            }
            child.env_remove("SWIFTLY_TEST_EXCEPTIONS");
            if exceptions {
                child.env("SWIFTLY_TEST_EXCEPTIONS", "1");
            }
            // The switch of the relay is off: this holds in the state that ships.
            child.env_remove("SWIFTLY_RELAY_SIGN_IN");
            let out = child
                .args([
                    "--exact",
                    "local_address::tests::asks_in_a_run_with_a_proxy",
                ])
                .args(["--nocapture", "--test-threads=1"])
                .env("http_proxy", &proxy)
                .env("SWIFTLY_CONFIG_DIR", &dir)
                .env("SWIFTLY_TEST_LOCAL", &local)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            let got: Vec<&str> = said
                .lines()
                .filter_map(|l| l.split_once("GOT ").map(|(_, g)| g))
                .collect();
            let expected: &[&str] = if exceptions {
                &[]
            } else {
                &["direct", "proxy"]
            };
            assert_eq!(got, expected, "{text:?} {kept:?}");
            assert!(
                said.contains(&format!("NAMED {named}\n")),
                "{text:?} {kept:?}"
            );
            assert!(
                said.contains(&format!("HEADERS {headers}\n")),
                "{text:?} {kept:?}"
            );
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Without a proxy in the environment nothing is written into it.
    #[test]
    fn no_proxy_no_change() {
        if std::env::var_os("SWIFTLY_TEST_NO_PROXY").is_some() {
            // Without exceptions, which would also keep it from writing anything.
            keep(|| false);
            println!("NAMED {:?}", std::env::var("no_proxy").ok());
            return;
        }
        let mut child = Command::new(std::env::current_exe().unwrap());
        for name in [
            "http_proxy",
            "HTTP_PROXY",
            "ALL_PROXY",
            "all_proxy",
            "NO_PROXY",
            "no_proxy",
        ] {
            child.env_remove(name);
        }
        let out = child
            .args(["--exact", "local_address::tests::no_proxy_no_change"])
            .args(["--nocapture", "--test-threads=1"])
            .env("SWIFTLY_TEST_NO_PROXY", "1")
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("NAMED None\n"));
    }

    #[test]
    fn exceptions_of_the_system_stay_until_there_are_own_headers() {
        assert!(waits(false, true, || false));
        assert!(!waits(false, true, || true));
        // Named in the environment, the list of the system does not count anyway.
        assert!(!waits(true, true, || false));
        assert!(!waits(false, false, || false));
    }

    #[test]
    fn the_own_address_joins_what_is_there() {
        let is = |lower, upper, value: Option<&str>| {
            assert_eq!(
                with_local(lower, upper).as_deref(),
                value,
                "{lower:?} {upper:?}"
            );
        };
        is(None, None, Some("127.0.0.1"));
        is(Some(""), None, Some("127.0.0.1"));
        is(Some("nas.lan,.home"), None, Some("nas.lan,.home,127.0.0.1"));
        // curl only looks at the second one while the first is not there: what it names must stay.
        is(None, Some("nas.lan"), Some("nas.lan,127.0.0.1"));
        is(Some(""), Some("nas.lan"), Some("nas.lan,127.0.0.1"));
        is(Some("a.lan"), Some("b.lan"), Some("a.lan,127.0.0.1"));
        // Everything or the address itself is already named. A `*` counts for curl only when it stands alone.
        is(Some("*"), None, None);
        is(None, Some("*"), Some("*"));
        is(Some("a.lan, 127.0.0.1"), None, None);
        is(Some("a.lan 127.0.0.1"), None, None);
        is(Some("127.0.0.10"), None, Some("127.0.0.10,127.0.0.1"));
    }
}
