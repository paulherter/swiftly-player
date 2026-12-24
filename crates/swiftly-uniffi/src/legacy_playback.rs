//! The open title of the old Android facade as one object per account: the plan, the track rules, the chapter bar and
//! the trickplay sheets as the JSON the Compose player parses (`Kern.playbackOpen`, `tracksSelect`, `chapterBar`, ...).
//! Make a new one after an account switch.

use std::sync::Arc;

use crate::error::CoreError;
use crate::transport::CoreTransport;

/// A place for kept stops that keeps nothing: the app stores them from the answer of `playback_end`.
pub(crate) struct NoPending;

impl swiftly_vm::PendingSink for NoPending {
    fn record(&self, _report: swiftly_vm::PendingReport) {}
}

/// The arguments of `tracks_select` (one record: more than eight FFI arguments break on arm64 JNA).
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyTracksSelect {
    pub audio: String,
    pub subtitle: String,
    pub audio_now: i64,
    pub audio_wish: String,
    pub subtitle_preference: String,
    pub automatic: bool,
    pub audio_memory: String,
    pub subtitle_memory: String,
    pub device_language: String,
}

/// The eleven VLC counters in the old order, then position and whether it runs (`tech_tick`).
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyTechCounters {
    pub has_read: i64,
    pub unpacked: i64,
    pub shown: i64,
    pub discarded: i64,
    pub video_blocks: i64,
    pub audio_blocks: i64,
    pub audio_play: i64,
    pub audio_lost: i64,
    pub damaged: i64,
    pub jumps: i64,
    pub spot: f64,
    pub running: bool,
}

/// What the player reads from its engine at a tick (`playback_tick`). Only numbers and switches: one small buffer per tick.
#[derive(uniffi::Record, Clone, Copy, Debug)]
pub struct LegacyTickReading {
    pub duration: f64,
    pub position: f64,
    pub shows_image: bool,
    pub running: bool,
    pub has_audio_tracks: bool,
    pub at_push: bool,
    pub auto_skip: bool,
}

/// The real tracks of a stored file as its engine reads them (`file_tracks_set`). Codecs in the server's spelling (`h264`, `aac`); a
/// number that is not known is 0 or less, a text that is not known is empty.
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyFileTracks {
    pub video_codec: String,
    pub width: i64,
    pub height: i64,
    pub frame_rate: f64,
    pub audio_codec: String,
    pub channels: i64,
    pub language: String,
    pub size: i64,
}

/// A stop of the playback, for the download's watch state (`StopRemember`).
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyStopped {
    pub item_id: String,
    pub account: String,
    pub ticks: i64,
    /// Seconds since 1970.
    pub moment: f64,
    /// The server took the report.
    pub sent: bool,
}

/// One video decoder of the device (`MediaCodecList`): the codec (`h264`, `hevc`, `av1`, `vp9`), whether it takes 10 bits per
/// channel, and the largest picture it takes.
#[derive(uniffi::Record, Clone, Debug)]
pub struct LegacyVideoDecoder {
    pub codec: String,
    pub ten_bit: bool,
    pub width: u32,
    pub height: u32,
}

/// The open title of one account.
#[derive(uniffi::Object)]
pub struct LegacyPlayback {
    inner: swiftly_vm::LegacyPlayback<CoreTransport>,
}

impl LegacyPlayback {
    /// See `swiftly_vm::LegacyPlayback::hand_over_order`.
    pub(crate) fn hand_over_order(&self) -> Option<(String, Option<String>, Option<i64>, i64)> {
        self.inner.hand_over_order()
    }

    pub(crate) fn new(inner: swiftly_vm::LegacyPlayback<CoreTransport>) -> Arc<Self> {
        Arc::new(Self { inner })
    }
}

#[uniffi::export]
impl LegacyPlayback {
    /// The speed and subtitle-offset rows of the player menu: the same rows as `PlayerVm.menu` (one core builder).
    pub fn menu(&self, tempo: f32, offset_ms: i64) -> crate::player::PlayerMenu {
        self.inner.menu(tempo, offset_ms).into()
    }
    /// The offset after one step button.
    pub fn menu_offset_step(&self, offset_ms: i64, step_ms: i32) -> i64 {
        self.inner.menu_offset_step(offset_ms, step_ms)
    }
    /// The offset remembered for a title (the item id), from the host's stored dictionary.
    pub fn menu_offset_remembered(&self, memory: String, title: String) -> Option<i64> {
        self.inner.menu_offset_remembered(&memory, &title)
    }
    /// The stored dictionary after the title's offset changed (zero removes the entry).
    pub fn menu_offset_remember(&self, memory: String, title: String, offset_ms: i64) -> String {
        self.inner.menu_offset_remember(&memory, &title, offset_ms)
    }
    /// `Kern.playbackSelection`.
    pub fn playback_selection(&self, always_direct_play: bool, megabit: i64) {
        self.inner.playback_selection(always_direct_play, megabit);
    }
    /// The downloads list and the network state: where "next episode" comes from.
    pub fn set_downloads(&self, list: String, without_network: bool) {
        self.inner.set_downloads(&list, without_network);
    }
    /// `Kern.subtitleLookReport`: whether the server hands ASS out as SRT.
    pub fn set_server_extracts_text(&self, on: bool) {
        self.inner.set_server_extracts_text(on);
    }
    /// The device has no Dolby Vision decoder: Dolby Vision profile 5 is planned as a server transcode.
    pub fn set_no_dolby_vision_decoder(&self, on: bool) {
        self.inner.set_no_dolby_vision_decoder(on);
    }
    /// The video decoders of the device, asked once: a title none of them decodes is planned as a server transcode. An empty
    /// list says the device decodes none of the codecs the core knows.
    pub fn set_video_decoders(&self, decoders: Vec<LegacyVideoDecoder>) {
        let entries: Vec<(String, bool, u32, u32)> = decoders
            .into_iter()
            .map(|d| (d.codec, d.ten_bit, d.width, d.height))
            .collect();
        self.inner.set_video_decoders(&entries);
    }
    /// The sound formats the device decodes (`aac`, `eac3`, `truehd`, ...): a wanted track none of them covers is asked of the server.
    pub fn set_audio_decoders(&self, codecs: Vec<String>) {
        self.inner.set_audio_decoders(&codecs);
    }
    /// The language setting, the language of the device and the remembered tracks, before each open.
    pub fn set_audio_start(&self, wish: String, device: String, memory: String) {
        self.inner.set_audio_start(&wish, &device, &memory);
    }
    /// Tracks sent with the title from another client.
    pub fn set_ordered(&self, item_id: String, audio: Option<i64>, subtitle: Option<i64>) {
        self.inner.set_ordered(&item_id, audio, subtitle);
    }
    /// The subtitle to switch on at the next load of this title, by the server's stream index (`None` takes it back).
    pub fn order_subtitle(&self, item_id: String, subtitle: Option<i64>) {
        self.inner.order_subtitle(&item_id, subtitle);
    }
    /// `Kern.playbackOpen`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn open(&self, id: String, source_id: String) -> Result<String, CoreError> {
        Ok(self.inner.open(&id, &source_id).await?)
    }
    /// `Kern.subtitleFiles`.
    pub fn subtitle_files(&self) -> String {
        self.inner.subtitle_files()
    }
    /// `Kern.subtitleAttributeSet`.
    pub fn subtitle_attribute_set(&self, index: i64, attribute: String) {
        self.inner.subtitle_attribute_set(index, &attribute);
    }
    /// `Kern.tracksSelect`.
    pub fn tracks_select(&self, request: LegacyTracksSelect) -> String {
        self.inner.tracks_select(
            &request.audio,
            &request.subtitle,
            request.audio_now,
            &request.audio_wish,
            &request.subtitle_preference,
            request.automatic,
            &request.audio_memory,
            &request.subtitle_memory,
            &request.device_language,
        )
    }
    /// `Kern.openSubtitle`.
    pub fn open_subtitle(&self, subtitle: String) -> i64 {
        self.inner.open_subtitle(&subtitle)
    }
    /// `Kern.audioFromHand`.
    pub fn audio_from_hand(&self, audio: String, id: i64, memory: String) -> String {
        self.inner.audio_from_hand(&audio, id, &memory)
    }
    /// `Kern.audioServerList`.
    pub fn audio_server_list(&self) -> String {
        self.inner.audio_server_list()
    }
    /// `Kern.audioPlayerTrack`.
    pub fn audio_player_track(&self, audio: String, index: i64) -> i64 {
        self.inner.audio_player_track(&audio, index)
    }
    /// `Kern.audioReloadOrder`.
    pub fn audio_reload_order(&self, index: i64, memory: String) -> String {
        self.inner.audio_reload_order(index, &memory)
    }
    /// `Kern.subtitleFromHand`.
    pub fn subtitle_from_hand(&self, subtitle: String, id: i64, memory: String) -> String {
        self.inner.subtitle_from_hand(&subtitle, id, &memory)
    }
    /// `Kern.trackNames`.
    pub fn track_names(&self, audio: String, subtitle: String) -> String {
        self.inner.track_names(&audio, &subtitle)
    }
    /// `Kern.chapterLoad`.
    pub fn chapter_load(&self) -> i64 {
        self.inner.chapter_load()
    }
    /// `Kern.chapterBar`.
    pub fn chapter_bar(&self, duration: f64, width: f64, min_width: f64, gap: f64) -> String {
        self.inner.chapter_bar(duration, width, min_width, gap)
    }
    /// `Kern.chapterName`.
    pub fn chapter_name(&self, at: f64) -> String {
        self.inner.chapter_name(at)
    }
    /// `Kern.chapterList`.
    pub fn chapter_list(&self, at: f64) -> String {
        self.inner.chapter_list(at)
    }
    /// `Kern.chapterPiece`.
    pub fn chapter_piece(&self, share: f64, duration: f64, width: f64, min_width: f64) -> i64 {
        self.inner.chapter_piece(share, duration, width, min_width)
    }
    /// `Kern.trickplayDetail`.
    pub fn trickplay_detail(&self) -> String {
        self.inner.trickplay_detail()
    }
    /// `Kern.trickplayAddress`.
    pub fn trickplay_address(&self, width: i64, sheet: i64) -> String {
        self.inner.trickplay_address(width, sheet)
    }
    /// `Kern.firstFrameVideoCodec`.
    pub fn first_frame_video_codec(&self) -> String {
        self.inner.first_frame_video_codec()
    }
    /// `Kern.playbackPoint`.
    pub fn playback_point(&self, since: f64) {
        self.inner.playback_point(since);
    }
    /// `Kern.displayTime`.
    pub fn display_time(&self, position: f64, at_push: bool) -> f64 {
        self.inner.display_time(position, at_push)
    }
    /// `Kern.controlsChanged`.
    pub fn controls_changed(&self, opened: bool) -> String {
        self.inner.controls_changed(opened)
    }
    /// `Kern.offeringClose`.
    pub fn offering_close(&self) -> bool {
        self.inner.offering_close()
    }
    /// `Kern.offeringPressed`.
    pub fn offering_pressed(&self) {
        self.inner.offering_pressed();
    }
    /// Someone is there (a touch or press): the chain of automatic episodes starts again.
    pub fn playback_present(&self) {
        self.inner.playback_present();
    }
    /// The app lost the screen (restored after process death, background, sleep): no automatic episode until
    /// `playback_present`.
    pub fn playback_screen_lost(&self) {
        self.inner.playback_screen_lost();
    }
    /// `Kern.nextAutomaticSet`.
    pub fn next_automatic_set(&self, on: bool) {
        self.inner.next_automatic_set(on);
    }
    /// `Kern.resumeTarget`.
    pub fn resume_target(&self, position: f64, in_group: bool) -> f64 {
        self.inner.resume_target(position, in_group)
    }
    /// `Kern.prebufferDue`.
    pub fn prebuffer_due(&self, position: f64, duration: f64, network_favorable: bool) -> bool {
        self.inner
            .prebuffer_due(position, duration, network_favorable)
    }
    /// `Kern.episodePrepare`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn episode_prepare(&self) -> Result<(), CoreError> {
        self.inner.episode_prepare().await;
        Ok(())
    }
    /// `Kern.playbackTick`.
    pub fn playback_tick(&self, reading: LegacyTickReading) -> String {
        self.inner.playback_tick(
            reading.duration,
            reading.position,
            reading.shows_image,
            reading.running,
            reading.has_audio_tracks,
            reading.at_push,
            reading.auto_skip,
        )
    }
    /// The sleep timer in minutes (`None` off): the shell only forwards the choice.
    pub fn sleep_set(&self, minutes: Option<u32>) {
        self.inner.sleep_set(minutes);
    }
    /// The sleep timer at the end of the episode, at the current speed.
    pub fn sleep_end_of_episode(&self, tempo: f32) {
        self.inner.sleep_end_of_episode(tempo);
    }
    /// The minutes the timer was set to, `None` when off.
    pub fn sleep_minutes(&self) -> Option<u32> {
        self.inner.sleep_minutes()
    }
    /// The timer is set to the end of the episode.
    pub fn sleep_is_end(&self) -> bool {
        self.inner.sleep_is_end()
    }
    /// The deadline as a fixed point in time (unix ms), `None` when off.
    pub fn sleep_deadline_ms(&self) -> Option<i64> {
        self.inner.sleep_deadline_ms()
    }
    /// Seconds left on the timer, `0` when off.
    pub fn sleep_left(&self) -> f64 {
        self.inner.sleep_left()
    }
    /// `Kern.runStateReported`.
    pub fn run_state_reported(&self, running: bool, position: f64) {
        self.inner.run_state_reported(running, position);
    }
    /// `Kern.jumpReported`.
    pub fn jump_reported(&self, target: f64) -> String {
        self.inner.jump_reported(target)
    }
    /// `Kern.backgroundReport`.
    pub fn background_report(&self, position: f64, paused: bool) {
        self.inner.background_report(position, paused);
    }
    /// `Kern.playbackEnd`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playback_end(&self, position: f64) -> Result<String, CoreError> {
        Ok(self.inner.playback_end(position).await)
    }
    /// `Kern.playbackFromTheSlab`: a stored file plays before any server.
    pub fn open_slab(
        &self,
        entries: String,
        path: String,
        image: String,
    ) -> Result<String, CoreError> {
        self.inner
            .open_slab(&entries, &path, &image)
            .map_err(CoreError::from)
    }
    /// `Kern.playbackLookUp`: next episode and sections of a stored file from the server; empty when nothing changed.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn look_up(&self) -> Result<String, CoreError> {
        Ok(self.inner.look_up().await)
    }
    /// `Kern.qualitySwitch`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn quality_switch(&self, position: f64) -> Result<String, CoreError> {
        Ok(self.inner.quality_switch(position).await)
    }
    /// `Kern.decoderRetry`: the decoder refused the open title at the start; the same title as a server transcode.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn decoder_retry(&self, position: f64) -> Result<String, CoreError> {
        Ok(self.inner.decoder_retry(position).await)
    }
    /// `Kern.episodeSwitch`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn episode_switch(&self, id: String, position: f64) -> Result<String, CoreError> {
        Ok(self.inner.episode_switch(&id, position).await)
    }
    /// The stops since the last pickup (for the download's watch state).
    pub fn stops_take(&self) -> Vec<LegacyStopped> {
        self.inner
            .stops_take()
            .into_iter()
            .map(|s| LegacyStopped {
                item_id: s.item_id,
                account: s.account,
                ticks: s.ticks,
                moment: s.moment,
                sent: s.sent,
            })
            .collect()
    }
    /// The report lines since the last pickup (`Kern.logFetch`).
    pub fn log_fetch(&self) -> String {
        self.inner.log_fetch()
    }
    /// A group plays without a next episode.
    pub fn set_without_next(&self, on: bool) {
        self.inner.set_without_next(on);
    }
    /// `Kern.techFixed`.
    pub fn tech_fixed(&self, measure: bool) -> String {
        self.inner.tech_fixed(measure)
    }
    /// `Kern.fileTracksSet`: the real tracks of the stored file that plays (the engine's own formats), so `tech_fixed` describes
    /// the file and not the original it came from. Ignored for a title that streams from a server.
    pub fn file_tracks_set(&self, tracks: LegacyFileTracks) {
        self.inner.file_tracks_set(
            &tracks.video_codec,
            tracks.width,
            tracks.height,
            tracks.frame_rate,
            &tracks.audio_codec,
            tracks.channels,
            &tracks.language,
            tracks.size,
        );
    }
    /// `Kern.techTick` (the eleven VLC counters in the old order, then position and whether it runs).
    pub fn tech_tick(&self, counters: LegacyTechCounters) -> String {
        self.inner.tech_tick(
            [
                counters.has_read,
                counters.unpacked,
                counters.shown,
                counters.discarded,
                counters.video_blocks,
                counters.audio_blocks,
                counters.audio_play,
                counters.audio_lost,
                counters.damaged,
                counters.jumps,
            ],
            counters.spot,
            counters.running,
        )
    }
    /// The frame rate (-1: none) and the average bytes per second (-1: none) of the open file, for the tech badge's measurement.
    pub fn tech_source(&self) -> Vec<f64> {
        let (a, b) = self.inner.tech_source();
        vec![a, b]
    }
}
