//! "Share log" on a TV: the TV has no share sheet and no mail, so it serves the log file for a short time
//! on the local network and shows a QR code with the address; the phone scans it and downloads the file.
//!
//! Sans-I/O: the host owns the socket and the random bytes. It reads one request head from a connection, calls
//! [`LogLink::answer`], writes the bytes back and closes the connection. Only the exact path
//! `/<token>/Swiftly-Protokoll.txt` answers; anything else is a bare 404, so a scan of the network finds nothing.

use crate::log_ring::SHARE_FILE_NAME;

/// Characters of the token: no `0/O`, `1/I/L`, so it can be typed from the screen too. 32 of them, so one random
/// byte maps to one character without bias.
const ALPHABET: &[u8; 32] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ_";

/// Characters in the token: 60 bits.
pub const TOKEN_LEN: usize = 12;

/// How often the file may be fetched (a phone browser sometimes asks twice) before the link is dead.
pub const MAX_SERVES: u8 = 3;

/// Largest request head the host should read before it gives up (bytes).
pub const MAX_REQUEST: usize = 8192;

/// What to write back, and whether the file went out with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The complete HTTP response (head and body).
    pub bytes: Vec<u8>,
    /// The file was sent.
    pub served: bool,
}

/// One shared log: the file text, the secret in its path and the count of downloads.
#[derive(Debug, Clone)]
pub struct LogLink {
    token: String,
    body: String,
    serves: u8,
}

impl LogLink {
    /// `random` needs at least [`TOKEN_LEN`] bytes from the system's secure source; missing ones count as zero,
    /// so the host must pass enough.
    pub fn new(random: &[u8], body: String) -> Self {
        let token = (0..TOKEN_LEN)
            .map(|i| ALPHABET[usize::from(random.get(i).copied().unwrap_or(0) & 31)] as char)
            .collect();
        Self {
            token,
            body,
            serves: 0,
        }
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// The address the QR code carries: `http://192.168.1.20:49321/<token>/Swiftly-Protokoll.txt`.
    pub fn url(&self, host: &str, port: u16) -> String {
        let host = if host.contains(':') && !host.starts_with('[') {
            format!("[{host}]")
        } else {
            host.to_owned()
        };
        format!("http://{host}:{port}/{}/{SHARE_FILE_NAME}", self.token)
    }

    /// The link still hands out the file.
    pub fn alive(&self) -> bool {
        self.serves < MAX_SERVES
    }

    /// The answer to one request head (everything up to the empty line).
    pub fn answer(&mut self, request: &[u8]) -> Answer {
        let Ok(text) = std::str::from_utf8(request) else {
            return plain(400, "Bad Request");
        };
        let Some(line) = text.lines().next() else {
            return plain(400, "Bad Request");
        };
        let mut parts = line.split(' ');
        let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if !parts.next().is_some_and(|v| v.starts_with("HTTP/1.")) || parts.next().is_some() {
            return plain(400, "Bad Request");
        }
        if method != "GET" {
            return plain(405, "Method Not Allowed");
        }
        let path = path.split(['?', '#']).next().unwrap_or("");
        let expected = format!("/{}/{SHARE_FILE_NAME}", self.token);
        if !self.alive() || !same(path.as_bytes(), expected.as_bytes()) {
            return plain(404, "Not Found");
        }
        self.serves += 1;
        let head = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Disposition: attachment; filename=\"{SHARE_FILE_NAME}\"\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
            self.body.len()
        );
        let mut bytes = head.into_bytes();
        bytes.extend_from_slice(self.body.as_bytes());
        Answer {
            bytes,
            served: true,
        }
    }
}

fn plain(status: u16, reason: &str) -> Answer {
    let bytes = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: 0\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )
    .into_bytes();
    Answer {
        bytes,
        served: false,
    }
}

/// Compares without stopping at the first difference.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link() -> LogLink {
        LogLink::new(
            &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 255],
            "Swiftly 1\n\nzeile".to_owned(),
        )
    }
    fn get(path: &str) -> Vec<u8> {
        format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").into_bytes()
    }
    fn status(a: &Answer) -> String {
        String::from_utf8_lossy(&a.bytes)
            .lines()
            .next()
            .unwrap_or("")
            .to_owned()
    }

    #[test]
    fn token_comes_from_the_bytes_without_bias() {
        let l = link();
        assert_eq!(l.token(), "23456789ABC_");
        assert_eq!(l.token().len(), TOKEN_LEN);
        assert_eq!(
            LogLink::new(&[32; 12], String::new()).token(),
            "222222222222"
        );
    }

    #[test]
    fn url_names_host_port_token_and_file() {
        let l = link();
        assert_eq!(
            l.url("192.168.1.20", 49321),
            "http://192.168.1.20:49321/23456789ABC_/Swiftly-Protokoll.txt"
        );
        assert!(l.url("fe80::1", 1).starts_with("http://[fe80::1]:1/"));
        assert!(l.url("[fe80::1]", 1).starts_with("http://[fe80::1]:1/"));
    }

    #[test]
    fn right_path_sends_the_file() {
        let mut l = link();
        let a = l.answer(&get("/23456789ABC_/Swiftly-Protokoll.txt"));
        assert!(a.served);
        let text = String::from_utf8(a.bytes).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(text.contains("Content-Length: 16\r\n"));
        assert!(text.contains("filename=\"Swiftly-Protokoll.txt\""));
        assert!(text.ends_with("\r\n\r\nSwiftly 1\n\nzeile"));
    }

    #[test]
    fn query_is_ignored_but_other_paths_are_404() {
        let mut l = link();
        assert!(
            l.answer(&get("/23456789ABC_/Swiftly-Protokoll.txt?x=1"))
                .served
        );
        for p in [
            "/",
            "/23456789ABC_",
            "/wrong/Swiftly-Protokoll.txt",
            "/23456789ABC_/other.txt",
            "/23456789ABC_/Swiftly-Protokoll.txt/",
        ] {
            let a = l.answer(&get(p));
            assert_eq!(
                (status(&a).as_str(), a.served),
                ("HTTP/1.1 404 Not Found", false),
                "{p}"
            );
        }
    }

    #[test]
    fn dies_after_max_serves() {
        let mut l = link();
        for _ in 0..MAX_SERVES {
            assert!(l.alive());
            assert!(l.answer(&get("/23456789ABC_/Swiftly-Protokoll.txt")).served);
        }
        assert!(!l.alive());
        assert_eq!(
            status(&l.answer(&get("/23456789ABC_/Swiftly-Protokoll.txt"))),
            "HTTP/1.1 404 Not Found"
        );
    }

    #[test]
    fn only_get_and_well_formed_requests() {
        let mut l = link();
        assert_eq!(
            status(&l.answer(b"POST /x HTTP/1.1\r\n\r\n")),
            "HTTP/1.1 405 Method Not Allowed"
        );
        assert_eq!(
            status(&l.answer(b"GET /x\r\n\r\n")),
            "HTTP/1.1 400 Bad Request"
        );
        assert_eq!(status(&l.answer(b"")), "HTTP/1.1 400 Bad Request");
        assert_eq!(status(&l.answer(&[0xff, 0xfe])), "HTTP/1.1 400 Bad Request");
        assert_eq!(l.serves, 0);
    }

    const GOOD: &str = "/23456789ABC_/Swiftly-Protokoll.txt";

    #[test]
    fn a_wrong_token_is_a_bare_404_and_leaks_no_body() {
        let mut l = link();
        for p in [
            "/23456789ABC-/Swiftly-Protokoll.txt",
            "/23456789ABCX/Swiftly-Protokoll.txt",
            "/3456789ABC_/Swiftly-Protokoll.txt",
            "/23456789ABC_X/Swiftly-Protokoll.txt",
            "/23456789abc_/Swiftly-Protokoll.txt",
            "//Swiftly-Protokoll.txt",
            "/23456789ABC%5F/Swiftly-Protokoll.txt",
            "/../23456789ABC_/Swiftly-Protokoll.txt",
        ] {
            let a = l.answer(&get(p));
            assert_eq!(
                (status(&a).as_str(), a.served),
                ("HTTP/1.1 404 Not Found", false),
                "{p}"
            );
            assert!(!String::from_utf8_lossy(&a.bytes).contains("zeile"), "{p}");
        }
        assert_eq!(l.serves, 0);
        assert!(l.alive());
    }

    #[test]
    fn garbage_and_oversized_heads_never_serve() {
        let mut l = link();
        let mut inputs: Vec<Vec<u8>> = vec![
            vec![b'A'; MAX_REQUEST * 20],
            vec![0u8; 4096],
            b"\r\n\r\n".to_vec(),
            b"GET".to_vec(),
            b"GET  HTTP/1.1\r\n\r\n".to_vec(),
            b"GET / HTTP/1.1 extra\r\n\r\n".to_vec(),
            b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03".to_vec(),
        ];
        let mut long_path = b"GET /".to_vec();
        long_path.extend(vec![b'a'; MAX_REQUEST * 4]);
        long_path.extend_from_slice(b" HTTP/1.1\r\n\r\n");
        inputs.push(long_path);
        for bytes in inputs {
            let a = l.answer(&bytes);
            assert!(!a.served);
            let st = status(&a);
            assert!(
                st == "HTTP/1.1 400 Bad Request"
                    || st == "HTTP/1.1 404 Not Found"
                    || st == "HTTP/1.1 405 Method Not Allowed",
                "{st}"
            );
            assert!(a.bytes.len() < 200, "error answers stay small");
        }
        assert_eq!(l.serves, 0);
    }

    #[test]
    fn only_one_body_is_served_and_it_is_the_one_given() {
        let mut l = link();
        let a = l.answer(&get(GOOD));
        let text = String::from_utf8(a.bytes).unwrap();
        assert_eq!(text.matches("Swiftly 1").count(), 1);
        assert_eq!(text.split("\r\n\r\n").count(), 2);
        // Once dead, nothing of the body goes out any more, not even on the right path.
        for _ in 0..MAX_SERVES {
            l.answer(&get(GOOD));
        }
        let dead = l.answer(&get(GOOD));
        assert!(!dead.served && !String::from_utf8_lossy(&dead.bytes).contains("Swiftly 1"));
        assert_eq!(l.serves, MAX_SERVES);
    }

    #[test]
    fn token_uses_only_the_alphabet_for_every_byte_value() {
        for b in 0..=255u8 {
            let l = LogLink::new(&[b; TOKEN_LEN], String::new());
            assert_eq!(l.token().len(), TOKEN_LEN);
            assert!(l.token().bytes().all(|c| ALPHABET.contains(&c)), "{b}");
        }
        // Every one of the 32 characters is reachable (no bias towards a subset).
        let seen: std::collections::HashSet<u8> = (0..32u8)
            .map(|b| {
                LogLink::new(&[b; TOKEN_LEN], String::new())
                    .token()
                    .as_bytes()[0]
            })
            .collect();
        assert_eq!(seen.len(), 32);
        // Different random bytes give different tokens; short input is padded, never panics.
        let a = LogLink::new(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12], String::new());
        let b = LogLink::new(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13], String::new());
        assert_ne!(a.token(), b.token());
        assert_eq!(LogLink::new(&[], String::new()).token().len(), TOKEN_LEN);
    }
}
