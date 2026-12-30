//! "Problem melden" (`ReportIssueSheet`): the box at the click with the four
//! kinds, a few words and "Melden", then "Gemeldet. Danke." The state, the rules (a few words are needed, one send,
//! a late answer is ignored), the place and every text are the core's (`swiftly_vm::SeerrReportFlow`); this is only
//! the presentation plus the keyboard of the one text field.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::browse::wide;
use crate::home::{fill_frame, ins, text};
use crate::load_panel::{CLICK_EDGE, CLICK_ROW, CLICK_W, ClickSheet, press_row};
use crate::seerr_desk::Desk;
use swiftly_design::TextStyle;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment};
use swiftly_render::DrawList;
use swiftly_seerr::issues::IssueKind;
use swiftly_ui::components::color;
use swiftly_ui::field::{FieldLook, FieldState, FieldView};
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node, Ui, UiEvent};
use swiftly_vm::{ReportInfo, ReportPhase, SeerrPlace, SeerrReportFlow};

type Flow = SeerrReportFlow<crate::seerr_start::Seated, swiftly_seerr::NoCookies>;

pub(crate) fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the card draws; compared by value so the view re-runs only when something changed (the blink included).
#[derive(Clone, PartialEq)]
struct Parts {
    info: Option<ReportInfo>,
    field: Option<FieldView>,
    /// Where the click was that opened it.
    at: Option<(f32, f32)>,
}

pub(crate) fn st(size: f32, weight: u16) -> TextStyle {
    TextStyle {
        size,
        weight,
        tracking: 0.0,
        uppercase: false,
    }
}

const KINDS: [IssueKind; 4] = [
    IssueKind::Video,
    IssueKind::Audio,
    IssueKind::Subtitles,
    IssueKind::Other,
];

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &Icons) -> Node {
    let (Some(info), Some(fv)) = (&p.info, &p.field) else {
        return fill_frame(
            Node::vstack(Align::Start, Some(0.0), vec![]),
            Alignment::CENTER,
        );
    };
    let accent = crate::look_glow::accent();
    let f = crate::forms::fm(env);
    let mut sheet = ClickSheet::new(cx, &info.heading).closing("rp:cancel");
    if !info.title.is_empty() {
        sheet.name(cx, &info.title, 1);
        if let Some(l) = &info.line {
            sheet.note(cx, l, 0.0);
        }
        sheet.gap(swiftly_design::tokens_generated::desktop::SPACE_SM);
    }
    let edge = ins(0.0, CLICK_EDGE, 0.0, CLICK_EDGE);
    if info.phase == ReportPhase::Sent {
        sheet.push(
            wide(
                Node::hstack(
                    Align::Center,
                    Some(8.0),
                    vec![
                        icons
                            .node("check-circle", 18.0, true, color(accent))
                            .a11y_hidden(),
                        body(cx, &info.sent_text, 2),
                    ],
                )
                .padding(edge),
                Alignment::LEADING,
            )
            .frame(None, Some(CLICK_ROW), Alignment::LEADING)
            .a11y(swiftly_ui::a11y::A11yNode::new(
                "report-sent",
                swiftly_ui::a11y::Role::Text,
                &info.sent_text,
            )),
        );
        sheet.line();
        sheet.word(cx, &f, Some("rp:done"), &info.done_text, accent, CLICK_ROW);
        return sheet.node(env, p.at);
    }
    for (i, row) in info.kinds.iter().enumerate() {
        let mut cells = vec![body(cx, &row.text, 1), Node::rest()];
        if row.selected {
            cells.push(icons.node("check", 14.0, true, color(accent)).a11y_hidden());
        }
        sheet.push(
            press_row(
                Node::hstack(Align::Center, Some(8.0), cells).padding(edge),
                Alignment::LEADING,
                46.0,
                &f,
                &format!("rp:kind:{i}"),
                &row.text,
            )
            .a11y(
                swiftly_ui::a11y::A11yNode::new(
                    format!("report-kind-{i}"),
                    swiftly_ui::a11y::Role::Button,
                    &row.text,
                )
                .with_selected(row.selected),
            ),
        );
    }
    let mut style = swiftly_text::TextStyle::from(st(15.0, 400));
    let line = crate::forms::onest_line(15.0);
    style.line_height = swiftly_text::LineHeight::Points(line);
    let look = FieldLook {
        style,
        text: color(color::TEXT_PRIMARY),
        placeholder: color(color::TEXT_TERTIARY),
        caret: color(accent),
        selection: color(accent).with_alpha(0.30),
        caret_height: Some(18.0),
    };
    // One line, 12 of air around it, on `Theme.area` with `Theme.cornerField` (22); 8 above and below.
    let field = Node::hstack(
        Align::Center,
        Some(0.0),
        vec![
            swiftly_ui::field::field_content(cx, fv, &look),
            Node::rest(),
        ],
    )
    .padding(ins(12.0, 12.0, 12.0, 12.0))
    .frame(
        Some(CLICK_W - 2.0 * CLICK_EDGE),
        Some(line + 24.0),
        Alignment::LEADING,
    )
    .clipped()
    .background(
        Node::rect(color(color::SURFACE_CONTROL), 22.0),
        Alignment::CENTER,
    )
    .overlay(
        crate::forms::focus_line(22.0, fv.focused),
        Alignment::CENTER,
    )
    .key("rp:field")
    .on_tap(Action::from("rp:field"))
    .text_box()
    .a11y(swiftly_ui::a11y::A11yNode::new(
        "report-message",
        swiftly_ui::a11y::Role::TextField,
        &info.placeholder,
    ))
    .padding(ins(8.0, CLICK_EDGE, 8.0, CLICK_EDGE));
    sheet.push(field);
    if let ReportPhase::Failed(why) = &info.phase {
        sheet.text(
            cx,
            why,
            st(13.0, 400),
            crate::look_glow::warning(),
            (0.0, 8.0),
        );
    }
    sheet.line();
    let (key, tone) = if info.can_send {
        (Some("rp:send"), accent)
    } else {
        (None, color::TEXT_TERTIARY)
    };
    sheet.word(cx, &f, key, &info.send_label, tone, CLICK_ROW);
    sheet.line();
    sheet.cancel(cx, &f, "rp:cancel", &info.cancel_text);
    sheet.node(env, p.at)
}

/// A row's text (15 regular in the font colour).
fn body(cx: &Cx, s: &str, lines: usize) -> Node {
    text(
        cx,
        s,
        st(15.0, 400),
        color::TEXT_PRIMARY,
        Some(lines),
        swiftly_text::Align::Start,
    )
}

/// A report on its way to being opened: the place is read from the server on the network runtime.
type Pending = Arc<Mutex<Option<Option<SeerrPlace>>>>;

/// The sheet: closed or open, it takes every click and key while it is open.
pub struct ReportSheet {
    ui: Ui<Parts>,
    flow: Option<Arc<Flow>>,
    desk: Option<Desk>,
    field: FieldState,
    parts: Parts,
    pending: Option<Pending>,
    now: f64,
    /// The last press on the window while the sheet was closed, and the one it opened under.
    click: Option<(f32, f32)>,
    at: Option<(f32, f32)>,
}

impl ReportSheet {
    /// A closed sheet for a window of `env`.
    pub fn new(env: Env, cx: Cx) -> ReportSheet {
        let icons = Icons::new(&cx, env.scale);
        let parts = Parts {
            info: None,
            field: None,
            at: None,
        };
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons),
            parts.clone(),
            env,
            cx,
        );
        ReportSheet {
            ui,
            flow: None,
            desk: None,
            field: FieldState::new(swiftly_text::TextEditor::single_line()),
            parts,
            pending: None,
            now: 0.0,
            click: None,
            at: None,
        }
    }

    /// A press on the window while the sheet is closed: it opens under the last one.
    pub fn clicked(&mut self, x: f32, y: f32) {
        self.click = Some((x, y));
    }

    /// A new window size.
    pub fn set_env(&mut self, env: Env) {
        self.ui.set_env(env);
    }

    /// Whether the sheet is up (it takes every click and key).
    pub fn open(&self) -> bool {
        self.parts.info.is_some()
    }

    /// Whether a place is being read for a report that is about to open.
    pub fn opening(&self) -> bool {
        self.pending.is_some()
    }

    /// The sheet's field has the keyboard.
    pub fn wants_text(&self) -> bool {
        self.open() && self.field.focused && self.phase_editable()
    }

    fn phase_editable(&self) -> bool {
        self.flow.as_ref().is_some_and(|f| {
            matches!(
                f.info().phase,
                ReportPhase::Editing | ReportPhase::Failed(_)
            )
        })
    }

    /// Reads the place of library item `item_id` (the player's position for a film or an episode) and opens the sheet on
    /// it when it has a TMDB id. The read runs on the network runtime; [`ReportSheet::poll`] picks the answer up.
    pub fn begin(
        &mut self,
        desk: &Desk,
        core: &Arc<crate::live::Core>,
        account: &swiftly_vm::AccountRef,
        item_id: &str,
        seconds: Option<f64>,
    ) {
        if self.open() || self.pending.is_some() {
            return;
        }
        let Ok(client) = core.client_for(account) else {
            return;
        };
        let slot: Pending = Arc::new(Mutex::new(None));
        let out = Arc::clone(&slot);
        let id = item_id.to_owned();
        self.desk = Some(desk.clone());
        desk.run(async move {
            let place = swiftly_vm::place_of_item(&client, &id, seconds).await;
            *held(&out) = Some(place);
        });
        self.pending = Some(slot);
    }

    /// Opens the sheet when the place came in (once per request); call every frame.
    pub fn poll(&mut self, now: f64) {
        self.now = now;
        let Some(slot) = &self.pending else { return };
        let Some(place) = held(slot).take() else {
            return;
        };
        self.pending = None;
        let (Some(desk), Some(place)) = (self.desk.clone(), place) else {
            return;
        };
        let flow = Flow::new(Arc::clone(desk.admin()), swiftly_l10n::current_locale());
        flow.start(place);
        self.field = FieldState::new(swiftly_text::TextEditor::single_line());
        self.at = self.click;
        self.flow = Some(flow);
        self.sync();
    }

    /// Closes the sheet (Escape, "Abbrechen", "Fertig").
    pub fn close(&mut self) {
        if let Some(flow) = self.flow.take() {
            flow.close();
        }
        self.field.set_focused(false, self.now);
        self.parts = Parts {
            info: None,
            field: None,
            at: None,
        };
        self.ui.set_parts(self.parts.clone());
    }

    /// Pulls the core's state and the field into what is drawn.
    fn sync(&mut self) {
        let Some(flow) = &self.flow else { return };
        let info = flow.info();
        let placeholder = info.placeholder.clone();
        let parts = Parts {
            field: Some(self.field.view(&placeholder, false, self.now)),
            info: Some(info),
            at: self.at,
        };
        if parts != self.parts {
            self.parts = parts;
            self.ui.set_parts(self.parts.clone());
        }
    }

    fn send(&mut self) {
        let (Some(flow), Some(desk)) = (self.flow.clone(), self.desk.clone()) else {
            return;
        };
        if !flow.info().can_send {
            return;
        }
        self.field.set_focused(false, self.now);
        // `send` marks the phase at once (`Sending`), so the next sync draws "Wird gemeldet …".
        desk.run(async move {
            let _ = flow.send().await;
        });
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            let UiEvent::Tap(a) = ev else { continue };
            let is = |s: &str| a == Action::from(s);
            if is("rp:cancel") || is("rp:done") {
                self.close();
                return;
            }
            if is("rp:send") {
                self.send();
            } else if is("rp:field") {
                self.field.set_focused(true, self.now);
            } else if let Some(flow) = &self.flow {
                for (i, kind) in KINDS.into_iter().enumerate() {
                    if is(&format!("rp:kind:{i}")) {
                        flow.set_kind(kind);
                    }
                }
            }
        }
        self.sync();
    }

    /// The text area of the field with the keyboard (`[x, y, w, h]`), for the pointer.
    pub(crate) fn field_area(&self) -> Option<[f32; 4]> {
        self.ui.frame_of(swiftly_ui::field::CONTENT_KEY)
    }

    /// What of a text field lies at `(x, y)`.
    pub(crate) fn text_hit(&self, x: f32, y: f32) -> swiftly_ui::field::TextHit {
        self.ui.text_hit(x, y)
    }

    /// A press.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        self.ui.touch_down(x, y, now);
        self.drain();
    }

    /// The pointer moves while pressed.
    pub fn touch_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.touch_move(x, y, now);
        self.ui.pointer_move(x, y, now);
    }

    /// The press ends.
    pub fn touch_up(&mut self, x: f32, y: f32, now: f64) {
        self.now = now;
        self.ui.touch_up(x, y, now);
        self.drain();
    }

    /// The pointer moves without a button.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        self.ui.pointer_move(x, y, now);
    }

    /// Escape: the sheet goes (a send on its way finishes without it).
    pub fn escape(&mut self) {
        self.close();
    }

    /// Return without the field: closes once it is sent. A report goes out only by its own row.
    pub fn enter(&mut self) {
        let sent = self
            .flow
            .as_ref()
            .is_some_and(|f| f.info().phase == ReportPhase::Sent);
        if sent {
            self.close();
        }
    }

    /// One text-input event for the field; returns whether it took it. Return ends the writing.
    pub fn text_event(&mut self, ev: &swiftly_text::TextInputEvent) -> bool {
        if !self.wants_text() {
            return false;
        }
        let mut clip = crate::field_book::SystemClipboard;
        let out = self.field.apply(ev, &mut clip, self.now);
        if let Some(flow) = &self.flow {
            flow.set_message(self.field.editor.text());
        }
        if out.submitted {
            self.field.set_focused(false, self.now);
        }
        self.sync();
        true
    }

    /// One frame; the second value asks for another (a blinking caret, a send on its way, an animation).
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        self.sync();
        let list = self.ui.frame(now);
        self.drain();
        // The caret of a focused field wakes the window by itself (`next_wake`), not every vsync.
        let busy = self.pending.is_some()
            || self
                .flow
                .as_ref()
                .is_some_and(|f| f.info().phase == ReportPhase::Sending);
        (list, busy || self.ui.needs_frame())
    }

    /// The next moment (ms, app clock) the sheet changes without an event: the caret of its focused field toggles.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.wants_text()
            .then(|| swiftly_ui::field::next_blink_at(now, self.field.last_input_ms))
    }

    /// The accessibility nodes of the open sheet.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// The kind chosen and the words written (tests).
    #[doc(hidden)]
    pub fn state(&self) -> Option<ReportInfo> {
        self.flow.as_ref().map(|f| f.info())
    }
}
