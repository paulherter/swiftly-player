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
}

#[derive(Debug, Deserialize)]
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
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Scene {
    start: f64,
    end: f64,
    people: Vec<usize>,
}

impl SceneCast {
    /// Read only the selected file's timeline. A missing analysis or plugin is normal.
    pub async fn fetch<T: HttpTransport>(
        client: &JellyfinClient<T>,
        item_id: &str,
        source_id: Option<&str>,
    ) -> Option<Self> {
        if client.server_kind() != ServerKind::Jellyfin {
            return None;
        }
        let id: String = source_id
            .unwrap_or(item_id)
            .chars()
            .filter(|&c| c != '-')
            .collect();
        if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        client.get_json(&format!("XRay/Items/{id}"), &[]).await.ok()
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
