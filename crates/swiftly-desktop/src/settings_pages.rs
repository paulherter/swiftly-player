//! The pages below Settings that only the Mac has in Swift: the subtitle look
//! (`MacSubtitleLook.swift`), Seerr (`SeerrSettingsView.swift`), the header editor (`MacAdvanced.swift`) and the
//! licences (`LicensesView.swift`). Pure views over small data structs; `settings_screen` owns the state.

use crate::browse::wide;
use crate::forms::{self, Fm, Trail};
use crate::home::{Form, fill_frame, ins, rgba};
use crate::server_admin_pages::log_text::TextMark;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment, Axis};
use swiftly_render::Color;
use swiftly_support::licenses::{LicenseComponent, LicenseData};
use swiftly_support::subtitle::{
    Colour as SubColour, Outline, Position, Size, Style, SubtitleLook, base_scale,
};
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Cx, Env, Node, Tones};

fn style(size: f32, weight: u16) -> swiftly_design::TextStyle {
    swiftly_design::TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

/// A text line in an arbitrary colour.
fn label(
    cx: &Cx,
    s: &str,
    size: f32,
    weight: u16,
    c: Color,
    lines: Option<usize>,
    align: swiftly_text::Align,
) -> Node {
    Node::text(
        cx,
        s,
        &swiftly_text::TextStyle::from(style(size, weight)),
        c,
        lines,
        align,
    )
}

/// A wrapping text with a fixed line pitch (SwiftUI's `growing` text on the Mac sets 15 on 19.5 and 12 on 16.5).
fn label_pitch(cx: &Cx, s: &str, size: f32, c: Color, pitch: f32) -> Node {
    let mut st = swiftly_text::TextStyle::from(style(size, 400));
    st.line_height = swiftly_text::LineHeight::Points(pitch);
    Node::text(cx, s, &st, c, None, swiftly_text::Align::Start)
}

fn rgb(v: u32) -> Color {
    Color::new(
        ((v >> 16) & 0xFF) as f32 / 255.0,
        ((v >> 8) & 0xFF) as f32 / 255.0,
        (v & 0xFF) as f32 / 255.0,
        1.0,
    )
}

/// The page shell: the Mac page frame on the desktop, the plain form page on touch and tv.
fn shell(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    columns: Vec<Vec<Node>>,
    overlay: Option<Node>,
) -> Node {
    if f.form == Form::Desktop {
        // A page below the profile place stands in its right column (`forms::pinned_page`); under its head one column of the
        // reading width at the left, the page margin in from its sides, 40 free at its foot.
        let margin = forms::PLACE_MARGIN;
        let width =
            swiftly_design::tokens_generated::desktop::SIZE_READ_WIDTH.min(forms::page_width(env));
        let rows = columns.into_iter().flatten().collect();
        let column = Node::vstack(Align::Start, Some(0.0), rows)
            .padding(ins(0.0, margin, 40.0, margin))
            .frame(Some(width), None, Alignment::TOP_LEADING);
        let scroll = Node::scroll(
            Axis::Vertical,
            None,
            fill_frame(column, Alignment::TOP_LEADING),
        )
        .key("form-scroll");
        let body = fill_frame(scroll, Alignment::TOP_LEADING);
        forms::pinned_page(cx, icons, env, f, title, body, overlay)
    } else {
        forms::page(
            cx,
            icons,
            env,
            f,
            title,
            None,
            columns.into_iter().flatten().collect(),
            overlay,
        )
    }
}

// ---- Untertitel-Stil ----------------------------------------------------------------------------------------------

/// What the subtitle page draws.
#[derive(Clone, PartialEq)]
pub struct SubView {
    /// The look.
    pub look: SubtitleLook,
    /// The "Zurückgesetzt / Rückgängig" strip is showing.
    pub undo: bool,
    /// The file style can be switched (not on Plex).
    pub adjustable: bool,
    /// The menu box that is open: `sub.style` ("Stil") or `sub.file` ("Gestaltung").
    pub choice: Option<String>,
    /// Where the pointer was when the box opened (the box hangs under it; without a spot it stands in the middle).
    pub at: Option<(f32, f32)>,
    /// The question before the reset is open.
    pub ask: bool,
    /// The spot that question hangs under.
    pub ask_at: Option<(f32, f32)>,
}

/// "Untertitel-Aussehen zurücksetzen?" in the box at the click (`SubtitleLookView`: `swiftlyActionList`): the whole question
/// and a red "Zurücksetzen" without a symbol. A click beside it or Esc changes nothing.
fn look_reset_dialog(cx: &Cx, env: &Env, at: Option<(f32, f32)>) -> Node {
    crate::load_panel::ask_box_in_profile(
        cx,
        env,
        at,
        swiftly_l10n::tr("Untertitel-Aussehen zurücksetzen?"),
        ("ask.k.0", swiftly_l10n::tr("Zurücksetzen")),
        "ask.k.1",
    )
}

/// One cell of a segment strip.
pub struct Cell {
    /// Text of the cell.
    pub text: String,
    /// Size of the text (13 for words, the glyph size for the "A" of Größe).
    pub size: f32,
    /// Colour of the text.
    pub tint: Color,
}

/// `SwiftlySegmented` as the Catalyst app draws it (`Segmented.swift`, device `.pad`, laid on a card: `onCard`): a strip on
/// `surface.raised`, radius 10, inset 3, cells at least 44 - 2 x 3 = 38 high and `each` wide, no gap; the chosen cell is a
/// `surface.pressed` thumb (radius 9) that glides to the next cell with `Motion.select`; the pointer lights a cell white
/// 6 %. Text 13 / 600 (`labelGroup`): the chosen one in the font colour, the others quiet.
pub fn segments(cx: &Cx, f: &Fm, prefix: &str, cells: &[Cell], chosen: usize, each: f32) -> Node {
    let n = cells.len().max(1) as f32;
    let inset = SEGMENT_INSET;
    let items = cells
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let on = i == chosen;
            // A word or the letter "A" of Größe follows the chosen state; a colour sample keeps its own colour.
            let primary = color(color::TEXT_PRIMARY);
            // `labelGroup`: 13 semibold, tracking 0.12.
            let word = swiftly_design::TextStyle {
                tracking: 0.12,
                ..style(c.size, 600)
            };
            let t = Node::text(
                cx,
                &c.text,
                &swiftly_text::TextStyle::from(word),
                c.tint,
                Some(1),
                swiftly_text::Align::Center,
            );
            let t = if c.tint == primary {
                t.toned(Tones::new(color(color::TEXT_SECONDARY), primary))
            } else {
                t
            }
            .chosen(on, swiftly_ui::feel::select())
            .frame(Some(each), Some(SEGMENT_CELL_H), Alignment::CENTER);
            let key = format!("{prefix}.{i}");
            let n = forms::tappable(t, f, &key, forms::mac::SEGMENT_THUMB_RADIUS);
            if on {
                n
            } else {
                n.hover_surface(
                    rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                    forms::mac::SEGMENT_THUMB_RADIUS,
                )
            }
        })
        .collect();
    let thumb = Node::rect(
        color(color::SURFACE_PRESSED),
        forms::mac::SEGMENT_THUMB_RADIUS,
    )
    .frame(Some(each), Some(SEGMENT_CELL_H), Alignment::CENTER)
    .offset(chosen as f32 * each, 0.0, swiftly_ui::feel::select())
    .frame(Some(n * each), Some(SEGMENT_CELL_H), Alignment::LEADING)
    .padding(ins(inset, inset, inset, inset));
    Node::hstack(Align::Center, Some(0.0), items)
        .padding(ins(inset, inset, inset, inset))
        .background(thumb, Alignment::TOP_LEADING)
        .background(
            Node::rect(
                color(color::SURFACE_RAISED),
                forms::mac::SEGMENT_TRACK_RADIUS,
            ),
            Alignment::CENTER,
        )
}

/// `SegmentedTheme` of the pad device: the strip's inset (`SwiftlyPartsTheme.segmentInset`) and the cell's height
/// (`tapHeight`: the 44 pt target minus the inset on both sides).
const SEGMENT_INSET: f32 = 3.0;
/// See [`SEGMENT_INSET`].
const SEGMENT_CELL_H: f32 = 38.0;

/// `SubtitleLookView.segmentRow`: `SwiftlyRow(.value, symbol:, title:) { strip }`; when the strip does not fit beside the title
/// (`ViewThatFits`) it goes under it, the width of the card (`rowStripLift` 6 up, `sm` below).
#[allow(clippy::too_many_arguments)]
fn segment_row(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    title: &str,
    symbol: &str,
    strip: Node,
) -> Node {
    let inline = forms::row_ex(
        cx,
        icons,
        f,
        key,
        symbol,
        title,
        None,
        Trail::Node(strip.clone()),
        true,
        false,
    );
    let head = forms::row_ex(
        cx,
        icons,
        f,
        key,
        symbol,
        title,
        None,
        Trail::None,
        true,
        false,
    );
    let stacked = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            head.padding(ins(0.0, 0.0, -6.0, 0.0)),
            wide(strip, Alignment::LEADING).padding(ins(0.0, 18.0, 8.0, 18.0)),
        ],
    );
    wide(
        Node::view_that_fits(swiftly_layout::Axes::HORIZONTAL, vec![inline, stacked]),
        Alignment::LEADING,
    )
}

/// Memo key of the room [`reserve_preview_room`] keeps for the sample picture.
const PREVIEW_ROOM: &str = "subtitle-preview-room";

/// Keeps room for the sample picture (1280 x 720) on the image page, once, while the page is still empty. A long session
/// of posters and icons fills the page, and a picture added only when the page opens found no room then: the preview
/// had no background. The room is black until the page opens and fills it.
pub fn reserve_preview_room(cx: &Cx) {
    if cx.memo.borrow().contains_key(PREVIEW_ROOM) {
        return;
    }
    let room = cx.images.borrow_mut().reserve(1280, 720);
    cx.memo
        .borrow_mut()
        .insert(PREVIEW_ROOM, room.map(|s| s.id).into_iter().collect());
}

/// The picture behind the sample text (`subtitle-preview` of the Apple apps), cut to 16:9 around its middle like
/// `scaledToFill`; `None` when it cannot be decoded (the dark ground stays).
pub fn preview_picture(cx: &Cx) -> Option<swiftly_ui::ImageId> {
    if let Some(v) = cx.memo.borrow().get("subtitle-preview") {
        return v.first().copied();
    }
    let room = cx
        .memo
        .borrow()
        .get(PREVIEW_ROOM)
        .and_then(|v| v.first().copied());
    let id = swiftly_images::decode::decode(PREVIEW_JPEG, 1280)
        .ok()
        .and_then(|d| {
            let (w, h, rgba) = crop_16_9(d.width, d.height, &d.rgba);
            match room {
                Some(room) if cx.images.borrow_mut().rewrite_in(&room, w, h, &rgba) => Some(room),
                _ => cx.add_image(w, h, &rgba),
            }
        });
    cx.memo
        .borrow_mut()
        .insert("subtitle-preview", id.into_iter().collect());
    id
}

const PREVIEW_JPEG: &[u8] = include_bytes!("../assets/subtitle-preview.jpg");

/// The middle band of an RGBA picture that is 16:9 (or the middle columns when it is wider).
fn crop_16_9(w: u32, h: u32, rgba: &[u8]) -> (u32, u32, Vec<u8>) {
    let (cw, ch) = if u64::from(w) * 9 > u64::from(h) * 16 {
        (h * 16 / 9, h)
    } else {
        (w, w * 9 / 16)
    };
    let (x0, y0) = ((w - cw) / 2, (h - ch) / 2);
    let mut out = Vec::with_capacity(cw as usize * ch as usize * 4);
    for row in y0..y0 + ch {
        let start = (row as usize * w as usize + x0 as usize) * 4;
        out.extend_from_slice(&rgba[start..start + cw as usize * 4]);
    }
    (cw, ch, out)
}

/// The sample's type: `Inter18pt-SemiBold` (`SubtitleStyle.fontName`), the static cut of Inter at optical size 18, so the
/// variable font's `opsz` stays 18 whatever the size (automatic would tighten the 54 pt text; reference is now Catalyst
/// build 61: "Hörst du das auch?" is 269.5 wide).
fn sample_style(pts: f32) -> swiftly_text::TextStyle {
    let mut s = swiftly_text::TextStyle::from(style(pts, 600)).inter();
    s.optical_size = Some(18.0);
    s
}

/// The two lines of the sample, and the least room at both sides of them.
const SAMPLE: [&str; 2] = ["Hörst du das auch?", "Da hinten am See."];
const SAMPLE_MARGIN: f32 = 12.0;

/// How wide a line of the sample is at `pts`.
fn sample_width(cx: &Cx, line: &str, pts: f32) -> f32 {
    cx.measure_text(
        line,
        &sample_style(pts),
        Some(1),
        swiftly_layout::Proposal::NIL,
    )
    .w
}

/// The sample picture, for the player's Aussehen page too.
pub(crate) fn subtitle_preview(cx: &Cx, saved: &SubtitleLook, w: f32, screen: f64) -> Node {
    preview(cx, saved, w, screen)
}

/// The sample picture: 16:9 with the look applied to a sample line.
fn preview(cx: &Cx, saved: &SubtitleLook, w: f32, screen: f64) -> Node {
    // "Wie im System" shows the system's look (`SubtitlePreview`: the page's picture follows the style).
    let look = &crate::subtitle_style::effective_look(saved);
    let h = (w * 9.0 / 16.0).round();
    // The text is sized against the screen's short side, not the picture's height (`SubtitleStyle.previewHeight`), so
    // "Normal" reads here as big as in the player.
    let pts = (look.preview_points(screen, base_scale::IPAD_MAC) as f32).max(11.0);
    // The player's example is a small picture: a line that does not fit into it makes both smaller instead of being cut.
    let widest = SAMPLE
        .into_iter()
        .map(|t| sample_width(cx, swiftly_l10n::tr(t), pts))
        .fold(1.0_f32, f32::max);
    let room = w - 2.0 * crate::caption_box::padding(pts).0.max(SAMPLE_MARGIN) - 1.0;
    let pts = pts * (room / widest).min(1.0);
    // The Apple sample: two short lines.
    let line = |c: Color| {
        let one = |t: &str| {
            Node::text(
                cx,
                t,
                // The sample is set in Inter SemiBold like the player's subtitle (`SubtitleStyle.fontName`); reference is now
                // Catalyst build 61: Onest was 4 pt wider on "Da hinten am See.".
                &sample_style(pts),
                c,
                Some(1),
                swiftly_text::Align::Center,
            )
        };
        Node::vstack(
            Align::Center,
            Some(0.0),
            vec![
                one(swiftly_l10n::tr("Hörst du das auch?")),
                one(swiftly_l10n::tr("Da hinten am See.")),
            ],
        )
    };
    let mut stack = line(rgb(look.colour.rgb()));
    // The outline is the text copied around a circle (as the Mac preview does), each copy moved by an offset: a padded copy
    // needs more width than its box and wraps into a second line.
    let t = (pts * look.outline.thickness() as f32 / 100.0).max(1.0);
    let black = |a: f32| Color::new(0.0, 0.0, 0.0, a);
    if t > 0.0 && look.outline.thickness() > 0 {
        for k in 0..8_i16 {
            let angle = f32::from(k) * std::f32::consts::FRAC_PI_4;
            let copy = line(black(0.9)).a11y_hidden().offset(
                t * angle.cos(),
                t * angle.sin(),
                swiftly_ui::Motion::Instant,
            );
            stack = stack.background(copy, Alignment::CENTER);
        }
    }
    if look.shadow {
        let shade =
            line(black(0.63))
                .a11y_hidden()
                .offset(0.0, pts * 0.04, swiftly_ui::Motion::Instant);
        stack = stack.background(shade, Alignment::CENTER);
    }
    let stack = if look.background {
        // **One box for all lines** (`SubtitlePreview.box`): the same single outline as the player draws.
        let one = sample_style(pts);
        let measure = |t: &str| {
            crate::caption_box::lines_of(cx, t, &one, None, Some(1))
                .0
                .first()
                .copied()
        };
        let texts = [
            swiftly_l10n::tr("Hörst du das auch?"),
            swiftly_l10n::tr("Da hinten am See."),
        ];
        let mut rects: Vec<swiftly_support::subtitle_box::LineRect> = Vec::new();
        let mut block = 0.0_f32;
        for t in texts {
            if let Some(r) = measure(t) {
                block = block.max(r.w);
                rects.push(r);
            }
        }
        let mut y = 0.0;
        for r in &mut rects {
            r.y = y;
            y += r.h;
        }
        for r in &mut rects {
            r.x = (block - r.w) / 2.0;
        }
        let alpha = look.box_opacity.alpha();
        match crate::caption_box::node(cx, crate::caption_box::PREVIEW, &rects, block, pts, alpha) {
            Some(shape) => stack.background(shape, Alignment::TOP),
            None => {
                let (side, up) = crate::caption_box::padding(pts);
                stack
                    .padding(ins(up, side, up, side))
                    .background(crate::caption_box::plain(alpha, pts), Alignment::CENTER)
            }
        }
    } else {
        stack
    };
    let lift = 16.0
        + if look.position == Position::Raised {
            (screen * 0.07) as f32
        } else {
            0.0
        };
    stack
        .padding(ins(0.0, SAMPLE_MARGIN, lift, SAMPLE_MARGIN))
        .frame(Some(w), Some(h), Alignment::BOTTOM)
        .background(
            match preview_picture(cx) {
                Some(id) => Node::image(id, w, h, swiftly_ui::corner::AREA),
                None => Node::rect(Color::new(0.06, 0.07, 0.09, 1.0), swiftly_ui::corner::AREA),
            },
            Alignment::CENTER,
        )
}

/// The subtitle look page (`Sources/iOS/SubtitleLookView.swift`, wide: the Catalyst window is always wide). A pinned header
/// ([`forms::pinned_page`]), under it two columns: the picture with its note on the left (`formWidth` at least, 640 at most,
/// the page margin 28 before it), the rows on the right in a scroll view with 80 of room at its foot; the groups carry the
/// margin themselves. "Stil" and "Gestaltung" open a menu at their button ([`subtitle_menu`]).
pub fn subtitle_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, v: &SubView) -> Node {
    let _place = forms::building_place();
    let place = Fm { place: true, ..*f };
    let f = &place;
    let look = &v.look;
    let on_off = |k: &str, sym: &str, title: &str, on: bool| {
        forms::row_kb(cx, icons, f, k, sym, title, None, Trail::Switch(on), true)
    };
    let quiet = color(color::TEXT_TERTIARY);
    let glyph = |s: Size| Cell {
        text: "A".into(),
        size: s.glyph_size() as f32,
        tint: color(color::TEXT_PRIMARY),
    };
    let word = |t: &'static str| Cell {
        text: swiftly_l10n::tr(t).into(),
        size: 13.0,
        tint: color(color::TEXT_PRIMARY),
    };
    let size_cells: Vec<Cell> = Size::ALL.iter().map(|s| glyph(*s)).collect();
    let colour_cells: Vec<Cell> = SubColour::ALL
        .iter()
        .map(|c| Cell {
            text: "A".into(),
            size: 17.0,
            tint: rgb(c.rgb()),
        })
        .collect();
    let outline_cells: Vec<Cell> = Outline::ALL.iter().map(|o| word(o.name_key())).collect();
    let pos_cells = [
        word(Position::Bottom.name_key()),
        word(Position::Raised.name_key()),
    ];
    let at = |all: &[Size]| all.iter().position(|s| *s == look.size).unwrap_or(1);
    let style_row = forms::row_kb(
        cx,
        icons,
        f,
        "sub.style",
        "text-t",
        swiftly_l10n::tr("Stil"),
        None,
        Trail::ValueUpDown(swiftly_l10n::tr(look.style.name_key()).to_owned()),
        true,
    );
    let position_row = segment_row(
        cx,
        icons,
        f,
        "sub.position.row",
        swiftly_l10n::tr("Position"),
        "align-bottom-simple",
        segments(
            cx,
            f,
            "sub.position",
            &pos_cells,
            usize::from(look.position == Position::Raised),
            70.0,
        ),
    );
    let mut rows = vec![style_row];
    if look.style == Style::Own {
        rows.extend([
            segment_row(
                cx,
                icons,
                f,
                "sub.size.row",
                swiftly_l10n::tr("Größe"),
                "text-aa",
                segments(cx, f, "sub.size", &size_cells, at(&Size::ALL), 48.0),
            ),
            segment_row(
                cx,
                icons,
                f,
                "sub.colour.row",
                swiftly_l10n::tr("Farbe"),
                "palette",
                segments(
                    cx,
                    f,
                    "sub.colour",
                    &colour_cells,
                    SubColour::ALL
                        .iter()
                        .position(|c| *c == look.colour)
                        .unwrap_or(0),
                    48.0,
                ),
            ),
            segment_row(
                cx,
                icons,
                f,
                "sub.outline.row",
                swiftly_l10n::tr("Rand"),
                "textbox",
                segments(
                    cx,
                    f,
                    "sub.outline",
                    &outline_cells,
                    Outline::ALL
                        .iter()
                        .position(|o| *o == look.outline)
                        .unwrap_or(0),
                    70.0,
                ),
            ),
            on_off(
                "sub.shadow",
                "text-shadow",
                swiftly_l10n::tr("Schatten"),
                look.shadow,
            ),
            on_off(
                "sub.background",
                "rectangle.fill",
                swiftly_l10n::tr("Dunkler Hintergrund"),
                look.background,
            ),
        ]);
    } else {
        // The system's own caption look; the row opens the system's page for it (Windows Settings, GNOME Settings).
        rows.push(forms::row_kb(
            cx,
            icons,
            f,
            "sub.system",
            "gear",
            swiftly_l10n::tr("Systemeinstellungen"),
            None,
            Trail::External,
            true,
        ));
    }
    rows.push(position_row);
    let appearance = forms::setting_group_at(
        cx,
        f,
        swiftly_l10n::tr("Aussehen"),
        forms::mac::GROUP_TOP,
        rows,
        forms::mac::HAIRLINE_INSET,
    );
    // "Gestaltung" (a value row and the box; Plex draws every subtitle from its file, so there is nothing to choose).
    let from_file = look.keep_file_style || !v.adjustable;
    let file_name = if from_file {
        swiftly_l10n::tr("Aus der Datei").to_owned()
    } else {
        swiftly_l10n::tr("Immer mein Stil").to_owned()
    };
    let file = forms::row_kb(
        cx,
        icons,
        f,
        "sub.file",
        "file-text",
        swiftly_l10n::tr("Gestaltung"),
        None,
        Trail::ValueUpDown(file_name),
        v.adjustable,
    );
    let fancy = forms::setting_group_at(
        cx,
        f,
        swiftly_l10n::tr("Aufwendige Untertitel"),
        forms::mac::GROUP_TOP,
        vec![file],
        forms::mac::HAIRLINE_INSET,
    );
    // The reset card is one plain row, 52 high on the Catalyst picture (reference is now Catalyst build 61: card 668-720 in the
    // scrolled-down picture): no first-row hairline pushed out of the card, so the text sits 1 pt lower than in a group of rows.
    let reset = forms::row_kb(
        cx,
        icons,
        f,
        "sub.reset",
        "arrow-counter-clockwise",
        swiftly_l10n::tr("Zurücksetzen"),
        None,
        Trail::None,
        !look.is_standard(),
    );
    let reset = forms::card_mac_plain(vec![reset]).padding(ins(24.0, 0.0, 0.0, 0.0));
    // The two columns: `HStack(spacing: xl + xs)` of the picture (28 before it, `formWidth` to 640 wide) and the rows; both
    // flexible, so they share the width. The rows' scroll view keeps 80 under its last group.
    let margin = forms::PLACE_MARGIN;
    let gap = 28.0;
    let width = forms::page_width(env);
    // Two columns only where each fits at the form's width (`SubtitleLookView.twoColumns`). Beside the profile list they often
    // do not: then the picture stands still over the rows and only the rows scroll.
    let form = swiftly_design::tokens_generated::desktop::SIZE_FORM_WIDTH;
    let stacked = width < margin + 2.0 * form + gap;
    let (left_w, rows_w) = if stacked {
        (
            (width - 2.0 * margin).clamp(200.0, form).floor(),
            width.min(swiftly_design::tokens_generated::desktop::SIZE_READ_WIDTH),
        )
    } else {
        let left = (((width - gap) / 2.0 - margin).clamp(420.0, 640.0)).floor();
        (left, (width - margin - left - gap).max(200.0))
    };
    let screen = crate::subtitle_style::screen_pt(env.size.w, env.size.h);
    let note = |s: &str| label(cx, s, 12.0, 400, quiet, None, swiftly_text::Align::Start);
    let words = wide(
        note(swiftly_l10n::tr(
            "Gilt für Untertitel aus Text. Die von Blu-rays sind Bilder und bleiben, wie sie sind.",
        )),
        Alignment::LEADING,
    );
    let picture = preview(cx, look, left_w, screen);
    // The note stands under the picture, in one column under the first group.
    let (left, groups) = if stacked {
        let words = words.padding(ins(8.0, 0.0, 0.0, 0.0));
        (picture, vec![appearance, words, fancy, reset])
    } else {
        let words = words.frame(Some(left_w), None, Alignment::LEADING);
        (
            Node::vstack(Align::Start, Some(8.0), vec![picture, words]),
            vec![appearance, fancy, reset],
        )
    };
    let left = left
        .frame(Some(left_w), None, Alignment::TOP_LEADING)
        .padding(ins(0.0, margin, 0.0, 0.0));
    let rows = Node::vstack(Align::Start, Some(0.0), groups)
        .padding(ins(0.0, margin, 80.0, margin))
        .frame(Some(rows_w), None, Alignment::TOP_LEADING);
    let scroll = Node::scroll(Axis::Vertical, None, rows).key("form-scroll");
    // The ground runs out under the picture: a 20 pt fade at the top of the rows (`SwiftlyPending.lookFadeHeight`).
    let base = color(color::SURFACE_MARK);
    let fade = Node::flexible()
        .paint(swiftly_ui::Paint::Linear {
            gradient: swiftly_render::LinearGradient::vertical(
                base,
                Color::new(base.r, base.g, base.b, 0.0),
            ),
            radius: 0.0,
        })
        .frame(Some(rows_w), Some(20.0), Alignment::TOP);
    let right = fill_frame(scroll, Alignment::TOP_LEADING)
        .overlay(fade, Alignment::TOP)
        .frame(Some(rows_w), None, Alignment::TOP_LEADING);
    let right = fill_frame(right, Alignment::TOP_LEADING);
    let body = if stacked {
        Node::vstack(Align::Start, Some(0.0), vec![left, right])
    } else {
        Node::hstack(
            Align::Start,
            Some(gap),
            vec![
                fill_frame(left, Alignment::TOP_LEADING).frame(
                    Some(margin + left_w),
                    None,
                    Alignment::TOP_LEADING,
                ),
                right,
            ],
        )
    };
    let at = swiftly_ui::window_rows::page_rect(env.size);
    let strip = v.undo.then(|| {
        /// `SwiftlyPending.undoCardHeight`.
        const BAR_H: f32 = 52.0;
        const BELOW: f32 = 12.0;
        let undo = forms::tappable(
            label(
                cx,
                swiftly_l10n::tr("Rückgängig"),
                15.0,
                400,
                color(color::TEXT_SECONDARY),
                Some(1),
                swiftly_text::Align::End,
            )
            .frame(None, Some(forms::PINNED_ROW_H), Alignment::CENTER),
            f,
            "sub.undo",
            8.0,
        )
        .hover_grow();
        let bar = Node::hstack(
            Align::Center,
            Some(12.0),
            vec![
                label(
                    cx,
                    swiftly_l10n::tr("Zurückgesetzt"),
                    15.0,
                    600,
                    color(color::TEXT_PRIMARY),
                    Some(1),
                    swiftly_text::Align::Start,
                ),
                Node::rest(),
                undo,
            ],
        )
        .padding(ins(0.0, 16.0, 0.0, 16.0))
        .frame(None, Some(BAR_H), Alignment::CENTER)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), swiftly_ui::corner::CARD),
            Alignment::CENTER,
        );
        // `.move(edge: .bottom)` with the fade, in and out: its whole height with the air under it.
        let bar = bar
            // The strip belongs to the window's page: it stands at its foot.
            .padding(ins(
                0.0,
                at.x + margin,
                env.size.h - at.max_y() + BELOW,
                env.size.w - at.max_x() + margin,
            ))
            .offset(0.0, 0.0, swiftly_ui::feel::change())
            .appear_offset(0.0, BAR_H + BELOW)
            .exit_offset(0.0, BAR_H + BELOW)
            .appear_from(1.0, 0.0)
            .exit_to(1.0, 0.0)
            .key("undo-strip");
        fill_frame(bar, Alignment::BOTTOM)
    });
    let ask = v.ask.then(|| look_reset_dialog(cx, env, v.ask_at));
    // One shape with and without either: the strip stays the same node when the box opens over it.
    let slot = |n: Option<Node>| n.unwrap_or_else(|| Node::fixed(0.0, 0.0));
    let overlay = Some(Node::zstack(
        Alignment::CENTER,
        vec![slot(strip), slot(ask)],
    ));
    forms::pinned_page(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Untertitel"),
        body,
        overlay,
    )
}

/// The entries of the menu of "Stil" or "Gestaltung" (`key`: the row's) with the name of the row.
pub(crate) fn subtitle_menu(
    key: &str,
    v: &SubView,
) -> (&'static str, Vec<swiftly_ui::window_rows::Entry<'static>>) {
    let look = &v.look;
    let (title, entries): (_, Vec<(&'static str, bool)>) = if key == "sub.file" {
        let from_file = look.keep_file_style || !v.adjustable;
        (
            swiftly_l10n::tr("Gestaltung"),
            vec![
                (swiftly_l10n::tr("Aus der Datei"), from_file),
                (swiftly_l10n::tr("Immer mein Stil"), !from_file),
            ],
        )
    } else {
        (
            swiftly_l10n::tr("Stil"),
            Style::ALL
                .iter()
                .map(|st| (swiftly_l10n::tr(st.name_key()), *st == look.style))
                .collect(),
        )
    };
    let entries = entries
        .into_iter()
        .enumerate()
        .map(|(i, (label, selected))| swiftly_ui::window_rows::Entry {
            key: format!("sub.pick.{i}"),
            label,
            selected,
        })
        .collect();
    (title, entries)
}

// ---- Header editor --------------------------------------------------------------------------------------------------

/// What the header editor draws.
#[derive(Clone, PartialEq, Default)]
pub struct HeaderView {
    /// "Erweitert" is open.
    pub open: bool,
    /// Name and value of every row.
    pub rows: Vec<(String, String)>,
    /// The field with the keyboard: row and `true` for the value.
    pub focus: Option<(usize, bool)>,
    /// "Sichern" is offered (the rows differ from the saved ones).
    pub save: bool,
    /// What the shared editor of the focused row shows (caret, selection, composition).
    pub edit: Option<swiftly_text::Display>,
}

/// Sign-in has a disclosure row. Settings opens the editor through the "Eigene Header" row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeaderEditorPlacement {
    /// Show the sign-in form's own disclosure.
    SignIn,
    /// Use the parent settings row as the disclosure and offer to save edits.
    Settings,
}

/// `AdvancedSection`: the explanation, per header its name and value side by side with an x, and "Header hinzufügen". Keys are
/// `{prefix}.toggle|add|save|del.i|name.i|val.i`.
pub fn header_editor(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    prefix: &str,
    v: &HeaderView,
    placement: HeaderEditorPlacement,
) -> Node {
    let k = |s: &str| format!("{prefix}.{s}");
    let small = |s: &str, tone| reading(cx, s, 13.0, 0.0, tone);
    let mut col = Vec::new();
    if placement == HeaderEditorPlacement::SignIn {
        let word = crate::home::text_onest(
            cx,
            swiftly_l10n::tr("Erweitert"),
            style(13.0, 400),
            color::TEXT_SECONDARY,
            Some(1),
            swiftly_text::Align::Center,
        );
        let arrow = if v.open { "caret-down" } else { "caret-right" };
        let toggle = forms::tappable(
            Node::hstack(
                Align::Center,
                Some(4.0),
                vec![
                    word,
                    icons.node(arrow, 11.0, true, color(color::TEXT_SECONDARY)),
                ],
            )
            .frame(None, Some(44.0), Alignment::CENTER),
            f,
            &k("toggle"),
            8.0,
        )
        .hover_grow();
        col.push(wide(toggle, Alignment::CENTER));
    }
    if v.open {
        let intro = if placement == HeaderEditorPlacement::SignIn {
            swiftly_l10n::tr(
                "Nur nötig, wenn vor deinem Server noch ein Dienst sitzt, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse.",
            )
        } else {
            swiftly_l10n::tr(
                "Für einen Dienst vor deinem Server, etwa Cloudflare Access, Authelia oder Pangolin. Swiftly schickt die Header nur an diese Adresse.",
            )
        };
        col.push(small(intro, color::TEXT_TERTIARY));
        for (i, (name, value)) in v.rows.iter().enumerate() {
            let del = forms::tappable(
                icons
                    .node("x", 18.0, true, color(color::TEXT_TERTIARY))
                    .frame(Some(44.0), Some(44.0), Alignment::CENTER)
                    .a11y_label(
                        swiftly_ui::a11y::Role::Button,
                        swiftly_l10n::tr("Header entfernen"),
                    ),
                f,
                &k(&format!("del.{i}")),
                22.0,
            )
            .hover_grow();
            let input = |key: String, words: &str, typed: &str, secret: bool| {
                crate::login_flow::cat_field(
                    cx,
                    icons,
                    f,
                    &key,
                    "",
                    words,
                    typed,
                    secret,
                    v.focus == Some((i, secret)),
                    v.edit.as_ref(),
                    None,
                )
            };
            let mut one = vec![Node::hstack(
                Align::Center,
                Some(8.0),
                vec![
                    input(
                        k(&format!("name.{i}")),
                        swiftly_l10n::tr("Name"),
                        name,
                        false,
                    ),
                    input(
                        k(&format!("val.{i}")),
                        swiftly_l10n::tr("Wert"),
                        value,
                        true,
                    ),
                    del,
                ],
            )];
            if swiftly_jellyfin::OwnHeaders::is_locked(name) {
                one.push(small(
                    swiftly_l10n::tr("Den setzt Swiftly selbst."),
                    crate::look_glow::warning(),
                ));
            }
            col.push(
                wide(
                    Node::vstack(Align::Start, Some(8.0), one),
                    Alignment::LEADING,
                )
                .padding(ins(4.0, 0.0, 0.0, 0.0)),
            );
        }
        col.push(
            crate::login_flow::secondary(
                cx,
                icons,
                f,
                &k("add"),
                swiftly_l10n::tr("Header hinzufügen"),
                Some("plus"),
            )
            .padding(ins(4.0, 0.0, 0.0, 0.0)),
        );
    }
    if placement == HeaderEditorPlacement::Settings && v.save {
        // 24 under the section, not its own 8.
        col.push(
            crate::login_flow::cat_primary(cx, f, &k("save"), swiftly_l10n::tr("Sichern"), true)
                .padding(ins(16.0, 0.0, 0.0, 0.0)),
        );
    }
    wide(
        Node::vstack(Align::Start, Some(8.0), col),
        Alignment::LEADING,
    )
}

/// "Eigene Header" (`OwnHeadersPage`): the editor in one centred column of `formWidth`.
pub fn headers_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, v: &HeaderView) -> Node {
    let editor = header_editor(cx, icons, f, "oh", v, HeaderEditorPlacement::Settings);
    form_page(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Eigene Header"),
        vec![editor],
        40.0,
    )
}

/// A page of the settings window over its whole width (`settingsWindow` in `PageFrames.swift`), `foot` free at its end.
fn form_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    title: &str,
    rows: Vec<Node>,
    foot: f32,
) -> Node {
    let margin = forms::PLACE_MARGIN;
    let column = Node::vstack(Align::Start, Some(0.0), rows)
        .padding(ins(8.0, margin, foot, margin))
        .frame(Some(forms::page_width(env)), None, Alignment::TOP_LEADING);
    let centred = fill_frame(column, Alignment::TOP);
    let body = fill_frame(
        Node::scroll(Axis::Vertical, None, centred).key("form-scroll"),
        Alignment::TOP,
    );
    forms::pinned_page(cx, icons, env, f, title, body, None)
}

// ---- Seerr ----------------------------------------------------------------------------------------------------------

/// What the Seerr page draws.
#[derive(Clone, PartialEq)]
pub struct SeerrView {
    /// The connection.
    pub conn: crate::seerr_link::SeerrConn,
    /// Address, name and password as typed.
    pub fields: [String; 3],
    /// The field with the keyboard.
    pub focus: Option<usize>,
    /// What the shared editor of the focused field shows (caret, selection, composition).
    pub edit: Option<swiftly_text::Display>,
    /// The headers for the service in front of Seerr.
    pub headers: HeaderView,
    /// What the core's sign-in screen says (`SeerrSetupVm::link_info`); `None` where the link has no such screen.
    pub status: Option<crate::seerr_link::SeerrStatus>,
    /// The switch "Ankunft-Hinweise anzeigen" (`seerrArrivalHint`).
    pub arrival: bool,
    /// The chosen way of the manual sign-in, none until a person or the account's kind chose.
    pub way: Option<swiftly_seerr::SignInMethod>,
    /// How far the spinner of the loading line has turned (0 to 1).
    pub turn: f32,
}

/// The icon of the status row for each state (`SeerrSettingsView.symbol`).
fn link_symbol(state: swiftly_vm::LinkState) -> &'static str {
    use swiftly_vm::LinkState::*;
    match state {
        SignedIn => "check-circle",
        Unreachable => "wifi-x",
        Detecting => "magnifying-glass",
        Failed | Manual => "circle-user",
        NeedsPassword => "lock",
        NeedsAddress => "link",
    }
}

/// `SeerrSettingsView` as Catalyst draws it: the pinned header, then one column of `formWidth` (28 in from its sides),
/// centred: the intro, the status group, the one field or two the core asks for and the "Modus" picker. The manual mode adds
/// the connected group or the sign-in form under the status.
pub fn seerr_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, v: &SeerrView) -> Node {
    if v.status.is_none() && f.form != Form::Desktop {
        return shell(
            cx,
            icons,
            env,
            f,
            "Seerr",
            vec![vec![Node::vstack(
                Align::Start,
                Some(0.0),
                seerr_rows(cx, icons, f, v),
            )]],
            None,
        );
    }
    let rows = seerr_rows(cx, icons, f, v);
    form_page(cx, icons, env, f, swiftly_l10n::tr("Seerr"), rows, 80.0)
}

/// The Seerr form rows of the page.
fn seerr_rows(cx: &Cx, icons: &Icons, f: &Fm, v: &SeerrView) -> Vec<Node> {
    let Some(st) = &v.status else {
        return seerr_plain_rows(cx, icons, f, v);
    };
    let _place = forms::building_place();
    let place = Fm { place: true, ..*f };
    let f = &place;
    let info = &st.info;
    // `SeerrSettingsView`: the sentence under the status is `fontQuiet` (text.secondary).
    let quiet = color(color::TEXT_SECONDARY);
    let mut col: Vec<Node> = vec![wide(
        label_pitch(
            cx,
            swiftly_l10n::tr(
                "Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen.",
            ),
            15.0,
            color(color::TEXT_SECONDARY),
            19.5,
        ),
        Alignment::LEADING,
    )];
    if !st.opened {
        col.push(seerr_loading(cx, v.turn, swiftly_l10n::tr("Sucht Seerr…")));
    } else {
        let mut rows = vec![forms::row_ex(
            cx,
            icons,
            f,
            "seerr.status",
            link_symbol(info.state),
            swiftly_l10n::tr("Anmeldung"),
            None,
            Trail::Value(info.status.clone()),
            true,
            false,
        )];
        if info.state == swiftly_vm::LinkState::Unreachable
            || (info.mode == swiftly_seerr::SeerrMode::Auto
                && info.state == swiftly_vm::LinkState::Failed)
        {
            rows.push(forms::row_kb(
                cx,
                icons,
                f,
                "seerr.retry",
                "arrow-clockwise",
                swiftly_l10n::tr("Erneut versuchen"),
                None,
                Trail::None,
                true,
            ));
        }
        col.push(forms::setting_group_at(
            cx,
            f,
            swiftly_l10n::tr("Status"),
            forms::mac::GROUP_TOP + 25.5,
            rows,
            forms::mac::HAIRLINE_INSET,
        ));
        // Why it did not work: a sentence under the row.
        if let Some(d) = &info.detail {
            col.push(
                wide(label_pitch(cx, d, 12.0, quiet, 16.5), Alignment::LEADING)
                    .padding(ins(8.0, 0.0, 0.0, 0.0)),
            );
        }
        // Automatic mode asks only for what is missing.
        if info.mode == swiftly_seerr::SeerrMode::Auto && (info.asks_address || info.asks_password)
        {
            // `SwiftlyField.app`: the sign-in's 52 high field (`login_flow::cat_field`).
            let input = |i: usize, sym: &str, ph: &str, secret: bool| {
                crate::login_flow::cat_field_in(
                    cx,
                    icons,
                    f,
                    &format!("seerr.f{i}"),
                    sym,
                    ph,
                    &v.fields[i],
                    secret,
                    v.focus == Some(i),
                    v.edit.as_ref(),
                    None,
                    true,
                )
            };
            let mut form = Vec::new();
            if info.asks_address {
                form.push(input(
                    0,
                    "link",
                    swiftly_l10n::tr("seerr.example.de"),
                    false,
                ));
            }
            if info.asks_password {
                form.push(input(2, "lock", swiftly_l10n::tr("Passwort"), true));
            }
            if let Some(e) = &st.error {
                form.push(wide(
                    label(
                        cx,
                        e,
                        12.0,
                        400,
                        color(color::STATE_ERROR),
                        None,
                        swiftly_text::Align::Start,
                    ),
                    Alignment::LEADING,
                ));
            }
            if (!info.asks_address || !v.fields[0].is_empty())
                && (!info.asks_password || !v.fields[2].is_empty())
            {
                form.push(crate::login_flow::cat_primary(
                    cx,
                    f,
                    "seerr.auto",
                    swiftly_l10n::tr("Anmelden"),
                    true,
                ));
            }
            col.push(Node::vstack(Align::Start, Some(12.0), form).padding(ins(9.5, 0.0, 0.0, 0.0)));
        }
        let modes: Vec<Node> = info
            .modes
            .iter()
            .enumerate()
            .map(|(i, m)| {
                forms::entry_row(
                    cx,
                    icons,
                    f,
                    &format!("seerr.mode.{i}"),
                    &m.title,
                    m.mode == info.mode,
                    51.5,
                )
            })
            .collect();
        col.push(forms::setting_group_at(
            cx,
            f,
            swiftly_l10n::tr("Modus"),
            forms::mac::GROUP_TOP + 24.0,
            modes,
            forms::mac::HAIRLINE_INSET,
        ));
        // The form belongs to the manual mode and stands under the picker. What is connected can be disconnected in both (F-589);
        // where the Engine answers itself, another address belongs to the manual mode.
        if info.mode == swiftly_seerr::SeerrMode::Manual || v.conn.connected && !v.conn.by_engine {
            col.push(seerr_manual(cx, icons, f, v, st));
        }
    }
    col
}

/// `loadingLine`: the spinner and what is being done.
fn seerr_loading(cx: &Cx, turn: f32, words: &str) -> Node {
    wide(
        Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                crate::server_admin_pages::spinner(turn).key("seerr:spinner"),
                label(
                    cx,
                    words,
                    15.0,
                    400,
                    color(color::TEXT_SECONDARY),
                    Some(1),
                    swiftly_text::Align::Start,
                ),
            ],
        ),
        Alignment::LEADING,
    )
    .padding(ins(24.0, 0.0, 0.0, 0.0))
}

/// The address that is set up, shortened in its middle, and "Adresse ändern" where it may be changed.
fn seerr_known(cx: &Cx, f: &Fm, address: &str, editable: bool) -> Node {
    let st = swiftly_text::TextStyle::from(style(15.0, 400)).with_middle();
    let quiet = color(color::TEXT_SECONDARY);
    let mut line = vec![
        Node::text(cx, address, &st, quiet, Some(1), swiftly_text::Align::Start).key("seerr.known"),
        Node::rest(),
    ];
    if editable {
        let words = label(
            cx,
            swiftly_l10n::tr("Adresse ändern"),
            15.0,
            400,
            color(color::TEXT_PRIMARY),
            Some(1),
            swiftly_text::Align::Start,
        );
        line.push(forms::tappable_kb(words, f, "seerr.edit", 8.0).layout_priority(1.0));
    }
    wide(
        Node::hstack(Align::Center, Some(12.0), line),
        Alignment::LEADING,
    )
}

/// The group "Anmelden": one row per way, the check in front of the chosen one. The group brings its own margin inside
/// the form's, and its rows have no hairline.
fn seerr_ways(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    ways: &[&swiftly_vm::SetupMethodRow],
    chosen: Option<swiftly_seerr::SignInMethod>,
) -> Node {
    let row = |(i, way): (usize, &&swiftly_vm::SetupMethodRow)| {
        let tone = if Some(way.method) == chosen {
            color(color::TEXT_PRIMARY)
        } else {
            Color::CLEAR
        };
        let look = Node::hstack(
            Align::Center,
            Some(8.0),
            vec![
                icons
                    .node("check", 17.0, true, tone)
                    .frame(Some(20.0), None, Alignment::CENTER),
                label(
                    cx,
                    &way.title,
                    15.0,
                    400,
                    color(color::TEXT_PRIMARY),
                    Some(1),
                    swiftly_text::Align::Start,
                )
                .key(format!("seerr.way.{i}.title").as_str()),
                // An equal share for the spacer cut the words with half the row free.
                Node::rest(),
            ],
        )
        .padding(ins(0.0, 16.0, 0.0, 16.0))
        .frame(None, Some(44.0), Alignment::LEADING);
        forms::tappable_kb(
            wide(look, Alignment::LEADING),
            f,
            &format!("seerr.way.{i}"),
            0.0,
        )
        .hover_surface(
            rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            0.0,
        )
        .press_style(swiftly_ui::interact::PressStyle::Row)
    };
    let rows = ways.iter().enumerate().map(row).collect();
    forms::setting_group_at(
        cx,
        f,
        swiftly_l10n::tr("Anmelden"),
        forms::mac::GROUP_TOP,
        vec![Node::vstack(Align::Start, Some(0.0), rows)],
        forms::mac::HAIRLINE_INSET,
    )
    .padding(ins(0.0, forms::PLACE_MARGIN, 0.0, forms::PLACE_MARGIN))
}

/// The part under the status: the connected group (in both modes), or the manual mode's sign-in form of the core (`SeerrSetupInfo`).
fn seerr_manual(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    v: &SeerrView,
    st: &crate::seerr_link::SeerrStatus,
) -> Node {
    let mut col = Vec::new();
    if v.conn.connected && !st.changing {
        let mut rows = vec![forms::row_ex(
            cx,
            icons,
            f,
            "seerr.addr",
            "link",
            &v.conn.address,
            None,
            Trail::None,
            true,
            false,
        )];
        // The Swiftly Engine answers itself: nothing to disconnect, but a Seerr of one's own can take over.
        let (key, sym, words) = if v.conn.by_engine {
            ("seerr.edit", "link", swiftly_l10n::tr("Adresse ändern"))
        } else {
            (
                "seerr.off",
                "x-circle",
                swiftly_l10n::tr("Verbindung trennen"),
            )
        };
        rows.push(forms::row_kb(
            cx,
            icons,
            f,
            key,
            sym,
            words,
            None,
            Trail::Chevron,
            true,
        ));
        col.push(forms::setting_group_at(
            cx,
            f,
            swiftly_l10n::tr("Verbunden"),
            forms::mac::GROUP_TOP + 24.0,
            rows,
            forms::mac::HAIRLINE_INSET,
        ));
        if st.info.mode == swiftly_seerr::SeerrMode::Manual {
            col.push(forms::setting_group_at(
                cx,
                f,
                swiftly_l10n::tr("Home"),
                forms::mac::GROUP_TOP + 24.0,
                vec![forms::row_kb(
                    cx,
                    icons,
                    f,
                    "seerr.arrival",
                    "bell-dot",
                    swiftly_l10n::tr("Ankunft-Hinweise anzeigen"),
                    None,
                    Trail::Switch(v.arrival),
                    true,
                )],
                forms::mac::HAIRLINE_INSET,
            ));
        }
    } else if v.conn.busy || st.working() {
        // While it signs in the page says so in place of the form.
        let words = st.setup.busy.as_deref();
        col.push(seerr_loading(
            cx,
            v.turn,
            words.unwrap_or_else(|| swiftly_l10n::tr("Melde an…")),
        ));
    } else if let Some(words) = &st.setup.not_set_up {
        let quiet = color(color::TEXT_SECONDARY);
        col.push(
            wide(
                label_pitch(cx, words, 15.0, quiet, 19.5),
                Alignment::LEADING,
            )
            .padding(ins(24.0, 0.0, 0.0, 0.0)),
        );
    } else {
        let input = |i: usize, sym: &str, ph: &str, secret: bool| {
            // `SwiftlyField.app`, like the automatic form above and the sign-in: one field component and one radius for address, name and password.
            crate::login_flow::cat_field_in(
                cx,
                icons,
                f,
                &format!("seerr.f{i}"),
                sym,
                ph,
                &v.fields[i],
                secret,
                v.focus == Some(i),
                v.edit.as_ref(),
                None,
                true,
            )
        };
        let chosen = st.way(v.way);
        let mut form = Vec::new();
        if st.setup.entry == swiftly_vm::SetupEntry::AskAddress {
            form.push(input(
                0,
                "link",
                swiftly_l10n::tr("seerr.example.de"),
                false,
            ));
            form.push(header_editor(
                cx,
                icons,
                f,
                "sh",
                &v.headers,
                HeaderEditorPlacement::SignIn,
            ));
        } else if let Some(known) = &st.setup.address {
            form.push(seerr_known(cx, f, known, st.setup.can_edit_address));
        }
        let ways = st.ways();
        if ways.len() > 1 {
            form.push(seerr_ways(cx, icons, f, &ways, chosen.map(|w| w.method)));
        }
        if let Some(words) = chosen.and_then(|w| w.user_label.as_ref()) {
            form.push(input(1, "user", words, false));
        }
        if chosen.is_some_and(|w| w.needs_password) {
            form.push(input(2, "lock", swiftly_l10n::tr("Passwort"), true));
        }
        if let Some(e) = &st.error {
            form.push(wide(
                label(
                    cx,
                    e,
                    12.0,
                    400,
                    color(color::STATE_ERROR),
                    None,
                    swiftly_text::Align::Start,
                ),
                Alignment::LEADING,
            ));
        }
        // No greyed button: while something is missing there is nothing to press.
        if chosen.is_some_and(|w| st.ready(w, &v.fields)) {
            form.push(
                crate::login_flow::cat_primary(
                    cx,
                    f,
                    "seerr.go",
                    swiftly_l10n::tr("Anmelden"),
                    true,
                )
                .padding(ins(8.0, 0.0, 0.0, 0.0)),
            );
        }
        form.push(forms::note(
            cx,
            f,
            swiftly_l10n::tr("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr."),
            false,
            false,
        ));
        col.push(Node::vstack(Align::Start, Some(12.0), form).padding(ins(24.0, 0.0, 0.0, 0.0)));
    }
    Node::vstack(Align::Start, Some(0.0), col)
}

/// The page of a link without the core's sign-in screen (the demo).
fn seerr_plain_rows(cx: &Cx, icons: &Icons, f: &Fm, v: &SeerrView) -> Vec<Node> {
    let mut col = vec![wide(
        label(cx, swiftly_l10n::tr("Mit Seerr zeigt die Suche auch Titel, die noch nicht auf deinem Server sind, und du kannst sie anfragen."), 15.0, 400, color(color::TEXT_SECONDARY), None, swiftly_text::Align::Start),
        Alignment::LEADING,
    )
    .padding(ins(8.0, 0.0, 0.0, 0.0))];
    if v.conn.connected {
        let mut rows = vec![forms::row_ex(
            cx,
            icons,
            f,
            "seerr.addr",
            "link",
            &v.conn.address,
            None,
            Trail::Value(v.conn.session.clone()),
            true,
            false,
        )];
        rows.push(forms::row_kb(
            cx,
            icons,
            f,
            "seerr.off",
            "x-circle",
            swiftly_l10n::tr("Verbindung trennen"),
            None,
            Trail::Chevron,
            true,
        ));
        col.push(forms::setting_group(
            cx,
            f,
            swiftly_l10n::tr("Verbunden"),
            // `SettingGroup(title:)` carries `groupTop`, and the page adds `Spacing.xl` above it.
            forms::mac::GROUP_TOP + 24.0,
            rows,
        ));
    } else {
        let input = |i: usize, sym: &str, ph: &str, secret: bool| {
            // `SwiftlyField.app`, like the automatic form above and the sign-in: one field component and one radius for address, name and password.
            crate::login_flow::cat_field_in(
                cx,
                icons,
                f,
                &format!("seerr.f{i}"),
                sym,
                ph,
                &v.fields[i],
                secret,
                v.focus == Some(i),
                v.edit.as_ref(),
                None,
                true,
            )
        };
        let mut form = vec![
            input(0, "plug", swiftly_l10n::tr("seerr.example.de"), false),
            input(1, "user", swiftly_l10n::tr("Benutzername"), false),
            input(2, "lock", swiftly_l10n::tr("Passwort"), true),
            header_editor(
                cx,
                icons,
                f,
                "sh",
                &v.headers,
                HeaderEditorPlacement::SignIn,
            ),
        ];
        if let Some(e) = &v.conn.error {
            form.push(
                wide(
                    label(
                        cx,
                        e,
                        12.0,
                        400,
                        color(color::STATE_ERROR),
                        None,
                        swiftly_text::Align::Start,
                    ),
                    Alignment::LEADING,
                )
                .padding(ins(2.0, 0.0, 0.0, 0.0)),
            );
        }
        // No greyed button: while something is missing there is nothing to press.
        if v.fields.iter().all(|s| !s.is_empty()) {
            form.push(
                forms::button(
                    cx,
                    icons,
                    f,
                    "seerr.go",
                    if v.conn.busy {
                        swiftly_l10n::tr("Verbinde…")
                    } else {
                        swiftly_l10n::tr("Verbinden")
                    },
                    Some("plug"),
                    true,
                    false,
                    true,
                )
                .padding(ins(8.0, 0.0, 0.0, 0.0)),
            );
        }
        form.push(forms::note(
            cx,
            f,
            swiftly_l10n::tr("Swiftly speichert dein Passwort nicht, nur die Anmeldung bei Seerr."),
            false,
            false,
        ));
        col.push(
            wide(
                Node::vstack(Align::Start, Some(12.0), form),
                Alignment::LEADING,
            )
            .padding(ins(26.0, 0.0, 0.0, 0.0)),
        );
    }
    col
}

// ---- Supporter key ---------------------------------------------------------------------------------------------------

/// Where the support page stands. One state for the whole page; the transitions are the screen's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStage {
    /// The key field; `refused` after a key that did not count.
    Entering {
        /// The last key did not count.
        refused: bool,
    },
    /// The key field after a key that counts but could not be written to the disk: the sentence under the field.
    NotSaved(&'static str),
    /// A key counts (just entered, or stored from an earlier start): plan word ("Monatlich" / "Für immer") and the
    /// name in the key.
    Thanks {
        /// "Monatlich" or "Für immer".
        plan: &'static str,
        /// The name in the key.
        name: Option<String>,
    },
}

/// What the support page draws.
#[derive(Clone, PartialEq)]
pub struct SupportView {
    /// Where the page stands.
    pub stage: KeyStage,
    /// The key as typed.
    pub text: String,
    /// The field has the keyboard.
    pub focus: bool,
    /// What the shared editor of the field shows (caret, selection, composition).
    pub edit: Option<swiftly_text::Display>,
    /// Getting the support from another device.
    #[cfg(feature = "share")]
    pub connect: crate::share_link::ConnectState,
    /// Giving the support to other devices.
    #[cfg(feature = "share")]
    pub give: crate::share_give::GiveView,
}

/// The QR code on its light card, dark on light as every camera expects it, with the quiet edge of four modules.
#[cfg(feature = "share")]
fn qr_card(link: &str) -> Option<Node> {
    const MODULE: f32 = 6.0;
    let rows = crate::share_link::qr_rows(link)?
        .into_iter()
        .map(|runs| {
            let parts = runs
                .into_iter()
                .enumerate()
                .map(|(i, n)| {
                    let w = n as f32 * MODULE;
                    if i % 2 == 0 {
                        Node::fixed(w, MODULE)
                    } else {
                        Node::rect(color(color::SURFACE_BASE), 0.0).frame(
                            Some(w),
                            Some(MODULE),
                            Alignment::CENTER,
                        )
                    }
                })
                .collect();
            Node::hstack(Align::Start, Some(0.0), parts)
        })
        .collect();
    let edge = 4.0 * MODULE;
    Some(
        Node::vstack(Align::Start, Some(0.0), rows)
            .padding(ins(edge, edge, edge, edge))
            .background(
                Node::rect(color(color::TEXT_PRIMARY), 16.0),
                Alignment::CENTER,
            ),
    )
}

/// The page while this device waits for the other one: the QR code, the short code in its ring, the time left.
#[cfg(feature = "share")]
fn connect_body(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    step: &crate::share_link::ConnectStep,
) -> Vec<Node> {
    use crate::share_link::ConnectStep as S;
    let line = |s: &str, c| {
        wide(
            label(
                cx,
                s,
                15.0,
                400,
                color(c),
                None,
                swiftly_text::Align::Center,
            ),
            Alignment::CENTER,
        )
    };
    let mut col = Vec::new();
    match step {
        S::Closed | S::Done => {}
        S::Opening => col.push(
            line(swiftly_l10n::tr("Code wird geholt"), color::TEXT_SECONDARY)
                .padding(ins(40.0, 0.0, 0.0, 0.0)),
        ),
        S::Showing { code, link, left } => {
            col.push(
                line(
                    swiftly_l10n::tr(
                        "Scann den Code mit dem Handy, auf dem du Unterstützer bist. Oder tipp ihn dort im Profil unter „Verbundene Geräte“ ein.",
                    ),
                    color::TEXT_SECONDARY,
                )
                .padding(ins(10.0, 0.0, 0.0, 0.0)),
            );
            if let Some(card) = qr_card(link) {
                col.push(wide(card, Alignment::CENTER).padding(ins(26.0, 0.0, 0.0, 0.0)));
            }
            col.push(crate::login_screen::code_ring(
                f,
                crate::login_screen::code_fields(cx, f, code),
                *left,
            ));
            col.push(
                line(
                    &crate::login_screen::waiting_for_approval(*left),
                    color::TEXT_SECONDARY,
                )
                .padding(ins(22.0, 0.0, 0.0, 0.0)),
            );
        }
        S::Failed(why) => {
            col.push(line(why, color::STATE_ERROR).padding(ins(40.0, 0.0, 0.0, 0.0)));
            col.push(
                wide(
                    forms::button(
                        cx,
                        icons,
                        f,
                        "connect.open",
                        swiftly_l10n::tr("Neuen Code holen"),
                        None,
                        true,
                        false,
                        true,
                    ),
                    Alignment::CENTER,
                )
                .padding(ins(22.0, 0.0, 0.0, 0.0)),
            );
        }
    }
    col
}

/// A line of the pages about other devices, in the middle.
#[cfg(feature = "share")]
fn middle_line(cx: &Cx, s: &str, size: f32, weight: u16, c: swiftly_design::Colour) -> Node {
    wide(
        label(
            cx,
            s,
            size,
            weight,
            color(c),
            None,
            swiftly_text::Align::Center,
        ),
        Alignment::CENTER,
    )
}

/// A device in the middle of the page: its symbol, one sentence, one line under it.
#[cfg(feature = "share")]
fn device_words(cx: &Cx, icons: &Icons, symbol: &str, title: &str, line: &str) -> Vec<Node> {
    vec![
        wide(
            icons.node(symbol, 34.0, true, color(color::TEXT_SECONDARY)),
            Alignment::CENTER,
        )
        .padding(ins(40.0, 0.0, 0.0, 0.0)),
        middle_line(cx, title, 20.0, 700, color::TEXT_PRIMARY).padding(ins(16.0, 0.0, 0.0, 0.0)),
        middle_line(cx, line, 15.0, 400, color::TEXT_SECONDARY).padding(ins(8.0, 0.0, 0.0, 0.0)),
    ]
}

/// A button of these pages, in the middle.
#[cfg(feature = "share")]
fn middle_button(cx: &Cx, icons: &Icons, f: &Fm, key: &str, title: &str, primary: bool) -> Node {
    wide(
        forms::button(cx, icons, f, key, title, None, primary, false, true),
        Alignment::CENTER,
    )
}

/// "Verbundene Geräte": the list, and the way to connect another one.
#[cfg(feature = "share")]
fn devices_body(cx: &Cx, icons: &Icons, f: &Fm, now: &crate::share_give::GiveNow) -> Vec<Node> {
    use crate::share_give::ListStep as L;
    let mut col = Vec::new();
    match &now.list {
        L::Loading => col.push(
            middle_line(
                cx,
                swiftly_l10n::tr("Lädt…"),
                15.0,
                400,
                color::TEXT_SECONDARY,
            )
            .padding(ins(40.0, 0.0, 0.0, 0.0)),
        ),
        L::Failed(why) => {
            col.push(
                middle_line(cx, why, 15.0, 400, color::STATE_ERROR)
                    .padding(ins(40.0, 0.0, 0.0, 0.0)),
            );
            col.push(
                middle_button(
                    cx,
                    icons,
                    f,
                    "give.load",
                    swiftly_l10n::tr("Erneut versuchen"),
                    true,
                )
                .padding(ins(22.0, 0.0, 0.0, 0.0)),
            );
        }
        L::Shown(devices) => {
            if devices.is_empty() {
                col.extend(device_words(
                    cx,
                    icons,
                    "laptop",
                    swiftly_l10n::tr("Noch kein Gerät verbunden"),
                    swiftly_l10n::tr(
                        "Hol dir deine Looks und Icons auch auf deinen anderen Geräten.",
                    ),
                ));
            } else {
                let rows = devices
                    .iter()
                    .enumerate()
                    .map(|(i, d)| {
                        forms::row_kb(
                            cx,
                            icons,
                            f,
                            &format!("give.dev.{i}"),
                            d.symbol,
                            &d.name,
                            Some(&d.since),
                            if d.leaving {
                                Trail::Value(swiftly_l10n::t("Moment…"))
                            } else {
                                Trail::Icon("dots-three")
                            },
                            !d.leaving,
                        )
                    })
                    .collect();
                col.push(forms::setting_group(cx, f, "", 10.0, rows));
            }
            if let Some(why) = &now.problem {
                col.push(
                    middle_line(cx, why, 15.0, 400, color::STATE_ERROR)
                        .padding(ins(16.0, 0.0, 0.0, 0.0)),
                );
            }
            col.push(forms::setting_group(
                cx,
                f,
                "",
                26.0,
                vec![forms::row_kb(
                    cx,
                    icons,
                    f,
                    "give.new",
                    "plus",
                    swiftly_l10n::tr("Gerät verbinden"),
                    None,
                    Trail::Chevron,
                    true,
                )],
            ));
        }
    }
    col
}

/// "Gerät verbinden": the code of the other device, the question, done.
#[cfg(feature = "share")]
fn give_body(cx: &Cx, icons: &Icons, f: &Fm, v: &crate::share_give::GiveView) -> Vec<Node> {
    use crate::share_give::CodeStep as S;
    use swiftly_licence::wire::Again;
    let below = |n: Node, top: f32| n.padding(ins(top, 0.0, 0.0, 0.0));
    match &v.now.step {
        S::Confirm {
            symbol,
            line,
            replaces,
        } => {
            let mut col = device_words(
                cx,
                icons,
                symbol,
                swiftly_l10n::tr("Dieses Gerät verbinden?"),
                line,
            );
            let (yes, no) = (swiftly_l10n::tr("Verbinden"), swiftly_l10n::tr("Abbrechen"));
            // Both places are taken: the owner chooses who leaves, nobody is chosen beforehand.
            if !replaces.is_empty() {
                let rows = replaces
                    .iter()
                    .enumerate()
                    .map(|(i, d)| {
                        let chosen = v.leaves.as_ref() == Some(&d.id);
                        let trail = if chosen { Trail::Check } else { Trail::None };
                        let key = format!("give.out.{i}");
                        forms::row_kb(
                            cx,
                            icons,
                            f,
                            &key,
                            d.symbol,
                            &d.name,
                            Some(&d.since),
                            trail,
                            true,
                        )
                    })
                    .collect();
                col.push(forms::setting_group(cx, f, "", 26.0, rows));
            }
            let ready = replaces.is_empty() || v.leaves.is_some();
            let button = forms::button(cx, icons, f, "give.yes", yes, None, true, false, ready);
            col.push(below(wide(button, Alignment::CENTER), 26.0));
            col.push(below(
                middle_button(cx, icons, f, "give.no", no, false),
                10.0,
            ));
            col
        }
        S::Connecting { symbol, line } => {
            let mut col = device_words(
                cx,
                icons,
                symbol,
                swiftly_l10n::tr("Dieses Gerät verbinden?"),
                line,
            );
            let wait = swiftly_l10n::tr("Verbinde…");
            col.push(below(
                middle_line(cx, wait, 15.0, 400, color::TEXT_SECONDARY),
                26.0,
            ));
            col
        }
        S::Done { symbol, line } => {
            let mut col = device_words(cx, icons, symbol, swiftly_l10n::tr("Verbunden"), line);
            let done = swiftly_l10n::tr("Fertig");
            col.push(below(
                middle_button(cx, icons, f, "give.done", done, true),
                26.0,
            ));
            col
        }
        S::Entering | S::Looking | S::Failed { .. } => {
            let mut col = vec![
                below(
                    middle_line(
                        cx,
                        swiftly_l10n::tr("Tipp den Code ein, den dein anderes Gerät zeigt."),
                        15.0,
                        400,
                        color::TEXT_SECONDARY,
                    ),
                    10.0,
                ),
                below(
                    forms::input_ex(
                        cx,
                        icons,
                        f,
                        "give.field",
                        "link",
                        swiftly_l10n::tr("Code"),
                        &v.code,
                        false,
                        v.focus,
                        v.edit.as_ref(),
                    ),
                    22.0,
                ),
            ];
            match &v.now.step {
                S::Looking => col.push(below(
                    middle_line(
                        cx,
                        swiftly_l10n::tr("Moment…"),
                        15.0,
                        400,
                        color::TEXT_SECONDARY,
                    ),
                    16.0,
                )),
                S::Failed { why, again } => {
                    col.push(below(
                        middle_line(cx, why, 15.0, 400, color::STATE_ERROR),
                        16.0,
                    ));
                    if *again == Again::SameCode && !v.code.is_empty() {
                        let title = swiftly_l10n::tr("Erneut versuchen");
                        col.push(below(
                            middle_button(cx, icons, f, "give.again", title, true),
                            22.0,
                        ));
                    }
                }
                _ => {}
            }
            col
        }
    }
}

/// What a removed device loses, and the one action, in the box at the click.
#[cfg(feature = "share")]
fn remove_dialog(cx: &Cx, icons: &Icons, env: &Env, name: &str, at: Option<(f32, f32)>) -> Node {
    crate::load_panel::action_sheet(
        cx,
        icons,
        env,
        at,
        name,
        Some(swiftly_l10n::tr(
            "Das Gerät verliert dann seine Looks und Icons. Das kann bis zu 30 Tage dauern. Du kannst es jederzeit neu verbinden.",
        )),
        &[crate::load_panel::SheetAct {
            key: "give.k.0",
            symbol: "trash",
            label: swiftly_l10n::tr("Entfernen"),
            cautionary: true,
        }],
        "give.k.1",
    )
}

/// "Unterstützer-Schlüssel" on Windows and Linux: whoever has a key enters it here. Nothing is sold or asked for.
pub fn support_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm, v: &SupportView) -> Node {
    #[cfg(feature = "share")]
    if !matches!(v.stage, KeyStage::Thanks { .. })
        && v.connect.step != crate::share_link::ConnectStep::Closed
    {
        let body = connect_body(cx, icons, f, &v.connect.step);
        return shell(
            cx,
            icons,
            env,
            f,
            swiftly_l10n::tr("Ich bin schon Unterstützer"),
            vec![vec![Node::vstack(Align::Start, Some(0.0), body)]],
            None,
        );
    }
    #[cfg(feature = "share")]
    if let Some(page) = v.give.page {
        use crate::share_give::GivePage;
        let (title, body) = match page {
            GivePage::List => (
                swiftly_l10n::tr("Verbundene Geräte"),
                devices_body(cx, icons, f, &v.give.now),
            ),
            GivePage::Code => (
                swiftly_l10n::tr("Gerät verbinden"),
                give_body(cx, icons, f, &v.give),
            ),
        };
        let ask = v
            .give
            .ask
            .as_ref()
            .map(|name| remove_dialog(cx, icons, env, name, v.give.ask_at));
        return shell(
            cx,
            icons,
            env,
            f,
            title,
            vec![vec![Node::vstack(Align::Start, Some(0.0), body)]],
            ask,
        );
    }
    let mut col = Vec::new();
    match &v.stage {
        KeyStage::Entering { .. } | KeyStage::NotSaved(_) => {
            #[cfg(feature = "share")]
            {
                let under = v.connect.ended.as_deref().unwrap_or_else(|| {
                    swiftly_l10n::tr(
                        "Hol dir deine Looks und Icons von einem Gerät, auf dem du sie schon hast.",
                    )
                });
                col.push(forms::setting_group(
                    cx,
                    f,
                    "",
                    10.0,
                    vec![forms::row_kb(
                        cx,
                        icons,
                        f,
                        "connect.open",
                        "heart.fill",
                        swiftly_l10n::tr("Ich bin schon Unterstützer"),
                        Some(under),
                        Trail::Chevron,
                        true,
                    )],
                ));
            }
            let mut form = vec![forms::input_ex(
                cx,
                icons,
                f,
                "key.field",
                "key",
                "SS2-…",
                &v.text,
                false,
                v.focus,
                v.edit.as_ref(),
            )];
            let trouble = match v.stage {
                KeyStage::Entering { refused: true } => Some(swiftly_l10n::tr(
                    "Dieser Schlüssel passt nicht. Prüf ihn auf Tippfehler und versuch es noch einmal.",
                )),
                KeyStage::NotSaved(line) => Some(line),
                _ => None,
            };
            if let Some(line) = trouble {
                form.push(
                    wide(
                        label(
                            cx,
                            line,
                            12.0,
                            400,
                            color(color::STATE_ERROR),
                            None,
                            swiftly_text::Align::Start,
                        ),
                        Alignment::LEADING,
                    )
                    .padding(ins(2.0, 0.0, 0.0, 0.0)),
                );
            }
            // No greyed button: with nothing typed there is nothing to press.
            if !v.text.trim().is_empty() {
                form.push(
                    forms::button(
                        cx,
                        icons,
                        f,
                        "key.go",
                        swiftly_l10n::tr("Aktivieren"),
                        Some("key"),
                        true,
                        false,
                        true,
                    )
                    .padding(ins(8.0, 0.0, 0.0, 0.0)),
                );
            }
            form.push(forms::row_kb(
                cx,
                icons,
                f,
                "key.mail",
                "link",
                swiftly_l10n::tr("Schlüssel verloren? Schreib uns an"),
                Some(crate::support_key::CONTACT),
                Trail::None,
                true,
            ));
            col.push(
                wide(
                    Node::vstack(Align::Start, Some(12.0), form),
                    Alignment::LEADING,
                )
                .padding(ins(10.0, 0.0, 0.0, 0.0)),
            );
        }
        KeyStage::Thanks { plan, name } => {
            col.push(
                wide(
                    Node::hstack(
                        Align::Center,
                        Some(10.0),
                        vec![
                            icons.node("heart.fill", 22.0, true, color(crate::look_glow::accent())),
                            label(
                                cx,
                                swiftly_l10n::tr("Danke. Du bist dabei."),
                                22.0,
                                700,
                                color(color::TEXT_PRIMARY),
                                None,
                                swiftly_text::Align::Start,
                            ),
                        ],
                    ),
                    Alignment::LEADING,
                )
                .padding(ins(10.0, 0.0, 0.0, 0.0)),
            );
            let mut rows = vec![forms::row_ex(
                cx,
                icons,
                f,
                "key.plan",
                "key",
                swiftly_l10n::tr("Unterstützer"),
                None,
                Trail::Value(swiftly_l10n::t(plan)),
                true,
                false,
            )];
            if let Some(n) = name {
                rows.push(forms::row_ex(
                    cx,
                    icons,
                    f,
                    "key.name",
                    "user",
                    n,
                    None,
                    Trail::None,
                    true,
                    false,
                ));
            }
            col.push(forms::setting_group(cx, f, "", 26.0, rows));
            // Only with a purchase of its own: a support from another device cannot be passed on.
            #[cfg(feature = "share")]
            if v.give.gives {
                col.push(forms::setting_group(
                    cx,
                    f,
                    "",
                    26.0,
                    vec![forms::row_kb(
                        cx,
                        icons,
                        f,
                        "give.open",
                        "laptop",
                        swiftly_l10n::tr("Verbundene Geräte"),
                        Some(swiftly_l10n::tr(
                            "Hol dir deine Looks und Icons auch auf deinen anderen Geräten.",
                        )),
                        Trail::Chevron,
                        true,
                    )],
                ));
            }
        }
    }
    shell(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Unterstützer-Schlüssel"),
        vec![vec![Node::vstack(Align::Start, Some(0.0), col)]],
        None,
    )
}

// ---- Licences -------------------------------------------------------------------------------------------------------

/// The data of `LICENSES/components.json`, embedded.
pub fn licence_data() -> Option<LicenseData> {
    LicenseData::parse(include_bytes!("../../../LICENSES/components.json"))
}

/// "{spdx} · {version}".
pub fn subline(c: &LicenseComponent) -> String {
    format!("{} \u{00B7} {}", c.spdx, c.version)
}

/// The licence files with their texts, embedded: the packages keep the folder elsewhere on every system.
macro_rules! licence_files {
    ($($file:literal,)*) => {
        &[$(($file, include_str!(concat!("../../../LICENSES/", $file))),)*]
    };
}
const LICENCE_FILES: &[(&str, &str)] = licence_files![
    "Apache-2.0-truehd.txt",
    "Apache-2.0.txt",
    "BSD-2-Clause.txt",
    "BSD-3-Clause.txt",
    "CC-BY-SA-4.0.txt",
    "FTL.txt",
    "GPL-2.0-or-later.txt",
    "GPL-3.0.txt",
    "GSM.txt",
    "ISC-Lucide.txt",
    "ISC.txt",
    "LGPL-2.1-or-later.txt",
    "LGPL-3.0-AetherEngine-exception.txt",
    "LGPL-3.0.txt",
    "MIT-LibDovi.txt",
    "MIT-LibTrueHD.txt",
    "MIT-figma-squircle.txt",
    "MIT.txt",
    "NOTICE-LibTrueHD.txt",
    "OFL-1.1-Inter.txt",
    "OFL-1.1-Onest.txt",
    "PNG-libpng-2.txt",
    "WTFPL-zimg.txt",
    "Zlib.txt",
    "libjpeg-turbo.txt",
    "rust-crates.txt",
];

/// The text of a licence file.
pub fn licence_text(file: &str) -> Option<&'static str> {
    LICENCE_FILES
        .iter()
        .find_map(|(name, text)| (*name == file).then_some(*text))
}

/// The paragraphs of a licence text (blank-line separated, whitespace folded).
pub fn paragraphs(text: &str) -> Vec<String> {
    text.replace("\r\n", "\n")
        .split("\n\n")
        .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|p| !p.is_empty())
        .take(300)
        .collect()
}

/// `GroupsTitle`: the size of a section title on every other page (20 semibold), at the page's narrow edge (20, 8 left of the
/// cards), 8 above them.
fn big_title(cx: &Cx, title: &str) -> Node {
    let edge = swiftly_design::tokens_generated::touch::SPACE_PAGE - forms::PLACE_MARGIN;
    wide(
        crate::home::text_onest(
            cx,
            title,
            crate::home::mac::RAIL_TITLE,
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    )
    .padding(ins(0.0, edge, 8.0, edge))
}

fn reading_style(size: f32, spacing: f32) -> swiftly_text::TextStyle {
    let mut st = swiftly_text::TextStyle::from(style(size, 400)).onest();
    if spacing > 0.0 {
        st.line_height = swiftly_text::LineHeight::Points(size * 1.21 + spacing);
    }
    st
}

/// The texts of a component's page that can be marked, in the order of the page (`textSelection` in `fullText`).
pub(crate) fn licence_texts(c: &LicenseComponent) -> Vec<(String, swiftly_text::TextStyle)> {
    let files = c.texts.iter().filter_map(|file| licence_text(file));
    files
        .flat_map(paragraphs)
        .map(|p| (p, reading_style(12.0, 0.0)))
        .collect()
}

/// The same of "Quelltext und Angebot".
pub(crate) fn offering_texts(data: &LicenseData) -> Vec<(String, swiftly_text::TextStyle)> {
    let all = data.offering.sections.iter().flat_map(|s| &s.paragraphs);
    all.map(|p| (p.clone(), reading_style(13.0, 2.0))).collect()
}

/// Words that wrap, `spacing` points more than their own between the lines (`lineSpacing`).
fn reading(cx: &Cx, s: &str, size: f32, spacing: f32, tone: swiftly_design::Colour) -> Node {
    let st = reading_style(size, spacing);
    wide(
        Node::text(cx, s, &st, color(tone), None, swiftly_text::Align::Start),
        Alignment::LEADING,
    )
}

/// What stands in a card of the licence pages: 28 in from its sides, 14 from top and bottom, `gap` between the parts.
fn licence_card(parts: Vec<Node>, gap: f32) -> Node {
    let margin = forms::PLACE_MARGIN;
    forms::card_mac_plain(vec![wide(
        Node::vstack(Align::Start, Some(gap), parts).padding(ins(14.0, margin, 14.0, margin)),
        Alignment::LEADING,
    )])
}

/// `LicenseRow`: the name (15 semibold), a quiet second line and the chevron; no symbol.
fn licence_row(cx: &Cx, icons: &Icons, f: &Fm, key: &str, title: &str, under: &str) -> Node {
    let margin = forms::PLACE_MARGIN;
    let words = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            crate::home::text_onest(
                cx,
                title,
                style(15.0, 600),
                color::TEXT_PRIMARY,
                None,
                swiftly_text::Align::Start,
            ),
            crate::home::text_onest(
                cx,
                under,
                style(13.0, 400),
                color::TEXT_TERTIARY,
                None,
                swiftly_text::Align::Start,
            ),
        ],
    )
    .layout_priority(1.0);
    let row = Node::hstack(
        Align::Center,
        Some(12.0),
        vec![
            words,
            Node::spacer(),
            icons.node("caret-right", 13.0, true, color(color::TEXT_PRIMARY)),
        ],
    )
    .padding(ins(14.0, margin, 14.0, margin));
    forms::button_row(
        forms::tappable_kb(wide(row, Alignment::LEADING), f, key, 0.0),
        false,
    )
}

/// The rows of a licence card with a line from edge to edge between them.
fn licence_rows(rows: Vec<Node>) -> Node {
    let mut col = Vec::new();
    for row in rows {
        if !col.is_empty() {
            col.push(forms::sheet_line());
        }
        col.push(row);
    }
    forms::card_mac_plain(col)
}

/// The room before the title of a second group (`Color.clear.frame(height: 22)`).
const LICENCE_GAP: f32 = 22.0;

/// The "Open-Source-Lizenzen" list. Row keys are `lic.{index into data.components}` and `lic.offer`.
pub fn licences_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    data: &LicenseData,
    platform: &str,
) -> Node {
    let group = |g: &str| -> Vec<Node> {
        data.components
            .iter()
            .enumerate()
            .filter(|(_, c)| c.group == g && c.platforms.iter().any(|p| p == platform))
            .map(|(i, c)| licence_row(cx, icons, f, &format!("lic.{i}"), &c.name, &subline(c)))
            .collect()
    };
    let mut player = group("player");
    player.push(licence_row(
        cx,
        icons,
        f,
        "lic.offer",
        swiftly_l10n::tr("Quelltext und schriftliches Angebot"),
        swiftly_l10n::tr("Woher die Player-Bausteine kommen und wie du sie ersetzt"),
    ));
    let quiet = |s: &str| reading(cx, s, 15.0, 3.0, color::TEXT_SECONDARY);
    let mut body = vec![
        quiet(swiftly_l10n::tr("Swiftly Player spielt mit AetherEngine und FFmpeg (Apple), Media3 (Android) und libmpv (Windows, Linux). Was sonst noch drinsteckt, steht darunter, mit Lizenz und Urheber."))
            .padding(ins(0.0, 0.0, 24.0, 0.0)),
        big_title(cx, swiftly_l10n::tr("Wiedergabe")),
        licence_rows(player),
        quiet(swiftly_l10n::tr("Frühere Versionen enthielten VLCKit und libVLC (LGPL 2.1 oder später). Das schriftliche Angebot für ihren Quelltext gilt weiter, siehe „Quelltext und schriftliches Angebot“."))
            .padding(ins(8.0, 0.0, 0.0, 0.0)),
    ];
    let rows = group("app");
    if !rows.is_empty() {
        body.push(Node::fixed(0.0, LICENCE_GAP));
        body.push(big_title(cx, swiftly_l10n::tr("Weitere Bausteine")));
        body.push(licence_rows(rows));
    }
    shell(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Open-Source-Lizenzen"),
        vec![body],
        None,
    )
}

/// One component: Fassung, Lizenz, Urheber, Quelle (opens the address), the note and every "Lizenztext".
pub(crate) fn licence_detail(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    c: &LicenseComponent,
    mark: &TextMark,
) -> Node {
    let detail = |name: &str, value: &str, route: bool| {
        let mut line = vec![crate::home::text_onest(
            cx,
            value,
            style(15.0, 400),
            color::TEXT_PRIMARY,
            None,
            swiftly_text::Align::Start,
        )];
        if route {
            line.push(icons.node("arrow-up-right", 13.0, true, color(color::TEXT_PRIMARY)));
        }
        wide(
            Node::vstack(
                Align::Start,
                Some(0.0),
                vec![
                    reading(cx, name, 13.0, 0.0, color::TEXT_TERTIARY),
                    Node::hstack(Align::Center, Some(4.0), line),
                ],
            ),
            Alignment::LEADING,
        )
    };
    let source = detail(
        swiftly_l10n::tr("Quelle"),
        &c.source,
        c.source.starts_with("http"),
    );
    let mut rows = vec![
        detail(swiftly_l10n::tr("Fassung"), &c.version, false),
        detail(swiftly_l10n::tr("Lizenz"), &c.spdx, false),
        detail(swiftly_l10n::tr("Urheber"), &c.author, false),
        if c.source.starts_with("http") {
            forms::tappable(source, f, "lic.src", 8.0)
                .press_style(swiftly_ui::interact::PressStyle::Button)
                .hover_grow()
        } else {
            source
        },
    ];
    if let Some(n) = &c.note {
        rows.push(reading(cx, n, 13.0, 0.0, color::TEXT_SECONDARY));
    }
    let mut body = vec![licence_card(rows, 12.0)];
    let mut nth = 0..;
    for file in &c.texts {
        let paras = match licence_text(file) {
            Some(t) => paragraphs(t)
                .iter()
                .zip(nth.by_ref())
                .map(|(p, i)| mark.on(cx, i, reading(cx, p, 12.0, 0.0, color::TEXT_SECONDARY)))
                .collect(),
            None => vec![reading(
                cx,
                swiftly_l10n::tr("Der Text fehlt in dieser Fassung."),
                13.0,
                0.0,
                color::TEXT_SECONDARY,
            )],
        };
        body.push(Node::fixed(0.0, LICENCE_GAP));
        body.push(big_title(cx, swiftly_l10n::tr("Lizenztext")));
        body.push(licence_card(paras, 8.0));
    }
    shell(cx, icons, env, f, &c.name, vec![body], None)
}

/// "Quelltext und Angebot": the written offer of the licence file.
pub(crate) fn offering_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    data: &LicenseData,
    mark: &TextMark,
) -> Node {
    let mut body = Vec::new();
    let mut nth = 0..;
    for s in &data.offering.sections {
        let paras = s
            .paragraphs
            .iter()
            .zip(nth.by_ref())
            .map(|(p, i)| mark.on(cx, i, reading(cx, p, 13.0, 2.0, color::TEXT_SECONDARY)))
            .collect();
        body.push(big_title(cx, &s.title));
        body.push(licence_card(paras, 12.0));
        body.push(Node::fixed(0.0, LICENCE_GAP));
    }
    shell(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Quelltext und Angebot"),
        vec![body],
        None,
    )
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn the_sample_picture_is_part_of_the_app_and_is_cut_to_16_by_9() {
        let d =
            swiftly_images::decode::decode(PREVIEW_JPEG, 1280).expect("the sample picture decodes");
        assert!(d.width > 0 && d.height > 0);
        let (w, h, px) = crop_16_9(d.width, d.height, &d.rgba);
        assert_eq!(u64::from(w) * 9, u64::from(h) * 16);
        assert_eq!(px.len(), w as usize * h as usize * 4);
        // A tall picture keeps its full width; a wide one keeps its full height.
        assert_eq!(crop_16_9(100, 400, &vec![0; 100 * 400 * 4]).0, 100);
        assert_eq!(crop_16_9(400, 100, &vec![0; 400 * 100 * 4]).1, 100);
    }

    #[test]
    fn the_preview_gets_its_picture() {
        let cx = Cx::deterministic();
        assert!(preview_picture(&cx).is_some());
        assert_eq!(preview_picture(&cx), preview_picture(&cx), "added once");
    }

    /// The outline and shadow copies of the sample are paint, not text: a screen reader reads the sentence once.
    #[test]
    fn the_sample_sentence_is_read_once() {
        let mut env = Env::new(
            swiftly_layout::Size::new(600.0, 400.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        env.reduce_motion = true;
        let look = SubtitleLook {
            shadow: true,
            ..SubtitleLook::default()
        };
        let mut u = swiftly_ui::Ui::new(
            |look: &SubtitleLook, _: &Env, cx: &Cx| preview(cx, look, 480.0, 270.0),
            look,
            env,
            Cx::deterministic(),
        );
        let _ = u.frame(100.0);
        fn count(n: &[swiftly_ui::a11y::A11yNode], what: &str) -> usize {
            n.iter()
                .map(|x| usize::from(x.label.contains(what)) + count(&x.children, what))
                .sum()
        }
        assert_eq!(count(&u.a11y_nodes(), "Hörst du das auch?"), 1);
    }

    /// The example beside the player's settings is 360 wide: both lines stay whole there, with and without their box.
    #[test]
    fn the_sample_is_never_cut_in_the_small_picture() {
        for (background, screen) in [(true, 800.0), (false, 800.0), (true, 1440.0)] {
            let cx = Cx::deterministic();
            let look = SubtitleLook {
                background,
                ..SubtitleLook::default()
            };
            let node = preview(&cx, &look, 360.0, screen);
            let mut sizes = Vec::new();
            fn texts(n: &Node, out: &mut Vec<(String, f32)>) {
                for p in &n.paint {
                    if let swiftly_ui::Paint::Text { text, style, .. } = p {
                        out.push((text.to_string(), style.size));
                    }
                }
                for c in &n.children {
                    texts(c, out);
                }
            }
            texts(&node, &mut sizes);
            assert!(!sizes.is_empty());
            for (line, pts) in sizes {
                let wide = sample_width(&cx, &line, pts);
                assert!(wide <= 360.0 - 2.0 * SAMPLE_MARGIN, "{line} is {wide} wide");
            }
        }
    }
}

// ---- Home page choices ----------------------------------------------------------------------------------------------

/// "Reihe hinzufügen" and "Genre hinzufügen": one list under "Auf deinem Server", one row per entry; a tap adds it and goes
/// back. Row keys are `pick.<core row key>`.
pub fn pick_page(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    f: &Fm,
    page: &swiftly_vm::settings_tree::Page,
) -> Node {
    use swiftly_vm::settings_tree::PageLoad;
    let mut col: Vec<Node> = Vec::new();
    let sentence = |t: &str| {
        wide(
            label(
                cx,
                t,
                15.0,
                400,
                color(color::TEXT_SECONDARY),
                None,
                swiftly_text::Align::Start,
            ),
            Alignment::LEADING,
        )
        .padding(ins(22.0, 0.0, 0.0, 0.0))
    };
    if let PageLoad::Empty { text } = &page.load {
        col.push(sentence(text));
    }
    if page.load == PageLoad::Offline {
        if page.sections.is_empty() {
            col.push(sentence(swiftly_l10n::tr(
                "Der Server antwortet nicht. Läuft er noch, oder hängt das WLAN?",
            )));
        }
        col.push(
            forms::button(
                cx,
                icons,
                f,
                "pick.retry",
                swiftly_l10n::tr("Erneut versuchen"),
                Some("arrows-clockwise"),
                true,
                false,
                true,
            )
            .padding(ins(12.0, 0.0, 0.0, 0.0)),
        );
    }
    for sec in &page.sections {
        let rows = sec
            .rows
            .iter()
            .map(|r| {
                forms::row_kb(
                    cx,
                    icons,
                    f,
                    &format!("pick.{}", r.key),
                    if r.key.starts_with("add:genre:") {
                        "tag"
                    } else if r.key.starts_with("add:collection:") {
                        "stack"
                    } else {
                        "rows"
                    },
                    &r.title,
                    None,
                    Trail::None,
                    true,
                )
            })
            .collect();
        col.push(forms::setting_group_at(cx, f, &sec.title, 22.0, rows, 52.0));
    }
    shell(
        cx,
        icons,
        env,
        f,
        &page.title,
        vec![vec![Node::vstack(Align::Start, Some(0.0), col)]],
        None,
    )
}

/// "Fehler melden" (`ReportView`): the report on GitHub, or only the log.
pub fn report_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm) -> Node {
    // In the window the button at the row's end says what happens; elsewhere the whole row is the button.
    let row = |key: &str, symbol: &str, title: &str, under: &str, verb: &'static str| {
        forms::row_kb(
            cx,
            icons,
            f,
            key,
            symbol,
            title,
            Some(under),
            if forms::in_place_build() {
                Trail::Verb(verb)
            } else {
                Trail::Chevron
            },
            true,
        )
    };
    let group = forms::setting_group(
        cx,
        f,
        "",
        10.0,
        vec![
            row(
                "link:bug",
                "bug",
                swiftly_l10n::tr("Auf GitHub melden"),
                swiftly_l10n::tr("Mit deiner App-Version"),
                "Melden", // l10n:keep (translated by the callee)
            ),
            row(
                "link:log",
                "file-text",
                swiftly_l10n::tr("Protokoll teilen"),
                swiftly_l10n::tr("Die letzte Stunde, ohne Zugangsdaten"),
                "Teilen", // l10n:keep (translated by the callee)
            ),
        ],
    );
    shell(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Fehler melden"),
        vec![vec![group]],
        None,
    )
}

/// "Open-Source-Lizenzen" without the inventory (`LicensesView.Missing`).
pub fn licences_missing_page(cx: &Cx, icons: &Icons, env: &Env, f: &Fm) -> Node {
    let t = wide(
        label(
            cx,
            swiftly_l10n::tr("Die Lizenzliste fehlt in dieser Fassung. Du findest sie auf GitHub in THIRD-PARTY-NOTICES.md."),
            15.0,
            400,
            color(color::TEXT_SECONDARY),
            None,
            swiftly_text::Align::Start,
        ),
        Alignment::LEADING,
    )
    .padding(ins(22.0, 0.0, 0.0, 0.0));
    shell(
        cx,
        icons,
        env,
        f,
        swiftly_l10n::tr("Open-Source-Lizenzen"),
        vec![vec![t]],
        None,
    )
}

#[cfg(test)]
mod segment_row_tests {
    use super::*;
    use swiftly_layout::{Placed, Proposal, Size, layout, size_that_fits};
    use swiftly_ui::Paint;

    fn to_layout(n: &Node) -> swiftly_layout::Node {
        swiftly_layout::Node {
            kind: n.kind.clone(),
            children: n.children.iter().map(to_layout).collect(),
            priority: n.priority,
        }
    }

    /// The placed width and the unshrunk width of every text node `title` that takes part in the layout.
    fn title_widths(n: &Node, p: &Placed, title: &str, out: &mut Vec<(f32, f32)>) {
        if p.hidden {
            return;
        }
        if n.paint
            .iter()
            .any(|a| matches!(a, Paint::Text { text, .. } if text == title))
        {
            let ideal = size_that_fits(&to_layout(n), Proposal::new(None, None)).w;
            out.push((p.frame.w, ideal));
        }
        for (k, c) in n.children.iter().zip(&p.children) {
            title_widths(k, c, title, out);
        }
    }

    /// Whatever the width, a title is never squeezed below its own width: the row stacks the strip under it instead
    /// ("F…" and "P…" beside a strip of three or two segments at 1280 px and 125 %).
    #[test]
    fn a_segment_row_never_cuts_its_title() {
        let cx = Cx::deterministic();
        let icons = Icons::new(&cx, 1.0);
        for title in ["Farbe", "Position", "Größe", "Rand"] {
            for w in (200..700).step_by(2) {
                let strip = Node::fixed(144.0, 32.0);
                let env = Env::new(Size::new(w as f32, 300.0), 1.0, swiftly_ui::Idiom::Desktop);
                let f = forms::fm(&env);
                let row = segment_row(&cx, &icons, &f, "t.row", title, "palette", strip);
                let placed = layout(&to_layout(&row), Size::new(w as f32, 300.0));
                let mut found = Vec::new();
                title_widths(&row, &placed, title, &mut found);
                assert!(!found.is_empty(), "{title} at {w}");
                for (got, ideal) in found {
                    assert!(
                        got + 0.5 >= ideal,
                        "{title} is squeezed to {got} of {ideal} at {w} pt"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod licence_tests {
    use super::{licence_data, licence_text, paragraphs};

    /// Every component names its licence, and every text it names is in the program itself: no folder is read.
    #[test]
    fn every_licence_text_is_in_the_program() {
        let data = licence_data().expect("the list of components");
        let named: Vec<&String> = data.components.iter().flat_map(|c| &c.texts).collect();
        assert!(!named.is_empty(), "no component names a text");
        for file in named {
            let text = licence_text(file).unwrap_or_else(|| panic!("{file} is not embedded"));
            assert!(!paragraphs(text).is_empty(), "{file} is empty");
        }
    }
}
