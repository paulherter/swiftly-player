//! Shared pieces of the Settings, Downloads and sign-in screens: the page frame with the back header, grouped cards,
//! rows (toggle, value, chevron), buttons, input fields and the profile signal. Sizes follow `SettingRows.swift`
//! (rows 52/60, icon 20 in a 26 column, card corner 16, hairline inset 54) and `ProfileRow` on touch (rows 60, title
//! 17 medium); differences per view are noted in the code.

use crate::browse::wide;
use crate::home::{Form, fill_frame, ins, rgba, text};
use std::cell::{Cell, RefCell};
use swiftly_design::tokens::touch;
use swiftly_design::tokens_generated::color;
use swiftly_design::tokens_generated::desktop as dsk;
use swiftly_layout::{Align, Alignment, Axis, EdgeInsets};
use swiftly_render::Color;
use swiftly_ui::components::{color, focus_id};
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, FocusLook, Motion, Node, Paint, Tones};

thread_local! {
    /// The page being built stands in the profile place: its titles sit closer to their cards (`PLACE_TITLE_BOTTOM`).
    static PLACE_BUILD: Cell<bool> = const { Cell::new(false) };
    static PROFILE: Cell<bool> = const { Cell::new(false) };
    /// What stands beside the page being built (see [`building_beside`]).
    static BESIDE: RefCell<Option<Beside>> = const { RefCell::new(None) };
    /// The desktop toolbar strength (0...`home::BAR_STEPS`) of the page being built: the screen sets it from its scroll
    /// offset before the view runs, [`settings_page`] reads it for the `StateBar`.
    static BAR: Cell<u8> = const { Cell::new(0) };
    /// The look's glow and how far the page has scrolled, for the pages that draw it (the profile): set like `BAR`.
    static GLOW: Cell<(crate::look_glow::Glow, u16)> = const {
        Cell::new((
            crate::look_glow::Glow { tone: 0, tint: None, strength: 0, dynamic: false },
            0,
        ))
    };
}

/// Sets the glow the next [`settings_page`] of the profile draws (see `GLOW`).
pub fn set_glow(state: (crate::look_glow::Glow, u16)) {
    GLOW.with(|g| g.set(state));
}

/// Sets the toolbar strength the next [`settings_page`] build draws (see `BAR`).
pub fn set_bar(strength: u8) {
    BAR.with(|b| b.set(strength));
}

/// The toolbar strength of a desktop page from its scroll `offset`: the small title fades in as the large one scrolls out.
pub fn bar_for(env: &Env, offset: f64) -> u8 {
    if env.idiom == swiftly_ui::Idiom::Desktop {
        crate::home::bar_strength(offset as f32, crate::home::BAR_SINCE, crate::home::BAR_SPAN)
    } else {
        0
    }
}

/// Called by the tab screens for every tap: the profile button raises the signal the app reads.
pub fn note_tap(a: &Action) {
    crate::desk::note_tap(a);
    if *a == Action::from("profile") {
        PROFILE.with(|p| p.set(true));
    }
}
/// Whether the profile button was tapped since the last call.
pub fn take_profile() -> bool {
    PROFILE.with(|p| p.replace(false))
}

fn style(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// Sizes of the form pages per layout.
#[derive(Clone, Copy)]
pub struct Fm {
    /// The layout.
    pub form: Form,
    /// Page edge.
    pub edge: f32,
    /// Widest column (cards, forms).
    pub col: f32,
    /// Row height without / with a second line.
    pub row: (f32, f32),
    /// Row title style, second line size, icon size.
    pub title: (f32, u16),
    /// Second line size.
    pub under: f32,
    /// Header height below the safe area.
    pub head: f32,
    /// The rows stand in the profile place (the Catalyst sheet).
    pub place: bool,
}

/// The sizes of `env`.
pub fn fm(env: &Env) -> Fm {
    match Form::of(env.idiom) {
        Form::Touch => Fm {
            form: Form::Touch,
            edge: touch::EDGE_SPACING,
            col: 560.0,
            row: (60.0, 60.0),
            title: (17.0, 500),
            under: 13.0,
            head: 56.0,
            place: false,
        },
        Form::Desktop => Fm {
            form: Form::Desktop,
            edge: dsk::SPACE_PAGE,
            col: 640.0,
            row: (52.0, 60.0),
            title: (15.0, 600),
            under: 13.0,
            head: 64.0,
            place: false,
        },
        Form::Tv => Fm {
            form: Form::Tv,
            edge: 80.0,
            col: 1100.0,
            row: (96.0, 112.0),
            title: (30.0, 600),
            under: 22.0,
            head: 120.0,
            place: false,
        },
    }
}

/// A tap target that is also a focus stop on tv.
pub fn tappable(n: Node, f: &Fm, key: &str, corner: f32) -> Node {
    let n = n.key(key).on_tap(Action::from(key));
    if f.form == Form::Tv {
        n.focusable(focus_id(key), Some(FocusLook::tile(corner)))
    } else {
        n
    }
}

/// [`tappable`] that is also a keyboard stop on the desktop (Tab, Shift-Tab, arrows, Return), as the Mac's button rows are.
/// The focus shows as a soft light edge (no magnifying: a Mac row does not grow), and only after the first key.
pub fn tappable_kb(n: Node, f: &Fm, key: &str, corner: f32) -> Node {
    let n = tappable(n, f, key, corner);
    if f.form != Form::Desktop {
        return n;
    }
    n.focusable(focus_id(key), Some(row_focus(corner)))
}

/// The soft light edge a focused row wears on the desktop.
pub(crate) fn row_focus(corner: f32) -> FocusLook {
    let mut look = FocusLook::tile(corner)
        .scaled(1.0)
        .with_glow(rgba(color::TEXT_PRIMARY, 0.5));
    look.shadow = None;
    look
}

/// What sits at the right end of a row.
// One value per row, built and consumed on the spot: boxing the large variant would only add an allocation.
#[allow(clippy::large_enum_variant)]
pub enum Trail {
    /// Nothing.
    None,
    /// The switch ([`toggle_switch_mac`]).
    Switch(bool),
    /// A value in quiet text.
    Value(String),
    /// A value and the chevron.
    ValueChevron(String),
    /// The chevron.
    Chevron,
    /// The check of the chosen entry.
    Check,
    /// The "opens outside" arrow (`external`, 14).
    External,
    /// A small quiet icon (`trailingSymbol`, 16: the sync mark of "Verbindung prüfen").
    Icon(&'static str),
    /// A value and the up-down chevron (`trailingSymbol: "chevron.up.chevron.down"`): a row that opens a menu box.
    ValueUpDown(String),
    /// Any view at the end of the row (`SwiftlyRow(...) { strip }`: the segmented strips of the subtitle page).
    Node(Node),
}

/// `ToggleSwitch` of the touch form.
pub fn toggle_switch(on: bool) -> Node {
    let knob = Node::rect(
        color(if on {
            color::SURFACE_BASE
        } else {
            color::TEXT_PRIMARY
        }),
        8.0,
    )
    .frame(Some(16.0), Some(16.0), Alignment::CENTER);
    let knob = knob.padding(ins(3.0, 3.0, 3.0, 3.0));
    let track = Node::rect(
        if on {
            color(crate::look_glow::accent())
        } else {
            rgba(color::TEXT_PRIMARY, 0.2)
        },
        11.0,
    );
    wide(
        knob,
        if on {
            Alignment::TRAILING
        } else {
            Alignment::LEADING
        },
    )
    .frame(Some(38.0), Some(22.0), Alignment::CENTER)
    .background(track, Alignment::CENTER)
}

/// Mac values of the settings family that no generated token carries yet (read from `Tokens.generated.swift` and the
/// package parts; the file and line stand beside each).
pub mod mac {
    /// `Size.switchWidth` / `switchHeight` (`Tokens.generated.swift`).
    pub const SWITCH: (f32, f32) = (51.0, 31.0);
    /// `Size.switchKnob`.
    pub const SWITCH_KNOB: f32 = 27.0;
    /// `SwiftlyTokens.Colors.controlSwitchOff` (white 16 %): the off track of the switch (`Tokens.generated.swift:57`).
    pub const SWITCH_OFF_ALPHA: f32 = 0.16;
    /// `SwiftlyTokens.Shadows.knob` (black 25 %, blur 6, y 2); SwiftUI's `.shadow(radius:)` is half the blur (`Switch.swift:77`).
    pub const KNOB_SHADOW: (f32, f32, f32) = (0.25, 3.0, 2.0);
    /// `Size.rowSettings`: the least height of a row on every page (`SwiftlyRowSize.platform` is `.phone` on Catalyst).
    pub const ROW_MIN_H: f32 = 52.0;
    /// `SwiftlyRowSize.mac` (`PartsTheme.rowHeightMac`): the least height of a row in a box at the click (`sheetRowSize`).
    pub const SHEET_ROW_MIN_H: f32 = 48.0;
    /// `Spacing.rowPadV` / `rowPadH` (`Tokens.generated.swift:134-135`).
    pub const ROW_PAD_V: f32 = 14.0;
    /// See [`ROW_PAD_V`].
    pub const ROW_PAD_H: f32 = 18.0;
    /// The icon column of a row (`PartsTheme.rowIconColumn`) and the gap after it (`Spacing.md`).
    pub const ICON_COLUMN: f32 = 26.0;
    /// See [`ICON_COLUMN`].
    pub const ROW_GAP: f32 = 12.0;
    /// Where the hairline between two rows starts: padding + icon column + gap (`SwiftlyRow.hairline`).
    pub const HAIRLINE_INSET: f32 = ROW_PAD_H + ICON_COLUMN + ROW_GAP;
    /// The group card's corner on every page (`SwiftlySettingGroup.radius(.pad)` = `Radius.group`, what the Mac app draws).
    pub const CARD_RADIUS: f32 = 22.0;
    /// `Theme.cornerCard` (`Radius.card`): the corner of a card that is a system list.
    pub const CARD_LISTED_RADIUS: f32 = swiftly_design::tokens_generated::touch::RADIUS_CARD;
    /// `Spacing.groupTop`: the gap above a group's title (above the card of an untitled group).
    pub const GROUP_TOP: f32 = 28.0;
    /// `Spacing.md`: the gap under a group's title.
    pub const TITLE_BOTTOM: f32 = 12.0;
    /// `Spacing.sm`: the gap above the footer line.
    pub const FOOTER_TOP: f32 = 8.0;
    // The tokens carry a tracking of 0.09 to 0.14 pt and Catalyst applies it to row titles and values (`.swiftlyText`): in Onest
    // a title or a value stands 2 to 4 pt narrower without it (reference is now Catalyst build 61: "Wiedergabe"-page labels
    // 1.5 to 4 pt, values 1 to 1.5 pt).
    /// `SwiftlyTokens.TypeScale.labelRowTitle` (15 / 600 / tracking 0.14).
    pub const TITLE: (f32, u16, f32) = (15.0, 600, 0.14);
    /// `captionSmall` (13 / 400 / tracking 0.09): a row's second line, a group's footer and a quiet note.
    pub const UNDER: (f32, u16, f32) = (13.0, 400, 0.09);
    /// `labelRow` (17 / 400): the value at the end of a row (the Catalyst app's rows are `.pad` rows, whose value token is
    /// `labelRow`, not the native Mac's `bodyDefault`; reference is now Catalyst build 61: "Original" is 61 pt wide).
    pub const VALUE: (f32, u16, f32) = (17.0, 400, 0.12);
    /// A group's title is indented by `rowPadH + xs` (`SwiftlySettingGroup`, `.pad` size): the row glyph's ink starts there.
    pub const TITLE_INSET: f32 = 22.0;
    /// `labelTile` (13 / 400 / tracking 0.11): a group's title.
    pub const GROUP_TITLE: (f32, u16, f32) = (13.0, 400, 0.11);
    /// `headingCategory` (17 / 600 / tracking 0.06): the small title in a page's top row.
    pub const HEAD_SMALL: (f32, u16, f32) = (17.0, 600, 0.06);
    /// `titleSubpage` (28 / 700 / tracking -0.4, line 32): the big title of a page below another one.
    pub const TITLE_SUBPAGE: (f32, u16, f32) = (28.0, 700, -0.4);
    /// `titleTab` (33 / 700 / tracking -0.48, line 38): the title of a root page and of a column.
    pub const TITLE_TAB: (f32, u16, f32) = (33.0, 700, -0.48);
    /// `labelChip` (15 / 400 / tracking 0.12): the word of a chip and the number beside a title.
    pub const CHIP: (f32, u16, f32) = (15.0, 400, 0.12);
    /// `labelPrimary` (17 / 600 / tracking 0.15): the word of the white button.
    pub const BUTTON_PRIMARY: (f32, u16, f32) = (17.0, 600, 0.15);
    /// `labelButton` (15 / 600 / tracking 0.14): the word of a grey button.
    pub const BUTTON: (f32, u16, f32) = (15.0, 600, 0.14);
    /// `Size.primaryHeight` and `Radius.button` of the white button.
    pub const PRIMARY: (f32, f32) = (52.0, 16.0);
    /// `Size.controlHeight` and `Radius.control` of a grey button.
    pub const SECONDARY: (f32, f32) = (44.0, 12.0);
    /// `PartsTheme.playGlyph` and `playGlyphGap`: the symbol of a button and the gap before its word.
    pub const BUTTON_GLYPH: (f32, f32) = (17.0, 8.0);
    /// The white fill of the primary button under the pointer (`PartsTheme.hoverFill`).
    pub const PRIMARY_LIT: f32 = 0.9;
    /// `labelField` (17 / 400 / tracking 0.02, line 21): the text of a field.
    pub const FIELD: (f32, u16, f32) = (17.0, 400, 0.02);
    /// `Size.field` and `Radius.field`.
    pub const FIELD_BOX: (f32, f32) = (52.0, 22.0);
    /// `Spacing.lg`, `PartsTheme.fieldIconGap` and `fieldIconColumn`: the air at a field's sides, the gap after its symbol
    /// and the column the symbol stands in.
    pub const FIELD_ROW: (f32, f32, f32) = (16.0, 12.0, 20.0);
    /// `Spacing.xl + Spacing.lg`: the page's bottom padding.
    pub const PAGE_BOTTOM: f32 = 40.0;
    /// `Radius.menuRow` (the strip) and `Radius.segmentInner` (the chosen cell).
    pub const SEGMENT_TRACK_RADIUS: f32 = 10.0;
    /// See [`SEGMENT_TRACK_RADIUS`].
    pub const SEGMENT_THUMB_RADIUS: f32 = 9.0;
    /// `headingSection` (20 / 600 / tracking -0.4): the title of a sheet.
    pub const SHEET_TITLE: (f32, u16, f32) = (20.0, 600, -0.4);
    /// `sheetNote` (12 / 400): the note under a sheet's title and a quiet sentence in a sheet.
    pub const SHEET_NOTE: (f32, u16, f32) = (12.0, 400, 0.0);
    /// `sheetGroup` (11 / 600 / tracking 1.54): the heading of a group in a sheet.
    pub const SHEET_GROUP: (f32, u16, f32) = (11.0, 600, 1.54);
    /// `Size.menuRow`: the least height of a row of a pick list.
    pub const MENU_ROW_H: f32 = 44.0;
    /// `Size.menuIconWidth`: the column of the symbol in front of such a row's words.
    pub const MENU_ICON: f32 = 20.0;
    /// `SwiftlyMenuMetric.rowRadius` (`Radius.menu` less the box's inset of 6): the corner of a row that is lit.
    pub const MENU_ROW_RADIUS: f32 = 14.0;

    /// A `TextStyle` from one of the (size, weight, tracking) triples above.
    pub fn style(t: (f32, u16, f32)) -> swiftly_design::TextStyle {
        swiftly_design::TextStyle {
            size: t.0,
            weight: t.1,
            tracking: t.2,
            uppercase: false,
        }
    }
}

/// The switch (`SwiftlySwitchGlyph`, `Switch.swift`; the Catalyst app is a `.phone` row like the iPad): capsule 51 x 31, off white
/// 16 %, on the accent; the knob is white, 27 wide, inset 2, with a soft shadow, and glides between the two ends with
/// `Motion.select` (no overshoot). A locked one (`enabled` off) has a quiet knob, and on it lies on the control surface.
pub fn toggle_switch_mac(on: bool, enabled: bool) -> Node {
    use swiftly_render::ShadowStyle;
    let (width, height) = mac::SWITCH;
    let radius = mac::SWITCH_KNOB / 2.0;
    let inset = (height - mac::SWITCH_KNOB) / 2.0;
    let (alpha, blur, dy) = mac::KNOB_SHADOW;
    let knob = Node::flexible()
        .paint(Paint::Shadow {
            style: ShadowStyle {
                color: Color::new(0.0, 0.0, 0.0, alpha),
                dx: 0.0,
                dy,
                blur,
                spread: 0.0,
            },
            radius,
        })
        .paint(Paint::Fill {
            color: if enabled {
                Color::WHITE
            } else {
                color(color::TEXT_TERTIARY)
            },
            radius,
        })
        .frame(
            Some(mac::SWITCH_KNOB),
            Some(mac::SWITCH_KNOB),
            Alignment::CENTER,
        )
        .padding(EdgeInsets::all(inset))
        .offset(
            if on { width - height } else { 0.0 },
            0.0,
            swiftly_ui::feel::select(),
        );
    let off = rgba(color::TEXT_PRIMARY, mac::SWITCH_OFF_ALPHA);
    let lit = color(if enabled {
        crate::look_glow::accent()
    } else {
        color::SURFACE_CONTROL
    });
    // The colour of the track goes with the knob.
    let track = Node::rect(off, height / 2.0)
        .toned(Tones::new(off, lit))
        .chosen(on, swiftly_ui::feel::select());
    knob.frame(Some(width), Some(height), Alignment::LEADING)
        .background(track, Alignment::CENTER)
}

/// The tv switch (`ToggleSwitch` with the settings look): 84 x 50 capsule, knob 42, inset 4.
pub fn toggle_switch_tv(on: bool) -> Node {
    let knob = Node::rect(
        color(if on {
            color::SURFACE_BASE
        } else {
            color::TEXT_PRIMARY
        }),
        21.0,
    )
    .frame(Some(42.0), Some(42.0), Alignment::CENTER);
    let knob = knob.padding(ins(0.0, 4.0, 0.0, 4.0));
    let track = Node::rect(
        if on {
            color(crate::look_glow::accent())
        } else {
            rgba(color::TEXT_PRIMARY, 0.2)
        },
        25.0,
    );
    wide(
        knob,
        if on {
            Alignment::TRAILING
        } else {
            Alignment::LEADING
        },
    )
    .frame(Some(84.0), Some(50.0), Alignment::CENTER)
    .background(track, Alignment::CENTER)
}

/// One row (`RowsBody`): icon, title, optional second line, trailing part. `enabled == false` dims it and drops the tap.
#[allow(clippy::too_many_arguments)]
pub fn row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
) -> Node {
    row_ex(
        cx, icons, f, key, symbol, title, under, trail, enabled, enabled,
    )
}

/// [`row`] as a keyboard stop on the desktop (the settings pages).
#[allow(clippy::too_many_arguments)]
pub fn row_kb(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
) -> Node {
    row_inner(
        cx, icons, f, key, symbol, title, under, trail, enabled, enabled, true, None, None,
    )
}

/// [`row`] with the dimming (`enabled`) apart from the tap (`act`): an info row (`ValueRow` without an action) is not
/// dimmed and has no hover.
#[allow(clippy::too_many_arguments)]
pub fn row_ex(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
    act: bool,
) -> Node {
    row_inner(
        cx, icons, f, key, symbol, title, under, trail, enabled, act, false, None, None,
    )
}

/// A row in the warning colour (symbol and title), a keyboard stop (`SwiftlyRow(.destructive)`): "Server neu starten" while
/// a restart waits.
#[allow(clippy::too_many_arguments)]
pub fn row_warning(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
) -> Node {
    row_inner(
        cx,
        icons,
        f,
        key,
        symbol,
        title,
        under,
        trail,
        true,
        true,
        true,
        Some(color::STATE_WARNING),
        None,
    )
}

/// A row whose second line says what went wrong, in the error colour; a click tries again.
#[allow(clippy::too_many_arguments)]
pub fn row_failed(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
) -> Node {
    let line = Some(color::STATE_ERROR);
    row_inner(
        cx, icons, f, key, symbol, title, under, trail, enabled, enabled, false, None, line,
    )
}

/// [`row_ex`] as a keyboard stop on the desktop (the settings pages).
#[allow(clippy::too_many_arguments)]
pub fn row_kb_ex(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
    act: bool,
) -> Node {
    row_inner(
        cx, icons, f, key, symbol, title, under, trail, enabled, act, true, None, None,
    )
}

#[allow(clippy::too_many_arguments)]
fn row_inner(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    under: Option<&str>,
    trail: Trail,
    enabled: bool,
    act: bool,
    kb: bool,
    tint: Option<swiftly_design::Colour>,
    under_tint: Option<swiftly_design::Colour>,
) -> Node {
    let mut right: Vec<Node> = Vec::new();
    // iPhone and iPad (`ValueRow`, `Shared/PlaybackSettingsView.swift`): value and chevron in the full font colour,
    // the second line 12; the Mac (`SettingRows.swift`) and the tv keep the quiet value.
    let touch = f.form == Form::Touch;
    // A locked Mac row (`SwiftlyRow`, dimmed: icon, title and value are the one quiet tone `look.under` = `textTertiary`, the
    // row itself is not faded; reference is now Catalyst build 61: "Zurücksetzen" text/icon peak 154 = 0x9A).
    let locked_mac = f.form == Form::Desktop && !enabled;
    let tone = if touch {
        color::TEXT_PRIMARY
    } else if locked_mac {
        color::TEXT_TERTIARY
    } else {
        color::TEXT_SECONDARY
    };
    // tvOS `SettingsRowsStyle`: title and value 30 medium, the value very quiet, the arrow 24 semibold.
    let tv = f.form == Form::Tv;
    // The Mac rows (`SwiftlyRow`): padding 18 / 14, minimum 52, hairline-inset 56, type with its tracking.
    let mac_row = f.form == Form::Desktop;
    let quiet = |s: &str| {
        if tv {
            text(
                cx,
                s,
                style(30.0, 500),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::End,
            )
        } else if mac_row {
            // The value keeps its own width (`.fixedSize()` in `SwiftlyRow`): the growing title never squeezes "Alle" to "Al\u{2026}"
            // (reference is now Catalyst build 61: the value is 27 pt wide).
            text(
                cx,
                s,
                mac::style(mac::VALUE),
                tone,
                Some(1),
                swiftly_text::Align::End,
            )
            .fixed_size(true, false)
        } else {
            text(
                cx,
                s,
                style(15.0, 400),
                tone,
                Some(1),
                swiftly_text::Align::End,
            )
        }
    };
    let tone = if tv { color::TEXT_TERTIARY } else { tone };
    match &trail {
        Trail::Switch(on) => right.push(if tv {
            toggle_switch_tv(*on)
        } else if f.form == Form::Desktop {
            toggle_switch_mac(*on, enabled)
        } else {
            toggle_switch(*on)
        }),
        Trail::Value(v) => right.push(quiet(v)),
        // The Mac's arrow is drawn in a font box a point wider than the ink: measured on the profile, the chevron
        // stands 1 pt left of ours and the value 2.5 pt (value gap 9.5, not 8).
        Trail::ValueChevron(v) => {
            right.push(quiet(v));
            let chevron = icons.node(
                "caret-right",
                if tv { 24.0 } else { 13.0 },
                true,
                color(tone),
            );
            right.push(if mac_row {
                chevron.padding(EdgeInsets {
                    top: 0.0,
                    leading: 1.5,
                    bottom: 0.0,
                    trailing: 1.0,
                })
            } else {
                chevron
            });
        }
        Trail::Chevron => {
            let chevron = icons.node(
                "caret-right",
                if tv { 24.0 } else { 13.0 },
                true,
                color(tone),
            );
            right.push(if mac_row {
                chevron.padding(EdgeInsets {
                    top: 0.0,
                    leading: 0.0,
                    bottom: 0.0,
                    trailing: 1.0,
                })
            } else {
                chevron
            });
        }
        Trail::Check => {
            right.push(icons.node("check", 17.0, true, color(crate::look_glow::accent())))
        }
        Trail::External => right.push(icons.node(
            "arrow-up-right",
            if mac_row { 13.0 } else { 14.0 },
            true,
            color(tone),
        )),
        // The refresh mark of the server row is the system's `arrow.clockwise` at 12 x 12 pt on the Catalyst picture
        // (reference is now Catalyst build 61: box 1220.5-1232.5 x 178-190, stroke 1.25): the 16 pt slot keeps its place,
        // the glyph is drawn at 12.5 pt (the .w28 weight scales with the size, 2.05 x 12.5 x 1.12 / 24 = 1.2 pt).
        Trail::Icon("arrow-clockwise") => right.push(
            icons
                .node("arrow-clockwise", 12.5, true, color(color::TEXT_SECONDARY))
                .frame(Some(16.0), Some(16.0), Alignment::CENTER),
        ),
        Trail::Icon(name) => right.push(icons.node(name, 16.0, true, color(color::TEXT_SECONDARY))),
        Trail::ValueUpDown(v) => {
            right.push(quiet(v));
            let updown = icons.node("caret-up-down", 13.0, true, color(tone));
            // reference is now Catalyst build 61: the mark ink 1222.5-1230.5 and the value ending 11.5 before it (value
            // "Eigener" 1151.5-1211.5), as the chevron of `ValueChevron` carries its own inset.
            right.push(if mac_row {
                updown.padding(EdgeInsets {
                    top: 0.0,
                    leading: 1.0,
                    bottom: 0.0,
                    trailing: 1.0,
                })
            } else {
                updown
            });
        }
        Trail::Node(n) => right.push(n.clone()),
        Trail::None => {}
    }
    // tv: symbol 40 in a 52 column (`TVSpec.rowSymbol`).
    // The Mac draws the 20 pt row symbol as a custom symbol on the title's font: its ink is 0.875 of the box
    // (measured on the Playback page: speaker 17.5 x 14.5 pt on the Mac against 20 x 17 here at 20).
    let sym: f32 = if tv {
        40.0
    } else if mac_row {
        17.5
    } else {
        20.0
    };
    // On touch the title and the second line wrap (no line limit in `RowsLayout`); the row grows past its minimum.
    // The Mac rows grow the same way (`SettingRows.swift:139`: vertical padding 8, minimum height 52 / 60).
    let grows = touch || f.form == Form::Desktop;
    let max_lines = if grows { None } else { Some(1) };
    let mut lines = vec![text(
        cx,
        title,
        if mac_row {
            mac::style(mac::TITLE)
        } else {
            style(f.title.0, if tv { 500 } else { f.title.1 })
        },
        if let Some(tint) = tint {
            tint
        } else if locked_mac {
            color::TEXT_TERTIARY
        } else {
            color::TEXT_PRIMARY
        },
        max_lines,
        swiftly_text::Align::Start,
    )];
    if let Some(u) = under {
        let size = if touch {
            12.0
        } else if tv {
            24.0
        } else {
            f.under
        };
        let under_line = text(
            cx,
            u,
            if mac_row {
                mac::style(mac::UNDER)
            } else {
                style(size, 400)
            },
            if let Some(tint) = under_tint {
                tint
            } else if tv {
                color::TEXT_SECONDARY
            } else {
                color::TEXT_TERTIARY
            },
            max_lines,
            swiftly_text::Align::Start,
        );
        lines.push(if mac_row {
            under_line.padding(EdgeInsets {
                top: 0.0,
                leading: 0.0,
                bottom: if f.place { 2.5 } else { -0.5 },
                trailing: 0.0,
            })
        } else {
            under_line
        });
    }
    let gap = if tv {
        28.0
    } else if mac_row {
        mac::ROW_GAP
    } else if f.form == Form::Touch {
        14.0
    } else {
        12.0
    };
    let tint = color(if let Some(tint) = tint {
        tint
    } else if locked_mac {
        color::TEXT_TERTIARY
    } else {
        color::TEXT_PRIMARY
    });
    // The system symbols the Catalyst rows draw wider than the 17.5 box (`sf-*` in `design/icons/mapping.json`: `forward`,
    // `rectangle.dashed`, `photo`, `rectangle.landscape.rotate`) are drawn on a 26 pt raster and stand centred on the slot.
    let symbol_node = if symbol.starts_with("sf-") {
        icons.node(symbol, SF_BOX, true, tint).frame(
            Some(sym.max(26.0)),
            Some(sym),
            Alignment::CENTER,
        )
    } else if let Some(name) = symbol.strip_prefix("brand:") {
        // A server's own logo instead of a glyph (`SwiftlyRow(mark:)`): fitted into a square a little wider than the
        // icon column (`SwiftlyRowRules.markSide`).
        crate::login_flow::brand_fitted(icons, name, 34.0)
    } else {
        icons.node(symbol, sym, true, tint).frame(
            Some(if tv { 52.0 } else { sym.max(26.0) }),
            None,
            Alignment::CENTER,
        )
    };
    let mut cells = vec![
        symbol_node,
        // The Mac's two lines (15 and 13 pt, CoreText rounds ascent and descent of each to whole points) stand 1.5 pt
        // further apart than our unrounded metrics and the row ends 1 pt lower (measured on the Playback page).
        {
            let text_col = Node::vstack(
                Align::Start,
                Some(if tv {
                    4.0
                } else if mac_row && under.is_some() && f.place {
                    // `SwiftlyRow`: title line 20, 2, second line 16 = 38. Our line boxes are 3 smaller together, so the
                    // second line stood 3 low with 6 here (reference is now Catalyst build 61: "Jellyfin 10.10.0" 187.5-200.5);
                    // the row keeps its height (and its symbol its place)
                    // through the 3 under the second line (below).
                    3.0
                } else if mac_row && under.is_some() {
                    3.5
                } else {
                    2.0
                }),
                lines,
            );
            if mac_row {
                // `SwiftlyRowEnds`: the title block and the trailing view share the width with one `gap` between them,
                // not a gap, a spacer and a gap (the second line wrapped about 20 pt early on the Mac's rows).
                crate::browse::wide(text_col, Alignment::LEADING).layout_priority(1.0)
            } else {
                text_col.layout_priority(1.0)
            }
        },
    ];
    if !mac_row {
        cells.push(Node::spacer());
    }
    cells.push(
        Node::hstack(Align::Center, Some(if tv { 12.0 } else { 8.0 }), right).layout_priority(2.0),
    );
    let body = Node::hstack(Align::Center, Some(gap), cells).padding(if mac_row {
        EdgeInsets::symmetric(mac::ROW_PAD_H, mac::ROW_PAD_V)
    } else {
        EdgeInsets::symmetric(if tv { 26.0 } else { 16.0 }, if grows { 8.0 } else { 0.0 })
    });
    let min_h = if tv {
        84.0
    } else if mac_row {
        mac::ROW_MIN_H
    } else if under.is_some() {
        f.row.1
    } else {
        f.row.0
    };
    let body = if grows {
        body.flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(min_h),
            align: Some(Alignment::LEADING),
            ..Default::default()
        })
    } else {
        body.frame(None, Some(min_h), Alignment::LEADING)
    };
    let n = wide(body, Alignment::LEADING).opacity(
        if enabled || locked_mac { 1.0 } else { 0.4 },
        Motion::Instant,
    );
    if !(enabled && act) {
        return n.key(key);
    }
    // The Mac row is square inside its card (the card clips the corners): `SwiftlyRow.lit` is a plain surface.
    let corner = if mac_row { 0.0 } else { 12.0 };
    let n = if kb {
        tappable_kb(n, f, key, corner)
    } else {
        tappable(n, f, key, corner)
    };
    if f.form == Form::Desktop {
        // `Row.swift:lit`: surface.hover (white 6 %), `Motion.quick`; held, both layers below show. Catalyst build 61 draws the
        // lit row as a pill (ends half-round), not the square the source shows.
        // Catalyst build 61 draws two layers of `surface.hover` under a pointer on a Mac row (the row's own and its button's): 46 over
        // the card's 19, 62 over the selected row's 38 (a card that is no row, the account card, shows one layer: 50).
        // A row with a switch has no button around it (the switch is its own control), so it shows the row's layer only
        // (reference is now Catalyst build 61: untertitel-unten, "Schatten" 33 over the card's 19).
        let layers = if matches!(trail, Trail::Switch(_)) {
            swiftly_ui::feel::HOVER_SURFACE_ALPHA
        } else {
            swiftly_ui::feel::PRESS_LIST_ROW_ALPHA
        };
        n.hover_surface(rgba(color::TEXT_PRIMARY, layers), dsk::RADIUS_PILL)
            .press_style(swiftly_ui::interact::PressStyle::ListRow)
    } else {
        n
    }
}

/// The hairline between two rows: inset by padding 16 + icon column 26 + gap 12.
pub fn separator_line() -> Node {
    separator_line_at(54.0)
}

/// [`separator_line`] with another left inset: `GroupLine` is 54 (16 + 26 + 12), `Theme.separatorInsetCard` on the
/// Playback and Appearance pages is 52.
pub fn separator_line_at(inset: f32) -> Node {
    wide(
        Node::rect(rgba(color::TEXT_PRIMARY, 0.07), 0.0).frame(None, Some(1.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .padding(ins(0.0, inset, 0.0, 0.0))
}

/// A `border.hairline` line across the whole card, from edge to edge: the separator of a system `List` row
/// (the Startseite's "Reihen" and "Genres").
pub fn separator_line_full() -> Node {
    wide(
        Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::CENTER),
        Alignment::CENTER,
    )
}

/// The line box CoreText gives Onest text on Catalyst: ascent .97 em and descent .305 em (hhea), each rounded to whole points
/// (reference is now Catalyst build 61: 12 pt 16, 13 pt 17, 15 pt 20; the baseline stands `round(ascent)` under the top, which
/// is where a fixed line box of this height puts it).
pub(crate) fn onest_line(size: f32) -> f32 {
    (size * 0.97).round() + (size * 0.305).round()
}

/// Text in the app's face with the Catalyst line box of [`onest_line`] (SwiftUI `Text` with a `Font.app` / `.swiftly` step).
pub(crate) fn text_ct(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    text_ct_with(cx, s, st, c, lines, align, false)
}

/// [`text_ct`] with tabular figures (`.monospacedDigit()`).
pub(crate) fn text_ct_with(
    cx: &Cx,
    s: &str,
    st: swiftly_design::TextStyle,
    c: swiftly_design::Colour,
    lines: Option<usize>,
    align: swiftly_text::Align,
    tabular: bool,
) -> Node {
    let mut style = swiftly_text::TextStyle::from(st);
    style.line_height = swiftly_text::LineHeight::Points(onest_line(st.size));
    if tabular {
        style = style.with_tabular();
    }
    Node::text(cx, s, &style, color(c), lines, align)
}

/// The raster box of the `sf-*` row symbols (drawn for it in `design/icons/mapping.json`).
const SF_BOX: f32 = 26.0;

/// The Mac's hairline (`SwiftlyRow.hairline`): `border.hairline` (white 10 %), 1 high, starting at padding + icon column +
/// gap ([`mac::HAIRLINE_INSET`]).
pub fn separator_line_mac() -> Node {
    wide(
        // On whole device pixels: a card that stands on a half point smeared the line over three pixel rows (38, 43, 24
        // beside 43 alone on Catalyst build 61).
        Node::rect(color(color::BORDER_HAIRLINE), 0.0)
            .pixel_snapped()
            .frame(None, Some(1.0), Alignment::CENTER),
        Alignment::CENTER,
    )
    .padding(ins(0.0, mac::HAIRLINE_INSET, 0.0, 0.0))
}

/// `CardView`: group surface (#1E1E1E), corner 16, padding 4, the rows apart by hairlines.
pub fn card_view_at(rows: Vec<Node>, inset: f32) -> Node {
    let mut col = Vec::new();
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            col.push(separator_line_at(inset));
        }
        col.push(r);
    }
    wide(
        Node::vstack(Align::Start, Some(0.0), col).padding(ins(4.0, 4.0, 4.0, 4.0)),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), 16.0),
        Alignment::CENTER,
    )
}

/// The Mac group card (`SwiftlySettingGroup`, size `.mac`): surface.group, corner 12, no padding, the rows cut to the
/// corners (the hover surface of the first and last row is square inside it), a hairline between the rows.
pub fn card_view_mac(rows: Vec<Node>) -> Node {
    // `SwiftlyRow` draws its hairline as an overlay at its own top and the group pushes the first row's one out of the card
    // (negative top padding, clipped): a row is 48 pt including its line, the card is one point shorter than n rows.
    let mut col = Vec::new();
    for (i, r) in rows.into_iter().enumerate() {
        col.push(if i == 0 {
            r.padding(ins(-1.0, 0.0, 0.0, 0.0))
        } else {
            r.overlay(separator_line_mac(), Alignment::TOP_LEADING)
        });
    }
    wide(
        Node::vstack(Align::Start, Some(0.0), col).clipped_rounded(mac::CARD_RADIUS),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), mac::CARD_RADIUS),
        Alignment::CENTER,
    )
}

/// The fill of the chosen row in a [`card_view_mac`]: the whole row, with the card's own corner at every end, at the top of the
/// card, inside it and at its bottom alike (Mac pictures `gleich/mac/v31`, `v34`, `v35`, `v37`). `first`: the card cuts one
/// point off this row.
///
/// The smooth corner reaches further along the edge than half a row, and a shape as low as a row would be drawn with a
/// shorter one. So the upper corners come from a taller surface and the lower ones from a taller cut around it.
pub fn chosen_row_fill(first: bool) -> Node {
    const MORE: f32 = mac::CARD_RADIUS;
    let top = if first { 1.0 } else { 0.0 };
    Node::rect(color(color::SURFACE_SELECTED), mac::CARD_RADIUS)
        .padding(ins(MORE, 0.0, -MORE, 0.0))
        .clipped_rounded(mac::CARD_RADIUS)
        .padding(ins(top - MORE, 0.0, 0.0, 0.0))
}

/// The Mac group card around children that bring their own lines (`SwiftlySettingGroup` with `SwiftlySheetLine`s between
/// its rows, as the Startseite page builds it): surface.group, corner 12, the children cut to the corners, no automatic
/// hairlines.
pub fn card_mac_plain(col: Vec<Node>) -> Node {
    card_cornered(col, mac::CARD_RADIUS)
}

/// [`card_mac_plain`] of the two lists of the Startseite page ("Reihen", "Genres"): a system list whose first and last row
/// carry the card's corner (`CardEnds`, `AppearanceView.swift:492-503`).
pub fn card_mac_listed(col: Vec<Node>) -> Node {
    card_cornered(col, mac::CARD_LISTED_RADIUS)
}

fn card_cornered(col: Vec<Node>, radius: f32) -> Node {
    wide(
        Node::vstack(Align::Start, Some(0.0), col).clipped_rounded(radius),
        Alignment::TOP_LEADING,
    )
    .background(
        Node::rect(color(color::SURFACE_GROUP), radius),
        Alignment::CENTER,
    )
}

/// `color.separator` (white 6 %, `SwiftlySheetLine`): the line between sheet, menu and server-card rows (Tokens.generated.swift
/// `colorSeparator`; the Rust token file does not carry it yet). Reference is now Catalyst build 61: 33 on the card's 19.
const SHEET_LINE_ALPHA: f32 = 0.06;

/// `SwiftlySheetLine` as its own 1 pt child between two rows (edge to edge, `color.separator`): the rows around it keep
/// their full height, so it adds one point (reference is now Catalyst build 61: the "Erweitert" card, rows 53 and 59 tall).
pub fn sheet_line() -> Node {
    sheet_line_of(1.0)
}

/// [`sheet_line`] `h` high (a box that is drawn larger than the page has a line as much thicker).
pub fn sheet_line_of(h: f32) -> Node {
    wide(
        Node::rect(rgba(color::TEXT_PRIMARY, SHEET_LINE_ALPHA), 0.0)
            .pixel_snapped()
            .frame(None, Some(h), Alignment::CENTER),
        Alignment::CENTER,
    )
}

/// The hairline at the top of a row, `inset` in from the leading edge (0 = a `SwiftlySheetLine` edge to edge): one point,
/// drawn on whole device pixels so it never smears over three pixel rows.
pub fn with_row_line_at(row: Node, inset: f32) -> Node {
    row.overlay(
        wide(
            Node::rect(rgba(color::TEXT_PRIMARY, SHEET_LINE_ALPHA), 0.0)
                .pixel_snapped()
                .frame(None, Some(1.0), Alignment::CENTER),
            Alignment::CENTER,
        )
        .padding(ins(0.0, inset, 0.0, 0.0)),
        Alignment::TOP_LEADING,
    )
}

/// `SwiftlyRow`'s own hairline at the top of a row (inset 56), for a row that is not the first of its card.
pub fn with_row_line(row: Node) -> Node {
    row.overlay(separator_line_mac(), Alignment::TOP_LEADING)
}

/// The surface of a full row under the pointer (`Theme.PressRow`): white 6 %, corners `Radius.control`.
pub(crate) fn row_wash(n: Node) -> Node {
    n.hover_surface(color(color::SURFACE_HOVER), dsk::RADIUS_CONTROL)
}

/// A desktop group (`SettingGroup`) around a card that is already built: the title 13 regular quiet, 12 above the card
/// (an empty title keeps its 12), `top` the gap above the title.
pub fn setting_group_card(cx: &Cx, title: &str, top: f32, card: Node) -> Node {
    setting_group_card_inset(cx, title, top, card, mac::TITLE_INSET)
}

/// [`setting_group_card`] with its own inset of the title (the Startseite's two columns set theirs flush with the card).
pub fn setting_group_card_inset(cx: &Cx, title: &str, top: f32, card: Node, inset: f32) -> Node {
    setting_group_card_end(cx, title, top, card, inset, None)
}

/// [`setting_group_card_inset`] with a control at the end of the title's line ("Alle aus" of the libraries page).
pub fn setting_group_card_end(
    cx: &Cx,
    title: &str,
    top: f32,
    card: Node,
    inset: f32,
    end: Option<Node>,
) -> Node {
    let head = if title.is_empty() {
        Node::fixed(0.0, 0.0)
    } else {
        let name = text(
            cx,
            title,
            mac::style(mac::GROUP_TITLE),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Start,
        );
        let line = match end {
            Some(end) => Node::hstack(
                Align::Center,
                Some(12.0),
                vec![wide(name, Alignment::LEADING), end.layout_priority(1.0)],
            ),
            None => name,
        };
        wide(line, Alignment::LEADING).padding(ins(0.0, inset, title_bottom(), inset))
    };
    wide(
        Node::vstack(Align::Start, Some(0.0), vec![head, card]),
        Alignment::TOP_LEADING,
    )
    .padding(ins(top, 0.0, 0.0, 0.0))
}

/// `AppearanceView.form` (`SwiftlyRow(.value, symbol:, title:)`): icon column, the title 15 semibold white, a white check at
/// the end of the chosen one. 48 high.
pub fn list_entry_row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    title: &str,
    selected: bool,
) -> Node {
    // Catalyst `AppearanceView.form`: a `SwiftlyRow(.value, symbol:, title:)` whose end carries a white check when chosen
    // ("selected means white and weight, not colour"); every row is the plain row title (15 / 600), the chosen one is not
    // louder than the other (reference is now Catalyst build 61: both rows white, no dimming, the check white).
    let mut kids = vec![
        // Reference is now Catalyst build 61: the Genres' two form rows carry white symbols (the row's `foregroundStyle(Theme.font)`).
        icons
            .node(symbol, 17.5, true, color(color::TEXT_PRIMARY))
            .frame(Some(mac::ICON_COLUMN), None, Alignment::CENTER),
        text(
            cx,
            title,
            mac::style(mac::TITLE),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .layout_priority(1.0),
        Node::spacer(),
    ];
    if selected {
        kids.push(icons.node("check", 13.0, true, color(color::TEXT_PRIMARY)));
    }
    let body = Node::hstack(Align::Center, Some(mac::ROW_GAP), kids)
        .padding(EdgeInsets::symmetric(mac::ROW_PAD_H, mac::ROW_PAD_V))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(mac::ROW_MIN_H),
            align: Some(Alignment::LEADING),
            ..Default::default()
        });
    // `AppearanceView.row(selected:)`: the chosen entry stands one step higher (`Theme.raised`), the others on the group.
    let body = wide(body, Alignment::LEADING);
    let body = if selected {
        body.background(
            Node::rect(color(color::SURFACE_RAISED), 0.0),
            Alignment::CENTER,
        )
    } else {
        body
    };
    button_row(tappable_kb(body, f, key, 0.0), false)
}

/// A row that is the label of a standard button (`Theme.PressButton` around the row) and not a list row of its own: it
/// grows a little under the pointer and gives way to a click. `lit`: a `SwiftlyRow` inside, which adds its wash.
pub fn button_row(mut row: Node, lit: bool) -> Node {
    row.interact.surface = None;
    let row = if lit {
        row.hover_surface(
            rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            dsk::RADIUS_PILL,
        )
    } else {
        row
    };
    row.press_style(swiftly_ui::interact::PressStyle::Button)
        .hover_grow()
}

/// The add row of the Startseite's lists (`AppearanceView.rails` / `genres`: a plain row, `plus` 20 in the 26 column, the
/// title 17 medium, both in the accent, 18 in, 14 apart). `handle_space` keeps it in line with the rows that have a handle.
pub fn add_row(cx: &Cx, icons: &Icons, f: &Fm, key: &str, title: &str, handle_space: f32) -> Node {
    let body = Node::hstack(
        Align::Center,
        Some(14.0),
        vec![
            icons
                .node("plus", 20.0, true, color(crate::look_glow::accent()))
                .frame(Some(mac::ICON_COLUMN), None, Alignment::CENTER),
            text(
                cx,
                title,
                style(17.0, 500),
                crate::look_glow::accent(),
                Some(1),
                swiftly_text::Align::Start,
            )
            .layout_priority(1.0),
            Node::spacer(),
        ],
    )
    .padding(EdgeInsets {
        top: 0.0,
        // Reference is now Catalyst build 61: the plus stands 2.5 pt further in (icon 474.5, word 510) than a switch row's.
        leading: mac::ROW_PAD_H + 2.5,
        bottom: 0.0,
        trailing: mac::ROW_PAD_H + handle_space,
    })
    .flex_frame(swiftly_layout::FlexFrame {
        min_h: Some(59.0),
        align: Some(Alignment::LEADING),
        ..Default::default()
    });
    tappable_kb(wide(body, Alignment::LEADING), f, key, 0.0)
        .hover_surface(
            rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            dsk::RADIUS_PILL,
        )
        .press_style(swiftly_ui::interact::PressStyle::Row)
}

/// `SettingGroup`: the title (`GroupsTitle`, 22 bold, tracking -0.2) 10 above the card; `top` is the gap above.
pub fn setting_group(cx: &Cx, f: &Fm, title: &str, top: f32, rows: Vec<Node>) -> Node {
    setting_group_at(cx, f, title, top, rows, 54.0)
}

/// [`setting_group`] with the hairline inset of the page.
pub fn setting_group_at(
    cx: &Cx,
    f: &Fm,
    title: &str,
    top: f32,
    rows: Vec<Node>,
    inset: f32,
) -> Node {
    setting_group_foot(cx, f, title, top, rows, inset, None)
}

/// [`setting_group_at`] with the group's own footer line. On the desktop the group is the Mac's `SwiftlySettingGroup`:
/// the title 13 regular in the quiet colour at the card's left edge, 12 above the card; the footer 13 regular quiet, 18
/// in, 8 below the card. `top` is the gap above the title (above the card without a title).
pub fn setting_group_foot(
    cx: &Cx,
    f: &Fm,
    title: &str,
    top: f32,
    rows: Vec<Node>,
    inset: f32,
    footer: Option<&str>,
) -> Node {
    if f.form == Form::Desktop {
        let head = if title.is_empty() {
            Node::fixed(0.0, 0.0)
        } else {
            wide(
                text(
                    cx,
                    title,
                    mac::style(mac::GROUP_TITLE),
                    color::TEXT_SECONDARY,
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                Alignment::LEADING,
            )
            .padding(ins(0.0, mac::TITLE_INSET, title_bottom(), mac::TITLE_INSET))
        };
        let mut col = vec![head, card_view_mac(rows)];
        if let Some(foot) = footer.filter(|x| !x.is_empty()) {
            col.push(
                wide(
                    text(
                        cx,
                        foot,
                        mac::style(mac::UNDER),
                        color::TEXT_SECONDARY,
                        None,
                        swiftly_text::Align::Start,
                    ),
                    Alignment::LEADING,
                )
                .padding(ins(mac::FOOTER_TOP, mac::ROW_PAD_H, 0.0, mac::ROW_PAD_H)),
            );
        }
        return wide(
            Node::vstack(Align::Start, Some(0.0), col),
            Alignment::TOP_LEADING,
        )
        .padding(ins(top, 0.0, 0.0, 0.0));
    }
    let size = if f.form == Form::Tv { 34.0 } else { 22.0 };
    let t = swiftly_design::TextStyle {
        size,
        weight: 700,
        tracking: -0.2,
        uppercase: false,
    };
    // An untitled group has no heading to carry the gap above it, so the whole group takes it (the title's own
    // padding would be missing: the groups under "Wiedergabe" and the Seerr rows stood flush against the one above).
    let lift = if title.is_empty() { top } else { 0.0 };
    let head = if title.is_empty() {
        Node::fixed(0.0, 0.0)
    } else {
        text(
            cx,
            title,
            t,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .padding(ins(top, 0.0, 10.0, 0.0))
    };
    let mut col = vec![wide(head, Alignment::LEADING), card_view_at(rows, inset)];
    if let Some(foot) = footer.filter(|x| !x.is_empty()) {
        col.push(note(cx, f, foot, false, false).padding(ins(8.0, 0.0, 0.0, 0.0)));
    }
    let group = wide(
        Node::vstack(Align::Start, Some(0.0), col),
        Alignment::TOP_LEADING,
    );
    if lift > 0.0 {
        group.padding(ins(lift, 0.0, 0.0, 0.0))
    } else {
        group
    }
}

/// The one gap between two groups of a touch settings page (an untitled group sits this far below the one above). The
/// desktop's groups carry the Mac's [`mac::GROUP_TOP`] themselves.
pub const GROUP_GAP: f32 = 18.0;

/// The ground of the white button (`SwiftlyPartsTheme.buttonFill`): pure white that gives a little under the pointer and dims
/// under a press; the node it lies in has to be [`Node::hoverable`].
pub(crate) fn white_ground(corner: f32) -> Node {
    let pressed = Color::WHITE.with_alpha(swiftly_ui::feel::PRESS_PRIMARY_OPACITY as f32);
    Node::rect(Color::WHITE, corner).toned(
        Tones::new(Color::WHITE, Color::WHITE)
            .lit(Color::WHITE.with_alpha(mac::PRIMARY_LIT))
            .held(pressed, pressed),
    )
}

/// `SwiftlyButtonStyle.primary` / `.secondary` over the whole width (`Button.swift`): white, 52 high, corner 16, or the control
/// surface, 44 high, corner 12 (`accent` writes the label in the accent). On the desktop the fill answers the pointer and the
/// press; a locked white button lies on the control surface with a quiet word, a locked grey one fades.
#[allow(clippy::too_many_arguments)]
/// Design name: PrimaryButton
pub fn button(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    label: &str,
    symbol: Option<&str>,
    primary: bool,
    accent: bool,
    enabled: bool,
) -> Node {
    let desk = f.form == Form::Desktop;
    let locked = desk && primary && !enabled;
    let c = if locked {
        color::TEXT_TERTIARY
    } else if primary && desk {
        crate::look_glow::on_accent()
    } else if primary {
        color::SURFACE_BASE
    } else if accent {
        crate::look_glow::accent()
    } else {
        color::TEXT_PRIMARY
    };
    let (glyph, gap) = if desk { mac::BUTTON_GLYPH } else { (18.0, 9.0) };
    let mut parts = Vec::new();
    if let Some(s) = symbol {
        parts.push(icons.node(s, glyph, true, color(c)));
    }
    let word = match f.form {
        Form::Tv => style(28.0, 600),
        Form::Touch => style(17.0, 600),
        Form::Desktop if primary => mac::style(mac::BUTTON_PRIMARY),
        Form::Desktop => mac::style(mac::BUTTON),
    };
    parts.push(text(
        cx,
        label,
        word,
        c,
        Some(1),
        swiftly_text::Align::Center,
    ));
    let (h, corner) = match f.form {
        Form::Tv => (80.0, 12.0),
        Form::Touch => (52.0, 12.0),
        Form::Desktop if primary => mac::PRIMARY,
        Form::Desktop => mac::SECONDARY,
    };
    let surface = color(color::SURFACE_CONTROL);
    let ground = if !desk {
        Node::rect(
            if primary {
                color(color::TEXT_PRIMARY)
            } else {
                surface
            },
            corner,
        )
    } else if locked {
        Node::rect(surface, corner)
    } else if primary {
        white_ground(corner)
    } else {
        let pressed = color(color::SURFACE_PRESSED);
        Node::rect(surface, corner).toned(Tones::new(surface, surface).held(pressed, pressed))
    };
    let n = wide(
        Node::hstack(Align::Center, Some(gap), parts).frame(None, Some(h), Alignment::CENTER),
        Alignment::CENTER,
    )
    .background(ground, Alignment::CENTER)
    .opacity(if enabled || locked { 1.0 } else { 0.4 }, Motion::Instant);
    if !enabled {
        return n.key(key);
    }
    let n = tappable(n, f, key, corner);
    match (desk, primary) {
        (true, true) => n.hoverable(),
        // The surface of the pointer lies over the grey one.
        (true, false) => n.hover_surface(color(color::SURFACE_HOVER), corner),
        _ => n,
    }
}

/// Key of the caret of the focused sign-in field: the anchor of the input method's candidate window.
pub const CARET_KEY: &str = "field.caret";

/// Key of the placeholder of the focused, empty sign-in field: where typed text will start.
pub const START_KEY: &str = "field.start";

/// The line of a field while it is typed into, `h` high. It keeps the width the row gives it: a flexible stand-in sets the
/// size and the text is laid over it, clipped, its end (the caret) in view. A long pasted text never widens the page.
pub(crate) fn typed_line(content: Node, d: &swiftly_text::Display, h: f32) -> Node {
    let at_start = d.caret == Some(0) && d.selection.start == d.selection.end;
    let side = if at_start {
        Alignment::LEADING
    } else {
        Alignment::TRAILING
    };
    Node::flexible()
        .frame(None, Some(h), Alignment::CENTER)
        // A text shorter than the field starts at its left edge like the resting text; only a longer one is laid at the
        // end.
        .overlay(
            Node::hstack(Align::Center, Some(0.0), vec![content, Node::rest()]),
            side,
        )
        .clipped()
}

/// `SwiftlyFieldChrome` (`Field.swift`): a 2 pt line (`fieldFocusLine`) that fades in with the focus and out again.
pub(crate) fn focus_line(corner: f32, focused: bool) -> Node {
    Node::flexible()
        .paint(Paint::Stroke {
            color: color(color::BORDER_EDGE),
            width: 2.0,
            radius: corner,
        })
        .opacity(if focused { 1.0 } else { 0.0 }, swiftly_ui::feel::toggle())
}

/// `SwiftlyField` (`Field.swift`): a rounded field (52 high, corner 22) with a leading symbol, the text (dots when `secret`) or the placeholder and a
/// caret while it has the keyboard.
#[allow(clippy::too_many_arguments)]
/// Design name: InputField
pub fn input(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    placeholder: &str,
    value: &str,
    secret: bool,
    focused: bool,
) -> Node {
    input_ex(
        cx,
        icons,
        f,
        key,
        symbol,
        placeholder,
        value,
        secret,
        focused,
        None,
    )
}

/// [`input`] for the field with the keyboard: `edit` is the shared editor's display (caret, selection, composition), drawn
/// by `swiftly_ui::field::field_content` (keyed `field.text`, so the pointer can place the caret in it).
#[allow(clippy::too_many_arguments)]
pub fn input_ex(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    symbol: &str,
    placeholder: &str,
    value: &str,
    secret: bool,
    focused: bool,
    edit: Option<&swiftly_text::Display>,
) -> Node {
    let desk = f.form == Form::Desktop;
    let (pad, gap, column) = if desk {
        mac::FIELD_ROW
    } else {
        (14.0, 10.0, 17.0)
    };
    let ink = if desk {
        color::TEXT_PRIMARY
    } else {
        color::TEXT_SECONDARY
    };
    let mut row = vec![icons.node(symbol, 17.0, true, color(ink)).frame(
        Some(column),
        None,
        Alignment::CENTER,
    )];
    let word = match f.form {
        Form::Tv => style(28.0, 400),
        Form::Touch => style(15.0, 400),
        Form::Desktop => mac::style(mac::FIELD),
    };
    let size = word.size;
    let mut long_field = false;
    if let (true, Some(d)) = (focused, edit) {
        let look = swiftly_ui::field::FieldLook {
            style: swiftly_text::TextStyle::from(word),
            text: color(color::TEXT_PRIMARY),
            placeholder: color(color::TEXT_TERTIARY),
            caret: color(crate::look_glow::accent()),
            selection: rgba(crate::look_glow::accent(), 0.35),
            caret_height: None,
        };
        let view = swiftly_ui::field::FieldView {
            display: d.clone(),
            placeholder: placeholder.to_owned(),
            focused: true,
            caret_on: true,
            touch: false,
            loupe: None,
        };
        let content = swiftly_ui::field::field_content(cx, &view, &look);
        row.push(typed_line(content, d, size * 1.4));
        long_field = true;
    } else if value.is_empty() {
        row.push(text(
            cx,
            placeholder,
            word,
            color::TEXT_TERTIARY,
            Some(1),
            swiftly_text::Align::Start,
        ));
    } else {
        let shown = if secret {
            "\u{2022}".repeat(value.chars().count())
        } else {
            value.to_owned()
        };
        row.push(text(
            cx,
            &shown,
            word,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ));
    }
    if !long_field {
        row.push(Node::rest());
    }
    let (h, corner) = match f.form {
        Form::Tv => (80.0, 10.0),
        Form::Touch => (56.0, 10.0),
        Form::Desktop => mac::FIELD_BOX,
    };
    let line = focus_line(corner, focused);
    let n = Node::hstack(Align::Center, Some(gap), row)
        .padding(EdgeInsets::symmetric(pad, 0.0))
        .frame(None, Some(h), Alignment::LEADING);
    tappable(
        wide(n, Alignment::LEADING)
            .background(
                Node::rect(color(color::SURFACE_CONTROL), corner),
                Alignment::CENTER,
            )
            .overlay(line, Alignment::CENTER),
        f,
        key,
        corner,
    )
}

/// A quiet note line (`Theme.small`, very quiet), `error` in the error colour, centred when `centre`.
pub fn note(cx: &Cx, f: &Fm, s: &str, error: bool, centre: bool) -> Node {
    let t = text(
        cx,
        s,
        match f.form {
            Form::Tv => style(22.0, 400),
            Form::Touch => style(12.0, 400),
            Form::Desktop => mac::style(mac::UNDER),
        },
        if error {
            color::STATE_ERROR
        } else {
            color::TEXT_TERTIARY
        },
        Some(3),
        if centre {
            swiftly_text::Align::Center
        } else {
            swiftly_text::Align::Start
        },
    );
    wide(
        t,
        if centre {
            Alignment::CENTER
        } else {
            Alignment::LEADING
        },
    )
}

/// `SubpageHeader`: the back arrow (44 x 44 target) and the title in one line, over a ground that fades the content.
/// Design name: SubpageHeader
fn header(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, title: &str, right: Option<Node>) -> Node {
    let h = env.safe.top + f.head;
    let sz = if f.form == Form::Tv { 40.0 } else { 20.0 };
    let back = tappable(
        icons
            .node("caret-left", sz, true, color(color::TEXT_PRIMARY))
            .frame(Some(44.0), Some(44.0), Alignment::CENTER)
            .a11y_label(swiftly_ui::a11y::Role::Button, swiftly_l10n::tr("Zurück")),
        f,
        "back",
        22.0,
    );
    let t = swiftly_design::TextStyle {
        size: if f.form == Form::Tv { 44.0 } else { 26.0 },
        ..style(26.0, 700)
    };
    let row = Node::hstack(
        Align::Center,
        Some(6.0),
        vec![
            back,
            text(
                cx,
                title,
                t,
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .frame(
                Some((env.size.w - 2.0 * f.edge - 120.0).max(100.0)),
                None,
                Alignment::LEADING,
            ),
            Node::rest(),
            right.unwrap_or_else(|| Node::fixed(0.0, 0.0)),
        ],
    )
    .padding(ins(env.safe.top, f.edge - 12.0, 0.0, f.edge - 12.0))
    .frame(None, Some(h), Alignment::TOP_LEADING);
    let fade = Node::rect(Color::new(0.063, 0.063, 0.063, 0.94), 0.0);
    row.background(fade, Alignment::CENTER)
}

/// `MacFlowPage`: the title and `body` in one column at the top (58 down); `centred` puts the column in the middle of the
/// window (first start, no sidebar), else it sits at the left edge like every subpage. Touch and tv use [`page`].
#[allow(clippy::too_many_arguments)]
pub fn flow_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Vec<Node>,
    centred: bool,
) -> Node {
    flow_page_with(cx, icons, env, f, title, body, centred, 0, None)
}

/// [`flow_page`] with the sign-in's top glow (`glow`: centre opacity in thousandths, 0 = none) and a panel beside the
/// column (the Quick Connect code of Who and Password).
#[allow(clippy::too_many_arguments)]
pub fn flow_page_with(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Vec<Node>,
    centred: bool,
    glow: u16,
    side: Option<Node>,
) -> Node {
    flow_page_mid(cx, icons, env, f, title, body, centred, glow, side, false)
}

/// [`flow_page_with`]; with `mid` the column sits in the vertical middle of the window (the design's `mid` pages), under
/// the 52 high strip, instead of hanging from the top.
#[allow(clippy::too_many_arguments)]
pub fn flow_page_mid(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Vec<Node>,
    centred: bool,
    glow: u16,
    side: Option<Node>,
    mid: bool,
) -> Node {
    flow_page_back(
        cx, icons, env, f, title, body, centred, glow, side, mid, true,
    )
}

/// [`flow_page_mid`] with the back chevron optional: the first page of the first start has none (`MacLoginFlowView`
/// `canGoBack`). The centred column is the Mac's: `Theme.titleLarge` (26, -0.53), 16 between the parts, top gap
/// `max(58, 14 % of the height)` plus the 28 of the hidden title bar, the 32 of the arrow's slot and the 16 under it
/// and under the title.
#[allow(clippy::too_many_arguments)]
pub fn flow_page_back(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Vec<Node>,
    centred: bool,
    glow: u16,
    side: Option<Node>,
    mid: bool,
    back: bool,
) -> Node {
    if !centred || f.form != Form::Desktop {
        return page(cx, icons, env, f, title, None, body, None);
    }
    let mut rows = Vec::new();
    if !(mid && title.is_empty()) {
        rows.push(
            subpage_title(cx, title)
                .frame(Some(f.col), None, Alignment::LEADING)
                .padding(ins(0.0, 0.0, 16.0, 0.0)),
        );
    }
    rows.extend(body);
    let col = Node::vstack(Align::Start, Some(0.0), rows).frame(
        Some(f.col),
        None,
        Alignment::TOP_LEADING,
    );
    let col = match side {
        Some(panel) => Node::hstack(Align::Start, Some(56.0), vec![col, panel]),
        None => col,
    };
    let content = if mid {
        // Centred in the window: the area under the 52 strip, with the same 52 kept free below.
        col.padding(ins(0.0, 0.0, 52.0, 0.0))
            .flex_frame(swiftly_layout::FlexFrame {
                min_w: Some(env.size.w),
                max_w: Some(env.size.w),
                min_h: Some((env.size.h - 52.0).max(0.0)),
                align: Some(Alignment::CENTER),
                ..swiftly_layout::FlexFrame::default()
            })
            .padding(ins(52.0, 0.0, 0.0, 0.0))
    } else {
        col.padding(ins(
            (env.size.h * 0.14).max(58.0) + 28.0 + 32.0 + 16.0,
            0.0,
            40.0,
            0.0,
        ))
        .frame(Some(env.size.w), None, Alignment::TOP)
    };
    let scroll = Node::scroll(Axis::Vertical, None, content).key("form-scroll");
    let strip = crate::home::state_bar(cx, title, BAR.with(Cell::get));
    let page = fill_frame(scroll, Alignment::TOP_LEADING).overlay(strip, Alignment::TOP);
    let page = if back {
        page.overlay(back_arrow(icons, f), Alignment::TOP_LEADING)
    } else {
        page
    };
    let page = if glow > 0 {
        page.background(
            crate::look_glow::login_node(env.size.w, glow),
            Alignment::TOP_LEADING,
        )
        .clipped()
    } else {
        page
    };
    page.background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

/// A full page: `body` scrolls under the header (column at most `Fm::col` wide), `overlay` (a sheet) covers all.
#[allow(clippy::too_many_arguments)]
pub fn page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    right: Option<Node>,
    body: Vec<Node>,
    overlay: Option<Node>,
) -> Node {
    if f.form == Form::Desktop && right.is_none() {
        // The Mac has no page header of its own: its toolbar carries the back and forward arrows, the title is a big
        // one in the page (small in the toolbar once scrolled). The touch header would sit under those arrows.
        let col = Node::vstack(Align::Start, Some(0.0), body).frame(
            Some(f.col),
            None,
            Alignment::TOP_LEADING,
        );
        return settings_page(
            cx,
            icons,
            env,
            f,
            title,
            GROUP_GAP,
            Cols::One,
            vec![vec![col]],
            vec![],
            overlay,
        );
    }
    let bottom = if f.form == Form::Touch {
        env.safe.bottom + 40.0
    } else {
        48.0
    };
    let col = Node::vstack(Align::Start, Some(0.0), body)
        .padding(ins(0.0, f.edge, bottom, f.edge))
        .frame(
            Some((f.col + 2.0 * f.edge).min(env.size.w)),
            None,
            Alignment::TOP_LEADING,
        );
    let col = wide(col, Alignment::TOP).flex_frame(swiftly_layout::FlexFrame {
        max_w: Some(f32::INFINITY),
        align: Some(Alignment::TOP),
        ..swiftly_layout::FlexFrame::default()
    });
    let scroll = Node::scroll(
        Axis::Vertical,
        None,
        col.padding(ins(env.safe.top + f.head + 6.0, 0.0, 0.0, 0.0)),
    )
    .key("form-scroll");
    let p = fill_frame(scroll, Alignment::TOP_LEADING)
        .overlay(
            wide(header(cx, icons, env, f, title, right), Alignment::TOP),
            Alignment::TOP,
        )
        .background(
            Node::rect(color(color::SURFACE_BASE), 0.0),
            Alignment::CENTER,
        );
    let p = fill_frame(p, Alignment::TOP_LEADING);
    match overlay {
        Some(o) => p.overlay(o, Alignment::BOTTOM),
        None => p,
    }
}

/// How the columns of a desktop settings page are laid out (`SettingsView.swift:26`, `Style.swift:135-145`).
#[derive(Clone, Copy, PartialEq)]
pub enum Cols {
    /// Two columns of at most 470, gap 24 (Allgemein, Profil); narrower pages keep two columns of less width, like the Mac's
    /// `HStack` of `maxWidth: 470` children.
    Fixed,
    /// Two equal columns, gap 72, at most 1366 together (Wiedergabe, Darstellung).
    Equal,
    /// One column of at most 700 (reading width).
    One,
    /// One column of at most 420 (`Theme.formWidth`: the Seerr form).
    Form,
    /// The profile's two columns (`ProfileView`): the list at most 340, the chosen page at most 560, gap 24, together at
    /// most 940; the narrower window takes from both (the list gets its half first, as an `HStack` deals it).
    Profile,
}

/// How a page names itself on the Mac: the big title of a tree or hub page (`MacPageTitle`) or the title line of a
/// subpage (`SubpageHeader`).
#[derive(Clone, Copy, PartialEq)]
pub enum Head {
    /// `MacPageTitle`: 28 bold, tracking -0.5, `gap` below it, and the `StateBar` over the page.
    Page(f32),
    /// The columns carry their own titles (the profile: "Profil" over the list, "Konto" over the chosen page); the `StateBar`
    /// names the page.
    Columns,
    /// `SubpageHeader`: `titleSubpage` (28 bold, tracking -0.4), one line; the page has no `StateBar`.
    Subpage,
}

/// The title of a page (`SwiftlyHeaderTitle(.subpage)`, `PageHeader.swift`), up to two lines.
pub fn page_title(cx: &Cx, title: &str) -> Node {
    page_title_in(cx, title, color::TEXT_PRIMARY)
}

/// The right pane's title of the profile sheet and the pages in it (settings, Verwaltung): Catalyst build 61 draws it at
/// 218/218/218 where the left "Profil" title and the tab pages' titles are 245 (measured in the build 61 pictures).
pub fn pane_title(cx: &Cx, title: &str) -> Node {
    page_title_in(cx, title, PANE_TITLE)
}

/// The grey of a right pane's big title (measured on the build 61 pictures of profil, set-* and verwaltung-*).
const PANE_TITLE: swiftly_design::Colour = swiftly_design::Colour {
    r: 0.854_901_96,
    g: 0.854_901_96,
    b: 0.854_901_96,
    a: 1.0,
    rgba8: 0xDADADAFF,
};

fn page_title_in(cx: &Cx, title: &str, colour: swiftly_design::Colour) -> Node {
    let t = mac::style(mac::TITLE_SUBPAGE);
    wide(
        crate::home::text_onest(cx, title, t, colour, Some(2), swiftly_text::Align::Start),
        Alignment::LEADING,
    )
}

/// The title line of a subpage (`SubpageHeader`, `SwiftlyHeaderTitle(.subpage)`), one line.
pub fn subpage_title(cx: &Cx, title: &str) -> Node {
    wide(
        crate::home::text_onest(
            cx,
            title,
            mac::style(mac::TITLE_SUBPAGE),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    )
}

/// The space under a tab's word. The Catalyst picture of the place's tab row stands 1.5 lower than `tabBottom` (11) says.
fn tab_bottom() -> f32 {
    if in_place_build() { 12.5 } else { 11.0 }
}

/// The Mac's tab row (`SwiftlyPageTabs`, `PageTabs.swift`): the words at 15 semibold, the open one white with a 2 pt white line
/// under it and the others tertiary, 28 apart (`Spacing.pageWide`), the label 11 above the line (`tabBottom`), and a 1 pt
/// `border.hairline` across the whole row at the bottom. `items` are the words with their selected flag; each tab is the key
/// `{prefix}:{n}`. The words are the app's typeface (Inter), as `MacManagementPage` sets it. How it moves: [`tab_line`].
pub fn page_tabs(cx: &Cx, items: &[(String, bool)], prefix: &str) -> Node {
    // `labelButton` (15 semibold, tracking 0.14 in `Tokens.generated.swift`): the 0.14 widens a word by 1 to 1.5 pt,
    // and the tabs after it stand that much further right (reference is now Catalyst build 61: "Server" 3.5 pt left).
    let style = mac::style(mac::BUTTON);
    let tabs = items
        .iter()
        .enumerate()
        .map(|(n, (label, _))| Tab {
            key: format!("{prefix}:{n}"),
            label: label.clone(),
            face: text(
                cx,
                label,
                style,
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            // `.lineLimit(1).fixedSize(horizontal: true)`: every word keeps its own width, never "Meldung\u{2026}".
            .fixed_size(true, false)
            .padding(ins(0.0, 0.0, tab_bottom(), 0.0)),
            w: cx
                .measure_text(
                    label,
                    &swiftly_text::TextStyle::from(style),
                    Some(1),
                    swiftly_layout::Proposal::NIL,
                )
                .w,
            shown: true,
        })
        .collect();
    let row = tab_line(tabs, items.iter().position(|(_, on)| *on));
    wide(row, Alignment::LEADING).overlay(
        Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::BOTTOM),
        Alignment::BOTTOM,
    )
}

/// One tab of [`tab_line`].
pub struct Tab {
    /// What a click reports.
    pub key: String,
    /// What a screen reader says.
    pub label: String,
    /// The word (and its chevron) with the air under it; its colour is the row's business.
    pub face: Node,
    /// The width of `face`.
    pub w: f32,
    /// `false`: a tab that may still arrive. It keeps its room, invisible and not to be clicked.
    pub shown: bool,
}

/// The tabs of a page side by side (`SwiftlyPageTabs`), 28 apart (`Spacing.pageWide`), with the one 2 pt line under the open
/// one: the line glides to the clicked tab, place and width, and the words change colour with it. A word under the pointer
/// lifts one tone on a faint wash.
pub fn tab_line(tabs: Vec<Tab>, open: Option<usize>) -> Node {
    use swiftly_ui::feel;
    const GAP: f32 = 28.0;
    let tones = Tones::new(color(color::TEXT_TERTIARY), color(color::TEXT_PRIMARY))
        .lit(color(color::TEXT_SECONDARY));
    let mut x = 0.0;
    let mut under = None;
    // A word that changes its width moves the line at once: only a click lets it glide, so the widths name the line.
    let mut name = String::from("tab-line");
    let faces: Vec<Node> = tabs
        .into_iter()
        .enumerate()
        .map(|(i, t)| {
            let on = open == Some(i);
            if on {
                under = Some((x, t.w));
            }
            x += t.w + GAP;
            name.push_str(&format!(":{:.1}", t.w));
            let face = t.face.toned(tones).chosen(on, feel::change());
            if !t.shown {
                return face.opacity(0.0, Motion::Instant).a11y_hidden();
            }
            face.a11y(
                swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, t.label)
                    .with_selected(on),
            )
            .key(t.key.as_str())
            .on_tap(Action::from(t.key.as_str()))
            .hover_wash()
        })
        .collect();
    let row = Node::hstack(Align::Start, Some(GAP), faces);
    let Some((x, w)) = under else { return row };
    let line = Node::rect(color(color::TEXT_PRIMARY), 0.0)
        .animated_frame(Some(w), Some(2.0), Alignment::CENTER, feel::change())
        .offset(x, 0.0, feel::change())
        .key(name.as_str());
    row.overlay(line, Alignment::BOTTOM_LEADING)
}

/// Where the Mac `NavArrows` chevron sits in a page (x, y, w, h): the window's drag strip must leave it alone when the
/// sidebar and its arrows are not there (first start), or a click on it would move the window instead of going back.
pub const BACK_RECT: [f32; 4] = [14.0, 6.0, 42.0, 40.0];

/// Whether `(x, y)` is on the way back of a page ([`BACK_RECT`]).
pub fn on_back_arrow(x: f32, y: f32) -> bool {
    let r = BACK_RECT;
    x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3]
}

/// The way back of a page without a sidebar: the glass disc ([`glass_disc`]) in the window's top left corner.
pub fn back_arrow(icons: &Icons, f: &Fm) -> Node {
    glass_disc(icons, f, false, "back").padding(ins(BACK_RECT[1], BACK_RECT[0] + 1.0, 0.0, 0.0))
}

/// The glyph of a header button, the way back or share (`SwiftlyHeaderGlyph`): a round disc lights up behind it under the
/// pointer, on its `glass` when it has one, and the whole grows a little. The caller adds the key, the tap and the label.
pub fn header_glyph(glyph: Node, glass: Option<Node>) -> Node {
    /// `Size.playerGlass`.
    const DISC: f32 = 40.0;
    // `State.headerHoverGlass` and `State.headerHover`.
    let alpha = if glass.is_some() { 0.14 } else { 0.09 };
    let lit = Color::new(1.0, 1.0, 1.0, alpha);
    let none = Color::new(1.0, 1.0, 1.0, 0.0);
    let mut disc = Node::rect(none, DISC / 2.0)
        .toned(Tones::new(none, none).lit(lit))
        .frame(Some(DISC), Some(DISC), Alignment::CENTER);
    if let Some(glass) = glass {
        disc = disc.background(glass, Alignment::CENTER);
    }
    Node::zstack(
        Alignment::CENTER,
        vec![glyph.background(disc, Alignment::CENTER).hoverable()],
    )
    .hover_grow()
}

/// A page of the first start (no sidebar): the column of `body` centred in the window, the big title at the top over the
/// column's width and the back chevron top left, like the Mac's `ServerView` (a centred stack, the header as an overlay).
pub fn centred_page(cx: &Cx, icons: &Icons, f: &Fm, title: &str, body: Vec<Node>) -> Node {
    let col = Node::vstack(Align::Start, Some(0.0), body).frame(
        Some(f.col),
        None,
        Alignment::TOP_LEADING,
    );
    let head = page_title(cx, title)
        .frame(Some(f.col), None, Alignment::LEADING)
        .padding(ins(58.0, 0.0, 0.0, 0.0));
    fill_frame(col, Alignment::CENTER)
        .overlay(fill_frame(head, Alignment::TOP), Alignment::TOP)
        .overlay(back_arrow(icons, f), Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_BASE), 0.0),
            Alignment::CENTER,
        )
}

/// The width of one column of [`settings_page`], the gap between two and whether there are two.
pub fn column_layout(env: &Env, cols: Cols) -> (f32, f32, bool) {
    let avail = (env.size.w - 2.0 * dsk::SPACE_PAGE).max(200.0);
    match cols {
        Cols::Fixed if avail >= 560.0 => (((avail.min(964.0) - 24.0) / 2.0).floor(), 24.0, true),
        Cols::Equal if avail >= 700.0 => (((avail.min(1366.0) - 72.0) / 2.0).floor(), 72.0, true),
        Cols::Fixed | Cols::Equal => (avail.min(640.0), 0.0, false),
        Cols::One => (avail.min(dsk::SIZE_READ_WIDTH), 0.0, false),
        Cols::Form => (avail.min(dsk::SIZE_FORM_WIDTH), 0.0, false),
        // The Mac window never gets narrower than its two columns can shrink; this window can, so under 560 points of
        // content the columns stack (one column, every group carries its own gap).
        Cols::Profile => (avail.min(940.0), 24.0, avail >= 560.0),
    }
}

/// Marks the page being built as the profile place's (cards, switches and rows follow the Catalyst sheet) until the guard drops.
pub fn building_place() -> impl Drop {
    struct Guard(bool);
    impl Drop for Guard {
        fn drop(&mut self) {
            PLACE_BUILD.with(|p| p.set(self.0));
        }
    }
    Guard(PLACE_BUILD.with(|p| p.replace(true)))
}

/// Whether the page being built stands in the profile place (see [`building_place`]).
pub fn in_place_build() -> bool {
    PLACE_BUILD.with(Cell::get)
}

/// A screen that draws another screen into a part of its own area (the profile place's "Verwaltung" column hosts the Seerr
/// pages): the macro [`form_io`] asks these before it takes an input or a frame for itself. The defaults embed nothing.
pub trait Embeds {
    /// A press at `(x, y)` of the screen: `true` when the embedded screen took it.
    fn embed_down(&mut self, _x: f32, _y: f32, _now: f64) -> bool {
        false
    }
    /// The finger moves; `true` when the embedded screen owns the gesture.
    fn embed_move(&mut self, _x: f32, _y: f32, _now: f64) -> bool {
        false
    }
    /// The finger lifts; `true` when the embedded screen owns the gesture.
    fn embed_up(&mut self, _x: f32, _y: f32, _now: f64) -> bool {
        false
    }
    /// The touch is cancelled; `true` when the embedded screen owned it.
    fn embed_cancel(&mut self, _now: f64) -> bool {
        false
    }
    /// A key: `true` when something that lies over the page took it.
    fn embed_key(&mut self, _key: swiftly_ui::NavKey, _down: bool, _now: f64) -> bool {
        false
    }
    /// Draws the embedded screen over `list` (already shifted into place); `true` when it wants another frame.
    fn embed_frame(&mut self, _list: &mut swiftly_render::DrawList, _now: f64) -> bool {
        false
    }
    /// The embedded screen wants another frame.
    fn embed_wants(&self) -> bool {
        false
    }
    /// The window changed its size.
    fn embed_env(&mut self, _env: &Env) {}
}

fn title_bottom() -> f32 {
    if PLACE_BUILD.with(Cell::get) {
        PLACE_TITLE_BOTTOM
    } else {
        mac::TITLE_BOTTOM
    }
}

/// The gap under a group's title in the profile place (the Catalyst picture: 13).
pub const PLACE_TITLE_BOTTOM: f32 = 13.0;

/// The width of the profile place's list column (`PadProfile`: `min(Theme.profileListWidth 420, max(340, 45 %))`).
pub fn place_list_width(env: &Env) -> f32 {
    420.0_f32.min((env.size.w * 0.45).max(340.0))
}

/// The page margin of the place's two columns (`Theme.margin(wide: true)`).
pub const PLACE_MARGIN: f32 = 28.0;

/// The gap of the place's two page columns (Startseite: Reihen | Genres, 56.5 on the Catalyst picture).
pub const PLACE_GAP: f32 = 56.5;

/// The big title of a place column (`SwiftlyHeaderTitle(.large)`: `titleTab`, 33 bold, tracking -0.48, line 38).
pub fn place_title(cx: &Cx, title: &str) -> Node {
    place_title_in(cx, title, color::TEXT_PRIMARY)
}

/// [`place_title`] of the place's right pane: 218/218/218 on Catalyst build 61 (the left "Profil" is 245).
pub fn place_pane_title(cx: &Cx, title: &str) -> Node {
    place_title_in(cx, title, PANE_TITLE)
}

fn place_title_in(cx: &Cx, title: &str, colour: swiftly_design::Colour) -> Node {
    let t = mac::style(mac::TITLE_TAB);
    wide(
        crate::home::text_onest(cx, title, t, colour, Some(1), swiftly_text::Align::Start),
        Alignment::LEADING,
    )
    .frame(None, Some(38.0), Alignment::LEADING)
}

/// The profile as a place over the whole window (`PadProfile`): the list column (`list`, scrolls on its own), a hairline, and
/// the chosen page (`title`, `columns` side by side when there is room, `footer` below) with the X at the top right.
#[allow(clippy::too_many_arguments)]
pub fn place_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    list: Vec<Node>,
    title: &str,
    pane_back: bool,
    columns: Vec<Vec<Node>>,
    footer: Vec<Node>,
    overlay: Option<Node>,
    list_veil: f32,
) -> Node {
    let lw = place_list_width(env);
    let rw = (env.size.w - lw - 0.5).max(200.0);
    let inner = rw - 2.0 * PLACE_MARGIN;
    let two = !pane_back && columns.len() > 1 && inner >= 700.0;
    let col_w = if two {
        ((inner - PLACE_GAP) / 2.0).floor()
    } else {
        inner
    };
    let body = if two {
        Node::hstack(
            Align::Start,
            Some(PLACE_GAP),
            columns
                .into_iter()
                .map(|c| {
                    Node::vstack(Align::Start, Some(0.0), c).frame(
                        Some(col_w),
                        None,
                        Alignment::TOP_LEADING,
                    )
                })
                .collect(),
        )
    } else {
        Node::vstack(
            Align::Start,
            Some(0.0),
            columns.into_iter().flatten().collect(),
        )
        .frame(Some(col_w), None, Alignment::TOP_LEADING)
    };
    let right_col = if pane_back {
        let form = Node::vstack(
            Align::Start,
            Some(0.0),
            std::iter::once(body).chain(footer).collect(),
        )
        .frame(Some(inner), None, Alignment::TOP_LEADING)
        .padding(ins(0.0, 0.0, mac::PAGE_BOTTOM, 0.0));
        let scroll =
            Node::scroll(Axis::Vertical, None, fill_frame(form, Alignment::TOP)).key("form-scroll");
        column_page(cx, icons, f, rw, title, scroll)
    } else {
        // The first group heading sits 21 points under the large title.
        let body = body.padding(ins(-(mac::GROUP_TOP - 21.0), 0.0, 0.0, 0.0));
        let heading = place_pane_title(cx, title).frame(Some(inner), None, Alignment::LEADING);
        let page = std::iter::once(heading)
            .chain(std::iter::once(body))
            .chain(footer)
            .collect();
        Node::scroll(
            Axis::Vertical,
            None,
            Node::vstack(Align::Start, Some(0.0), page)
                .padding(ins(
                    PLACE_TOP_PAGE,
                    PLACE_MARGIN,
                    mac::PAGE_BOTTOM,
                    PLACE_MARGIN,
                ))
                .frame(Some(rw), None, Alignment::TOP_LEADING),
        )
        .key("form-scroll")
    };
    place_frame(
        icons,
        env,
        f,
        place_list(list, lw, list_veil),
        right_col,
        overlay,
    )
}

/// The list column of the place, `lw` wide, `veil` strong at its head.
fn place_list(list: Vec<Node>, lw: f32, list_veil: f32) -> Node {
    // The first node of `list` is the column's title ("Profil"): it stays pinned while the rest scrolls under the head veil
    // (`TabPage` header: `SwiftlyEdgeBlur`, its strength following the scroll), like the Catalyst picture.
    let mut list = list;
    let pinned = (!list.is_empty()).then(|| list.remove(0));
    let list_head = if pinned.is_some() { 38.0 } else { 0.0 };
    let list_col = Node::scroll(
        Axis::Vertical,
        None,
        Node::vstack(
            Align::Start,
            Some(0.0),
            std::iter::once(Node::fixed(0.0, list_head))
                .chain(list)
                .collect(),
        )
        // Reference is now Catalyst build 61 (list scrolled to its end): the version line stands 48.5 over the window's lower
        // edge, ours 47.5, so the space under the list is one point more than the page's bottom padding.
        .padding(ins(
            PLACE_TOP_LIST,
            PLACE_MARGIN,
            mac::PAGE_BOTTOM + 1.0,
            PLACE_MARGIN,
        ))
        .frame(Some(lw), None, Alignment::TOP_LEADING),
    )
    .key("place-list");
    match pinned {
        Some(title) => {
            let veil = bar_top_veil(list_veil);
            fill_frame(list_col, Alignment::TOP_LEADING)
                .overlay(veil, Alignment::TOP)
                .overlay(
                    title
                        .padding(ins(PLACE_TOP_LIST, PLACE_MARGIN, 0.0, PLACE_MARGIN))
                        .frame(Some(lw), None, Alignment::TOP_LEADING),
                    Alignment::TOP_LEADING,
                )
        }
        None => list_col,
    }
}

/// The two columns of the place with the hairline between them, the X at the top right and `overlay` over all. Every page of the
/// place is built with it: a node is known by its path, so the list keeps its place when the right column changes.
fn place_frame(
    icons: &Icons,
    env: &Env,
    f: &Fm,
    list_col: Node,
    right_col: Node,
    overlay: Option<Node>,
) -> Node {
    let lw = place_list_width(env);
    let rw = (env.size.w - lw - 0.5).max(200.0);
    let hairline =
        Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(Some(0.5), None, Alignment::CENTER);
    let row = Node::hstack(
        Align::Start,
        Some(0.0),
        vec![
            fill_frame(list_col, Alignment::TOP_LEADING).frame(
                Some(lw),
                None,
                Alignment::TOP_LEADING,
            ),
            hairline,
            fill_frame(right_col, Alignment::TOP_LEADING).frame(
                Some(rw),
                None,
                Alignment::TOP_LEADING,
            ),
        ],
    );
    let close =
        glass_disc(icons, f, true, "place:close").padding(ins(PLACE_CLOSE_TOP, 0.0, 0.0, 30.5));
    let p = fill_frame(row, Alignment::TOP_LEADING)
        .overlay(close, Alignment::TOP_TRAILING)
        .background(
            Node::rect(color(color::SURFACE_BASE), 0.0),
            Alignment::CENTER,
        );
    let p = fill_frame(p, Alignment::TOP_LEADING);
    crate::desk::over(p, overlay, Alignment::CENTER)
}

/// The round discs' line with the way back, the big title under it at the left (`SubpageHeader`, `stacked`, in the profile's
/// right column), then a page that a row of another one opened, down to the window's foot. `rw`: the column's width.
fn column_page(cx: &Cx, icons: &Icons, f: &Fm, rw: f32, title: &str, body: Node) -> Node {
    Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            column_head(cx, icons, f, rw, title, true),
            fill_frame(body, Alignment::TOP),
        ],
    )
}

/// The head of [`column_page`] alone, `way_back` with the arrow over its title.
pub(crate) fn column_head(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    rw: f32,
    title: &str,
    way_back: bool,
) -> Node {
    let back = if way_back {
        glass_disc(icons, f, false, "back").padding(ins(PLACE_CLOSE_TOP, PLACE_MARGIN, 0.0, 0.0))
    } else {
        Node::fixed(0.0, PLACE_CLOSE_TOP + PINNED_DISC)
    };
    let name = crate::home::text_onest(
        cx,
        title,
        mac::style(mac::TITLE_SUBPAGE),
        PANE_TITLE,
        Some(1),
        swiftly_text::Align::Start,
    )
    .frame(
        Some((rw - 2.0 * COLUMN_TITLE_LEFT).max(40.0)),
        Some(COLUMN_TITLE_H),
        Alignment::LEADING,
    )
    .key(COLUMN_TITLE)
    .padding(ins(
        COLUMN_TITLE_GAP,
        COLUMN_TITLE_LEFT,
        PINNED_GAP,
        COLUMN_TITLE_LEFT,
    ));
    Node::vstack(Align::Start, Some(0.0), vec![back, name])
}

/// The place's X for a screen of its own over the right column: where [`place_frame`] has it.
pub(crate) fn column_close(page: Node, icons: &Icons, f: &Fm) -> Node {
    let close =
        glass_disc(icons, f, true, "place:close").padding(ins(PLACE_CLOSE_TOP, 0.0, 0.0, 30.5));
    page.overlay(close, Alignment::TOP_TRAILING)
}

/// A page of the right column drawn by a screen of its own over that column (an opened request or report): [`column_page`] on
/// its own ground, with the place's X where the place has it.
pub(crate) fn hosted_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Node,
) -> Node {
    let page = fill_frame(
        column_page(cx, icons, f, env.size.w, title, body),
        Alignment::TOP_LEADING,
    );
    column_close(page, icons, f).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    )
}

/// What stands beside a page of the profile place while it is built (see [`building_beside`]).
pub(crate) struct Beside {
    /// The place's list, its title first.
    pub list: Vec<Node>,
    /// The strength of the list's head veil.
    pub list_veil: f32,
    /// A question or a menu of the place itself, over both columns.
    pub overlay: Option<Node>,
}

/// The next [`pinned_page`] stands in the right column of the place, `beside` at its left, until the guard drops.
pub(crate) fn building_beside(beside: Beside) -> impl Drop {
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            BESIDE.with(|b| b.take());
        }
    }
    BESIDE.with(|b| b.replace(Some(beside)));
    Guard
}

/// The width of the page being built: the place's right column while a list stands beside it, else the window.
pub(crate) fn page_width(env: &Env) -> f32 {
    if BESIDE.with(|b| b.borrow().is_some()) {
        (env.size.w - place_list_width(env) - 0.5).max(200.0)
    } else {
        env.size.w
    }
}

/// Where the place's list column starts its first line (the title's line box).
pub const PLACE_TOP_LIST: f32 = 32.0;
/// Where the place's page column starts its title line.
pub const PLACE_TOP_PAGE: f32 = 64.0;
/// The top of the X.
pub const PLACE_CLOSE_TOP: f32 = 34.0;

// ---- A page one level below the place ---------------------------------------------------------------------------------

/// Where the header row of a page below the profile place starts (Catalyst `SubpageHeader`, `inPlace` and wide: one pinned
/// row, `Theme.placeSheetTop` below the window's top; reference is now Catalyst build 61: discs 50 to 90, centre 70).
pub const PINNED_ROW_TOP: f32 = 48.0;
/// The row's height (`Size.controlHeight`).
pub const PINNED_ROW_H: f32 = 44.0;
/// The room under the row (`SubpageHeader(bottom: 18)` on the wide pages).
pub const PINNED_GAP: f32 = 18.0;
/// The big title of a page of the right column: its line starts 2 under the disc (the disc's 44 hit area ends there), is 32
/// high (`title.subpage`) and stands 2 left of the page margin, as the arrow's hit area does.
const COLUMN_TITLE_GAP: f32 = 2.0;
const COLUMN_TITLE_H: f32 = 32.0;
const COLUMN_TITLE_LEFT: f32 = PLACE_MARGIN - 2.0;
/// The key of that title.
pub(crate) const COLUMN_TITLE: &str = "column-title";
/// Where a page of the right column starts under its title.
pub(crate) const COLUMN_BODY_TOP: f32 =
    PLACE_CLOSE_TOP + PINNED_DISC + COLUMN_TITLE_GAP + COLUMN_TITLE_H + PINNED_GAP;
/// Where the page itself starts.
pub const PINNED_BODY_TOP: f32 = PINNED_ROW_TOP + PINNED_ROW_H + PINNED_GAP;
/// The glass disc of the way back and of the X (`SwiftlyTokens.Size.playerGlass`).
const PINNED_DISC: f32 = 40.0;

/// A round glass button of a page's head, 40 across (`swiftlyGlass(.knopf)`): the way back (`SwiftlyBackButton(surface: .glass)`)
/// or the X (`SwiftlyCloseButton`), its glyph pure white. It lights up under the pointer and while it is held.
pub(crate) fn glass_disc(icons: &Icons, f: &Fm, close: bool, key: &str) -> Node {
    // The X is drawn 1.16 larger (`SwiftlyCloseButton`); the chevron moves 1.5 to the left (`chevronOptical`).
    let (name, size, optical, label) = if close {
        ("x", 20.0 * 1.16, 0.0, swiftly_l10n::tr("Schließen"))
    } else {
        ("caret-left", 20.0, 3.0, swiftly_l10n::tr("Zurück"))
    };
    glass_glyph(icons, f, (name, size, optical), label, key)
}

/// The glass disc of [`glass_disc`] around any glyph (`SwiftlyPlayerCircle`): its name, its size and how far it moves to the
/// left.
pub(crate) fn glass_glyph(
    icons: &Icons,
    f: &Fm,
    (name, size, optical): (&str, f32, f32),
    label: &str,
    key: &str,
) -> Node {
    use swiftly_ui::components::{ON_GLASS, glass_button};
    let glyph = icons
        .node(name, size, true, color(ON_GLASS))
        .padding(ins(0.0, 0.0, 0.0, optical))
        .frame(Some(PINNED_DISC), Some(PINNED_DISC), Alignment::CENTER);
    let glass = glass_button(
        &swiftly_design::look_generated::glass::KNOPF,
        PINNED_DISC,
        PINNED_DISC / 2.0,
    );
    tappable(
        header_glyph(glyph, Some(glass)).a11y_label(swiftly_ui::a11y::Role::Button, label),
        f,
        key,
        PINNED_DISC / 2.0,
    )
    .tooltip(label)
}

/// A page one level below the profile place (Untertitel-Aussehen, Seerr). On the desktop it stands in the place's right column with
/// the list beside it ([`building_beside`], F-346); without a place (the sign-in, the key page opened from Start): the pinned
/// row of the Catalyst sheet (the way
/// back on the left margin, the title in the middle, the place's X on the right margin, all on the line 70 below the top
/// of the window) and `body` from [`PINNED_BODY_TOP`] down to the window's foot. `body` fills what is left and scrolls
/// itself. One component for every such page on every desktop OS.
pub fn pinned_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    body: Node,
    overlay: Option<Node>,
) -> Node {
    let width = page_width(env);
    if let Some(beside) = BESIDE.with(|b| b.take()) {
        let slot = |n: Option<Node>| n.unwrap_or_else(|| Node::fixed(0.0, 0.0));
        let over = Node::zstack(Alignment::CENTER, vec![slot(overlay), slot(beside.overlay)]);
        return place_frame(
            icons,
            env,
            f,
            place_list(beside.list, place_list_width(env), beside.list_veil),
            column_page(cx, icons, f, width, title, body),
            Some(over),
        );
    }
    let page = fill_frame(
        fill_frame(body, Alignment::TOP_LEADING).padding(ins(PINNED_BODY_TOP, 0.0, 0.0, 0.0)),
        Alignment::TOP_LEADING,
    );
    let page = pinned_row(page, cx, icons, env, f, title).background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    );
    let page = fill_frame(page, Alignment::TOP_LEADING);
    crate::desk::over(page, overlay, Alignment::CENTER)
}

/// The pinned row of [`pinned_page`] over `page`: the title in the middle, the way back and the place's X beside it.
fn pinned_row(page: Node, cx: &Cx, icons: &Icons, env: &Env, f: &Fm, title: &str) -> Node {
    // One line between the discs, centred while it fits (`SwiftlyHeaderCompactLabel`: `headingCategory` 17 semibold; reference is now Catalyst build 61: "Untertitel" is 75.5 wide).
    let room = (env.size.w - 2.0 * (PLACE_MARGIN + PINNED_DISC + 12.0)).max(40.0);
    let name = text(
        cx,
        title,
        mac::style(mac::HEAD_SMALL),
        color::TEXT_PRIMARY,
        Some(1),
        swiftly_text::Align::Center,
    )
    .frame(Some(room), Some(PINNED_ROW_H), Alignment::CENTER)
    .padding(ins(PINNED_ROW_TOP, 0.0, 0.0, 0.0));
    let page = page.overlay(fill_frame(name, Alignment::TOP), Alignment::TOP);
    let disc_top = PINNED_ROW_TOP + (PINNED_ROW_H - PINNED_DISC) / 2.0;
    let back = glass_disc(icons, f, false, "back").padding(ins(disc_top, PLACE_MARGIN, 0.0, 0.0));
    let close =
        glass_disc(icons, f, true, "place:close").padding(ins(disc_top, 0.0, 0.0, PLACE_MARGIN));
    page.overlay(back, Alignment::TOP_LEADING)
        .overlay(close, Alignment::TOP_TRAILING)
}

/// `SwiftlyRow(.listEntry, name:)`: a pick row with no symbol. The check column (26) is always there so no title moves when
/// the choice does; the chosen one is `headingCategory` (17 semibold) in the font colour with the check, the others
/// `labelField` (17 regular) in the value colour. `min_h`: 52 for the rows of a group in the place, 0 in a menu box (its
/// rows take the 49 their text gives).
pub fn entry_row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    title: &str,
    selected: bool,
    min_h: f32,
) -> Node {
    tappable_kb(entry_look(cx, icons, title, selected, min_h), f, key, 0.0)
        .hover_surface(
            rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            0.0,
        )
        .press_style(swiftly_ui::interact::PressStyle::Row)
}

/// What an [`entry_row`] shows, without its key and tap.
pub(crate) fn entry_look(cx: &Cx, icons: &Icons, title: &str, selected: bool, min_h: f32) -> Node {
    let st = mac::style(if selected {
        mac::HEAD_SMALL
    } else {
        mac::FIELD
    });
    let kids = vec![
        icons
            .node(
                "check",
                17.0,
                true,
                if selected {
                    color(color::TEXT_PRIMARY)
                } else {
                    rgba(color::TEXT_PRIMARY, 0.0)
                },
            )
            .frame(Some(mac::ICON_COLUMN), None, Alignment::CENTER),
        text_ct(
            cx,
            title,
            st,
            if selected {
                color::TEXT_PRIMARY
            } else {
                color::TEXT_SECONDARY
            },
            Some(1),
            swiftly_text::Align::Start,
        )
        .layout_priority(1.0),
        Node::spacer(),
    ];
    let body = Node::hstack(Align::Center, Some(mac::ROW_GAP), kids)
        .padding(EdgeInsets::symmetric(mac::ROW_PAD_H, mac::ROW_PAD_V))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(min_h),
            align: Some(Alignment::LEADING),
            ..Default::default()
        });
    wide(body, Alignment::LEADING)
}

/// The widths of the profile's two columns for a window `env` (see [`Cols::Profile`]).
pub fn profile_widths(env: &Env) -> (f32, f32) {
    let avail = (env.size.w - 2.0 * dsk::SPACE_PAGE).max(200.0);
    let room = avail.min(940.0) - 24.0;
    let left = 340.0_f32.min((room / 2.0).floor());
    let right = 560.0_f32.min(room - left);
    (left, right)
}

/// A Mac settings page (`SettingsView.swift:20-75`): a scroll view with padding h 36, top 56, bottom 40, the title, the
/// `columns` side by side (one column when the window is too narrow), the `footer` below, the back arrow top left and
/// `overlay` centred over all.
#[allow(clippy::too_many_arguments)]
pub fn settings_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    title_gap: f32,
    cols: Cols,
    columns: Vec<Vec<Node>>,
    footer: Vec<Node>,
    overlay: Option<Node>,
) -> Node {
    settings_page_head(
        cx,
        icons,
        env,
        f,
        title,
        Head::Page(title_gap),
        cols,
        columns,
        footer,
        overlay,
    )
}

/// [`settings_page`] with the way the page names itself ([`Head`]).
#[allow(clippy::too_many_arguments)]
pub fn settings_page_head(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    head: Head,
    cols: Cols,
    columns: Vec<Vec<Node>>,
    footer: Vec<Node>,
    overlay: Option<Node>,
) -> Node {
    let avail = (env.size.w - 2.0 * dsk::SPACE_PAGE).max(200.0);
    let (w, gap, two) = column_layout(env, cols);
    let widths: Vec<f32> = if cols == Cols::Profile {
        let (l, r) = profile_widths(env);
        vec![l, r]
    } else {
        vec![w; columns.len().max(1)]
    };
    let col = |items: Vec<Node>, w: f32| {
        Node::vstack(Align::Start, Some(0.0), items).frame(Some(w), None, Alignment::TOP_LEADING)
    };
    let body = if two && columns.len() > 1 {
        Node::hstack(
            Align::Start,
            Some(gap),
            columns
                .into_iter()
                .enumerate()
                .map(|(i, c)| col(c, widths[i.min(widths.len() - 1)]))
                .collect(),
        )
    } else {
        // One column: the groups of the second column follow the first; every group carries its own gap above it.
        col(columns.into_iter().flatten().collect(), w)
    };
    let title_node = match head {
        Head::Columns => Node::fixed(0.0, 0.0),
        Head::Page(gap) => pane_title(cx, title)
            .frame(Some(avail), None, Alignment::LEADING)
            .padding(ins(0.0, 0.0, gap, 0.0)),
        Head::Subpage => subpage_title(cx, title).frame(Some(avail), None, Alignment::LEADING),
    };
    let mut page = vec![title_node, body];
    page.extend(footer);
    let content = Node::vstack(Align::Start, Some(0.0), page)
        .padding(ins(
            dsk::SPACE_CONTENT_TOP,
            dsk::SPACE_PAGE,
            mac::PAGE_BOTTOM,
            dsk::SPACE_PAGE,
        ))
        .frame(Some(env.size.w), None, Alignment::TOP_LEADING);
    let scroll = Node::scroll(Axis::Vertical, None, content).key("form-scroll");
    // `StateBar` (the edge glow and the small page title once the large one has scrolled out); the arrows' column holds
    // the back chevron at the same place as the Mac's `NavArrows` (30 x 28 at 20, 12).
    // The arrows are the window's own once there is a sidebar: a chevron inside the page would slide in with it.
    let back = if env.window_nav {
        Node::fixed(0.0, 0.0)
    } else {
        back_arrow(icons, f)
    };
    let mut p = fill_frame(scroll, Alignment::TOP_LEADING);
    if matches!(head, Head::Page(_) | Head::Columns) {
        p = p.overlay(
            crate::home::state_bar(cx, title, BAR.with(Cell::get)),
            Alignment::TOP,
        );
    }
    let mut p = p.overlay(back, Alignment::TOP_LEADING);
    // `ProfileView`: `.lookGlow(image: StartGlow.image)` behind the scroll view, going up with the content.
    if head == Head::Columns {
        p = crate::look_glow::behind(p, GLOW.with(Cell::get), env.size.w);
    }
    let p = p.background(
        Node::rect(color(color::SURFACE_BASE), 0.0),
        Alignment::CENTER,
    );
    let p = fill_frame(p, Alignment::TOP_LEADING);
    crate::desk::over(p, overlay, Alignment::CENTER)
}

/// The input and frame methods every pushed form screen shares. The screen has `ui`, `closed`, `drain()` and
/// `go_back() -> bool` (true when it used the back itself, e.g. closed a sheet).
#[macro_export]
macro_rules! form_io {
    () => {
        /// Starts showing the page (no slide yet).
        pub fn open(&mut self, _now: f64) {
            self.closed = false;
        }
        /// Whether the page is still on the stack.
        pub fn is_open(&self) -> bool {
            !self.closed
        }
        /// The page covers what is behind it.
        pub fn covers(&self) -> bool {
            true
        }
        /// Back: closes a sheet first, then the page.
        pub fn back(&mut self, _now: f64) -> bool {
            if !self.go_back() {
                self.closed = true;
            }
            true
        }
        /// A new window size or scale.
        pub fn set_env(&mut self, env: swiftly_ui::Env) {
            use $crate::forms::Embeds as _;
            self.ui.set_env(env);
            self.embed_env(&env);
        }
        /// A finger goes down.
        pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
            use $crate::forms::Embeds as _;
            if self.embed_down(x, y, now) {
                return;
            }
            self.ui.touch_down(x, y, now);
            self.drain();
        }
        /// The finger moves.
        pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
            use $crate::forms::Embeds as _;
            if self.embed_move(x, y, now) {
                return;
            }
            self.ui.touch_move(x, y, now);
            self.drain();
        }
        /// The finger lifts.
        pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
            use $crate::forms::Embeds as _;
            if self.embed_up(x, y, now) {
                return;
            }
            self.ui.touch_up(x, y, now);
            self.drain();
        }
        /// The touch is cancelled.
        pub fn touch_cancel(&mut self, now: f64) {
            use $crate::forms::Embeds as _;
            if self.embed_cancel(now) {
                return;
            }
            self.ui.touch_cancel(now);
            self.drain();
        }
        /// Arrow, Tab, Enter or Esc; Esc goes back.
        pub fn nav_key(
            &mut self,
            key: swiftly_ui::NavKey,
            down: bool,
            now: f64,
        ) -> swiftly_ui::Outcome {
            use $crate::forms::Embeds as _;
            if self.embed_key(key, down, now) {
                return swiftly_ui::Outcome::None;
            }
            if down && matches!(key, swiftly_ui::NavKey::Escape) && self.escape_backs() {
                self.back(now);
                return swiftly_ui::Outcome::None;
            }
            let out = self.ui.nav_key(key, down, now);
            self.drain();
            out
        }
        /// One frame at `now` ms.
        pub fn frame(&mut self, now: f64) -> (swiftly_render::DrawList, bool) {
            use $crate::forms::Embeds as _;
            use $crate::hub::HubSlotExt as _;
            self.clock(now);
            self.hub.frame(now);
            self.sync();
            let mut list = self.ui.frame(now);
            self.hub.finish(&mut list);
            self.drain();
            let wants_embedded = self.embed_frame(&mut list, now);
            let wants =
                self.ui.needs_frame() || self.hub.busy() || self.extra_frame() || wants_embedded;
            (list, wants)
        }
        /// Another frame is wanted.
        pub fn wants_frame(&self) -> bool {
            use $crate::forms::Embeds as _;
            use $crate::hub::HubSlotExt as _;
            self.ui.needs_frame() || self.hub.busy() || self.extra_frame() || self.embed_wants()
        }
        /// The services the renderers read.
        pub fn cx(&self) -> &swiftly_ui::Cx {
            self.ui.cx()
        }
        /// Renders a list with the software renderer.
        pub fn render_software(
            &self,
            list: &swiftly_render::DrawList,
        ) -> swiftly_render::RgbaImage {
            self.ui.render(list, swiftly_render::Color::BLACK)
        }
        /// Focused key on tv.
        pub fn focused(&self) -> Option<swiftly_ui::FocusId> {
            self.ui.focused()
        }
        fn drain(&mut self) {
            for ev in self.ui.take_events() {
                match ev {
                    swiftly_ui::UiEvent::Tap(a) => self.tapped(&a),
                    swiftly_ui::UiEvent::Pan {
                        action,
                        phase,
                        translation,
                        ..
                    } => self.panned(&action, phase, translation),
                    _ => {}
                }
            }
        }
    };
}

/// What one row of the Home group or the Genres group carries (`ChoiceRow` and `GenreRow` of `AppearanceView.swift`).
pub struct HomeRowSpec<'a> {
    /// The tap key of the row (it toggles the switch when there is one).
    pub key: &'a str,
    /// The icon; a genre has none, its name starts at the card's margin.
    pub symbol: Option<&'a str>,
    /// The title (a name from the server is shown as it is).
    pub title: &'a str,
    /// The switch of a fixed row.
    pub switch: Option<bool>,
    /// The key of the remove cross (libraries and genres).
    pub remove: Option<String>,
    /// The Move Up and Move Down controls: key and whether there is a row to swap with.
    pub moves: Option<[(String, bool); 2]>,
    /// The pan action of the drag reorder (`swiftly_ui::reorder`): the whole row on the desktop, the grip on touch.
    pub drag: Option<Action>,
}

/// A small quiet icon button of a Home row: 22 x 22, dimmed while it has nothing to do.
fn home_button(icons: &Icons, f: &Fm, key: &str, name: &str, size: f32, enabled: bool) -> Node {
    let n = icons
        .node(name, size, true, color(color::TEXT_SECONDARY))
        .frame(Some(22.0), Some(22.0), Alignment::CENTER)
        .opacity(if enabled { 0.6 } else { 0.2 }, Motion::Instant);
    if enabled {
        tappable(n, f, key, 6.0).hover_surface(rgba(color::TEXT_PRIMARY, 0.10), 6.0)
    } else {
        n.key(key)
    }
}

/// The system list's reorder control (`.onMove`): three thin bars 16.5 wide, the handle column 40 wide plus the row's own 18
/// (what stands before it ends 62 from the card's edge, the bars' middle 32 from it, on the Catalyst picture).
fn drag_bars() -> Node {
    let bar = || {
        Node::rect(rgba(color::TEXT_PRIMARY, 0.30), 0.5).frame(
            Some(16.5),
            Some(1.0),
            Alignment::CENTER,
        )
    };
    Node::vstack(Align::Center, Some(2.75), vec![bar(), bar(), bar()])
        .frame(Some(24.0), Some(28.0), Alignment::CENTER)
        .padding(ins(0.0, 0.0, 0.0, 8.0))
}

/// The width the system's drag handle takes from a row of a list (`AppearanceView.handleColumn`, 32 on the Mac): the switches
/// of the rows with and without a handle stand in one column.
pub const HANDLE_COLUMN: f32 = 32.0;

/// A row of the Home page group: its symbol, the title, then the switch or the cross and the two move arrows, with the Mac's
/// drag handle on the rows that can be dragged.
pub fn home_row(cx: &Cx, icons: &Icons, f: &Fm, s: &HomeRowSpec<'_>) -> Node {
    if f.form == Form::Desktop
        && let (Some(on), None, Some(symbol)) = (s.switch, &s.remove, s.symbol)
    {
        // Mac: a `SwiftlyRow(.toggle)` (the switch 31 and 14 either side: 59) and the system's handle after it, its lines 11.5
        // from the card's edge. The row itself keeps its 18 of padding, so the switch ends 50 from the edge.
        let row = row_kb(
            cx,
            icons,
            f,
            s.key,
            symbol,
            s.title,
            None,
            Trail::Switch(on),
            true,
        );
        // The handle is laid over the row's reserved end, not a second stack cell: a single long word as the title ("Weiterschauen")
        // made the stack hand the row only its ideal width.
        let both = wide(
            row.padding(ins(0.0, 0.0, 0.0, HANDLE_COLUMN)),
            Alignment::LEADING,
        )
        .overlay(drag_bars(), Alignment::TRAILING);
        return match s.drag {
            Some(a) => wide(both, Alignment::LEADING)
                .on_pan(Some(Axis::Vertical), a)
                .cursor(swiftly_ui::Cursor::Grab),
            None => wide(both, Alignment::LEADING),
        };
    }
    let mut right: Vec<Node> = Vec::new();
    if let Some(on) = s.switch {
        right.push(if f.form == Form::Desktop {
            toggle_switch_mac(on, true)
        } else {
            toggle_switch(on)
        });
    }
    if let Some(k) = &s.remove {
        right.push(home_button(icons, f, k, "x", 12.0, true));
    }
    // A draggable row on the desktop (and its lifted copy) wears the Mac's handle; its keyboard way is Alt + Up / Down on the
    // focused row. Rows that cannot be dragged yet keep the two arrows.
    let handle = f.form == Form::Desktop && (s.drag.is_some() || s.key.ends_with(".ghost"));
    if !handle && let Some([(up, can_up), (down, can_down)]) = &s.moves {
        right.push(home_button(icons, f, up, "caret-up", 13.0, *can_up));
        right.push(home_button(icons, f, down, "caret-down", 13.0, *can_down));
    }
    if let (Some(a), Form::Touch) = (s.drag, f.form) {
        // The finger drags by the grip (a drag of the row itself scrolls the page): two columns of three dots.
        let dot = || {
            Node::rect(color(color::TEXT_SECONDARY), 1.5).frame(
                Some(3.0),
                Some(3.0),
                Alignment::CENTER,
            )
        };
        let col = || Node::vstack(Align::Center, Some(3.0), vec![dot(), dot(), dot()]);
        right.push(
            Node::hstack(Align::Center, Some(3.0), vec![col(), col()])
                .frame(Some(34.0), Some(44.0), Alignment::CENTER)
                .on_pan(Some(Axis::Vertical), a),
        );
    }
    // A library or a genre is a plain row of the list (`AppearanceView.plainRow`): a library's symbol 20 in its column of 26, the
    // name 17 medium, both in the font colour, 14 apart, 20 in from the card's edges.
    let desk = f.form == Form::Desktop;
    let (ink, column, name, pad, high) = if desk {
        let high = if handle { 58.0 } else { 59.0 };
        (
            color::TEXT_PRIMARY,
            mac::ICON_COLUMN,
            style(17.0, 500),
            20.0,
            high,
        )
    } else {
        (color::TEXT_SECONDARY, 20.0, style(15.0, 600), 12.0, 44.0)
    };
    let mut parts = Vec::new();
    if let Some(symbol) = s.symbol {
        parts.push(icons.node(symbol, 20.0, true, color(ink)).frame(
            Some(column),
            None,
            Alignment::CENTER,
        ));
    }
    parts.push(
        text(
            cx,
            s.title,
            name,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        )
        .layout_priority(1.0),
    );
    parts.push(Node::spacer());
    parts.push(Node::hstack(Align::Center, Some(8.0), right).layout_priority(2.0));
    let body = Node::hstack(Align::Center, Some(14.0), parts)
        .padding(ins(
            0.0,
            pad,
            0.0,
            if handle {
                HANDLE_COLUMN + mac::ROW_PAD_H
            } else {
                pad
            },
        ))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(high),
            align: Some(Alignment::LEADING),
            ..Default::default()
        });
    let n = wide(body, Alignment::LEADING);
    let n = if handle {
        n.overlay(drag_bars(), Alignment::TRAILING)
    } else {
        n
    };
    let row = if s.switch.is_some() {
        tappable_kb(n, f, s.key, 0.0).hover_surface(rgba(color::TEXT_PRIMARY, 0.06), 0.0)
    } else {
        n.key(s.key)
            .hover_surface(rgba(color::TEXT_PRIMARY, 0.06), 0.0)
    };
    match (s.drag, f.form) {
        (Some(a), Form::Desktop) => row
            .on_pan(Some(Axis::Vertical), a)
            .cursor(swiftly_ui::Cursor::Grab),
        _ => row,
    }
}

/// `blur.bar-top` (`Tokens.generated.swift` `Blur.barTop`): the page header's veil of the Catalyst `TabPage` (the profile list's
/// pinned "Profil"): 210 pt long, eight blur layers up to 32 pt, the tone running from 0.98 at the edge to 0 at the foot.
const BAR_TOP_HEIGHT: f32 = 210.0;
const BAR_TOP_BLUR: f32 = swiftly_design::look_generated::blur::BAR_TOP.sigma as f32;
const BAR_TOP_LAYERS: u32 = 8;
const BAR_TOP_RAMP: f32 = 1.4;
const BAR_TOP_TONE: [(f32, f32); 9] = [
    (0.0, 0.98),
    (0.26, 0.96),
    (0.38, 0.90),
    (0.49, 0.78),
    (0.60, 0.60),
    (0.70, 0.40),
    (0.80, 0.22),
    (0.90, 0.09),
    (1.0, 0.0),
];

/// The veil under a pinned page title (`SwiftlyEdgeBlur` with `blur.bar-top`), `strength` 0...1 following the scroll.
pub fn bar_top_veil(strength: f32) -> Node {
    use swiftly_layout::FlexFrame;
    let strength = strength.clamp(0.0, 1.0);
    let op = (strength * 3.0).clamp(0.0, 1.0);
    if op <= 0.0 {
        return Node::fixed(0.0, 0.0);
    }
    let stops: Vec<(f32, Color)> = (0..=96)
        .map(|k| {
            let x = k as f32 / 96.0;
            let i = (0..BAR_TOP_TONE.len() - 1)
                .rev()
                .find(|&i| x >= BAR_TOP_TONE[i].0)
                .unwrap_or(0);
            let (a, b) = (BAR_TOP_TONE[i], BAR_TOP_TONE[i + 1]);
            let t = ((x - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
            (x, rgba(color::SURFACE_BASE, (a.1 + (b.1 - a.1) * t) * op))
        })
        .collect();
    let top = |n: Node, h: f32| {
        n.flex_frame(FlexFrame {
            max_w: Some(f32::INFINITY),
            align: Some(Alignment::TOP),
            ..FlexFrame::default()
        })
        .frame(None, Some(h), Alignment::TOP)
    };
    let tone = top(
        Node::rect(rgba(color::SURFACE_BASE, 0.0), 0.0).paint(Paint::Stops {
            stops,
            vertical: true,
            radius: 0.0,
        }),
        BAR_TOP_HEIGHT,
    );
    let n = BAR_TOP_LAYERS as f32;
    let mut layers: Vec<Node> = (0..BAR_TOP_LAYERS)
        .filter_map(|k| {
            let nominal = BAR_TOP_BLUR / (1u32 << (BAR_TOP_LAYERS - 1 - k)) as f32;
            if nominal < 2.0 {
                return None;
            }
            let blur = nominal * strength * strength;
            let kf = k as f32;
            let (full, end) = (
                ((n - kf - BAR_TOP_RAMP) / n).max(0.0) * BAR_TOP_HEIGHT,
                (n - kf) / n * BAR_TOP_HEIGHT,
            );
            let boxh = (end + 1.5 * blur).min(BAR_TOP_HEIGHT).ceil();
            (blur >= 0.5).then(|| {
                top(
                    Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0).paint(Paint::BlurFade {
                        blur,
                        full: full / boxh,
                        end: end / boxh,
                    }),
                    boxh,
                )
            })
        })
        .collect();
    layers.push(tone);
    Node::zstack(Alignment::TOP, layers)
}

#[cfg(test)]
mod field_text_tests {
    use super::*;

    /// `SwiftlyWashPressStyle`: `washPressed` 0.06 of white, corners 12.
    #[test]
    fn a_row_under_the_pointer_gets_the_wash_of_the_mac() {
        let s = row_wash(Node::fixed(10.0, 10.0)).interact.surface;
        let s = s.expect("a surface");
        assert!((s.color.a - 0.06).abs() < 0.002, "{:?}", s.color);
        assert_eq!((s.color.r, s.radius), (1.0, 12.0));
    }

    /// The left and right end of the text drawn in a focused field of this width, caret at the end.
    fn text_ends(value: &str, w: f32) -> (f32, f32) {
        let env = Env::new(
            swiftly_layout::Size::new(w, 60.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let (value, end) = (value.to_owned(), value.len());
        let mut u = swiftly_ui::Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let icons = Icons::new(cx, 1.0);
                let shown = swiftly_text::Display {
                    text: value.clone(),
                    caret: Some(end),
                    selection: end..end,
                    preedit: None,
                    spans: Vec::new(),
                    rtl: false,
                };
                input_ex(
                    cx,
                    &icons,
                    &fm(env),
                    "field",
                    "user",
                    "Benutzername",
                    &value,
                    false,
                    true,
                    Some(&shown),
                )
            },
            (),
            env,
            Cx::deterministic(),
        );
        let list = u.frame(0.0);
        list.quads()
            .iter()
            .filter(|q| q.kind == swiftly_render::QuadKind::Glyph && q.rect.x > 36.0)
            .fold((f32::MAX, f32::MIN), |(a, b), q| {
                (a.min(q.rect.x), b.max(q.rect.x + q.rect.w))
            })
    }

    #[test]
    fn a_short_text_starts_at_the_left_edge_and_a_long_one_shows_its_end() {
        let (short, _) = text_ends("anna", 400.0);
        // `Field.swift`: 16 inside (`Spacing.lg`), the symbol's column (20), 12 apart (`fieldIconGap`).
        assert!((47.0..53.0).contains(&short), "the text starts at {short}");
        let (_, end) = text_ends(&"mein-langer-server-name.".repeat(6), 400.0);
        assert!((370.0..=390.0).contains(&end), "the end stands at {end}");
    }
}

#[cfg(test)]
mod tab_line_tests {
    use super::*;
    use swiftly_ui::Ui;

    /// Three tabs 40, 60 and 50 wide: the line stands under the open one at once, glides to the clicked one and takes its width.
    #[test]
    fn the_line_glides_to_the_clicked_tab() {
        let mut u = Ui::new(
            |open: &usize, _: &Env, _: &Cx| {
                let tab = |i: usize, w: f32| Tab {
                    key: format!("tab:{i}"),
                    label: String::new(),
                    face: Node::fixed(w, 30.0),
                    w,
                    shown: true,
                };
                tab_line(vec![tab(0, 40.0), tab(1, 60.0), tab(2, 50.0)], Some(*open))
            },
            0,
            Env::new(
                swiftly_layout::Size::new(206.0, 30.0),
                1.0,
                swiftly_ui::Idiom::Desktop,
            ),
            Cx::deterministic(),
        );
        let line = |u: &mut Ui<usize>, now: f64| {
            let list = u.frame(now);
            let q = list.quads().iter().find(|q| q.rect.h == 2.0);
            q.map(|q| (q.rect.x, q.rect.w)).expect("the line")
        };
        assert_eq!(line(&mut u, 0.0), (0.0, 40.0));
        u.set_parts(1);
        let (x, w) = line(&mut u, 60.0);
        assert!(x > 0.0 && x < 68.0 && w > 40.0 && w < 60.0, "{x} {w}");
        let (x, w) = line(&mut u, 1500.0);
        assert!((x - 68.0).abs() < 0.1 && (w - 60.0).abs() < 0.1, "{x} {w}");
    }
}
