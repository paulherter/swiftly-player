//! The core builds [`TreeInput`] from what the app knows (CORE-PLAN section 9): who is signed in, the Seerr hub, the
//! downloads, the sync state. A shell passes those raw facts and draws the page; it never decides whether the
//! administration entry exists, what its number is or how the sync line reads.

use swiftly_jellyfin::ServerKind;
use swiftly_l10n::{Arg, Locale, Translator};
use swiftly_settings::sync_state::{Seconds, SyncState, Why};

use crate::profile_entry::{ProfileEntryKind, profile_entry};
use crate::seerr_lists::SeerrHubInfo;
use crate::seerr_setup::SeerrSetupInfo;
use crate::settings_tree::{AddableRows, LookCardPart, SyncFooter, TreeInput};

/// What the app knows besides the stored values and the host facts of the settings view model.
#[derive(Debug, Clone)]
pub struct TreeFacts {
    /// Kind of the active server.
    pub kind: ServerKind,
    /// Live TV is on.
    pub live_tv: bool,
    /// The look card.
    pub look: LookCardPart,
    /// The profile's name.
    pub account_name: String,
    /// `Policy.IsAdministrator` of the signed-in Jellyfin account.
    pub is_administrator: bool,
    /// The Seerr hub's answer; `None` without a connection.
    pub hub: Option<SeerrHubInfo>,
    /// Downloads running now (0 shows no number).
    pub downloads_running: usize,
    /// "Swiftly Player 1.1.2".
    pub version: String,
    /// The supporter heart on the version line.
    pub supporter: bool,
    /// A cloud for Plex settings exists on this device.
    pub cloud_available: bool,
    /// The sync state of the active account.
    pub sync: SyncState,
    /// Now, seconds since 1970 (for the age of the last sync).
    pub now: Seconds,
    /// Rows that can be added to Home.
    pub addable: AddableRows,
    /// Seerr's sign-in state, when known.
    pub seerr: Option<SeerrSetupInfo>,
    /// Bytes of the volume the downloads live on; 0 = unknown.
    pub disk_total_bytes: i64,
    /// Two or more servers are signed in.
    pub several_servers: bool,
}

/// The tree input for these facts. `ctx` stays at its default: the view model replaces it with its own host facts.
pub fn tree_input(locale: &Locale, f: TreeFacts) -> TreeInput {
    let entry = profile_entry(locale, f.kind, f.is_administrator, f.hub.as_ref());
    TreeInput {
        kind: f.kind,
        live_tv: f.live_tv,
        look: f.look,
        account_name: f.account_name,
        show_admin: entry.is_some(),
        admin_badge: entry.as_ref().map(|e| e.count).filter(|c| *c > 0),
        management_mine: entry
            .as_ref()
            .is_some_and(|e| e.kind == ProfileEntryKind::Mine),
        downloads_running: i64::try_from(f.downloads_running).ok().filter(|n| *n > 0),
        version: f.version,
        supporter: f.supporter,
        cloud_available: f.cloud_available,
        sync: sync_footer(&Translator::new(locale.clone()), &f.sync, f.now),
        addable: f.addable,
        seerr: f.seerr,
        disk_total_bytes: f.disk_total_bytes,
        several_servers: f.several_servers,
        ..TreeInput::default()
    }
}

/// The sync line from what the device stored: the switch and the time of the last run that ended well.
pub fn stored_sync_footer(
    t: &Translator,
    store: &dyn swiftly_settings::KeyValueStore,
    now: Seconds,
) -> SyncFooter {
    sync_footer(t, &crate::settings_sync_run::stored_sync_state(store), now)
}

/// How the sync line reads for a sync state.
pub fn sync_footer(t: &Translator, state: &SyncState, now: Seconds) -> SyncFooter {
    match state {
        SyncState::Off => SyncFooter::Off,
        SyncState::Running { .. } => SyncFooter::Running,
        SyncState::Idle { last } => SyncFooter::Idle(last.map(|at| age_text(t, now, at))),
        SyncState::Failed { .. } => SyncFooter::Failed,
        SyncState::Unavailable { why } => match why {
            Why::ReadOnlyUser => SyncFooter::ReadOnly,
            Why::NoCapability => SyncFooter::NoServerSupport,
            Why::CloudOff => SyncFooter::CloudOff,
            // The Plex sync row is hidden without a cloud; the footer is never drawn.
            Why::NoCloud => SyncFooter::Off,
        },
    }
}

/// "gerade eben", "vor 2 Min.", "vor 3 Std.", "vor 2 Tagen".
fn age_text(t: &Translator, now: Seconds, at: Seconds) -> String {
    let secs = (now - at).max(0.0);
    #[allow(clippy::cast_possible_truncation)]
    let (minutes, hours, days) = (
        (secs / 60.0) as i64,
        (secs / 3600.0) as i64,
        (secs / 86400.0) as i64,
    );
    if minutes < 1 {
        t.t("gerade eben")
    } else if hours < 1 {
        t.t_args("vor %lld Min.", &[Arg::Int(minutes)])
    } else if days < 1 {
        t.t_args("vor %lld Std.", &[Arg::Int(hours)])
    } else {
        t.t_args("vor %lld Tagen", &[Arg::Int(days)])
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::seerr_lists::{HubCounts, HubState};

    fn facts() -> TreeFacts {
        TreeFacts {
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
            sync: SyncState::Off,
            now: 10_000.0,
            addable: AddableRows::default(),
            seerr: None,
            disk_total_bytes: 0,
            several_servers: false,
        }
    }

    fn hub(manage: bool, pending: i64, mine: i64) -> SeerrHubInfo {
        SeerrHubInfo {
            version: 1,
            state: HubState::Ready,
            user_id: 1,
            user_name: "Anna".into(),
            is_admin: manage,
            can_request_movie: true,
            can_request_tv: true,
            can_view_all_requests: manage,
            can_manage_requests: manage,
            can_create_issues: false,
            can_view_issues: false,
            can_manage_issues: false,
            four_k_movie: false,
            four_k_tv: false,
            partial_requests: true,
            quota_summary: None,
            counts: HubCounts {
                pending,
                my_running: mine,
                ..HubCounts::default()
            },
            profile_rows: Vec::new(),
            admin_line: None,
        }
    }

    fn en() -> Locale {
        Locale::parse("en")
    }

    #[test]
    fn no_rights_and_no_seerr_show_no_entry() {
        let i = tree_input(&en(), facts());
        assert!(!i.show_admin);
        assert_eq!(i.admin_badge, None);
    }

    #[test]
    fn an_administrator_gets_the_entry_with_the_queue_as_badge() {
        let mut f = facts();
        f.is_administrator = true;
        f.hub = Some(hub(true, 3, 0));
        let i = tree_input(&en(), f);
        assert!(i.show_admin && !i.management_mine);
        assert_eq!(i.admin_badge, Some(3));
    }

    #[test]
    fn a_requester_gets_meine_anfragen_and_emby_never_gets_the_server_part() {
        let mut f = facts();
        f.hub = Some(hub(false, 0, 2));
        let i = tree_input(&en(), f);
        assert!(i.show_admin && i.management_mine);

        let mut f = facts();
        f.kind = ServerKind::Emby;
        f.is_administrator = true;
        assert!(!tree_input(&en(), f).show_admin);
    }

    #[test]
    fn downloads_zero_shows_no_number() {
        let mut f = facts();
        assert_eq!(tree_input(&en(), f.clone()).downloads_running, None);
        f.downloads_running = 2;
        assert_eq!(tree_input(&en(), f).downloads_running, Some(2));
    }

    #[test]
    fn every_sync_state_has_a_footer_and_the_age_reads_in_steps() {
        let t = Translator::new(Locale::parse("de"));
        let at = |last: Seconds| sync_footer(&t, &SyncState::Idle { last: Some(last) }, 100_000.0);
        assert_eq!(at(99_990.0), SyncFooter::Idle(Some("gerade eben".into())));
        assert_eq!(at(99_880.0), SyncFooter::Idle(Some("vor 2 Min.".into())));
        assert_eq!(at(92_000.0), SyncFooter::Idle(Some("vor 2 Std.".into())));
        assert_eq!(
            at(100_000.0 - 3.0 * 86_400.0),
            SyncFooter::Idle(Some("vor 3 Tagen".into()))
        );
        let plain = |s: SyncState| sync_footer(&t, &s, 0.0);
        assert_eq!(plain(SyncState::Off), SyncFooter::Off);
        assert_eq!(
            plain(SyncState::Running {
                since: 0.0,
                failures: 0
            }),
            SyncFooter::Running
        );
        assert_eq!(
            plain(SyncState::Failed {
                failures: 1,
                retry_at: 5.0
            }),
            SyncFooter::Failed
        );
        assert_eq!(
            plain(SyncState::Unavailable {
                why: Why::ReadOnlyUser
            }),
            SyncFooter::ReadOnly
        );
        assert_eq!(
            plain(SyncState::Unavailable {
                why: Why::NoCapability
            }),
            SyncFooter::NoServerSupport
        );
        assert_eq!(
            plain(SyncState::Unavailable { why: Why::CloudOff }),
            SyncFooter::CloudOff
        );
    }
}
