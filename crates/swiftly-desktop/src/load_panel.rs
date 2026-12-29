//! The download sheet (`Shared/LoadSheet.swift`): three layers by what the rules say - the normal case (size, quality,
//! sound, space left, "Laden"), no Wi-Fi ("In die Warteschlange", "Jetzt über Mobilfunk laden") and not enough space
//! ("Gesehene entfernen und laden", "Abbrechen" / "Verstanden"). Drawn on the sheet card of `browse::sheet`.

use crate::browse::wide;
use crate::forms::{self, Fm};
use crate::home::{ins, text};
use swiftly_design::TextStyle;
use swiftly_design::tokens::touch;
use swiftly_design::tokens_generated::{color, touch as space};
use swiftly_downloads::DownloadRules;
use swiftly_layout::{Align, Alignment};
use swiftly_render::Color;
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node, Paint};

/// What the sheet shows, as the download manager's rules answer it.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadSpec {
    /// The title.
    pub title: String,
    /// Size of the file(s).
    pub bytes: i64,
    /// The file is streamed to disk: converted or one audio track (size is estimated, "≈"; `Item.streamed`).
    pub converted: bool,
    /// The server re-encodes the file (`Item.converted`).
    pub recomputed: bool,
    /// Removing the watched titles makes room (`SpaceInfo.suffices_to_clean_up`) and there are some.
    pub can_clean: bool,
    /// Quality and container line ("MKV"), if known.
    pub quality: Option<String>,
    /// The chosen sound track, if the file has more than one.
    pub sound: Option<String>,
    /// Free space on the device.
    pub free: i64,
    /// Free space after this download.
    pub free_after: i64,
    /// Watched titles that could go, in bytes (0 = none).
    pub dispensable: i64,
    /// Mobile data only (no Wi-Fi) and the user wants Wi-Fi only.
    pub no_wlan: bool,
}

impl LoadSpec {
    /// The demo values (a 2.4 GB film).
    pub fn demo(title: &str) -> LoadSpec {
        LoadSpec {
            title: title.into(),
            bytes: 2_400_000_000,
            converted: false,
            recomputed: false,
            can_clean: false,
            quality: Some("Original (MKV)".into()),
            sound: Some(swiftly_l10n::tr("Original").into()),
            free: 48_000_000_000,
            free_after: 45_600_000_000,
            dispensable: 0,
            no_wlan: false,
        }
    }
    fn suffices(&self) -> bool {
        self.free_after >= 0
    }
}

/// The sentence under "Laden" (`LoadPanel`, `MacDownloads.swift:230-236`).
fn hint_text(spec: &LoadSpec) -> &'static str {
    if spec.recomputed {
        swiftly_l10n::tr(
            "Der Server wandelt die Datei beim Laden um. Die Größe ist geschätzt, Untertitel kommen als eigene Dateien mit.",
        )
    } else if spec.converted {
        swiftly_l10n::tr(
            "Der Server legt die Datei beim Laden mit nur einer Tonspur an. Die Größe ist geschätzt, Untertitel kommen als eigene Dateien mit.",
        )
    } else {
        swiftly_l10n::tr("Swiftly lädt die Originaldatei, in derselben Qualität wie beim Streamen.")
    }
}

fn size(b: i64) -> String {
    DownloadRules::size(b, crate::downloads_screen::widgets::sep())
}

fn line(cx: &Cx, icons: &Icons, symbol: &str, was: &str, value: &str, cautionary: bool) -> Node {
    line_with(cx, icons, symbol, was, value, cautionary, false, "")
}

/// A line; `picker` draws the value as a menu button (caret) that reports `key`.
#[allow(clippy::too_many_arguments)]
fn line_with(
    cx: &Cx,
    icons: &Icons,
    symbol: &str,
    was: &str,
    value: &str,
    cautionary: bool,
    picker: bool,
    key: &str,
) -> Node {
    let c = if cautionary {
        crate::look_glow::warning()
    } else {
        color::TEXT_PRIMARY
    };
    let t = |w: u16| TextStyle {
        size: swiftly_design::tokens_generated::desktop::TEXT_BODY_DEFAULT.size,
        weight: w,
        tracking: 0.0,
        uppercase: false,
    };
    let row = Node::hstack(
        Align::Center,
        Some(14.0),
        vec![
            icons
                .node(symbol, 17.0, true, color(c))
                .frame(Some(20.0), None, Alignment::CENTER),
            text(cx, was, t(400), c, Some(1), swiftly_text::Align::Start),
            Node::rest(),
            text(
                cx,
                value,
                t(if picker { 600 } else { 400 }),
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::End,
            ),
            if picker {
                icons
                    .node("caret-down", 14.0, true, color(color::TEXT_PRIMARY))
                    .frame(Some(16.0), None, Alignment::CENTER)
            } else {
                Node::fixed(0.0, 0.0)
            },
        ],
    )
    .padding(ins(13.0, touch::EDGE_SPACING, 13.0, touch::EDGE_SPACING))
    .frame(None, Some(52.0), Alignment::LEADING);
    let n = wide(row, Alignment::LEADING).overlay(
        Node::rect(color(color::BORDER_HAIRLINE), 0.0).frame(None, Some(1.0), Alignment::TOP),
        Alignment::TOP,
    );
    if picker {
        n.key(key).on_tap(Action::from(key))
    } else {
        n
    }
}

fn hint(cx: &Cx, s: &str) -> Node {
    wide(
        text(
            cx,
            s,
            TextStyle {
                size: space::TEXT_CAPTION_DEFAULT.size,
                weight: 400,
                tracking: 0.0,
                uppercase: false,
            },
            color::TEXT_SECONDARY,
            None,
            swiftly_text::Align::Start,
        )
        .padding(ins(10.0, touch::EDGE_SPACING, 0.0, touch::EDGE_SPACING)),
        Alignment::LEADING,
    )
}

/// Keys the buttons report: `load.go`, `load.queue`, `load.cell`, `load.clean`, `load.close`; the pickers (`load.quality`, `load.sound`) report their keys.
pub fn load_sheet(cx: &Cx, icons: &Icons, env: &Env, spec: &LoadSpec) -> Node {
    let f: Fm = forms::fm(env);
    let btn = |key: &str, label: &str, filled: bool| {
        forms::button(cx, icons, &f, key, label, None, filled, false, true).padding(ins(
            14.0,
            touch::EDGE_SPACING,
            0.0,
            touch::EDGE_SPACING,
        ))
    };
    let sizes = format!(
        "{}{}",
        if spec.converted { "\u{2248} " } else { "" },
        size(spec.bytes)
    );
    let mut col: Vec<Node> = Vec::new();
    let head = |s: &str| {
        wide(
            text(
                cx,
                s,
                TextStyle {
                    size: swiftly_design::tokens_generated::desktop::TEXT_HEADING_CATEGORY.size,
                    weight: 600,
                    tracking: 0.0,
                    uppercase: false,
                },
                color::TEXT_PRIMARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .padding(ins(4.0, touch::EDGE_SPACING, 14.0, touch::EDGE_SPACING)),
            Alignment::LEADING,
        )
    };
    if !spec.suffices() {
        col.push(head(swiftly_l10n::tr("Nicht genug Platz")));
        col.push(line(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Diese Datei"),
            &sizes,
            false,
        ));
        col.push(line(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Frei auf dem Gerät"),
            &size(spec.free),
            true,
        ));
        if spec.free_after + spec.dispensable >= 0 && spec.dispensable > 0 {
            col.push(line(
                cx,
                icons,
                "check-circle",
                swiftly_l10n::tr("Gesehene Titel"),
                &size(spec.dispensable),
                false,
            ));
            col.push(btn(
                "load.clean",
                swiftly_l10n::tr("Gesehene entfernen und laden"),
                true,
            ));
            col.push(btn("load.close", swiftly_l10n::tr("Abbrechen"), false));
        } else {
            col.push(hint(cx, swiftly_l10n::tr("Auch nach dem Entfernen der gesehenen Titel reicht der Platz nicht. In den Einstellungen unter Offline steht, was belegt ist.")));
            col.push(btn("load.close", swiftly_l10n::tr("Verstanden"), false));
        }
    } else if spec.no_wlan {
        col.push(head(&swiftly_l10n::t_args(
            "%@ laden",
            &[spec.title.as_str().into()],
        )));
        col.push(line(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Größe"),
            &sizes,
            false,
        ));
        col.push(line(
            cx,
            icons,
            "wifi-slash",
            swiftly_l10n::tr("Kein WLAN"),
            swiftly_l10n::tr("Mobilfunk"),
            true,
        ));
        col.push(btn(
            "load.queue",
            swiftly_l10n::tr("In die Warteschlange"),
            true,
        ));
        col.push(btn(
            "load.cell",
            swiftly_l10n::tr("Jetzt über Mobilfunk laden"),
            false,
        ));
        col.push(hint(
            cx,
            swiftly_l10n::tr("Der Download startet von selbst, sobald WLAN da ist."),
        ));
    } else {
        col.push(head(&swiftly_l10n::t_args(
            "%@ laden",
            &[spec.title.as_str().into()],
        )));
        col.push(line(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Größe"),
            &sizes,
            false,
        ));
        if let Some(q) = &spec.quality {
            col.push(line_with(
                cx,
                icons,
                "sparkle",
                swiftly_l10n::tr("Qualität"),
                q,
                false,
                true,
                "load.quality",
            ));
        }
        if let Some(a) = &spec.sound {
            col.push(line_with(
                cx,
                icons,
                "speaker-high",
                swiftly_l10n::tr("Ton"),
                a,
                false,
                true,
                "load.sound",
            ));
        }
        col.push(line(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Danach frei"),
            &size(spec.free_after),
            false,
        ));
        col.push(btn("load.go", swiftly_l10n::tr("Laden"), true));
        col.push(hint(cx, hint_text(spec)));
    }
    let handle = Node::rect(Color::new(1.0, 1.0, 1.0, 0.18), 2.5)
        .frame(Some(36.0), Some(5.0), Alignment::CENTER)
        .padding(ins(8.0, 0.0, 0.0, 0.0));
    let card_w = (f.form != crate::home::Form::Touch).then_some(600.0);
    let card = Node::vstack(
        Align::Start,
        Some(0.0),
        vec![
            wide(handle, Alignment::TOP),
            Node::vstack(Align::Start, Some(0.0), col),
        ],
    )
    .padding(ins(0.0, 0.0, 24.0, 0.0));
    let card = wide(card, Alignment::TOP_LEADING)
        .frame(card_w, None, Alignment::TOP_LEADING)
        .background(
            Node::rect(color(color::SURFACE_CONTROL), 28.0).paint(Paint::Stroke {
                color: color(color::BORDER_HAIRLINE),
                width: 1.0,
                radius: 28.0,
            }),
            Alignment::CENTER,
        )
        .on_tap_silent(Action::from("sheet.nop"));
    let colm = Node::vstack(Align::Center, Some(0.0), vec![Node::spacer(), card]);
    crate::home::fill_frame(colm, Alignment::BOTTOM)
        .background(
            Node::rect(Color::new(0.0, 0.0, 0.0, 0.55), 0.0),
            Alignment::CENTER,
        )
        .on_tap(Action::from("load.close"))
}

// ---- the Mac popover (`LoadPanel` in `Sources/macOS/MacDownloads.swift`) -------------------------------------------

/// A line of tabular figures.
pub(crate) fn mono(cx: &Cx, s: &str, size: f32, c: swiftly_design::Colour) -> Node {
    // `.monospacedDigit()` of the Catalyst rows (`LoadPanel.detail`, the sheet footer and episode rows): tabular figures, the
    // "1" of "139 kB" gets the width of the other digits (reference picture catalyst-film-laden: text 85 px wide).
    let style = swiftly_text::TextStyle::from(TextStyle {
        size,
        weight: 400,
        tracking: 0.0,
        uppercase: false,
    })
    .with_tabular();
    Node::text(cx, s, &style, color(c), Some(1), swiftly_text::Align::End)
}

pub(crate) fn plain(cx: &Cx, s: &str, size: f32, weight: u16, c: swiftly_design::Colour) -> Node {
    text(
        cx,
        s,
        TextStyle {
            size,
            weight,
            tracking: 0.0,
            uppercase: false,
        },
        c,
        Some(1),
        swiftly_text::Align::Start,
    )
}

/// A detail row (`LoadFlow.detail`): the icon in a 20 wide column, the label (15), the value in tabular figures, 12 apart; 12
/// above and below, 20 in from the edges, at least 52 high, the sheet's hairline over it. `cautionary` paints it in the warning colour.
fn mac_detail(
    cx: &Cx,
    icons: &Icons,
    symbol: &str,
    was: &str,
    value: &str,
    cautionary: bool,
) -> Node {
    let c = if cautionary {
        crate::look_glow::warning()
    } else {
        color::TEXT_PRIMARY
    };
    let row = Node::hstack(
        Align::Center,
        Some(space::SPACE_MD),
        vec![
            symbol_column(icons, symbol, c),
            plain(cx, was, 15.0, 400, c),
            Node::rest(),
            mono(cx, value, 15.0, color::TEXT_PRIMARY),
        ],
    );
    sheet_row(row)
}

/// A row of a sheet: 12 above and below, 20 in from the edges, 52 high at least, with the sheet's hairline on top
/// (`SwiftlySheetLine`: white 6 %).
fn sheet_row(row: Node) -> Node {
    let row = row
        .padding(edged(space::SPACE_MD, space::SPACE_MD))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(forms::mac::ROW_MIN_H),
            align: Some(Alignment::LEADING),
            ..swiftly_layout::FlexFrame::default()
        });
    forms::with_row_line_at(wide(row, Alignment::LEADING), 0.0)
}

/// A choice row (`LoadFlow.qualityRow`, `audioRow`): built like [`mac_detail`], the value on the right is the badge that opens
/// the menu and reports `key`.
pub(crate) fn mac_pick(
    cx: &Cx,
    icons: &Icons,
    symbol: &str,
    was: &str,
    value: &str,
    key: &str,
) -> Node {
    // Quality: a check for the original, the "smaller" arrows otherwise; sound: the speaker.
    let original =
        crate::load_sheets::badge_label(swiftly_rules::download_quality::DownloadQuality::Original);
    let lead = if key.ends_with("sound") {
        "speaker-high"
    } else if value == original {
        "check"
    } else {
        "arrows-in-simple"
    };
    let row = Node::hstack(
        Align::Center,
        Some(space::SPACE_MD),
        vec![
            symbol_column(icons, symbol, color::TEXT_PRIMARY),
            // The label keeps its width; the badge comes before the spacer (`Spacer(minLength: 12)`) and is cut where the
            // rest is too narrow for it.
            plain(cx, was, 15.0, 400, color::TEXT_PRIMARY).fixed_size(true, false),
            Node::spacer_min(space::SPACE_MD).layout_priority(-1.0),
            pick_badge(cx, icons, lead, was, value, Some(key)).layout_priority(1.0),
        ],
    );
    // The badge's own height ([`PICK_SLOT`]) already carries the row's air.
    sheet_row(row.padding(ins(-space::SPACE_MD, 0.0, -space::SPACE_MD, 0.0)))
}

/// The badge of a choice (`SwiftlyBadge(.tinted)`): `labelTile` 13 in the accent on 15 % of it, corner 8, 10 and 4 in, the
/// symbol in front. With `key` it opens its menu: the up-down chevron behind the label and [`PICK_SLOT`] to hit.
pub(crate) fn pick_badge(
    cx: &Cx,
    icons: &Icons,
    symbol: &str,
    was: &str,
    value: &str,
    key: Option<&str>,
) -> Node {
    use swiftly_ui::a11y::{A11yNode, Role};
    let accent = color(crate::look_glow::accent());
    let mut cells = vec![
        icons.node(symbol, 13.0, true, accent).a11y_hidden(),
        text(
            cx,
            value,
            forms::mac::style(forms::mac::GROUP_TITLE),
            crate::look_glow::accent(),
            Some(1),
            swiftly_text::Align::Start,
        ),
    ];
    if key.is_some() {
        cells.push(
            icons
                .node("caret-up-down", 10.0, true, accent)
                .a11y_hidden(),
        );
    }
    let badge = Node::hstack(Align::Center, Some(6.0), cells)
        .padding(ins(space::SPACE_XS, 10.0, space::SPACE_XS, 10.0))
        .background(
            Node::rect(
                Color::new(accent.r, accent.g, accent.b, 0.15),
                space::RADIUS_SMALL,
            ),
            Alignment::CENTER,
        );
    let Some(key) = key else {
        return badge.a11y(A11yNode::new("", Role::Text, was).with_value(value.to_owned()));
    };
    badge
        .hover_surface(color(color::SURFACE_HOVER), space::RADIUS_SMALL)
        .frame(None, Some(PICK_SLOT), Alignment::LEADING)
        .key(key)
        .on_tap(Action::from(key))
        .a11y(A11yNode::new("", Role::Button, was).with_value(value.to_owned()))
}

/// The height the badge of a choice takes (measured in the app on the Mac: 44 to hit and 4 around it).
const PICK_SLOT: f32 = 52.0;

/// A button of a sheet as wide as the sheet allows: the white one or, with `filled` off, the grey one ([`forms::button`]).
pub(crate) fn sheet_button(
    cx: &Cx,
    icons: &Icons,
    f: &Fm,
    key: &str,
    label: &str,
    filled: bool,
) -> Node {
    forms::button(cx, icons, f, key, label, None, filled, false, true).a11y(
        swiftly_ui::a11y::A11yNode::new("", swiftly_ui::a11y::Role::Button, label),
    )
}

/// `LoadFlow.hint`: 13 quiet, 20 in, 8 above, Onest in CoreText's 17 high line box (`forms::onest_line`; the card stands in the
/// 0.88 page, so the lines are 15 apart in the window: reference is now Catalyst build 61, 15.0 pitch, sheet bottom 623).
fn mac_hint(cx: &Cx, s: &str) -> Node {
    wide(
        forms::text_ct(
            cx,
            s,
            TextStyle {
                size: space::TEXT_CAPTION_DEFAULT.size,
                weight: 400,
                tracking: 0.0,
                uppercase: false,
            },
            color::TEXT_SECONDARY,
            None,
            swiftly_text::Align::Start,
        )
        .padding(edged(space::SPACE_SM, 0.0)),
        Alignment::LEADING,
    )
}

/// `SwiftlySheetTitle` in the Mac's box: `headingSection` (20 semibold, tracking -0.4), 20 in, 18 above, 6 below.
pub(crate) fn sheet_title(cx: &Cx, s: &str) -> Node {
    sheet_title_zoomed(cx, s, 1, 1.0)
}

/// [`sheet_title`] over at most `lines` lines (a question is read before something is deleted, so it wraps), `zoom` times
/// as large.
fn sheet_title_zoomed(cx: &Cx, s: &str, lines: usize, zoom: f32) -> Node {
    let (size, weight, tracking) = forms::mac::SHEET_TITLE;
    wide(
        text(
            cx,
            s,
            forms::mac::style((size * zoom, weight, tracking * zoom)),
            color::TEXT_PRIMARY,
            Some(lines),
            swiftly_text::Align::Start,
        )
        .padding(ins(
            18.5 * zoom,
            CLICK_EDGE * zoom,
            6.0 * zoom,
            CLICK_EDGE * zoom,
        )),
        Alignment::LEADING,
    )
}

/// `Radius.card` of the sheets' box.
const BOX_RADIUS: f32 = swiftly_ui::corner::CARD;

/// The box of the sheets (`MenuAtPointer`): the control surface, corner `radius.card` 26, a hairline `borderEdge` inside
/// its edge and the popover shadow; `w` wide.
pub(crate) fn raised_card(content: Node, w: f32, title: &str) -> Node {
    raised_card_zoomed(content, w, title, 1.0)
}

/// [`raised_card`] with its corner, edge and shadow `zoom` times as large (`w` is already).
fn raised_card_zoomed(content: Node, w: f32, title: &str, zoom: f32) -> Node {
    let (alpha, blur, dy) = POPOVER_SHADOW;
    let radius = BOX_RADIUS * zoom;
    let form = Node::flexible()
        .paint(Paint::Shadow {
            style: swiftly_render::ShadowStyle {
                color: Color::new(0.0, 0.0, 0.0, alpha),
                dx: 0.0,
                dy: dy * zoom,
                blur: blur * zoom,
                spread: 0.0,
            },
            radius,
        })
        .paint(Paint::Fill {
            color: color(color::SURFACE_CONTROL),
            radius,
        })
        .paint(Paint::Stroke {
            color: color(color::BORDER_EDGE),
            width: zoom,
            radius,
        });
    wide(content, Alignment::TOP_LEADING)
        .frame(Some(w), None, Alignment::TOP_LEADING)
        .clipped_rounded(radius)
        .background(form, Alignment::CENTER)
        .on_tap_silent(Action::from("sheet.nop"))
        .a11y(swiftly_ui::a11y::A11yNode::new(
            "",
            swiftly_ui::a11y::Role::Dialog,
            title,
        ))
}

/// The add popover of the Mac: 320 wide, "{title} laden" or "Nicht genug Platz", rows Größe / Qualität / Ton / "Danach frei",
/// "Laden", "Abbrechen". `quality_pick` shows the quality as a choice (`load.quality`) and `sound_pick` the sound
/// (`load.sound`) instead of a fixed value; the page opens the list of such a row in the box of [`pick_box`]. `at` is the
/// click the box hangs under.
pub(crate) fn mac_load_panel(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    spec: &LoadSpec,
    quality_pick: bool,
    sound_pick: bool,
    at: Option<(f32, f32)>,
) -> Node {
    let f: Fm = forms::fm(env);
    let sizes = format!(
        "{}{}",
        if spec.converted { "\u{2248} " } else { "" },
        size(spec.bytes)
    );
    let mut col: Vec<Node> = Vec::new();
    let head = if spec.suffices() {
        swiftly_l10n::t_args("%@ laden", &[spec.title.as_str().into()])
    } else {
        swiftly_l10n::tr("Nicht genug Platz").to_owned()
    };
    // `SwiftlySheetTitle` in the Mac's box: `headingSection` (20 semibold, tracking -0.4), 20 in, 18 above, 6 below.
    col.push(sheet_title(cx, &head));
    let quality = |col: &mut Vec<Node>| match (&spec.quality, quality_pick) {
        (Some(q), true) => col.push(mac_pick(
            cx,
            icons,
            "sparkle",
            swiftly_l10n::tr("Qualit\u{00E4}t"),
            q,
            "load.quality",
        )),
        (Some(q), false) => {
            col.push(mac_detail(
                cx,
                icons,
                "sparkle",
                swiftly_l10n::tr("Qualit\u{00E4}t"),
                q,
                false,
            ));
            // No note about smaller versions: `LoadFlow.guete` is a plain row (reference is now Catalyst build 61).
        }
        _ => {}
    };
    // The grey way out under the white button (`LoadFlow.button(filled: false)`).
    let quiet = |key: &str, label: &str| {
        sheet_button(cx, icons, &f, key, label, false).padding(edged(space::SPACE_MD, 0.0))
    };
    if !spec.suffices() {
        col.push(mac_detail(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Diese Datei"),
            &sizes,
            false,
        ));
        if quality_pick {
            quality(&mut col);
        }
        if let (Some(a), true) = (&spec.sound, sound_pick) {
            col.push(mac_pick(
                cx,
                icons,
                "speaker-high",
                swiftly_l10n::tr("Ton"),
                a,
                "load.sound",
            ));
        }
        col.push(mac_detail(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Frei auf dem Ger\u{00E4}t"),
            &size(spec.free),
            true,
        ));
        if spec.can_clean {
            col.push(mac_detail(
                cx,
                icons,
                "check-circle",
                swiftly_l10n::tr("Gesehene Titel"),
                &size(spec.dispensable),
                false,
            ));
            col.push(
                sheet_button(
                    cx,
                    icons,
                    &f,
                    "load.clean",
                    swiftly_l10n::tr("Gesehene entfernen und laden"),
                    true,
                )
                .padding(edged(space::SPACE_MD, 0.0)),
            );
            col.push(quiet("load.close", swiftly_l10n::tr("Abbrechen")));
        } else {
            col.push(mac_hint(
                cx,
                swiftly_l10n::tr(
                    "Auch nach dem Entfernen der gesehenen Titel reicht der Platz nicht. In den Einstellungen unter Offline steht, was belegt ist.",
                ),
            ));
            col.push(quiet("load.close", swiftly_l10n::tr("Verstanden")));
        }
    } else if spec.no_wlan {
        col.push(mac_detail(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Gr\u{00F6}\u{00DF}e"),
            &sizes,
            false,
        ));
        col.push(mac_detail(
            cx,
            icons,
            "wifi-slash",
            swiftly_l10n::tr("Kein WLAN"),
            swiftly_l10n::tr("Mobilfunk"),
            true,
        ));
        col.push(
            sheet_button(
                cx,
                icons,
                &f,
                "load.queue",
                swiftly_l10n::tr("In die Warteschlange"),
                true,
            )
            .padding(edged(space::SPACE_MD, 0.0)),
        );
        col.push(quiet(
            "load.cell",
            swiftly_l10n::tr("Jetzt über Mobilfunk laden"),
        ));
        col.push(mac_hint(
            cx,
            swiftly_l10n::tr("Der Download startet von selbst, sobald WLAN da ist."),
        ));
    } else {
        col.push(mac_detail(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Gr\u{00F6}\u{00DF}e"),
            &sizes,
            false,
        ));
        quality(&mut col);
        match (&spec.sound, sound_pick) {
            (Some(a), true) => col.push(mac_pick(
                cx,
                icons,
                "speaker-high",
                swiftly_l10n::tr("Ton"),
                a,
                "load.sound",
            )),
            (Some(a), false) => col.push(mac_detail(
                cx,
                icons,
                "speaker-high",
                swiftly_l10n::tr("Ton"),
                a,
                false,
            )),
            _ => {}
        }
        col.push(mac_detail(
            cx,
            icons,
            "hard-drive",
            swiftly_l10n::tr("Danach frei"),
            &size(spec.free_after),
            false,
        ));
        col.push(
            sheet_button(cx, icons, &f, "load.go", swiftly_l10n::tr("Laden"), true)
                .padding(edged(space::SPACE_MD, 0.0)),
        );
        col.push(mac_hint(cx, hint_text(spec)));
    }
    // There is no "Abbrechen" row (Esc or a click outside closes).
    col.push(Node::fixed(0.0, BOX_BOTTOM));
    let col = Node::vstack(Align::Start, Some(0.0), col);
    box_at(col, &head, "load-scroll", at, env, "load.close")
}

/// The shadow of the download popover as `(alpha, blur, dy)`; `blur` is SwiftUI's radius (sigma 17 = 34 / 2). The system
/// draws it, so no design token: fitted on `catalyst-film-laden.png` against `catalyst-film.png` (darkening 0.22 under the
/// card's edge, 0.15 at its side, 0.08 above, gone after 33 pt). Nothing else dims the page.
const POPOVER_SHADOW: (f32, f32, f32) = (0.35, 34.0, 9.0);

/// How every box of the app comes and goes (`MenuAtPointer`): it grows out of `pivot` (a corner or the middle, in the box's
/// unit square) with `menu` and only fades away with `quick`.
pub(crate) fn box_motion(card: Node, pivot: (f32, f32)) -> Node {
    use swiftly_ui::feel;
    card.opacity(1.0, feel::menu())
        .appear_from(feel::BOX_EXPAND_SCALE, 0.0)
        .exit_to(1.0, 0.0)
        .exit_with(feel::hover())
        .scale_about(pivot.0, pivot.1)
}

/// The card of a box on a clear layer that reports `close` on a click; it moves as [`box_motion`] says.
fn scrim_closing(card: Node, at: swiftly_ui::popover::Placement, env: &Env, close: Action) -> Node {
    let card = box_motion(card, at.pivot)
        .key("load-card")
        .padding(ins(at.rect.y, at.rect.x, 0.0, 0.0));
    let catcher = Node::rect(Color::new(0.0, 0.0, 0.0, 0.0), 0.0)
        .on_tap(close)
        .key("load-catcher");
    Node::zstack(Alignment::TOP_LEADING, vec![catcher, card])
        .frame(Some(env.size.w), Some(env.size.h), Alignment::TOP_LEADING)
        .key("load-anchored")
}

/// The Mac's menu box at the click (`MenuAtPointer`): `card`, `w` x `h`, hangs 18 under the click `at` and stays 12 inside the
/// window; without a click it stands in the middle. A click beside it reports `close`.
pub(crate) fn at_click(
    card: Node,
    (w, h): (f32, f32),
    at: Option<(f32, f32)>,
    env: &Env,
    close: impl Into<Action>,
) -> Node {
    at_click_zoomed(card, (w, h), at, env, close, 1.0)
}

/// [`at_click`] with its drop and its margin `zoom` times as large (`w` and `h` already are).
fn at_click_zoomed(
    card: Node,
    (w, h): (f32, f32),
    at: Option<(f32, f32)>,
    env: &Env,
    close: impl Into<Action>,
    zoom: f32,
) -> Node {
    let margin = BOX_MARGIN * zoom;
    let (x, y) = at.map_or(
        ((env.size.w - w) / 2.0, (env.size.h - h) / 2.0),
        |(x, y)| (x, y + BOX_DROP * zoom),
    );
    scrim_closing(
        card,
        swiftly_ui::popover::Placement {
            rect: swiftly_layout::Rect::new(
                x.min(env.size.w - w - margin).max(margin),
                y.min(env.size.h - h - margin).max(margin),
                w,
                h,
            ),
            pivot: (0.0, 0.0),
        },
        env,
        close.into(),
    )
}

/// [`at_click`] for `content` as wide as the box, as tall as it turns out: a box taller than the window scrolls inside
/// (`scroll` is the key of its scroll view).
pub(crate) fn box_at(
    content: Node,
    title: &str,
    scroll: &str,
    at: Option<(f32, f32)>,
    env: &Env,
    close: impl Into<Action>,
) -> Node {
    box_zoomed(content, title, scroll, at, env, close, 1.0)
}

/// What a box that hangs outside the page's scale is enlarged by. The Mac draws its pages at 0.88 (`MacScale`), but a pick
/// list (`SwiftlyPopupMenu`) is a cover of its own over the window and stays at full size, also out of a small sheet.
pub(crate) fn hosted_zoom(env: &Env) -> f32 {
    if env.idiom == swiftly_ui::Idiom::Desktop {
        1.0 / crate::desk::BASE_FACTOR
    } else {
        1.0
    }
}

/// [`box_at`] with every measure of the box itself `zoom` times as large; `content` is laid out for that size.
fn box_zoomed(
    content: Node,
    title: &str,
    scroll: &str,
    at: Option<(f32, f32)>,
    env: &Env,
    close: impl Into<Action>,
    zoom: f32,
) -> Node {
    let w = CLICK_W * zoom;
    let full = content.fitted_height(w);
    let h = full.min(env.size.h - 2.0 * BOX_MARGIN * zoom);
    let content = if h < full {
        Node::scroll(swiftly_layout::Axis::Vertical, None, content)
            .key(scroll)
            .frame(Some(w), Some(h), Alignment::TOP_LEADING)
    } else {
        content
    };
    at_click_zoomed(
        raised_card_zoomed(content, w, title, zoom),
        (w, h),
        at,
        env,
        close,
        zoom,
    )
}

/// The list a choice of the download sheets opens (`SwiftlyPopupMenu`: `SwiftlyHostedActionList` without a title): a box of
/// its own over the sheet, at the spot the sheet hangs at (`SwiftlyPointerSpot.menuOpens`), one row per entry with the
/// sheet's hairline between them. It is hosted over the window, not in the page: full size ([`hosted_zoom`]).
pub(crate) fn pick_box(
    cx: &Cx,
    env: &Env,
    menu: &swiftly_ui::popover::BoxedMenu<'_>,
    at: Option<(f32, f32)>,
) -> Node {
    hosted_box(
        cx,
        env,
        menu,
        &Hosted {
            at,
            titled: false,
            zoom: hosted_zoom(env),
            close: swiftly_ui::popover::DISMISS,
            keys: false,
        },
    )
}

/// How a [`hosted_box`] hangs over its page.
struct Hosted {
    at: Option<(f32, f32)>,
    /// The title stands over the rows.
    titled: bool,
    zoom: f32,
    /// What Esc or a click beside the box reports.
    close: Action,
    /// The rows are keyboard stops of the page (no open menu takes the keys for them).
    keys: bool,
}

/// A question of the page (`swiftlyActionList`: `SwiftlyHostedActionList` with its title): the box of [`pick_box`] at the
/// click it was asked with, the question over it on up to four lines. The Mac's box has no "Abbrechen": Esc or a click
/// beside it closes it.
pub(crate) fn ask_box(cx: &Cx, env: &Env, menu: &swiftly_ui::popover::BoxedMenu<'_>) -> Node {
    hosted_box(
        cx,
        env,
        menu,
        &Hosted {
            at: Some((menu.at.x, menu.at.y)),
            titled: true,
            zoom: hosted_zoom(env),
            close: swiftly_ui::popover::DISMISS,
            keys: false,
        },
    )
}

/// [`ask_box`] on a page of the profile, which is laid out at full size already (`Suite::profile_env`): the red `yes` is its
/// one answer, `no` is what Esc or a click beside the box reports.
pub(crate) fn ask_box_in_profile(
    cx: &Cx,
    env: &Env,
    at: Option<(f32, f32)>,
    question: &str,
    (yes, label): (&str, &str),
    no: &str,
) -> Node {
    use swiftly_ui::popover::{BoxedMenu, MenuEntry, MenuItem};
    let menu = BoxedMenu {
        title: question,
        at: at.map_or(swiftly_layout::Point::new(0.0, 0.0), |(x, y)| {
            swiftly_layout::Point::new(x, y)
        }),
        entries: &[MenuEntry::Item(MenuItem::new(yes, label).destructive())],
        highlighted: None,
    };
    hosted_box(
        cx,
        env,
        &menu,
        &Hosted {
            at,
            titled: true,
            zoom: 1.0,
            close: Action::from(no),
            keys: true,
        },
    )
}

fn hosted_box(cx: &Cx, env: &Env, menu: &swiftly_ui::popover::BoxedMenu<'_>, how: &Hosted) -> Node {
    use swiftly_ui::popover::MenuEntry;
    let icons = Icons::new(cx, env.scale);
    let zoom = how.zoom;
    let mut col: Vec<Node> = Vec::new();
    for (i, entry) in menu.entries.iter().enumerate() {
        let MenuEntry::Item(item) = entry else {
            continue;
        };
        if !col.is_empty() {
            col.push(forms::sheet_line_of(zoom));
        }
        let row = pick_row(cx, &icons, item, menu.highlighted == Some(i), zoom);
        col.push(if how.keys {
            row.focusable(
                swiftly_ui::FocusId::from(item.action.0),
                Some(forms::row_focus(forms::mac::MENU_ROW_RADIUS * zoom)),
            )
        } else {
            row
        });
    }
    if how.titled {
        col.insert(0, sheet_title_zoomed(cx, menu.title, 4, zoom));
    }
    col.push(Node::fixed(0.0, BOX_BOTTOM * zoom));
    let col = Node::vstack(Align::Start, Some(0.0), col);
    box_zoomed(col, menu.title, "pick-scroll", how.at, env, how.close, zoom)
}

/// A row of [`pick_box`] (`HostRowStyle`): the check in a column of 20 only in front of the chosen entry, 12 beside it the
/// words (`labelButton`, pure white or the error colour of what deletes, two lines at most), 8 behind them what the entry costs; all `zoom` times as large.
fn pick_row(
    cx: &Cx,
    icons: &Icons,
    item: &swiftly_ui::popover::MenuItem,
    highlighted: bool,
    zoom: f32,
) -> Node {
    use forms::mac;
    use swiftly_ui::a11y::{A11yNode, Role};
    let style = mac::style((mac::BUTTON.0 * zoom, mac::BUTTON.1, mac::BUTTON.2 * zoom));
    let ink = if item.destructive {
        color::STATE_ERROR
    } else {
        swiftly_ui::components::ON_GLASS
    };
    let word =
        |s: &str, lines: usize| text(cx, s, style, ink, Some(lines), swiftly_text::Align::Start);
    let mut label = Vec::new();
    if item.checked {
        label.push(
            icons
                .node(
                    "check",
                    mac::BUTTON.0 * zoom,
                    true,
                    color(color::TEXT_SECONDARY),
                )
                .frame(Some(mac::MENU_ICON * zoom), None, Alignment::CENTER)
                .a11y_hidden(),
        );
    }
    label.push(word(&item.label, 2));
    let mut cells = vec![Node::hstack(
        Align::Center,
        Some(mac::ROW_GAP * zoom),
        label,
    )];
    if let Some(side) = &item.shortcut {
        cells.push(word(side, 1).layout_priority(1.0));
    }
    let row = Node::hstack(Align::Center, Some(space::SPACE_SM * zoom), cells)
        .padding(ins(
            0.0,
            space::SPACE_MD * zoom,
            0.0,
            space::SPACE_MD * zoom,
        ))
        .flex_frame(swiftly_layout::FlexFrame {
            min_h: Some(mac::MENU_ROW_H * zoom),
            align: Some(Alignment::LEADING),
            ..swiftly_layout::FlexFrame::default()
        });
    let mut a11y = A11yNode::new("", Role::Button, item.label.as_str()).with_selected(item.checked);
    if let Some(side) = &item.shortcut {
        a11y = a11y.with_value(side.as_str());
    }
    wide(row, Alignment::LEADING)
        .hover_surface(
            crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
            mac::MENU_ROW_RADIUS * zoom,
        )
        .selected(highlighted)
        .key(item.action.0)
        .on_tap(item.action)
        .press_style(swiftly_ui::interact::PressStyle::Row)
        .a11y(a11y)
}

/// The box in the middle of the window (`centeredOnMac`): it has no spot it was opened from and grows out of its own middle.
/// Nothing behind it darkens. A click beside it reports `close`.
pub(crate) fn in_middle(
    card: Node,
    (w, h): (f32, f32),
    env: &Env,
    close: impl Into<Action>,
) -> Node {
    scrim_closing(
        card,
        swiftly_ui::popover::Placement {
            rect: swiftly_layout::Rect::new((env.size.w - w) / 2.0, (env.size.h - h) / 2.0, w, h),
            pivot: (0.5, 0.5),
        },
        env,
        close.into(),
    )
}

/// `boxSize.width` of `MenuAtPointer` (`PartsTheme.menuAtPointerWidth`).
pub(crate) const CLICK_W: f32 = 320.0;
/// `Spacing.md`: how far a box stays inside the window.
pub(crate) const BOX_MARGIN: f32 = space::SPACE_MD;
/// How far under the click a box hangs (`MenuAtPointer.place`).
const BOX_DROP: f32 = 18.0;
/// `sheetBoxBottom`: the air under the last row of a box.
pub(crate) const BOX_BOTTOM: f32 = 6.0;
/// `Theme.rowHeight` (`size.row.height` of the touch set): an action of a sheet.
pub(crate) const CLICK_ROW: f32 = space::SIZE_ROW_HEIGHT;
/// `Theme.edgeSpacing`: how far the content of a sheet stands in from the box's edges.
pub(crate) const CLICK_EDGE: f32 = 20.0;

/// The content's room at the sides of a sheet, `top` above and `bottom` below it.
fn edged(top: f32, bottom: f32) -> swiftly_layout::EdgeInsets {
    ins(top, CLICK_EDGE, bottom, CLICK_EDGE)
}

/// The symbol in front of a sheet's row: 17 in a column of 20.
fn symbol_column(icons: &Icons, symbol: &str, c: swiftly_design::Colour) -> Node {
    icons
        .node(symbol, 17.0, true, color(c))
        .frame(Some(20.0), None, Alignment::CENTER)
        .a11y_hidden()
}

/// A sheet of the app in the box at the click, built from the top: title, notes, rows, hairlines, "Abbrechen". The box is as
/// tall as they turn out ([`box_at`]).
pub(crate) struct ClickSheet {
    title: String,
    col: Vec<Node>,
    close: Action,
}

/// `sheetListMax`: a list in a sheet scrolls from this height on.
const CLICK_LIST_MAX: f32 = 420.0;

impl ClickSheet {
    /// The box with its title (`SwiftlySheetTitle`).
    pub(crate) fn new(cx: &Cx, title: &str) -> ClickSheet {
        ClickSheet {
            title: title.to_owned(),
            col: vec![sheet_title(cx, title)],
            close: Action::from("load.close"),
        }
    }

    /// What a click beside the box reports instead of `load.close`.
    pub(crate) fn closing(mut self, close: impl Into<Action>) -> ClickSheet {
        self.close = close.into();
        self
    }

    /// Rows as a list that scrolls above 420 (`key` is its scroll view); an end behind which it goes on fades
    /// (`swiftlySheetListFade`).
    pub(crate) fn list(&mut self, rows: Vec<Node>, key: &str) {
        let body = Node::vstack(Align::Start, Some(0.0), rows);
        if body.fitted_height(CLICK_W) <= CLICK_LIST_MAX {
            self.push(body);
            return;
        }
        self.push(
            Node::scroll(swiftly_layout::Axis::Vertical, None, body)
                .key(key)
                // `sheetFadeDepth`, `sheetFadeTravel`.
                .scroll_fade(swiftly_ui::ScrollFade {
                    ground: color(color::SURFACE_CONTROL),
                    depth: 36.0,
                    travel: 24.0,
                })
                .frame(Some(CLICK_W), Some(CLICK_LIST_MAX), Alignment::TOP_LEADING),
        );
    }

    /// Air between two parts.
    pub(crate) fn gap(&mut self, h: f32) {
        self.push(Node::fixed(0.0, h));
    }

    /// The next part under the ones before it.
    pub(crate) fn push(&mut self, n: Node) {
        self.col.push(n);
    }

    /// Text over the box's width in Catalyst's line box, `top` above and `bottom` below it.
    pub(crate) fn text(
        &mut self,
        cx: &Cx,
        s: &str,
        style: TextStyle,
        c: swiftly_design::Colour,
        (top, bottom): (f32, f32),
    ) {
        self.lines(cx, s, style, c, None, (top, bottom));
    }

    fn lines(
        &mut self,
        cx: &Cx,
        s: &str,
        style: TextStyle,
        c: swiftly_design::Colour,
        most: Option<usize>,
        (top, bottom): (f32, f32),
    ) {
        self.push(
            forms::text_ct(cx, s, style, c, most, swiftly_text::Align::Start)
                .frame(Some(CLICK_W - 2.0 * CLICK_EDGE), None, Alignment::LEADING)
                .padding(edged(top, bottom)),
        );
    }

    /// The name of the title the sheet is about (15 semibold), at most `lines` lines.
    pub(crate) fn name(&mut self, cx: &Cx, s: &str, lines: usize) {
        let style = TextStyle {
            size: swiftly_design::tokens_generated::desktop::TEXT_LABEL_ROW_TITLE.size,
            weight: 600,
            tracking: 0.0,
            uppercase: false,
        };
        self.lines(cx, s, style, color::TEXT_PRIMARY, Some(lines), (0.0, 0.0));
    }

    /// The quiet text under the title or over a field (`Theme.small` in `Theme.fontQuiet`).
    pub(crate) fn note(&mut self, cx: &Cx, s: &str, bottom: f32) {
        let style = TextStyle {
            size: space::TEXT_CAPTION_DEFAULT.size,
            weight: 400,
            tracking: 0.0,
            uppercase: false,
        };
        self.text(cx, s, style, color::TEXT_SECONDARY, (0.0, bottom));
    }

    /// The hairline from edge to edge.
    pub(crate) fn line(&mut self) {
        self.push(forms::sheet_line());
    }

    /// The row that does it: the symbol (17 in a column of 20), 12 beside it the word (17 regular), both in `c`, `h` high.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn act(
        &mut self,
        cx: &Cx,
        icons: &Icons,
        f: &Fm,
        key: &str,
        symbol: &str,
        label: &str,
        c: swiftly_design::Colour,
        h: f32,
    ) {
        let row = Node::hstack(
            Align::Center,
            Some(space::SPACE_MD),
            vec![
                symbol_column(icons, symbol, c),
                plain(cx, label, 17.0, 400, c),
                Node::rest(),
            ],
        )
        .padding(edged(0.0, 0.0));
        self.push(press_row(row, Alignment::LEADING, h, f, key, label));
    }

    /// A row of an action list (`SwiftlyActionList`: a `.mac` `SwiftlyRow`): the symbol 17 in the column of 26, 12 beside it
    /// the title (`labelRowTitle`), 18 in from the edges, 48 high.
    pub(crate) fn action(&mut self, cx: &Cx, icons: &Icons, f: &Fm, a: &SheetAct<'_>) {
        let row = action_look(cx, icons, a.symbol, a.label, a.cautionary);
        let h = forms::mac::SHEET_ROW_MIN_H;
        self.push(press_row(row, Alignment::LEADING, h, f, a.key, a.label));
    }

    /// An action of the sheet as one line of text in the middle (15 semibold in `c`), one row high; `None` as the key: it
    /// cannot be pressed now.
    pub(crate) fn word(
        &mut self,
        cx: &Cx,
        f: &Fm,
        key: Option<&str>,
        label: &str,
        c: swiftly_design::Colour,
        h: f32,
    ) {
        let style = TextStyle {
            size: swiftly_design::tokens_generated::desktop::TEXT_LABEL_ROW_TITLE.size,
            weight: 600,
            tracking: 0.0,
            uppercase: false,
        };
        let word = forms::text_ct(cx, label, style, c, Some(1), swiftly_text::Align::Center);
        let row = match key {
            Some(key) => press_row(word, Alignment::CENTER, h, f, key, label),
            None => wide(word, Alignment::CENTER).frame(None, Some(h), Alignment::CENTER),
        };
        self.push(row);
    }

    /// `SwiftlySheetCancel`: "Abbrechen" (`label`) in the middle (15 semibold), 52 high.
    pub(crate) fn cancel(&mut self, cx: &Cx, f: &Fm, key: &str, label: &str) {
        let word = forms::text_ct(
            cx,
            label,
            forms::mac::style(forms::mac::BUTTON),
            color::TEXT_PRIMARY,
            Some(1),
            swiftly_text::Align::Center,
        );
        let h = forms::mac::ROW_MIN_H;
        self.push(press_row(word, Alignment::CENTER, h, f, key, label));
    }

    /// The finished box at the click, over a clear layer that reports the way out ([`ClickSheet::closing`]).
    pub(crate) fn node(mut self, env: &Env, at: Option<(f32, f32)>) -> Node {
        self.push(Node::fixed(0.0, BOX_BOTTOM));
        let body = Node::vstack(Align::Start, Some(0.0), self.col);
        box_at(body, &self.title, "click-scroll", at, env, self.close)
    }
}

/// A choice in the box at the click (`SwiftlySheet(title:entries:)`): the title and one row with a check per entry; entry `i`
/// reports `{prefix}{i}`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn choice_sheet(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    at: Option<(f32, f32)>,
    title: &str,
    entries: &[(String, bool)],
    prefix: &str,
    close: &str,
) -> Node {
    let f: Fm = forms::fm(env);
    let rows = entries
        .iter()
        .enumerate()
        .map(|(i, (label, on))| {
            forms::entry_row(cx, icons, &f, &format!("{prefix}{i}"), label, *on, 0.0)
        })
        .collect();
    let mut sheet = ClickSheet::new(cx, title).closing(close);
    sheet.list(rows, "choice-list");
    sheet.node(env, at)
}

/// The face of a row of an action list (`SwiftlyRow(.action)`, `.destructive`) without its height.
fn action_look(cx: &Cx, icons: &Icons, symbol: &str, label: &str, cautionary: bool) -> Node {
    use forms::mac;
    let c = if cautionary {
        crate::look_glow::warning()
    } else {
        color::TEXT_PRIMARY
    };
    Node::hstack(
        Align::Center,
        Some(mac::ROW_GAP),
        vec![
            icons
                .node(symbol, 17.0, true, color(c))
                .frame(Some(mac::ICON_COLUMN), None, Alignment::CENTER)
                .a11y_hidden(),
            text(
                cx,
                label,
                mac::style(mac::TITLE),
                c,
                Some(1),
                swiftly_text::Align::Start,
            ),
            Node::rest(),
        ],
    )
    .padding(ins(0.0, mac::ROW_PAD_H, 0.0, mac::ROW_PAD_H))
}

/// One action of [`action_sheet`]; a cautionary one deletes or discards and wears the warning colour.
pub(crate) struct SheetAct<'a> {
    pub key: &'a str,
    pub symbol: &'a str,
    pub label: &'a str,
    pub cautionary: bool,
}

/// A question in the box at the click (`SwiftlySheet(title:actions:note:)`): the title, an optional note and one row per
/// action. The Mac's box has no "Abbrechen": a click beside it (or Esc) reports `close`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn action_sheet(
    cx: &Cx,
    icons: &Icons,
    env: &Env,
    at: Option<(f32, f32)>,
    title: &str,
    note: Option<&str>,
    acts: &[SheetAct<'_>],
    close: &str,
) -> Node {
    let f: Fm = forms::fm(env);
    let mut sheet = ClickSheet::new(cx, title).closing(close);
    // Every one of these is a question: it is read in full, a longer one wraps.
    sheet.col[0] = sheet_title_zoomed(cx, title, 4, 1.0);
    if let Some(note) = note {
        // A point smaller than the note of a question.
        let style = forms::mac::style(forms::mac::SHEET_NOTE);
        sheet.text(cx, note, style, color::TEXT_SECONDARY, (0.0, 6.0));
    }
    for (i, a) in acts.iter().enumerate() {
        if i > 0 {
            sheet.line();
        }
        sheet.action(cx, icons, &f, a);
    }
    sheet.node(env, at)
}

/// An open menu as the choice sheet of the app ([`choice_sheet`]) with its groups: a heading (a row of the action
/// `lib.heading`) stands under a hairline (11 semibold, 12 above, 4 below), a greyed row is quiet and cannot be chosen. Entries
/// with a symbol are the actions of a "Mehr" box ([`action_look`]).
pub(crate) fn menu_sheet(cx: &Cx, env: &Env, menu: &swiftly_ui::popover::BoxedMenu<'_>) -> Node {
    menu_sheet_faced(cx, env, menu, &|_| None)
}

/// [`menu_sheet`] with rows of the page's own: `face` gives what a row shows and what a screen reader says for it, or
/// nothing for the plain choice. Such a row says itself why it cannot be chosen, so it is not greyed.
pub(crate) fn menu_sheet_faced(
    cx: &Cx,
    env: &Env,
    menu: &swiftly_ui::popover::BoxedMenu<'_>,
    face: &dyn Fn(Action) -> Option<(Node, String)>,
) -> Node {
    use swiftly_ui::popover::MenuEntry;
    let icons = Icons::new(cx, env.scale);
    let row_h = 2.0 * forms::mac::ROW_PAD_V + forms::onest_line(17.0);
    let mut rows = Vec::new();
    for (i, entry) in menu.entries.iter().enumerate() {
        let MenuEntry::Item(item) = entry else {
            // The hairline comes with the heading.
            continue;
        };
        if item.action == Action::from("lib.heading") {
            let word = forms::text_ct(
                cx,
                &item.label,
                forms::mac::style(forms::mac::SHEET_GROUP),
                color::TEXT_TERTIARY,
                Some(1),
                swiftly_text::Align::Start,
            )
            .padding(edged(space::SPACE_MD, space::SPACE_XS));
            rows.push(forms::sheet_line());
            rows.push(wide(word, Alignment::LEADING));
            continue;
        }
        let ground = if menu.highlighted == Some(i) {
            swiftly_ui::feel::HOVER_SURFACE_ALPHA
        } else {
            0.0
        };
        // An entry with a symbol is an action (`SwiftlyActionList`): lower rows with a hairline between them.
        let action_row = item.icon.is_some();
        let row_h = if action_row {
            forms::mac::SHEET_ROW_MIN_H
        } else {
            row_h
        };
        if action_row && !rows.is_empty() {
            rows.push(forms::sheet_line());
        }
        let (look, own) = match (face(item.action), item.icon) {
            (Some((node, label)), _) => (
                wide(node, Alignment::LEADING)
                    .frame(None, Some(row_h), Alignment::LEADING)
                    .a11y_label(swiftly_ui::a11y::Role::Button, label),
                true,
            ),
            (None, Some(symbol)) => (
                wide(
                    action_look(cx, &icons, symbol, &item.label, item.destructive),
                    Alignment::LEADING,
                )
                .frame(None, Some(row_h), Alignment::LEADING)
                .a11y_label(swiftly_ui::a11y::Role::Button, item.label.clone()),
                false,
            ),
            (None, None) => (
                forms::entry_look(cx, &icons, &item.label, item.checked, 0.0),
                false,
            ),
        };
        let row = look
            .background(
                Node::rect(crate::home::rgba(color::TEXT_PRIMARY, ground), 0.0),
                Alignment::CENTER,
            )
            .key(item.action.0);
        rows.push(if item.enabled {
            row.on_tap(item.action)
                .hover_surface(
                    crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
                    0.0,
                )
                .press_style(swiftly_ui::interact::PressStyle::Row)
        } else if own {
            row.disabled(true)
        } else {
            row.disabled(true).opacity(0.4, swiftly_ui::feel::hover())
        });
    }
    let mut sheet = ClickSheet::new(cx, menu.title).closing(swiftly_ui::popover::DISMISS);
    sheet.list(rows, "choice-list");
    sheet.node(env, Some((menu.at.x, menu.at.y)))
}

/// A row of a sheet as wide as the box, `h` high, that lights up under the pointer.
pub(crate) fn press_row(
    content: Node,
    align: Alignment,
    h: f32,
    f: &Fm,
    key: &str,
    label: &str,
) -> Node {
    forms::tappable_kb(
        wide(content, align).frame(None, Some(h), align),
        f,
        key,
        0.0,
    )
    .hover_surface(
        crate::home::rgba(color::TEXT_PRIMARY, swiftly_ui::feel::HOVER_SURFACE_ALPHA),
        0.0,
    )
    .press_style(swiftly_ui::interact::PressStyle::Row)
    .a11y(swiftly_ui::a11y::A11yNode::new(
        "",
        swiftly_ui::a11y::Role::Button,
        label,
    ))
}

#[cfg(test)]
mod click_tests {
    use super::*;

    /// The box grows out of its corner from 0.96 and, closing, keeps its size and only fades.
    #[test]
    fn a_box_grows_in_and_only_fades_out() {
        let env = Env::new(
            swiftly_layout::Size::new(1000.0, 700.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let mut u = swiftly_ui::Ui::new(
            |open: &bool, env: &Env, _: &Cx| {
                let card = Node::rect(Color::new(1.0, 0.0, 0.0, 1.0), 0.0).frame(
                    Some(320.0),
                    Some(200.0),
                    Alignment::CENTER,
                );
                let node = open.then(|| at_click(card, (320.0, 200.0), None, env, "close"));
                crate::desk::over(Node::fixed(1000.0, 700.0), node, Alignment::CENTER)
            },
            false,
            env,
            Cx::deterministic(),
        );
        let width = |list: &swiftly_render::DrawList| {
            list.quads()
                .iter()
                .find(|q| q.color.r > 0.9 && q.color.g < 0.1)
                .map(|q| q.rect.w)
        };
        let _ = u.frame(0.0);
        u.set_parts(true);
        let first = width(&u.frame(2.0)).unwrap_or(0.0);
        assert!(
            (first - 320.0 * swiftly_ui::feel::BOX_EXPAND_SCALE).abs() < 2.0,
            "{first}"
        );
        assert_eq!(width(&u.frame(1000.0)), Some(320.0));
        u.set_parts(false);
        assert_eq!(width(&u.frame(1040.0)), Some(320.0), "still there, as wide");
        assert_eq!(width(&u.frame(2000.0)), None);
    }

    /// A choice of `n` entries opened at `at` in a window of 1000 x 700: the first row's and the window's frames.
    fn first_row(n: usize, at: Option<(f32, f32)>) -> [f32; 4] {
        let env = Env::new(
            swiftly_layout::Size::new(1000.0, 700.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let mut u = swiftly_ui::Ui::new(
            move |_: &(), env: &Env, cx: &Cx| {
                let icons = Icons::new(cx, 1.0);
                let entries: Vec<(String, bool)> =
                    (0..n).map(|i| (format!("Eintrag {i}"), i == 0)).collect();
                choice_sheet(cx, &icons, env, at, "Wahl", &entries, "pick:", "close")
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        u.frame_of("pick:0").expect("the first row")
    }

    #[test]
    fn a_choice_opens_under_the_click_and_stays_inside_the_window() {
        let [x, y, w, h] = first_row(3, Some((400.0, 200.0)));
        assert_eq!((x, w, h), (400.0, CLICK_W, 49.0));
        // 18 under the click, then the title.
        assert!(y > 218.0 + 40.0 && y < 218.0 + 60.0, "the first row at {y}");
        let [x, y, ..] = first_row(3, Some((990.0, 690.0)));
        assert_eq!(x, 1000.0 - 12.0 - CLICK_W);
        assert!(
            y + 3.0 * 49.0 + 6.0 <= 700.0 - 12.0 + 2.0,
            "the first row at {y}"
        );
        // No click known: the middle.
        assert_eq!(first_row(3, None)[0], (1000.0 - CLICK_W) / 2.0);
    }

    #[test]
    fn a_long_choice_scrolls_instead_of_leaving_the_window() {
        let [_, y, ..] = first_row(40, Some((400.0, 650.0)));
        // Title 50, list 420, air 6: the box ends 12 above the window's edge.
        assert!(
            (y - (700.0 - 12.0 - 6.0 - 420.0)).abs() < 4.0,
            "the first row at {y}"
        );
    }

    /// A pick list out of the small sheet keeps the Mac's full size: on the glass (the page's points times 0.88) it is 320
    /// wide, its rows are 44 high with a line of 1 between them, it hangs 18 under the spot and stays 12 inside the window.
    #[test]
    fn a_pick_list_is_drawn_at_full_size_over_the_small_sheet() {
        use swiftly_ui::popover::{BoxedMenu, MenuEntry, MenuItem};
        let k = crate::desk::BASE_FACTOR;
        let (win_w, win_h) = (1440.0_f32, 900.0_f32);
        let open = |n: usize, at: (f32, f32)| {
            let env = Env::new(
                swiftly_layout::Size::new(win_w / k, win_h / k),
                1.0,
                swiftly_ui::Idiom::Desktop,
            );
            let mut u = swiftly_ui::Ui::new(
                move |_: &(), env: &Env, cx: &Cx| {
                    let entries: Vec<MenuEntry> = (0..n)
                        .map(|i| {
                            let action = Action::from(format!("q:{i}").as_str());
                            MenuEntry::Item(MenuItem::new(action, format!("Eintrag {i}")))
                        })
                        .collect();
                    let menu = BoxedMenu {
                        title: "Wahl",
                        at: swiftly_layout::Point::new(0.0, 0.0),
                        entries: &entries,
                        highlighted: None,
                    };
                    pick_box(cx, env, &menu, Some((at.0 / k, at.1 / k)))
                },
                (),
                env,
                Cx::deterministic(),
            );
            let _ = u.frame(0.0);
            let real = |key: &str| u.frame_of(key).expect("in the box").map(|v| v * k);
            (real("load-card"), real("q:0"), real("q:1"))
        };
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        let (card, first, second) = open(4, (400.0, 200.0));
        assert!(near(card[0], 400.0) && near(card[1], 218.0), "{card:?}");
        assert!(near(card[2], 320.0), "{card:?}");
        assert!(near(first[1], 218.0) && near(first[3], 44.0), "{first:?}");
        assert!(near(second[1] - first[1], 45.0), "{first:?} {second:?}");
        // In the corner it stays 12 inside: four rows, three lines and 6 of air.
        let (card, ..) = open(4, (win_w - 10.0, win_h - 10.0));
        assert!(near(card[3], 4.0 * 44.0 + 3.0 + 6.0), "{card:?}");
        assert!(near(card[0] + card[2], win_w - 12.0), "{card:?}");
        assert!(near(card[1] + card[3], win_h - 12.0), "{card:?}");
        // The sheet it opens from is part of the page and stays at 0.88.
        assert!(near(first_row(3, Some((400.0, 200.0)))[2] * k, 320.0 * k));
    }
}

#[cfg(test)]
mod hint_tests {
    use super::*;

    #[test]
    fn the_quality_badge_shows_its_whole_word_and_leaves_the_label_alone() {
        let env = Env::new(
            swiftly_layout::Size::new(280.0, 60.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let natural = |s: &str, size: f32| {
            let style = swiftly_text::TextStyle::new(size, 400);
            cx.measure_text(s, &style, Some(1), swiftly_layout::Proposal::NIL)
                .w
        };
        let (value, label) = (natural("Original", 13.0), natural("Qualität", 15.0));
        let mut u = swiftly_ui::Ui::new(
            |_: &(), _: &Env, cx: &Cx| {
                let icons = Icons::new(cx, 1.0);
                mac_pick(
                    cx,
                    &icons,
                    "sparkle",
                    "Qualität",
                    "Original",
                    "load.quality",
                )
                .frame(Some(280.0), Some(60.0), Alignment::TOP_LEADING)
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        let [x, _, w, _] = u.frame_of("load.quality").expect("the badge");
        // Glyph 13 and chevron 10, 6 apart, 10 in from each side (`SwiftlyChipTheme.iconGap`, `badgePadH`).
        assert!(
            w >= value + 13.0 + 10.0 + 12.0 + 20.0,
            "the badge is {w} wide"
        );
        // 20 in, a 20 wide symbol column, 12 apart.
        assert!(x >= 20.0 + 20.0 + 12.0 + label, "the badge starts at {x}");
    }

    /// The words of the original are longer than a sheet of 320 has room for: the badge is cut, never the label before it.
    #[test]
    fn a_badge_too_long_for_the_sheet_stays_inside_it_and_leaves_the_label_alone() {
        let env = Env::new(
            swiftly_layout::Size::new(CLICK_W, 60.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        let cx = Cx::deterministic();
        let style = swiftly_text::TextStyle::new(15.0, 400);
        let label = cx
            .measure_text("Qualität", &style, Some(1), swiftly_layout::Proposal::NIL)
            .w;
        let mut u = swiftly_ui::Ui::new(
            |_: &(), _: &Env, cx: &Cx| {
                let icons = Icons::new(cx, 1.0);
                mac_pick(
                    cx,
                    &icons,
                    "sparkle",
                    "Qualität",
                    "Direct Play · Originalqualität",
                    "load.quality",
                )
                .frame(Some(CLICK_W), Some(60.0), Alignment::TOP_LEADING)
            },
            (),
            env,
            cx.clone(),
        );
        let _ = u.frame(0.0);
        let [x, _, w, _] = u.frame_of("load.quality").expect("the badge");
        // 20 in, a 20 wide symbol column, 12 apart.
        assert!(x >= 20.0 + 20.0 + 12.0 + label, "the badge starts at {x}");
        assert!(x + w <= CLICK_W - 20.0 + 0.5, "the badge ends at {}", x + w);
        // It takes the room there is (cut after a letter, not after a word): 36 behind the label, one letter to spare.
        let room = CLICK_W - 20.0 - (20.0 + 20.0 + 12.0 + label + 36.0);
        assert!(
            w > room - 14.0 && w <= room + 0.5,
            "the badge is {w} wide in {room}"
        );
    }

    #[test]
    fn a_long_label_beside_a_short_value_is_not_cut() {
        // The sheet's own width (320) against one with room to spare: the label has to look the same in both.
        let label = "Frei auf dem Gerät";
        let row = |w: f32| {
            let env = Env::new(
                swiftly_layout::Size::new(w, 60.0),
                1.0,
                swiftly_ui::Idiom::Desktop,
            );
            let mut u = swiftly_ui::Ui::new(
                move |_: &(), _: &Env, cx: &Cx| {
                    let icons = Icons::new(cx, 1.0);
                    mac_detail(cx, &icons, "hard-drive", label, "98,9 GB", true).frame(
                        Some(w),
                        Some(60.0),
                        Alignment::TOP_LEADING,
                    )
                },
                (),
                env,
                Cx::deterministic(),
            );
            let list = u.frame(0.0);
            u.render(&list, Color::new(0.0, 0.0, 0.0, 1.0))
        };
        let style = swiftly_text::TextStyle::new(15.0, 400);
        let text = Cx::deterministic()
            .measure_text(label, &style, Some(1), swiftly_layout::Proposal::NIL)
            .w;
        // 20 in, a 20 wide symbol column, 12 apart.
        let end = (20.0 + 20.0 + 12.0 + text).ceil() as usize;
        let (narrow, wide) = (row(320.0), row(600.0));
        for y in 2..60 {
            for x in 52..end {
                assert_eq!(narrow.pixel(x, y), wide.pixel(x, y), "at {x},{y}");
            }
        }
    }

    #[test]
    fn the_hint_follows_the_mac_rule_recomputed_then_converted_then_original() {
        let mut spec = LoadSpec::demo("Film");
        assert!(hint_text(&spec).starts_with("Swiftly lädt die Originaldatei"));
        spec.converted = true;
        assert!(
            hint_text(&spec)
                .starts_with("Der Server legt die Datei beim Laden mit nur einer Tonspur an")
        );
        spec.recomputed = true;
        assert!(hint_text(&spec).starts_with("Der Server wandelt die Datei beim Laden um."));
    }
}
