//! u5-4: a subtitle search that finds nothing on a server that cannot say whether a provider is set up (every Emby
//! server; a Jellyfin whose `Plugins` call is refused) must not tell the user "no provider is set up".
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::clone_on_ref_ptr,
    dead_code
)]

use crate::common;

use std::sync::Arc;

use common::account;
use common::script::{GateSleeper, Script, host, wait_for};
use swiftly_jellyfin::ServerKind;
use swiftly_vm::{SubtitleSearchIntent, SubtitleSearchPhase, SubtitleSearchVm};

const NO_PROVIDER: &str = "Auf dem Server ist kein Untertitel-Anbieter eingerichtet.";

/// The search answers an empty list; `Plugins` answers `plugins` (`None`: refused).
fn server(plugins: Option<&'static str>) -> Arc<Script> {
    Script::new(move |r| {
        let path = r.url.path().to_owned();
        if path.contains("/RemoteSearch/Subtitles/") {
            return Some("[]".into());
        }
        if path.ends_with("/Plugins") {
            return plugins.map(Into::into);
        }
        Some("{}".into())
    })
}

fn answer(net: &Arc<Script>, kind: ServerKind) -> (SubtitleSearchPhase, Option<String>) {
    let gate = Arc::new(common::Gate::default());
    gate.open();
    let mut acc = account("TOKEN-A");
    acc.server_kind = kind;
    let vm = SubtitleSearchVm::new(
        net.clone(),
        host(),
        Arc::new(GateSleeper(gate)),
        &acc,
        "m1",
        "Deutsch",
    )
    .unwrap();
    vm.send(SubtitleSearchIntent::Search { language: None });
    wait_for("answer", || vm.part().phase != SubtitleSearchPhase::Loading);
    let part = vm.part();
    (part.phase, part.message.clone())
}

#[test]
fn emby_with_no_hits_does_not_claim_there_is_no_provider() {
    let net = server(Some("[]"));
    let (phase, message) = answer(&net, ServerKind::Emby);
    assert_ne!(
        (phase, message.as_deref()),
        (SubtitleSearchPhase::NoProvider, Some(NO_PROVIDER)),
        "Emby never tells whether a provider exists, the sentence is a guess"
    );
}

#[test]
fn a_refused_plugin_list_does_not_claim_there_is_no_provider() {
    let net = server(None);
    let (phase, message) = answer(&net, ServerKind::Jellyfin);
    assert_ne!(
        (phase, message.as_deref()),
        (SubtitleSearchPhase::NoProvider, Some(NO_PROVIDER)),
        "the plugin list was refused (no admin), the sentence is a guess"
    );
}
