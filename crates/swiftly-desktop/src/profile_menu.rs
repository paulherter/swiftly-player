//! The small menu under the profile picture of the top row (Mac: `MacProfileMenu.swift`): who is signed in here, add an account,
//! the settings, sign out. One menu for every page: the window owns it and draws it over everything. It grows out of the
//! picture and shrinks back into it; a second press on the picture closes it. How it looks is the shared part's
//! ([`swiftly_ui::profile_menu`]).

use swiftly_layout::Alignment;
use swiftly_render::DrawList;
use swiftly_ui::components::color;
use swiftly_ui::icons::Icons;
use swiftly_ui::profile_menu as shared;
use swiftly_ui::{Action, Cx, Env, NavKey, Node, Ui, UiEvent};

/// One account of the list.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    /// Its account key.
    pub key: String,
    /// The user's name.
    pub name: String,
    /// "kind · server".
    pub under: String,
    /// The address of the picture.
    pub picture: Option<String>,
    /// The one in use.
    pub active: bool,
}

/// What a click or a key in the menu asks the window for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    /// Use another account.
    Account(String),
    /// "Konto hinzufügen".
    Add,
    /// "Einstellungen".
    Settings,
    /// "Abmelden", confirmed.
    SignOut,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Shown {
    #[default]
    Nothing,
    Menu,
    /// "Von … abmelden?"
    Ask,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Parts {
    shown: Shown,
    /// The place of the picture the menu hangs under.
    anchor: [f32; 4],
    people: Vec<Person>,
    /// The row the arrow keys are on.
    lit: Option<usize>,
    /// Where "Abmelden" was pressed: the question opens there.
    at: Option<(f32, f32)>,
    pictures: u64,
}

/// The key and the symbol of the three rows under the people ([`word`]).
const ACTIONS: [(&str, &str); 3] = [
    ("me.add", "plus"),
    ("me.settings", "gear"),
    ("me.out", "sign-out"),
];

fn word(action: usize) -> &'static str {
    match action {
        0 => swiftly_l10n::tr("Konto hinzufügen"),
        1 => swiftly_l10n::tr("Einstellungen"),
        _ => swiftly_l10n::tr("Abmelden"),
    }
}

impl Parts {
    fn rows(&self) -> usize {
        self.people.len() + ACTIONS.len()
    }

    fn key_of(&self, row: usize) -> String {
        match row.checked_sub(self.people.len()) {
            None => format!("me.person.{row}"),
            Some(n) => ACTIONS[n.min(ACTIONS.len() - 1)].0.to_owned(),
        }
    }
}

/// The menu and its question.
pub struct ProfileMenu {
    ui: Ui<Parts>,
    parts: Parts,
    hub: crate::hub::HubSlot,
    pointer: (f32, f32),
    picked: Option<Pick>,
}

/// The picture of `p`, or the first letter of the name.
fn face(cx: &Cx, hub: &crate::hub::HubSlot, p: &Person) -> Node {
    crate::hub::avatar_node(hub, p.picture.as_deref(), shared::FACE, || {
        shared::letter(cx, &p.name)
    })
}

fn menu(p: &Parts, env: &Env, cx: &Cx, icons: &Icons, hub: &crate::hub::HubSlot) -> Node {
    let people = p
        .people
        .iter()
        .enumerate()
        .map(|(i, who)| {
            shared::person_row(
                cx,
                icons,
                color(crate::look_glow::accent()),
                &shared::Who {
                    key: &p.key_of(i),
                    name: &who.name,
                    under: &who.under,
                    active: who.active,
                    switch: swiftly_l10n::tr("Klicken zum Wechseln"),
                    lit: p.lit == Some(i),
                },
                face(cx, hub, who),
            )
        })
        .collect();
    let n = p.people.len();
    let entry = |i: usize| shared::Entry {
        key: ACTIONS[i].0,
        symbol: ACTIONS[i].1,
        label: word(i),
        lit: p.lit == Some(n + i),
    };
    let keys = shared::Keys {
        menu: "me.menu",
        card: "me.card",
        people: "me.people",
        close: "me.close",
        nothing: "me.nop",
    };
    shared::menu(
        cx,
        icons,
        env.size,
        shared::WIDTH,
        p.anchor,
        people,
        &[vec![entry(0), entry(1)], vec![entry(2)]],
        &keys,
    )
}

fn ask(p: &Parts, env: &Env, cx: &Cx, icons: &Icons) -> Node {
    let who = p.people.iter().find(|w| w.active);
    let name = who.map_or("", |w| w.name.as_str());
    crate::load_panel::action_sheet(
        cx,
        icons,
        env,
        p.at,
        &swiftly_l10n::t_args("Von %@ abmelden?", &[name.into()]),
        Some(swiftly_l10n::tr(
            "Du kannst dich jederzeit wieder anmelden.",
        )),
        &[crate::load_panel::SheetAct {
            key: "me.leave",
            symbol: "sign-out",
            label: swiftly_l10n::tr("Abmelden"),
            cautionary: true,
        }],
        "me.close",
    )
}

impl ProfileMenu {
    /// A closed menu for a window of `env`.
    pub fn new(env: Env, cx: Cx) -> ProfileMenu {
        let icons = Icons::new(&cx, env.scale);
        let hub = crate::hub::HubSlot::default();
        let hub2 = std::rc::Rc::clone(&hub);
        let ui = Ui::new(
            move |p: &Parts, env: &Env, cx: &Cx| {
                crate::hub::HubSlotExt::begin_build(&hub2);
                let over = match p.shown {
                    Shown::Nothing => None,
                    Shown::Menu => Some(menu(p, env, cx, &icons, &hub2)),
                    Shown::Ask => Some(ask(p, env, cx, &icons)),
                };
                crate::desk::over(
                    Node::fixed(env.size.w, env.size.h),
                    over,
                    Alignment::TOP_LEADING,
                )
            },
            Parts::default(),
            env,
            cx,
        );
        ProfileMenu {
            ui,
            parts: Parts::default(),
            hub,
            pointer: (0.0, 0.0),
            picked: None,
        }
    }

    /// The picture hub the accounts' pictures load through.
    pub fn attach(&mut self, hub: std::rc::Rc<crate::hub::ImageHub>) {
        crate::hub::HubSlotExt::attach(&self.hub, hub);
    }

    /// A new window size: what hangs under the picture closes, as every menu of the app does.
    pub fn set_env(&mut self, env: Env) {
        if self.ui.env().size != env.size {
            self.close();
        }
        self.ui.set_env(env);
    }

    /// Whether the menu or its question takes the clicks and keys.
    pub fn is_open(&self) -> bool {
        self.parts.shown != Shown::Nothing
    }

    /// Opens the menu under the picture at `anchor` with `people`.
    pub fn open(&mut self, anchor: [f32; 4], people: Vec<Person>) {
        self.parts = Parts {
            shown: Shown::Menu,
            anchor,
            people,
            ..Parts::default()
        };
        self.ui.set_parts(self.parts.clone());
    }

    /// Closes the menu or the question.
    pub fn close(&mut self) {
        self.parts.shown = Shown::Nothing;
        self.parts.lit = None;
        self.ui.set_parts(self.parts.clone());
    }

    /// What was chosen since the last call.
    pub fn take_pick(&mut self) -> Option<Pick> {
        self.picked.take()
    }

    fn choose(&mut self, action: Action) {
        let is = |s: &str| action == Action::from(s);
        if is("me.nop") {
            return;
        }
        if is("me.out") {
            self.parts.shown = Shown::Ask;
            self.parts.at = Some(self.pointer);
            self.parts.lit = None;
            self.ui.set_parts(self.parts.clone());
            return;
        }
        let person = (0..self.parts.people.len()).find(|i| is(&self.parts.key_of(*i)));
        self.picked = if let Some(i) = person {
            let who = &self.parts.people[i];
            (!who.active).then(|| Pick::Account(who.key.clone()))
        } else if is("me.add") {
            Some(Pick::Add)
        } else if is("me.settings") {
            Some(Pick::Settings)
        } else if is("me.leave") {
            Some(Pick::SignOut)
        } else {
            None
        };
        self.close();
    }

    fn drain(&mut self) {
        for ev in self.ui.take_events() {
            if let UiEvent::Tap(a) = ev {
                self.choose(a);
            }
        }
    }

    /// A press.
    pub fn touch_down(&mut self, x: f32, y: f32, now: f64) {
        self.pointer = (x, y);
        let [ax, ay, aw, ah] = self.parts.anchor;
        // The picture stays pressable: a second press closes the menu.
        if self.parts.shown == Shown::Menu
            && (ax..ax + aw).contains(&x)
            && (ay..ay + ah).contains(&y)
        {
            self.close();
            return;
        }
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
        self.ui.touch_up(x, y, now);
        self.drain();
    }

    /// The pointer moves without a button.
    pub fn pointer_move(&mut self, x: f32, y: f32, now: f64) {
        if self.parts.lit.take().is_some() {
            self.ui.set_parts(self.parts.clone());
        }
        self.ui.pointer_move(x, y, now);
    }

    /// Arrows walk the rows, Return takes the lit one, Escape closes.
    pub fn nav_key(&mut self, key: NavKey) {
        use swiftly_ui::Dir;
        match key {
            NavKey::Escape => self.close(),
            NavKey::Arrow(d @ (Dir::Up | Dir::Down)) if self.parts.shown == Shown::Menu => {
                self.parts.lit = shared::step(self.parts.lit, d == Dir::Down, self.parts.rows());
                self.ui.set_parts(self.parts.clone());
            }
            NavKey::Enter if self.parts.shown == Shown::Menu => {
                if let Some(row) = self.parts.lit {
                    let key = self.parts.key_of(row);
                    if let Some([x, y, w, h]) = self.ui.frame_of(key.as_str()) {
                        self.pointer = (x + w / 2.0, y + h / 2.0);
                    }
                    self.choose(Action::from(key.as_str()));
                }
            }
            _ => {}
        }
    }

    /// Where a part stands in the window (tests).
    #[doc(hidden)]
    pub fn frame_of(&self, key: &str) -> Option<[f32; 4]> {
        self.ui.frame_of(key)
    }

    /// The accessibility nodes of the open menu.
    pub fn a11y_nodes(&self) -> Vec<swiftly_ui::a11y::A11yNode> {
        self.ui.a11y_nodes()
    }

    /// One frame; the second value asks for another.
    pub fn frame(&mut self, now: f64) -> (DrawList, bool) {
        use crate::hub::HubSlotExt;
        self.hub.open();
        self.hub.frame(now);
        self.parts.pictures = self.hub.stamp();
        self.ui.set_parts(self.parts.clone());
        let mut list = self.ui.frame(now);
        self.hub.finish(&mut list);
        let loads = self.is_open() && self.hub.busy();
        (list, self.ui.needs_frame() || loads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_layout::Size;
    use swiftly_ui::{Dir, Idiom};

    const FACE_PLACE: [f32; 4] = [1216.0, 16.0, 48.0, 48.0];

    fn people(n: usize) -> Vec<Person> {
        (0..n)
            .map(|i| Person {
                key: format!("k{i}"),
                name: format!("Person {i}"),
                under: "Jellyfin \u{b7} Heimkino".into(),
                picture: None,
                active: i == 0,
            })
            .collect()
    }

    fn open(n: usize) -> ProfileMenu {
        let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
        let mut m = ProfileMenu::new(env, Cx::deterministic());
        let _ = m.frame(0.0);
        m.open(FACE_PLACE, people(n));
        let _ = m.frame(10.0);
        let _ = m.frame(1000.0);
        m
    }

    fn click(m: &mut ProfileMenu, key: &str) {
        let [x, y, w, h] = m.frame_of(key).expect(key);
        m.touch_down(x + w / 2.0, y + h / 2.0, 1100.0);
        m.touch_up(x + w / 2.0, y + h / 2.0, 1150.0);
    }

    #[test]
    fn it_hangs_under_the_picture_and_ends_with_it() {
        let m = open(1);
        let [x, y, w, h] = m.frame_of("me.card").unwrap();
        assert_eq!((x + w, y), (1264.0, 70.0));
        assert_eq!(w, 300.0);
        assert!((h - 226.0).abs() < 0.6, "{h}");
    }

    #[test]
    fn many_people_scroll_and_the_three_rows_stay_in_sight() {
        let m = open(30);
        let [_, y, _, h] = m.frame_of("me.card").unwrap();
        let [_, oy, _, oh] = m.frame_of("me.out").unwrap();
        assert!(y + h <= 800.0 && oy + oh <= y + h);
    }

    #[test]
    fn each_row_asks_for_its_own() {
        for (key, want) in [
            ("me.person.1", Some(Pick::Account("k1".into()))),
            ("me.person.0", None),
            ("me.add", Some(Pick::Add)),
            ("me.settings", Some(Pick::Settings)),
        ] {
            let mut m = open(2);
            click(&mut m, key);
            assert_eq!(m.take_pick(), want, "{key}");
            assert!(!m.is_open(), "{key}");
        }
    }

    #[test]
    fn signing_out_asks_first() {
        let mut m = open(1);
        click(&mut m, "me.out");
        assert!(m.is_open() && m.take_pick().is_none());
        let _ = m.frame(1200.0);
        let _ = m.frame(2000.0);
        click(&mut m, "me.leave");
        assert_eq!(m.take_pick(), Some(Pick::SignOut));
        assert!(!m.is_open());
    }

    #[test]
    fn a_second_press_on_the_picture_a_click_beside_and_escape_close_it() {
        let mut m = open(1);
        m.touch_down(1240.0, 40.0, 1100.0);
        assert!(!m.is_open());
        let mut m = open(1);
        m.touch_down(300.0, 500.0, 1100.0);
        m.touch_up(300.0, 500.0, 1150.0);
        assert!(!m.is_open() && m.take_pick().is_none());
        let mut m = open(1);
        m.nav_key(NavKey::Escape);
        assert!(!m.is_open());
    }

    #[test]
    fn the_keyboard_walks_the_rows() {
        let mut m = open(1);
        for _ in 0..3 {
            m.nav_key(NavKey::Arrow(Dir::Down));
        }
        m.nav_key(NavKey::Enter);
        assert_eq!(m.take_pick(), Some(Pick::Settings));
    }
}
