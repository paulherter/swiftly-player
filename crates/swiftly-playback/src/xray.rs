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
    /// The endpoint or exact release is not available.
    Missing,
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
    mut probe: P,
    mut wait: W,
    mut deliver: Deliver,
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
        if client.server_kind() != ServerKind::Jellyfin {
            return SceneCastStatus::Missing;
        }
        let id: String = source_id
            .unwrap_or(item_id)
            .chars()
            .filter(|&c| c != '-')
            .collect();
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return SceneCastStatus::Missing;
        }
        match client.get_response(&format!("XRay/Items/{id}")).await {
            Ok(response) if response.status == 202 => SceneCastStatus::Pending,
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

    /// Actor and portrait information for the current scene.
    pub fn current_people(&self, seconds: f64) -> impl Iterator<Item = &ScenePerson> {
        self.scenes
            .iter()
            .find(|s| s.start <= seconds && seconds < s.end)
            .into_iter()
            .flat_map(|s| s.people.iter())
            .filter_map(|&i| self.people.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::SceneCast;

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
