//! "Vom Server löschen" (`DeleteFlowSheet`): the box at the click like "Problem melden". Confirm lists the
//! versions to delete (tick, size) with "Löschen"; then the core's steps (files, Seerr, library, check) each with its
//! state; a step that hangs says why and "Erneut versuchen" resumes there. The state, the steps, the rules (one
//! version at least, the device's delete lock, resume at the failed step) and every text of the flow are the core's
//! (`swiftly_vm::SeerrDeleteScreen`); this is the presentation plus the click and key routing.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::browse::wide;
use crate::home::{fill_frame, ins, text};
use crate::load_panel::{CLICK_EDGE, CLICK_ROW, ClickSheet, press_row};
use crate::player_glyphs::Glyphs;
use crate::report_sheet::{held, st};
use crate::seerr_desk::Desk;
use swiftly_design::tokens_generated::color;
use swiftly_layout::{Align, Alignment};
use swiftly_render::DrawList;
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::{Action, Cx, Env, Node, Ui, UiEvent};
use swiftly_vm::{DeleteLibrary, DeletePhase, SeerrDeleteInfo, SeerrDeleteScreen, StepState};

type Screen = SeerrDeleteScreen<crate::seerr_start::Seated, swiftly_seerr::NoCookies>;

/// One turn of the loader in milliseconds (the Mac's `Components.swift:104`), 12 steps.
const TURN_MS: f64 = 700.0;

/// What the card draws; compared by value so the view re-runs only when something changed.
#[derive(Clone, PartialEq)]
struct Parts {
    info: Option<SeerrDeleteInfo>,
    /// The loader's step (0..12) while a step runs.
    tick: u8,
    /// Where the click was that opened it.
    at: Option<(f32, f32)>,
}

fn view(p: &Parts, env: &Env, cx: &Cx, icons: &Icons, glyphs: &Glyphs) -> Node {
    let Some(info) = &p.info else {
        return fill_frame(
            Node::vstack(Align::Start, Some(0.0), vec![]),
            Alignment::CENTER,
        );
    };
    let accent = crate::look_glow::accent();
    let f = crate::forms::fm(env);
    let edge = ins(0.0, CLICK_EDGE, 0.0, CLICK_EDGE);
    let line = |s: &str, style, tone| text(cx, s, style, tone, Some(1), swiftly_text::Align::Start);
    if info.phase == DeletePhase::Confirm {
        let mut sheet =
            ClickSheet::new(cx, swiftly_l10n::tr("Vom Server löschen")).closing("dl:close");
        sheet.name(cx, &info.title, 2);
        sheet.gap(swiftly_design::tokens_generated::desktop::SPACE_XS);
        sheet.note(
            cx,
            swiftly_l10n::tr("Die Dateien werden gelöscht. Das lässt sich nicht zurücknehmen."),
            8.0,
        );
        for v in &info.versions {
            let (glyph, tone) = if v.chosen {
                ("check-square.fill", accent)
            } else {
                ("square", color::TEXT_TERTIARY)
            };
            let mut cells = vec![
                icons.node(glyph, 17.0, true, color(tone)).a11y_hidden(),
                line(&v.label, st(15.0, 400), color::TEXT_PRIMARY),
                Node::rest(),
            ];
            if let Some(size) = &v.size {
                cells.push(line(size, st(13.0, 400), color::TEXT_TERTIARY).layout_priority(1.0));
            }
            sheet.push(
                press_row(
                    Node::hstack(Align::Center, Some(8.0), cells).padding(edge),
                    Alignment::LEADING,
                    50.0,
                    &f,
                    &format!("dl:ver:{}", u8::from(v.is4k)),
                    &v.label,
                )
                .a11y(
                    swiftly_ui::a11y::A11yNode::new(
                        format!("delete-version-{}", v.label),
                        swiftly_ui::a11y::Role::Button,
                        &v.label,
                    )
                    .with_selected(v.chosen),
                ),
            );
        }
        sheet.line();
        let (key, tone) = if info.versions.iter().any(|v| v.chosen) {
            (Some("dl:run"), crate::look_glow::warning())
        } else {
            (None, color::TEXT_TERTIARY)
        };
        let label = swiftly_l10n::tr("Löschen (Titel vom Server)");
        sheet.word(cx, &f, key, label, tone, CLICK_ROW);
        sheet.line();
        sheet.cancel(cx, &f, "dl:close", swiftly_l10n::tr("Abbrechen"));
        return sheet.node(env, p.at);
    }
    let heading = info.headline.as_deref().unwrap_or(&info.title);
    let mut sheet = ClickSheet::new(cx, heading).closing("dl:close");
    for (i, step) in info.steps.iter().enumerate() {
        let mark = match step.state {
            StepState::Done => icons.node("check-circle.fill", 19.0, true, color(accent)),
            StepState::Running => glyphs.arc(p.tick, 19.0, color(accent)),
            StepState::Failed => icons.node(
                "warning.fill",
                18.0,
                true,
                color(crate::look_glow::warning()),
            ),
            StepState::Pending => icons.node("circle", 17.0, true, color(color::TEXT_TERTIARY)),
        };
        let tone = if step.state == StepState::Pending {
            color::TEXT_TERTIARY
        } else {
            color::TEXT_PRIMARY
        };
        let word = match step.state {
            StepState::Done => "done",
            StepState::Running => "running",
            StepState::Failed => "failed",
            StepState::Pending => "pending",
        };
        let cells = vec![
            mark.frame(Some(22.0), Some(22.0), Alignment::CENTER)
                .a11y_hidden(),
            line(&step.label, st(15.0, 400), tone),
        ];
        sheet.push(
            wide(
                Node::hstack(Align::Center, Some(12.0), cells).padding(edge),
                Alignment::LEADING,
            )
            .frame(None, Some(46.0), Alignment::LEADING)
            .a11y(swiftly_ui::a11y::A11yNode::new(
                format!("delete-step-{i}-{word}"),
                swiftly_ui::a11y::Role::Text,
                &step.label,
            )),
        );
    }
    if let Some(error) = &info.error {
        sheet.text(
            cx,
            error,
            st(13.0, 400),
            crate::look_glow::warning(),
            (8.0, 8.0),
        );
    }
    if info.phase != DeletePhase::Running {
        sheet.line();
        if info.can_retry {
            let label = swiftly_l10n::tr("Erneut versuchen");
            sheet.word(cx, &f, Some("dl:retry"), label, accent, CLICK_ROW);
            sheet.line();
        }
        let label = swiftly_l10n::tr("Schließen");
        sheet.word(
            cx,
            &f,
            Some("dl:close"),
            label,
            color::TEXT_SECONDARY,
            CLICK_ROW,
        );
    }
    sheet.node(env, p.at)
}

/// What reading the title for the sheet found.
enum Prepared {
    /// The title has no TMDB id (or cannot be read).
    NoTmdb,
    /// Seerr does not know it (or this account / device may not delete).
    Unknown,
    /// The sheet is ready.
    Ready(Arc<Screen>),
}

type Pending = Arc<Mutex<Option<Prepared>>>;

/// One delete: the library item, the core's flow and whether its steps are out. The steps belong to the flow, not to the sheet:
/// closing the sheet leaves them running.
struct Work {
    item: String,
    screen: Arc<Screen>,
    busy: Arc<AtomicBool>,
}

impl Work {
    /// Takes the right to start the steps; `None` while they are out, so no second click starts them again.
    fn claim(&self) -> Option<(Arc<Screen>, Arc<AtomicBool>)> {
        (!self.busy.swap(true, Ordering::SeqCst))
            .then(|| (Arc::clone(&self.screen), Arc::clone(&self.busy)))
    }

    fn busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }
}

/// The host's media server for the steps "Jellyfin liest neu ein" and "Prüfen": this account's library.
fn library_of(
    core: &Arc<crate::live::Core>,
    account: &swiftly_vm::AccountRef,
) -> Option<DeleteLibrary> {
    let client = Arc::new(core.client_for(account).ok()?);
    let (a, b) = (Arc::clone(&client), client);
    Some(DeleteLibrary {
        find: Arc::new(move |art: String, tmdb: i64| {
            let c = Arc::clone(&a);
            Box::pin(async move {
                let kind = if art == "tv" { "Series" } else { "Movie" };
                c.item_id_by_tmdb(tmdb, kind).await.ok().flatten()
            })
        }),
        refresh: Arc::new(move || {
            let c = Arc::clone(&b);
            Box::pin(async move { c.scan_libraries().await.is_ok() })
        }),
        pause: Arc::new(|d: Duration| Box::pin(tokio::time::sleep(d))),
    })
}

/// The sheet: closed or open, it takes every click and key while it is open.
pub struct DeleteSheet {
    ui: Ui<Parts>,
    work: Option<Work>,
    /// Deletes whose sheet was closed while their steps ran.
    behind: Vec<Work>,
    /// The item the sheet that is about to open belongs to.
    item: String,
    desk: Option<Desk>,
    parts: Parts,
    pending: Option<Pending>,
    /// The title page behind goes back when the sheet closes after "done" (the Mac's `finished`).
    back_when_done: bool,
    /// Set when the sheet was closed on a finished delete that asked for the page to go back.
    went: bool,
    now: f64,
    notes: Vec<String>,
    /// The last press on the window while the sheet was closed, and the one it opened under.
    click: Option<(f32, f32)>,
    at: Option<(f32, f32)>,
}

impl DeleteSheet {
    /// A closed sheet for a window of `env`.
    pub fn new(env: Env, cx: Cx) -> DeleteSheet {
        let icons = Icons::new(&cx, env.scale);
        let glyphs = Glyphs::new(&cx, env.scale);
        let parts = Parts {
            info: None,
            tick: 0,
            at: None,
        };
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| view(p, env, cx, &icons, &glyphs),
            parts.clone(),
            env,
            cx,
        );
        DeleteSheet {
            ui,
            work: None,
            behind: Vec::new(),
            item: String::new(),
            desk: None,
            parts,
            pending: None,
            back_when_done: false,
            went: false,
            now: 0.0,
            notes: Vec::new(),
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

    /// Whether the title is being read for a sheet that is about to open.
    pub fn opening(&self) -> bool {
        self.pending.is_some()
    }

    /// Reads library item `item_id` (its TMDB id and file size, then the versions Seerr knows) and opens the confirm
    /// sheet on it. `back` says the title page behind goes back once the delete is done.
    pub fn begin(
        &mut self,
        desk: &Desk,
        core: &Arc<crate::live::Core>,
        account: &swiftly_vm::AccountRef,
        item_id: &str,
        back: bool,
    ) {
        if self.open() || self.pending.is_some() {
            return;
        }
        // Its steps still run: the sheet comes back on them instead of asking for a second delete.
        if self.resume(item_id) {
            self.back_when_done = back;
            return;
        }
        let Ok(client) = core.client_for(account) else {
            return;
        };
        let slot: Pending = Arc::new(Mutex::new(None));
        let out = Arc::clone(&slot);
        let id = item_id.to_owned();
        let language = swiftly_l10n::current_locale().language().to_owned();
        let screen = SeerrDeleteScreen::new(Arc::clone(desk.hub()), library_of(core, account));
        self.desk = Some(desk.clone());
        item_id.clone_into(&mut self.item);
        self.back_when_done = back;
        desk.run(async move {
            let found = swiftly_vm::delete_place_of_item(&client, &id, &language).await;
            let answer = match found {
                None => Prepared::NoTmdb,
                Some((place, size)) => {
                    match screen
                        .prepare(place.art, place.tmdb, place.title, size, None)
                        .await
                    {
                        Some(_) => Prepared::Ready(screen),
                        None => Prepared::Unknown,
                    }
                }
            };
            *held(&out) = Some(answer);
        });
        self.pending = Some(slot);
    }

    /// Opens the sheet again on the delete of `item_id` that still runs behind it; `false` when there is none.
    fn resume(&mut self, item_id: &str) -> bool {
        let Some(n) = self.behind.iter().position(|w| w.item == item_id) else {
            return false;
        };
        self.work = Some(self.behind.remove(n));
        self.at = self.click;
        self.sync();
        true
    }

    /// Lets go of the closed deletes whose steps are over; a finished one took its title from the lists.
    fn settle_behind(&mut self) {
        self.behind.retain(|w| {
            if w.busy() {
                return true;
            }
            if w.screen.info().phase == DeletePhase::Done {
                crate::desk::note_list_change();
            }
            w.screen.close();
            false
        });
    }

    /// Opens the sheet when the answer came in (once per request); call every frame.
    pub fn poll(&mut self, now: f64) {
        self.now = now;
        self.settle_behind();
        let Some(slot) = &self.pending else { return };
        let Some(answer) = held(slot).take() else {
            return;
        };
        self.pending = None;
        match answer {
            Prepared::NoTmdb => self
                .notes
                .push(swiftly_l10n::t("Dieser Titel hat keine TMDB-Nummer.")),
            Prepared::Unknown => self
                .notes
                .push(swiftly_l10n::t("Seerr kennt diesen Titel nicht.")),
            Prepared::Ready(screen) => {
                self.work = Some(Work {
                    item: std::mem::take(&mut self.item),
                    screen,
                    busy: Arc::default(),
                });
                self.at = self.click;
                self.sync();
            }
        }
    }

    /// A line for the strip at the bottom (the title could not start a delete), once.
    pub fn take_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    /// The title page behind should go back (the delete is done and the sheet was closed), once.
    pub fn take_went(&mut self) -> bool {
        std::mem::take(&mut self.went)
    }

    /// Closes the sheet (Escape, "Abbrechen", "Schließen", a click beside it). Steps under way run on; after a finished delete
    /// the page behind goes back.
    pub fn close(&mut self) {
        let done = self
            .work
            .as_ref()
            .is_some_and(|w| w.screen.info().phase == DeletePhase::Done);
        match self.work.take() {
            Some(w) if w.busy() && !done => self.behind.push(w),
            Some(w) => w.screen.close(),
            None => {}
        }
        self.went = done && self.back_when_done;
        if done {
            // The title left the library: Start, Library and the lists refetch the next time they are in front.
            crate::desk::note_list_change();
        }
        self.parts = Parts {
            info: None,
            tick: 0,
            at: None,
        };
        self.ui.set_parts(self.parts.clone());
    }

    /// Another account is in front: the sheet goes, also one that is about to open, and no delete under way takes another
    /// step. What a step already sent is done.
    pub fn leave(&mut self) {
        for w in self.behind.drain(..).chain(self.work.take()) {
            w.screen.close();
        }
        self.pending = None;
        self.desk = None;
        self.back_when_done = false;
        self.close();
        self.notes.clear();
    }

    fn running(&self) -> bool {
        self.parts
            .info
            .as_ref()
            .is_some_and(|i| i.phase == DeletePhase::Running)
    }

    /// Pulls the core's state into what is drawn.
    fn sync(&mut self) {
        let Some(work) = &self.work else { return };
        let info = work.screen.info();
        let tick = if info.phase == DeletePhase::Running {
            ((self.now / (TURN_MS / 12.0)) as u64 % 12) as u8
        } else {
            0
        };
        let parts = Parts {
            info: Some(info),
            tick,
            at: self.at,
        };
        if parts != self.parts {
            self.parts = parts;
            self.ui.set_parts(self.parts.clone());
        }
    }

    fn run(&mut self) {
        let Some(desk) = self.desk.clone() else {
            return;
        };
        let Some((screen, busy)) = self.work.as_ref().and_then(Work::claim) else {
            return;
        };
        desk.run(async move {
            let _ = screen.run_chosen().await;
            busy.store(false, Ordering::SeqCst);
        });
        // The flow marks its first step at once, so the next sync draws the steps.
    }

    fn retry(&mut self) {
        let Some(desk) = self.desk.clone() else {
            return;
        };
        let Some((screen, busy)) = self.work.as_ref().and_then(Work::claim) else {
            return;
        };
        desk.run(async move {
            let _ = screen.retry().await;
            busy.store(false, Ordering::SeqCst);
        });
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            let UiEvent::Tap(a) = ev else { continue };
            let is = |s: &str| a == Action::from(s);
            if is("dl:close") {
                self.close();
                return;
            }
            if is("dl:run") {
                self.run();
            } else if is("dl:retry") {
                self.retry();
            } else if let Some(Work { screen, .. }) = &self.work {
                for is4k in [false, true] {
                    if is(&format!("dl:ver:{}", u8::from(is4k))) {
                        screen.toggle(is4k);
                    }
                }
            }
        }
        self.sync();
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

    /// Escape closes the sheet; a delete under way runs on without it.
    pub fn escape(&mut self) {
        self.close();
    }

    /// Return: "Löschen" is not the default (nothing is deleted by an accidental key); on a finished sheet it closes.
    pub fn enter(&mut self) {
        let done = self
            .parts
            .info
            .as_ref()
            .is_some_and(|i| i.phase == DeletePhase::Done);
        if done {
            self.close();
        }
    }

    /// One frame; the second value asks for another (the loader, a step under way, an animation).
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        self.now = now;
        self.sync();
        let list = self.ui.frame(now);
        self.drain();
        (
            list,
            self.running() || self.pending.is_some() || self.ui.needs_frame(),
        )
    }

    /// The accessibility nodes of the open sheet.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// The sheet's state (tests).
    #[doc(hidden)]
    pub fn state(&self) -> Option<SeerrDeleteInfo> {
        self.work.as_ref().map(|w| w.screen.info())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(item: &str, busy: bool) -> Work {
        let hub = swiftly_vm::SeerrHub::new(None, "de".to_owned());
        Work {
            item: item.to_owned(),
            screen: SeerrDeleteScreen::new(hub, None),
            busy: Arc::new(AtomicBool::new(busy)),
        }
    }

    fn sheet() -> DeleteSheet {
        let env = Env::new(
            swiftly_layout::Size::new(1280.0, 800.0),
            1.0,
            swiftly_ui::Idiom::Desktop,
        );
        DeleteSheet::new(env, Cx::deterministic())
    }

    #[test]
    fn closing_during_the_steps_keeps_them_and_the_same_title_comes_back_to_them() {
        let mut s = sheet();
        s.work = Some(work("film", true));
        let busy = Arc::clone(&s.work.as_ref().expect("the delete").busy);
        s.sync();
        assert!(s.open());
        s.escape();
        assert!(!s.open(), "the sheet goes at once");
        s.poll(0.0);
        assert_eq!(s.behind.len(), 1, "its steps are still out");
        assert!(!s.take_went(), "the page behind stays");
        assert!(!s.resume("another"), "another title asks anew");
        assert!(s.resume("film") && s.open() && s.behind.is_empty());
        assert!(Arc::ptr_eq(
            &busy,
            &s.work.as_ref().expect("the same delete").busy
        ));
        // Closed again and over: nothing is kept.
        s.close();
        busy.store(false, Ordering::SeqCst);
        s.poll(1.0);
        assert!(s.behind.is_empty());
    }

    #[test]
    fn another_account_takes_every_sheet_away() {
        let mut s = sheet();
        s.behind.push(work("series", true));
        s.work = Some(work("film", true));
        s.pending = Some(Arc::new(Mutex::new(Some(Prepared::NoTmdb))));
        s.back_when_done = true;
        s.sync();
        s.leave();
        s.poll(0.0);
        assert!(!s.open() && !s.opening() && s.behind.is_empty());
        assert!(!s.take_went() && s.take_notes().is_empty());
        assert!(!s.resume("film") && !s.resume("series"));
    }

    #[test]
    fn the_steps_start_once() {
        let w = work("film", false);
        let (_, busy) = w.claim().expect("the first click starts them");
        assert!(w.claim().is_none(), "a second one does not");
        busy.store(false, Ordering::SeqCst);
        assert!(w.claim().is_some(), "after a failed step they may go on");
    }
}
