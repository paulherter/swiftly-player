//! The exported downloads view model (`swiftly_vm::DownloadsVm`). Transfers run on the host
//! (`DownloadHost`: URLSession background session on Apple); the list file lives in the
//! host's key-value store. Everything the host learns comes back through `send`.
//!
//! The host must answer a command (`request_address`, `start_transfer`, ...) later and from
//! its own task, never from inside the call: the vm holds its lock while it runs effects.

use std::collections::HashMap;
use std::sync::Arc;

use swiftly_downloads::{
    Art, DownloadItem, DownloadManagerState, DownloadTransport, Effect, FileKind, Intent,
    RunningTransfer, TaskParts, TransferEvent, load_list,
};
use swiftly_l10n::Locale;
use swiftly_vm::{
    Change, DownloadRow, DownloadServices, DownloadsIntent as VmIntent, DownloadsRejected,
    DownloadsVm as Vm, ItemRow, ListPart, RowState, StoragePart,
};

use crate::core::Platform;
use crate::error::CoreError;
use crate::stores::KeyValueStore;

const LIST_KEY: &str = "downloads.list";
/// The raw copy of a list that has an entry this build cannot read (`liste.defekt.json` on the Mac and iPhone).
const LIST_BROKEN_KEY: &str = "downloads.list.defekt";

#[uniffi::remote(Enum)]
pub enum RowState {
    Waiting,
    Loading,
    Paused,
    Done,
    Failed,
}

#[uniffi::remote(Record)]
pub struct ItemRow {
    pub id: String,
    pub title: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub state: RowState,
    pub progress: Option<f32>,
    pub size: String,
    pub progress_text: Option<String>,
    pub reason: Option<String>,
    pub watched: bool,
    pub can_pause: bool,
    pub can_resume: bool,
    pub can_cancel: bool,
    pub can_delete: bool,
}

#[uniffi::remote(Record)]
pub struct DownloadRow {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub state: RowState,
    pub progress: Option<f32>,
    pub size: String,
    pub items: Vec<ItemRow>,
}

#[uniffi::remote(Record)]
pub struct ListPart {
    pub version: u64,
    pub rows: Vec<DownloadRow>,
}

#[uniffi::remote(Record)]
pub struct StoragePart {
    pub version: u64,
    pub count: u32,
    pub bytes: i64,
    pub size: String,
    pub summary: String,
    pub free: String,
    pub active: u32,
    pub only_over_wlan: bool,
    pub waiting_for_wlan: bool,
    pub offline: bool,
}

/// A transfer the system still has from an earlier run.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct RunningTransferInfo {
    pub description: Option<String>,
    pub suspended: bool,
    pub bytes_received: i64,
}

/// The platform's transfer layer and file work. Commands return at once.
#[uniffi::export(with_foreign)]
pub trait DownloadHost: Send + Sync {
    fn start_transfer(
        &self,
        id: String,
        generation: i64,
        file: String,
        address: String,
        resume: Option<Vec<u8>>,
    );
    fn cancel_transfer(
        &self,
        id: String,
        task_generation: Option<i64>,
        new_generation: i64,
        want_resume_data: bool,
    );
    fn resume_transfer(&self, id: String);
    /// Transfers left from an earlier run; the answer is synchronous.
    fn running_transfers(&self) -> Vec<RunningTransferInfo>;
    /// Ask the server for the file address; answer with `addressReady` / `addressFailed`.
    fn request_address(
        &self,
        id: String,
        generation: i64,
        source: Option<String>,
        quality: String,
        audio_index: Option<i64>,
    );
    /// `kind` is `media`, `subtitles` or `image`; `name` is relative to the downloads folder.
    fn delete_file(&self, kind: String, name: String);
    fn fetch_image(&self, name: String, url: String);
    /// Measure free space; answer with `spaceChanged`.
    fn measure_space(&self);
    /// A title finished: fetch its external subtitle files (the host writes them next to the
    /// media file). `source` is the media source id.
    fn fetch_subtitles(&self, id: String, source: Option<String>);
    /// A title finished: ask the server for its intro/outro sections, answer with
    /// `DownloadsIntent::SectionsFetched` (an empty list when the server knows none).
    fn fetch_sections(&self, id: String);
    /// A watched title may have a successor: fetch the episodes of `series_id`, answer with
    /// `DownloadsIntent::SuccessorFound` (`None` keeps it pending).
    fn lookup_successor(&self, id: String, series_id: String);
    /// List the files in the downloads folder (not folders) with their size on disk; answer with
    /// `DownloadsIntent::FolderListed`, an empty list when the folder cannot be read.
    fn list_folder(&self);
}

/// A plain file in the downloads folder: its name and its size on disk in bytes.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct DownloadFolderFile {
    pub name: String,
    pub bytes: i64,
}

/// A finished file no entry claims whose title can be offered again.
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct DownloadOffer {
    /// Server item id read from the file name.
    pub id: String,
    pub file: String,
    pub container: String,
}

/// Finished files in the downloads folder that no entry claims. Nothing here is deleted until
/// the user chooses "Unbekannte Dateien entfernen".
#[derive(uniffi::Record, Clone, Debug, PartialEq, Eq)]
pub struct DownloadOrphans {
    pub version: u64,
    pub offers: Vec<DownloadOffer>,
    pub unknown: Vec<String>,
}

/// What the server says about one title's watch state (`UserData`).
#[derive(uniffi::Record, Clone, Debug)]
pub struct DownloadWatchState {
    pub id: String,
    pub played: Option<bool>,
    pub position_ticks: Option<i64>,
    pub played_percentage: Option<f64>,
    pub last_played_date: Option<String>,
}

/// What the server says about the downloaded titles: the ids it knows and their watch state.
#[derive(uniffi::Record, Clone, Debug)]
pub struct DownloadFollow {
    pub available: Vec<String>,
    pub states: Vec<DownloadWatchState>,
}

/// The series' episodes (the server's `Items` JSON) and the next episode's landscape image.
#[derive(uniffi::Record, Clone, Debug)]
pub struct DownloadSuccessor {
    pub episodes_json: Vec<u8>,
    pub image: Option<String>,
}

/// What a download of some size would cost (`DownloadRules.slot`).
#[derive(uniffi::Record, Clone, Debug, PartialEq)]
pub struct DownloadSpace {
    /// Fits without clearing, with the reserve.
    pub suffices: bool,
    pub free_after: i64,
    /// Ids of watched, finished titles, largest first.
    pub dispensable: Vec<String>,
    pub dispensable_bytes: i64,
    pub suffices_after_clean_up: bool,
}

/// A title to queue.
#[derive(uniffi::Record, Clone, Debug)]
pub struct DownloadRequest {
    pub id: String,
    pub account: String,
    pub episode_kind: bool,
    pub title: String,
    pub series: Option<String>,
    pub series_id: Option<String>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub runtime_ticks: Option<i64>,
    pub container: Option<String>,
    pub source: Option<String>,
    pub bytes: i64,
    /// Unix seconds.
    pub created: f64,
    pub image: Option<String>,
    /// `original`, `hd1080`, `hd720` or `sd480`; `None` is the original.
    pub quality: Option<String>,
    /// The one audio track a built file holds (server stream index) and the language it was chosen by.
    pub audio_index: Option<i64>,
    pub audio_language: Option<String>,
    pub video_codec: Option<String>,
    /// The watched episode this one is loaded to follow.
    pub replaces: Option<String>,
}

/// An image to fetch along: the title's own (key = its id), the series poster (key = the series
/// id) or the series header (key = `kopf:<series id>`).
#[derive(uniffi::Record, Clone, Debug)]
pub struct DownloadImage {
    pub key: String,
    pub url: String,
}

#[derive(uniffi::Enum, Clone, Debug)]
pub enum DownloadsIntent {
    Start {
        items: Vec<DownloadRequest>,
        /// More images than the requests' own (series poster and header).
        images: Vec<DownloadImage>,
        check_space: bool,
    },
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    Cancel {
        id: String,
    },
    Delete {
        ids: Vec<String>,
    },
    PauseAll,
    DeleteAll,
    OnlyOverWlan {
        on: bool,
    },
    NextAuto {
        on: bool,
    },
    /// Sign in (or out with `None`); the core reads the stored list itself.
    SignIn {
        account: Option<String>,
        client: bool,
    },
    Tick,
    /// The path monitor was stopped (the feature is switched off).
    NetworkObserveStopped,
    NetworkChanged {
        wlan: bool,
        none: bool,
    },
    SpaceChanged {
        bytes: i64,
    },
    AddressReady {
        id: String,
        generation: i64,
        address: String,
    },
    AddressFailed {
        id: String,
        generation: i64,
        reason: String,
    },
    TransferProgress {
        id: String,
        generation: i64,
        file: String,
        loaded: i64,
        total: i64,
        now: f64,
    },
    TransferFinished {
        id: String,
        generation: i64,
        file: String,
        worked: bool,
        real_size: Option<i64>,
    },
    TransferFailed {
        id: String,
        generation: i64,
        file: String,
        reason: String,
        resume: Option<Vec<u8>>,
    },
    ResumeData {
        id: String,
        generation: i64,
        data: Vec<u8>,
    },
    RunningTransfers {
        found: Vec<RunningTransferInfo>,
    },
    /// Answer to `fetch_sections`.
    SectionsFetched {
        id: String,
        sections: Vec<crate::player::PlayerSection>,
    },
    /// Answer to `fetch_subtitles`: `ok` once every subtitle file and `info.json` are written.
    SubtitlesFetched {
        id: String,
        ok: bool,
    },
    /// A playback was recorded on this device (also offline): the list shows the check mark and
    /// the remembered position, and the next episode is queued when the rules want it.
    PlaybackRemembered {
        id: String,
        ticks: i64,
        now: f64,
    },
    /// What the server says about the titles: `available` are the ids it answered with.
    ServerFollow {
        available: Vec<String>,
        states: Vec<DownloadWatchState>,
    },
    /// Every finished title without stored sections asks again.
    SectionsCatchUp,
    /// Every title with a pending successor looks it up again.
    SmartCatchUp,
    /// Answer to `lookup_successor`: the server's `Items` JSON of the series' episodes (`None`:
    /// no answer), the landscape image address of the next episode, and the clock (Unix seconds).
    SuccessorFound {
        id: String,
        episodes_json: Option<Vec<u8>>,
        image: Option<String>,
        now: f64,
    },
    /// The server refused the file (a status like 404 or 401) or it could not be written: the title fails at once.
    /// `TransferFailed` without resume data is a temporary network failure and is tried again by the core.
    TransferRejected {
        id: String,
        generation: i64,
        file: String,
        reason: String,
    },
    /// Answer to `list_folder`: the plain files in the downloads folder with their sizes on disk.
    FolderListed {
        files: Vec<DownloadFolderFile>,
    },
    /// The server items (as download requests) for ids in `DownloadOrphans.offers`: they come
    /// back as finished downloads. Other ids are ignored.
    Reclaim {
        items: Vec<DownloadRequest>,
    },
    /// The user confirmed "Unbekannte Dateien entfernen": delete the files listed as unknown.
    RemoveUnknownFiles,
}

/// Bit of `Change.parts`: the list.
#[uniffi::export]
pub fn part_downloads_list() -> u32 {
    swiftly_vm::downloads_part::LIST
}

/// Bit of `Change.parts`: the storage summary.
#[uniffi::export]
pub fn part_downloads_storage() -> u32 {
    swiftly_vm::downloads_part::STORAGE
}

/// Bit of `Change.parts`: the orphaned files.
#[uniffi::export]
pub fn part_downloads_orphans() -> u32 {
    swiftly_vm::downloads_part::ORPHANS
}

pub(crate) use swiftly_vm::TrackNames;

struct HostTransport(Arc<dyn DownloadHost>);

impl DownloadTransport for HostTransport {
    fn start(&self, parts: &TaskParts, address: &str, resume: Option<&[u8]>) {
        self.0.start_transfer(
            parts.id.clone(),
            parts.generation,
            parts.file.clone(),
            address.to_owned(),
            resume.map(<[u8]>::to_vec),
        );
    }
    fn cancel(&self, id: &str, task_generation: Option<i64>, new_generation: i64, want: bool) {
        self.0
            .cancel_transfer(id.to_owned(), task_generation, new_generation, want);
    }
    fn resume(&self, id: &str) {
        self.0.resume_transfer(id.to_owned());
    }
    fn running(&self) -> Vec<RunningTransfer> {
        self.0
            .running_transfers()
            .into_iter()
            .map(|r| RunningTransfer {
                description: r.description,
                suspended: r.suspended,
                bytes_received: r.bytes_received,
            })
            .collect()
    }
}

struct Services {
    host: Arc<dyn DownloadHost>,
    kv: Arc<dyn KeyValueStore>,
    platform: Arc<dyn Platform>,
}

impl Services {
    /// Before any write: a stored list with an entry this build cannot decode is kept byte for byte, so a write
    /// that holds fewer entries never destroys the only copy (every account's downloads are in that file).
    fn keep_unreadable_list(&self) {
        let Some(raw) = self.kv.get(LIST_KEY.to_owned()) else {
            return;
        };
        if load_list(Some(&raw)).broken.is_some()
            && self.kv.get(LIST_BROKEN_KEY.to_owned()).as_deref() != Some(&raw)
        {
            self.platform.log(format!(
                "downloads: list has unreadable entries, {} bytes kept as liste.defekt.json",
                raw.len()
            ));
            self.kv.set(LIST_BROKEN_KEY.to_owned(), raw);
        }
    }
}

impl DownloadServices for Services {
    fn run(&self, effect: &Effect) {
        match effect {
            Effect::Persist(items) => match swiftly_downloads::encode_list(items) {
                Ok(bytes) => {
                    self.keep_unreadable_list();
                    self.kv.set(LIST_KEY.to_owned(), bytes);
                }
                Err(e) => self
                    .platform
                    .log(format!("downloads: list not written: {e}")),
            },
            Effect::RequestAddress {
                id,
                generation,
                source,
                quality,
                audio_index,
            } => self.host.request_address(
                id.clone(),
                *generation,
                source.clone(),
                quality.raw_value().to_owned(),
                *audio_index,
            ),
            Effect::DeleteFile { kind, name } => self.host.delete_file(
                match kind {
                    FileKind::Media => "media",
                    FileKind::Subtitles => "subtitles",
                    FileKind::Image => "image",
                }
                .to_owned(),
                name.clone(),
            ),
            Effect::FetchImage { name, url } => self.host.fetch_image(name.clone(), url.clone()),
            Effect::MeasureSpace => self.host.measure_space(),
            Effect::ListFolder => self.host.list_folder(),
            Effect::FetchSubtitles { item } => self
                .host
                .fetch_subtitles(item.id.clone(), item.source.clone()),
            Effect::FetchSections { id } => self.host.fetch_sections(id.clone()),
            Effect::LookupSuccessor { id, series_id } => {
                self.host.lookup_successor(id.clone(), series_id.clone());
            }
            _ => {}
        }
    }
}

/// The core's item for a request.
fn request_item(r: DownloadRequest) -> DownloadItem {
    let art = if r.episode_kind {
        Art::Episode
    } else {
        Art::Film
    };
    let mut item = DownloadItem::new(r.id, r.account, art, r.title, r.bytes, r.created);
    item.series = r.series;
    item.series_identifier = r.series_id;
    item.season = r.season;
    item.episode = r.episode;
    item.runtime_ticks = r.runtime_ticks;
    item.container = r.container;
    item.source = r.source;
    item.quality = r
        .quality
        .as_deref()
        .and_then(swiftly_rules::download_quality::DownloadQuality::from_raw_value);
    item.audio_index = r.audio_index;
    item.audio_language = r.audio_language;
    item.video_codec = r.video_codec;
    item.replaces = r.replaces;
    item
}

#[derive(uniffi::Object)]
pub struct DownloadsVm {
    vm: Vm<HostTransport>,
    kv: Arc<dyn KeyValueStore>,
    host: Arc<dyn DownloadHost>,
    /// How many sign-in lookups of the transfer layer have been answered (applied or dropped as stale).
    answered: tokio::sync::watch::Sender<u64>,
    /// Which sign-in the lookups belong to: counts up with every sign-in. A lookup's answer is only taken while its
    /// number is still the current one, and the check and the send happen under this lock, so no sign-in comes
    /// between them.
    session: std::sync::Mutex<u64>,
    platform: Arc<dyn Platform>,
}

impl DownloadsVm {
    pub(crate) fn new(
        host: Arc<dyn DownloadHost>,
        kv: Arc<dyn KeyValueStore>,
        platform: Arc<dyn Platform>,
        locale: &str,
        only_over_wlan: bool,
        next_auto: bool,
    ) -> Arc<Self> {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| i64::try_from(d.as_millis()).unwrap_or(1));
        let machine = DownloadManagerState::new(
            seed,
            only_over_wlan,
            next_auto,
            Box::new(TrackNames::new(locale)),
        );
        let services = Arc::new(Services {
            host: Arc::clone(&host),
            kv: Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            platform: Arc::clone(&platform),
        });
        let vm = Vm::new(
            Arc::new(HostTransport(Arc::clone(&host))),
            services,
            Locale::parse(locale),
            machine,
            only_over_wlan,
        );
        Arc::new(Self {
            vm,
            kv,
            host,
            answered: tokio::sync::watch::channel(0).0,
            session: std::sync::Mutex::new(0),
            platform,
        })
    }

    fn convert(&self, intent: DownloadsIntent) -> VmIntent {
        let parts = |id: String, generation: i64, file: String| TaskParts {
            id,
            generation,
            file,
        };
        match intent {
            DownloadsIntent::Start {
                items,
                images: more,
                check_space,
            } => {
                let mut images: HashMap<String, String> =
                    more.into_iter().map(|i| (i.key, i.url)).collect();
                let items = items
                    .into_iter()
                    .map(|r| {
                        if let Some(url) = &r.image {
                            images.insert(r.id.clone(), url.clone());
                        }
                        request_item(r)
                    })
                    .collect();
                VmIntent::Start {
                    items,
                    images,
                    check_space,
                }
            }
            DownloadsIntent::FolderListed { files } => {
                VmIntent::Engine(Box::new(Intent::FolderListed(
                    files
                        .into_iter()
                        .map(|f| swiftly_downloads::FolderFile::new(f.name, f.bytes))
                        .collect(),
                )))
            }
            DownloadsIntent::Reclaim { items } => VmIntent::Engine(Box::new(Intent::Reclaim(
                items.into_iter().map(request_item).collect(),
            ))),
            DownloadsIntent::RemoveUnknownFiles => {
                VmIntent::Engine(Box::new(Intent::RemoveUnknownFiles))
            }
            DownloadsIntent::Pause { id } => VmIntent::Pause(id),
            DownloadsIntent::Resume { id } => VmIntent::Resume(id),
            DownloadsIntent::Cancel { id } => VmIntent::Cancel(id),
            DownloadsIntent::Delete { ids } => VmIntent::Delete(ids),
            DownloadsIntent::PauseAll => VmIntent::PauseAll,
            DownloadsIntent::DeleteAll => VmIntent::DeleteAll,
            DownloadsIntent::OnlyOverWlan { on } => VmIntent::OnlyOverWlan(on),
            DownloadsIntent::NextAuto { on } => VmIntent::NextAuto(on),
            DownloadsIntent::SignIn { account, client } => {
                let stored = load_list(self.kv.get(LIST_KEY.to_owned()).as_deref()).items;
                VmIntent::Engine(Box::new(Intent::SignIn {
                    account,
                    stored,
                    client,
                }))
            }
            DownloadsIntent::Tick => VmIntent::Engine(Box::new(Intent::Tick)),
            DownloadsIntent::NetworkObserveStopped => {
                VmIntent::Engine(Box::new(Intent::NetworkObserveStopped))
            }
            DownloadsIntent::NetworkChanged { wlan, none } => {
                VmIntent::Engine(Box::new(Intent::NetworkChanged { wlan, none }))
            }
            DownloadsIntent::SpaceChanged { bytes } => {
                VmIntent::Engine(Box::new(Intent::SpaceChanged(bytes)))
            }
            DownloadsIntent::AddressReady {
                id,
                generation,
                address,
            } => VmIntent::Engine(Box::new(Intent::AddressReady {
                id,
                generation,
                address,
            })),
            DownloadsIntent::AddressFailed {
                id,
                generation,
                reason,
            } => VmIntent::Engine(Box::new(Intent::AddressFailed {
                id,
                generation,
                reason,
            })),
            DownloadsIntent::TransferProgress {
                id,
                generation,
                file,
                loaded,
                total,
                now,
            } => VmIntent::Transfer(TransferEvent::Progress {
                parts: parts(id, generation, file),
                loaded,
                total,
                now,
            }),
            DownloadsIntent::TransferFinished {
                id,
                generation,
                file,
                worked,
                real_size,
            } => VmIntent::Transfer(TransferEvent::Finished {
                parts: parts(id, generation, file),
                worked,
                real_size,
            }),
            DownloadsIntent::TransferFailed {
                id,
                generation,
                file,
                reason,
                resume,
            } => VmIntent::Transfer(TransferEvent::Failed {
                parts: parts(id, generation, file),
                reason,
                resume,
            }),
            DownloadsIntent::TransferRejected {
                id,
                generation,
                file,
                reason,
            } => VmIntent::Transfer(TransferEvent::Rejected {
                parts: parts(id, generation, file),
                reason,
            }),
            DownloadsIntent::ResumeData {
                id,
                generation,
                data,
            } => VmIntent::Engine(Box::new(Intent::ResumeData {
                id,
                generation,
                data,
            })),
            DownloadsIntent::SectionsFetched { id, sections } => {
                VmIntent::Engine(Box::new(Intent::SectionsFetched {
                    id,
                    sections: sections.into_iter().map(Into::into).collect(),
                }))
            }
            DownloadsIntent::SubtitlesFetched { id, ok } => {
                VmIntent::Engine(Box::new(Intent::SubtitlesFetched { id, ok }))
            }
            DownloadsIntent::PlaybackRemembered { id, ticks, now } => {
                VmIntent::Engine(Box::new(Intent::PlaybackRemembered { id, ticks, now }))
            }
            DownloadsIntent::ServerFollow { available, states } => {
                VmIntent::Engine(Box::new(Intent::ServerFollow {
                    available: available.into_iter().collect(),
                    watch_state: states
                        .into_iter()
                        .map(|s| {
                            (
                                s.id,
                                swiftly_model::UserItemData {
                                    played: s.played,
                                    playback_position_ticks: s.position_ticks,
                                    played_percentage: s.played_percentage,
                                    last_played_date: s.last_played_date,
                                    ..swiftly_model::UserItemData::default()
                                },
                            )
                        })
                        .collect(),
                }))
            }
            DownloadsIntent::SectionsCatchUp => VmIntent::Engine(Box::new(Intent::SectionsCatchUp)),
            DownloadsIntent::SmartCatchUp => VmIntent::Engine(Box::new(Intent::SmartCatchUp)),
            DownloadsIntent::SuccessorFound {
                id,
                episodes_json,
                image,
                now,
            } => VmIntent::Engine(Box::new(Intent::SuccessorFound {
                id,
                episodes: episodes_json.and_then(|b| {
                    serde_json::from_slice::<swiftly_model::ItemsResponse>(&b)
                        .ok()
                        .map(|r| r.items)
                }),
                image,
                now,
            })),
            DownloadsIntent::RunningTransfers { found } => {
                VmIntent::Engine(Box::new(Intent::RunningTransfers(
                    found
                        .into_iter()
                        .map(|r| RunningTransfer {
                            description: r.description,
                            suspended: r.suspended,
                            bytes_received: r.bytes_received,
                        })
                        .collect(),
                )))
            }
        }
    }
}

#[uniffi::export]
impl DownloadsVm {
    pub fn version(&self) -> u64 {
        self.vm.version()
    }

    pub fn list(&self) -> ListPart {
        ListPart::clone(&self.vm.list())
    }

    pub fn storage(&self) -> StoragePart {
        StoragePart::clone(&self.vm.storage())
    }

    /// Finished files no entry claims (found when the list loads).
    pub fn orphans(&self) -> DownloadOrphans {
        let part = self.vm.orphans();
        DownloadOrphans {
            version: part.version,
            offers: part
                .offers
                .iter()
                .map(|o| DownloadOffer {
                    id: o.id.clone(),
                    file: o.file.clone(),
                    container: o.container.clone(),
                })
                .collect(),
            unknown: part.unknown.clone(),
        }
    }

    /// The signed-in account's whole items as the list file's JSON array (German keys, the
    /// running progress merged in). The host decodes it with the item type it already has.
    pub fn items_json(&self) -> Vec<u8> {
        swiftly_downloads::encode_list(&self.vm.entries()).unwrap_or_default()
    }

    /// Offline playback the server has not seen, as the pending-report list JSON (the format of
    /// `pending_report_record`: send each entry through it, then `pending_submit`). `states` is the
    /// server's watch state per id, as `DownloadFollow.states`; call it after a `ServerFollow`.
    pub fn unreported_progress_json(
        &self,
        account: String,
        states: Vec<DownloadWatchState>,
    ) -> String {
        let states = states
            .into_iter()
            .map(|s| {
                (
                    s.id,
                    swiftly_model::UserItemData {
                        played: s.played,
                        playback_position_ticks: s.position_ticks,
                        played_percentage: s.played_percentage,
                        last_played_date: s.last_played_date,
                        ..swiftly_model::UserItemData::default()
                    },
                )
            })
            .collect();
        serde_json::to_string(&self.vm.unreported_progress(&account, &states))
            .unwrap_or_else(|_| "[]".into())
    }

    /// The file name of a finished title (the host checks that it exists on disk).
    pub fn file_for(&self, id: String) -> Option<String> {
        self.vm.file_for(&id)
    }

    /// What a download of `bytes` costs against the last measured free space.
    pub fn inquiry(&self, bytes: i64) -> DownloadSpace {
        let info = self.vm.inquiry(bytes);
        DownloadSpace {
            suffices: info.suffices,
            free_after: info.free_after,
            suffices_after_clean_up: info.suffices_to_clean_up(),
            dispensable_bytes: info.dispensable_bytes,
            dispensable: info.dispensable.into_iter().map(|i| i.id).collect(),
        }
    }

    /// An intent. A title that is unknown or in a state the intent does not fit throws.
    pub fn send(self: Arc<Self>, intent: DownloadsIntent) -> Result<(), CoreError> {
        let sign_in = matches!(intent, DownloadsIntent::SignIn { .. });
        let failed = |r| CoreError::Failed {
            message: match r {
                DownloadsRejected::UnknownItem => "unknown download".to_owned(),
                DownloadsRejected::WrongState => "download is in another state".to_owned(),
            },
        };
        let session = sign_in.then(|| {
            let mut current = self.session.lock().unwrap_or_else(|e| e.into_inner());
            *current += 1;
            *current
        });
        self.vm.send(self.convert(intent)).map_err(failed)?;
        if let Some(session) = session {
            // The machine waits for the transfers of an earlier run before it starts anything. The host's answer may
            // wait for the system (Apple: up to 3 s) and this runs on the caller of `send`, the main thread for a
            // sign-in: it goes to a worker and the answer comes back as an intent.
            std::thread::spawn(move || {
                let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    self.host.running_transfers()
                }))
                .unwrap_or_else(|_| {
                    // Without an answer the machine would hold every start back for good: carry on as if the
                    // system had no transfers of an earlier run.
                    self.platform.log(
                        "[Download] the transfer lookup panicked, going on without it".to_owned(),
                    );
                    Vec::new()
                });
                {
                    let current = self.session.lock().unwrap_or_else(|e| e.into_inner());
                    if *current == session {
                        let found = DownloadsIntent::RunningTransfers { found };
                        if self.vm.send(self.convert(found)).is_err() {
                            self.platform.log(
                                "[Download] the transfer lookup's answer was rejected".to_owned(),
                            );
                        }
                    } else {
                        self.platform.log(
                            "[Download] a transfer lookup of an earlier sign-in was dropped"
                                .to_owned(),
                        );
                    }
                }
                self.answered.send_modify(|n| *n += 1);
            });
        }
        Ok(())
    }

    /// Waits until more than `seen` sign-in lookups of the transfer layer have been answered and returns how many
    /// there are. The lookup runs on a worker; until its answer is in, the machine holds every start back.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn transfers_answered(&self, seen: u64) -> Result<u64, CoreError> {
        let mut rx = self.answered.subscribe();
        let n = rx.wait_for(|n| *n > seen).await.map(|n| *n);
        Ok(n.unwrap_or(seen))
    }

    #[uniffi::method(async_runtime = "tokio")]
    pub async fn changed(&self, seen: u64) -> Result<Change, CoreError> {
        Ok(self.vm.changed(seen).await)
    }

    pub fn waiters(&self) -> u32 {
        self.vm.waiters()
    }

    /// The whole queue as one state for this network (`only_wifi` = the Wi-Fi-only setting).
    pub fn queue_phase(
        &self,
        network: crate::state_more::DownloadNetwork,
        only_wifi: bool,
    ) -> crate::state_more::DownloadQueuePhase {
        self.vm.queue_phase(network.into(), only_wifi).into()
    }
}

#[cfg(test)]
mod list_guard_tests {
    use super::*;
    use std::sync::Mutex;
    use swiftly_downloads::{Art, DownloadItem};

    struct Quiet;
    impl Platform for Quiet {
        fn device_name(&self) -> String {
            "test".to_owned()
        }
        fn log(&self, _line: String) {}
        fn cache_dir(&self) -> Option<String> {
            None
        }
    }
    #[derive(Default)]
    struct Map(Mutex<HashMap<String, Vec<u8>>>);
    impl KeyValueStore for Map {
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
    struct NoHost;
    impl DownloadHost for NoHost {
        fn start_transfer(&self, _: String, _: i64, _: String, _: String, _: Option<Vec<u8>>) {}
        fn cancel_transfer(&self, _: String, _: Option<i64>, _: i64, _: bool) {}
        fn resume_transfer(&self, _: String) {}
        fn running_transfers(&self) -> Vec<RunningTransferInfo> {
            Vec::new()
        }
        fn request_address(&self, _: String, _: i64, _: Option<String>, _: String, _: Option<i64>) {
        }
        fn delete_file(&self, _: String, _: String) {}
        fn fetch_image(&self, _: String, _: String) {}
        fn measure_space(&self) {}
        fn fetch_subtitles(&self, _: String, _: Option<String>) {}
        fn fetch_sections(&self, _: String) {}
        fn lookup_successor(&self, _: String, _: String) {}
        fn list_folder(&self) {}
    }

    #[derive(Default)]
    struct Recording {
        listed: Mutex<u32>,
        deleted: Mutex<Vec<(String, String)>>,
    }
    impl DownloadHost for Recording {
        fn start_transfer(&self, _: String, _: i64, _: String, _: String, _: Option<Vec<u8>>) {}
        fn cancel_transfer(&self, _: String, _: Option<i64>, _: i64, _: bool) {}
        fn resume_transfer(&self, _: String) {}
        fn running_transfers(&self) -> Vec<RunningTransferInfo> {
            Vec::new()
        }
        fn request_address(&self, _: String, _: i64, _: Option<String>, _: String, _: Option<i64>) {
        }
        fn delete_file(&self, kind: String, name: String) {
            self.deleted.lock().unwrap().push((kind, name));
        }
        fn fetch_image(&self, _: String, _: String) {}
        fn measure_space(&self) {}
        fn fetch_subtitles(&self, _: String, _: Option<String>) {}
        fn fetch_sections(&self, _: String) {}
        fn lookup_successor(&self, _: String, _: String) {}
        fn list_folder(&self) {
            *self.listed.lock().unwrap() += 1;
        }
    }

    /// u2-1b host level: the core asks the shell to list the folder, the answer sorts the files, and only
    /// the explicit action deletes.
    #[test]
    fn the_folder_listing_reaches_the_core_and_only_the_action_deletes() {
        let host = Arc::new(Recording::default());
        let vm = DownloadsVm::new(
            Arc::clone(&host) as Arc<dyn DownloadHost>,
            Arc::new(Map::default()),
            Arc::new(Quiet),
            "de",
            false,
            false,
        );
        Arc::clone(&vm)
            .send(DownloadsIntent::SignIn {
                account: Some("u1".into()),
                client: false,
            })
            .unwrap();
        assert_eq!(
            *host.listed.lock().unwrap(),
            1,
            "sign-in asks for the folder listing"
        );
        Arc::clone(&vm)
            .send(DownloadsIntent::FolderListed {
                files: ["u1-abc.mkv", "stray.mkv", "cover.jpg"]
                    .map(|n| DownloadFolderFile {
                        name: n.into(),
                        bytes: 1,
                    })
                    .to_vec(),
            })
            .unwrap();
        let found = vm.orphans();
        assert_eq!(found.offers.len(), 1);
        assert_eq!(found.offers[0].id, "abc");
        assert_eq!(found.unknown, vec!["stray.mkv".to_owned()]);
        assert!(
            host.deleted.lock().unwrap().is_empty(),
            "listing deletes nothing"
        );
        Arc::clone(&vm)
            .send(DownloadsIntent::RemoveUnknownFiles)
            .unwrap();
        assert_eq!(
            *host.deleted.lock().unwrap(),
            vec![("media".to_owned(), "stray.mkv".to_owned())]
        );
        assert!(vm.orphans().unknown.is_empty());
        assert_eq!(vm.orphans().offers.len(), 1, "offers stay until reclaimed");
    }

    #[test]
    fn a_list_with_an_unreadable_entry_is_kept_aside_before_the_first_write() {
        let raw = br#"[{"id":"z","stand":"from-a-newer-build"}]"#.to_vec();
        let kv = Arc::new(Map::default());
        kv.set(LIST_KEY.to_owned(), raw.clone());
        let services = Services {
            host: Arc::new(NoHost),
            kv: Arc::clone(&kv) as Arc<dyn KeyValueStore>,
            platform: Arc::new(Quiet),
        };
        let item = DownloadItem::new("a", "u1", Art::Film, "A", 1, 0.0);
        services.run(&Effect::Persist(vec![item]));
        assert_eq!(kv.get(LIST_BROKEN_KEY.to_owned()), Some(raw));
        let written = kv.get(LIST_KEY.to_owned()).unwrap();
        assert_eq!(load_list(Some(&written)).items.len(), 1);
    }

    /// Guard (store class "partial load causes data loss", u2-1): whatever one byte of one entry becomes, the entries
    /// next to it are still loaded, the next write holds all of them, and the raw file is kept byte for byte.
    mod corrupted_byte {
        use super::*;
        use proptest::prelude::*;

        fn spans(items: &[DownloadItem]) -> (Vec<u8>, Vec<std::ops::Range<usize>>) {
            let mut file = vec![b'['];
            let mut spans = Vec::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    file.push(b',');
                }
                let bytes = swiftly_downloads::encode_list(std::slice::from_ref(item)).unwrap();
                let inner = &bytes[1..bytes.len() - 1];
                spans.push(file.len()..file.len() + inner.len());
                file.extend_from_slice(inner);
            }
            file.push(b']');
            (file, spans)
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(400))]
            #[test]
            fn good_entries_survive_and_the_raw_file_is_set_aside(
                n in 2usize..6,
                titles in proptest::collection::vec("[ -~]{0,12}", 6),
                victim in 0usize..6,
                offset in 0usize..400,
                byte in any::<u8>(),
            ) {
                let items: Vec<DownloadItem> = (0..n)
                    .map(|i| DownloadItem::new(format!("id{i}"), "u1", Art::Film, titles[i].clone(), 7, 1.0))
                    .collect();
                let (mut file, spans) = spans(&items);
                let victim = victim % n;
                let at = spans[victim].start + offset % spans[victim].len();
                // A quote or backslash can swallow the neighbours' text by itself; every other byte must cost one entry at most.
                prop_assume!(byte != b'"' && byte != b'\\');
                file[at] = byte;

                let loaded = load_list(Some(&file));
                for (i, item) in items.iter().enumerate().filter(|(i, _)| *i != victim) {
                    prop_assert!(
                        loaded.items.iter().any(|l| l.id == item.id),
                        "entry {i} next to the damaged entry {victim} was dropped (byte {at} -> {byte:#x}), file: {}",
                        String::from_utf8_lossy(&file)
                    );
                }

                // The next write holds everything that could be read, plus the new download, and the raw file is kept.
                let kv = Arc::new(Map::default());
                kv.set(LIST_KEY.to_owned(), file.clone());
                let services = Services { host: Arc::new(NoHost), kv: Arc::clone(&kv) as Arc<dyn KeyValueStore>, platform: Arc::new(Quiet) };
                let mut next = loaded.items.clone();
                next.push(DownloadItem::new("new", "u1", Art::Film, "N", 1, 2.0));
                services.run(&Effect::Persist(next.clone()));
                let written = load_list(kv.get(LIST_KEY.to_owned()).as_deref()).items;
                prop_assert!(written.len() > loaded.items.len());
                if loaded.broken.is_some() {
                    prop_assert_eq!(kv.get(LIST_BROKEN_KEY.to_owned()), Some(file));
                }
            }

            /// u2-1b: whatever one byte does to the list, every finished file on disk is either in the list or
            /// offered again or listed for cleanup, and nothing is deleted on its own.
            #[test]
            fn every_finished_file_is_listed_or_offered(
                n in 2usize..6,
                victim in 0usize..6,
                offset in 0usize..400,
                byte in any::<u8>(),
            ) {
                use swiftly_downloads::{DownloadManagerState, Effect, Intent};
                let items: Vec<DownloadItem> = (0..n)
                    .map(|i| {
                        let mut it = DownloadItem::new(format!("id{i}"), "u1", Art::Film, format!("T{i}"), 7, 1.0);
                        it.container = Some("mp4".into());
                        it.state = swiftly_downloads::DownloadState::Done;
                        it
                    })
                    .collect();
                let files: Vec<String> = items.iter().map(DownloadItem::file_name).collect();
                let (mut file, spans) = spans(&items);
                let victim = victim % n;
                let at = spans[victim].start + offset % spans[victim].len();
                file[at] = byte;

                let loaded = load_list(Some(&file));
                let mut m = DownloadManagerState::new(1, false, false, Box::new(TrackNames::new("de")));
                let fx = m.handle(Intent::SignIn { account: Some("u1".into()), stored: loaded.items, client: false });
                prop_assert!(fx.contains(&Effect::ListFolder));
                let fx = m.handle(Intent::FolderListed(files.iter().map(|f| swiftly_downloads::FolderFile::new(f.clone(), 1)).collect()));
                let deletes = fx.iter().any(|e| matches!(e, Effect::DeleteFile { .. }));
                prop_assert!(!deletes);
                for f in &files {
                    let listed = m.entries().iter().any(|e| &e.file_name() == f);
                    let offered = m.orphans().recoverable.iter().any(|r| &r.file == f)
                        || m.orphans().unknown.contains(f);
                    prop_assert!(listed || offered, "{f} is neither in the list nor offered");
                }
            }
        }
    }
}

#[cfg(test)]
mod stale_lookup_tests {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;
    use std::sync::mpsc::{Receiver, Sender, channel};

    struct Quiet;
    impl Platform for Quiet {
        fn device_name(&self) -> String {
            "test".to_owned()
        }
        fn log(&self, _line: String) {}
        fn cache_dir(&self) -> Option<String> {
            None
        }
    }
    #[derive(Default)]
    struct Map(Mutex<HashMap<String, Vec<u8>>>);
    impl KeyValueStore for Map {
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

    /// Every `running_transfers` call tells the test it has started (`entered`) and then waits for its own gate, in
    /// call order, so the test decides when each lookup answers.
    struct GatedHost {
        gates: Mutex<VecDeque<Receiver<()>>>,
        entered: Mutex<Sender<()>>,
        addresses: Mutex<Vec<String>>,
    }
    impl DownloadHost for GatedHost {
        fn start_transfer(&self, _: String, _: i64, _: String, _: String, _: Option<Vec<u8>>) {}
        fn cancel_transfer(&self, _: String, _: Option<i64>, _: i64, _: bool) {}
        fn resume_transfer(&self, _: String) {}
        fn running_transfers(&self) -> Vec<RunningTransferInfo> {
            let gate = self.gates.lock().unwrap().pop_front().unwrap();
            self.entered.lock().unwrap().send(()).unwrap();
            gate.recv().unwrap();
            Vec::new()
        }
        fn request_address(
            &self,
            id: String,
            _: i64,
            _: Option<String>,
            _: String,
            _: Option<i64>,
        ) {
            self.addresses.lock().unwrap().push(id);
        }
        fn delete_file(&self, _: String, _: String) {}
        fn fetch_image(&self, _: String, _: String) {}
        fn measure_space(&self) {}
        fn fetch_subtitles(&self, _: String, _: Option<String>) {}
        fn fetch_sections(&self, _: String) {}
        fn lookup_successor(&self, _: String, _: String) {}
        fn list_folder(&self) {}
    }

    fn request(id: &str, account: &str) -> DownloadRequest {
        DownloadRequest {
            id: id.to_owned(),
            account: account.to_owned(),
            episode_kind: false,
            title: "Film".to_owned(),
            series: None,
            series_id: None,
            season: None,
            episode: None,
            runtime_ticks: None,
            container: Some("mkv".to_owned()),
            source: None,
            bytes: 1000,
            created: 1.0,
            image: None,
            quality: None,
            audio_index: None,
            audio_language: None,
            video_codec: None,
            replaces: None,
        }
    }

    /// Sign-in A, sign-in B; A's lookup answers after B signed in. B must not take it: B's titles wait for B's own
    /// lookup (otherwise they start next to a transfer of an earlier run that B has not found yet).
    #[test]
    fn a_lookup_of_an_earlier_sign_in_is_not_taken_by_the_next_one() {
        let (g1, r1) = channel();
        let (g2, r2) = channel();
        let (entered, entered_rx) = channel();
        let host = Arc::new(GatedHost {
            gates: Mutex::new(VecDeque::from([r1, r2])),
            entered: Mutex::new(entered),
            addresses: Mutex::default(),
        });
        let vm = DownloadsVm::new(
            Arc::clone(&host) as Arc<dyn DownloadHost>,
            Arc::new(Map::default()),
            Arc::new(Quiet),
            "de",
            false,
            false,
        );
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();

        Arc::clone(&vm)
            .send(DownloadsIntent::SignIn {
                account: Some("a".to_owned()),
                client: true,
            })
            .unwrap();
        entered_rx.recv().unwrap();
        Arc::clone(&vm)
            .send(DownloadsIntent::SignIn {
                account: Some("b".to_owned()),
                client: true,
            })
            .unwrap();
        entered_rx.recv().unwrap();
        Arc::clone(&vm)
            .send(DownloadsIntent::NetworkChanged {
                wlan: true,
                none: false,
            })
            .unwrap();
        Arc::clone(&vm)
            .send(DownloadsIntent::Start {
                items: vec![request("m1", "b")],
                images: Vec::new(),
                check_space: false,
            })
            .unwrap();

        g1.send(()).unwrap();
        assert_eq!(rt.block_on(vm.transfers_answered(0)).unwrap(), 1);
        assert!(
            host.addresses.lock().unwrap().is_empty(),
            "B started a title on A's lookup: {:?}",
            host.addresses.lock().unwrap()
        );

        g2.send(()).unwrap();
        assert_eq!(rt.block_on(vm.transfers_answered(1)).unwrap(), 2);
        assert_eq!(*host.addresses.lock().unwrap(), vec!["m1".to_owned()]);
    }
}
