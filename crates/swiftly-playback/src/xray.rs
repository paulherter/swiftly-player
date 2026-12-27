//! Optional scene cast metadata from the Jellyfin X-Ray plugin.
use serde::Deserialize;
use swiftly_jellyfin::{JellyfinClient, ServerKind};
use swiftly_net::HttpTransport;

/// The plugin's timeline for one exact media version.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SceneCast {
    people: Vec<ScenePerson>,
    scenes: Vec<Scene>,
    /// Attribution for optional guest credits supplied by the server.
    #[serde(default)]
    pub credit_source: Option<String>,
    /// Optional recognized credit sources (newer servers may use a list).
    #[serde(default)]
    pub credit_sources: Option<Vec<String>>,
    /// An opaque server revision for an exact-release timeline.
    #[serde(default)]
    revision: Option<String>,
    /// A server may keep serving the previous valid timeline while refreshing it.
    #[serde(default)]
    refresh_pending: bool,
    /// Optional server-declared analysis quality. Unknown for stock responses without this extension.
    #[serde(default)]
    preview: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ScenePerson {
    /// Jellyfin person item ID for the portrait.
    #[serde(default)]
    pub id: Option<String>,
    /// Actor name.
    pub name: String,
    /// Character name when available.
    #[serde(default)]
    pub role: Option<String>,
    /// Optional release-bound portrait identifier for actors without a Jellyfin item.
    #[serde(default)]
    pub portrait: Option<String>,
    /// Optional per-person credit attribution (in addition to timeline attribution).
    #[serde(default)]
    pub credit_source: Option<String>,
    /// A verified external provider person reference (never a native server person id).
    #[serde(default, deserialize_with = "optional_guest_profile")]
    pub guest_profile: Option<GuestProfileRef>,
}

/// Optional provider person identity attached by the authorized source's X-Ray cast.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct GuestProfileRef {
    provider: String,
    person_id: u64,
}

impl GuestProfileRef {
    fn valid(&self) -> bool { self.provider == "TVmaze" && (1..=10_000_000_000).contains(&self.person_id) }
}

fn optional_guest_profile<'de,D:serde::Deserializer<'de>>(d:D) -> Result<Option<GuestProfileRef>, D::Error> {
    // A malformed optional profile cannot turn a valid recognized actor into an invented native id.
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value::<GuestProfileRef>(value).ok().filter(GuestProfileRef::valid))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scene {
    start: f64,
    end: f64,
    people: Vec<usize>,
}

/// Only an explicit 202 asks the player to wait for an exact-release timeline.
#[derive(Debug)]
pub enum SceneCastStatus {
    /// A valid timeline is available.
    Ready(SceneCast),
    /// The server explicitly accepted this release for processing.
    Pending,
    /// A transient network/server failure. Retry only after a confirmed Pending.
    Retryable,
    /// The exact endpoint returned 404; only a known compatibility server may retry it.
    NotFound,
    /// The endpoint or exact release is not available.
    Missing,
}

/// The adapter's explicit marker is not a stock-plugin feature inference.
const HOMESERVER_IMPL: &str = "Homeserver X-Ray preview compatibility";
const MAX_SCAN_BYTES: u64 = 8 * 1024 * 1024 * 1024;
const MIN_SCAN_BYTES: u64 = 1024 * 1024;
const MAX_SCAN_SECONDS: u64 = 4 * 3600;

/// A bounded offer from the trusted Homeserver capability document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FullScanLimits {
    /// Maximum relay payload bytes, not an estimate of the file size.
    pub max_bytes: u64,
    /// Maximum server scan duration in seconds.
    pub max_seconds: u64,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct InfoWire {
    implementation: Option<String>,
    capabilities: InfoCapabilities,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct InfoCapabilities {
    timeline: bool,
    offer_recovery: bool,
    scene_first_preview: bool,
    scene_sample_seconds: Option<u64>,
    guest_profiles: bool,
    guest_profiles_legacy_portrait: bool,
    full_analysis: bool,
    max_bytes: Option<u64>,
    max_seconds: Option<u64>,
}

/// Cached once per server/account for this app run. No scan features are inferred from version numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct XrayInfo {
    /// This specific adapter accepts the custom pending-status query.
    custom_status: bool,
    timeline: bool,
    offer_recovery: bool,
    scene_first_preview: bool,
    guest_profiles: bool,
    guest_profiles_legacy_portrait: bool,
    /// The opt-in full scan is shown only with explicitly advertised, bounded limits.
    full_scan: Option<FullScanLimits>,
}

impl XrayInfo {
    /// Send the explicit custom query only for the identified compatibility adapter.
    pub fn custom_status(&self) -> bool { self.custom_status }
    pub fn timeline_supported(&self) -> bool { self.custom_status && self.timeline }
    pub fn offer_recovery(&self) -> bool { self.timeline_supported() && self.offer_recovery }

    /// The adapter explicitly supports an exact one-second observation, never inferred from a stock API version.
    pub fn scene_first_preview(&self) -> bool { self.timeline_supported() && self.scene_first_preview }
    pub fn guest_profiles(&self) -> bool { self.timeline_supported() && self.guest_profiles }
    pub fn guest_legacy_portrait(&self) -> bool { self.guest_profiles() && self.guest_profiles_legacy_portrait }

    /// Stock clients can still read ordinary timeline responses even if Info is unavailable.
    pub async fn fetch<T: HttpTransport>(client: &JellyfinClient<T>) -> Self {
        if client.server_kind() != ServerKind::Jellyfin { return Self::default(); }
        let Ok(response) = client.get_response_with_query("XRay/Info", &[("homeserverXrayStatus","1")]).await
            else { return Self::default() };
        if response.status != 200 || response.body.len() > 32 * 1024 { return Self::default(); }
        let Ok(wire) = serde_json::from_slice::<InfoWire>(&response.body) else { return Self::default() };
        if wire.implementation.as_deref() != Some(HOMESERVER_IMPL) { return Self::default(); }
        let limits = wire.capabilities.max_bytes.zip(wire.capabilities.max_seconds)
            .filter(|(bytes,seconds)| wire.capabilities.full_analysis && *bytes >= MIN_SCAN_BYTES
                && (1..=MAX_SCAN_SECONDS).contains(seconds))
            .map(|(bytes,seconds)| FullScanLimits { max_bytes: bytes.min(MAX_SCAN_BYTES), max_seconds: seconds });
        Self { custom_status: true, timeline: wire.capabilities.timeline,
            offer_recovery: wire.capabilities.offer_recovery,
            scene_first_preview: wire.capabilities.scene_first_preview && wire.capabilities.scene_sample_seconds == Some(1),
            guest_profiles: wire.capabilities.guest_profiles,
            guest_profiles_legacy_portrait: wire.capabilities.guest_profiles_legacy_portrait,
            full_scan: limits }
    }
}

/// Normalize only a 32-hex ID or canonical hyphenated GUID. No path/URL is accepted.
fn exact_id(id: &str) -> Option<String> {
    let valid_form = id.len() == 32 || (id.len() == 36 && [8,13,18,23].iter().all(|&i| id.as_bytes()[i] == b'-'));
    if !valid_form { return None; }
    let id: String = id.chars().filter(|&c| c != '-').collect();
    (id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())).then(|| id.to_ascii_lowercase())
}

/// Original selected release proof. Never derive an ETag by querying a different source.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct OfferRecoveryHints {
    item: String,
    source: String,
    etag: String,
    duration_ticks: String,
}
impl OfferRecoveryHints {
    pub fn from_selected(item: &str, selected: Option<&str>, source: Option<&swiftly_model::MediaSource>) -> Option<Self> {
        let source = source?;
        let selected = exact_id(selected?)?;
        if exact_id(source.id.as_deref()?)? != selected { return None; }
        let etag = source.etag.as_deref()?;
        if etag.len() != 32 || !etag.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
        let duration = source.run_time_ticks.filter(|ticks| *ticks > 0)?;
        Some(Self { item: exact_id(item)?, source: selected, etag: etag.to_ascii_lowercase(),
            duration_ticks: duration.to_string() })
    }
}

/// One observed whole-second point of a single authorized selected release. Construction requires
/// explicit compatibility capability negotiation and the original immutable release proof.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneObservationTarget {
    hints: OfferRecoveryHints,
    second: u64,
}

impl SceneObservationTarget {
    pub fn from_current(info: XrayInfo, hints: &OfferRecoveryHints, item: &str, source: Option<&str>, seconds: f64) -> Option<Self> {
        let duration_ticks = hints.duration_ticks.parse::<u64>().ok()?;
        if !info.scene_first_preview() || exact_id(item)? != hints.item || exact_id(source?)? != hints.source
            || duration_ticks > 432_000_000_000 || !seconds.is_finite() || seconds < 0.0 || seconds >= 43_200.0
            || seconds >= duration_ticks as f64 / 1e7 {
            return None;
        }
        Some(Self { hints: hints.clone(), second: seconds.floor() as u64 })
    }

    pub fn second(&self) -> u64 { self.second }

    /// A late response is only valid in the exact currently displayed sampled second on this source.
    pub fn matches(&self, item: &str, source: Option<&str>, seconds: f64) -> bool {
        exact_id(item).as_deref() == Some(self.hints.item.as_str())
            && source.and_then(exact_id).as_deref() == Some(self.hints.source.as_str())
            && seconds.is_finite() && seconds >= 0.0
            && seconds.floor() == self.second as f64
    }

    fn query<'a>(&'a self, second: &'a str) -> [(&'static str, &'a str); 5] {
        [("homeserverXrayStatus", "1"), ("homeserverXrayItem", self.hints.item.as_str()),
         ("homeserverXrayRelease", self.hints.etag.as_str()), ("homeserverXrayDurationTicks", self.hints.duration_ticks.as_str()),
         ("homeserverXraySecond", second)]
    }

    /// No media fetch, no arbitrary source, and no automatic full scan. This endpoint may only
    /// attach a bounded preference to an already-running exact ordinary analysis job.
    pub async fn probe<T: HttpTransport>(&self, client: &JellyfinClient<T>) -> SceneObservationResult {
        if client.server_kind() != ServerKind::Jellyfin { return SceneObservationResult::Unavailable; }
        let second = self.second.to_string();
        match client.get_response_with_query(&format!("XRay/Scenes/{}", self.hints.source), &self.query(&second)).await {
            Ok(r) if r.status == 202 => SceneObservationResult::Pending,
            Ok(r) if r.status == 200 && r.body.len() <= 256 * 1024 => {
                let Ok(w) = serde_json::from_slice::<SceneObservationWire>(&r.body) else { return SceneObservationResult::Unavailable; };
                if w.schema != 1 || !w.preview || w.complete || !w.observed || w.second != self.second
                    || w.revision.len() != 64 || !w.revision.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) || w.people.len() > 4 {
                    return SceneObservationResult::Unavailable;
                }
                let mut identities = std::collections::HashSet::new();
                let mut people = Vec::new();
                for person in w.people {
                    if !person.valid() || !identities.insert((person.id.clone(), person.portrait.clone())) {
                        return SceneObservationResult::Unavailable;
                    }
                    people.push(ScenePerson { id: person.id, name: person.name, role: person.role,
                        portrait: person.portrait, credit_source: person.provider, guest_profile: person.guest_profile });
                }
                SceneObservationResult::Ready(SceneObservation { target: self.clone(), people })
            }
            _ => SceneObservationResult::Unavailable,
        }
    }

    /// The exact sampled release's opaque portrait. Never reinterpret the token as a native person id.
    pub async fn preview_portrait<T: HttpTransport>(&self, client: &JellyfinClient<T>, token: &str) -> Option<Vec<u8>> {
        if client.server_kind() != ServerKind::Jellyfin || token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let second = self.second.to_string();
        let response = client.get_response_with_query(
            &format!("XRay/Scenes/{}/Portraits/{}", self.hints.source, token.to_ascii_lowercase()),
            &self.query(&second),
        ).await.ok()?;
        (response.status == 200 && response.body.len() <= 512 * 1024).then_some(response.body)
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SceneObservationWire {
    schema: u32,
    preview: bool,
    complete: bool,
    observed: bool,
    second: u64,
    revision: String,
    people: Vec<ObservationPersonWire>,
}

// All five keys are explicit in schema 1, including genuinely unavailable nullable values.
fn observation_nullable<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Option::<String>::deserialize(d)
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ObservationPersonWire {
    #[serde(deserialize_with = "observation_nullable")]
    id: Option<String>,
    name: String,
    #[serde(deserialize_with = "observation_nullable")]
    role: Option<String>,
    #[serde(deserialize_with = "observation_nullable")]
    portrait: Option<String>,
    #[serde(deserialize_with = "observation_nullable")]
    provider: Option<String>,
    #[serde(default, deserialize_with = "optional_guest_profile")]
    guest_profile: Option<GuestProfileRef>,
}

impl ObservationPersonWire {
    fn valid(&self) -> bool {
        let id_valid = |id: &Option<String>| id.as_ref().is_none_or(|id| id.len() == 32 &&
            id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        !self.name.trim().is_empty() && self.name.chars().count() <= 200
            && self.role.as_ref().is_none_or(|r| r.chars().count() <= 200)
            && id_valid(&self.id) && id_valid(&self.portrait)
            && (self.id.is_some() || self.portrait.is_some())
            && self.provider.is_some() == self.portrait.is_some()
            && self.provider.as_deref().is_none_or(|p| matches!(p, "TMDB" | "TVmaze"))
    }
}

/// An abstaining empty People list is not evidence that nobody was on screen.
#[derive(Debug, Clone)]
pub struct SceneObservation {
    pub target: SceneObservationTarget,
    pub people: Vec<ScenePerson>,
}

#[derive(Debug)]
pub enum SceneObservationResult {
    Pending,
    Ready(SceneObservation),
    Unavailable,
}

/// Explicit external guest profile navigation. These identities never go to a native Items/PersonIds endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum GuestIdentity {
    Provider(u64),
    LegacyPortrait(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GuestProfileTarget {
    hints: OfferRecoveryHints,
    identity: GuestIdentity,
    second: Option<u64>,
    name: String,
    role: Option<String>,
}

fn guest_normalize(s: &str) -> String { s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase() }
fn guest_text(s: &str, cap: usize) -> bool {
    !s.trim().is_empty() && s.chars().count() <= cap && !s.chars().any(|c|c.is_control() || matches!(c,'<'|'>'))
}
fn guest_date(s: &str) -> bool {
    let b=s.as_bytes();
    if b.len()!=10 || b[4]!=b'-' || b[7]!=b'-' || !b.iter().enumerate().all(|(i,b)| i==4||i==7||b.is_ascii_digit()) {return false;}
    let Some(y)=s.get(0..4).and_then(|n|n.parse::<u32>().ok()) else{return false};
    let Some(m)=s.get(5..7).and_then(|n|n.parse::<u32>().ok()) else{return false};
    let Some(d)=s.get(8..10).and_then(|n|n.parse::<u32>().ok()) else{return false};
    let leap=y%4==0 && (y%100!=0 || y%400==0);
    let days=match m {1|3|5|7|8|10|12=>31,4|6|9|11=>30,2=>if leap{29}else{28},_=>0};
    y>0 && d>0 && d<=days
}

impl GuestProfileTarget {
    /// This is only constructed from an authenticated current cast, not from a name search or image URL.
    pub fn from_actor(info: XrayInfo, hints: &OfferRecoveryHints, item: &str, source: Option<&str>,
        person: &ScenePerson, observation: Option<&SceneObservationTarget>) -> Option<Self> {
        if !info.guest_profiles() || exact_id(item)? != hints.item || exact_id(source?)? != hints.source
            || !guest_text(&person.name,200) || person.role.as_ref().is_some_and(|r|r.chars().count()>200 || (!r.trim().is_empty() && !guest_text(r,200))) { return None; }
        let second = match observation {
            Some(target) if target.hints == *hints => Some(target.second),
            Some(_) => return None,
            None => None,
        };
        let identity= if let Some(profile)=person.guest_profile.as_ref().filter(|p|p.valid()) {
            GuestIdentity::Provider(profile.person_id)
        } else if info.guest_legacy_portrait() && person.role.as_ref().is_some_and(|r|guest_text(r,200)) {
            let token=person.portrait.as_deref()?;
            if token.len()!=32 || !token.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {return None;}
            GuestIdentity::LegacyPortrait(token.to_owned())
        } else {return None};
        Some(Self{hints:hints.clone(),identity,second,name:person.name.clone(),role:person.role.clone()})
    }

    /// Separate role cards remain separately tappable even when they belong to the same external person.
    pub fn action_key(&self) -> String {
        use std::hash::{Hash,Hasher};
        let mut role = std::collections::hash_map::DefaultHasher::new();
        guest_normalize(&self.name).hash(&mut role);
        self.role.as_deref().map(guest_normalize).hash(&mut role);
        format!("{}:{:016x}",self.retry_key(),role.finish())
    }

    pub fn retry_key(&self) -> String {
        match &self.identity {
            GuestIdentity::Provider(id)=>format!("provider:{id}"),
            GuestIdentity::LegacyPortrait(token)=>format!("portrait:{token}"),
        }
    }

    pub fn sampled_second(&self) -> Option<u64> { self.second }

    /// The current immutable cut still matches. A sampled guest additionally requires the same settled paused second.
    pub fn matches_current(&self,hints:Option<&OfferRecoveryHints>,item:&str,source:Option<&str>,paused_seconds:Option<f64>)->bool {
        hints==Some(&self.hints) && exact_id(item).as_deref()==Some(self.hints.item.as_str())
            && source.and_then(exact_id).as_deref()==Some(self.hints.source.as_str())
            && self.second.is_none_or(|s| paused_seconds.is_some_and(|t|t.is_finite() && t>=0.0 && t.floor()==s as f64))
    }

    /// Explicit actor-card click only. The only external identity resolution is on the authenticated,
    /// exact source-scoped compatibility endpoint; never a guessed provider name lookup.
    pub async fn fetch<T: HttpTransport>(&self, client:&JellyfinClient<T>) -> GuestProfileOutcome {
        if client.server_kind()!=ServerKind::Jellyfin {return GuestProfileOutcome::Unavailable{retry_after:None};}
        let second=self.second.map(|n|n.to_string());
        let mut query=vec![("homeserverXrayStatus","1"),("homeserverXrayItem",self.hints.item.as_str()),
            ("homeserverXrayRelease",self.hints.etag.as_str()),("homeserverXrayDurationTicks",self.hints.duration_ticks.as_str())];
        if let Some(s)=second.as_deref(){query.push(("homeserverXraySecond",s));}
        let path=match &self.identity {
            GuestIdentity::Provider(id)=>format!("XRay/GuestProfiles/{}/{id}",self.hints.source),
            GuestIdentity::LegacyPortrait(token)=>format!("XRay/GuestProfiles/{}/Portraits/{token}",self.hints.source),
        };
        let Ok(response)=client.get_response_with_query(&path,&query).await else{return GuestProfileOutcome::Unavailable{retry_after:None};};
        if response.status!=200 || response.body.len()>64*1024 {
            return GuestProfileOutcome::Unavailable{retry_after:response.header("Retry-After").and_then(|v|v.parse::<u64>().ok()).map(|s|s.clamp(1,300))};
        }
        let Ok(w)=serde_json::from_slice::<GuestProfileWire>(&response.body) else{return GuestProfileOutcome::Unavailable{retry_after:None};};
        if let Some(profile)=self.verified(w){GuestProfileOutcome::Ready(profile)}
        else {GuestProfileOutcome::Unavailable{retry_after:None}}
    }

    fn verified(&self,w:GuestProfileWire)->Option<GuestProfile>{
        let expected_role=self.role.as_deref().filter(|r|!r.trim().is_empty()).map(guest_normalize);
        let mut roles=w.current_roles.unwrap_or_default();
        if let Some(role)=w.current_role {if !roles.contains(&role){roles.push(role);}}
        let role_ok=expected_role.as_ref().is_none_or(|expected|roles.is_empty() || roles.iter().any(|r|guest_normalize(r)==*expected));
        let mut normalized_roles=std::collections::HashSet::new();
        if w.provider!="TVmaze" || !(1..=10_000_000_000).contains(&w.person_id)
            || matches!(&self.identity,GuestIdentity::Provider(id) if *id!=w.person_id)
            || !guest_text(&w.name,200) || guest_normalize(&w.name)!=guest_normalize(&self.name)
            || !role_ok || matches!(&self.identity,GuestIdentity::LegacyPortrait(_)) && roles.is_empty()
            || roles.len()>128 || roles.iter().any(|r|!guest_text(r,200) || !normalized_roles.insert(guest_normalize(r)))
            || w.birthday.as_deref().is_some_and(|d|!guest_date(d))
            || w.deathday.as_deref().is_some_and(|d|!guest_date(d))
            || w.country.as_deref().is_some_and(|name|!guest_text(name,100))
            || w.credit_scope!="TVmazeTelevisionCredits" || w.credits_complete || w.credits.len()>64 {
            return None;
        }
        let credits_available=match w.credits_status.as_str(){"Available"=>true,"Unavailable"=>false,_=>return None};
        if !credits_available && !w.credits.is_empty(){return None;}
        let mut ids=std::collections::HashSet::new();
        if w.credits.iter().any(|c| !(1..=10_000_000_000).contains(&c.show_id) || !ids.insert(c.show_id)
            || !guest_text(&c.name,200) || c.premiered.as_deref().is_some_and(|d|!guest_date(d))){return None;}
        Some(GuestProfile{name:w.name,birthday:w.birthday,deathday:w.deathday,country:w.country,roles,credits_available,
            credits:w.credits})
    }
}

#[derive(Deserialize)]
#[serde(rename_all="PascalCase")]
struct GuestProfileWire {
    provider:String, person_id:u64, name:String,
    birthday:Option<String>, deathday:Option<String>, country:Option<String>,
    current_role:Option<String>, current_roles:Option<Vec<String>>,
    credit_scope:String, credits_complete:bool, credits_status:String,
    credits:Vec<GuestCredit>,
}

#[derive(Debug,Clone,PartialEq,Eq,Deserialize)]
#[serde(rename_all="PascalCase")]
pub struct GuestCredit {
    pub show_id:u64,
    pub name:String,
    pub premiered:Option<String>,
}

/// Verified provider profile, with TV credits explicitly not a complete filmography.
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct GuestProfile {
    pub name:String,
    pub birthday:Option<String>,
    pub deathday:Option<String>,
    pub country:Option<String>,
    pub roles:Vec<String>,
    pub credits_available:bool,
    pub credits:Vec<GuestCredit>,
}

#[derive(Debug)]
pub enum GuestProfileOutcome { Ready(GuestProfile), Unavailable { retry_after:Option<u64> } }

/// A scan offer is bound to one exact selected media source, not merely the title ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FullScanOffer {
    source: String,
    limits: FullScanLimits,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullScanOutcome {
    NotConfirmed,
    Accepted,
    Busy,
    Refused,
    Unavailable,
    Uncertain,
}

impl FullScanOffer {
    pub fn new(info: XrayInfo, source: Option<&str>) -> Option<Self> {
        if !info.custom_status { return None; }
        let limits = info.full_scan?;
        if !(MIN_SCAN_BYTES..=MAX_SCAN_BYTES).contains(&limits.max_bytes)
            || !(1..=MAX_SCAN_SECONDS).contains(&limits.max_seconds) { return None; }
        let source = exact_id(source?)?;
        Some(Self { source, limits })
    }

    pub fn source(&self) -> &str { &self.source }
    pub fn limits(&self) -> FullScanLimits { self.limits }

    /// Defend against a stale confirmation after a title/source switch.
    pub fn matches_source(&self, current: Option<&str>) -> bool {
        current.and_then(exact_id).as_deref() == Some(self.source())
    }

    /// Never automatically retry a possibly accepted POST, and never pass URLs or credentials in its body.
    pub async fn submit<T: HttpTransport>(&self, client: &JellyfinClient<T>, confirmed: bool) -> FullScanOutcome {
        if !confirmed { return FullScanOutcome::NotConfirmed; }
        if client.server_kind() != ServerKind::Jellyfin { return FullScanOutcome::Unavailable; }
        let path = format!("XRay/Analyze/{}", self.source);
        let body = serde_json::json!({"Confirm":true,"MaxBytes":self.limits.max_bytes});
        match client.post_json_response(&path, &body).await {
            Ok(response) if response.status == 202 && response.body.len() <= 32 * 1024 => {
                #[derive(Deserialize)] #[serde(rename_all="PascalCase")]
                struct Receipt { state: String, max_bytes: u64 }
                match serde_json::from_slice::<Receipt>(&response.body) {
                    Ok(receipt) if matches!(receipt.state.as_str(), "Preparing" | "Queued" | "Running")
                        && (MIN_SCAN_BYTES..=self.limits.max_bytes).contains(&receipt.max_bytes) => FullScanOutcome::Accepted,
                    _ => FullScanOutcome::Uncertain,
                }
            }
            Ok(response) if response.status == 409 => FullScanOutcome::Busy,
            Ok(response) if matches!(response.status, 400 | 401 | 403) => FullScanOutcome::Refused,
            Ok(response) if matches!(response.status, 404 | 503) => FullScanOutcome::Unavailable,
            _ => FullScanOutcome::Uncertain,
        }
    }
}

/// A single playback session's incremental timeline status.
#[derive(Debug)]
pub enum SceneCastUpdate {
    /// An exact release has been accepted but has no timeline yet.
    Preparing,
    /// A valid initial or revised timeline, bound to the caller's exact selected release.
    Ready { cast: SceneCast, refreshing: bool },
    /// The same revision completed its background refresh (or polling ended).
    Refreshing(bool),
    /// No timeline was delivered during this attempt (unsupported, missing or expired).
    Unavailable,
}

/// Poll at most `attempts` times, only while a verified 202 or a valid versioned 200
/// signals work is in progress. A transient failure after that keeps the last valid
/// revision, and an unrecognized/no-plugin 404 never starts polling.
pub async fn poll_updates<P, Probe, W, Wait, Deliver>(
    attempts: usize,
    probe: P,
    wait: W,
    deliver: Deliver,
) where
    P: FnMut() -> Probe,
    Probe: std::future::Future<Output = SceneCastStatus>,
    W: FnMut() -> Wait,
    Wait: std::future::Future<Output = ()>,
    Deliver: FnMut(SceneCastUpdate),
{
    poll_updates_known(attempts, 0, probe, wait, deliver).await
}

/// A finite number of 404 retries is allowed only after authenticated Info explicitly
/// identified the compatibility server, since an adapter restart can lose its offer.
pub async fn poll_updates_known<P, Probe, W, Wait, Deliver>(
    attempts: usize, mut missing_retries: usize, mut probe: P, mut wait: W, mut deliver: Deliver,
) where
    P: FnMut() -> Probe,
    Probe: std::future::Future<Output = SceneCastStatus>,
    W: FnMut() -> Wait,
    Wait: std::future::Future<Output = ()>,
    Deliver: FnMut(SceneCastUpdate),
{
    let mut confirmed_pending = false;
    let mut had_ready = false;
    let mut revision = None::<String>;
    let mut refreshing = false;
    for attempt in 0..attempts {
        match probe().await {
            SceneCastStatus::Ready(cast) => {
                let next_revision = cast.revision().map(str::to_owned);
                let next_refreshing = cast.refreshing();
                if !had_ready || revision.is_none() || revision != next_revision {
                    deliver(SceneCastUpdate::Ready { cast, refreshing: next_refreshing });
                } else if refreshing != next_refreshing {
                    deliver(SceneCastUpdate::Refreshing(next_refreshing));
                }
                had_ready = true;
                revision = next_revision;
                refreshing = next_refreshing;
                if !refreshing {
                    return;
                }
                confirmed_pending = true;
            }
            SceneCastStatus::Pending => {
                if !confirmed_pending && !had_ready {
                    deliver(SceneCastUpdate::Preparing);
                }
                confirmed_pending = true;
            }
            SceneCastStatus::Retryable if confirmed_pending => {}
            SceneCastStatus::NotFound if missing_retries > 0 => {
                missing_retries -= 1;
                // A 404 does not mean the server accepted a job. Show unavailable, not preparing.
                if !had_ready { confirmed_pending = false; deliver(SceneCastUpdate::Unavailable); }
            }
            _ => break,
        }
        if attempt + 1 < attempts {
            wait().await;
        }
    }
    if had_ready {
        if refreshing {
            deliver(SceneCastUpdate::Refreshing(false));
        }
    } else {
        deliver(SceneCastUpdate::Unavailable);
    }
}

/// Convenience for one eventual cast. The incremental player uses `poll_updates`.
pub async fn poll_pending<P, Probe, W, Wait>(
    attempts: usize,
    probe: P,
    wait: W,
) -> Option<SceneCast>
where
    P: FnMut() -> Probe,
    Probe: std::future::Future<Output = SceneCastStatus>,
    W: FnMut() -> Wait,
    Wait: std::future::Future<Output = ()>,
{
    let mut last = None;
    poll_updates(attempts, probe, wait, |update| {
        if let SceneCastUpdate::Ready { cast, .. } = update { last = Some(cast); }
    }).await;
    last
}

impl ScenePerson {
    /// A title credit is not a scene match; include only explicit actor or guest-star roles.
    pub fn from_title(person: swiftly_model::Person) -> Option<Self> {
        if !matches!(person.type_.as_deref(), Some("Actor" | "GuestStar"))
            || person.name.trim().is_empty()
        {
            return None;
        }
        Some(Self {
            id: (!person.id.is_empty()).then_some(person.id),
            name: person.name,
            role: person.role,
            portrait: None,
            credit_source: None,
            guest_profile: None,
        })
    }
}

impl SceneCast {
    /// All supplied credits, not necessarily appearing in any particular scene.
    pub fn people(&self) -> &[ScenePerson] { &self.people }

    /// Only a valid SHA-256-shaped opaque revision opts in to refreshing a 200.
    pub fn revision(&self) -> Option<&str> {
        self.revision.as_deref().filter(|id| id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    }

    /// Whether this ready response explicitly says it is still being refreshed.
    pub fn refreshing(&self) -> bool {
        self.refresh_pending && self.revision().is_some()
    }

    /// None means the server did not declare analysis quality; do not label it Full.
    pub fn preview(&self) -> Option<bool> { self.preview }

    /// Read only the selected file's timeline. A missing analysis or plugin is normal.
    pub async fn fetch<T: HttpTransport>(
        client: &JellyfinClient<T>,
        item_id: &str,
        source_id: Option<&str>,
    ) -> Option<Self> {
        match Self::probe(client, item_id, source_id).await {
            SceneCastStatus::Ready(cast) => Some(cast),
            _ => None,
        }
    }

    /// Distinguishes a queued release from a server with no X-Ray support.
    pub async fn probe<T: HttpTransport>(
        client: &JellyfinClient<T>,
        item_id: &str,
        source_id: Option<&str>,
    ) -> SceneCastStatus {
        Self::probe_with_status(client, item_id, source_id, false).await
    }

    /// The custom status query is sent only after the trusted adapter's Info confirms support.
    /// Stock or older servers retain plain GET and their existing 200 schema.
    pub async fn probe_with_status<T: HttpTransport>(
        client: &JellyfinClient<T>,
        item_id: &str,
        source_id: Option<&str>,
        custom_status: bool,
    ) -> SceneCastStatus {
        Self::probe_negotiated(client, item_id, source_id, custom_status, None, false).await
    }

    /// The optional hints are exact original release metadata, sent once only on a
    /// server whose authenticated Info explicitly offers metadata-only recovery.
    pub async fn probe_negotiated<T: HttpTransport>(
        client: &JellyfinClient<T>, item_id: &str, source_id: Option<&str>,
        custom_status: bool, hints: Option<&OfferRecoveryHints>, permit_reoffer: bool,
    ) -> SceneCastStatus {
        if client.server_kind() != ServerKind::Jellyfin {
            return SceneCastStatus::Missing;
        }
        let Some(id) = exact_id(source_id.unwrap_or(item_id)) else {
            return SceneCastStatus::Missing;
        };
        let mut query = Vec::new();
        if custom_status {
            query.push(("homeserverXrayStatus","1"));
            if let Some(hints) = hints {
                // A retained proof from a different source/title must never degrade to a source-only request.
                if hints.source != id || exact_id(item_id).as_deref() != Some(hints.item.as_str()) {
                    return SceneCastStatus::Missing;
                }
                if !permit_reoffer { query.push(("homeserverXrayNoReoffer","1")); }
                query.extend([("homeserverXrayItem", hints.item.as_str()),
                    ("homeserverXrayRelease", hints.etag.as_str()),
                    ("homeserverXrayDurationTicks", hints.duration_ticks.as_str())]);
            }
        }
        match client.get_response_with_query(&format!("XRay/Items/{id}"), &query).await {
            Ok(response) if response.status == 202 => SceneCastStatus::Pending,
            Ok(response) if response.status == 404 => SceneCastStatus::NotFound,
            Ok(response) if response.status == 200 && response.body.len() <= 2 * 1024 * 1024 => {
                serde_json::from_slice(&response.body)
                    .map(SceneCastStatus::Ready)
                    .unwrap_or(SceneCastStatus::Missing)
            }
            Ok(response) if matches!(response.status, 408 | 429 | 500..=599) => {
                SceneCastStatus::Retryable
            }
            Err(_) => SceneCastStatus::Retryable,
            _ => SceneCastStatus::Missing,
        }
    }

    /// The current cast, in the order returned by the plugin. Ignore unknown person indices.
    pub fn current(&self, seconds: f64) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.current_people(seconds)
            .map(|person| (person.name.as_str(), person.role.as_deref()))
    }

    fn scene_at(&self, seconds: f64) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.start <= seconds && seconds < s.end)
    }

    /// The exact interval for a verified scene, never extended over a seek or another scene.
    pub fn current_bounds(&self, seconds: f64) -> Option<(f64, f64)> {
        self.scene_at(seconds).map(|s| (s.start, s.end))
    }

    /// Actor and portrait information for the current scene.
    pub fn current_people(&self, seconds: f64) -> impl Iterator<Item = &ScenePerson> {
        self.scene_at(seconds)
            .into_iter()
            .flat_map(|s| s.people.iter())
            .filter_map(|&i| self.people.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::SceneCast;

    #[test]
    fn info_requires_trusted_marker_enabled_feature_and_bounded_budget() {
        use super::{FullScanOffer, XrayInfo, MAX_SCAN_BYTES};
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let fetch = |body: &str| {
            let client=JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,body),
                "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
            let info=futures_executor::block_on(XrayInfo::fetch(&client));
            assert_eq!(client.transport().last_request().unwrap().url.query(),Some("homeserverXrayStatus=1"));
            info
        };
        let stock=fetch(r#"{"Version":"1.0.0","Capabilities":{"FullAnalysis":true,"MaxBytes":123456789,"MaxSeconds":3600}}"#);
        assert_eq!(stock,XrayInfo::default());
        let disabled=fetch(r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"FullAnalysis":false}}"#);
        assert!(disabled.custom_status && disabled.full_scan.is_none());
        let incomplete=fetch(r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"FullAnalysis":true,"MaxBytes":8589934592}}"#);
        assert!(incomplete.full_scan.is_none());
        let oversize=fetch(r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"FullAnalysis":true,"MaxBytes":99999999999,"MaxSeconds":3600}}"#);
        let valid=FullScanOffer::new(oversize,Some("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")).unwrap();
        assert_eq!(valid.limits().max_bytes,MAX_SCAN_BYTES);
        assert_eq!(valid.limits().max_seconds,3600);
        assert_eq!(valid.source(),"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        assert!(valid.matches_source(Some("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa")));
        assert!(!valid.matches_source(Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")));
        assert!(FullScanOffer::new(oversize,None).is_none());
        assert!(FullScanOffer::new(oversize,Some("https://not-a-source")).is_none());
        assert!(FullScanOffer::new(oversize,Some("aaaa-aaaaaaaa-aaaa-aaaa-aaaaaaaaaaaa")).is_none());
    }

    #[test]
    fn full_scan_posts_only_after_confirmation_to_exact_source_and_cap() {
        use super::{FullScanLimits,FullScanOffer,FullScanOutcome,XrayInfo};
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::{MockTransport,Method};
        let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let path="/XRay/Analyze/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let info=XrayInfo{custom_status:true, timeline:true, offer_recovery:false, scene_first_preview:false, guest_profiles:false, guest_profiles_legacy_portrait:false, full_scan:Some(FullScanLimits{max_bytes:1073741824,max_seconds:3600})};
        let offer=FullScanOffer::new(info,Some(source)).unwrap();
        let client=JellyfinClient::new(MockTransport::new().route_method(Method::Post,path,202,
            r#"{"State":"Queued","MaxBytes":1073741824,"BytesUsed":0,"SourceBytes":100}"#),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        assert_eq!(futures_executor::block_on(offer.submit(&client,false)),FullScanOutcome::NotConfirmed);
        assert!(client.transport().requests().is_empty());
        assert_eq!(futures_executor::block_on(offer.submit(&client,true)),FullScanOutcome::Accepted);
        let requests=client.transport().requests();
        assert_eq!(requests.len(),1);
        assert_eq!(requests[0].method,Method::Post);
        assert_eq!(requests[0].url.path(),path);
        assert_eq!(serde_json::from_slice::<serde_json::Value>(requests[0].body.as_ref().unwrap()).unwrap(),
            serde_json::json!({"Confirm":true,"MaxBytes":1073741824}));
    }

    #[test]
    fn custom_pending_query_is_typed_and_stock_get_stays_plain() {
        use super::SceneCastStatus;
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let client=JellyfinClient::new(MockTransport::new().route(
            "/XRay/Items/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",202,""),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        assert!(matches!(futures_executor::block_on(SceneCast::probe_with_status(&client,source,Some(source),true)),SceneCastStatus::Pending));
        let req=client.transport().last_request().unwrap();
        assert_eq!(req.url.query(),Some("homeserverXrayStatus=1"));

        let client=JellyfinClient::new(MockTransport::new().route(
            "/XRay/Items/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",200,r#"{"People":[],"Scenes":[]}"#),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        assert!(futures_executor::block_on(SceneCast::fetch(&client,source,Some(source))).is_some());
        assert!(client.transport().last_request().unwrap().url.query().is_none());
    }

    #[test]
    fn known_missing_offer_retries_are_bounded_without_claiming_pending() {
        use super::{poll_updates_known, SceneCastStatus, SceneCastUpdate};
        let mut probes=0;
        let mut events=Vec::new();
        futures_executor::block_on(poll_updates_known(480,3,||
            { probes+=1; std::future::ready(SceneCastStatus::NotFound) },
            || std::future::ready(()), |event| events.push(event)));
        assert_eq!(probes,4);
        assert!(events.iter().all(|event| matches!(event,SceneCastUpdate::Unavailable)));
        let mut probes=0;
        futures_executor::block_on(poll_updates_known(480,0,||
            { probes+=1; std::future::ready(SceneCastStatus::NotFound) },
            || std::future::ready(()), |_| {}));
        assert_eq!(probes,1);
    }

    #[test]
    fn scene_first_exact_capability_and_one_second_response_are_mandatory() {
        use super::{OfferRecoveryHints, SceneObservationResult, SceneObservationTarget, XrayInfo};
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;
        let item = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":200000000
        })).unwrap();
        let hints = OfferRecoveryHints::from_selected(item, Some(source), Some(&model)).unwrap();
        let excessive: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source, "ETag":"cccccccccccccccccccccccccccccccc", "RunTimeTicks":432000000001_u64
        })).unwrap();
        let excessive = OfferRecoveryHints::from_selected(item,Some(source),Some(&excessive)).unwrap();
        let info_body = r#"{"Implementation":"Homeserver X-Ray preview compatibility",
            "Capabilities":{"Timeline":true,"OfferRecovery":true,"SceneFirstPreview":true,"SceneSampleSeconds":1}}"#;
        assert!(SceneObservationTarget::from_current(XrayInfo::default(), &hints, item, Some(source), 4.5).is_none());
        let client = JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,info_body)
            .route("/XRay/Scenes/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",200,
            r#"{"Schema":1,"Preview":true,"Complete":false,"Observed":true,"Second":4,"People":[{"Id":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee","Name":"Verified actor","Role":null,"Portrait":null,"Provider":null}],"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#)
            .route("/XRay/Scenes/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/Portraits/dddddddddddddddddddddddddddddddd",200,"img"),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        let info = futures_executor::block_on(XrayInfo::fetch(&client));
        assert!(info.scene_first_preview());
        assert!(SceneObservationTarget::from_current(info,&excessive,item,Some(source),4.0).is_none());
        assert!(SceneObservationTarget::from_current(info,&hints,source,Some(source),4.0).is_none());
        assert!(SceneObservationTarget::from_current(info,&hints,item,Some(item),4.0).is_none());
        assert!(SceneObservationTarget::from_current(info,&hints,item,Some(source),20.0).is_none());
        let probe = SceneObservationTarget::from_current(info,&hints,item,Some(source),4.5).unwrap();
        let SceneObservationResult::Ready(obs) = futures_executor::block_on(probe.probe(&client)) else {panic!("actual observation")};
        assert_eq!(obs.people.len(),1);
        assert!(obs.target.matches(item,Some(source),4.999));
        assert!(!obs.target.matches(item,Some(source),5.0));
        let request = client.transport().last_request().unwrap();
        let params: std::collections::HashMap<_,_> = request.url.query_pairs().into_owned().collect();
        assert_eq!(params.get("homeserverXraySecond").map(String::as_str),Some("4"));
        assert_eq!(params.get("homeserverXrayRelease").map(String::as_str),Some("cccccccccccccccccccccccccccccccc"));
        assert!(futures_executor::block_on(probe.preview_portrait(&client,"dddddddddddddddddddddddddddddddd")).is_some());
        let portrait = client.transport().last_request().unwrap();
        assert!(portrait.url.path().contains("/Scenes/"));
        assert_eq!(portrait.url.query(),request.url.query());
        let wrong = SceneObservationTarget::from_current(info,&hints,item,Some(source),5.0).unwrap();
        assert!(matches!(futures_executor::block_on(wrong.probe(&client)),SceneObservationResult::Unavailable));
    }

    #[test]
    fn scene_first_unknown_and_abstaining_observation_never_claim_actors() {
        use super::{OfferRecoveryHints, SceneObservationResult, SceneObservationTarget, XrayInfo};
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;
        let item = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":200000000
        })).unwrap();
        let hints = OfferRecoveryHints::from_selected(item, Some(source), Some(&model)).unwrap();
        for (sample_seconds, expected) in [(None, false),(Some(2), false),(Some(1),true)] {
            let info = serde_json::json!({"Implementation":"Homeserver X-Ray preview compatibility",
                "Capabilities":{"Timeline":true,"SceneFirstPreview":true,"SceneSampleSeconds":sample_seconds}}).to_string();
            let client = JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,&info),
                "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
            let got = futures_executor::block_on(XrayInfo::fetch(&client));
            assert_eq!(got.scene_first_preview(),expected);
            assert_eq!(SceneObservationTarget::from_current(got,&hints,item,Some(source),4.0).is_some(),expected);
            assert_eq!(client.transport().requests().len(),1);
        }
        let info_body = r#"{"Implementation":"Homeserver X-Ray preview compatibility",
            "Capabilities":{"Timeline":true,"SceneFirstPreview":true,"SceneSampleSeconds":1}}"#;
        for (status,body,wanted) in [
            (202,"","pending"),
            (404,"","none"),
            (429,"","none"),
            (200,r#"{"Schema":1,"Preview":true,"Complete":false,"Observed":false,"Second":4,"People":[],"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#,"none"),
            (200,r#"{"Schema":1,"Preview":true,"Complete":true,"Observed":true,"Second":4,"People":[],"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#,"none"),
            (200,r#"{"Schema":1,"Preview":true,"Complete":false,"Observed":true,"Second":4,"People":[],"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}"#,"abstain"),
        ] {
            let client = JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,info_body)
                .route("/XRay/Scenes/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",status,body),
                "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
            let info = futures_executor::block_on(XrayInfo::fetch(&client));
            let probe = SceneObservationTarget::from_current(info,&hints,item,Some(source),4.0).unwrap();
            let got = match futures_executor::block_on(probe.probe(&client)) {
                SceneObservationResult::Pending => "pending",
                SceneObservationResult::Unavailable => "none",
                SceneObservationResult::Ready(obs) if obs.people.is_empty() => "abstain",
                _ => "bad",
            };
            assert_eq!(got,wanted);
        }
    }

    #[test]
    fn scene_first_rejects_malformed_and_duplicate_actor_bindings() {
        use super::{OfferRecoveryHints, SceneObservationResult, SceneObservationTarget, XrayInfo};
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;
        let item = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":200000000
        })).unwrap();
        let hints = OfferRecoveryHints::from_selected(item, Some(source), Some(&model)).unwrap();
        let actor = serde_json::json!({"Id":null,"Name":"Actor","Role":"Guest","Portrait":"dddddddddddddddddddddddddddddddd","Provider":"TVmaze"});
        let mut missing_provider = actor.clone(); missing_provider.as_object_mut().unwrap().remove("Provider");
        let mut no_identity = actor.clone(); no_identity["Portrait"] = serde_json::Value::Null;
        no_identity["Provider"] = serde_json::Value::Null;
        let mut bad_provider = actor.clone(); bad_provider["Provider"] = "External".into();
        let mut portrait_without_provider = actor.clone(); portrait_without_provider["Provider"] = serde_json::Value::Null;
        let mut bad_id = actor.clone(); bad_id["Id"] = "../not-an-id".into();
        let mut bad_name = actor.clone(); bad_name["Name"] = " ".into();
        for people in [vec![missing_provider],vec![no_identity],vec![bad_provider],vec![portrait_without_provider],vec![bad_id],vec![bad_name],
            vec![actor.clone(),actor.clone()],vec![actor.clone();5]] {
            let body = serde_json::json!({"Schema":1,"Preview":true,"Complete":false,"Observed":true,
                "Second":4,"People":people,"Revision":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}).to_string();
            let c = JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,
                r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"Timeline":true,"SceneFirstPreview":true,"SceneSampleSeconds":1}}"#)
                .route("/XRay/Scenes/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",200,&body),
                "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
            let info = futures_executor::block_on(XrayInfo::fetch(&c));
            let target = SceneObservationTarget::from_current(info,&hints,item,Some(source),4.0).unwrap();
            assert!(matches!(futures_executor::block_on(target.probe(&c)),SceneObservationResult::Unavailable));
        }
    }

    #[test]
    fn xray_guest_explicit_provider_or_legacy_portrait_never_uses_native_ids() {
        use super::*;
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let item="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"; let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model:swiftly_model::MediaSource=serde_json::from_value(serde_json::json!({"Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":200000000})).unwrap();
        let hints=OfferRecoveryHints::from_selected(item,Some(source),Some(&model)).unwrap();
        let native:ScenePerson=serde_json::from_str(r#"{"Name":"Guest Actor","Role":"Role","Id":"dddddddddddddddddddddddddddddddd"}"#).unwrap();
        let legacy:ScenePerson=serde_json::from_str(r#"{"Name":"Guest Actor","Role":"Role","Portrait":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#).unwrap();
        let numeric:ScenePerson=serde_json::from_str(r#"{"Name":"Guest Actor","Role":"Role","GuestProfile":{"Provider":"TVmaze","PersonId":123}}"#).unwrap();
        let good=r#"{"Provider":"TVmaze","PersonId":123,"Name":"Guest Actor","Birthday":"1970-12-01","Country":"UK",
            "CurrentRole":"Role","CreditScope":"TVmazeTelevisionCredits","CreditsComplete":false,
            "CreditsStatus":"Available","Credits":[{"ShowId":10,"Name":"Television Show","Premiered":"2020-01-02"}]}"#;
        let info=r#"{"Implementation":"Homeserver X-Ray preview compatibility",
            "Capabilities":{"Timeline":true,"GuestProfiles":true,"GuestProfilesLegacyPortrait":true,"SceneFirstPreview":true,"SceneSampleSeconds":1}}"#;
        let c=JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,info)
            .route("/XRay/GuestProfiles/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/123",200,good)
            .route("/XRay/GuestProfiles/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/Portraits/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",200,good),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        let got=futures_executor::block_on(XrayInfo::fetch(&c));
        assert!(got.guest_profiles() && got.guest_legacy_portrait());
        assert!(GuestProfileTarget::from_actor(got,&hints,item,Some(source),&native,None).is_none());
        assert!(GuestProfileTarget::from_actor(XrayInfo::default(),&hints,item,Some(source),&numeric,None).is_none());
        assert!(GuestProfileTarget::from_actor(got,&hints,item,Some(item),&numeric,None).is_none());
        let n=GuestProfileTarget::from_actor(got,&hints,item,Some(source),&numeric,None).unwrap();
        let mut other_role=numeric.clone(); other_role.role=Some("Another role".into());
        let other_role=GuestProfileTarget::from_actor(got,&hints,item,Some(source),&other_role,None).unwrap();
        assert_ne!(n.action_key(),other_role.action_key(),"actor with two roles has two distinct card actions");
        assert_eq!(n.retry_key(),other_role.retry_key(),"provider throttling still shares the identity");
        let mut unsanitized=numeric.clone();unsanitized.name="Guest <Actor>".into();
        assert!(GuestProfileTarget::from_actor(got,&hints,item,Some(source),&unsanitized,None).is_none());
        let GuestProfileOutcome::Ready(profile)=futures_executor::block_on(n.fetch(&c)) else {panic!("verified guest");};
        assert_eq!(profile.credits[0].name,"Television Show");
        assert!(profile.credits_available);
        assert!(c.transport().last_request().unwrap().url.path().ends_with("/123"));
        let observation=SceneObservationTarget::from_current(got,&hints,item,Some(source),4.0).unwrap();
        let legacy=GuestProfileTarget::from_actor(got,&hints,item,Some(source),&legacy,Some(&observation)).unwrap();
        assert!(legacy.matches_current(Some(&hints),item,Some(source),Some(4.999)));
        assert!(!legacy.matches_current(Some(&hints),item,Some(source),Some(5.0)));
        assert!(matches!(futures_executor::block_on(legacy.fetch(&c)),GuestProfileOutcome::Ready(_)));
        let request=c.transport().last_request().unwrap();
        assert!(request.url.path().ends_with("/Portraits/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"));
        let q:std::collections::HashMap<_,_>=request.url.query_pairs().into_owned().collect();
        assert_eq!(q.get("homeserverXraySecond").map(String::as_str),Some("4"));
        assert_eq!(q.get("homeserverXrayRelease").map(String::as_str),Some("cccccccccccccccccccccccccccccccc"));
        assert_eq!(c.transport().requests().len(),3,"no hover, metadata, or native library request");
    }

    #[test]
    fn xray_guest_refuses_wrong_person_wrong_credit_scope_and_ambiguous_legacy_role() {
        use super::*;
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let item="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"; let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model:swiftly_model::MediaSource=serde_json::from_value(serde_json::json!({"Id":source,"ETag":"cccccccccccccccccccccccccccccccc","RunTimeTicks":200000000})).unwrap();
        let hints=OfferRecoveryHints::from_selected(item,Some(source),Some(&model)).unwrap();
        let guest:ScenePerson=serde_json::from_str(r#"{"Name":"Guest Actor","Role":"Role","Portrait":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#).unwrap();
        let info=r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"Timeline":true,"GuestProfiles":true,"GuestProfilesLegacyPortrait":true}}"#;
        let good=serde_json::json!({"Provider":"TVmaze","PersonId":123,"Name":"Guest Actor","CurrentRole":"Role",
            "CreditScope":"TVmazeTelevisionCredits","CreditsComplete":false,"CreditsStatus":"Unavailable","Credits":[]});
        for (field,bad) in [("Name","Wrong actor".into()),("CreditScope","AllMovies".into()),
            ("CurrentRole","Wrong role".into()),("CreditsComplete",true.into()),("Birthday","not a date".into()),
            ("CreditsStatus","Unknown".into()),("PersonId",0.into())] {
            let mut body=good.clone();body[field]=bad;
            let c=JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,info)
                .route("/XRay/GuestProfiles/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/Portraits/eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",200,&body.to_string()),
                "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
            let got=futures_executor::block_on(XrayInfo::fetch(&c));
            let t=GuestProfileTarget::from_actor(got,&hints,item,Some(source),&guest,None).unwrap();
            assert!(matches!(futures_executor::block_on(t.fetch(&c)),GuestProfileOutcome::Unavailable{..}));
        }
    }

    #[test]
    fn exact_offer_recovery_hints_never_use_another_cut_or_stock_query() {
        use super::{OfferRecoveryHints, SceneCastStatus, XrayInfo};
        use swiftly_jellyfin::{ClientConfig,JellyfinClient};
        use swiftly_net::MockTransport;
        let item="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";let source="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let model: swiftly_model::MediaSource = serde_json::from_value(serde_json::json!({
            "Id":source,"ETag":"CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC","RunTimeTicks":123
        })).unwrap();
        assert!(OfferRecoveryHints::from_selected(item,Some(item),Some(&model)).is_none());
        assert!(OfferRecoveryHints::from_selected(item,Some(source),None).is_none());
        let hints=OfferRecoveryHints::from_selected(item,Some(source),Some(&model)).unwrap();
        let client=JellyfinClient::new(MockTransport::new().route("/XRay/Info",200,
            r#"{"Implementation":"Homeserver X-Ray preview compatibility","Capabilities":{"Timeline":true,"OfferRecovery":true}}"#)
            .route("/XRay/Items/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",404,""),
            "https://tv.example.de",ClientConfig::new("device","Test","1")).unwrap();
        let info=futures_executor::block_on(XrayInfo::fetch(&client));
        assert!(info.timeline_supported() && info.offer_recovery());
        assert!(matches!(futures_executor::block_on(SceneCast::probe_negotiated(&client,item,Some(source),true,Some(&hints),true)),SceneCastStatus::NotFound));
        let req=client.transport().last_request().unwrap();
        let params: std::collections::HashMap<_,_>=req.url.query_pairs().into_owned().collect();
        assert_eq!(params.get("homeserverXrayItem").map(String::as_str),Some(item));
        assert_eq!(params.get("homeserverXrayRelease").map(String::as_str),Some("cccccccccccccccccccccccccccccccc"));
        assert_eq!(params.get("homeserverXrayDurationTicks").map(String::as_str),Some("123"));
        let _=futures_executor::block_on(SceneCast::probe_negotiated(&client,item,Some(source),false,Some(&hints),false));
        assert!(client.transport().last_request().unwrap().url.query().is_none());
        let count=client.transport().requests().len();
        assert!(matches!(futures_executor::block_on(SceneCast::probe_negotiated(&client,source,Some(source),true,Some(&hints),true)),SceneCastStatus::Missing));
        assert_eq!(client.transport().requests().len(),count,"mismatched proof must not issue an unconstrained lookup");
        let _=futures_executor::block_on(SceneCast::probe_negotiated(&client,item,Some(source),true,Some(&hints),false));
        let next=client.transport().last_request().unwrap();
        let exact: std::collections::HashMap<_,_>=next.url.query_pairs().into_owned().collect();
        assert_eq!(exact.get("homeserverXrayNoReoffer").map(String::as_str),Some("1"));
        assert_eq!(exact.get("homeserverXrayRelease"),params.get("homeserverXrayRelease"));
        assert_eq!(exact.get("homeserverXrayDurationTicks"),params.get("homeserverXrayDurationTicks"));
    }

    #[test]
    fn missing_selected_version_does_not_show_another_cuts_cast() {
        use futures_executor::block_on;
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;

        let title = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
        let path = "/XRay/Items/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let transport = MockTransport::new().route(path, 404, "").route(
            &format!("/XRay/Items/{title}"),
            200,
            r#"{"People":[],"Scenes":[]}"#,
        );
        let client = JellyfinClient::new(
            transport,
            "https://tv.example.de",
            ClientConfig::new("device", "Test", "1.0"),
        )
        .unwrap();
        assert!(block_on(SceneCast::fetch(&client, title, Some(source))).is_none());
        let request = client
            .transport()
            .last_request()
            .expect("selected version requested");
        assert_eq!(request.url.path(), path);
    }

    #[test]
    fn queued_release_is_retried_until_ready_but_404_is_not() {
        use super::poll_pending;
        use futures_executor::block_on;
        use swiftly_jellyfin::{ClientConfig, JellyfinClient};
        use swiftly_net::MockTransport;

        let title = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let source = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let path = "/XRay/Items/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
        let transport = MockTransport::new()
            .route(path, 202, "")
            .route(path, 503, "")
            .route(path, 200, r#"{"People":[],"Scenes":[]}"#);
        let client = JellyfinClient::new(
            transport, "https://tv.example.de", ClientConfig::new("device", "Test", "1.0"),
        ).unwrap();
        assert!(block_on(poll_pending(
            5,
            || SceneCast::probe(&client, title, Some(source)),
            || async {},
        )).is_some());
        assert_eq!(client.transport().requests().len(), 3);

        let client = JellyfinClient::new(
            MockTransport::new().route(path, 404, ""),
            "https://tv.example.de", ClientConfig::new("device", "Test", "1.0"),
        ).unwrap();
        assert!(block_on(poll_pending(
            5,
            || SceneCast::probe(&client, title, Some(source)),
            || async {},
        )).is_none());
        assert_eq!(client.transport().requests().len(), 1);
    }

    #[test]
    fn uncertain_initial_response_does_not_poll_unrelated_servers() {
        use super::{poll_pending, SceneCastStatus};
        let probes = std::cell::Cell::new(0);
        assert!(futures_executor::block_on(poll_pending(
            3,
            || async { probes.set(probes.get() + 1); SceneCastStatus::Retryable },
            || async {},
        )).is_none());
        assert_eq!(probes.get(), 1);
    }

    #[test]
    fn permanently_pending_is_bounded() {
        use super::{poll_pending, SceneCastStatus};
        let probes = std::cell::Cell::new(0);
        let waits = std::cell::Cell::new(0);
        assert!(futures_executor::block_on(poll_pending(
            3,
            || async { probes.set(probes.get() + 1); SceneCastStatus::Pending },
            || async { waits.set(waits.get() + 1); },
        )).is_none());
        assert_eq!(probes.get(), 3);
        assert_eq!(waits.get(), 2);
    }

    #[test]
    fn explicit_pending_and_refresh_updates_preserve_the_old_revision() {
        use super::{poll_updates, SceneCastStatus, SceneCastUpdate};
        fn ready(name: &str, revision: char, refreshing: bool) -> SceneCastStatus {
            let revision = revision.to_string().repeat(64);
            SceneCastStatus::Ready(serde_json::from_value(serde_json::json!({
                "Revision":revision,"RefreshPending":refreshing,
                "People":[{"Name":name}],"Scenes":[{"Start":0,"End":10,"People":[0]}]
            })).unwrap())
        }
        let mut answers = [SceneCastStatus::Pending, ready("Old", 'a', true),
            SceneCastStatus::Retryable, ready("Ignored same revision", 'a', true),
            ready("New", 'b', false)].into_iter();
        let mut seen = Vec::new();
        futures_executor::block_on(poll_updates(10,
            || std::future::ready(answers.next().unwrap()), || async {}, |event| match event {
                SceneCastUpdate::Preparing => seen.push("preparing".to_owned()),
                SceneCastUpdate::Ready{cast,refreshing} => seen.push(format!("{}:{refreshing}",cast.people()[0].name)),
                SceneCastUpdate::Refreshing(on) => seen.push(format!("refresh:{on}")),
                SceneCastUpdate::Unavailable => seen.push("unavailable".to_owned()),
            }));
        assert_eq!(seen, ["preparing","Old:true","New:false"]);
    }

    #[test]
    fn ordinary_missing_never_prepares_and_ready_survives_refresh_failure() {
        use super::{poll_updates, SceneCastStatus, SceneCastUpdate};
        let mut events = Vec::new();
        let mut probes = 0;
        futures_executor::block_on(poll_updates(10, || {
            probes += 1; std::future::ready(SceneCastStatus::Missing)
        }, || async {}, |event| events.push(event)));
        assert_eq!(probes,1);
        assert!(matches!(events.as_slice(),[SceneCastUpdate::Unavailable]));
        let cast = serde_json::from_value(serde_json::json!({"Revision":"c".repeat(64),
            "RefreshPending":true,"People":[{"Name":"Old"}],"Scenes":[]})).unwrap();
        let mut answers = [SceneCastStatus::Ready(cast),SceneCastStatus::Missing].into_iter();
        let mut events = Vec::new();
        futures_executor::block_on(poll_updates(10, || std::future::ready(answers.next().unwrap()),
            || async {}, |event| events.push(event)));
        assert!(matches!(events.as_slice(),[SceneCastUpdate::Ready{refreshing:true,..},SceneCastUpdate::Refreshing(false)]));
    }

    #[test]
    fn title_credits_only_accept_actors_or_guest_stars() {
        let actor = |kind: &str| serde_json::from_value::<swiftly_model::Person>(serde_json::json!({
            "Id":"a","Name":"Person","Role":"Character","Type":kind
        })).unwrap();
        assert!(super::ScenePerson::from_title(actor("Actor")).is_some());
        assert!(super::ScenePerson::from_title(actor("GuestStar")).is_some());
        assert!(super::ScenePerson::from_title(actor("Director")).is_none());
    }

    #[test]
    fn accepts_optional_release_bound_guest_portraits_and_credits() {
        let cast: SceneCast = serde_json::from_str(r#"{
            "CreditSource":"TVmaze",
            "People":[{"Id":null,"Name":"Guest","Role":"Character",
                "Portrait":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}],
            "Scenes":[{"Start":0,"End":10,"People":[0]}]
        }"#).unwrap();
        let person = cast.current_people(1.0).next().unwrap();
        assert!(person.id.is_none());
        assert_eq!(person.portrait.as_deref(), Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"));
        assert_eq!(cast.credit_source.as_deref(), Some("TVmaze"));
    }

    #[test]
    fn looks_up_scene_after_seek_and_ignores_unknown_people() {
        let cast: SceneCast = serde_json::from_str(
            r#"{
            "People":[{"Name":"Actor","Role":"Character"},{"Name":"Guest"}],
            "Scenes":[{"Start":0,"End":10,"People":[0,99]},{"Start":12,"End":30,"People":[1]}]
        }"#,
        )
        .unwrap();
        assert_eq!(cast.current(16.0).collect::<Vec<_>>(), [("Guest", None)]);
        assert_eq!(
            cast.current(0.0).collect::<Vec<_>>(),
            [("Actor", Some("Character"))]
        );
        assert_eq!(cast.current(10.0).count(), 0);
        assert_eq!(cast.current(30.0).count(), 0);
    }
}
