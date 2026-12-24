//! The stateful half of the old Android library calls: the section state of one account (views, offering, natural list,
//! title filter across pages). One object per account; make a new one after an account switch.

use std::sync::Arc;

use crate::error::CoreError;
use crate::transport::CoreTransport;

/// The library section state of one account.
#[derive(uniffi::Object)]
pub struct LegacyLibrary {
    inner: swiftly_vm::LegacySection<CoreTransport>,
}

impl LegacyLibrary {
    pub(crate) fn new(inner: swiftly_vm::LegacySection<CoreTransport>) -> Arc<Self> {
        Arc::new(Self { inner })
    }
}

#[uniffi::export]
impl LegacyLibrary {
    /// Fetches collections, shares and playlists (valid for one minute); the calls below do it themselves.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn offering_load(&self) -> Result<(), CoreError> {
        self.inner.offering_load().await;
        Ok(())
    }
    /// The libraries that are switched off (`bibliothekenAus`): the title menu and the pages leave them out.
    pub fn set_libraries_off(&self, off: Vec<String>) {
        self.inner.set_libraries_off(off);
    }
    /// All libraries of the server, for the facts of the settings VM (the libraries page).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn library_views(&self) -> Result<Vec<crate::settings::SettingsLibrary>, CoreError> {
        Ok(self
            .inner
            .library_views()
            .await
            .map_err(|e| CoreError::page(&e))?
            .into_iter()
            .map(|(id, name, kind)| crate::settings::SettingsLibrary { id, name, kind })
            .collect())
    }
    /// `Kern.startSelection`: libraries and collections still offered as own home rows.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn start_selection(&self, selected: String) -> Result<String, CoreError> {
        self.inner
            .start_selection(&selected)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.sectionOffering`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn section_offering(
        &self,
        art: String,
        remembered: String,
    ) -> Result<String, CoreError> {
        self.inner
            .section_offering(&art, &remembered)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// The source the library grid (`LibraryVm`) reads for the page's choice; `None` when the choice shows cards.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn section_source(
        &self,
        art: String,
        choice: String,
    ) -> Result<Option<swiftly_library::ShelfSource>, CoreError> {
        self.inner
            .section_source(&art, &choice)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.sectionPage`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn section_page(
        &self,
        art: String,
        choice: String,
        sorting: String,
        filter: String,
        since: i64,
        count: i64,
    ) -> Result<String, CoreError> {
        self.inner
            .section_page(&art, &choice, &sorting, &filter, since, count)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.collections`.
    #[uniffi::method(async_runtime = "tokio")]
    /// The filter sheet of a library page is about to open: the core fetches the years and languages (once per list).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn filter_load(&self, art: String, choice: String) {
        self.inner.filter_load(&art, &choice).await;
    }

    /// The filter sheet (status, years, language rows, the pill) for the page's filter value (`"alle|j2010-2019|sdeu"`).
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn filter_sheet(
        &self,
        art: String,
        choice: String,
        filter: String,
        offered: Vec<swiftly_library::LibraryFilter>,
    ) -> crate::library::FilterSheetPart {
        self.inner
            .filter_sheet(&art, &choice, &filter, &offered)
            .await
            .into()
    }

    /// The page's filter value after a row of the sheet was picked.
    pub fn filter_pick(&self, filter: String, pick: crate::library::FilterPick) -> String {
        swiftly_vm::LegacySection::<CoreTransport>::filter_pick(&filter, &pick.into())
    }

    /// What the filter pill shows for the page's filter value.
    pub fn filter_pill(&self, filter: String) -> String {
        self.inner.filter_pill(&filter)
    }

    /// The status part of the page's filter value (`"alle"`, `"ungesehen"`, ...).
    pub fn filter_status(&self, filter: String) -> String {
        swiftly_vm::LegacySection::<CoreTransport>::filter_status(&filter)
    }

    #[uniffi::method(async_runtime = "tokio")]
    pub async fn collections(&self, art: String) -> Result<String, CoreError> {
        self.inner
            .collections(&art)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.playlists`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playlists(&self, art: String) -> Result<String, CoreError> {
        self.inner
            .playlists(&art)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.playlistPage`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playlist_page(&self, id: String, art: String) -> Result<String, CoreError> {
        self.inner
            .playlist_page(&id, &art)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.playlistStart`: the first entry's id, empty if there is none.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn playlist_start(&self, id: String, art: String) -> Result<String, CoreError> {
        Ok(self.inner.playlist_start(&id, &art).await)
    }
    /// The ids of the playlist started last, in order (the player's run).
    pub fn playlist_run(&self) -> Vec<String> {
        self.inner
            .playlist_run()
            .into_iter()
            .map(|i| i.id)
            .collect()
    }
    /// `Kern.collectionMosaic`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn collection_mosaic(
        &self,
        id: String,
        art: String,
        height: i64,
    ) -> Result<String, CoreError> {
        Ok(self.inner.collection_mosaic(&id, &art, height).await)
    }
    /// `Kern.collectionPage`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn collection_page(
        &self,
        id: String,
        art: String,
        sorting: String,
        filter: String,
        since: i64,
        count: i64,
    ) -> Result<String, CoreError> {
        self.inner
            .collection_page(&id, &art, &sorting, &filter, since, count)
            .await
            .map_err(|e| CoreError::page(&e))
    }
    /// `Kern.collectionsForTitle`.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn collections_for_title(&self, id: String) -> Result<String, CoreError> {
        Ok(self.inner.collections_for_title(&id).await)
    }
}

/// `Kern.collectionCountText`: "3 Filme" / "3 Serien" under a collection tile.
#[uniffi::export]
pub fn legacy_collection_count_text(art: String, count: i64, locale: String) -> String {
    swiftly_vm::legacy_count_text(swiftly_l10n::Locale::parse(&locale), &art, count)
}

/// The hold menu's preview line of a film or series tile ("2015 · 2 Min."), from the tile's facts.
#[uniffi::export]
pub fn legacy_tile_menu_row(
    year: Option<i64>,
    run_time_ticks: Option<i64>,
    locale: String,
) -> String {
    swiftly_vm::legacy_tile_menu_row(swiftly_l10n::Locale::parse(&locale), year, run_time_ticks)
}

/// The order a library page starts on until the viewer picked another (the core's rule, raw value).
#[uniffi::export]
pub fn legacy_default_page_sorting() -> String {
    use swiftly_library::SortingExt;
    swiftly_library::LibraryState::DEFAULT_PAGE_SORTING
        .raw_value()
        .to_owned()
}

/// How many titles a list needs before it gets the alphabet strip: one rule for every host.
#[uniffi::export]
pub fn legacy_alphabet_rail_minimum_titles() -> u64 {
    swiftly_rules::alphabet_index::AlphabetIndex::MINIMUM_TITLES as u64
}

/// The order a collection page starts on (premiere year, raw value): one rule for every host.
#[uniffi::export]
pub fn legacy_collection_page_sorting() -> String {
    use swiftly_library::SortingExt;
    swiftly_library::LibraryState::COLLECTION_PAGE_SORTING
        .raw_value()
        .to_owned()
}

/// How far from the bottom of the picture the subtitles stand while the controls show (`swiftly_rules::subtitle_lift`): one rule for every
/// host. `controls_top` is where the controls start, measured from the picture's top edge; pass the look's margin as `base_margin`, or 0 to get
/// the clearance alone. Negative `controls_top` means "not measured" (the base margin).
#[uniffi::export]
pub fn subtitle_bottom_margin(
    base_margin: f64,
    picture_height: f64,
    controls_top: f64,
    spacing: f64,
) -> f64 {
    swiftly_rules::subtitle_lift::subtitle_bottom_margin(
        base_margin,
        picture_height,
        (controls_top >= 0.0).then_some(controls_top),
        spacing,
    )
}
