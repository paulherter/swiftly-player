//! The connecting code: 8 characters of Crockford Base32, shown as `ABCD-EFGH`. Typing is forgiving (case, spaces,
//! dashes, `O` for `0`, `I` and `L` for `1`).

/// Crockford Base32 without `I`, `L`, `O`, `U`.
pub const ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// Characters in a code.
pub const LENGTH: usize = 8;
/// What a QR code starts with. The code stands behind `#`, so it never reaches a web server's log.
pub const QR_PREFIX: &str = "https://swiftlyplayer.com/t#";
/// The same for a code that Swiftly Music shows: the camera then opens Music.
pub const QR_PREFIX_MUSIC: &str = "https://swiftlyplayer.com/t/music#";
/// The same code behind the app's own scheme: what the page at [`QR_PREFIX`] opens the app with.
pub const APP_PREFIX: &str = "swiftly://t#";

/// A typed code as 8 upper-case characters of [`ALPHABET`]; `None` when it cannot be one.
pub fn normalize(input: &str) -> Option<String> {
    let mut out = String::with_capacity(LENGTH);
    for c in input.chars() {
        let c = match c.to_ascii_uppercase() {
            ' ' | '\t' | '\n' | '\r' | '-' => continue,
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        if !ALPHABET.contains(c) || out.len() == LENGTH {
            return None;
        }
        out.push(c);
    }
    (out.len() == LENGTH).then_some(out)
}

/// `ABCD-EFGH` for a normalised code.
pub fn display(code: &str) -> String {
    match (code.get(..4), code.get(4..)) {
        (Some(a), Some(b)) if code.len() == LENGTH => format!("{a}-{b}"),
        _ => code.to_owned(),
    }
}

/// The text a QR code carries.
pub fn qr_text(code: &str) -> String {
    format!("{QR_PREFIX}{code}")
}

/// The text of the QR code that `app` shows: the camera then opens the same app on the phone.
#[cfg(feature = "receive")]
pub fn qr_text_of(app: crate::wire::AskingApp, code: &str) -> String {
    match app {
        crate::wire::AskingApp::Music => format!("{QR_PREFIX_MUSIC}{code}"),
        crate::wire::AskingApp::Player | crate::wire::AskingApp::Engine => qr_text(code),
    }
}

/// The code from an opened link, a scanned text or a typed text. Any other address gives `None`.
pub fn from_text(text: &str) -> Option<String> {
    let t = text.trim();
    let code = [QR_PREFIX, QR_PREFIX_MUSIC, APP_PREFIX]
        .iter()
        .find_map(|p| t.strip_prefix(p));
    normalize(code.unwrap_or(t))
}
