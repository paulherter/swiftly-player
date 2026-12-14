//! The settings tree for the shells (CORE-PLAN section 9): pages, sections, rows and controls as records. A shell
//! draws a row by its `control` and sends [`crate::settings::SettingsIntent`] back; it never knows a key. The
//! tree is built by `swiftly_vm::settings_tree`; this file only mirrors it.
#![allow(clippy::module_name_repetitions)]

use crate::core::Core;
use swiftly_jellyfin::ServerKind;
use swiftly_vm::SeerrSetupInfo;
use swiftly_vm::settings_tree as tree;
use swiftly_vm::settings_tree::{ConfirmKind, LookCardPart, PageId, StatusDot};

use crate::settings::{SettingsOption, SettingsVm};

#[uniffi::remote(Enum)]
pub enum PageId {
    Profile,
    Home,
    HomeAddRow,
    HomeLibraries,
    Playback,
    SubtitleLook,
    Tiles,
    Downloads,
    DownloadsList,
    ServerSync,
    Advanced,
    Headers,
    Seerr,
    Looks,
    Management,
}

#[uniffi::remote(Enum)]
pub enum ConfirmKind {
    DisableDownloads,
    ResetHome,
    ResetSubtitleLook,
    ResetAll,
    DisconnectSeerr,
    SignOut,
    RemoveAccount,
}

#[uniffi::remote(Enum)]
pub enum StatusDot {
    Good,
    Busy,
    Bad,
    Quiet,
}

#[uniffi::remote(Enum)]
pub enum LookCardPart {
    NoLook,
    Look { name: String },
    Supporter,
}

/// What a page shows while its server lists come in.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsPageLoad {
    Ready,
    Loading,
    Offline,
    Empty { text: String },
}

/// The device families a row exists on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct SettingsShowsOn {
    pub phone: bool,
    pub tablet: bool,
    pub desktop: bool,
    pub tv: bool,
}

/// One entry of the Home row list.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsReorderItem {
    pub id: String,
    pub title: String,
    pub on: bool,
    pub removable: bool,
}

/// The account card of the profile page.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsAccountCard {
    pub name: String,
    pub server: String,
    pub kind: ServerKind,
}

/// What a row does.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SettingsRowControl {
    Switch {
        on: bool,
    },
    Choice {
        selected: String,
        shown: String,
        options: Vec<SettingsOption>,
    },
    Info {
        value: String,
    },
    Link {
        page: PageId,
        value: Option<String>,
        badge: Option<i64>,
    },
    Action {
        confirm: Option<ConfirmKind>,
        value: Option<String>,
    },
    Meter {
        used_bytes: i64,
        total_bytes: i64,
        text: String,
    },
    Status {
        state: StatusDot,
        text: String,
    },
    Reorder {
        items: Vec<SettingsReorderItem>,
    },
    AccountCard {
        card: SettingsAccountCard,
    },
    LookCard {
        card: LookCardPart,
    },
    Version {
        text: String,
        supporter: bool,
    },
}

/// One row.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsTreeRow {
    pub key: String,
    pub title_key: String,
    pub title: String,
    pub under: Option<String>,
    /// Symbolic icon name; the shell maps it to its icon set.
    pub icon: Option<String>,
    pub control: SettingsRowControl,
    pub enabled: bool,
    pub shows_on: SettingsShowsOn,
    pub destructive: bool,
}

/// A group of rows.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsTreeSection {
    pub title_key: String,
    pub title: String,
    pub rows: Vec<SettingsTreeRow>,
    pub footer: Option<String>,
    pub badge: Option<i64>,
}

/// One page.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsPage {
    pub id: PageId,
    pub title_key: String,
    pub title: String,
    /// The active server's name when two or more servers are signed in.
    pub subtitle: Option<String>,
    pub sections: Vec<SettingsTreeSection>,
    pub load: SettingsPageLoad,
}

/// How the sync line reads.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SettingsSyncLine {
    Off,
    Running,
    /// Idle; the age text ("vor 2 Min.").
    Idle {
        age: Option<String>,
    },
    Failed,
    NoServerSupport,
    ReadOnly,
    CloudOff,
}

/// An id and a name.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsIdName {
    pub id: String,
    pub name: String,
}

/// Rows that can be added to Home.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsAddable {
    pub loaded: bool,
    pub offline: bool,
    pub libraries: Vec<SettingsIdName>,
    pub genres: Vec<String>,
    pub collections: Vec<SettingsIdName>,
}

/// What the tree needs besides the stored values and the host facts (`SettingsFacts`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsTreeInput {
    pub kind: ServerKind,
    pub live_tv: bool,
    pub look: LookCardPart,
    pub account_name: String,
    pub show_admin: bool,
    pub admin_badge: Option<i64>,
    /// The entry is "Meine Anfragen" (no administration rights), not "Verwaltung".
    pub management_mine: bool,
    pub downloads_running: Option<i64>,
    pub version: String,
    pub supporter: bool,
    pub cloud_available: bool,
    pub sync: SettingsSyncLine,
    pub addable: SettingsAddable,
    pub seerr: Option<SeerrSetupInfo>,
    pub disk_total_bytes: i64,
    #[uniffi(default = false)]
    pub new_layout: bool,
    pub several_servers: bool,
}

fn pairs(v: Vec<SettingsIdName>) -> Vec<(String, String)> {
    v.into_iter().map(|p| (p.id, p.name)).collect()
}

impl From<SettingsTreeInput> for tree::TreeInput {
    fn from(i: SettingsTreeInput) -> Self {
        Self {
            kind: i.kind,
            live_tv: i.live_tv,
            look: i.look,
            account_name: i.account_name,
            show_admin: i.show_admin,
            admin_badge: i.admin_badge,
            management_mine: i.management_mine,
            downloads_running: i.downloads_running,
            version: i.version,
            supporter: i.supporter,
            cloud_available: i.cloud_available,
            sync: match i.sync {
                SettingsSyncLine::Off => tree::SyncFooter::Off,
                SettingsSyncLine::Running => tree::SyncFooter::Running,
                SettingsSyncLine::Idle { age } => tree::SyncFooter::Idle(age),
                SettingsSyncLine::Failed => tree::SyncFooter::Failed,
                SettingsSyncLine::NoServerSupport => tree::SyncFooter::NoServerSupport,
                SettingsSyncLine::ReadOnly => tree::SyncFooter::ReadOnly,
                SettingsSyncLine::CloudOff => tree::SyncFooter::CloudOff,
            },
            addable: tree::AddableRows {
                loaded: i.addable.loaded,
                offline: i.addable.offline,
                libraries: pairs(i.addable.libraries),
                genres: i.addable.genres,
                collections: pairs(i.addable.collections),
            },
            seerr: i.seerr,
            disk_total_bytes: i.disk_total_bytes,
            several_servers: i.several_servers,
            layout: if i.new_layout {
                tree::ProfileLayout::New
            } else {
                tree::ProfileLayout::Old
            },
            ..Self::default()
        }
    }
}

fn control(c: tree::RowControl) -> SettingsRowControl {
    use tree::RowControl as C;
    match c {
        C::Switch { on } => SettingsRowControl::Switch { on },
        C::Choice {
            selected,
            shown,
            options,
        } => SettingsRowControl::Choice {
            selected,
            shown,
            options: options
                .into_iter()
                .map(|o| SettingsOption {
                    value: o.value,
                    label: o.label,
                })
                .collect(),
        },
        C::Info { value } => SettingsRowControl::Info { value },
        C::Link { page, value, badge } => SettingsRowControl::Link { page, value, badge },
        C::Action { confirm, value } => SettingsRowControl::Action { confirm, value },
        C::Meter {
            used_bytes,
            total_bytes,
            text,
        } => SettingsRowControl::Meter {
            used_bytes,
            total_bytes,
            text,
        },
        C::Status { state, text } => SettingsRowControl::Status { state, text },
        C::Reorder { items } => SettingsRowControl::Reorder {
            items: items
                .into_iter()
                .map(|i| SettingsReorderItem {
                    id: i.id,
                    title: i.title,
                    on: i.on,
                    removable: i.removable,
                })
                .collect(),
        },
        C::AccountCard(p) => SettingsRowControl::AccountCard {
            card: SettingsAccountCard {
                name: p.name,
                server: p.server,
                kind: p.kind,
            },
        },
        C::LookCard(card) => SettingsRowControl::LookCard { card },
        C::Version { text, supporter } => SettingsRowControl::Version { text, supporter },
    }
}

impl From<tree::Page> for SettingsPage {
    fn from(p: tree::Page) -> Self {
        Self {
            id: p.id,
            title_key: p.title_key.to_owned(),
            title: p.title,
            subtitle: p.subtitle,
            sections: p
                .sections
                .into_iter()
                .map(|s| SettingsTreeSection {
                    title_key: s.title_key.to_owned(),
                    title: s.title,
                    rows: s
                        .rows
                        .into_iter()
                        .map(|r| SettingsTreeRow {
                            key: r.key,
                            title_key: r.title_key.to_owned(),
                            title: r.title,
                            under: r.under,
                            icon: r.icon.map(str::to_owned),
                            control: control(r.control),
                            enabled: r.enabled,
                            shows_on: SettingsShowsOn {
                                phone: r.shows_on.phone,
                                tablet: r.shows_on.tablet,
                                desktop: r.shows_on.desktop,
                                tv: r.shows_on.tv,
                            },
                            destructive: r.destructive,
                        })
                        .collect(),
                    footer: s.footer,
                    badge: s.badge,
                })
                .collect(),
            load: match p.load {
                tree::PageLoad::Ready => SettingsPageLoad::Ready,
                tree::PageLoad::Loading => SettingsPageLoad::Loading,
                tree::PageLoad::Offline => SettingsPageLoad::Offline,
                tree::PageLoad::Empty { text } => SettingsPageLoad::Empty { text },
            },
        }
    }
}

#[uniffi::export]
impl SettingsVm {
    /// One page of the tree, or `None` where it does not exist for this input or the shell draws it itself
    /// (`Headers`, `DownloadsList`, `Looks`, `Management`). Call again after `changed` moved.
    pub fn page(&self, id: PageId, input: SettingsTreeInput) -> Option<SettingsPage> {
        self.vm.tree_page(id, input.into()).map(Into::into)
    }
}

/// What the app knows; the core turns it into a [`SettingsTreeInput`] (`settings_tree_input`), so no shell decides
/// whether the administration entry exists, what its number is, or how the sync line reads.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsAppFacts {
    pub kind: ServerKind,
    pub live_tv: bool,
    pub look: LookCardPart,
    pub account_name: String,
    /// `Policy.IsAdministrator` of the signed-in Jellyfin account.
    pub is_administrator: bool,
    /// The Seerr hub's info (`SeerrHub::info`); `None` without a Seerr connection.
    pub hub: Option<swiftly_vm::SeerrHubInfo>,
    /// Downloads running now (0 shows no number).
    pub downloads_running: u32,
    pub version: String,
    pub supporter: bool,
    pub cloud_available: bool,
    /// The sync state of the active account (`SettingsSyncModel`).
    pub sync: crate::settings_sync::SyncStateInfo,
    /// Now, seconds since 1970.
    pub now: f64,
    pub addable: SettingsAddable,
    /// The Seerr setup screen's info, when known.
    pub seerr: Option<SeerrSetupInfo>,
    pub disk_total_bytes: i64,
    #[uniffi(default = false)]
    pub new_layout: bool,
    pub several_servers: bool,
}

fn footer_line(f: tree::SyncFooter) -> SettingsSyncLine {
    match f {
        tree::SyncFooter::Off => SettingsSyncLine::Off,
        tree::SyncFooter::Running => SettingsSyncLine::Running,
        tree::SyncFooter::Idle(age) => SettingsSyncLine::Idle { age },
        tree::SyncFooter::Failed => SettingsSyncLine::Failed,
        tree::SyncFooter::NoServerSupport => SettingsSyncLine::NoServerSupport,
        tree::SyncFooter::ReadOnly => SettingsSyncLine::ReadOnly,
        tree::SyncFooter::CloudOff => SettingsSyncLine::CloudOff,
    }
}

fn id_names(v: Vec<(String, String)>) -> Vec<SettingsIdName> {
    v.into_iter()
        .map(|(id, name)| SettingsIdName { id, name })
        .collect()
}

impl From<tree::TreeInput> for SettingsTreeInput {
    fn from(i: tree::TreeInput) -> Self {
        Self {
            kind: i.kind,
            live_tv: i.live_tv,
            look: i.look,
            account_name: i.account_name,
            show_admin: i.show_admin,
            admin_badge: i.admin_badge,
            management_mine: i.management_mine,
            downloads_running: i.downloads_running,
            version: i.version,
            supporter: i.supporter,
            cloud_available: i.cloud_available,
            sync: footer_line(i.sync),
            addable: SettingsAddable {
                loaded: i.addable.loaded,
                offline: i.addable.offline,
                libraries: id_names(i.addable.libraries),
                genres: i.addable.genres,
                collections: id_names(i.addable.collections),
            },
            seerr: i.seerr,
            disk_total_bytes: i.disk_total_bytes,
            several_servers: i.several_servers,
            new_layout: i.layout == tree::ProfileLayout::New,
        }
    }
}

/// The facts the core cannot know, for [`Core::settings_tree_input_now`]: the sync state and the time come from the
/// core itself.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SettingsAppFactsNow {
    pub kind: ServerKind,
    pub live_tv: bool,
    pub look: LookCardPart,
    pub account_name: String,
    pub is_administrator: bool,
    pub hub: Option<swiftly_vm::SeerrHubInfo>,
    pub downloads_running: u32,
    pub version: String,
    pub supporter: bool,
    pub cloud_available: bool,
    /// The lists of the "Reihe hinzufügen" page (`settings_addable`); empty while it is not open.
    pub addable: SettingsAddable,
    pub seerr: Option<SeerrSetupInfo>,
    pub disk_total_bytes: i64,
    #[uniffi(default = false)]
    pub new_layout: bool,
    pub several_servers: bool,
}

#[uniffi::export]
impl Core {
    /// The tree input with the core's own sync state (`sync_state`, moved by `sync_event`) and the current time:
    /// a shell passes only what it knows and never builds a sync state.
    pub fn settings_tree_input_now(
        &self,
        facts: SettingsAppFactsNow,
        locale: String,
    ) -> SettingsTreeInput {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        settings_tree_input(
            SettingsAppFacts {
                kind: facts.kind,
                live_tv: facts.live_tv,
                look: facts.look,
                account_name: facts.account_name,
                is_administrator: facts.is_administrator,
                hub: facts.hub,
                downloads_running: facts.downloads_running,
                version: facts.version,
                supporter: facts.supporter,
                cloud_available: facts.cloud_available,
                sync: self.sync_state(),
                now,
                addable: facts.addable,
                seerr: facts.seerr,
                disk_total_bytes: facts.disk_total_bytes,
                several_servers: facts.several_servers,
                new_layout: facts.new_layout,
            },
            locale,
        )
    }

    /// Where the settings sync of the active account is.
    pub fn sync_state(&self) -> crate::settings_sync::SyncStateInfo {
        *self
            .sync
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// The one place the held sync state changes (same reducer as `settings_sync_event`); returns the new state
    /// and whether to show the "from your server" toast.
    pub fn sync_event(
        &self,
        event: crate::settings_sync::SyncEventInfo,
    ) -> crate::settings_sync::SyncReduced {
        let mut held = self
            .sync
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let reduced = crate::settings_sync::settings_sync_event(*held, event);
        *held = reduced.state;
        reduced
    }
}

/// The lists of the "Reihe hinzufügen" page from what the server and Home hold: `chosen` are the selectable
/// libraries and collections (id + name), `library_ids` the ids of the real libraries among them (the rest are
/// collections), `genres` the server's genres (`None` offline), `home_genres` the genres Home already shows.
/// Shells pass the raw lists and draw the result.
#[uniffi::export]
pub fn settings_addable(
    chosen: Vec<SettingsIdName>,
    library_ids: Vec<String>,
    genres: Option<Vec<String>>,
    home_genres: Vec<String>,
) -> SettingsAddable {
    let (libraries, collections) = chosen
        .into_iter()
        .partition(|c| library_ids.contains(&c.id));
    SettingsAddable {
        loaded: true,
        offline: genres.is_none(),
        libraries,
        genres: genres
            .unwrap_or_default()
            .into_iter()
            .filter(|g| !home_genres.contains(g))
            .collect(),
        collections,
    }
}

/// The tree input for the app's facts: the administration entry and its number, the downloads number and the sync
/// line come from the core. Pass the result to `SettingsVm::page`.
#[uniffi::export]
pub fn settings_tree_input(facts: SettingsAppFacts, locale: String) -> SettingsTreeInput {
    let addable = tree::AddableRows {
        loaded: facts.addable.loaded,
        offline: facts.addable.offline,
        libraries: pairs(facts.addable.libraries),
        genres: facts.addable.genres,
        collections: pairs(facts.addable.collections),
    };
    let mut input = swiftly_vm::settings_tree_facts::tree_input(
        &swiftly_l10n::Locale::parse(&locale),
        swiftly_vm::settings_tree_facts::TreeFacts {
            kind: facts.kind,
            live_tv: facts.live_tv,
            look: facts.look,
            account_name: facts.account_name,
            is_administrator: facts.is_administrator,
            hub: facts.hub,
            downloads_running: facts.downloads_running as usize,
            version: facts.version,
            supporter: facts.supporter,
            cloud_available: facts.cloud_available,
            sync: facts.sync.into(),
            now: facts.now,
            addable,
            seerr: facts.seerr,
            disk_total_bytes: facts.disk_total_bytes,
            several_servers: facts.several_servers,
        },
    );
    if facts.new_layout {
        input.layout = tree::ProfileLayout::New;
    }
    input.into()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use std::collections::HashMap;

    fn idn(id: &str) -> SettingsIdName {
        SettingsIdName {
            id: id.into(),
            name: id.to_uppercase(),
        }
    }

    #[test]
    fn addable_lists_split_libraries_from_collections_and_drop_genres_on_home() {
        let a = settings_addable(
            vec![idn("l1"), idn("c1"), idn("l2")],
            vec!["l1".into(), "l2".into()],
            Some(vec!["Drama".into(), "Komödie".into(), "Krimi".into()]),
            vec!["Komödie".into()],
        );
        assert!(a.loaded && !a.offline);
        assert_eq!(a.libraries, vec![idn("l1"), idn("l2")]);
        assert_eq!(a.collections, vec![idn("c1")]);
        assert_eq!(a.genres, vec!["Drama".to_owned(), "Krimi".to_owned()]);
        let off = settings_addable(vec![], vec![], None, vec![]);
        assert!(off.loaded && off.offline && off.genres.is_empty());
    }
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::settings::{
        SettingsEffectOut, SettingsFacts, SettingsHomeEdit, SettingsIntent, SettingsPlatform,
    };
    use crate::settings_sync::SyncStateInfo;
    use crate::stores::KeyValueStore;

    #[derive(Default)]
    struct Mem(Mutex<HashMap<String, Vec<u8>>>);

    impl KeyValueStore for Mem {
        fn get(&self, key: String) -> Option<Vec<u8>> {
            self.0.lock().unwrap().get(&key).cloned()
        }
        fn set(&self, key: String, value: Vec<u8>) {
            self.0.lock().unwrap().insert(key, value);
        }
        fn remove(&self, key: String) {
            self.0.lock().unwrap().remove(&key);
        }
    }

    fn vm() -> Arc<SettingsVm> {
        SettingsVm::new(
            Arc::new(Mem::default()),
            "en",
            SettingsFacts {
                platform: SettingsPlatform::Phone,
                seerr: true,
                settings_sync: true,
                downloads: true,
                server: "https://jf.test".into(),
                server_name: None,
                server_version: None,
                can_convert: true,
                watchers_plugin: false,
                landscape_lock_possible: true,
                seerr_connected: false,
                own_headers: 0,
                subtitle_look_summary: String::new(),
                stored_downloads: 0,
                stored_bytes: 0,
                account_next_auto: None,
                libraries: Vec::new(),
            },
        )
    }

    fn facts() -> SettingsAppFacts {
        SettingsAppFacts {
            kind: ServerKind::Jellyfin,
            live_tv: false,
            look: LookCardPart::NoLook,
            account_name: "Anna".into(),
            is_administrator: false,
            hub: None,
            downloads_running: 0,
            version: "Swiftly Player 1.1.2".into(),
            supporter: false,
            cloud_available: true,
            sync: SyncStateInfo::Idle { last: Some(100.0) },
            now: 280.0,
            addable: SettingsAddable {
                loaded: true,
                offline: false,
                libraries: Vec::new(),
                genres: Vec::new(),
                collections: Vec::new(),
            },
            seerr: None,
            disk_total_bytes: 0,
            several_servers: false,
            new_layout: false,
        }
    }

    fn home_ids(vm: &SettingsVm) -> Vec<String> {
        let input = settings_tree_input(facts(), "en".into());
        let page = vm.page(PageId::Home, input).unwrap();
        page.sections
            .into_iter()
            .flat_map(|s| s.rows)
            .find_map(|r| match r.control {
                SettingsRowControl::Reorder { items } => {
                    Some(items.into_iter().map(|i| i.id).collect())
                }
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn the_home_edit_intents_reach_the_core() {
        let vm = vm();
        let ids = home_ids(&vm);
        assert!(ids.len() >= 2, "{ids:?}");
        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::Shift {
                id: ids[0].clone(),
                delta: 1,
            },
        })
        .unwrap();
        let moved = home_ids(&vm);
        assert_eq!(moved[1], ids[0]);

        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::Drop {
                source: ids[0].clone(),
                onto: ids[1].clone(),
            },
        })
        .unwrap();
        assert_eq!(home_ids(&vm), ids);

        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::AddLibrary {
                id: "lib1".into(),
                name: "Filme".into(),
                collection: false,
            },
        })
        .unwrap();
        assert!(home_ids(&vm).contains(&"library:lib1".to_owned()));
        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::RemoveLibrary { id: "lib1".into() },
        })
        .unwrap();
        assert!(!home_ids(&vm).contains(&"library:lib1".to_owned()));

        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::AddGenre {
                name: "Drama".into(),
            },
        })
        .unwrap();
        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::RemoveGenre {
                name: "Drama".into(),
            },
        })
        .unwrap();
    }

    #[test]
    fn the_confirms_arrive_as_effects_and_the_home_reset_restores_the_order() {
        let vm = vm();
        let ids = home_ids(&vm);
        vm.send(SettingsIntent::Home {
            edit: SettingsHomeEdit::Shift {
                id: ids[0].clone(),
                delta: 1,
            },
        })
        .unwrap();
        vm.take_effects();
        for kind in [ConfirmKind::SignOut, ConfirmKind::DisconnectSeerr] {
            vm.send(SettingsIntent::Confirm { kind, yes: true })
                .unwrap();
        }
        assert_eq!(
            vm.take_effects(),
            vec![
                SettingsEffectOut::SignOut,
                SettingsEffectOut::DisconnectSeerr
            ]
        );
        vm.send(SettingsIntent::Confirm {
            kind: ConfirmKind::ResetHome,
            yes: true,
        })
        .unwrap();
        assert_eq!(home_ids(&vm), ids);
    }

    #[test]
    fn the_builder_decides_the_entry_the_number_and_the_sync_line() {
        let i = settings_tree_input(facts(), "en".into());
        assert!(!i.show_admin);
        assert_eq!(i.admin_badge, None);
        assert_eq!(i.downloads_running, None);
        assert_eq!(
            i.sync,
            SettingsSyncLine::Idle {
                age: Some("3 min ago".into())
            }
        );

        let mut f = facts();
        f.is_administrator = true;
        f.downloads_running = 2;
        f.sync = SyncStateInfo::Off;
        let i = settings_tree_input(f, "en".into());
        assert!(i.show_admin && !i.management_mine);
        assert_eq!(i.downloads_running, Some(2));
        assert_eq!(i.sync, SettingsSyncLine::Off);
    }
}
