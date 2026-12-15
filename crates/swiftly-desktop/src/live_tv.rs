//! Live TV on the desktop: the device's time zone for the core, and the one object that joins the channel list, the
//! guide, the live session and the player (the way `swiftly-uniffi`'s `LiveTvVm` does for the Apple and Android shells),
//! here over the desktop's own libmpv engine.
//!
//! The engine's events reach the player model through the player screen's feed; the first picture and a lost stream
//! are forwarded to the session by [`LiveTv::feed_session`], called once per frame tick of the screen.
#![allow(unsafe_code)]

use crate::live::Core;
use crate::live_server::Server;
use crate::net::AppTransport;
use crate::player_screen::{DynEngine, DynReporter};
use std::collections::BTreeSet;
use std::sync::Arc;
use swiftly_cache::{CacheConfig, EntityCache, EpgCache, Scope};
use swiftly_livetv::LiveTvProvider as _;
use swiftly_livetv::favourites::LocalFavourites;
use swiftly_livetv::time::ZoneOffset;
use swiftly_livetv::{self as lt, UtcMs};
use swiftly_playback::engine::PlaybackEngine;
use swiftly_vm::app_tabs::TabInputs;
use swiftly_vm::channels_vm::{ChannelsIntent, ChannelsVm, FavouriteMode};
use swiftly_vm::guide_vm::GuideVm;
use swiftly_vm::live_session_vm::{
    LiveIntent, LiveSessionVm, SessionStore, SettingsSessionStore, SpecFor, TuneFor,
};
use swiftly_vm::livetv_source::{LiveCommon, LiveSource};
use swiftly_vm::livetv_vm::LiveTvVm;
use swiftly_vm::{AccountRef, PlayerPrefs, PlayerVm, Reporter, Shared};

/// The device's local offset from UTC at an instant (DST included), asked at every use.
pub struct DeviceZone;

impl ZoneOffset for DeviceZone {
    fn offset_minutes(&self, utc_ms: UtcMs) -> i32 {
        imp::offset_minutes(utc_ms.div_euclid(1000))
    }
}

/// Hands the device's zone to the core, once at start (without it the guide counts UTC).
pub fn install_time_zone() {
    swiftly_vm::set_zone_source(Some(Arc::new(DeviceZone)));
}

#[cfg(unix)]
mod imp {
    pub fn offset_minutes(utc_s: i64) -> i32 {
        let t = utc_s as libc::time_t;
        // SAFETY: `tm` is plain data that `localtime_r` fills; `t` outlives the call.
        let tm = unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() {
                return 0;
            }
            tm
        };
        (tm.tm_gmtoff / 60) as i32
    }
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::Time::SystemTimeToTzSpecificLocalTime;

    /// Days since 1970-01-01 of a civil date.
    fn days(y: i64, m: i64, d: i64) -> i64 {
        let y = if m <= 2 { y - 1 } else { y };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    fn minutes(t: &SYSTEMTIME) -> i64 {
        days(i64::from(t.wYear), i64::from(t.wMonth), i64::from(t.wDay)) * 1440
            + i64::from(t.wHour) * 60
            + i64::from(t.wMinute)
    }

    pub fn offset_minutes(utc_s: i64) -> i32 {
        let s = utc_s.rem_euclid(86_400);
        let (z, _) = (utc_s.div_euclid(86_400), 0);
        // civil date from days
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = yoe + era * 400 + i64::from(m <= 2);
        // SAFETY: `SYSTEMTIME` is plain integers, valid when zeroed.
        let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
        utc.wYear = y as u16;
        utc.wMonth = m as u16;
        utc.wDay = d as u16;
        utc.wHour = (s / 3600) as u16;
        utc.wMinute = (s % 3600 / 60) as u16;
        utc.wSecond = (s % 60) as u16;
        let mut local: SYSTEMTIME = unsafe { std::mem::zeroed() };
        // SAFETY: both structs outlive the call; a null zone means the current one.
        if unsafe { SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local) } == 0 {
            return 0;
        }
        (minutes(&local) - minutes(&utc)) as i32
    }
}

/// Height in pixels a channel logo is asked for (shown at most 60 points high).
const LOGO_HEIGHT: i64 = 180;

/// The player model the session drives and the screen shows.
pub type Player = PlayerVm<DynEngine, DynReporter>;
/// The whole Live TV object.
pub type Vm = LiveTvVm<LiveSource<AppTransport>, DynEngine, DynReporter, LocalFavourites>;

/// Live TV for one account: the facade plus the engine it plays into.
pub struct LiveTv {
    vm: Vm,
    engine: Arc<dyn PlaybackEngine>,
    first_frame_sent: std::sync::atomic::AtomicBool,
    /// The channel to tune as soon as the list is loaded (`Some(None)`: the first one).
    start: std::sync::Mutex<Option<Option<String>>>,
    /// Where the server's pictures live (base address and token), for channel logos.
    addresses: Option<swiftly_images::ImageAddress>,
    /// When the channel list wants its clock next (a typed number times out).
    wake: std::sync::Mutex<Option<UtcMs>>,
    /// The last session phase written to the trace.
    last_phase: std::sync::Mutex<String>,
    /// The frame count of the last tick.
    last_frames: std::sync::atomic::AtomicU64,
    /// Writes the chosen group to the per-server setting `liveGruppe|<server>`.
    remember_group: Arc<dyn Fn(&str) + Send + Sync>,
    /// Writes the hidden channels (`liveVersteckt|<server>`) and the local favourites (`liveFavoritenLokal|<server>`).
    persist: Arc<dyn Fn(&swiftly_vm::channels_vm::Effect) + Send + Sync>,
}

/// What the live player shows (see [`LiveTv::shell`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LiveShell {
    /// The programme on air, else the channel name.
    pub title: String,
    /// "<number> <name>".
    pub meta: String,
    /// The time left of the programme, worded by the core.
    pub remaining: Option<String>,
    /// The digits being typed and the channel they would tune.
    pub typing: Option<String>,
    /// The channel that plays (list marker).
    pub current: Option<String>,
    /// The channels of the in-player list.
    pub channels: Vec<LiveListRow>,
}

/// One line of the in-player channel list.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveListRow {
    /// The channel id.
    pub id: String,
    /// The number as the server prints it.
    pub number: String,
    /// The name.
    pub name: String,
    /// What airs now.
    pub now: Option<String>,
}

impl LiveTv {
    /// Stores the group the user picked, so it survives a restart.
    pub fn remember_group(&self, id: &str) {
        (self.remember_group)(id);
    }

    /// Sends a channel-list intent and stores what the core asks to keep (hidden channels, local favourites).
    pub fn send_channels(&self, intent: ChannelsIntent) {
        let effects = self.vm.send_channels(intent);
        for e in &effects {
            (self.persist)(e);
        }
        self.note_effects(effects);
    }

    /// The facade: channels, guide, session and player.
    #[must_use]
    pub fn vm(&self) -> &Vm {
        &self.vm
    }

    /// The device clock in UTC milliseconds.
    #[must_use]
    pub fn now_ms(&self) -> UtcMs {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as UtcMs)
    }

    /// "Noch 12 Min." for the channel that plays, worded by the core (`swiftly_vm::live_texts`); `None` without a
    /// programme on air.
    #[must_use]
    pub fn remaining_text(&self) -> Option<String> {
        let id = self.vm.session().state().tuned.clone()?;
        let state = self.vm.channels().state();
        let row = state
            .rows(0, 400)
            .into_iter()
            .find(|r| r.channel.id == id)?;
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        swiftly_vm::live_texts::remaining_text(&tr, self.now_ms(), row.now?.end)
    }

    /// "Danach 20:15 Titel" / "Danach keine Daten" for the channel that plays, worded by the core; `None` without a
    /// programme on air.
    #[must_use]
    pub fn after_text(&self) -> Option<String> {
        let id = self.vm.session().state().tuned.clone()?;
        let state = self.vm.channels().state();
        let row = state
            .rows(0, 400)
            .into_iter()
            .find(|r| r.channel.id == id)?;
        row.now?;
        let tr = swiftly_l10n::Translator::new(swiftly_l10n::current_locale());
        Some(swiftly_vm::live_texts::after_text(
            &tr,
            &*swiftly_vm::system_zone(),
            row.next.as_ref().map(|p| (p.start, p.title.as_str())),
        ))
    }

    /// What the live player shows, all read from the core: title (the programme on air, else the channel name), the
    /// line under it (number, name, time left), the digits being typed, and the channel list of the in-player box.
    #[must_use]
    pub fn shell(&self) -> LiveShell {
        let channels = self.vm.channels().state();
        let rows = channels.rows(0, 400);
        let tuned = self.vm.session().state().tuned.clone();
        let current = tuned
            .as_ref()
            .and_then(|id| rows.iter().find(|r| r.channel.id == *id));
        let remaining = self.remaining_text();
        let (title, meta) = match current {
            Some(r) => {
                let title = r
                    .now
                    .as_ref()
                    .map_or_else(|| r.channel.name.clone(), |n| n.title.clone());
                let line = format!("{} {}", r.channel.number, r.channel.name);
                (
                    title,
                    remaining
                        .as_ref()
                        .map_or_else(|| line.clone(), |left| format!("{line} \u{b7} {left}")),
                )
            }
            None => (String::new(), String::new()),
        };
        let entry = channels.entry();
        let typing = (!entry.digits.is_empty()).then(|| match &entry.candidate {
            Some(c) => format!("{}  {}", entry.digits, c.name),
            None => entry.digits.clone(),
        });
        LiveShell {
            title,
            meta,
            remaining,
            typing,
            current: tuned.map(|c| c.0),
            channels: rows
                .into_iter()
                .map(|r| LiveListRow {
                    id: r.channel.id.0,
                    number: r.channel.number,
                    name: r.channel.name,
                    now: r.now.map(|n| n.title),
                })
                .collect(),
        }
    }

    /// A digit of a typed channel number (the core times the entry out and tunes).
    pub fn digit(&self, d: u8) {
        let now = self.now_ms();
        self.note_effects(self.vm.send_channels(ChannelsIntent::Digit(d, now)));
    }

    /// The separator of a typed channel number ("5.1").
    pub fn separator(&self) {
        let now = self.now_ms();
        self.note_effects(self.vm.send_channels(ChannelsIntent::Separator(now)));
    }

    fn note_effects(&self, effects: Vec<swiftly_vm::channels_vm::Effect>) {
        use swiftly_vm::channels_vm::Effect;
        for e in effects {
            if let Effect::WakeAt(at) = e {
                *self
                    .wake
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(at);
            }
        }
    }

    /// Gives the channel list its clock when a wake-up is due (the typed number times out and tunes).
    pub fn tick(&self) {
        let now = self.now_ms();
        let due = {
            let mut w = self
                .wake
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match *w {
                Some(at) if at <= now => w.take().is_some(),
                _ => false,
            }
        };
        if due {
            self.tuned();
            let effects = self
                .vm
                .apply_channels(swiftly_vm::channels_vm::ChannelsInput::Clock(now));
            self.note_effects(effects);
        }
    }

    /// The complete address of a channel logo (server base and token resolved), loaded as it is; `None` without a logo
    /// or a session.
    #[must_use]
    pub fn logo_ref(&self, logo: &lt::ImageRef) -> Option<swiftly_vm::ImageRef> {
        let url = self.addresses.as_ref()?.server_image(
            &logo.path,
            logo.tag.as_deref(),
            swiftly_images::ImageMetric::AtMostHigh(LOGO_HEIGHT),
        )?;
        Some(swiftly_vm::ImageRef {
            address: url.to_string(),
            kind: swiftly_vm::ImageKind::Poster,
            wanted_width: LOGO_HEIGHT as u32,
            wanted_height: LOGO_HEIGHT as u32,
        })
    }

    /// The engine the session loads each channel into (give the same one to the player screen).
    #[must_use]
    pub fn engine(&self) -> Arc<dyn PlaybackEngine> {
        Arc::clone(&self.engine)
    }

    /// The player model, shared with the player screen.
    #[must_use]
    pub fn player(&self) -> &Arc<Player> {
        self.vm.player()
    }

    /// Forwards the picture signal to the session: the engine's first frame ends its "waiting for the picture" phase
    /// (without it the picture deadline retunes a channel that plays). Call with the screen's frame count each tick.
    pub fn feed_session(&self, frames: u64) {
        use std::sync::atomic::Ordering;
        self.start_when_loaded();
        let phase = format!("{:?}", self.vm.session().state().phase);
        {
            let mut last = self
                .last_phase
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *last != phase {
                crate::script::trace(&format!("live phase {phase} frames={frames}"));
                *last = phase;
            }
        }
        // A frame counts as the first picture of THIS tune only when the stream is open and the frame counter moved
        // since the last tick (the counter runs on from the stream before it).
        let before = self.last_frames.swap(frames, Ordering::SeqCst);
        let state = self.vm.session().state();
        if frames > before
            && state.waiting_for_picture
            && matches!(state.phase, swiftly_livetv::live_session::Phase::Playing(_))
        {
            crate::script::trace(&format!("live first frame fed frames={frames}"));
            self.vm.send_session(LiveIntent::EngineFirstFrame);
        }
    }

    /// Tunes `channel` (else the first one) once the channel list has loaded.
    pub fn start_on(&self, channel: Option<String>) {
        *self
            .start
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(channel);
    }

    fn start_when_loaded(&self) {
        let mut slot = self
            .start
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(want) = slot.as_ref() else { return };
        let order = self.vm.channels().state().zap_order();
        let pick = match want {
            Some(id) => order.iter().find(|c| c.0 == *id).cloned(),
            None => order.first().cloned(),
        };
        if let Some(c) = pick {
            *slot = None;
            drop(slot);
            self.tuned();
            self.vm.select(c);
        }
    }

    /// A new tune starts again with "no picture yet".
    pub fn tuned(&self) {
        self.first_frame_sent
            .store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

impl Core {
    /// The Live TV source of `account` with its guide cache and scope.
    fn live_source(
        &self,
        account: &AccountRef,
    ) -> Result<(Arc<LiveSource<AppTransport>>, EpgCache, Scope), String> {
        let host = self.host();
        let epg = match host.cache.as_ref() {
            Some(c) => EpgCache::new(c.entity_cache().clone()),
            None => EpgCache::new(
                EntityCache::in_memory(CacheConfig::default())
                    .map_err(|e| format!("guide cache: {e:?}"))?,
            ),
        };
        let scope = Scope::new(&account.base_url, &account.user_id);
        let common = LiveCommon::new(Arc::clone(&host.clock), Some(epg.clone()), scope.clone());
        // A Swiftly Engine account takes Live TV over the Engine's own v1 API.
        if let Some(client) = swiftly_vm::engine_live_client_for(&self.net, &host, account)
            .map_err(|e| crate::live::say(&e))?
        {
            let Ok(Server::Jellyfin(jelly)) = self.server_for(account) else {
                return Err("Engine account without a Jellyfin client".into());
            };
            let bitrate = swiftly_playback::device_profile::DEFAULT_MAX_BITRATE;
            let profile = swiftly_playback::device_profile::DeviceProfile::for_flavour(
                swiftly_playback::device_profile::Flavour::Aether,
                bitrate,
            )
            .to_json();
            let fallback = LiveSource::jellyfin(jelly, profile, bitrate, common.clone());
            return Ok((
                Arc::new(LiveSource::engine(client, fallback, common)),
                epg,
                scope,
            ));
        }
        let source: LiveSource<AppTransport> = match self.server_for(account) {
            Ok(Server::Plex(plex)) => {
                LiveSource::plex(plex, common).with_own_user(Some(account.user_id.clone()))
            }
            Ok(Server::Jellyfin(client)) => {
                let bitrate = swiftly_playback::device_profile::DEFAULT_MAX_BITRATE;
                let profile = swiftly_playback::device_profile::DeviceProfile::for_flavour(
                    swiftly_playback::device_profile::Flavour::Aether,
                    bitrate,
                )
                .to_json();
                LiveSource::jellyfin(client, profile, bitrate, common)
            }
            Err(e) => return Err(crate::live::say(&e)),
        };
        let source = Arc::new(source);
        Ok((source, epg, scope))
    }

    /// Whether the server of `account` offers Live TV: 0 not known yet, 1 yes, 2 no. The answer arrives later.
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_available(
        &self,
        account: &AccountRef,
    ) -> Result<Arc<std::sync::atomic::AtomicU8>, String> {
        let (source, ..) = self.live_source(account)?;
        let store = Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>;
        Ok(spawn_availability(
            &source,
            &self.host(),
            store,
            account.base_url.clone(),
        ))
    }

    /// Builds Live TV for `account` over `engine` (the libmpv engine of the player screen). `reporter` is the
    /// playback reporter of the account's server. `wide` is the sidebar layout.
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_tv(
        &self,
        account: &AccountRef,
        engine: Arc<dyn PlaybackEngine>,
        reporter: Arc<dyn Reporter>,
        local_favourites: Vec<String>,
        hidden: Vec<String>,
    ) -> Result<LiveTv, String> {
        let host = self.host();
        let (source, epg, scope) = self.live_source(account)?;
        let addresses = self.server_for(account).ok().and_then(|server| {
            let token = server.current_session()?.access_token;
            let base = swiftly_images::Url::parse(&server.base_url()).ok()?;
            Some(swiftly_images::ImageAddress::new(
                base,
                Some(token),
                server.kind(),
            ))
        });
        let mode = FavouriteMode::for_family(source.family());
        let now = (host.clock.now() * 1000.0) as UtcMs;
        let store = LocalFavourites::from_ids(local_favourites.into_iter().map(lt::ChannelId), now);
        let channels = Arc::new(
            ChannelsVm::with_hidden(store, mode, hidden.into_iter().map(lt::ChannelId).collect())
                .with_locale(swiftly_l10n::current_locale())
                .with_provider(
                    Arc::clone(&source),
                    Arc::clone(&host.spawner),
                    Arc::clone(&host.clock),
                )
                .with_loading(self.sleeper())
                .with_cache(epg.clone(), scope.clone()),
        );
        let dyn_engine = Arc::new(DynEngine(Arc::clone(&engine)));
        let player = Arc::new(PlayerVm::new(
            Arc::clone(&dyn_engine),
            Arc::new(DynReporter(reporter)),
            Arc::new(swiftly_vm::LabelWords::new(swiftly_l10n::current_locale())),
            PlayerPrefs::default(),
            live_spec(
                String::new(),
                String::new(),
                lt::PlayMethod::DirectPlay,
                Vec::new(),
            ),
            host.clock.now(),
        ));
        let tune: TuneFor = {
            let list = Arc::clone(&channels);
            Arc::new(move |id| list.state().channel(id).map(|c| c.tune.clone()))
        };
        let spec: SpecFor = {
            let list = Arc::clone(&channels);
            Arc::new(move |h| {
                let title = list
                    .state()
                    .channel(&h.channel)
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                live_spec(
                    h.channel.0.clone(),
                    title,
                    h.method.clone(),
                    h.tracks.clone(),
                )
            })
        };
        let remember_group: Arc<dyn Fn(&str) + Send + Sync> = {
            let settings = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>,
            ));
            let server = account.base_url.clone();
            Arc::new(move |id: &str| {
                // The empty value means all channels.
                let value = if id == "all" {
                    String::new()
                } else {
                    id.to_owned()
                };
                let _ =
                    settings.set_for_server(&swiftly_settings::keys::LIVE_GRUPPE, &server, value);
            })
        };
        let persist: Arc<dyn Fn(&swiftly_vm::channels_vm::Effect) + Send + Sync> = {
            let settings = swiftly_settings::Settings::new(crate::settings_screen::Mem::shared(
                Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>,
            ));
            let server = account.base_url.clone();
            Arc::new(move |e: &swiftly_vm::channels_vm::Effect| {
                use swiftly_vm::channels_vm::Effect;
                let ids = |v: &[lt::ChannelId]| v.iter().map(|c| c.0.clone()).collect::<Vec<_>>();
                match e {
                    Effect::SaveHidden(v) => {
                        let _ = settings.set_for_server(
                            &swiftly_settings::keys::LIVE_VERSTECKT,
                            &server,
                            ids(v),
                        );
                    }
                    Effect::SaveLocalFavourites(v) => {
                        let _ = settings.set_for_server(
                            &swiftly_settings::keys::LIVE_FAVORITEN_LOKAL,
                            &server,
                            ids(v),
                        );
                    }
                    _ => {}
                }
            })
        };
        let session_store: Arc<dyn SessionStore> = Arc::new(SettingsSessionStore::new(
            Arc::new(swiftly_settings::Settings::new(
                crate::settings_screen::Mem::shared(
                    Arc::clone(&self.settings) as Arc<dyn swiftly_settings::KeyValueStore>
                ),
            )),
            &account.base_url,
        ));
        let session = LiveSessionVm::new(
            Arc::clone(&source),
            host.clone(),
            self.sleeper(),
            Arc::clone(&player),
            session_store,
            lt::SessionIds {
                session_id: self.new_session_id(),
            },
            tune,
            spec,
        );
        let guide = GuideVm::new(
            Arc::clone(&source),
            host.clone(),
            epg,
            scope,
            self.sleeper(),
        );
        let vm = LiveTvVm::new(
            source,
            host,
            channels,
            guide,
            session,
            player,
            TabInputs {
                live_available: true,
                live_enabled: true,
                wide: true,
                watchlist: true,
                downloads_on: false,
                hidden: BTreeSet::new(),
                active_downloads: swiftly_vm::app_tabs::ActiveDownloads(0),
            },
        );
        Ok(LiveTv {
            vm,
            engine,
            first_frame_sent: std::sync::atomic::AtomicBool::new(false),
            start: std::sync::Mutex::new(None),
            addresses,
            wake: std::sync::Mutex::new(None),
            last_phase: std::sync::Mutex::new(String::new()),
            last_frames: std::sync::atomic::AtomicU64::new(0),
            remember_group,
            persist,
        })
    }

    /// The playback reporter of the account's server (what the player reports to).
    ///
    /// # Errors
    /// Text when the account's client cannot be built.
    pub fn live_reporter(&self, account: &AccountRef) -> Result<Arc<dyn Reporter>, String> {
        let pending = Arc::new(crate::live_play::SettingsPending(
            Arc::clone(&self.settings),
            std::sync::Mutex::new(()),
        ));
        let host = self.host();
        let key = account.key();
        match self.server_for(account) {
            Ok(Server::Jellyfin(c)) => Ok(Arc::new(swiftly_vm::ClientReporter::new(
                c,
                &key,
                host.spawner,
                host.clock,
                pending,
            ))),
            Ok(Server::Plex(c)) => Ok(Arc::new(swiftly_vm::PlexReporter::new(
                c,
                &key,
                None,
                host.spawner,
                host.clock,
                pending,
            ))),
            Err(e) => Err(crate::live::say(&e)),
        }
    }

    fn new_session_id(&self) -> String {
        format!("swiftly-{}", crate::live::new_device_id())
    }
}

/// The player spec of a live channel: no item, no next, no start; the plan is what the open returned.
fn live_spec(
    item_id: String,
    title: String,
    method: lt::PlayMethod,
    tracks: Vec<swiftly_model::MediaStream>,
) -> swiftly_vm::PlayerSpec {
    swiftly_vm::PlayerSpec {
        item_id: item_id.clone(),
        title,
        plan: swiftly_jellyfin::ReportPlan {
            play_session_id: None,
            media_source_id: None,
            method: match method {
                lt::PlayMethod::DirectPlay => swiftly_jellyfin::PlayMethod::DirectPlay,
                lt::PlayMethod::Transcode { .. } => swiftly_jellyfin::PlayMethod::Transcode,
            },
        },
        request: swiftly_playback::player_state::EngineRequest {
            item_id,
            streams: tracks,
            runtime: 0.0,
            subtitle_files: Vec::new(),
            url: String::new(),
            headers: Vec::new(),
            software_decode: false,
            buffer_level: swiftly_rules::buffer_level::BufferLevel::Normal,
            frame_rate_match: false,
            external_track_id_base: 1000,
        },
        start_at: 0.0,
        audio_index: None,
        subtitle_index: -1,
        next: None,
        series_id: None,
        track_title: None,
        downloaded: false,
        playback: swiftly_vm::Playback::Vod,
    }
}

#[allow(dead_code)]
type _Unused = Shared<AppTransport>;

/// Asks the server whether Live TV is offered, off the UI thread; the result lands in the returned cell.
fn spawn_availability(
    source: &Arc<LiveSource<AppTransport>>,
    host: &swiftly_vm::Host,
    store: Arc<dyn swiftly_settings::KeyValueStore>,
    server: String,
) -> Arc<std::sync::atomic::AtomicU8> {
    use std::sync::atomic::{AtomicU8, Ordering};
    let cell = Arc::new(AtomicU8::new(0));
    let (src, out) = (Arc::clone(source), Arc::clone(&cell));
    host.spawner.spawn(Box::pin(async move {
        // The last known answer stands while the server is unreachable (cold start offline).
        let answer = src.availability().await.map(|a| a.enabled);
        let offered =
            swiftly_vm::app_tabs::resolve_live_offer(&SettingsOffer(store), &server, &answer);
        let v = if offered { 1 } else { 2 };
        out.store(v, Ordering::SeqCst);
    }));
    cell
}

/// The settings file as the place for the remembered Live TV offer.
struct SettingsOffer(Arc<dyn swiftly_settings::KeyValueStore>);

impl swiftly_vm::app_tabs::OfferStore for SettingsOffer {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        match self.0.get(key)? {
            swiftly_settings::Value::Data(d) => Some(d),
            _ => None,
        }
    }
    fn set(&self, key: &str, value: Vec<u8>) {
        let _ = self.0.set(key, swiftly_settings::Value::Data(value));
    }
}
