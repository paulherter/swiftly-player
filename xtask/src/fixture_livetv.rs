//! Live TV mode of the fixture server (`cargo xtask fixture-server --livetv`): a fake Jellyfin and a fake Plex tuner, so core and
//! app tests can zap channels without a real server. Purely additive: without the flag nothing here answers.
//!
//! Jellyfin: six channels 101-106 (`/LiveTv/Info|GuideInfo|Channels|Programs`, favourites, `PlaybackInfo` with a live open,
//! the HLS stream, `Sessions/Playing*`, `LiveStreams/Close`). Plex: channels 101-103 (`/livetv/dvrs`, `/livetv/epg/*`, the
//! provider's `grid`, `hubs/onnow/all`, `metadata`, `tune`, `transcode/universal/stop`). Shapes follow the captures in
//! `plans/fable/livetv/captures`; the Plex channel list route (`/livetv/epg/channels`) has no capture and is a best guess.
//!
//! The guide is generated relative to the server start (slots of 30 minutes, six hours back, seven days ahead):
//! 101 contiguous, 102 with gaps, 103 with overlaps (a programme starts 10 minutes before the previous one ends), 104 without
//! any guide data, 105 with 4-minute programmes, 106 with a programme spanning every UTC midnight.
//!
//! Scenarios (`SWIFTLY_FIXTURE_LIVETV=busy|busy-lag|dead|slow`, comma list):
//! - `busy`: one tuner. Opening a channel while another one is open answers 500 `Error processing request.` (Plex: a conflict).
//! - `busy-lag`: like `busy`, but a close frees the tuner only 2.8 s later; an open of another channel inside that time gets the
//!   500 once, the next one succeeds.
//! - `dead`: channel 104 (Plex 103) opens at once every time (cached stream), and its playlist ends (`ENDLIST`) 20 s after
//!   every open.
//! - `slow`: the open (PlaybackInfo / tune) answers after 25 s.
//!
//! `GET /fixture/livetv` shows the mode, the open/close counters and the per-stream consumer count; `GET /fixture/livetv/reset`
//! clears all state. Test knobs: `SWIFTLY_FIXTURE_LIVETV_DEAD_SECS`, `_SLOW_SECS`, `_LAG_MS` shorten the three times; `SWIFTLY_FIXTURE_LIVETV_MORE=1` adds twelve named channels (107-118); `SWIFTLY_FIXTURE_LIVETV_FAVS=101,103` starts with those channels as favourites (a group that survives a restart).

use crate::fixture_server::Reply;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

static ON: AtomicBool = AtomicBool::new(false);

pub(crate) fn enable() {
    ON.store(true, Ordering::Relaxed);
    st().seed_favourites();
}

pub(crate) fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

// ---- scenarios ----

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct Scenario {
    busy: bool,
    busy_lag: bool,
    dead: bool,
    slow: bool,
}

impl Scenario {
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut s = Self::default();
        for word in text.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            match word {
                "normal" => {}
                "busy" => s.busy = true,
                "busy-lag" => s.busy_lag = true,
                "dead" => s.dead = true,
                "slow" => s.slow = true,
                other => {
                    return Err(format!(
                        "unknown SWIFTLY_FIXTURE_LIVETV `{other}` (busy|busy-lag|dead|slow)"
                    ));
                }
            }
        }
        Ok(s)
    }

    fn names(self) -> Vec<&'static str> {
        [
            (self.busy, "busy"),
            (self.busy_lag, "busy-lag"),
            (self.dead, "dead"),
            (self.slow, "slow"),
        ]
        .into_iter()
        .filter_map(|(on, n)| on.then_some(n))
        .collect()
    }

    fn one_tuner(self) -> bool {
        self.busy || self.busy_lag
    }
}

fn env_text() -> String {
    std::env::var("SWIFTLY_FIXTURE_LIVETV").unwrap_or_default()
}

/// Checked once at start-up so a typo does not silently mean "no scenario".
pub(crate) fn validate_env() -> Result<(), String> {
    Scenario::parse(&env_text()).map(|_| ())
}

fn scenario() -> Scenario {
    Scenario::parse(&env_text()).unwrap_or_default()
}

fn knob(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn dead_secs() -> f64 {
    knob("SWIFTLY_FIXTURE_LIVETV_DEAD_SECS", 20) as f64
}

fn slow_wait() -> Duration {
    Duration::from_secs(knob("SWIFTLY_FIXTURE_LIVETV_SLOW_SECS", 25))
}

fn lag() -> Duration {
    Duration::from_millis(knob("SWIFTLY_FIXTURE_LIVETV_LAG_MS", 2800))
}

// ---- time ----

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// The guide grid starts here: the server's start time rounded down to 30 minutes.
fn anchor() -> i64 {
    static A: OnceLock<i64> = OnceLock::new();
    *A.get_or_init(|| now_secs().div_euclid(1800) * 1800)
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// `2026-11-29T22:45:00.0000000Z`, the way Jellyfin writes dates.
fn iso(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let t = secs.rem_euclid(86_400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.0000000Z",
        t / 3600,
        t % 3600 / 60,
        t % 60
    )
}

/// Parses `YYYY-MM-DDTHH:MM:SS[.fraction]Z` into epoch seconds.
fn parse_iso(text: &str) -> Option<i64> {
    let (date, time) = text.trim().trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':');
    let h = t.next()?.parse::<i64>().ok()?;
    let mi = t.next()?.parse::<i64>().ok()?;
    let s = t.next()?.split('.').next()?.parse::<i64>().ok()?;
    Some(days_from_civil(y, m, day) * 86_400 + h * 3600 + mi * 60 + s)
}

// ---- channels and guide ----

const CHANNELS: [(u32, &str); 6] = [
    (101, "Swiftly One"),
    (102, "Swiftly Two"),
    (103, "Swiftly Three"),
    (104, "Swiftly Four"),
    (105, "Swiftly Five"),
    (106, "Swiftly Six"),
];
/// Twelve more channels for guide pictures, only with `SWIFTLY_FIXTURE_LIVETV_MORE=1` (default: just the six above).
const EXTRA_CHANNELS: [(u32, &str); 12] = [
    (107, "Das Erste"),
    (108, "ZDF"),
    (109, "RTL"),
    (110, "SAT.1"),
    (111, "ProSieben"),
    (112, "VOX"),
    (113, "kabel eins"),
    (114, "arte"),
    (115, "3sat"),
    (116, "phoenix"),
    (117, "tagesschau24"),
    (118, "n-tv"),
];

/// `SWIFTLY_FIXTURE_LIVETV_MANY=N`: N more channels (numbers 1000..1000+N, "Kanal 1000" ...) with a full guide each, to measure the
/// Apple TV's guide at a real provider's size (hundreds of channels). Default: none.
fn many() -> &'static [(u32, &'static str)] {
    static M: OnceLock<Vec<(u32, &'static str)>> = OnceLock::new();
    M.get_or_init(|| {
        let n: u32 = std::env::var("SWIFTLY_FIXTURE_LIVETV_MANY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        (0..n)
            .map(|i| {
                (
                    1000 + i,
                    &*Box::leak(format!("Kanal {}", 1000 + i).into_boxed_str()),
                )
            })
            .collect()
    })
}

/// The channels of this run: the six, plus the extra twelve with `SWIFTLY_FIXTURE_LIVETV_MORE`, plus `many()`.
fn channels() -> Vec<(u32, &'static str)> {
    let mut v = CHANNELS.to_vec();
    if std::env::var_os("SWIFTLY_FIXTURE_LIVETV_MORE").is_some() {
        v.extend(EXTRA_CHANNELS);
    }
    v.extend(many().iter().copied());
    v
}

/// The Plex lineup has the first three.
const PLEX_CHANNELS: u32 = 3;
/// The channel without any guide data (and, in the `dead` scenario, without a living source) on each side.
const JF_DEAD: u32 = 104;
const PLEX_DEAD: u32 = 103;

fn channel_name(num: u32) -> &'static str {
    CHANNELS
        .iter()
        .chain(EXTRA_CHANNELS.iter())
        .chain(many().iter())
        .find(|(n, _)| *n == num)
        .map_or("", |(_, name)| name)
}

/// The server tags of a channel (Jellyfin `Tags`), so the guide shows group chips; 104 has none.
fn channel_tags(num: u32) -> &'static [&'static str] {
    match num {
        101 | 102 => &["Unterhaltung"],
        103 | 105 | 117 | 118 => &["Nachrichten"],
        106 => &["Sport"],
        107 | 108 | 114..=116 => &["Öffentlich-rechtlich"],
        109..=113 => &["Privat"],
        _ => &[],
    }
}

fn channel_id(num: u32) -> String {
    format!("fc{num:030x}")
}

fn channel_of_id(id: &str) -> Option<u32> {
    let n = u32::from_str_radix(id.strip_prefix("fc")?, 16).ok()?;
    channels().iter().any(|(c, _)| *c == n).then_some(n)
}

fn media_source_id(num: u32) -> String {
    format!("fd{num:030x}")
}

fn hyphenated(id: &str) -> String {
    format!(
        "{}-{}-{}-{}-{}",
        &id[0..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..32]
    )
}

#[derive(Clone, Debug)]
struct Prog {
    ch: u32,
    start: i64,
    end: i64,
    n: i64,
    title: String,
}

/// (show name, genre, Jellyfin flag, is a series)
fn kind_of(ch: u32) -> (&'static str, &'static str, &'static str, bool) {
    match ch {
        101 => ("Cartoon", "Kids", "IsKids", true),
        102 => ("Headlines", "News", "IsNews", true),
        103 => ("Match", "Sports", "IsSports", true),
        _ => ("Feature", "Movie", "IsMovie", false),
    }
}

fn guide() -> &'static [Prog] {
    static G: OnceLock<Vec<Prog>> = OnceLock::new();
    G.get_or_init(|| {
        let a = anchor();
        let mut v = Vec::new();
        let mut put = |ch: u32, start: i64, end: i64, n: i64, title: String| {
            v.push(Prog {
                ch,
                start,
                end,
                n,
                title,
            });
        };
        let plain = [101_u32, 102, 103, 105]
            .into_iter()
            .chain(EXTRA_CHANNELS.iter().map(|(n, _)| *n))
            .chain(many().iter().map(|(n, _)| *n));
        for ch in plain {
            let show = kind_of(ch).0;
            // The many-channel run keeps two days of guide per channel (the guide stays a few 100 000 programmes).
            let last_slot = if ch >= 1000 { 2 * 48 } else { 7 * 48 };
            for k in -12_i64..=last_slot {
                let slot = a + k * 1800;
                let n = k + 13;
                let m = k.rem_euclid(4);
                match ch {
                    // A 30 minute gap in every 2 hours.
                    102 if m == 1 => {}
                    // Every fifth slot starts 10 minutes early and so overlaps the one before.
                    103 if m == 1 => {
                        put(ch, slot - 600, slot + 1800, n, format!("{show} {n}"));
                    }
                    // Every eighth slot is split into a 4-minute programme and the rest.
                    105 if k.rem_euclid(8) == 1 => {
                        put(ch, slot, slot + 240, n, format!("{show} {n} short"));
                        put(ch, slot + 240, slot + 1800, n + 1000, format!("{show} {n}"));
                    }
                    _ => put(ch, slot, slot + 1800, n, format!("{show} {n}")),
                }
            }
        }
        // 106: one programme spans every UTC midnight (23:30 to 00:30), a long one fills the day.
        let first = (a - 86_400).div_euclid(86_400);
        let last = (a + 8 * 86_400).div_euclid(86_400) + 1;
        for d in first..=last {
            let mid = d * 86_400;
            let k = d - first;
            put(
                106,
                mid - 1800,
                mid + 1800,
                2 * k + 1,
                format!("Midnight Show {k}"),
            );
            put(
                106,
                mid + 1800,
                mid + 86_400 - 1800,
                2 * k + 2,
                format!("Day Feature {k}"),
            );
        }
        v.sort_by_key(|p| (p.start, p.ch));
        v
    })
}

fn programs_of(ch: u32) -> impl Iterator<Item = &'static Prog> {
    guide().iter().filter(move |p| p.ch == ch)
}

fn current(ch: u32) -> Option<&'static Prog> {
    let now = now_secs();
    programs_of(ch)
        .filter(|p| p.start <= now && now < p.end)
        .max_by_key(|p| p.start)
}

// ---- state ----

struct Stream {
    channel: u32,
    consumers: i64,
    opened: Instant,
    opens: u64,
    closes: u64,
}

#[derive(Clone, Copy)]
struct Pending {
    channel: u32,
    until: Instant,
    failed: bool,
}

struct State {
    streams: BTreeMap<String, Stream>,
    pending: Option<Pending>,
    opens: u64,
    closes: u64,
    close_calls: u64,
    counter: u64,
    favourites: BTreeSet<u32>,
}

impl State {
    const fn new() -> Self {
        Self {
            streams: BTreeMap::new(),
            pending: None,
            opens: 0,
            closes: 0,
            close_calls: 0,
            counter: 0,
            favourites: BTreeSet::new(),
        }
    }

    /// The favourites a run starts with: `SWIFTLY_FIXTURE_LIVETV_FAVS=101,103` (channel numbers).
    fn seed_favourites(&mut self) {
        if let Ok(v) = std::env::var("SWIFTLY_FIXTURE_LIVETV_FAVS") {
            self.favourites
                .extend(v.split(',').filter_map(|n| n.trim().parse::<u32>().ok()));
        }
    }

    fn next(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    /// Opens (or joins) the stream `key` of `channel`. `Err(holder)`: the tuner is busy.
    fn open(&mut self, key: &str, channel: u32, sc: Scenario, dead: bool) -> Result<(), u32> {
        let now = Instant::now();
        if sc.one_tuner() {
            if let Some(h) = self
                .streams
                .values()
                .find(|s| s.consumers > 0 && s.channel != channel)
            {
                return Err(h.channel);
            }
            if let Some(mut p) = self.pending.take()
                && p.channel != channel
                && now < p.until
                && !p.failed
            {
                p.failed = true;
                let holder = p.channel;
                self.pending = Some(p);
                return Err(holder);
            }
        }
        let s = self.streams.entry(key.to_owned()).or_insert(Stream {
            channel,
            consumers: 0,
            opened: now,
            opens: 0,
            closes: 0,
        });
        if s.consumers == 0 || dead {
            s.opened = now;
        }
        s.consumers += 1;
        s.opens += 1;
        self.opens += 1;
        Ok(())
    }

    fn close(&mut self, key: &str, sc: Scenario) {
        self.close_calls += 1;
        let Some(s) = self.streams.get_mut(key) else {
            return;
        };
        if s.consumers <= 0 {
            return;
        }
        s.consumers -= 1;
        s.closes += 1;
        let channel = s.channel;
        let freed = s.consumers == 0;
        self.closes += 1;
        if freed && sc.busy_lag {
            self.pending = Some(Pending {
                channel,
                until: Instant::now() + lag(),
                failed: false,
            });
        }
    }
}

static STATE: Mutex<State> = Mutex::new(State::new());

fn st() -> MutexGuard<'static, State> {
    STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

// ---- small helpers ----

fn json(body: String) -> Reply {
    Reply(200, "application/json", body.into_bytes())
}

fn no_content() -> Reply {
    Reply(204, "text/plain", Vec::new())
}

fn not_found() -> Reply {
    Reply(404, "text/plain", b"Error processing request.".to_vec())
}

fn busy_reply() -> Reply {
    Reply(500, "text/plain", b"Error processing request.".to_vec())
}

fn playlist_reply(text: String) -> Reply {
    Reply(200, "application/vnd.apple.mpegurl", text.into_bytes())
}

fn param(query: &str, key: &str) -> Option<String> {
    query.split('&').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        crate::fixture_big::decode(k)
            .eq_ignore_ascii_case(key)
            .then(|| crate::fixture_big::decode(v))
    })
}

/// `"Key":"value"` in a JSON text (the fixture has no JSON library).
fn body_str(body: &str, key: &str) -> Option<String> {
    let squeezed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let from = squeezed.find(&format!("\"{key}\":\""))? + key.len() + 4;
    Some(squeezed[from..].split('"').next()?.to_owned())
}

fn body_list(body: &str, key: &str) -> Vec<String> {
    let squeezed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let Some(at) = squeezed.find(&format!("\"{key}\":[")) else {
        return Vec::new();
    };
    let rest = &squeezed[at + key.len() + 4..];
    let list = rest.split(']').next().unwrap_or("");
    list.split(',')
        .map(|s| s.trim_matches('"').to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// The sliding HLS window of a stream opened `opened` ago: six 2 s segments of the one looping clip. Every segment
/// follows a discontinuity, because the clip's timestamps start over each time. A dead stream ends 20 s after the open.
fn playlist(opened: Instant, dead: bool, seg: &dyn Fn(u64) -> String) -> String {
    let limit = dead_secs();
    let elapsed = opened.elapsed().as_secs_f64();
    let ended = dead && elapsed >= limit;
    let t = if dead { elapsed.min(limit) } else { elapsed };
    let head = (t / 2.0) as u64 + 3;
    let first = head.saturating_sub(6);
    let mut text = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:{first}\n#EXT-X-DISCONTINUITY-SEQUENCE:{first}\n"
    );
    for n in first..head {
        text.push_str(&format!(
            "#EXT-X-DISCONTINUITY\n#EXTINF:2.000000,\n{}\n",
            seg(n)
        ));
    }
    if ended {
        text.push_str("#EXT-X-ENDLIST\n");
    }
    text
}

const SEGMENT: &[u8] = include_bytes!("../assets/fixture-live-seg.ts");

fn segment_reply() -> Reply {
    Reply(200, "video/mp2t", SEGMENT.to_vec())
}

/// The tester's view: mode, counters and the consumer count of every stream.
fn debug() -> Reply {
    let s = st();
    let streams: Vec<String> = s
        .streams
        .iter()
        .map(|(id, x)| {
            format!(
                r#"{{"id":"{id}","channel":{},"consumers":{},"opens":{},"closes":{}}}"#,
                x.channel, x.consumers, x.opens, x.closes
            )
        })
        .collect();
    let active = s.streams.values().filter(|x| x.consumers > 0).count();
    let names: Vec<String> = scenario()
        .names()
        .iter()
        .map(|n| format!("\"{n}\""))
        .collect();
    json(format!(
        r#"{{"scenario":[{}],"opens":{},"closes":{},"closeCalls":{},"active":{active},"streams":[{}]}}"#,
        names.join(","),
        s.opens,
        s.closes,
        s.close_calls,
        streams.join(",")
    ))
}

/// Answers a live TV request; `None` leaves it to the normal routes (always, without `--livetv`).
pub(crate) fn answer(method: &str, target: &str, body: &str) -> Option<Reply> {
    if !enabled() {
        return None;
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let path = path.trim_end_matches('/');
    match path {
        "/fixture/livetv" => return Some(debug()),
        "/fixture/livetv/reset" => {
            *st() = State::new();
            return Some(json(r#"{"reset":true}"#.into()));
        }
        _ => {}
    }
    plex(method, path, query).or_else(|| jellyfin(method, path, query, body))
}

// ---- Jellyfin ----

const SERVER_ID: &str = "04acf379bd4443dd9c715c59bc4c2e41";
const USER_KEY: &str = "e2329f4997b378e64ccf8fa396deb76e_af999c25a00715699361240d4c6c7a53";

fn prog_id(p: &Prog) -> String {
    format!("fe{:06x}{:08x}{:016x}", p.ch, 0, p.start)
}

fn prog_of_id(id: &str) -> Option<&'static Prog> {
    if id.len() != 32 || !id.starts_with("fe") {
        return None;
    }
    let ch = u32::from_str_radix(&id[2..8], 16).ok()?;
    let start = i64::from_str_radix(&id[16..32], 16).ok()?;
    programs_of(ch).find(|p| p.start == start)
}

fn user_data_object(id: &str, favourite: bool) -> String {
    format!(
        r#"{{"PlaybackPositionTicks":0,"PlayCount":0,"IsFavorite":{favourite},"Played":false,"Key":"{id}","ItemId":"{id}"}}"#
    )
}

fn user_data(id: &str, favourite: bool) -> String {
    format!(r#""UserData":{}"#, user_data_object(id, favourite))
}

fn jf_prog(p: &Prog, with_user_data: bool, detail: bool) -> String {
    let id = prog_id(p);
    let (_, genre, flag, series) = kind_of(p.ch);
    let mut s = format!(
        r#"{{"Name":"{}","ServerId":"{SERVER_ID}","Id":"{id}","ChannelId":"{}","RunTimeTicks":{},"Type":"Program","#,
        p.title,
        channel_id(p.ch),
        (p.end - p.start) * 10_000_000
    );
    // Lists carry the description and genre too (a real server sends them with the guide).
    s.push_str(&format!(
        r#""Overview":"Description of programme {} on channel {}.","Genres":["{genre}"],"#,
        p.n, p.ch
    ));
    if detail {
        s.push_str(&format!(
            r#""ChannelName":"{}","ChannelNumber":"{}","ParentId":"{}","Tags":["{genre}"],"#,
            channel_name(p.ch),
            p.ch,
            channel_id(p.ch)
        ));
    }
    if with_user_data {
        s.push_str(&user_data(&id, false));
        s.push(',');
    }
    s.push_str(&format!(
        r#""ImageTags":{{}},"ImageBlurHashes":{{}},"MediaType":"{}","EndDate":"{}","StartDate":"{}""#,
        if detail { "Video" } else { "Unknown" },
        iso(p.end),
        iso(p.start)
    ));
    if series {
        s.push_str(&format!(r#","EpisodeTitle":"Sub {}","IsSeries":true"#, p.n));
    }
    s.push_str(&format!(r#","{flag}":true}}"#));
    s
}

fn jf_channel(num: u32, favourite: bool, with_current: bool) -> String {
    let id = channel_id(num);
    let tag = format!("fxlogo{num}");
    let tags = format!(
        "[{}]",
        channel_tags(num)
            .iter()
            .map(|t| format!("\"{t}\""))
            .collect::<Vec<_>>()
            .join(",")
    );
    let current = if with_current {
        current(num).map_or(String::new(), |p| {
            format!(r#","CurrentProgram":{}"#, jf_prog(p, true, false))
        })
    } else {
        String::new()
    };
    format!(
        r#"{{"Name":"{}","ServerId":"{SERVER_ID}","Id":"{id}","ChannelId":null,"Number":"{num}","ChannelNumber":"{num}","IsFolder":false,"Type":"TvChannel",{},"Tags":{tags},"ImageTags":{{"Primary":"{tag}"}},"BackdropImageTags":[],"ImageBlurHashes":{{"Primary":{{"{tag}":"e04o.HoyfQoyfQoyfQfQfQfQfQfQfQfQfQoyfQfQfQfQfQfQfQfQfQ"}}}},"LocationType":"Remote","MediaType":"Video","ChannelType":"TV"{current}}}"#,
        channel_name(num),
        user_data(&id, favourite)
    )
}

fn items(rows: &[String], total: usize, start: usize) -> Reply {
    json(format!(
        r#"{{"Items":[{}],"TotalRecordCount":{total},"StartIndex":{start}}}"#,
        rows.join(",")
    ))
}

const OPEN_TEMPLATE: &str = r#"{"MediaSources":[{"Protocol":"Http","Id":"@MS@","Path":"http://127.0.0.1/hls/ch@NUM@/index.m3u8","Type":"Default","Container":"hls","Size":255,"IsRemote":false,"ReadAtNativeFramerate":false,"IgnoreDts":true,"IgnoreIndex":false,"GenPtsInput":false,"SupportsTranscoding":true,"SupportsDirectStream":false,"SupportsDirectPlay":false,"IsInfiniteStream":true,"UseMostCompatibleTranscodingProfile":true,"RequiresOpening":true,"RequiresClosing":true,"LiveStreamId":"@LS@","RequiresLooping":false,"SupportsProbing":true,"MediaStreams":[{"Codec":"h264","TimeBase":"1/90000","VideoRange":"SDR","VideoRangeType":"SDR","DisplayTitle":"720p H264","IsInterlaced":false,"BitRate":8000000,"BitDepth":8,"IsDefault":false,"IsForced":false,"Height":720,"Width":1280,"AverageFrameRate":25,"RealFrameRate":25,"Profile":"Constrained Baseline","Type":"Video","AspectRatio":"16:9","Index":-1,"IsExternal":false,"IsTextSubtitleStream":false,"SupportsExternalStream":false,"PixelFormat":"yuv420p","Level":31},{"Codec":"aac","TimeBase":"1/90000","DisplayTitle":"AAC - Stereo","ChannelLayout":"stereo","BitRate":192000,"Channels":2,"SampleRate":48000,"IsDefault":false,"IsForced":false,"Profile":"LC","Type":"Audio","Index":-1,"IsExternal":false,"IsTextSubtitleStream":false,"SupportsExternalStream":false}],"MediaAttachments":[],"Formats":[],"Bitrate":8192000,"FallbackMaxStreamingBitrate":30000000,"RequiredHttpHeaders":{},"TranscodingUrl":"/videos/@GUID@/master.m3u8?DeviceId=fixture&MediaSourceId=@MS@&VideoCodec=h264&AudioCodec=aac&AudioStreamIndex=-1&VideoBitrate=19808000&AudioBitrate=192000&MaxFramerate=25&SegmentContainer=ts&SegmentLength=2&MinSegments=1&PlaySessionId=@PS@&ApiKey=fixture&LiveStreamId=@LS@&TranscodingMaxAudioChannels=2","TranscodingSubProtocol":"hls","TranscodingContainer":"ts","AnalyzeDurationMs":3000,"DefaultAudioStreamIndex":-1,"HasSegments":false}],"PlaySessionId":"@PS@"}"#;

const NO_OPEN_TEMPLATE: &str = r#"{"MediaSources":[{"Protocol":"Http","Id":"@MS@","Path":"http://127.0.0.1/hls/ch@NUM@/index.m3u8","Type":"Default","IsRemote":false,"SupportsTranscoding":true,"SupportsDirectStream":false,"SupportsDirectPlay":false,"IsInfiniteStream":true,"RequiresOpening":true,"OpenToken":"@OT@","RequiresClosing":true,"BufferMs":1500,"RequiresLooping":false,"SupportsProbing":true,"MediaStreams":[],"Formats":[]}],"PlaySessionId":"@PS@"}"#;

fn jellyfin(method: &str, path: &str, query: &str, body: &str) -> Option<Reply> {
    let lower = path.to_ascii_lowercase();
    let segs: Vec<&str> = lower.trim_matches('/').split('/').collect();
    let sc = scenario();
    Some(match (method, segs.as_slice()) {
        ("GET", ["livetv", "info"]) => json(
            r#"{"Services":[{"Name":"Fixture","Status":"Ok","HasUpdateAvailable":false,"IsVisible":false,"Tuners":[]}],"IsEnabled":true,"EnabledUsers":["u1","u-fx"]}"#
                .into(),
        ),
        ("GET", ["livetv", "guideinfo"]) => json(format!(
            r#"{{"StartDate":"{}","EndDate":"{}"}}"#,
            iso(now_secs()),
            iso(now_secs() + 7 * 86_400)
        )),
        ("GET", ["livetv", "channels"]) => {
            let with_current = param(query, "addCurrentProgram").is_none_or(|v| v != "false");
            let only_fav = param(query, "isFavorite").is_some_and(|v| v == "true");
            let favs = st().favourites.clone();
            let rows: Vec<String> = channels()
                .iter()
                .filter(|(n, _)| !only_fav || favs.contains(n))
                .map(|(n, _)| jf_channel(*n, favs.contains(n), with_current))
                .collect();
            let total = rows.len();
            let start = param(query, "startIndex")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0_usize);
            let limit = param(query, "limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(usize::MAX);
            let page: Vec<String> = rows.into_iter().skip(start).take(limit).collect();
            items(&page, total, start)
        }
        ("GET", ["livetv", "channels", id]) => match channel_of_id(id) {
            Some(n) => {
                let fav = st().favourites.contains(&n);
                json(jf_channel(n, fav, true))
            }
            None => not_found(),
        },
        ("GET", ["livetv", "programs", "recommended"]) => {
            let limit = param(query, "limit")
                .and_then(|v| v.parse().ok())
                .unwrap_or(usize::MAX);
            let rows: Vec<String> = channels()
                .iter()
                .filter_map(|(n, _)| current(*n))
                .take(limit)
                .map(|p| jf_prog(p, true, false))
                .collect();
            items(&rows, rows.len(), 0)
        }
        (m @ ("GET" | "POST"), ["livetv", "programs"]) => {
            let (ids, min_end, max_start, limit) = if m == "POST" {
                (
                    body_list(body, "ChannelIds"),
                    body_str(body, "MinEndDate"),
                    body_str(body, "MaxStartDate"),
                    body_str(body, "Limit"),
                )
            } else {
                (
                    param(query, "channelIds")
                        .map(|v| v.split(',').map(str::to_owned).collect())
                        .unwrap_or_default(),
                    param(query, "minEndDate"),
                    param(query, "maxStartDate"),
                    param(query, "limit"),
                )
            };
            let min_end = min_end.as_deref().and_then(parse_iso).unwrap_or(i64::MIN);
            let max_start = max_start.as_deref().and_then(parse_iso).unwrap_or(i64::MAX);
            let wanted: Vec<u32> = ids.iter().filter_map(|i| channel_of_id(i)).collect();
            let limit = limit.and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
            let rows: Vec<String> = guide()
                .iter()
                .filter(|p| (wanted.is_empty() && ids.is_empty()) || wanted.contains(&p.ch))
                .filter(|p| p.end >= min_end && p.start <= max_start)
                .take(limit)
                .map(|p| jf_prog(p, false, false))
                .collect();
            items(&rows, rows.len(), 0)
        }
        ("GET", ["livetv", "programs", id]) => match prog_of_id(id) {
            Some(p) => json(jf_prog(p, true, true)),
            None => not_found(),
        },
        (m @ ("POST" | "DELETE"), ["users", _, "favoriteitems", id])
        | (m @ ("POST" | "DELETE"), ["userfavoriteitems", id]) => {
            let n = channel_of_id(id)?;
            let fav = m == "POST";
            let mut s = st();
            if fav {
                s.favourites.insert(n);
            } else {
                s.favourites.remove(&n);
            }
            let id = channel_id(n);
            json(user_data_object(&id, fav))
        }
        ("GET", ["items", id, "images", _]) => {
            let n = channel_of_id(id)?;
            Reply(200, "image/png", crate::fixture_server::png(n, 120, 120))
        }
        ("POST", ["items", id, "playbackinfo"]) => {
            let n = channel_of_id(id)?;
            return Some(jf_open(n, body, sc));
        }
        ("GET", ["videos", guid, file]) if channel_of_guid(guid).is_some() => {
            let n = channel_of_guid(guid)?;
            let live = param(query, "LiveStreamId").unwrap_or_default();
            let known = st().streams.get(&live).map(|s| (s.opened, s.consumers > 0));
            let dead = sc.dead && n == JF_DEAD;
            // A closed stream is gone (404), except a dead channel's cached one.
            let Some((opened, alive)) = known else {
                return Some(not_found());
            };
            if !alive && !dead {
                return Some(not_found());
            }
            match *file {
                "master.m3u8" => playlist_reply(format!(
                    "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=8192000,AVERAGE-BANDWIDTH=8192000,CODECS=\"avc1.42401F,mp4a.40.2\",RESOLUTION=320x180,FRAME-RATE=24\nlive.m3u8?{query}\n"
                )),
                "live.m3u8" => playlist_reply(playlist(opened, dead, &|k| format!("hls/{live}/{k}.ts"))),
                _ => not_found(),
            }
        }
        ("GET", ["videos", guid, "hls", _, file])
            if channel_of_guid(guid).is_some() && file.ends_with(".ts") =>
        {
            segment_reply()
        }
        ("POST", ["sessions", "playing"] | ["sessions", "playing", "progress"])
            if body_str(body, "LiveStreamId").is_some() =>
        {
            no_content()
        }
        ("POST", ["sessions", "playing", "stopped"]) if body_str(body, "LiveStreamId").is_some() => {
            // The real server needs about 2.8 s for this; the fixture answers at once and frees the tuner on that delay.
            st().close(&body_str(body, "LiveStreamId")?, sc);
            no_content()
        }
        ("POST", ["livestreams", "close"]) => {
            // The key was lower-cased with the path; the query keeps its case.
            st().close(&param(query, "liveStreamId")?, sc);
            no_content()
        }
        ("DELETE", ["videos", "activeencodings"]) => no_content(),
        _ => return None,
    })
}

fn channel_of_guid(guid: &str) -> Option<u32> {
    channel_of_id(&guid.replace('-', ""))
}

fn jf_open(num: u32, body: &str, sc: Scenario) -> Reply {
    let ms = media_source_id(num);
    let squeezed: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    if !squeezed.contains("\"AutoOpenLiveStream\":true") {
        let ps = format!("{:032x}", st().next());
        return json(
            NO_OPEN_TEMPLATE
                .replace("@MS@", &ms)
                .replace("@NUM@", &num.to_string())
                .replace("@PS@", &ps)
                .replace(
                    "@OT@",
                    &format!(
                        "e2329f4997b378e64ccf8fa396deb76e_LiveTvChannel_{}_{ms}",
                        channel_id(num)
                    ),
                ),
        );
    }
    if sc.slow {
        std::thread::sleep(slow_wait());
    }
    let ls = format!("{USER_KEY}_{ms}");
    let mut s = st();
    if s.open(&ls, num, sc, sc.dead && num == JF_DEAD).is_err() {
        return busy_reply();
    }
    let ps = format!("{:032x}", s.next());
    json(
        OPEN_TEMPLATE
            .replace("@MS@", &ms)
            .replace("@LS@", &ls)
            .replace("@PS@", &ps)
            .replace("@NUM@", &num.to_string())
            .replace("@GUID@", &hyphenated(&channel_id(num))),
    )
}

// ---- Plex ----

const PROVIDER: &str = "/tv.plex.providers.epg.xmltv:2";
const LINEUP: &str = "lineup://tv.plex.providers.epg.xmltv/http://127.0.0.1:8772/epg.xml#Swiftly";

fn plex_container(inner: &str) -> Reply {
    json(format!(r#"{{"MediaContainer":{{{inner}}}}}"#))
}

fn plex_key(num: u32) -> String {
    format!("{num}.emu")
}

fn plex_channel_of(key: &str) -> Option<u32> {
    let n: u32 = key.strip_suffix(".emu")?.parse().ok()?;
    (101..101 + PLEX_CHANNELS).contains(&n).then_some(n)
}

fn rating_key(p: &Prog) -> String {
    format!(
        "tv%2Eplex%2Exmltv%3A%2F%2Fepisode%2FShow%2520{}x{}%2F1%2F{}",
        p.ch, p.n, p.n
    )
}

fn plex_prog(p: &Prog) -> String {
    let rk = rating_key(p);
    let (_, genre, _, _) = kind_of(p.ch);
    let id = i64::from(p.ch) * 100_000 + p.n;
    let on_air = p.start <= now_secs() && now_secs() < p.end;
    let name = channel_name(p.ch);
    format!(
        r#"{{"ratingKey":"{rk}","key":"{PROVIDER}/metadata/{rk}","guid":"tv.plex.xmltv://episode/Show%20{}x{}/1/{}","type":"episode","title":"{}","grandparentTitle":"Show {}","parentTitle":"Season 1","summary":"Description of programme {} on channel {}.","index":{},"parentIndex":1,"duration":{},"addedAt":{},"onAir":{on_air},"Media":[{{"id":{id},"duration":{},"audioChannels":2,"videoResolution":"480","channelCallSign":"{name}","channelIdentifier":"{}","channelTitle":"{} {name}","channelVcn":"{}","protocol":"livetv","beginsAt":{},"endsAt":{},"onAir":{on_air},"channelID":{}}}],"Genre":[{{"id":5,"filter":"genre=5","tag":"{genre}"}}],"Channel":[{{"id":{},"filter":"channel={}","tag":"{} {name}"}}]}}"#,
        p.ch,
        p.n,
        p.n,
        p.title,
        p.ch,
        p.n,
        p.ch,
        p.n,
        (p.end - p.start) * 1000,
        anchor(),
        (p.end - p.start) * 1000,
        plex_key(p.ch),
        p.ch,
        p.ch,
        p.start,
        p.end,
        p.ch - 100,
        p.ch - 100,
        p.ch - 100,
        p.ch
    )
}

fn plex_programs() -> impl Iterator<Item = &'static Prog> {
    guide().iter().filter(|p| (101..=102).contains(&p.ch))
}

fn plex_dvr() -> String {
    format!(
        r#"{{"key":"2","uuid":"d4ea2421-dd9b-47ac-b6d8-7a6587dcdfd4","language":"en","lineupTitle":"Swiftly","lineup":"{LINEUP}","country":"deu","refreshedAt":{},"epgIdentifier":"tv.plex.providers.epg.xmltv:2","Device":[{{"parentID":2,"key":"1","uuid":"device://tv.plex.grabbers.hdhomerun/1234ABCD","uri":"http://127.0.0.1:8771","protocol":"livetv","status":"alive","state":"enabled","lastSeenAt":{},"canTranscode":"0","deviceAuth":"emu","deviceId":"1234ABCD","make":"Silicondust","model":"Swiftly HDHR Emu","modelNumber":"HDHR5-4US","source":"0","sources":"0","tuners":"1"}}],"Lineup":[{{"id":"{LINEUP}","title":"Swiftly"}}]}}"#,
        anchor(),
        anchor()
    )
}

fn plex(method: &str, path: &str, query: &str) -> Option<Reply> {
    let segs: Vec<&str> = path.trim_matches('/').split('/').collect();
    let sc = scenario();
    Some(match (method, segs.as_slice()) {
        ("GET", ["livetv", "dvrs"]) => {
            plex_container(&format!(r#""size":1,"Dvr":[{}]"#, plex_dvr()))
        }
        ("GET", ["livetv", "dvrs", "2"]) => {
            plex_container(&format!(r#""size":1,"Dvr":[{}]"#, plex_dvr()))
        }
        ("GET", ["livetv", "epg", "channelmap"]) => {
            let rows: Vec<String> = (101..101 + PLEX_CHANNELS)
                .map(|n| {
                    format!(
                        r#"{{"channelKey":"{}","deviceIdentifier":"{n}","favorite":"0","lineupIdentifier":"{n}"}}"#,
                        plex_key(n)
                    )
                })
                .collect();
            plex_container(&format!(
                r#""size":{},"ChannelMapping":[{}]"#,
                rows.len(),
                rows.join(",")
            ))
        }
        // The channel without guide data has no name here: a client falls back to its `deviceIdentifier`.
        ("GET", ["livetv", "epg", "channels"]) => {
            let rows: Vec<String> = (101..101 + PLEX_CHANNELS)
                .filter(|n| *n != PLEX_DEAD)
                .map(|n| {
                    format!(
                        r#"{{"key":"{k}","identifier":"{k}","title":"{name}","callSign":"{name}","channelVcn":"{n}","hd":false}}"#,
                        k = plex_key(n),
                        name = channel_name(n)
                    )
                })
                .collect();
            plex_container(&format!(
                r#""size":{},"Channel":[{}]"#,
                rows.len(),
                rows.join(",")
            ))
        }
        ("GET", [p, "grid"]) if format!("/{p}") == PROVIDER => {
            // The grid is global: every channel with data in one answer, windowed by time and paged by container params.
            let get = |k: &str| {
                query.split('&').find_map(|pair| {
                    let (key, v) = pair.split_once('=')?;
                    let key = crate::fixture_big::decode(key);
                    (key == k).then(|| v.parse::<i64>().ok()).flatten()
                })
            };
            let (begins_max, ends_min) = (get("beginsAt<"), get("endsAt>"));
            let rows: Vec<&Prog> = match (begins_max, ends_min) {
                (Some(b), Some(e)) => plex_programs()
                    .filter(|p| p.start <= b && p.end >= e)
                    .collect(),
                _ => Vec::new(),
            };
            let total = rows.len();
            let offset = param(query, "X-Plex-Container-Start")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0_usize);
            let size = param(query, "X-Plex-Container-Size")
                .and_then(|v| v.parse().ok())
                .unwrap_or(usize::MAX);
            let page: Vec<String> = rows
                .into_iter()
                .skip(offset)
                .take(size)
                .map(plex_prog)
                .collect();
            plex_container(&format!(
                r#""size":{},"totalSize":{total},"offset":{offset},"Metadata":[{}]"#,
                page.len(),
                page.join(",")
            ))
        }
        ("GET", [p, "hubs", "onnow", "all"]) if format!("/{p}") == PROVIDER => {
            let rows: Vec<String> = (101..=102).filter_map(current).map(plex_prog).collect();
            plex_container(&format!(
                r#""size":{},"identifier":"tv.plex.providers.epg.xmltv","Metadata":[{}]"#,
                rows.len(),
                rows.join(",")
            ))
        }
        ("GET", [p, "metadata", key]) if format!("/{p}") == PROVIDER => {
            match plex_programs().find(|x| rating_key(x) == *key) {
                Some(x) => plex_container(&format!(r#""size":1,"Metadata":[{}]"#, plex_prog(x))),
                None => not_found(),
            }
        }
        ("POST", ["livetv", "dvrs", "2", "channels", key, "tune"]) => {
            return Some(plex_tune(key, sc));
        }
        ("GET" | "POST", ["video", ":", "transcode", "universal", "stop"]) => {
            st().close(&param(query, "session")?, sc);
            Reply(200, "text/plain", Vec::new())
        }
        ("GET", ["livetv", "sessions", uuid, _, file]) => {
            let (opened, alive) = st()
                .streams
                .get(*uuid)
                .map(|s| (s.opened, s.consumers > 0))?;
            let dead = sc.dead
                && st()
                    .streams
                    .get(*uuid)
                    .is_some_and(|s| s.channel == PLEX_DEAD);
            if !alive && !dead {
                return Some(not_found());
            }
            if file.ends_with(".ts") {
                segment_reply()
            } else {
                playlist_reply(playlist(opened, dead, &|k| format!("{k:05}.ts")))
            }
        }
        _ => return None,
    })
}

fn plex_tune(key: &str, sc: Scenario) -> Reply {
    let Some(num) = plex_channel_of(key) else {
        return plex_container(r#""size":0,"status":-1"#);
    };
    if sc.slow {
        std::thread::sleep(slow_wait());
    }
    let now = now_secs();
    let prog = current(num).filter(|_| num != PLEX_DEAD);
    let (title, begins, ends) = prog.map_or((channel_name(num).to_owned(), now, now + 1800), |p| {
        (p.title.clone(), p.start, p.end)
    });
    let mut s = st();
    let n = s.next();
    // Another tune of the same channel joins the running grab.
    let uuid = s
        .streams
        .iter()
        .find(|(k, x)| x.channel == num && x.consumers > 0 && k.starts_with("fxlive"))
        .map_or_else(
            || format!("fxlive00-0000-4000-8000-{n:012x}"),
            |(k, _)| k.clone(),
        );
    if let Err(holder) = s.open(&uuid, num, sc, sc.dead && num == PLEX_DEAD) {
        let held = prog_for_holder(holder);
        return plex_container(&format!(
            r#""size":1,"MediaSubscription":[{{"key":"{n}","type":4,"createdAt":{now},"title":"This Episode","airingsType":"New Airings Only","channelIdentifier":"{key}","MediaGrabOperation":[{{"rolling":true,"mediaSubscriptionID":{n},"mediaIndex":0,"id":"{key}-sess{n}","key":"/media/grabbers/operations/{key}-sess{n}","grabberIdentifier":"tv.plex.grabbers.download","grabberProtocol":"download","status":"error","error":"The recording conflicts with other recordings","provider":"tv.plex.providers.epg.xmltv:2","Metadata":{{"title":"{title}","type":"episode","Media":[{{"beginsAt":{begins},"channelIdentifier":"{key}","endsAt":{ends}}}]}},"Conflicts":{{"rolling":true,"MediaGrabOperation":[{{"rolling":true,"mediaSubscriptionID":-1,"mediaIndex":0,"id":"{hk}-sessA","key":"/media/grabbers/operations/{hk}-sessA","grabberIdentifier":"tv.plex.grabbers.hdhomerun","grabberProtocol":"livetv","deviceID":1,"status":"inprogress","provider":"tv.plex.providers.epg.xmltv:2","Metadata":{{"title":"{held}","type":"episode","Media":[{{"beginsAt":{now}}}]}}}}]}}}}]}}]"#,
            hk = plex_key(holder)
        ));
    }
    let dur = (ends - begins) * 1000;
    plex_container(&format!(
        r#""size":1,"MediaSubscription":[{{"key":"{n}","type":4,"createdAt":{now},"title":"This Episode","airingsType":"New Airings Only","channelIdentifier":"{key}","MediaGrabOperation":[{{"rolling":true,"mediaSubscriptionID":{n},"mediaIndex":0,"id":"{key}-sess{n}","key":"/media/grabbers/operations/{key}-sess{n}","grabberIdentifier":"tv.plex.grabbers.hdhomerun","grabberProtocol":"livetv","percent":-1.0,"currentSize":0,"deviceID":1,"status":"inprogress","provider":"tv.plex.providers.epg.xmltv:2","Metadata":{{"addedAt":{now},"duration":{dur},"key":"/livetv/sessions/{uuid}","onAir":"1","title":"{title}","type":"episode","Media":[{{"aspectRatio":"1.78","audioChannels":2,"audioCodec":"ac3","beginsAt":{begins},"channelCallSign":"{name}","channelIdentifier":"{key}","container":"mpegts","endsAt":{ends},"height":720,"id":"{n}","origin":"livetv","protocol":"hls","uuid":"{uuid}","videoCodec":"h264","videoResolution":"720","width":1280,"Part":[{{"container":"mpegts","id":"{n}","key":"/livetv/sessions/{uuid}/sessA/index.m3u8?offset=-1.000000","protocol":"hls","size":0,"Stream":[{{"codec":"h264","frameRate":25.0,"height":720,"id":"23","index":0,"level":31,"profile":"constrained baseline","streamType":1,"width":1280}},{{"audioChannelLayout":"stereo","bitrate":192,"channels":2,"codec":"ac3","id":"24","index":1,"samplingRate":48000,"selected":true,"streamType":2}}]}}]}}]}},"TranscodeSession":{{"key":"/transcode/sessions/{uuid}","throttled":false,"complete":false,"progress":-1.0,"size":0,"speed":1000.0,"error":false,"protocol":"hls","container":"mpegts","videoDecision":"copy","audioDecision":"copy"}}}}]}}]"#,
        name = channel_name(num)
    ))
}

fn prog_for_holder(ch: u32) -> String {
    current(ch).map_or_else(|| channel_name(ch).to_owned(), |p| p.title.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let t = 1_795_991_753;
        assert_eq!(parse_iso(&iso(t)), Some(t));
        assert_eq!(iso(0), "1970-01-01T00:00:00.0000000Z");
        assert_eq!(parse_iso("2026-11-29T22:36:05Z"), Some(1_795_991_765));
    }

    #[test]
    fn scenarios_parse() {
        assert_eq!(Scenario::parse("").unwrap(), Scenario::default());
        assert!(Scenario::parse("busy,dead").unwrap().dead);
        assert!(Scenario::parse("nope").is_err());
    }

    #[test]
    fn guide_has_the_promised_shapes() {
        let of = |c: u32| programs_of(c).collect::<Vec<_>>();
        assert!(of(104).is_empty(), "no guide data");
        assert!(of(102).windows(2).any(|w| w[1].start > w[0].end), "gap");
        assert!(of(103).windows(2).any(|w| w[1].start < w[0].end), "overlap");
        assert!(of(105).iter().any(|p| p.end - p.start == 240), "4 minutes");
        let spans = of(106)
            .iter()
            .any(|p| p.start.rem_euclid(86_400) == 86_400 - 1800 && p.end - p.start == 3600);
        assert!(spans, "midnight spanner");
        assert!(
            of(101).windows(2).all(|w| w[1].start == w[0].end),
            "contiguous"
        );
        assert!(current(101).is_some());
    }

    #[test]
    fn ids_round_trip() {
        let p = &guide()[0];
        assert_eq!(
            prog_of_id(&prog_id(p)).map(|x| (x.ch, x.start)),
            Some((p.ch, p.start))
        );
        assert_eq!(channel_of_id(&channel_id(104)), Some(104));
        assert_eq!(channel_of_guid(&hyphenated(&channel_id(104))), Some(104));
    }
}
