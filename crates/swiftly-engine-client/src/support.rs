use swiftly_jellyfin::EngineSystem;

/// One call of the v1 API; the unit of the v1-or-Jellyfin decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EngineMethod {
    /// `GET /system`.
    System,
    /// `POST /auth/login`.
    Login,
    /// `GET /me`.
    Me,
    /// `GET /libraries`.
    Libraries,
    /// `GET /home`.
    Home,
    /// `GET /items`.
    Items,
    /// `GET /items/{id}`.
    Item,
    /// `GET /items/latest`.
    Latest,
    /// `GET /user-data/{id}`.
    UserDataGet,
    /// `PATCH /user-data/{id}`.
    UserDataPatch,
    /// `POST /playback/plan`.
    PlaybackPlan,
    /// `GET /sync`.
    Sync,
    /// `GET /items/{id}/people`.
    People,
    /// `GET /persons/{id}`.
    Person,
    /// `GET /items/{id}/extras`.
    Extras,
    /// `GET /search`.
    Search,
    /// `POST /playback/capabilities`.
    PlaybackCapabilities,
    /// `POST /playback/prepare`.
    PlaybackPrepare,
    /// `POST /playback/{id}/progress`.
    PlaybackProgress,
    /// `POST /playback/{id}/stop`.
    PlaybackStop,
    /// `GET /playback/bandwidth` and `GET /playback/bandwidth/last`.
    Bandwidth,
    /// `POST /auth/quick-connect`, `.../poll`, `GET .../{code}`.
    QuickConnect,
    /// `POST /auth/quick-connect/{code}/approve`.
    QuickConnectApprove,
    /// `POST /auth/quick-connect/{code}/deny`.
    QuickConnectDeny,
}

impl EngineMethod {
    /// Every method, for tables.
    pub const ALL: [Self; 24] = [
        Self::System,
        Self::Login,
        Self::Me,
        Self::Libraries,
        Self::Home,
        Self::Items,
        Self::Item,
        Self::Latest,
        Self::UserDataGet,
        Self::UserDataPatch,
        Self::PlaybackPlan,
        Self::Sync,
        Self::People,
        Self::Person,
        Self::Extras,
        Self::Search,
        Self::PlaybackCapabilities,
        Self::PlaybackPrepare,
        Self::PlaybackProgress,
        Self::PlaybackStop,
        Self::Bandwidth,
        Self::QuickConnect,
        Self::QuickConnectApprove,
        Self::QuickConnectDeny,
    ];
}

/// The `features[]` word a method needs; `None` = part of the v1 base every Engine has.
pub fn required_feature(method: EngineMethod) -> Option<&'static str> {
    match method {
        EngineMethod::PlaybackPlan
        | EngineMethod::PlaybackCapabilities
        | EngineMethod::PlaybackPrepare
        | EngineMethod::PlaybackProgress
        | EngineMethod::PlaybackStop => Some("play-plan"),
        EngineMethod::Bandwidth => Some("bandwidth-test"),
        EngineMethod::QuickConnect
        | EngineMethod::QuickConnectApprove
        | EngineMethod::QuickConnectDeny => Some("quick-connect"),
        EngineMethod::Sync => Some("sync"),
        EngineMethod::System
        | EngineMethod::Login
        | EngineMethod::Me
        | EngineMethod::Libraries
        | EngineMethod::Home
        | EngineMethod::Items
        | EngineMethod::Item
        | EngineMethod::Latest
        | EngineMethod::UserDataGet
        | EngineMethod::UserDataPatch
        | EngineMethod::People
        | EngineMethod::Person
        | EngineMethod::Extras
        | EngineMethod::Search => None,
    }
}

/// The one decision: use v1 for `method`, or keep the Jellyfin path?
///
/// True only when the server is an Engine (`product == "swiftly-engine"`) and, for a method with a
/// feature word, the Engine lists it. Never by version number.
pub fn uses_v1(system: &EngineSystem, method: EngineMethod) -> bool {
    system.is_engine() && required_feature(method).is_none_or(|f| system.has(f))
}
