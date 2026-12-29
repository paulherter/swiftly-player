//! The look's glow (`LookGlowLayer`, `.lookGlow()`; `Sources/Shared/LookStore.swift:286-345`): one tone at the top of
//! Start, the library, the Merkliste, search and playlists, drawn as an elliptical gradient behind the page that goes up
//! with the scroll. Nothing at all while the glow is off, which is the original look's default.
//!
//! The look itself (what is shown, who may wear it) is the core's `LookStore` over the settings file; the suite reads it
//! into [`set`] every few hundred milliseconds, the pages read [`current`] and build the glow from it.

use std::cell::Cell;
use swiftly_layout::Alignment;
use swiftly_motion::catalogue::Id;
use swiftly_render::Color;
use swiftly_settings::KeyValueStore;
use swiftly_support::look::LookAccent;
use swiftly_support::look_store::LookStore;
use swiftly_support::support::SupportStore;
use swiftly_ui::{Motion, Node, Paint, feel};

/// What a page needs to draw the glow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Glow {
    /// The one tone, `0xRRGGBB`.
    pub tone: u32,
    /// The faint second tone of a look with a gradient mark.
    pub tint: Option<u32>,
    /// Opacity at the centre in thousandths (soft 200, bright 320); 0 = no glow.
    pub strength: u16,
    /// "Dynamisch" (the default): no tone of its own, the page's first picture gives it (`content_glow`, which sets it too).
    pub dynamic: bool,
}

impl Glow {
    /// Whether anything is drawn.
    pub fn visible(self) -> bool {
        self.strength > 0
    }
}

thread_local! {
    static SNOW: Cell<bool> = const { Cell::new(false) };
    static CURRENT: Cell<Glow> = const { Cell::new(Glow { tone: 0, tint: None, strength: 0, dynamic: false }) };
}

/// Sets the glow the pages draw.
pub fn set(glow: Glow) {
    CURRENT.with(|c| c.set(glow));
}

thread_local! {
    /// The look's accent as `0xRRGGBB` and the one it comes from while it changes; today's turquoise until a look says
    /// otherwise.
    static ACCENT: Cell<(u32, u32)> = const { Cell::new((0x50D5DA, 0x50D5DA)) };
    /// The accent whose dark ink and warning colour the app draws with.
    static WORN: Cell<LookAccent> = const { Cell::new(LookAccent::TEAL) };
    /// Whether a look was taken before: the first one is simply there when the app starts.
    static APPLIED: Cell<bool> = const { Cell::new(false) };
    /// The glow drawn last and the one before it: the old one fades out under the new one.
    static DRAWN: Cell<[Option<Glow>; 2]> = const { Cell::new([None, None]) };
}

/// The accent as it shows now, `0xRRGGBB`: on the way from the old look's to the new one's while a look changes.
fn shown_accent() -> u32 {
    let (from, to) = ACCENT.with(Cell::get);
    let share = swiftly_ui::recolour_share();
    let ch = |shift: u32| {
        let at = |hex: u32| ((hex >> shift) & 0xFF) as f32;
        ((at(from) + (at(to) - at(from)) * share).round() as u32) << shift
    };
    if from == to {
        to
    } else {
        ch(16) | ch(8) | ch(0)
    }
}

/// The accent the app draws buttons, selection, progress and links with (`Theme.accent`): the look's own, or the turquoise
/// of the original look. Every screen reads it when it builds, and a change ([`apply`], [`set_accent`]) makes them build
/// again.
pub fn accent() -> swiftly_design::types::Colour {
    opaque(shown_accent())
}

/// Words and glyphs on a surface in the accent or in white (`Theme.onAccent`).
pub(crate) fn on_accent() -> swiftly_design::types::Colour {
    opaque(WORN.with(Cell::get).on.hex)
}

/// The warning colour (`Theme.warning`): the app's own, amber where the accent itself is orange.
pub(crate) fn warning() -> swiftly_design::types::Colour {
    WORN.with(Cell::get).warning.map_or(
        swiftly_design::tokens_generated::color::STATE_WARNING,
        |c| opaque(c.hex),
    )
}

fn opaque(hex: u32) -> swiftly_design::types::Colour {
    let ch = |shift: u32| ((hex >> shift) & 0xFF) as f32 / 255.0;
    swiftly_design::types::Colour {
        r: ch(16),
        g: ch(8),
        b: ch(0),
        a: 1.0,
        rgba8: (hex << 8) | 0xFF,
    }
}

/// Sets the accent at once; every screen builds again on its next frame when it changed.
pub fn set_accent(hex: u32) {
    if ACCENT.with(|c| c.replace((hex, hex))) != (hex, hex) {
        swiftly_ui::bump_theme();
    }
}

/// Takes the glow and the accent of a look store as they show now (the saved look, or the one being tried on). A look
/// that replaces another one comes in one run (`Motion.recolor`).
pub fn apply<S: KeyValueStore>(look: &LookStore<S>) {
    let enabled = snow_for(look, crate::looks_panel::now_seconds());
    SNOW.with(|s| s.set(enabled));
    let worn = look.selection().palette().accent;
    let (glow, hex) = (glow_of(look), worn.main.hex);
    WORN.with(|w| w.set(worn));
    let same = current() == glow && ACCENT.with(Cell::get).1 == hex;
    let first = !APPLIED.with(|a| a.replace(true));
    if first {
        set_accent(hex);
    } else if !same {
        ACCENT.with(|c| c.set((shown_accent(), hex)));
        swiftly_ui::recolour(feel::change());
    }
    set(glow);
}

/// Takes the glow and the accent of the saved look from `settings`.
pub fn apply_saved<S: KeyValueStore + Clone>(settings: S) {
    let supporter = SupportStore::new(settings.clone()).status().is_supporter();
    let mut look = LookStore::load(settings);
    let _ = look.set_supporter(supporter);
    let _ = look.end_season(
        crate::looks_panel::now_seconds(),
        swiftly_support::time::Calendar::UTC,
    );
    apply(&look);
}

fn snow_for<S: KeyValueStore>(look: &LookStore<S>, now: f64) -> bool {
    use swiftly_support::gift::{EffectContext, EffectPage, LookEffects, SeasonEffect};
    let worn = look.selection().look();
    LookEffects::kind(&worn) == Some(SeasonEffect::Snow)
        && LookEffects::bat_block(
            EffectPage::Home,
            &EffectContext {
                look: worn,
                now,
                switch_on: look.effects_on(),
                // Playback and accessibility are checked on each frame in Suite.
                playing: false,
                reduce_motion: false,
                foreground: true,
                low_power: false,
            },
            swiftly_support::time::Calendar::UTC,
        )
        .is_none()
}

/// Whether the look that is worn lets it snow now: Winter, in its season, with the switch on.
pub fn snow_enabled() -> bool {
    SNOW.with(Cell::get)
}

/// The glow the pages draw.
pub fn current() -> Glow {
    CURRENT.with(Cell::get)
}

/// The glow of what the app shows now: the saved look (or the one being tried on), worn only when the core's rules
/// allow it (a supporter, or the original and picked-up gifts).
pub fn read<S: KeyValueStore + Clone>(settings: S) -> Glow {
    let supporter = SupportStore::new(settings.clone()).status().is_supporter();
    let mut look = LookStore::load(settings);
    let _ = look.change(|s| s.set_supporter(supporter));
    glow_of(&look)
}

/// The glow of a look store as it shows now: the saved look, or the one being tried on.
pub fn glow_of<S: KeyValueStore>(look: &LookStore<S>) -> Glow {
    let palette = look.selection().palette();
    Glow {
        tone: palette.glow_color().hex,
        tint: palette.glow_tint().map(|c| c.hex),
        strength: (palette.glow.opacity() * 1000.0).round() as u16,
        dynamic: palette.glow == swiftly_support::look::LookGlow::Off,
    }
}

/// How far the page has scrolled as the glow counts it: only the first 300 points matter, by then it is gone.
pub fn scrolled(offset: f64) -> u16 {
    offset.clamp(0.0, 300.0).round() as u16
}

fn colour(hex: u32, alpha: f32) -> Color {
    let ch = |shift: u32| ((hex >> shift) & 0xFF) as f32 / 255.0;
    Color::new(ch(16), ch(8), ch(0), alpha)
}

/// A quarter of a phone's height, grown with the page: 211 pt on a 390 pt wide page (`max(width, 390) * 0.54`), never deeper
/// than 270 pt (`backdrop.glow-reach-tv`; `GlowArt.body`: grown with the width alone it ran 620 pt down an iPad).
pub fn reach(width: f32) -> f32 {
    (width.max(390.0) * 0.54).min(270.0)
}

/// Opacity at the centre of the glow of a page without a look colour (`glow.content`), in thousandths.
const CONTENT_STRENGTH: u16 = 260;
/// Saturation of that glow's tone (`backdrop.glow-content-saturation`).
const CONTENT_SATURATION: f32 = 0.55;

/// The glow of a page whose look gives no colour of its own ("Dynamisch"): the strongest hue of the page's first picture at
/// saturation 0.55 and brightness 1 (`ImageTone.glowTone`), at `glow.content`. `None` until the picture's tones are known.
pub fn content_glow(tones: &[f64]) -> Option<Glow> {
    let hue = (*tones.first()? as f32).rem_euclid(360.0) / 60.0;
    let (s, v) = (CONTENT_SATURATION, 1.0_f32);
    let (i, f) = (hue.floor(), hue - hue.floor());
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i as u32 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    let ch = |x: f32| (x * 255.0).round() as u32;
    Some(Glow {
        tone: (ch(r) << 16) | (ch(g) << 8) | ch(b),
        tint: None,
        strength: CONTENT_STRENGTH,
        dynamic: true,
    })
}

/// The glow behind a page `width` points wide that has scrolled `scrolled` points: lay it out as the background of the
/// scroll area, clipped to the column. The ellipse starts at the top centre with half axes 0.75 x width and `reach`
/// (the Mac's frame of 1.5 x width by 2 x reach with `endRadiusFraction` 0.5), the faint second tone at the top right
/// reaching 1.2 times further.
pub fn node(glow: Glow, width: f32, scrolled: u16) -> Node {
    let r = reach(width);
    // The node is as tall as the widest ellipse, the second tone's.
    let h = r * 1.2;
    let s = f32::from(glow.strength) / 1000.0;
    let mut n = Node::spacer().frame(Some(width), Some(h), Alignment::TOP_LEADING);
    if let Some(tint) = glow.tint {
        n = n.paint(Paint::Radial {
            center: [1.25, 0.0],
            radii: [0.9, 1.0],
            stops: vec![
                (0.0, colour(tint, s * 0.36)),
                (0.5, colour(tint, s * 0.16)),
                (1.0, colour(tint, 0.0)),
            ],
        });
    }
    n.paint(Paint::Radial {
        center: [0.5, 0.0],
        radii: [0.75, 1.0 / 1.2],
        stops: vec![
            (0.0, colour(glow.tone, s)),
            (0.35, colour(glow.tone, s * 0.62)),
            (0.7, colour(glow.tone, s * 0.22)),
            (1.0, colour(glow.tone, 0.0)),
        ],
    })
    .offset(0.0, -f32::from(scrolled), swiftly_ui::Motion::Instant)
}

thread_local! {
    /// The tones of Start's first picture (`StartGlow.image`): the pages that borrow Start's glow ("Dynamisch" look) read them.
    static START_TONES: std::cell::RefCell<Option<Vec<f64>>> = const { std::cell::RefCell::new(None) };
}

/// Start tells the other pages which tones its first picture has (`StartGlow.image`).
pub fn set_start_tones(tones: &[f64]) {
    START_TONES.with(|t| *t.borrow_mut() = Some(tones.to_vec()));
}

/// The tones Start last reported, if it has shown a picture yet.
pub fn start_tones() -> Option<Vec<f64>> {
    START_TONES.with(|t| t.borrow().clone())
}

/// The sign-in's glow (`.glow` of the login design): the accent as an ellipse at the top centre of a box 1.5 x the page
/// wide and 420 tall, shifted left by a quarter of the width, fading out over half of each axis. `strength` is the centre
/// opacity in thousandths (soft 200, bright 320).
pub fn login_node(width: f32, strength: u16) -> Node {
    let tone = accent().rgba8 >> 8;
    let s = f32::from(strength) / 1000.0;
    Node::spacer()
        .frame(Some(width * 1.5), Some(420.0), Alignment::TOP_LEADING)
        .paint(Paint::Radial {
            center: [0.5, 0.0],
            radii: [0.5, 0.5],
            stops: vec![
                (0.0, colour(tone, s)),
                (0.35, colour(tone, s * 0.62)),
                (0.7, colour(tone, s * 0.22)),
                (1.0, colour(tone, 0.0)),
            ],
        })
        .offset(-width * 0.25, 0.0, swiftly_ui::Motion::Instant)
}

/// What a page's chrome carries: the glow and how far the page has scrolled. The scroll counts only while a glow shows,
/// so a page without one is not rebuilt for every scrolled point.
pub fn bar_state(offset: f64) -> (Glow, u16) {
    bar_state_with(offset, None)
}

/// [`bar_state`] with the tones of the page's first picture: with the look set to "Dynamisch" the glow takes its colour from
/// them (`LookGlowLayer.normal`: `ContentGlow`); nothing until they are known.
pub fn bar_state_with(offset: f64, tones: Option<&[f64]>) -> (Glow, u16) {
    let mut glow = current();
    if glow.dynamic && !glow.visible() {
        glow = tones.and_then(content_glow).unwrap_or(glow);
    }
    (glow, if glow.visible() { scrolled(offset) } else { 0 })
}

/// The glow of a failed page (`SwiftlyPageBackdrop(.error)`): the same shape in the error colour at `glow.error` (0.2),
/// whatever the look.
pub fn error() -> Glow {
    Glow {
        tone: swiftly_design::tokens_generated::color::STATE_ERROR.rgba8 >> 8,
        tint: None,
        strength: 200,
        dynamic: false,
    }
}

/// How `glow` comes or goes while `now` is the page's glow: with the look (`Motion.recolor`), or in the slow wash of a
/// colour a picture gives and of the error (`SwiftlyMotion.crossfade`), which a page leaves with the standard motion.
fn wash(glow: Glow, now: Glow) -> Motion {
    let slow = now == error() || now.dynamic && glow.dynamic;
    if slow && !swiftly_ui::recolours() {
        feel::of(Id::Glow)
    } else {
        feel::change()
    }
}

/// `content` with the glow behind it, clipped to the column of `width` points. The glow fades in when its colour arrives
/// after the page and is at once there when the colour was seen before (`ContentGlow`); a new colour cross-fades with the
/// old one. The content stands at the same place of the tree with and without a glow, so it keeps its scroll.
pub fn behind(content: Node, state: (Glow, u16), width: f32) -> Node {
    let (glow, scrolled) = state;
    if width <= 0.0 {
        return content;
    }
    let mut back = Vec::new();
    if glow.visible() {
        let drawn = DRAWN.with(Cell::get);
        let known = drawn.contains(&Some(glow));
        let old = drawn.into_iter().flatten().find(|g| *g != glow);
        DRAWN.with(|d| d.set([Some(glow), old]));
        // The old one stays below at nothing, so it fades out where it is and not over the page.
        let layers = old
            .into_iter()
            .chain([glow])
            .map(|g| {
                let shown = if g == glow { 1.0 } else { 0.0 };
                Node::zstack(Alignment::TOP_LEADING, vec![node(g, width, scrolled)])
                    .appear_from(1.0, 0.0)
                    .opacity(shown, wash(g, glow))
                    .with_parent()
                    .key(format!("{:x}.{:x?}.{}", g.tone, g.tint, g.strength).as_str())
            })
            .collect();
        let mut layer = Node::zstack(Alignment::TOP_LEADING, layers)
            .exit_to(1.0, 0.0)
            .exit_with(feel::change())
            .opacity(1.0, wash(glow, glow))
            .with_parent()
            .key("glow");
        if !(glow.dynamic && known) {
            layer = layer.appear_from(1.0, 0.0);
        }
        back.push(layer);
    }
    content.background(
        Node::zstack(Alignment::TOP_LEADING, back).clipped(),
        Alignment::TOP_LEADING,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use swiftly_render::QuadKind;
    use swiftly_settings::{MemoryStore, StoreError, Value};
    use swiftly_support::look::{LookSelection, storage_key};
    use swiftly_support::support::{SupportStatus, SupportStore};
    use swiftly_ui::{Cx, Env, Idiom, Ui};

    #[derive(Clone, Default)]
    struct Mem(Arc<MemoryStore>);
    impl KeyValueStore for Mem {
        fn get(&self, key: &str) -> Option<Value> {
            self.0.get(key)
        }
        fn set(&self, key: &str, value: Value) -> Result<(), StoreError> {
            self.0.set(key, value)
        }
        fn remove(&self, key: &str) -> Result<(), StoreError> {
            self.0.remove(key)
        }
        fn keys(&self) -> Vec<String> {
            self.0.keys()
        }
    }

    fn store_with(look: &str, supporter: bool) -> Mem {
        store_glow(look, supporter, None)
    }

    fn store_glow(
        look: &str,
        supporter: bool,
        glow: Option<swiftly_support::look::LookGlow>,
    ) -> Mem {
        let m = Mem::default();
        let mut selection = LookSelection::of(look);
        selection.glow = glow;
        m.set(storage_key::SELECTION, Value::Data(selection.encoded()))
            .unwrap();
        if supporter {
            let _ = SupportStore::new(m.clone()).set_status(SupportStatus::Supporter {
                source: swiftly_support::support::Source::Key,
                since: None,
            });
        }
        m
    }

    #[test]
    fn winter_gift_requires_the_active_window_and_effects() {
        use swiftly_support::{look::Look, time::Calendar};
        let when = |day| Calendar::UTC.timestamp(2026, 12, day, 12, 0);
        let mut store = LookStore::load(Mem::default());
        assert!(!snow_for(&store, when(20)));
        store.claim(&Look::WINTER).unwrap().unwrap();
        assert!(!snow_for(&store, when(19)));
        assert!(snow_for(&store, when(20)));
        store.set_effects_on(false).unwrap();
        assert!(!snow_for(&store, when(20)));
    }

    #[test]
    fn no_glow_for_the_original_or_for_someone_who_may_not_wear_the_look() {
        assert!(
            !read(Mem::default()).visible(),
            "the original look has no glow"
        );
        assert!(
            !read(store_with("neonNight", false)).visible(),
            "a paid look needs a supporter"
        );
    }

    #[test]
    fn a_supporters_look_gives_its_tone_and_strength() {
        // the look's colour is the choice "Farbe" (one strength, 20 percent); "Dynamisch" is the default.
        let g = read(store_glow(
            "neonNight",
            true,
            Some(swiftly_support::look::LookGlow::Soft),
        ));
        assert!(g.visible() && g.strength == 200, "{g:?}");
        assert_ne!(g.tone, 0);
        assert!(
            !read(store_with("neonNight", true)).visible(),
            "default Dynamisch draws no look colour"
        );
    }

    /// `LookAccent` (Look.swift:34-93): the ink on the accent is the look's, the warning turns amber under an orange accent.
    #[test]
    fn the_ink_and_the_warning_follow_the_look() {
        use swiftly_design::tokens_generated::color;
        assert_eq!(on_accent().rgba8, color::TEXT_ON_ACCENT.rgba8);
        assert_eq!(warning().rgba8, color::STATE_WARNING.rgba8);
        apply_saved(store_with("ember", true));
        assert_eq!(on_accent().rgba8, 0x1A04_06FF);
        assert_eq!(warning().rgba8, 0xF2C1_4EFF);
    }

    fn quads(glow: Glow, scrolled: u16) -> Vec<swiftly_render::DrawQuad> {
        let mut env = Env::new(swiftly_layout::Size::new(900.0, 700.0), 1.0, Idiom::Desktop);
        env.reduce_motion = true;
        let mut u = Ui::new(
            move |_: &(), _: &Env, _: &Cx| {
                behind(
                    Node::spacer().frame(Some(680.0), Some(700.0), Alignment::TOP_LEADING),
                    (glow, scrolled),
                    680.0,
                )
            },
            (),
            env,
            Cx::deterministic(),
        );
        u.frame(100.0).quads().to_vec()
    }

    #[test]
    fn the_glow_is_radial_goes_up_with_the_scroll_and_is_absent_when_off() {
        let on = Glow {
            tone: 0x00D4FF,
            tint: Some(0xFF00AA),
            strength: 200,
            dynamic: false,
        };
        let q = quads(on, 0);
        let radial: Vec<_> = q.iter().filter(|q| q.kind == QuadKind::Radial).collect();
        assert!(radial.len() >= 4, "main tone and tint: {}", radial.len());
        assert!(
            radial.iter().all(|q| q.rect.y.abs() < 0.01),
            "starts at the top of the page"
        );
        let moved = quads(on, 100);
        let top = moved
            .iter()
            .filter(|q| q.kind == QuadKind::Radial)
            .map(|q| q.rect.y)
            .fold(f32::MAX, f32::min);
        assert!((top + 100.0).abs() < 0.01, "goes up by the scroll: {top}");
        assert!(
            quads(Glow::default(), 0)
                .iter()
                .all(|q| q.kind != QuadKind::Radial)
        );
        assert_eq!(scrolled(1000.0), 300);
        assert_eq!(
            bar_state(50.0),
            (current(), if current().visible() { 50 } else { 0 })
        );
    }

    /// A look that replaces another one runs to its accent; the first one of the app is simply there.
    #[test]
    fn a_new_look_runs_to_its_accent() {
        let mut u = Ui::new(
            |_: &(), _: &Env, _: &Cx| Node::fixed(1.0, 1.0),
            (),
            Env::new(swiftly_layout::Size::new(10.0, 10.0), 1.0, Idiom::Desktop),
            Cx::deterministic(),
        );
        let hex = || accent().rgba8 >> 8;
        apply(&LookStore::load(Mem::default()));
        let old = hex();
        assert!(!swiftly_ui::recolours(), "the first look is there at once");
        let mut look = LookStore::load(store_with("neonNight", true));
        let _ = look.change(|s| s.set_supporter(true));
        let new = look.selection().palette().accent.main.hex;
        assert_ne!(old, new);
        apply(&look);
        let _ = u.frame(0.0);
        assert_eq!(hex(), old, "it starts at the old one");
        let _ = u.frame(60.0);
        let half = hex();
        assert!(half != old && half != new, "on its way: {half:06x}");
        apply(&look);
        assert_eq!(hex(), half, "the same look again changes nothing");
        let mut now = 60.0;
        while swiftly_ui::recolours() {
            now += 16.0;
            assert!(now < 3000.0, "the run ends");
            let _ = u.frame(now);
        }
        assert_eq!(hex(), new);
    }

    /// The strongest glow drawn at each time: a page whose picture gives its colour late, then another colour.
    #[test]
    fn a_colour_that_comes_late_washes_in_and_a_known_one_is_there() {
        let page = |glow: Glow| {
            behind(
                Node::spacer().frame(Some(680.0), Some(700.0), Alignment::TOP_LEADING),
                (glow, 0),
                680.0,
            )
        };
        let ui = |glow: Glow| {
            Ui::new(
                move |g: &Glow, _: &Env, _: &Cx| page(*g),
                glow,
                Env::new(swiftly_layout::Size::new(900.0, 700.0), 1.0, Idiom::Desktop),
                Cx::deterministic(),
            )
        };
        let strength = |u: &mut Ui<Glow>, now: f64| {
            let list = u.frame(now);
            let radial = list.quads().iter().filter(|q| q.kind == QuadKind::Radial);
            radial.map(|q| q.opacity).fold(0.0_f32, f32::max)
        };
        let off = Glow::default();
        let red = content_glow(&[0.0]).expect("a tone");
        let mut first = ui(off);
        assert!(strength(&mut first, 0.0) < 0.001);
        first.set_parts(red);
        assert!(strength(&mut first, 16.0) < 0.1, "it comes slowly");
        let half = strength(&mut first, 316.0);
        assert!(half > 0.05 && half < 0.95, "{half}");
        assert!(strength(&mut first, 5000.0) > 0.99);
        // The second page knows the colour already.
        let mut second = ui(off);
        let _ = strength(&mut second, 0.0);
        second.set_parts(red);
        assert!(strength(&mut second, 16.0) > 0.99);
    }
}
