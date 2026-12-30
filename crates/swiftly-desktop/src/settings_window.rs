//! The settings on Windows and Linux: a window over the app, as on the Mac (`MacSettings.swift`). The areas stand at the left, the
//! chosen one's page at the right; the parts are `swiftly_ui::window_rows`. The rows, their words and values come from the core's
//! tree pages, the taps go where they went before.

use super::*;
use swiftly_ui::window_rows::{self as win, metric};

/// The areas of the window, in the order of the column.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Area {
    Account,
    Start,
    Playback,
    Look,
    Downloads,
    Server,
    Help,
}

impl Area {
    pub(super) const ALL: [Area; 7] = [
        Area::Account,
        Area::Start,
        Area::Playback,
        Area::Look,
        Area::Downloads,
        Area::Server,
        Area::Help,
    ];

    /// The key of its row.
    pub(super) fn key(self) -> &'static str {
        match self {
            Area::Account => "col:account",
            Area::Start => "trow:startseite",
            Area::Playback => "trow:wiedergabe",
            Area::Look => "go:tiles",
            Area::Downloads => "go:download-settings",
            Area::Server => "trow:serverUndAbgleich",
            Area::Help => "col:help",
        }
    }

    pub(super) fn title(self) -> &'static str {
        match self {
            Area::Account => swiftly_l10n::tr("Konto"),
            Area::Start => swiftly_l10n::tr("Startseite"),
            Area::Playback => swiftly_l10n::tr("Wiedergabe"),
            Area::Look => swiftly_l10n::tr("Aussehen"),
            Area::Downloads => swiftly_l10n::tr("Downloads"),
            Area::Server => swiftly_l10n::tr("Server"),
            Area::Help => swiftly_l10n::tr("Hilfe"),
        }
    }

    /// The heading of the area's page; only the server's says more than its row.
    fn heading(self) -> &'static str {
        match self {
            Area::Server => swiftly_l10n::tr("Server und Abgleich"),
            _ => self.title(),
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Area::Account => "user",
            Area::Start => "house",
            Area::Playback => "play",
            Area::Look => "squares-four",
            Area::Downloads => "arrow-circle-down",
            Area::Server => "hard-drives",
            Area::Help => "life-buoy",
        }
    }

    /// The area a page belongs to.
    pub(super) fn of(page: Page, column: Column) -> Area {
        match page {
            Page::Profile if column == Column::Help => Area::Help,
            Page::Profile | Page::Support => Area::Account,
            Page::Presentation | Page::AddRow | Page::AddGenre => Area::Start,
            Page::Playback | Page::SubtitleLook => Area::Playback,
            Page::Tiles | Page::Libraries => Area::Look,
            Page::Downloads | Page::DownloadsList => Area::Downloads,
            Page::Settings
            | Page::Advanced
            | Page::Seerr
            | Page::Headers
            | Page::ServerAdmin
            | Page::Verwaltung
            | Page::ServerLogs => Area::Server,
            Page::Report | Page::Licences | Page::Licence(_) | Page::Offering => Area::Help,
        }
    }
}

/// The page one level under `page` in the window; an area's own page has none.
pub(super) fn above(page: Page) -> Option<Page> {
    match page {
        Page::Profile
        | Page::Presentation
        | Page::Playback
        | Page::Tiles
        | Page::Downloads
        | Page::Settings => None,
        Page::DownloadsList => Some(Page::Downloads),
        Page::ServerAdmin | Page::Verwaltung => Some(Page::Settings),
        _ => Some(page.parent()),
    }
}

/// The `choice` value of the Genres menu; its entries are `genre.form.<n>`.
pub(super) const GENRE_FORM: &str = "genre.form";
/// "Bearbeiten" of the downloaded titles, in the head.
pub(super) const LIST_EDIT: &str = "list:edit";
/// The tap beside an open menu.
pub(super) const MENU_CLOSE: &str = "menu:close";
/// The row the core gives as a choice and the window shows as a slider.
pub(super) const SLIDER_ROW: &str = "naechsteMaxTage";

/// The key of the slider of row `key`.
pub(super) fn slider_key(key: &str) -> String {
    format!("slider:{key}")
}

/// The page of the window for `p`.
pub(super) fn window_view(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx, f: &Fm) -> Node {
    let side = side(p, cx, ctx);
    let mut overlay = place_question(p, env, cx, ctx)
        .or_else(|| open_menu(p, env, cx, ctx))
        .or_else(|| {
            let menu = p.page.has_text().then(|| p.text_menu.overlay(cx, env))?;
            menu.map(|m| crate::home::fill_frame(m, Alignment::TOP_LEADING))
        });
    if !matches!(p.page, Page::ServerAdmin) {
        let _beside = forms::building_beside(forms::Beside {
            side: side.clone(),
            overlay: overlay.clone(),
        });
        if let Some(n) = bare_page(p, env, cx, ctx, f) {
            return n;
        }
    }
    let area = Area::of(p.page, p.column);
    let (title, body) = match p.page {
        Page::Profile if p.column == Column::Help => (None, help(cx, f, p, ctx)),
        Page::Profile => (None, account(cx, env, f, p, ctx)),
        Page::Presentation => (
            None,
            vec![home_group(cx, f, p, ctx), genres_group(cx, f, p, ctx)],
        ),
        Page::Playback => (
            None,
            tree_sections(
                cx,
                f,
                p,
                ctx,
                PageId::Playback,
                // l10n:keep (section title_keys of the core tree, translated by the callee)
                &["Bild und Ton", "Ablauf", "Im Player"],
            ),
        ),
        Page::Tiles => (None, look(cx, f, p, ctx)),
        Page::Downloads => (None, downloads(cx, f, p, ctx)),
        Page::Libraries => (
            // l10n:keep (catalogue key, translated by the callee)
            Some(tree_title(p, PageId::HomeLibraries, "Bibliotheken")),
            libraries(cx, f, p, ctx),
        ),
        Page::ServerAdmin => {
            let (title, body, dialog) =
                crate::server_admin_pages::admin_place(cx, &ctx.icons, env, f, &ctx.hub, &p.admin);
            overlay = overlay.or(dialog);
            (Some(title), body)
        }
        // The page handed over stands under this one's head (`Embeds`).
        Page::Verwaltung => {
            let title = p.admin.entry.as_ref().map(|e| e.title.clone());
            (Some(title.unwrap_or_default()), vec![])
        }
        Page::DownloadsList => (Some(area.title().to_owned()), vec![]),
        _ => (None, server(cx, f, p, ctx)),
    };
    let edit = p.list_edit.map(|on| {
        let (icon, words) = if on {
            ("x", swiftly_l10n::tr("Fertig"))
        } else {
            ("pencil-simple.fill", swiftly_l10n::tr("Bearbeiten"))
        };
        win::button(cx, &ctx.icons, LIST_EDIT, words, Some(icon), None, true)
    });
    let back = title.is_some();
    forms::place_page(
        cx,
        &ctx.icons,
        env,
        f,
        side,
        (
            title.as_deref().unwrap_or_else(|| area.heading()),
            back,
            edit,
        ),
        body,
        overlay,
    )
}

fn side(p: &Parts, cx: &Cx, ctx: &Ctx) -> Node {
    let shown = Area::of(p.page, p.column);
    let areas = Area::ALL.map(|a| win::Area {
        key: a.key(),
        title: a.title(),
        icon: a.icon(),
        selected: a == shown,
    });
    win::sidebar(
        cx,
        &ctx.icons,
        color(crate::look_glow::accent()),
        swiftly_l10n::tr("Einstellungen"),
        &areas,
    )
}

/// The open menu of a row, at its button.
fn open_menu(p: &Parts, env: &Env, cx: &Cx, ctx: &Ctx) -> Option<Node> {
    use swiftly_vm::settings_tree::RowControl as C;
    let (key, at) = (p.choice.as_deref()?, p.menu?);
    let choice = |key: &str| {
        p.tree
            .iter()
            .flat_map(|t| &t.sections)
            .flat_map(|s| &s.rows)
            .find_map(|r| match &r.control {
                C::Choice {
                    selected, options, ..
                } if r.key == key => Some((r.title.as_str(), selected, options)),
                _ => None,
            })
    };
    let (title, entries) = match key {
        GENRE_FORM => {
            let chips = genre_chips(p);
            let entries = genre_forms()
                .into_iter()
                .enumerate()
                .map(|(i, label)| win::Entry {
                    key: format!("{GENRE_FORM}.{i}"),
                    label,
                    selected: (i == 1) == chips,
                })
                .collect();
            (swiftly_l10n::tr("Genres"), entries)
        }
        "sub.style" | "sub.file" => settings_pages::subtitle_menu(key, &p.sub),
        _ => {
            let (title, selected, options) = choice(key)?;
            let entries = options
                .iter()
                .enumerate()
                .map(|(i, o)| win::Entry {
                    key: format!("pick.c.{i}"),
                    label: &o.label,
                    selected: &o.value == selected,
                })
                .collect::<Vec<_>>();
            (title, entries)
        }
    };
    Some(win::menu(
        cx, &ctx.icons, env.size, at, title, &entries, MENU_CLOSE,
    ))
}

/// The slider of the choice row `r`: its options are the steps. While it is held it shows the step under the pointer.
pub(super) fn slider_row(cx: &Cx, p: &Parts, r: &swiftly_vm::settings_tree::Row) -> Option<Node> {
    let swiftly_vm::settings_tree::RowControl::Choice {
        selected, options, ..
    } = &r.control
    else {
        return None;
    };
    let all: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
    let stored = options.iter().position(|o| o.value == *selected)?;
    let at = match &p.slide {
        Some((key, step)) if *key == r.key => (*step).min(all.len() - 1),
        _ => stored,
    };
    let steps = win::Steps {
        at,
        count: all.len(),
        shown: all[at],
        all: &all,
        enabled: r.enabled,
    };
    let slider = win::slider(
        cx,
        color(crate::look_glow::accent()),
        &slider_key(&r.key),
        &r.title,
        &steps,
    );
    let words = win::RowWords {
        title: &r.title,
        under: r.under.as_deref(),
        locked: !r.enabled,
        ..win::RowWords::default()
    };
    Some(win::row(cx, &words, None, vec![slider]).key(format!("trow:{}.row", r.key).as_str()))
}

fn plain(cx: &Cx, f: &Fm, ctx: &Ctx, key: &str, title: &str, trail: Trail) -> Node {
    forms::row_kb(cx, &ctx.icons, f, key, "", title, None, trail, true)
}

fn group(cx: &Cx, f: &Fm, title: &str, rows: Vec<Node>) -> Node {
    forms::setting_group(cx, f, title, metric::GROUP_TOP, rows)
}

/// "Konto": the people of this device, what can be added, the way out, the look.
fn account(cx: &Cx, env: &Env, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    use swiftly_ui::a11y::{A11yNode, Role};
    let icons = &ctx.icons;
    let mut out = Vec::new();
    // `UnreadableAccountsSection` stands over everything else.
    if !p.needs_sign_in.is_empty() {
        let rows = p
            .needs_sign_in
            .iter()
            .map(|l| {
                forms::row_kb(
                    cx,
                    icons,
                    f,
                    &format!("needs:{}", l.key),
                    "",
                    &l.name,
                    Some(&l.under),
                    Trail::Chevron,
                    true,
                )
            })
            .collect();
        out.push(forms::setting_group_foot(
            cx,
            f,
            swiftly_l10n::tr("Neu anmelden"),
            metric::GROUP_TOP,
            rows,
            0.0,
            p.needs_notice.as_deref(),
        ));
    }
    let accounts: Vec<(String, String, bool)> = if p.accounts.is_empty() {
        vec![(p.user.clone(), p.server.clone(), true)]
    } else {
        p.accounts.clone()
    };
    // The second line of an account (`AccountSwitchPeople.line`): "kind · server"; the server in use by its name, whoever of
    // its accounts it is (`AppModel.serverLabel`), another one by its host.
    let host = |addr: &str| {
        let a = addr.split_once("://").map_or(addr, |x| x.1);
        a.split(['/', ':']).next().unwrap_or(a).to_owned()
    };
    let used = accounts.iter().find(|a| a.2).map(|a| host(&a.1));
    let mut people: Vec<Node> = accounts
        .iter()
        .enumerate()
        .map(|(i, (name, address, active))| {
            let name = if name.is_empty() {
                swiftly_l10n::tr("Angemeldet")
            } else {
                name
            };
            let server = host(address);
            let server = if used.as_ref() == Some(&server) && !p.server_name.is_empty() {
                p.server_name.clone()
            } else {
                server
            };
            let row = win::person_row(
                cx,
                icons,
                color(crate::look_glow::accent()),
                avatar_circle(cx, p, ctx, i, name, metric::PERSON.1, true),
                name,
                &format!("{} \u{00B7} {server}", p.kind_name),
                *active,
            );
            if *active {
                // The one in use does nothing on a click: its key is no `go:acct:`.
                return row.key(format!("acct:current:{i}").as_str());
            }
            // The shared switcher names its rows for the screen reader with what a click does.
            let said = format!("{name}, {}", swiftly_l10n::tr("Klicken zum Wechseln"));
            win::pressed_whole(
                row,
                &format!("go:acct:{i}"),
                A11yNode::new("", Role::Button, said),
            )
        })
        .collect();
    if accounts.len() > 1 {
        people.push(plain(
            cx,
            f,
            ctx,
            "feat:askstart",
            swiftly_l10n::tr("Beim Start fragen, wer schaut"),
            Trail::Switch(p.ask_at_launch),
        ));
    }
    out.push(group(cx, f, swiftly_l10n::tr("Konten"), people));

    let mut add = vec![
        ("go:account-add", swiftly_l10n::tr("Konto hinzufügen")),
        ("go:server", swiftly_l10n::tr("Server hinzufügen")),
    ];
    if p.quick_connect {
        add.push(("go:quick", "Quick Connect"));
    }
    let buttons = add
        .into_iter()
        .map(|(key, label)| {
            (
                win::button(cx, icons, key, label, Some("plus"), None, true),
                win::button_width(cx, label, 1),
            )
        })
        .collect();
    let width = win::page_rect(env.size).w - 2.0 * metric::PAGE;
    out.push(group(
        cx,
        f,
        swiftly_l10n::tr("Hinzufügen"),
        vec![win::buttons(width, buttons)],
    ));
    // Affects only the active account: with others present the app switches to the next one.
    out.push(
        win::button(
            cx,
            icons,
            "go:signout",
            swiftly_l10n::tr("Abmelden"),
            None,
            None,
            true,
        )
        .padding(ins(metric::GROUP_TOP, 0.0, 0.0, 0.0)),
    );
    #[cfg(feature = "share")]
    {
        let mut rows = vec![look_entry_row(cx, f, p, ctx)];
        // Only with a purchase of its own: a support from another device cannot be passed on.
        if p.look.current && p.support.give.gives {
            let title = swiftly_l10n::tr("Verbundene Geräte");
            rows.push(plain(cx, f, ctx, "go:devices", title, Trail::Chevron));
        }
        out.push(group(cx, f, "", rows));
    }
    out
}

/// "Dein Look" for a supporter, else the row with the fan of look icons that leads to the support page (`ProfileLookEntry`).
#[cfg(feature = "share")]
fn look_entry_row(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    use swiftly_ui::a11y::{A11yNode, Role};
    let key = "look:open";
    if p.look.current {
        let name = swiftly_l10n::tr(p.look.look.name_key).to_owned();
        // l10n:keep (translated by the callee)
        let trail = Trail::ValueVerb(name, "Ändern");
        let title = swiftly_l10n::tr("Dein Look");
        return forms::row_kb(cx, &ctx.icons, f, key, "", title, None, trail, true);
    }
    let (title, text) = (
        crate::share_fan::title(),
        swiftly_l10n::tr("Looks als Dankeschön"),
    );
    let side = swiftly_ui::support::FanPlace::Centred.icon();
    let fan = crate::share_fan::pictures(&ctx.icons, side);
    let row = swiftly_ui::support::support_row(cx, &ctx.icons, title, text, &fan);
    let said = A11yNode::new(key, Role::Button, title)
        .with_value(text)
        .merged();
    win::pressed_whole(row, key, said)
}

/// The handle's room at the end of a row that has none: its switch stands in line with the rows that have one.
fn handle_space(row: Node) -> Node {
    row.padding(ins(0.0, 0.0, 0.0, metric::HANDLE - metric::ROW_PAD.0))
}

/// A row of the Startseite's lists that is not dragged, as high as the ones that are.
fn listed(row: Node) -> Node {
    row.frame(None, Some(HOME_PITCH), Alignment::LEADING)
}

/// The group "Reihen" (`AppearanceView.rails`): every row in the stored order (a switch and the handle), then "Neuzugänge trennen",
/// "Weiterschauen und Nächste Folge in einer Reihe" and "Reihe hinzufügen". The rows stand in one reorder list
/// (`swiftly_ui::reorder`): press and drag a row, the others make room, let go to drop it.
fn home_group(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    use swiftly_vm::home_rows::HomeRowKind;
    // While a row is held or settling the rows keep the order they were picked up in; the stored order comes after.
    let mut shown = home_shown(&p.home.rows, p.live_offered && p.live_on);
    let reorder = drag_of(p, false);
    if reorder.is_active() {
        let held: Vec<_> = p
            .order_ids
            .iter()
            .filter_map(|id| shown.iter().find(|(_, r)| &r.id == id).copied())
            .collect();
        if held.len() == shown.len() {
            shown = held;
        }
    }
    let ids: Vec<&str> = shown.iter().map(|(_, r)| r.id.as_str()).collect();
    let list = drag_list("home", &ids, reorder, |pos, ghost| {
        let (i, r) = shown[pos];
        let (title, switch, remove) = match &r.kind {
            HomeRowKind::Fixed { rail, on } => {
                (swiftly_l10n::tr(rail.lists_name()), Some(*on), None)
            }
            HomeRowKind::Seerr { section, on } => {
                (swiftly_l10n::tr(section.lists_name()), Some(*on), None)
            }
            HomeRowKind::Live { on } => (swiftly_l10n::tr("Läuft gerade"), Some(*on), None),
            HomeRowKind::Library { name, .. } => (name.as_str(), None, Some(format!("home.x.{i}"))),
        };
        forms::home_row(
            cx,
            &ctx.icons,
            f,
            &forms::HomeRowSpec {
                key: &drag_key(ghost, "home", "sw", i),
                title,
                switch,
                remove,
                drag: (!ghost).then(|| Action::from(format!("home.drag.{i}").as_str())),
            },
        )
    });
    // The first row has no line over it: the card cuts what stands for it, as on the Mac.
    let mut rows = vec![list.key("home.list").padding(ins(-2.0, 0.0, 0.0, 0.0))];
    for key in ["neuGetrennt", "weiterschauenEineReihe"] {
        if let Some(r) = tree_find(p, PageId::Home, key) {
            let row = handle_space(tree_row(cx, f, p, ctx, r));
            rows.push(win::lined(listed(row)));
        }
    }
    rows.push(win::lined(forms::add_row(
        cx,
        &ctx.icons,
        "home.add",
        swiftly_l10n::tr("Reihe hinzufügen"),
    )));
    forms::setting_group_card(
        cx,
        swiftly_l10n::tr("Reihen"),
        metric::GROUP_TOP,
        win::card_plain(rows),
    )
}

/// The words of the two forms the genres can take, in the order of `genre.form.<n>`.
fn genre_forms() -> [&'static str; 2] {
    [
        swiftly_l10n::tr("Als eigene Reihen"),
        swiftly_l10n::tr("Als Chips über den Reihen"),
    ]
}

fn genre_chips(p: &Parts) -> bool {
    matches!(
        tree_find(p, PageId::Home, "genreChips").map(|r| &r.control),
        Some(swiftly_vm::settings_tree::RowControl::Choice { selected, .. }) if selected == "chips"
    )
}

/// The group "Genres" (`AppearanceView.genres`): the form as a menu, the chosen genres, "Genre hinzufügen".
fn genres_group(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Node {
    let form = genre_forms()[usize::from(genre_chips(p))];
    let mut rows = vec![
        plain(
            cx,
            f,
            ctx,
            GENRE_FORM,
            swiftly_l10n::tr("Genres"),
            Trail::ValueUpDown(form.to_owned()),
        )
        .padding(ins(-1.0, 0.0, 0.0, 0.0)),
    ];
    // The chosen genres are rows of the core's list (`genre:<name>`), each removable.
    let items: Vec<&str> = tree_find(p, PageId::Home, "reihen")
        .and_then(|r| match &r.control {
            swiftly_vm::settings_tree::RowControl::Reorder { items } => Some(items),
            _ => None,
        })
        .map(|items| {
            items
                .iter()
                .filter(|x| x.id.starts_with("genre:"))
                .map(|x| x.title.as_str())
                .collect()
        })
        .unwrap_or_default();
    // While a genre is held or settling the names keep the order they were picked up in.
    let reorder = drag_of(p, true);
    let shown: Vec<&str> = if reorder.is_active() && p.order_ids.len() == items.len() {
        p.order_ids.iter().map(String::as_str).collect()
    } else {
        items.clone()
    };
    if !items.is_empty() {
        let list = drag_list("genre", &shown, reorder, |pos, ghost| {
            let g = shown[pos];
            let i = items.iter().position(|x| *x == g).unwrap_or(pos);
            forms::home_row(
                cx,
                &ctx.icons,
                f,
                &forms::HomeRowSpec {
                    key: &drag_key(ghost, "genre", "row", i),
                    title: g,
                    switch: None,
                    remove: Some(format!("genre.x.{i}")),
                    drag: (!ghost).then(|| Action::from(format!("genre.drag.{i}").as_str())),
                },
            )
        });
        // The first row of a drag list has no line of its own.
        rows.push(win::lined(list.padding(ins(1.0, 0.0, 0.0, 0.0))));
    }
    rows.push(win::lined(forms::add_row(
        cx,
        &ctx.icons,
        "genre.add",
        swiftly_l10n::tr("Genre hinzufügen"),
    )));
    forms::setting_group_card(
        cx,
        swiftly_l10n::tr("Genres"),
        metric::GROUP_TOP,
        win::card_plain(rows),
    )
}

/// "Aussehen" (`PresentationView(.tiles)`): the library link and the switches of films and series, "Nächste Folge", the look.
fn look(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let mut rows = Vec::new();
    if let Some(r) = tree_find(p, PageId::Home, "bibliotheken") {
        rows.push(tree_row(cx, f, p, ctx, r));
    }
    for key in [
        "fortschritt",
        "merklisteAn",
        "gesehenVonAn",
        "alphabetAn",
        "titelAlsLogo",
        "leereSerienAusblenden",
        "fehlendeFolgenAn",
        "folgenbildInListen",
        "sammlungenQuer",
    ] {
        if let Some(r) = tree_find(p, PageId::Tiles, key) {
            rows.push(tree_row(cx, f, p, ctx, r));
        }
    }
    let mut out = vec![group(cx, f, swiftly_l10n::tr("Filme und Serien"), rows)];
    // l10n:keep (section title_key of the core tree, translated by the callee)
    out.extend(tree_sections(
        cx,
        f,
        p,
        ctx,
        PageId::Home,
        // l10n:keep (section title_key of the core tree, translated by the callee)
        &["Nächste Folge"],
    ));
    // The look being worn; the choice itself happens in the looks panel of the start page.
    let look = &p.look.look;
    let mut looks = vec![plain(
        cx,
        f,
        ctx,
        "look:change",
        swiftly_l10n::tr(look.name_key),
        Trail::Verb("Ändern"), // l10n:keep (translated by the callee)
    )];
    // The switch of a season look's extras, as long as its window is open, with the last day under it.
    if let Some(last_day) = &p.look.season_end {
        let t = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        looks.push(forms::row_kb(
            cx,
            &ctx.icons,
            f,
            "look:effects",
            "",
            crate::looks_panel::effects_title(look),
            Some(&crate::looks_panel::season_note(&t, last_day)),
            Trail::Switch(p.look.effects),
            true,
        ));
    }
    out.push(group(cx, f, swiftly_l10n::tr("Looks"), looks));
    out
}

/// "Downloads": the switch, and while it is on the preferences and the way to the downloaded titles.
fn downloads(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let on = feature_switch(p, "downloadsAn");
    let mut out = Vec::new();
    if let Some((on, enabled)) = on {
        out.push(group(
            cx,
            f,
            swiftly_l10n::tr("Funktionen"),
            vec![forms::row_kb(
                cx,
                &ctx.icons,
                f,
                "trow:downloadsAn",
                "",
                swiftly_l10n::tr("Downloads"),
                None,
                Trail::Switch(on),
                enabled,
            )],
        ));
    }
    if !on.is_some_and(|(on, _)| on) {
        return out;
    }
    let rows: Vec<Node> = p
        .tree
        .iter()
        .filter(|page| page.id == PageId::Downloads)
        .flat_map(|page| &page.sections)
        .flat_map(desk_rows)
        .map(|r| tree_row(cx, f, p, ctx, r))
        .collect();
    if !rows.is_empty() {
        out.push(group(cx, f, swiftly_l10n::tr("Offline"), rows));
    }
    // What the badge counts while something loads, else what is stored; no value while nothing is.
    let trail = downloads_value(p.loading, &p.stored).map_or(Trail::Chevron, Trail::ValueChevron);
    out.push(group(
        cx,
        f,
        "",
        vec![plain(
            cx,
            f,
            ctx,
            "go:downloads",
            swiftly_l10n::tr("Downloads"),
            trail,
        )],
    ));
    out
}

/// "Bibliotheken" (`LibraryTogglesView`): one group per kind, "Alle aus" / "Alle ein" at the end of its heading.
fn libraries(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    use swiftly_vm::settings_tree::RowControl as C;
    let Some(page) = p.tree.iter().find(|t| t.id == PageId::HomeLibraries) else {
        return vec![];
    };
    page.sections
        .iter()
        .map(|s| {
            let mut rows = Vec::new();
            let mut all = None;
            for r in desk_rows(s) {
                if matches!(r.control, C::Action { .. }) {
                    all = Some(win::button(
                        cx,
                        &ctx.icons,
                        &format!("trow:{}", r.key),
                        &r.title,
                        None,
                        Some(&s.title),
                        true,
                    ));
                } else {
                    rows.push(tree_row(cx, f, p, ctx, r));
                }
            }
            forms::setting_group_card_end(
                cx,
                &s.title,
                metric::GROUP_TOP,
                win::card(rows),
                0.0,
                all,
            )
        })
        .collect()
}

/// "Server": what of it the app uses, the server itself with its check, the sync, "Erweitert", the management, the pictures.
fn server(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    use swiftly_vm::settings_tree::RowControl as C;
    let icons = &ctx.icons;
    let mut out = Vec::new();
    let discord = tree_find(p, PageId::Advanced, "discordAnzeigen")
        .filter(|r| r.shows_on.includes(Platform::Desktop));

    // "Funktionen": the core's switches in the core's order, no second lines.
    let mut features = Vec::new();
    if p.live_offered
        && let Some((on, enabled)) = feature_switch(p, "liveAktiv")
    {
        features.push(forms::row_kb(
            cx,
            icons,
            f,
            "trow:liveAktiv",
            "",
            swiftly_l10n::tr("Live TV (Beta)"),
            None,
            Trail::Switch(on),
            enabled,
        ));
    }
    if let Some(r) = tree_find(p, PageId::Profile, "swiftlyConnect") {
        features.push(tree_row(cx, f, p, ctx, r));
    }
    if p.seerr_offered {
        features.push(plain(
            cx,
            f,
            ctx,
            "feat:anfragen",
            swiftly_l10n::tr("Anfragen (Bereich)"),
            Trail::Switch(p.requests_on),
        ));
    }
    features.extend(discord.map(|r| tree_row(cx, f, p, ctx, r)));
    if !features.is_empty() {
        out.push(group(cx, f, swiftly_l10n::tr("Funktionen"), features));
    }

    let check = tree_find(p, PageId::ServerSync, "verbindungPruefen");
    let checking = check.is_some_and(|r| matches!(&r.control, C::Action { value: Some(_), .. }));
    let name = if p.server_name.is_empty() {
        swiftly_l10n::tr("Server")
    } else {
        p.server_name.as_str()
    };
    let answer = if checking {
        swiftly_l10n::tr("Moment…").to_owned()
    } else {
        check
            .and_then(|r| r.under.clone())
            .unwrap_or_else(|| p.kind_line.clone())
    };
    // A sentence that is longer than a value can be stands under the name, where it wraps.
    let (under, value) = if win::fits_end(cx, &answer) {
        (None, answer)
    } else {
        (Some(answer), String::new())
    };
    let mut rows = vec![
        forms::row_kb_ex(
            cx,
            icons,
            f,
            "trow:verbindungPruefen",
            "",
            name,
            under.as_deref(),
            Trail::ValueVerb(value, "Prüfen"), // l10n:keep (translated by the callee)
            true,
            !checking,
        ),
        forms::row_kb_ex(
            cx,
            icons,
            f,
            "row:verbindung",
            "",
            swiftly_l10n::tr("Verbindung"),
            None,
            // "38 ms · Jellyfin", "…" until the round trip is measured.
            Trail::Value(p.ping_ms.map_or_else(
                || "\u{2026}".to_owned(),
                |ms| format!("{ms} ms \u{b7} {}", p.kind_name),
            )),
            true,
            false,
        ),
    ];
    if p.requests_on
        && let Some(r) = tree_find(p, PageId::ServerSync, "seerr")
            .filter(|r| r.shows_on.includes(Platform::Desktop))
    {
        rows.push(tree_row(cx, f, p, ctx, r));
    }
    out.push(group(cx, f, swiftly_l10n::tr("Server"), rows));
    out.extend(tree_sections(
        cx,
        f,
        p,
        ctx,
        PageId::ServerSync,
        // l10n:keep (section title_key of the core tree, translated by the callee)
        &["Abgleich"],
    ));

    // "Erweitert": the first row folds the rest of the card open.
    let fold = if p.advanced_open {
        "caret-up"
    } else {
        "caret-down"
    };
    let mut rows = vec![plain(
        cx,
        f,
        ctx,
        "trow:erweitert",
        swiftly_l10n::tr("Erweitert"),
        Trail::Icon(fold),
    )];
    if p.advanced_open
        && let Some(page) = p.tree.iter().find(|t| t.id == PageId::Advanced)
    {
        // The Mac's rows, then the desktop's own (the network level with a real account, the interface size).
        let all: Vec<_> = page
            .sections
            .iter()
            .flat_map(desk_rows)
            .filter(|r| r.key != "discordAnzeigen" && (r.key != "loeschenSperren" || p.requests_on))
            .collect();
        let mac = |r: &swiftly_vm::settings_tree::Row| {
            matches!(
                r.control,
                C::Link {
                    page: PageId::Headers,
                    ..
                }
            ) || r.key == "loeschenSperren"
        };
        for r in all.iter().filter(|r| mac(r)) {
            rows.push(tree_row(cx, f, p, ctx, r));
        }
        for r in all.iter().filter(|r| !mac(r)) {
            rows.push(tree_row(cx, f, p, ctx, r));
        }
    }
    // Both stand further from their neighbours than a group does (`Theme.cardGap` on the Mac).
    let apart = |n: Node| n.padding(ins(metric::CARD_TOP - metric::GROUP_TOP, 0.0, 0.0, 0.0));
    out.push(apart(group(cx, f, "", rows)));
    if let Some(entry) = &p.admin.entry {
        out.push(apart(crate::server_admin_pages::profile_group(
            cx, icons, f, entry,
        )));
    }
    // The size of the stored pictures; the button empties them.
    let separator = swiftly_vm::decimal_separator(swiftly_l10n::current_locale().language());
    let size = p.image_bytes.map_or_else(
        || "\u{2026}".to_owned(),
        |b| swiftly_downloads::DownloadRules::size(i64::try_from(b).unwrap_or(i64::MAX), separator),
    );
    out.push(group(
        cx,
        f,
        "",
        vec![plain(
            cx,
            f,
            ctx,
            "pictures:clear",
            swiftly_l10n::tr("Bilder"),
            Trail::ValueVerb(size, "Leeren"), // l10n:keep (translated by the callee)
        )],
    ));
    out
}

/// "Hilfe": what to do about a problem, what is new, the licences and, where the app looks itself, the updates. No "Swiftly
/// bewerten": that opens the App Store, which Windows and Linux do not have.
fn help(cx: &Cx, f: &Fm, p: &Parts, ctx: &Ctx) -> Vec<Node> {
    let row = |key: &str, title: &str, trail: Trail| plain(cx, f, ctx, key, title, trail);
    let mut about = vec![
        row(
            "go:whats-new",
            swiftly_l10n::tr("Was ist neu"),
            // l10n:keep (translated by the callee)
            Trail::ValueVerb(crate::build_info::VERSION.to_owned(), "Anzeigen"),
        ),
        row(
            "go:licenses",
            swiftly_l10n::tr("Open-Source-Lizenzen"),
            Trail::Chevron,
        ),
    ];
    if p.updates_here {
        about.push(update_row(cx, f, p, ctx));
    }
    vec![
        group(
            cx,
            f,
            swiftly_l10n::tr("Problem"),
            vec![
                row(
                    "go:report",
                    swiftly_l10n::tr("Fehler melden"),
                    Trail::Chevron,
                ),
                row(
                    "link:discord",
                    swiftly_l10n::tr("Discord beitreten"),
                    Trail::Verb("Beitreten"), // l10n:keep (translated by the callee)
                ),
            ],
        ),
        group(cx, f, swiftly_l10n::tr("Swiftly"), about),
        version_line(cx, &crate::build_info::version_row(), forms::mac::GROUP_TOP).padding(ins(
            0.0,
            metric::GROUP_TITLE_AT.0,
            0.0,
            0.0,
        )),
    ]
}
