//! The pictures a cold start must have ready before the first frame (roadmap SP-022).
//!
//! The rows of the last session come from the preview store ([`swiftly_library::home_store`]); what was
//! missing were their pictures: each tile asked for its picture after it was drawn. This picks, from the rails
//! the home page holds right now, the pictures of the rows the first screen shows, in the order the screen is
//! read, so a host loads them (from its disk cache) before it drops the launch screen.

use std::collections::HashSet;

use crate::parts::{ImageRef, Rail, RailKind};

/// The rows of the first screen, most important first.
const FIRST_SCREEN: [RailKind; 4] = [
    RailKind::ContinueWatching,
    RailKind::NextEpisode,
    RailKind::NewSeries,
    RailKind::NewArrivals,
];

/// The pictures of the first `per_rail` tiles of each first-screen row, rows in screen order, each address once.
pub fn launch_pictures(rails: &[Rail], per_rail: usize) -> Vec<ImageRef> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for kind in FIRST_SCREEN {
        for rail in rails.iter().filter(|r| r.kind == kind && !r.is_library()) {
            for image in rail
                .tiles
                .iter()
                .take(per_rail)
                .filter_map(|t| t.image.as_ref())
            {
                if seen.insert(image.address.clone()) {
                    out.push(image.clone());
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::{ImageKind, Tile, TileFacts};

    fn tile(id: &str, picture: Option<&str>) -> Tile {
        Tile {
            id: id.into(),
            row_key: id.into(),
            title: id.into(),
            subtitle: None,
            progress: None,
            image: picture.map(|a| ImageRef {
                address: a.into(),
                kind: ImageKind::Poster,
                wanted_width: 116,
                wanted_height: 174,
            }),
            badges: vec![],
            remaining: None,
            facts: TileFacts::default(),
        }
    }

    fn rail(id: &str, kind: RailKind, tiles: Vec<Tile>) -> Rail {
        Rail {
            id: id.into(),
            title_key: String::new(),
            title: id.into(),
            kind,
            count: tiles.len() as u32,
            ids: tiles.iter().map(|t| t.id.clone()).collect(),
            tiles,
        }
    }

    fn addresses(list: &[ImageRef]) -> Vec<&str> {
        list.iter().map(|i| i.address.as_str()).collect()
    }

    #[test]
    fn screen_order_not_page_order() {
        let rails = [
            rail(
                "genre:Drama",
                RailKind::Genre,
                vec![tile("g", Some("g.jpg"))],
            ),
            rail(
                "newSeries",
                RailKind::NewSeries,
                vec![tile("s", Some("s.jpg"))],
            ),
            rail(
                "continue",
                RailKind::ContinueWatching,
                vec![tile("c", Some("c.jpg"))],
            ),
            rail(
                "next",
                RailKind::NextEpisode,
                vec![tile("n", Some("n.jpg"))],
            ),
        ];
        assert_eq!(
            addresses(&launch_pictures(&rails, 5)),
            ["c.jpg", "n.jpg", "s.jpg"]
        );
    }

    #[test]
    fn limit_per_row_and_tiles_without_picture() {
        let rails = [rail(
            "continue",
            RailKind::ContinueWatching,
            vec![
                tile("a", Some("a.jpg")),
                tile("b", None),
                tile("c", Some("c.jpg")),
                tile("d", Some("d.jpg")),
            ],
        )];
        // The limit counts tiles (what is on screen), not pictures.
        assert_eq!(addresses(&launch_pictures(&rails, 3)), ["a.jpg", "c.jpg"]);
        assert!(launch_pictures(&rails, 0).is_empty());
    }

    #[test]
    fn same_picture_once_and_library_rows_left_out() {
        let rails = [
            rail(
                "continue",
                RailKind::ContinueWatching,
                vec![tile("a", Some("same.jpg"))],
            ),
            rail(
                "next",
                RailKind::NextEpisode,
                vec![tile("a2", Some("same.jpg"))],
            ),
            rail("library:x", RailKind::Genre, vec![tile("l", Some("l.jpg"))]),
        ];
        assert_eq!(addresses(&launch_pictures(&rails, 5)), ["same.jpg"]);
        assert!(launch_pictures(&[], 5).is_empty());
    }
}
