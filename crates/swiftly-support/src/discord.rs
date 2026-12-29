//! Discord Rich Presence without I/O: the activity JSON, the IPC frames, the socket path
//! candidates and the "what to show, when to send" decision (`DiscordBridge.swift`,
//! `Linux/.../DiscordState.swift`).
//!
//! The host owns the socket or named pipe and does the reading and writing; this module only says
//! what to write and where to try. JSON keys are written in alphabetical order (the Swift
//! `JSONSerialization` leaves the order open); the content is the same, only `/` is not escaped.

use serde_json::{Value, json};

/// The Discord application the status runs under (`DiscordState.bridge`).
pub const CLIENT_ID: &str = "1547651294335078534";

/// Handshake opcode.
pub const OP_HANDSHAKE: u32 = 0;
/// Frame opcode (`SET_ACTIVITY`).
pub const OP_FRAME: u32 = 1;
/// Close opcode.
pub const OP_CLOSE: u32 = 2;

/// The large image, as an address Discord fetches itself (`DiscordDisplay.symbolText`).
pub const SYMBOL_URL: &str = "https://raw.githubusercontent.com/paulherter/swiftly-player/main/Distribution/desktop/icons/swiftly-player-256.png";

/// Where a click on the title, the picture or the button leads.
pub const WEBSITE_URL: &str = "https://swiftlyplayer.com";

/// What Discord takes in one line of the profile (`details`, `state`): a shorter or longer one and it refuses the whole display.
const LINE: std::ops::RangeInclusive<usize> = 2..=128;

/// How far the bar's start or end may wander between two ticks before it is sent again, in seconds.
pub const DRIFT: f64 = 2.0;

/// What is in the profile (`DiscordDisplay`). Times are Unix seconds.
#[derive(Debug, Clone)]
pub struct DiscordDisplay {
    /// The bold line: the movie, or a series' name.
    pub title: String,
    /// The line below, e.g. `S2:E1 · Episode name`.
    pub subline: Option<String>,
    /// Start of the current playback; Discord draws the bar from `from` and `until`.
    pub from: Option<f64>,
    /// End of the current playback.
    pub until: Option<f64>,
    /// The cover, only as a [`public_cover`]; anything else is shown as the app's icon.
    pub cover: Option<String>,
}

/// The one gate for a cover: the address of a picture TMDB or the Cover Art Archive shows to everybody, in a size for the profile, or
/// `None`. Everyone who sees the profile can read the address, so one of the user's own server (with its key) never gets through, and
/// the address is put together anew from the picture's name instead of being passed on.
pub fn public_cover(address: &str) -> Option<String> {
    let name = |s: &str| {
        !s.is_empty()
            && s.len() <= 80
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    let parts: Vec<&str> = address.strip_prefix("https://")?.split('/').collect();
    match parts.as_slice() {
        ["image.tmdb.org", "t", "p", size, file] if name(size) => {
            let (stem, kind) = file.rsplit_once('.')?;
            (name(stem) && matches!(kind, "jpg" | "png"))
                .then(|| format!("https://image.tmdb.org/t/p/w500/{stem}.{kind}"))
        }
        [
            "coverartarchive.org",
            what @ ("release" | "release-group"),
            id,
            front,
        ] if name(id) && (*front == "front" || front.starts_with("front-")) => {
            Some(format!("https://coverartarchive.org/{what}/{id}/front-500"))
        }
        _ => None,
    }
}

/// A line as Discord takes it (JavaScript counts UTF-16 units): too long ends in "…", a single character ("M", "9") gets an
/// invisible second one.
fn line(text: &str) -> String {
    let units = |s: &str| s.encode_utf16().count();
    if units(text) < *LINE.start() {
        return format!("{text}\u{200b}");
    }
    if units(text) <= *LINE.end() {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        used += c.len_utf16();
        if used >= *LINE.end() {
            break;
        }
        out.push(c);
    }
    format!("{}\u{2026}", out.trim_end())
}

impl PartialEq for DiscordDisplay {
    /// To the second, not to the instant (`DiscordDisplay ==`): the timestamps drift by fractions
    /// between two ticks, and a plain comparison would resend every tick.
    fn eq(&self, other: &Self) -> bool {
        let second = |d: Option<f64>| d.map(|v| v as i64);
        self.title == other.title
            && self.subline == other.subline
            && second(self.from) == second(other.from)
            && second(self.until) == second(other.until)
            && self.cover == other.cover
    }
}

impl DiscordDisplay {
    /// A display with a title only.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            subline: None,
            from: None,
            until: None,
            cover: None,
        }
    }

    /// Whether `other` shows the same thing for the profile: same lines, and start and end within [`DRIFT`] seconds.
    /// A player reports its position in steps, so `now - position` wobbles by a few tenths between two ticks; Discord
    /// takes an update only every few seconds, so a wobble must not count as a change. A seek moves the bar by more.
    pub fn same_as(&self, other: &Self) -> bool {
        let near = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => (a - b).abs() < DRIFT,
            (None, None) => true,
            _ => false,
        };
        self.title == other.title
            && self.subline == other.subline
            && near(self.from, other.from)
            && near(self.until, other.until)
            && self.cover == other.cover
    }

    /// The activity object (`asWordsBook`): type 3 ("watching"), `details`, `state` unless the
    /// subline is missing or empty, the cover or the logo as `large_image`, `timestamps` in milliseconds when
    /// both ends are known. Title, picture and button lead to the website.
    pub fn activity_json(&self) -> Value {
        let cover = self.cover.as_deref().and_then(public_cover);
        let mut activity = json!({
            "type": 3,
            "details": line(&self.title),
            "details_url": WEBSITE_URL,
            "assets": {
                "large_image": cover.as_deref().unwrap_or(SYMBOL_URL),
                "large_text": "Swiftly Player",
                "large_url": WEBSITE_URL,
            },
            "buttons": [{"label": "Swiftly Player", "url": WEBSITE_URL}],
        });
        if let Some(subline) = self.subline.as_deref().filter(|s| !s.is_empty()) {
            activity["state"] = json!(line(subline));
        }
        if let (Some(from), Some(until)) = (self.from, self.until) {
            activity["timestamps"] =
                json!({"start": (from * 1000.0) as i64, "end": (until * 1000.0) as i64});
        }
        activity
    }

    /// For the log (`shortVersion`): what goes out, in one line.
    pub fn short_version(&self) -> String {
        let span = match (self.from, self.until) {
            (Some(from), Some(until)) => format!("Balken {} s", (until - from) as i64),
            _ => "ohne Balken".to_owned(),
        };
        format!(
            "{} \u{b7} {} \u{b7} {span}",
            self.title,
            self.subline.as_deref().unwrap_or("\u{2014}")
        )
    }
}

/// One IPC frame: opcode and body length as four bytes each, little-endian, then the body.
pub fn frame(opcode: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + body.len());
    out.extend_from_slice(&opcode.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn json_frame(opcode: u32, value: &Value) -> Vec<u8> {
    frame(opcode, value.to_string().as_bytes())
}

/// The handshake: opcode 0, `{"client_id": …, "v": 1}`.
pub fn handshake_frame(client_id: &str) -> Vec<u8> {
    json_frame(OP_HANDSHAKE, &json!({"v": 1, "client_id": client_id}))
}

/// `SET_ACTIVITY`: opcode 1, `{"args": {"activity": …, "pid": …}, "cmd": "SET_ACTIVITY", "nonce": …}`.
/// `None` clears the display (no `activity` key).
pub fn set_activity_frame(pid: i64, display: Option<&DiscordDisplay>, nonce: &str) -> Vec<u8> {
    let mut args = json!({"pid": pid});
    if let Some(display) = display {
        args["activity"] = display.activity_json();
    }
    json_frame(
        OP_FRAME,
        &json!({"cmd": "SET_ACTIVITY", "args": args, "nonce": nonce}),
    )
}

/// The close frame: opcode 2, `{}`.
pub fn close_frame() -> Vec<u8> {
    frame(OP_CLOSE, b"{}")
}

/// The environment the socket search reads. The host fills what it has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DiscordEnv {
    /// `XDG_RUNTIME_DIR`.
    pub xdg_runtime_dir: Option<String>,
    /// `TMPDIR`.
    pub tmpdir: Option<String>,
    /// `TMP`.
    pub tmp: Option<String>,
    /// `TEMP`.
    pub temp: Option<String>,
    /// `NSTemporaryDirectory()`, used on the Mac when `TMPDIR` is not set.
    pub temporary_directory: Option<String>,
}

/// Where the search runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscordPlatform {
    /// macOS: the session's temporary folder only.
    Mac,
    /// Linux and other Unix: runtime dir, temp dirs, `/tmp`, Flatpak and Snap folders.
    Unix,
    /// Windows: named pipes.
    Windows,
}

/// Sockets Discord numbers, `discord-ipc-0` to `-9`.
pub const SLOTS: usize = 10;

/// The ten named pipes (`\\.\pipe\discord-ipc-0` to `-9`).
pub fn pipe_names() -> Vec<String> {
    (0..SLOTS)
        .map(|n| format!(r"\\.\pipe\discord-ipc-{n}"))
        .collect()
}

/// The places to try, in order (`set()`): ten numbered sockets under every root. A root with a
/// trailing `/` loses that one slash.
pub fn candidate_paths(env: &DiscordEnv, platform: DiscordPlatform) -> Vec<String> {
    let roots: Vec<String> = match platform {
        DiscordPlatform::Windows => return pipe_names(),
        DiscordPlatform::Mac => env
            .tmpdir
            .clone()
            .or_else(|| env.temporary_directory.clone())
            .into_iter()
            .collect(),
        DiscordPlatform::Unix => {
            let mut roots = Vec::new();
            if let Some(x) = &env.xdg_runtime_dir {
                roots.push(x.clone());
            }
            roots.extend(
                [
                    env.tmpdir.clone(),
                    env.tmp.clone(),
                    env.temp.clone(),
                    Some("/tmp".to_owned()),
                ]
                .into_iter()
                .flatten(),
            );
            if let Some(x) = &env.xdg_runtime_dir {
                roots.push(format!("{x}/app/com.discordapp.Discord")); // Flatpak
                roots.push(format!("{x}/snap.discord")); // Snap
            }
            roots
        }
    };
    let mut routes = Vec::with_capacity(roots.len() * SLOTS);
    for root in roots {
        let clean = root.strip_suffix('/').unwrap_or(&root);
        routes.extend((0..SLOTS).map(|n| format!("{clean}/discord-ipc-{n}")));
    }
    routes
}

/// Whether a Unix socket path fits `sockaddr_un` (fewer than 104 bytes; longer would be silently
/// truncated and connect to something else).
pub fn path_fits(path: &str) -> bool {
    path.len() < 104
}

/// `Int(duration)`-style truncation for the log lines.
fn whole(v: f64) -> i64 {
    v as i64
}

/// The two lines of the presence for a title (`PlaybackHub.report`): an episode shows the series as the bold
/// line and `code · name` below, anything else shows its own name alone.
pub fn lines_for(
    series: Option<&str>,
    name: &str,
    episode_code: Option<&str>,
) -> (String, Option<String>) {
    match series.filter(|s| !s.is_empty()) {
        Some(series) => {
            let under = [episode_code.filter(|c| !c.is_empty()), Some(name)]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" \u{b7} ");
            (series.to_owned(), Some(under))
        }
        None => (name.to_owned(), None),
    }
}

/// What the host does after a report.
#[derive(Debug, Clone, PartialEq)]
pub enum PresenceAction {
    /// Nothing changed or nothing to show.
    Nothing,
    /// Send this display (connect first if needed).
    Show(DiscordDisplay),
    /// Clear the display.
    Clear,
}

/// The outcome of one tick: an optional log line plus the action.
#[derive(Debug, Clone, PartialEq)]
pub struct PresenceStep {
    /// `[Discord] Stand: …`, only when the state text changed.
    pub log: Option<String>,
    /// What to send.
    pub action: PresenceAction,
}

/// The "send only when something changes" state (`DiscordState`): the last logged state text,
/// the last display sent and whether anything was shown at all.
#[derive(Debug, Clone, Default)]
pub struct DiscordPresence {
    last_state: String,
    recent: Option<DiscordDisplay>,
    ran: bool,
    pause_word: Option<String>,
}

impl DiscordPresence {
    /// A fresh state.
    pub fn new() -> Self {
        Self::default()
    }

    /// With `word` ("Pause") a paused title says so in front of its position.
    pub fn saying_pause(mut self, word: &str) -> Self {
        self.pause_word = Some(word.to_owned());
        self
    }

    /// One tick of the player (`DiscordState.report`). `time_text` is `PlayTime.text`; `now` is
    /// Unix seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn report(
        &mut self,
        title: &str,
        subline: Option<&str>,
        spot: f64,
        duration: f64,
        running: bool,
        allowed: bool,
        now: f64,
        time_text: &dyn Fn(f64) -> String,
    ) -> PresenceStep {
        self.report_with(
            title, subline, spot, duration, running, allowed, now, time_text, None,
        )
    }

    /// [`report`](Self::report) with the title's cover, once it is known (see [`public_cover`]).
    #[allow(clippy::too_many_arguments)]
    pub fn report_with(
        &mut self,
        title: &str,
        subline: Option<&str>,
        spot: f64,
        duration: f64,
        running: bool,
        allowed: bool,
        now: f64,
        time_text: &dyn Fn(f64) -> String,
        cover: Option<&str>,
    ) -> PresenceStep {
        // Log only when the state changes, not every second.
        let state = format!(
            "erlaubt={allowed} dauer={} laeuft={running} titel={title}",
            whole(duration)
        );
        let log = (state != self.last_state).then(|| {
            let line = format!("[Discord] Stand: {state} stelle={}", whole(spot));
            self.last_state = state;
            line
        });
        if !allowed {
            return PresenceStep {
                log,
                action: self.tidy_away(),
            };
        }
        // Without a known runtime Discord would show its own counter: send nothing yet.
        if duration <= 0.0 {
            return PresenceStep {
                log,
                action: PresenceAction::Nothing,
            };
        }
        // Paused: no bar, but the position in the text, so nothing claims anything false.
        let addition = (!running).then(|| format!("{} / {}", time_text(spot), time_text(duration)));
        let word = self.pause_word.clone().filter(|_| !running);
        let row = [subline.map(str::to_owned), word, addition]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" \u{b7} ");
        let display = DiscordDisplay {
            title: title.to_owned(),
            subline: (!row.is_empty()).then_some(row),
            from: running.then_some(now - spot),
            until: running.then_some(now + (duration - spot)),
            cover: cover.map(str::to_owned),
        };
        if self.recent.as_ref().is_some_and(|r| r.same_as(&display)) {
            return PresenceStep {
                log,
                action: PresenceAction::Nothing,
            };
        }
        self.recent = Some(display.clone());
        self.ran = true;
        PresenceStep {
            log,
            action: PresenceAction::Show(display),
        }
    }

    /// Whether a display is up in the profile (the host keeps ticking while it is, so a pause or a stop is noticed even
    /// when the window has nothing to redraw).
    pub fn is_showing(&self) -> bool {
        self.ran
    }

    /// Clears the display if one was shown (`DiscordState.tidyAway`).
    pub fn tidy_away(&mut self) -> PresenceAction {
        if !self.ran {
            return PresenceAction::Nothing;
        }
        self.ran = false;
        self.recent = None;
        PresenceAction::Clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(v: f64) -> String {
        format!("t{}", v as i64)
    }

    #[test]
    fn activity_with_everything() {
        let d = DiscordDisplay {
            title: "Film".into(),
            subline: Some("S2:E1 \u{b7} Pilot".into()),
            from: Some(1000.5),
            until: Some(4600.25),
            cover: None,
        };
        assert_eq!(
            d.activity_json().to_string(),
            format!(
                "{{\"assets\":{{\"large_image\":\"{SYMBOL_URL}\",\"large_text\":\"Swiftly Player\",\"large_url\":\"{WEBSITE_URL}\"}},\"buttons\":[{{\"label\":\"Swiftly Player\",\"url\":\"{WEBSITE_URL}\"}}],\"details\":\"Film\",\"details_url\":\"{WEBSITE_URL}\",\"state\":\"S2:E1 \u{b7} Pilot\",\"timestamps\":{{\"end\":4600250,\"start\":1000500}},\"type\":3}}"
            )
        );
        assert_eq!(
            d.short_version(),
            "Film \u{b7} S2:E1 \u{b7} Pilot \u{b7} Balken 3599 s"
        );
    }

    /// The old address of the icon (under `Linux/Ressourcen/`) answers 404 since that folder left the public tree.
    #[test]
    fn the_icon_is_a_file_of_the_public_tree() {
        let path = SYMBOL_URL
            .strip_prefix("https://raw.githubusercontent.com/paulherter/swiftly-player/main/")
            .expect("the icon comes from the public main branch");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let file = std::fs::read(root.join(path)).expect("the icon exists at this place");
        assert!(file.starts_with(b"\x89PNG"));
        if let Ok(list) = std::fs::read_to_string(root.join("scripts/public-paths.txt")) {
            assert!(
                list.lines()
                    .map(str::trim)
                    .any(|l| !l.is_empty() && !l.starts_with('#') && path.starts_with(l)),
                "{path} is published"
            );
        }
    }

    #[test]
    fn only_pictures_everybody_can_see_get_through() {
        let tmdb = "https://image.tmdb.org/t/p/w500/aB3-_x.jpg";
        assert_eq!(
            public_cover("https://image.tmdb.org/t/p/original/aB3-_x.jpg").as_deref(),
            Some(tmdb)
        );
        assert_eq!(public_cover(tmdb).as_deref(), Some(tmdb));
        assert_eq!(
            public_cover("https://coverartarchive.org/release/76df3287-6cda-33eb/front").as_deref(),
            Some("https://coverartarchive.org/release/76df3287-6cda-33eb/front-500")
        );
        for private in [
            "https://jelly.example.de/Items/1/Images/Primary?api_key=secret",
            "http://192.168.1.5:8096/Items/1/Images/Primary",
            "http://image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org/t/p/original/a.jpg?api_key=secret",
            "https://image.tmdb.org/t/p/original/a.jpg#secret",
            "https://image.tmdb.org@jelly.example.de/t/p/original/a.jpg",
            "https://user:secret@image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org.example.de/t/p/original/a.jpg",
            "https://image.tmdb.org:8096/t/p/original/a.jpg",
            "https://jelly.example.de/https://image.tmdb.org/t/p/original/a.jpg",
            "https://image.tmdb.org/t/p/original/../a.jpg",
            "https://coverartarchive.org/release/1/front?token=secret",
            "file:///tmp/a.jpg",
            "",
        ] {
            assert_eq!(public_cover(private), None, "{private}");
            let mut d = DiscordDisplay::new("Film");
            d.cover = Some(private.into());
            let sent = d.activity_json();
            assert_eq!(sent["assets"]["large_image"], SYMBOL_URL, "{private}");
            assert!(!sent.to_string().contains("secret"));
            assert!(!sent.to_string().contains("jelly"));
        }
        let mut d = DiscordDisplay::new("Film");
        d.cover = Some(tmdb.into());
        assert_eq!(d.activity_json()["assets"]["large_image"], tmdb);
    }

    #[test]
    fn a_line_has_two_to_128_characters() {
        let title = |t: &str| {
            let v = DiscordDisplay::new(t).activity_json();
            v["details"].as_str().unwrap_or_default().to_owned()
        };
        assert_eq!(title("M"), "M\u{200b}");
        assert_eq!(title("Up"), "Up");
        assert_eq!(title(&"a".repeat(128)), "a".repeat(128));
        assert_eq!(
            title(&"a".repeat(129)),
            format!("{}\u{2026}", "a".repeat(127))
        );
        // An emoji counts twice and is never cut in half.
        let long = title(&"\u{1f600}".repeat(80));
        assert_eq!(long, format!("{}\u{2026}", "\u{1f600}".repeat(63)));
        assert!(long.encode_utf16().count() <= 128);
        let mut d = DiscordDisplay::new("Film");
        d.subline = Some("b".repeat(300));
        let state = d.activity_json()["state"].as_str().map(str::len);
        assert_eq!(state, Some(127 + "\u{2026}".len()));
    }

    #[test]
    fn a_paused_title_says_so_and_a_cover_that_comes_later_is_sent() {
        let mut p = DiscordPresence::new().saying_pause("Pause");
        let mut tick = |running: bool, cover: Option<&str>| {
            p.report_with("T", None, 5.0, 100.0, running, true, 1000.0, &text, cover)
                .action
        };
        let cover = "https://image.tmdb.org/t/p/w500/a.jpg";
        let PresenceAction::Show(d) = tick(true, None) else {
            panic!("expected show")
        };
        assert_eq!((d.subline, d.cover), (None, None));
        let PresenceAction::Show(d) = tick(true, Some(cover)) else {
            panic!("the cover arrived: expected show")
        };
        assert_eq!(d.cover.as_deref(), Some(cover));
        assert_eq!(tick(true, Some(cover)), PresenceAction::Nothing);
        let PresenceAction::Show(d) = tick(false, Some(cover)) else {
            panic!("expected show")
        };
        assert_eq!(d.subline.as_deref(), Some("Pause \u{b7} t5 / t100"));
    }

    #[test]
    fn activity_without_optionals() {
        let mut d = DiscordDisplay::new("Film");
        d.subline = Some(String::new());
        d.from = Some(5.0);
        let v = d.activity_json();
        assert!(v.get("state").is_none() && v.get("timestamps").is_none());
        assert_eq!(v["type"], 3);
        // An empty (not missing) subline stays empty in the log line, as in Swift.
        assert_eq!(d.short_version(), "Film \u{b7}  \u{b7} ohne Balken");
        d.subline = None;
        assert_eq!(d.short_version(), "Film \u{b7} \u{2014} \u{b7} ohne Balken");
    }

    #[test]
    fn lines_name_the_series_first_and_the_episode_below() {
        assert_eq!(lines_for(None, "Film", None), ("Film".into(), None));
        assert_eq!(
            lines_for(Some("Show"), "Pilot", Some("S2:E1")),
            ("Show".into(), Some("S2:E1 \u{b7} Pilot".into()))
        );
        assert_eq!(
            lines_for(Some("Show"), "Pilot", None),
            ("Show".into(), Some("Pilot".into()))
        );
        assert_eq!(lines_for(Some(""), "Film", None), ("Film".into(), None));
    }

    #[test]
    fn equality_is_to_the_second() {
        let a = DiscordDisplay {
            title: "A".into(),
            subline: None,
            from: Some(100.1),
            until: Some(200.2),
            cover: None,
        };
        let b = DiscordDisplay {
            from: Some(100.9),
            until: Some(200.9),
            ..a.clone()
        };
        let c = DiscordDisplay {
            from: Some(101.0),
            ..a.clone()
        };
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, DiscordDisplay::new("A"));
    }

    #[test]
    fn frames_are_exact_bytes() {
        assert_eq!(frame(1, b"ab"), vec![1, 0, 0, 0, 2, 0, 0, 0, b'a', b'b']);
        let hs = handshake_frame("123");
        let body = br#"{"client_id":"123","v":1}"#;
        assert_eq!(&hs[..4], &[0, 0, 0, 0]);
        assert_eq!(&hs[4..8], &(body.len() as u32).to_le_bytes());
        assert_eq!(&hs[8..], body);
        assert_eq!(close_frame(), vec![2, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']);
        let clear = set_activity_frame(42, None, "n-1");
        assert_eq!(&clear[..4], &[1, 0, 0, 0]);
        assert_eq!(
            &clear[8..],
            br#"{"args":{"pid":42},"cmd":"SET_ACTIVITY","nonce":"n-1"}"#
        );
        let shown = set_activity_frame(42, Some(&DiscordDisplay::new("Film")), "n");
        let value: Value = serde_json::from_slice(&shown[8..]).unwrap_or(Value::Null);
        assert_eq!(value["args"]["activity"]["details"], "Film");
        assert_eq!(value["args"]["pid"], 42);
        assert_eq!(
            u32::from_le_bytes([shown[4], shown[5], shown[6], shown[7]]) as usize,
            shown.len() - 8
        );
    }

    #[test]
    fn candidates_unix_in_swift_order() {
        let env = DiscordEnv {
            xdg_runtime_dir: Some("/run/user/1000".into()),
            tmpdir: Some("/var/tmp/".into()),
            tmp: None,
            temp: Some("/t".into()),
            temporary_directory: None,
        };
        let paths = candidate_paths(&env, DiscordPlatform::Unix);
        assert_eq!(paths.len(), 60);
        let root_of = |i: usize| paths[i * 10].trim_end_matches("/discord-ipc-0").to_owned();
        assert_eq!(
            (0..6).map(root_of).collect::<Vec<_>>(),
            [
                "/run/user/1000",
                "/var/tmp",
                "/t",
                "/tmp",
                "/run/user/1000/app/com.discordapp.Discord",
                "/run/user/1000/snap.discord"
            ]
        );
        assert_eq!(paths[9], "/run/user/1000/discord-ipc-9");
        assert_eq!(paths[59], "/run/user/1000/snap.discord/discord-ipc-9");
        let bare = candidate_paths(&DiscordEnv::default(), DiscordPlatform::Unix);
        assert_eq!((bare.len(), bare[0].as_str()), (10, "/tmp/discord-ipc-0"));
    }

    #[test]
    fn candidates_mac_and_windows() {
        let mac = DiscordEnv {
            tmpdir: None,
            temporary_directory: Some("/var/folders/x/T/".into()),
            ..DiscordEnv::default()
        };
        let paths = candidate_paths(&mac, DiscordPlatform::Mac);
        assert_eq!(
            (paths.len(), paths[0].as_str()),
            (10, "/var/folders/x/T/discord-ipc-0")
        );
        let pipes = candidate_paths(&mac, DiscordPlatform::Windows);
        assert_eq!(
            (pipes.len(), pipes[0].as_str(), pipes[9].as_str()),
            (10, r"\\.\pipe\discord-ipc-0", r"\\.\pipe\discord-ipc-9")
        );
        assert!(path_fits(&"a".repeat(103)) && !path_fits(&"a".repeat(104)));
    }

    #[test]
    fn presence_sends_on_change_only() {
        let mut p = DiscordPresence::new();
        // Duration unknown: log, send nothing.
        let s = p.report("T", Some("sub"), 5.0, 0.0, true, true, 1000.0, &text);
        assert_eq!(
            s.log.as_deref(),
            Some("[Discord] Stand: erlaubt=true dauer=0 laeuft=true titel=T stelle=5")
        );
        assert_eq!(s.action, PresenceAction::Nothing);
        // Known: show with bar.
        let s = p.report("T", Some("sub"), 5.0, 100.0, true, true, 1000.0, &text);
        let PresenceAction::Show(d) = s.action else {
            panic!("expected show")
        };
        assert_eq!(
            (d.from, d.until, d.subline.as_deref()),
            (Some(995.0), Some(1095.0), Some("sub"))
        );
        // Same second, fractions drift: no resend, and no second log line for the same state.
        let s = p.report("T", Some("sub"), 5.0, 100.0, true, true, 1000.4, &text);
        assert_eq!((s.log, s.action), (None, PresenceAction::Nothing));
        // Paused: no bar, position in the text.
        let s = p.report("T", Some("sub"), 5.0, 100.0, false, true, 1001.0, &text);
        let PresenceAction::Show(d) = s.action else {
            panic!("expected show")
        };
        assert_eq!(
            (d.from, d.until, d.subline.as_deref()),
            (None, None, Some("sub \u{b7} t5 / t100"))
        );
        let s = p.report("T", None, 5.0, 100.0, false, true, 1001.0, &text);
        let PresenceAction::Show(d) = s.action else {
            panic!("expected show")
        };
        assert_eq!(d.subline.as_deref(), Some("t5 / t100"));
        // Not allowed: clear once.
        assert_eq!(
            p.report("T", None, 5.0, 100.0, false, false, 1002.0, &text)
                .action,
            PresenceAction::Clear
        );
        assert_eq!(
            p.report("T", None, 5.0, 100.0, false, false, 1003.0, &text)
                .action,
            PresenceAction::Nothing
        );
    }

    #[test]
    fn a_wobbling_position_is_not_sent_again_but_a_seek_is() {
        let mut p = DiscordPresence::new();
        let shown = |p: &mut DiscordPresence, spot: f64, now: f64| {
            p.report("T", None, spot, 600.0, true, true, now, &text)
                .action
        };
        assert!(matches!(
            shown(&mut p, 10.0, 1000.0),
            PresenceAction::Show(_)
        ));
        // The same second of film, reported with small timing noise either side of a whole second.
        for (spot, now) in [
            (10.45, 1000.0),
            (10.9, 1000.8),
            (11.1, 1001.45),
            (12.0, 1001.6),
        ] {
            assert_eq!(
                shown(&mut p, spot, now),
                PresenceAction::Nothing,
                "{spot} {now}"
            );
        }
        // A jump of half a minute moves the bar: send.
        assert!(matches!(
            shown(&mut p, 40.0, 1002.0),
            PresenceAction::Show(_)
        ));
    }
}
