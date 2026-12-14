//! `ImageAddress::server_image`: the complete address of a Live TV provider image.
#![allow(clippy::unwrap_used)]

use swiftly_images::{ImageAddress, ImageMetric, Url};
use swiftly_jellyfin::ServerKind;

fn address(kind: ServerKind, token: &str) -> ImageAddress {
    ImageAddress::new(
        Url::parse("https://media.example:8096/base").unwrap(),
        Some(token.to_string()),
        kind,
    )
}

#[test]
fn jellyfin_path_gets_base_tag_size_and_token() {
    let url = address(ServerKind::Jellyfin, "tok")
        .server_image(
            "Items/abc/Images/Primary",
            Some("t1"),
            ImageMetric::AtMostHigh(160),
        )
        .unwrap();
    assert_eq!(
        url.as_str(),
        "https://media.example:8096/base/Items/abc/Images/Primary?tag=t1&maxHeight=160&quality=90&ApiKey=tok"
    );
}

#[test]
fn plex_path_goes_through_the_scaler_with_the_plex_token() {
    let url = address(ServerKind::Plex, "ptok")
        .server_image(
            "/library/metadata/9/thumb/12",
            None,
            ImageMetric::AtMostHigh(160),
        )
        .unwrap();
    let text = url.as_str();
    assert!(
        text.starts_with("https://media.example:8096/base/photo/:/transcode?url="),
        "{text}"
    );
    assert!(text.contains("url=/library/metadata/9/thumb/12&"), "{text}");
    assert!(text.ends_with("X-Plex-Token=ptok"), "{text}");
}

#[test]
fn a_full_address_stays_as_it_is() {
    let url = address(ServerKind::Plex, "ptok")
        .server_image(
            "https://cdn.example/logo.png",
            None,
            ImageMetric::AtMostHigh(160),
        )
        .unwrap();
    assert_eq!(url.as_str(), "https://cdn.example/logo.png");
}

#[test]
fn no_token_means_no_token_in_the_query() {
    let a = ImageAddress::new(
        Url::parse("https://media.example").unwrap(),
        None,
        ServerKind::Jellyfin,
    );
    let url = a
        .server_image("Items/x/Images/Primary", None, ImageMetric::AtMostHigh(80))
        .unwrap();
    assert!(!url.as_str().contains("ApiKey"));
}
