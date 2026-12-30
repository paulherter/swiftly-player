// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The text field: [`FieldState`] (editor + blink clock + loupe) and [`field_content`] / [`field_area`] (one line / several), the editable text area with
//! caret, selection, selection handles on touch, preedit underline and placeholder. The chrome around it (the capsule,
//! the magnifier, the clear button) belongs to the screen, as in the Swift search field.

use crate::a11y::{A11yNode, Role};
use crate::view::Node;
use swiftly_layout::{Alignment, EdgeInsets};
use swiftly_render::Color;
use swiftly_text::{
    Align, Clipboard, Display, Outcome, PreeditStyle, TextEditor, TextInputEvent, TextStyle,
};

/// Caret blink half-period in ms (UIKit: 0.5 s on, 0.5 s off; the caret stays solid while typing).
pub const BLINK_MS: f64 = 500.0;
/// Caret width in points (`UITextInput` default 2 at 3x; the Swift field draws 1.5).
pub const CARET_WIDTH: f32 = 1.5;
/// Key of the editable area, so a screen can find its frame in the window (the anchor of the candidate window).
pub const CONTENT_KEY: &str = "field.text";
/// Diameter of the touch selection handles' knob.
pub const HANDLE_KNOB: f32 = 10.0;

/// Width of the line around the field with the keyboard (`fieldFocusLine`).
pub const FOCUS_LINE: f32 = 2.0;
/// Two presses within this time and distance belong together (the default of Windows, of the Linux desktops and of macOS).
pub const DOUBLE_CLICK_MS: f64 = 500.0;
/// The distance to [`DOUBLE_CLICK_MS`], in points.
pub const DOUBLE_CLICK_PT: f32 = 4.0;

/// The line around a text field that has the keyboard: it fades in with the focus and out again. An overlay of the field;
/// `corner` is the field's own.
pub fn focus_line(color: Color, corner: f32, focused: bool) -> Node {
    Node::flexible()
        .paint(crate::Paint::Stroke {
            color,
            width: FOCUS_LINE,
            radius: corner,
        })
        .opacity(if focused { 1.0 } else { 0.0 }, crate::feel::toggle())
}

/// What of a text field lies under the pointer ([`crate::Ui::text_hit`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextHit {
    /// No text field.
    Outside,
    /// A button in a field (the X that clears it).
    Button,
    /// The field itself; `live`: its editable text ([`CONTENT_KEY`]) stands in it.
    Field {
        /// Whether the editable text is drawn in it.
        live: bool,
    },
}

/// Counts presses that belong together: 1, 2 (a double click), 3, and from there anew.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clicks {
    last: Option<(f64, f32, f32)>,
    count: u8,
}

impl Clicks {
    /// A press at `(x, y)`; which one of its row it is.
    pub fn press(&mut self, x: f32, y: f32, now: f64) -> u8 {
        let again = self.last.is_some_and(|(t, px, py)| {
            now - t <= DOUBLE_CLICK_MS
                && (x - px).abs() <= DOUBLE_CLICK_PT
                && (y - py).abs() <= DOUBLE_CLICK_PT
        });
        self.count = if again { self.count % 3 + 1 } else { 1 };
        self.last = Some((now, x, y));
        self.count
    }
}

/// Whether the caret is drawn `now` ms, given the last edit or caret move at `last_input`.
pub fn caret_on(now: f64, last_input: f64) -> bool {
    (((now - last_input).max(0.0) / BLINK_MS) as u64).is_multiple_of(2)
}

/// When the caret next changes between drawn and hidden, after `now`: the one moment a focused, otherwise still field
/// needs a frame (asking for a frame every vsync rebuilt the whole page 60 times a second).
pub fn next_blink_at(now: f64, last_input: f64) -> f64 {
    last_input + (((now - last_input).max(0.0) / BLINK_MS).floor() + 1.0) * BLINK_MS
}

/// The long-press loupe seam: the platform draws the magnifier at the finger and the caret follows `index`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loupe {
    /// Byte index of the committed text the caret is over.
    pub index: usize,
}

/// Editor plus the state a view needs.
#[derive(Clone, Debug)]
pub struct FieldState {
    /// The editor.
    pub editor: TextEditor,
    /// Whether the field has input focus.
    pub focused: bool,
    /// Time of the last input (restarts the blink).
    pub last_input_ms: f64,
    /// The loupe while a long press drags the caret.
    pub loupe: Option<Loupe>,
}

impl FieldState {
    /// A state around an editor.
    pub fn new(editor: TextEditor) -> FieldState {
        FieldState {
            editor,
            focused: false,
            last_input_ms: 0.0,
            loupe: None,
        }
    }
    /// Feeds an event; any visible change restarts the blink so the caret is solid.
    pub fn apply(&mut self, ev: &TextInputEvent, clip: &mut dyn Clipboard, now: f64) -> Outcome {
        let out = self.editor.apply(ev, clip);
        if out.view_changed {
            self.last_input_ms = now;
        }
        out
    }
    /// Gives or takes the focus.
    pub fn set_focused(&mut self, focused: bool, now: f64) {
        if focused != self.focused {
            self.last_input_ms = now;
        }
        self.focused = focused;
        if !focused {
            self.loupe = None;
        }
    }
    /// A long press at a byte index starts the loupe and moves the caret there.
    pub fn long_press(&mut self, index: usize, clip: &mut dyn Clipboard, now: f64) {
        let _ = self.apply(
            &TextInputEvent::SetCaret {
                index,
                extend: false,
            },
            clip,
            now,
        );
        self.loupe = Some(Loupe { index });
    }
    /// The finger lifts: the loupe goes.
    pub fn end_long_press(&mut self) {
        self.loupe = None;
    }
    /// What `field_content` needs at `now`.
    pub fn view(&self, placeholder: &str, touch: bool, now: f64) -> FieldView {
        FieldView {
            display: self.editor.display(),
            placeholder: placeholder.to_owned(),
            focused: self.focused,
            caret_on: self.focused && caret_on(now, self.last_input_ms),
            touch,
            loupe: self.loupe,
        }
    }
    /// The accessibility node for the screen-reader bridges.
    pub fn a11y(&self, key: &str, label: &str, placeholder: &str) -> A11yNode {
        let (value, sel) = self.editor.a11y_value();
        let role = if self.editor.is_password() {
            Role::PasswordField
        } else if self.editor.is_multiline() {
            Role::MultilineTextField
        } else {
            Role::TextField
        };
        let mut n = A11yNode::new(key, role, label);
        n.value = Some(value);
        n.selection = Some(sel);
        n.placeholder = Some(placeholder.to_owned());
        n.focused = self.focused;
        n.editable = true;
        n
    }
}

/// Everything the view of a field reads (compared by value, so the view re-runs when the blink flips).
#[derive(Clone, Debug, PartialEq)]
pub struct FieldView {
    /// The display text with caret, selection and preedit.
    pub display: Display,
    /// Placeholder, shown while empty.
    pub placeholder: String,
    /// Input focus.
    pub focused: bool,
    /// The caret is in the on phase of its blink.
    pub caret_on: bool,
    /// Touch idiom: selection handles.
    pub touch: bool,
    /// Loupe seam.
    pub loupe: Option<Loupe>,
}

/// Colours and type of a field.
#[derive(Clone, Copy, Debug)]
pub struct FieldLook {
    /// Type of the text and placeholder.
    pub style: TextStyle,
    /// Text colour.
    pub text: Color,
    /// Placeholder colour.
    pub placeholder: Color,
    /// Caret and handle colour.
    pub caret: Color,
    /// Selection fill.
    pub selection: Color,
    /// Caret height in points (the line height when `None`).
    pub caret_height: Option<f32>,
}

fn at(x: f32, y: f32, w: f32, h: f32, node: Node) -> Node {
    node.frame(Some(w), Some(h), Alignment::CENTER)
        .padding(EdgeInsets {
            top: y,
            leading: x,
            bottom: 0.0,
            trailing: 0.0,
        })
}

/// The editable area. Its size is the text's (never zero high), so the screen can frame and align it.
pub fn field_content(cx: &crate::cx::Cx, v: &FieldView, look: &FieldLook) -> Node {
    content(cx, v, look, None).0
}

/// The editable area of a field with several lines (`TextField(axis: .vertical)` with `.lineLimit(min...max)`): the text
/// wraps at `width`, the area is `lines.0` to `lines.1` lines high and shows the caret's line when there is more. Returns
/// the area and its height.
pub fn field_area(
    cx: &crate::cx::Cx,
    v: &FieldView,
    look: &FieldLook,
    width: f32,
    lines: (usize, usize),
) -> (Node, f32) {
    let line = cx
        .text
        .borrow_mut()
        .layout("M", &look.style, None, None, Align::Start)
        .size()
        .1;
    let (node, h, caret_end) = content(cx, v, look, Some(width));
    let view = h.clamp(line * lines.0 as f32, line * lines.1.max(lines.0) as f32);
    let up = (caret_end - view).clamp(0.0, (h - view).max(0.0));
    let node = node
        .offset(0.0, -up, crate::anim::Motion::Instant)
        .frame(Some(width), Some(view), Alignment::TOP_LEADING)
        .clipped();
    (node, view)
}

/// The text with caret, selection and composition, on one line or wrapped at `wrap`; its height and the caret's lower edge.
fn content(
    cx: &crate::cx::Cx,
    v: &FieldView,
    look: &FieldLook,
    wrap: Option<f32>,
) -> (Node, f32, f32) {
    let d = &v.display;
    let empty = d.text.is_empty();
    if v.focused {
        *cx.field_text.borrow_mut() = Some((d.text.clone(), look.style));
        cx.field_wrap.set(wrap);
    }
    let measured = if !empty {
        d.text.as_str()
    } else if v.placeholder.is_empty() {
        "M"
    } else {
        v.placeholder.as_str()
    };
    let layout = cx
        .text
        .borrow_mut()
        .layout(measured, &look.style, wrap, None, Align::Start);
    let (tw, mut lh) = layout.size();
    let w = tw + CARET_WIDTH;
    let mut kids = Vec::new();
    if !empty {
        for r in layout.selection_rects(d.selection.clone()) {
            if d.selection.start < d.selection.end {
                kids.push(at(r.x, r.y, r.w, r.h, Node::rect(look.selection, 2.0)));
            }
        }
        for s in &d.spans {
            let (t, a) = match s.style {
                PreeditStyle::Underline => (1.0, 0.0),
                PreeditStyle::Active => (2.0, 0.16),
            };
            for r in layout.selection_rects(s.range.clone()) {
                if a > 0.0 {
                    kids.push(at(
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        Node::rect(look.selection.with_alpha(a + 0.1), 0.0),
                    ));
                }
                kids.push(at(r.x, r.y + r.h - t, r.w, t, Node::rect(look.text, 0.0)));
            }
        }
    }
    let (shown, c) = if empty {
        (v.placeholder.as_str(), look.placeholder)
    } else {
        (d.text.as_str(), look.text)
    };
    if !shown.is_empty() {
        kids.push(match wrap {
            None => Node::text(cx, shown, &look.style, c, Some(1), Align::Start),
            Some(w) => Node::text(cx, shown, &look.style, c, None, Align::Start).frame(
                Some(w),
                None,
                Alignment::TOP_LEADING,
            ),
        });
    }
    let mut caret_end = 0.0;
    let mut width = wrap.unwrap_or(w);
    if let (true, Some(i)) = (v.focused, d.caret) {
        let rc = layout.caret_rect(if empty { 0 } else { i }, CARET_WIDTH);
        let x = if empty { 0.0 } else { rc.x };
        let h = look
            .caret_height
            .unwrap_or(if wrap.is_some() { rc.h } else { lh });
        caret_end = rc.y + rc.h;
        if wrap.is_some() {
            // An empty last line has a caret before it has text.
            lh = lh.max(caret_end);
        }
        if v.caret_on && d.selection.start == d.selection.end {
            kids.push(at(
                x,
                rc.y + (rc.h - h) / 2.0,
                CARET_WIDTH,
                h,
                Node::rect(look.caret, 0.75),
            ));
        }
        if wrap.is_none() {
            width = width.max(x + CARET_WIDTH);
        }
    }
    if v.focused && v.touch && !empty && d.selection.start < d.selection.end {
        // Handles: a stem and a knob below the start, above the end (the UIKit look).
        let rs = layout.selection_rects(d.selection.clone());
        if let (Some(first), Some(last)) = (rs.first(), rs.last()) {
            kids.push(at(
                first.x - 0.75,
                first.y,
                CARET_WIDTH,
                first.h,
                Node::rect(look.caret, 0.0),
            ));
            kids.push(at(
                first.x - HANDLE_KNOB / 2.0,
                first.y - HANDLE_KNOB + 2.0,
                HANDLE_KNOB,
                HANDLE_KNOB,
                Node::rect(look.caret, HANDLE_KNOB / 2.0),
            ));
            kids.push(at(
                last.x + last.w - 0.75,
                last.y,
                CARET_WIDTH,
                last.h,
                Node::rect(look.caret, 0.0),
            ));
            kids.push(at(
                last.x + last.w - HANDLE_KNOB / 2.0,
                last.y + last.h - 2.0,
                HANDLE_KNOB,
                HANDLE_KNOB,
                Node::rect(look.caret, HANDLE_KNOB / 2.0),
            ));
        }
    }
    let node = Node::zstack(Alignment::TOP_LEADING, kids)
        .frame(Some(width), Some(lh), Alignment::TOP_LEADING)
        .key(CONTENT_KEY);
    (node, lh, caret_end)
}

/// The letter border nearest to a point `x` right of and `y` under the start of the text area of the field with the keyboard,
/// in the text as it is shown (a masked field counts its bullets). `None` without such a field.
pub fn caret_at(cx: &crate::cx::Cx, x: f32, y: f32) -> Option<usize> {
    let wrap = cx.field_wrap.get();
    let (text, style) = cx.field_text.borrow().clone()?;
    if text.is_empty() {
        return Some(0);
    }
    let layout = cx
        .text
        .borrow_mut()
        .layout(&text, &style, wrap, None, Align::Start);
    // One line answers for the whole height of its field.
    Some(layout.hit_test(x, if wrap.is_some() { y } else { 0.0 }))
}

/// The event of a double click at that point: the word there or, beside the text and between words, the nearest one.
/// Everything in a masked field (its word borders are secret) and in a text without a word.
pub fn double_click_at(cx: &crate::cx::Cx, x: f32, y: f32) -> Option<TextInputEvent> {
    let at = caret_at(cx, x, y)?;
    let field = cx.field_text.borrow();
    let text = &field.as_ref()?.0;
    if text.is_empty() {
        return None;
    }
    if text.chars().all(|c| c == swiftly_text::MASK) {
        return Some(TextInputEvent::SelectAll);
    }
    let word = |c: char| c.is_alphanumeric();
    let left = text[..at]
        .char_indices()
        .rev()
        .find(|(_, c)| word(*c))
        .map(|(i, c)| i + c.len_utf8());
    let right = text[at..].find(word).map(|i| at + i);
    Some(match (left, right) {
        (Some(l), Some(r)) if at - l <= r - at => TextInputEvent::SelectWord(l),
        (_, Some(r)) => TextInputEvent::SelectWord(r),
        (Some(l), None) => TextInputEvent::SelectWord(l),
        (None, None) => TextInputEvent::SelectAll,
    })
}

/// The rectangle (x, y, w, h in the content's own coordinates) the input method's candidate window anchors to: the
/// preedit or the caret. The shell adds the field's window position and passes it to `Window::set_ime_cursor_area`.
pub fn candidate_rect(cx: &crate::cx::Cx, v: &FieldView, look: &FieldLook) -> (f32, f32, f32, f32) {
    let d = &v.display;
    let layout = cx
        .text
        .borrow_mut()
        .layout(&d.text, &look.style, None, None, Align::Start);
    let (s, e) = match &d.preedit {
        Some(r) => (r.start, r.end),
        None => {
            let c = d.caret.unwrap_or(0);
            (c, c)
        }
    };
    let a = layout.caret_rect(s, CARET_WIDTH);
    let b = layout.caret_rect(e, CARET_WIDTH);
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    (x0, a.y, (x1 - x0).max(CARET_WIDTH), a.h)
}

#[cfg(test)]
mod blink_wake_tests {
    use super::*;

    #[test]
    fn the_next_wake_is_the_next_caret_toggle_after_now() {
        // The caret toggles at last_input + k * 500 ms; the wake is the first toggle after `now`.
        assert_eq!(next_blink_at(0.0, 0.0), 500.0);
        assert_eq!(next_blink_at(499.0, 0.0), 500.0);
        assert_eq!(next_blink_at(500.0, 0.0), 1000.0);
        assert_eq!(next_blink_at(1730.0, 1000.0), 2000.0);
        // Never before `now`, also when the clock is behind the last input.
        assert!(next_blink_at(10.0, 20.0) > 10.0);
        // The caret really changes between `now` and the wake's neighbour.
        let at = next_blink_at(730.0, 100.0);
        assert_ne!(caret_on(at - 1.0, 100.0), caret_on(at, 100.0));
    }
}

#[cfg(test)]
mod area_tests {
    use super::*;

    #[test]
    fn the_area_wraps_between_its_least_and_its_most_lines() {
        let cx = crate::cx::Cx::deterministic();
        let ink = Color::new(1.0, 1.0, 1.0, 1.0);
        let look = FieldLook {
            style: TextStyle::new(15.0, 400),
            text: ink,
            placeholder: ink,
            caret: ink,
            selection: ink,
            caret_height: None,
        };
        let height = |text: &str, focused: bool| {
            let mut st = FieldState::new(TextEditor::multi_line());
            st.editor.set_text(text);
            st.set_focused(focused, 0.0);
            field_area(&cx, &st.view("", false, 0.0), &look, 200.0, (2, 4)).1
        };
        let two = height("", false);
        assert!(two > 0.0);
        assert_eq!(height("Kurz", true), two, "one line keeps the room of two");
        let three = height("a\nb\nc", true);
        assert!((three - two * 1.5).abs() < 0.6, "{three} beside {two}");
        // A double click takes the word of the line it is on, beside a short line its last one.
        let line = two / 2.0;
        let mut st = FieldState::new(TextEditor::multi_line());
        st.editor.set_text("eins\nzwei drei");
        st.set_focused(true, 0.0);
        let _ = field_area(&cx, &st.view("", false, 0.0), &look, 200.0, (2, 4));
        let Some(TextInputEvent::SelectWord(at)) = double_click_at(&cx, 4.0, line * 1.5) else {
            panic!("a word on the second line");
        };
        assert!((5..=9).contains(&at), "zwei, not eins: {at}");
        assert_eq!(
            double_click_at(&cx, 150.0, line * 0.5),
            Some(TextInputEvent::SelectWord(4)),
            "beside a short line"
        );
        // Long text wraps at the width and stops growing at four lines.
        let long = "Der Server wird gleich neu gestartet. ".repeat(12);
        assert!((height(&long, true) - two * 2.0).abs() < 0.01);
    }
}

#[cfg(test)]
mod click_tests {
    use super::*;

    /// What a double click `x` points right of the start of `text` takes.
    fn taken(text: &str, password: bool, x: f32) -> String {
        let cx = crate::cx::Cx::deterministic();
        let ink = Color::new(1.0, 1.0, 1.0, 1.0);
        let look = FieldLook {
            style: TextStyle::new(17.0, 400),
            text: ink,
            placeholder: ink,
            caret: ink,
            selection: ink,
            caret_height: None,
        };
        let mut editor = TextEditor::single_line();
        if password {
            editor = editor.password();
        }
        let mut st = FieldState::new(editor);
        st.editor.set_text(text);
        st.set_focused(true, 0.0);
        let _ = field_content(&cx, &st.view("", false, 0.0), &look);
        if let Some(ev) = double_click_at(&cx, x, 0.0) {
            st.apply(&ev, &mut swiftly_text::MemoryClipboard::default(), 0.0);
        }
        let sel = st.editor.selection();
        st.editor.text()[sel].to_owned()
    }

    #[test]
    fn a_double_click_takes_the_nearest_word() {
        assert_eq!(taken("nord big licht", false, 4.0), "nord");
        assert_eq!(
            taken("nord big licht", false, 900.0),
            "licht",
            "right of it"
        );
        assert_eq!(taken("nord big licht", false, -40.0), "nord", "left of it");
        assert_eq!(taken("nord   ", false, 900.0), "nord", "spaces at the end");
        assert_eq!(taken("nord!!!", false, 900.0), "nord", "signs at the end");
        assert_eq!(taken("???", false, 4.0), "???", "no word at all");
        assert_eq!(taken("", false, 4.0), "");
        assert_eq!(taken("two words", true, 4.0), "two words", "masked");
    }

    #[test]
    fn clicks_count_to_three_and_start_anew() {
        let mut c = Clicks::default();
        assert_eq!(c.press(10.0, 10.0, 0.0), 1);
        assert_eq!(c.press(11.0, 10.0, 200.0), 2);
        assert_eq!(c.press(11.0, 11.0, 400.0), 3);
        assert_eq!(c.press(11.0, 11.0, 600.0), 1);
        assert_eq!(c.press(40.0, 11.0, 700.0), 1, "elsewhere");
        assert_eq!(c.press(40.0, 11.0, 1300.0), 1, "too late");
    }
}
