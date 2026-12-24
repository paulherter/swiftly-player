//! Pieces of the Downloads page that follow `Sources/Shared/DownloadsView.swift`: the progress ring (`DownloadRing`), the
//! thin progress bar (`SwiftlyProgress`, `.row`), the sub line of a row and the page frame. Own copies,
//! so `forms.rs` stays with the Settings helper.

use crate::browse::wide;
use crate::forms::{self, Fm};
use crate::home::{ins, rgba};
use swiftly_design::tokens_generated::color;
use swiftly_downloads::{DownloadItem, DownloadQuality, DownloadRules, DownloadState};
use swiftly_layout::{Align, Alignment, Axis};
use swiftly_render::Color;
use swiftly_ui::a11y::{A11yNode, Role};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Cx, Env, Node, Paint, feel};
use swiftly_vm::RowState;

/// The decimal separator of the interface language for sizes ("2,1 GB" or "2.1 GB"), by the core's rule.
pub fn sep() -> &'static str {
    swiftly_vm::decimal_separator(swiftly_l10n::current_locale().language())
}

/// A text style of `size` and `weight`.
pub fn st(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// The mass of the ring (`DownloadRing.mass`).
pub const RING: f32 = 28.0;
/// Hit area of the ring.
pub const RING_HIT: f32 = 44.0;

/// Tooltip and accessibility label of the ring (`DownloadRing.help`).
pub fn ring_label(state: Option<RowState>) -> &'static str {
    match state {
        None => swiftly_l10n::tr("Laden"),
        Some(RowState::Waiting) => swiftly_l10n::tr("Wartet"),
        Some(RowState::Loading) => swiftly_l10n::tr("L\u{00E4}dt, anhalten"),
        Some(RowState::Paused) => swiftly_l10n::tr("Angehalten, fortsetzen"),
        Some(RowState::Done) => swiftly_l10n::tr("Auf diesem PC"),
        Some(RowState::Failed) => swiftly_l10n::tr("Fehlgeschlagen, erneut versuchen"),
    }
}

/// A shape in the 100-unit space of the ring, drawn where its points say. (Centred on its own bounds, as a symbol is, a part
/// of the circle left the track it runs on.)
fn polygon(cx: &Cx, d: &str, pt: f32, tint: Color) -> Node {
    let px = (pt * 3.0).ceil() as u32;
    // Each shape is put into the image page once and kept with the icons. A loading row draws its ring anew at every step:
    // adding it every time filled the page within a minute, and from then on every new cover and icon stayed away.
    let name = (format!("ring:{d}"), px);
    let known = cx.icon_cache.borrow().get(&name).copied().flatten();
    let shape = known.or_else(|| {
        let id = cx.add_image(px, px, &swiftly_ui::icons::rasterize(d, px, false))?;
        cx.icon_cache.borrow_mut().insert(name, Some(id));
        Some(id)
    });
    match shape {
        Some(id) => {
            let mut node = Node::image(id, pt, pt, 0.0);
            for p in &mut node.paint {
                if let Paint::Image { tint: t, .. } = p {
                    *t = tint;
                }
            }
            node
        }
        None => Node::fixed(pt, pt),
    }
}

/// The dashed circle of a waiting row (`StrokeStyle(lineWidth: 2, dash: [3, 4])`): dashes 3 pt long, 4 pt apart on the
/// circle through the middle of the 2 pt stroke, starting at 3 o'clock.
fn dashed(cx: &Cx, tint: Color, pt: f32) -> Node {
    let k = 100.0 / pt;
    let r = pt / 2.0 - 1.0;
    let (r_mid, half) = (r * k, k);
    let (period, dash) = (7.0 / r, 3.0 / r);
    let at = |rad: f32, t: f32| (50.0 + rad * t.cos(), 50.0 + rad * t.sin());
    let mut d = String::new();
    let mut a = 0.0_f32;
    while a < std::f32::consts::TAU - 0.01 {
        let end = (a + dash).min(std::f32::consts::TAU);
        let steps = 6;
        for i in 0..=steps {
            let (x, y) = at(r_mid + half, a + (end - a) * i as f32 / steps as f32);
            d.push_str(&format!(
                "{} {x:.2} {y:.2} ",
                if i == 0 { "M" } else { "L" }
            ));
        }
        for i in (0..=steps).rev() {
            let (x, y) = at(r_mid - half, a + (end - a) * i as f32 / steps as f32);
            d.push_str(&format!("L {x:.2} {y:.2} "));
        }
        d.push_str("Z ");
        a += period;
    }
    polygon(cx, &d, pt, tint)
}

/// `DownloadRing.arc`: `trim(from: 0, to: max(0.02, share))`, 2 pt wide with round caps, from 12 o'clock clockwise,
/// drawn on the track's centre line (the 100-unit template space is `pt` wide).
fn arc(cx: &Cx, share: f32, tint: Color, pt: f32) -> Node {
    arc_wide(cx, share, tint, pt, 2.0)
}

/// [`arc`] with the line `width` in points (the server page's rings are 10).
pub(crate) fn arc_wide(cx: &Cx, share: f32, tint: Color, pt: f32, width: f32) -> Node {
    polygon(cx, &arc_path(share, pt, width), pt, tint)
}

/// The share a ring draws for `share`: one of 120 steps (0.7 pt of the arc), so its shapes stay few.
pub fn ring_step(share: f32) -> f32 {
    (share.clamp(0.0, 1.0) * 120.0).round() / 120.0
}

fn arc_path(share: f32, pt: f32, width: f32) -> String {
    let k = 100.0 / pt;
    let share = ring_step(share).max(0.02);
    let (outer, inner, mid, cap) = (
        50.0,
        50.0 - width * k,
        50.0 - width * k / 2.0,
        width * k / 2.0,
    );
    let end = share * std::f32::consts::TAU;
    let at = |r: f32, t: f32| (50.0 + r * t.sin(), 50.0 - r * t.cos());
    let n = ((48.0 * share) as usize).max(4);
    let mut d = String::new();
    for i in 0..=n {
        let (x, y) = at(outer, end * i as f32 / n as f32);
        d.push_str(&format!(
            "{} {x:.2} {y:.2} ",
            if i == 0 { "M" } else { "L" }
        ));
    }
    for i in (0..=n).rev() {
        let (x, y) = at(inner, end * i as f32 / n as f32);
        d.push_str(&format!("L {x:.2} {y:.2} "));
    }
    d.push_str("Z ");
    for t in [0.0, end] {
        let (cx0, cy0) = at(mid, t);
        for i in 0..16 {
            let a = std::f32::consts::TAU * i as f32 / 16.0;
            d.push_str(&format!(
                "{} {:.2} {:.2} ",
                if i == 0 { "M" } else { "L" },
                cx0 + cap * a.sin(),
                cy0 - cap * a.cos()
            ));
        }
        d.push_str("Z ");
    }
    d
}

/// The exclamation mark of a failed row: a bar and a dot, 12 pt tall.
fn exclamation(c: Color) -> Node {
    Node::vstack(
        Align::Center,
        Some(1.8),
        vec![
            Node::rect(c, 0.9).frame(Some(1.9), Some(6.6), Alignment::CENTER),
            Node::rect(c, 1.1).frame(Some(2.2), Some(2.2), Alignment::CENTER),
        ],
    )
}

fn circle(c: Color, width: f32, mass: f32) -> Node {
    Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), mass / 2.0)
        .paint(Paint::Stroke {
            color: c,
            width,
            radius: mass / 2.0,
        })
        .frame(Some(mass), Some(mass), Alignment::CENTER)
}

/// The drawing of [`ring`] alone, `mass` points wide (`DownloadRing.mass`: the "Laden" field of a title page draws it at the
/// size of its glyph). The glyphs inside keep their size.
pub(crate) fn ring_face(
    cx: &Cx,
    icons: &Icons,
    state: Option<RowState>,
    share: f32,
    mass: f32,
) -> Node {
    let quiet = color(color::TEXT_TERTIARY);
    let track = rgba(color::TEXT_PRIMARY, 0.3);
    let glyph = |name: &str, size: f32, c: Color| icons.node(name, size, false, c);
    match state {
        None => circle(color(color::TEXT_SECONDARY), 1.5, mass).overlay(
            icons.node("arrow-down", 13.0, true, color(color::TEXT_PRIMARY)),
            Alignment::CENTER,
        ),
        Some(RowState::Waiting) => {
            dashed(cx, quiet, mass).overlay(glyph("pause.fill", 11.0, quiet), Alignment::CENTER)
        }
        Some(RowState::Loading) => circle(track, 2.0, mass)
            .overlay(
                arc(cx, share, color(crate::look_glow::accent()), mass),
                Alignment::CENTER,
            )
            .overlay(
                Node::rect(color(crate::look_glow::accent()), 1.5).frame(
                    Some(mass * 0.32),
                    Some(mass * 0.32),
                    Alignment::CENTER,
                ),
                Alignment::CENTER,
            ),
        Some(RowState::Paused) => circle(track, 2.0, mass)
            .overlay(
                arc(cx, share, color(color::TEXT_SECONDARY), mass),
                Alignment::CENTER,
            )
            .overlay(
                glyph("play.fill", 11.0, color(color::TEXT_PRIMARY)),
                Alignment::CENTER,
            ),
        // An arrow, not a check: the check means "watched".
        Some(RowState::Done) => Node::rect(color(crate::look_glow::accent()), mass / 2.0)
            .frame(Some(mass), Some(mass), Alignment::CENTER)
            .overlay(
                icons.node("arrow-down", 13.0, true, color(color::SURFACE_BASE)),
                Alignment::CENTER,
            ),
        Some(RowState::Failed) => circle(color(color::STATE_ERROR), 2.0, mass)
            .overlay(exclamation(color(color::STATE_ERROR)), Alignment::CENTER),
    }
}

/// `DownloadRing`: one icon, six states (`None` is a title that is not downloaded). 28 pt in a 44 pt hit area, tooltip and screen reader label from [`ring_label`]. `share` is what the arc shows, on its way
/// to the estimate.
#[allow(clippy::too_many_arguments)]
pub fn ring(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    state: Option<RowState>,
    share: f32,
    key: &str,
    reveal: bool,
) -> Node {
    let label = ring_label(state);
    // The face is keyed by its state: a new state is a new node, and with `reveal` it comes in (opacity and scale 0.8
    // to 1 over `Theme.reveal`, 0.28 s ease in/out; there is no move transition in the engine).
    let mut face = ring_face(cx, icons, state, share, RING)
        .frame(Some(RING), Some(RING), Alignment::CENTER)
        .key(format!("face:{key}:{label}").as_str());
    if reveal {
        face = face.appear_from(0.8, 0.0).opacity(1.0, feel::reveal());
    }
    let hit = face
        .frame(Some(RING_HIT), Some(RING_HIT), Alignment::CENTER)
        .tooltip(label)
        .a11y(A11yNode::new("", Role::Button, label));
    forms::tappable(hit, f, key, RING_HIT / 2.0).hover_grow()
}

/// The thin bar under a row's lines (`SwiftlyProgress`, `.row`): 4 pt, the quiet track, the fill in the accent.
pub fn bar(share: f32, w: f32) -> Node {
    let fill = Node::rect(color(crate::look_glow::accent()), 2.0).frame(
        Some((w * share.clamp(0.0, 1.0)).max(0.0)),
        Some(4.0),
        Alignment::LEADING,
    );
    fill.frame(Some(w), Some(4.0), Alignment::LEADING)
        .background(
            Node::rect(rgba(color::TEXT_PRIMARY, 0.14), 2.0),
            Alignment::CENTER,
        )
}

/// The text of a runtime: "2 Std. 8 Min." or "94 Min.".
pub fn runtime_text(seconds: f64) -> String {
    let m = (seconds / 60.0).round() as i64;
    if m >= 60 {
        swiftly_l10n::t_args("%lld Std. %lld Min.", &[(m / 60).into(), (m % 60).into()])
    } else {
        swiftly_l10n::t_args("%lld Min.", &[m.into()])
    }
}

/// The second line of a row (`DownloadRow.subline`) for a stored title; `loaded` is the shown (estimated) byte count.
pub fn subline(i: &DownloadItem, loaded: i64) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let (Some(s), Some(e)) = (i.season, i.episode) {
        parts.push(swiftly_l10n::t_args(
            "S%lld \u{00B7} F%lld",
            &[s.into(), e.into()],
        ));
    } else if let Some(t) = i.runtime_ticks.filter(|t| *t > 0) {
        parts.push(runtime_text(t as f64 / 10_000_000.0));
    }
    let level = i.guete().name().map(str::to_owned);
    match i.state {
        DownloadState::Loads => {
            let (done, total) = DownloadRules::progress(loaded, i.bytes, sep());
            parts = vec![swiftly_l10n::t_args(
                "%@ von %@",
                &[
                    done.into(),
                    format!("{}{total}", if i.streamed() { "\u{2248} " } else { "" }).into(),
                ],
            )];
        }
        DownloadState::Waits => {
            parts.push(swiftly_l10n::tr("wartet").to_owned());
            parts.extend(level.filter(|_| i.converted()));
        }
        DownloadState::Halted => {
            parts.push(swiftly_l10n::tr("angehalten").to_owned());
            parts.extend(level.filter(|_| i.converted()));
        }
        DownloadState::Error => {
            parts = vec![i.reason.as_deref().map_or_else(
                || swiftly_l10n::tr("Fehlgeschlagen").to_owned(),
                swiftly_l10n::t,
            )]
        }
        DownloadState::Done => {
            parts.push(DownloadRules::size(i.bytes, sep()));
            if let (true, Some(n)) = (i.converted(), level) {
                parts.push(n);
            } else if let Some(c) = &i.container {
                parts.push(c.to_uppercase());
            }
            if !i.still_on_the_server {
                parts.push(swiftly_l10n::tr("nicht mehr auf dem Server").to_owned());
            }
        }
    }
    parts.join(" \u{00B7} ")
}

/// The second line of a series row: "3 Folgen \u{00B7} 2,7 GB \u{00B7} 720p".
pub fn group_subline(episodes: &[&DownloadItem]) -> String {
    let bytes: i64 = episodes.iter().map(|e| e.bytes).sum();
    let levels: Vec<DownloadQuality> = episodes.iter().map(|e| e.guete()).collect();
    let mut s = format!(
        "{} \u{00B7} {}",
        swiftly_l10n::plural("%lld Folgen", episodes.len() as i64, &[]),
        DownloadRules::size(bytes, sep())
    );
    if let Some(n) = DownloadQuality::common(&levels).and_then(DownloadQuality::name) {
        s.push_str(" \u{00B7} ");
        s.push_str(n);
    }
    s
}

/// The Mac page frame (`MacDownloads.body`): the column over the whole width between margins of `edge`, as
/// on every other page (`DownloadsView.list`: "Full width, like every other page"), 48 below, the header
/// row (title, spacer, buttons) at its top. `overlay` covers all.
pub fn mac_page(env: &Env, edge: f32, head: Node, body: Vec<Node>, overlay: Option<Node>) -> Node {
    let ground = color(color::SURFACE_BASE);
    mac_page_on(ground, env, edge, head, body, overlay)
}

/// [`mac_page`] on a ground of its own; a column of another page has none (what lies there shows through).
pub fn mac_page_on(
    ground: Color,
    env: &Env,
    edge: f32,
    head: Node,
    body: Vec<Node>,
    overlay: Option<Node>,
) -> Node {
    use crate::home::fill_frame;
    let mut column = vec![head];
    column.extend(body);
    let col = Node::vstack(Align::Start, Some(0.0), column)
        .padding(ins(0.0, edge, 48.0, edge))
        .frame(Some(env.size.w), None, Alignment::TOP_LEADING);
    let col = wide(col, Alignment::TOP_LEADING).flex_frame(swiftly_layout::FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(Alignment::TOP_LEADING),
        ..swiftly_layout::FlexFrame::default()
    });
    let scroll = Node::scroll(Axis::Vertical, None, col).key("form-scroll");
    let p = fill_frame(scroll, Alignment::TOP_LEADING)
        .background(Node::rect(ground, 0.0), Alignment::CENTER);
    let p = fill_frame(p, Alignment::TOP_LEADING);
    crate::desk::over(p, overlay, Alignment::TOP_LEADING)
}

#[cfg(test)]
mod ring_room_tests {
    use super::*;

    /// The arc runs on its track: every point of it lies in the ring's 2 pt, whatever the share. It was centred on its own
    /// bounds and hung beside the ring until the circle was full.
    #[test]
    fn the_arc_lies_on_its_track() {
        let px = 84_u32;
        let k = px as f32 / RING;
        for share in [0.1, 0.25, 0.4, 0.6, 0.9] {
            let shape = swiftly_ui::icons::rasterize(&arc_path(share, RING, 2.0), px, false);
            for (i, p) in shape.as_chunks::<4>().0.iter().enumerate() {
                if p[3] < 128 {
                    continue;
                }
                let (x, y) = (i as f32 % px as f32, (i as u32 / px) as f32);
                let c = px as f32 / 2.0;
                let r = (x + 0.5 - c).hypot(y + 0.5 - c) / k;
                assert!(
                    (RING / 2.0 - 2.4..=RING / 2.0 + 0.4).contains(&r),
                    "{share}: a point of the arc lies {r} from the middle"
                );
            }
        }
    }

    /// A download that runs for minutes draws thousands of rings; they are the same few shapes, so they take the room of
    /// those shapes and no more.
    #[test]
    fn a_long_download_does_not_fill_the_image_page() {
        let cx = Cx::deterministic();
        let load = || {
            for n in 0..=600 {
                let _ = arc(&cx, n as f32 / 600.0, Color::WHITE, RING);
                let _ = dashed(&cx, Color::WHITE, RING);
            }
            cx.images.borrow().cursor()
        };
        let once = load();
        assert_eq!(load(), once, "the second download takes new room");
        assert!(once.1 < 512, "121 rings of 78 px need five rows: {once:?}");
    }
}

#[cfg(test)]
mod runtime_text_tests {
    use super::runtime_text;

    fn in_language(tag: &str, f: impl FnOnce() -> String) -> String {
        swiftly_l10n::set_thread_locale(Some(swiftly_l10n::Locale::parse(tag)));
        let out = f();
        swiftly_l10n::set_thread_locale(None);
        out
    }

    #[test]
    fn runtime_is_worded_in_the_app_language() {
        assert_eq!(
            in_language("en", || runtime_text(94.0 * 60.0)),
            "1 h 34 min"
        );
        assert_eq!(in_language("en", || runtime_text(45.0 * 60.0)), "45 min");
        assert_eq!(
            in_language("de", || runtime_text(94.0 * 60.0)),
            "1 Std. 34 Min."
        );
    }

    #[test]
    fn english_desktop_sources_have_no_german_time_abbreviations() {
        for file in ["player_screen.rs", "downloads_widgets.rs"] {
            let src = std::fs::read_to_string(format!("{}/src/{file}", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
            let end = src.find("#[cfg(test)]").unwrap_or(src.len());
            for (n, line) in src[..end].lines().enumerate() {
                let code = line.trim_start();
                if code.starts_with("//") {
                    continue;
                }
                // A catalog key passed to `t_args`/`tr` is fine; a `format!` with the German word is not.
                assert!(
                    !(code.contains("format!")
                        && (code.contains(" Min.") || code.contains(" Std."))),
                    "{file}:{}: German time abbreviation in format!: {line}",
                    n + 1
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A download's size is written with the decimal separator of the interface language.
    #[test]
    fn sizes_follow_the_interface_language() {
        let size = |tag: &str| {
            swiftly_l10n::set_thread_locale(swiftly_l10n::Locale::try_parse(tag));
            let s = DownloadRules::size(2_700_000_000, sep());
            swiftly_l10n::set_thread_locale(None);
            s
        };
        assert_eq!(size("de"), "2,7 GB");
        assert_eq!(size("en"), "2.7 GB");
    }
}
