//! Smoke test of the fixture server's Live TV mode over plain HTTP: zap, a busy tuner, a dead channel and the close count.
//! Every test starts its own server process (port 0) and kills it when the test ends, even on a failed assert.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    addr: String,
    _stdout: BufReader<ChildStdout>,
}

impl Server {
    fn start(args: &[&str], env: &[(&str, &str)]) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.arg("fixture-server")
            .args(["--port", "0"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("start the fixture server");
        let mut out = BufReader::new(child.stdout.take().expect("stdout"));
        let mut line = String::new();
        out.read_line(&mut line).expect("listening line");
        let addr = line
            .trim()
            .strip_prefix("listening on http://")
            .unwrap_or_else(|| panic!("unexpected first line `{line}`"))
            .to_owned();
        Self {
            child,
            addr,
            _stdout: out,
        }
    }

    fn livetv(env: &[(&str, &str)]) -> Self {
        Self::start(&["--livetv"], env)
    }

    fn call(&self, method: &str, target: &str, body: &str) -> Reply {
        let mut s = TcpStream::connect(&self.addr).expect("connect");
        s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let req = format!(
            "{method} {target} HTTP/1.1\r\nHost: fixture\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("header end");
        let head = String::from_utf8_lossy(&raw[..split]).into_owned();
        let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
        Reply {
            status,
            body: raw[split + 4..].to_vec(),
        }
    }

    fn get(&self, target: &str) -> Reply {
        self.call("GET", target, "")
    }

    /// Opens a channel the way the core does and returns the reply.
    fn open(&self, channel: u32) -> Reply {
        self.call(
            "POST",
            &format!("/Items/{}/PlaybackInfo?userId=u1", channel_id(channel)),
            r#"{"DeviceProfile":{},"MaxStreamingBitrate":20000000,"AutoOpenLiveStream":true,"IsPlayback":true}"#,
        )
    }

    fn close(&self, live_stream_id: &str) {
        let r = self.call(
            "POST",
            &format!("/LiveStreams/Close?liveStreamId={live_stream_id}"),
            "",
        );
        assert_eq!(r.status, 204);
    }

    fn debug(&self) -> String {
        self.get("/fixture/livetv").text()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Reply {
    status: u16,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn channel_id(num: u32) -> String {
    format!("fc{num:030x}")
}

fn guid(num: u32) -> String {
    let id = channel_id(num);
    format!(
        "{}-{}-{}-{}-{}",
        &id[0..8],
        &id[8..12],
        &id[12..16],
        &id[16..20],
        &id[20..32]
    )
}

/// The text after `"key":"` up to the next quote.
fn field(text: &str, key: &str) -> String {
    let from = text
        .find(&format!("\"{key}\":\""))
        .unwrap_or_else(|| panic!("no `{key}` in {text}"))
        + key.len()
        + 4;
    text[from..].split('"').next().unwrap().to_owned()
}

/// A number after `"key":` in the debug answer.
fn count(text: &str, key: &str) -> u64 {
    let from = text.find(&format!("\"{key}\":")).expect(key) + key.len() + 3;
    text[from..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .unwrap()
}

/// Opens `channel`, reads master and media playlist and one segment; returns (LiveStreamId, media playlist).
fn zap_to(server: &Server, channel: u32) -> (String, String) {
    let open = server.open(channel);
    assert_eq!(open.status, 200, "open {channel}: {}", open.text());
    let info = open.text();
    let live = field(&info, "LiveStreamId");
    let url = field(&info, "TranscodingUrl");
    let master = server.get(&url);
    assert_eq!(master.status, 200);
    let text = master.text();
    let media = text.lines().find(|l| l.starts_with("live.m3u8")).unwrap();
    let base = url.split('/').take(3).collect::<Vec<_>>().join("/");
    let playlist = server.get(&format!("{base}/{media}"));
    assert_eq!(playlist.status, 200);
    let playlist = playlist.text();
    let seg = playlist.lines().find(|l| l.ends_with(".ts")).unwrap();
    let segment = server.get(&format!("{base}/{seg}"));
    assert_eq!(segment.status, 200);
    assert_eq!(segment.body[0], 0x47, "an MPEG-TS packet");
    (live, playlist)
}

#[test]
fn livetv_off_without_the_flag() {
    let s = Server::start(&[], &[]);
    assert!(!s.get("/LiveTv/Info").text().contains("EnabledUsers"));
    assert!(!s.get("/fixture/livetv").text().contains("closeCalls"));
}

#[test]
fn livetv_zap_between_channels_and_close_count() {
    let s = Server::livetv(&[]);
    let list = s.get("/LiveTv/Channels?userId=u1&enableImages=true&addCurrentProgram=true");
    let text = list.text();
    assert_eq!(count(&text, "TotalRecordCount"), 6);
    assert_eq!(text.matches("\"Type\":\"TvChannel\"").count(), 6);
    assert_eq!(
        text.matches("\"ImageTags\":{\"Primary\":\"").count(),
        6,
        "images"
    );
    assert!(text.contains("\"Number\":\"106\""));
    let guide = s.get("/LiveTv/GuideInfo").text();
    assert!(field(&guide, "EndDate") > field(&guide, "StartDate"));

    let (a, playlist) = zap_to(&s, 101);
    assert!(!playlist.contains("ENDLIST"));
    let (b, _) = zap_to(&s, 102);
    // A second open of the same channel joins the running stream.
    let again = s.open(102).text();
    assert_eq!(field(&again, "LiveStreamId"), b);
    let d = s.debug();
    assert_eq!(
        (count(&d, "opens"), count(&d, "closes"), count(&d, "active")),
        (3, 0, 2)
    );

    // Stopped (with the stream id) and LiveStreams/Close both count once; a repeat counts nowhere.
    let stopped = format!(
        r#"{{"ItemId":"{}","LiveStreamId":"{a}","PlayMethod":"Transcode","PositionTicks":0}}"#,
        channel_id(101)
    );
    assert_eq!(
        s.call("POST", "/Sessions/Playing/Stopped", &stopped).status,
        204
    );
    s.close(&a);
    s.close(&b);
    s.close(&b);
    s.close("bogus_id_123");
    let d = s.debug();
    assert_eq!(
        (count(&d, "opens"), count(&d, "closes"), count(&d, "active")),
        (3, 3, 0),
        "{d}"
    );
    // A closed stream's playlist is gone, like on the real server.
    let stale = format!("/videos/{}/master.m3u8?LiveStreamId={a}", guid(101));
    assert_eq!(s.get(&stale).status, 404);

    // The guide of channel 101 now and later, and a channel without data.
    let now = field(&guide, "StartDate");
    let q = format!(
        "/LiveTv/Programs?userId=u1&channelIds={},{}&minEndDate={}&maxStartDate=2100-01-01T00:00:00Z&sortBy=StartDate&limit=5000",
        channel_id(101),
        channel_id(104),
        now.split('.').next().unwrap().to_owned() + "Z"
    );
    let programs = s.get(&q).text();
    assert!(programs.contains(&format!("\"ChannelId\":\"{}\"", channel_id(101))));
    assert!(
        !programs.contains(&format!("\"ChannelId\":\"{}\"", channel_id(104))),
        "104 has no guide"
    );
}

#[test]
fn livetv_busy_tuner_answers_500() {
    let s = Server::livetv(&[("SWIFTLY_FIXTURE_LIVETV", "busy")]);
    let (a, _) = zap_to(&s, 101);
    let second = s.open(102);
    assert_eq!(second.status, 500);
    assert_eq!(second.text(), "Error processing request.");
    s.close(&a);
    let (b, _) = zap_to(&s, 102);
    s.close(&b);
    let d = s.debug();
    assert_eq!((count(&d, "opens"), count(&d, "closes")), (2, 2), "{d}");
}

#[test]
fn livetv_busy_lag_fails_once_after_a_close() {
    let s = Server::livetv(&[
        ("SWIFTLY_FIXTURE_LIVETV", "busy-lag"),
        ("SWIFTLY_FIXTURE_LIVETV_LAG_MS", "30000"),
    ]);
    let (a, _) = zap_to(&s, 101);
    s.close(&a);
    assert_eq!(s.open(102).status, 500, "tuner still releasing");
    assert_eq!(s.open(102).status, 200, "the retry succeeds");
}

#[test]
fn livetv_dead_channel_ends_every_time() {
    let s = Server::livetv(&[
        ("SWIFTLY_FIXTURE_LIVETV", "dead"),
        ("SWIFTLY_FIXTURE_LIVETV_DEAD_SECS", "2"),
    ]);
    for round in 0..2 {
        let t = Instant::now();
        let (live, playlist) = zap_to(&s, 104);
        assert!(
            t.elapsed() < Duration::from_secs(1),
            "answers at once (round {round})"
        );
        assert!(!playlist.contains("ENDLIST"), "alive at first");
        std::thread::sleep(Duration::from_millis(2300));
        let later = s.get(&format!(
            "/videos/{}/live.m3u8?LiveStreamId={live}",
            guid(104)
        ));
        assert!(
            later.text().contains("ENDLIST"),
            "ended after the limit (round {round})"
        );
        s.close(&live);
    }
    // Another channel is not affected.
    let (_, playlist) = zap_to(&s, 101);
    assert!(!playlist.contains("ENDLIST"));
}

#[test]
fn livetv_slow_open_waits() {
    let s = Server::livetv(&[
        ("SWIFTLY_FIXTURE_LIVETV", "slow"),
        ("SWIFTLY_FIXTURE_LIVETV_SLOW_SECS", "1"),
    ]);
    let t = Instant::now();
    assert_eq!(s.open(101).status, 200);
    assert!(t.elapsed() >= Duration::from_millis(900));
}

#[test]
fn livetv_plex_channels_guide_tune_and_stop() {
    let s = Server::livetv(&[("SWIFTLY_FIXTURE_LIVETV", "busy")]);
    let dvrs = s.get("/livetv/dvrs").text();
    assert!(dvrs.contains("\"tuners\":\"1\""), "tuners is a string");
    let map = s.get("/livetv/epg/channelmap?device=x&lineup=y").text();
    assert_eq!(map.matches("channelKey").count(), 3);
    let names = s.get("/livetv/epg/channels?lineup=y").text();
    assert!(
        names.contains("Swiftly One") && !names.contains("103.emu"),
        "103 has no name"
    );

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let grid = s
        .get(&format!(
            "/tv.plex.providers.epg.xmltv:2/grid?type=1,4&sort=beginsAt&beginsAt%3C={}&endsAt%3E={}",
            now + 3 * 3600,
            now
        ))
        .text();
    assert!(
        grid.contains("\"channelIdentifier\":\"101.emu\"")
            && grid.contains("\"channelIdentifier\":\"102.emu\"")
    );
    assert!(!grid.contains("103.emu"), "no data for 103");
    let paged = s
        .get(&format!(
            "/tv.plex.providers.epg.xmltv:2/grid?beginsAt%3C={}&endsAt%3E={now}&X-Plex-Container-Start=0&X-Plex-Container-Size=2",
            now + 3 * 3600
        ))
        .text();
    assert_eq!(count(&paged, "size"), 2);
    assert!(count(&paged, "totalSize") > 2);

    let tune = s.call("POST", "/livetv/dvrs/2/channels/101.emu/tune", "");
    assert_eq!(tune.status, 200);
    let t = tune.text();
    assert!(t.contains("\"status\":\"inprogress\""));
    let uuid = field(&t, "uuid");
    let part_key = t
        .split("\"key\":\"")
        .map(|p| p.split('"').next().unwrap())
        .find(|k| k.ends_with("index.m3u8?offset=-1.000000"))
        .expect("part key");
    let playlist = s.get(part_key);
    assert_eq!(playlist.status, 200);
    assert!(playlist.text().contains(".ts"));

    let conflict = s
        .call("POST", "/livetv/dvrs/2/channels/102.emu/tune", "")
        .text();
    assert!(conflict.contains("\"status\":\"error\"") && conflict.contains("Conflicts"));
    let missing = s
        .call("POST", "/livetv/dvrs/2/channels/101/tune", "")
        .text();
    assert!(missing.contains("\"status\":-1"));

    assert_eq!(
        s.get(&format!("/video/:/transcode/universal/stop?session={uuid}"))
            .status,
        200
    );
    let d = s.debug();
    assert_eq!(
        (count(&d, "opens"), count(&d, "closes"), count(&d, "active")),
        (1, 1, 0),
        "{d}"
    );
    assert_eq!(
        s.call("POST", "/livetv/dvrs/2/channels/102.emu/tune", "")
            .status,
        200
    );
}

#[test]
fn livetv_another_person_holds_the_tuner_and_can_be_ended() {
    let s = Server::livetv(&[("SWIFTLY_FIXTURE_LIVETV", "busy-other")]);
    assert_eq!(s.open(102).status, 500, "Anna watches 101");
    let sessions = s.get("/Sessions").text();
    assert!(
        sessions.contains(r#""Id":"sess-tuner""#) && sessions.contains(r#""Type":"TvChannel""#),
        "{sessions}"
    );
    let stop = s.call("POST", "/Sessions/sess-tuner/Playing/Stop", "");
    assert_eq!(stop.status, 204);
    assert!(!s.get("/Sessions").text().contains("sess-tuner"));
    let (mine, _) = zap_to(&s, 102);
    s.close(&mine);
}

#[test]
fn livetv_double_channel_and_a_narrow_one() {
    let s = Server::livetv(&[
        ("SWIFTLY_FIXTURE_LIVETV_DOUBLE", "1"),
        ("SWIFTLY_FIXTURE_LIVETV_43", "1"),
    ]);
    let list = s
        .get("/LiveTv/Channels?userId=u1&addCurrentProgram=false")
        .text();
    let named = |num: u32| {
        list.matches(&format!(r#""Id":"{}""#, channel_id(num)))
            .count()
    };
    assert_eq!((named(101), named(102)), (1, 2), "{list}");
    let info = s.open(103).text();
    assert!(
        info.contains(r#""AspectRatio":"4:3""#) && info.contains(r#""Height":576,"Width":720"#),
        "{info}"
    );
    assert!(s.open(101).text().contains(r#""AspectRatio":"16:9""#));
    let _ = zap_to(&s, 103);
}

#[test]
fn livetv_only_the_first_guide_load_fails() {
    let s = Server::livetv(&[
        ("SWIFTLY_FIXTURE_LIVETV", "guide-first"),
        ("SWIFTLY_FIXTURE_LIVETV_GUIDE_SECS", "2"),
    ]);
    let guide = format!("/LiveTv/Programs?channelIds={}", channel_id(101));
    assert_eq!(s.get("/LiveTv/Channels?userId=u1").status, 200);
    assert_eq!(s.get(&guide).status, 503);
    std::thread::sleep(Duration::from_millis(2200));
    assert_eq!(s.get(&guide).status, 200);
    assert_eq!(s.get("/fixture/livetv/fail-guide").status, 200);
    assert_eq!(s.get(&guide).status, 503, "again, when asked for");
}

/// The four stream kinds of a transport stream, by the stream types its program map names.
fn stream_types(ts: &[u8]) -> Vec<u8> {
    let map = ts
        .chunks(188)
        .find(|p| p[0] == 0x47 && (u16::from(p[1] & 0x1f) << 8 | u16::from(p[2])) == 0x1000)
        .expect("a program map");
    let table = &map[5 + usize::from(map[4])..];
    let end = 3 + (usize::from(table[1] & 0x0f) << 8 | usize::from(table[2])) - 4;
    let mut at = 12 + (usize::from(table[10] & 0x0f) << 8 | usize::from(table[11]));
    let mut kinds = Vec::new();
    while at + 5 <= end {
        kinds.push(table[at]);
        at += 5 + (usize::from(table[at + 3] & 0x0f) << 8 | usize::from(table[at + 4]));
    }
    kinds
}

fn first_segment(s: &Server, num: u32, opened: &str) -> Vec<u8> {
    let live = field(opened, "LiveStreamId");
    let base = format!("/videos/{}", guid(num));
    let list = s
        .get(&format!("{base}/live.m3u8?LiveStreamId={live}"))
        .text();
    let piece = list.lines().find(|l| l.contains(".ts")).expect("a piece");
    let piece = piece.split('?').next().unwrap();
    let got = s.get(&format!("{base}/{piece}"));
    assert_eq!(got.status, 200);
    got.body
}

#[test]
fn a_channel_has_two_sounds_and_a_subtitle_in_the_list_and_in_the_stream() {
    let s = Server::livetv(&[("SWIFTLY_FIXTURE_LIVETV_TRACKS", "1")]);
    let opened = s.open(102).text();
    for want in [
        r#""Type":"Video","AspectRatio":"16:9","Index":0"#,
        r#""DisplayTitle":"Deutsch - AAC - stereo""#,
        r#""DisplayTitle":"English - AAC - stereo""#,
        r#""Codec":"DVBSUB""#,
        r#""DefaultAudioStreamIndex":1"#,
    ] {
        assert!(opened.contains(want), "{want} in {opened}");
    }
    assert_eq!(opened.matches(r#""Type":"Audio""#).count(), 2);
    // H.264, twice AAC, private data (the DVB subtitle).
    let kinds = stream_types(&first_segment(&s, 102, &opened));
    assert_eq!(kinds, [0x1b, 0x0f, 0x0f, 0x06]);
    // The other channels stay as they were.
    let plain = s.open(103).text();
    assert_eq!(plain.matches(r#""Type":"Audio""#).count(), 1);
    assert_eq!(stream_types(&first_segment(&s, 103, &plain)), [0x1b, 0x0f]);
    // Plex names the same tracks under its own ids.
    let tuned = s
        .call("POST", "/livetv/dvrs/2/channels/102.emu/tune", "")
        .text();
    for want in [
        r#""id":"24","index":1"#,
        r#""id":"25","index":2"#,
        r#""streamType":3"#,
    ] {
        assert!(tuned.contains(want), "{want} in {tuned}");
    }
}

#[test]
fn a_channel_sends_six_sound_channels() {
    let s = Server::livetv(&[("SWIFTLY_FIXTURE_LIVETV_51", "1")]);
    let opened = s.open(101).text();
    assert!(opened.contains(r#""ChannelLayout":"5.1""#) && opened.contains(r#""Channels":6"#));
    assert!(opened.contains("TranscodingMaxAudioChannels=6"));
    let ts = first_segment(&s, 101, &opened);
    // The first ADTS header: three bits of channel configuration.
    let at = ts
        .windows(4)
        .position(|w| w[0] == 0xff && w[1] == 0xf1 && w[2] & 0xc0 == 0x40)
        .expect("a sound frame");
    assert_eq!((ts[at + 2] & 1) << 2 | ts[at + 3] >> 6, 6);
    assert!(s.open(102).text().contains(r#""Channels":2"#));
}
