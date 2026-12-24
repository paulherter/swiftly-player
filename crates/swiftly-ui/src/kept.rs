//! Pictures a page reads from its own files (the covers of the downloads), kept by name for as long as the services live.
//! The image page is never given back, so a screen that adds its pictures again on every visit fills it, and from then on
//! every new picture (and every new icon) stays away until the app starts again. Here a picture is added once, every screen
//! finds it again, and a full page reuses the room of a picture nobody draws any more.

use crate::cx::{ImageId, ImageStore};
use std::collections::HashMap;
use swiftly_render::Atlas;

/// Rows of the page these pictures leave free for icons that appear later.
pub const KEPT_LEAVES_ROWS: u32 = 256;

struct Kept {
    id: ImageId,
    size: (u32, u32),
    /// What the file was when it was read (the caller's number): another one asks for the new picture.
    stamp: u64,
    /// The build that drew it last.
    used: u64,
}

/// The pictures kept by name, see the module.
#[derive(Default)]
pub struct KeptPictures {
    by_name: HashMap<String, Kept>,
    build: u64,
}

impl KeptPictures {
    /// A build of the page starts: what it draws from now on is safe, what it does not ask for may lose its room.
    pub fn begin_build(&mut self) {
        self.build += 1;
    }

    /// The picture `name` as read with `stamp`; `None` when it was never read, has changed since or lost its room.
    pub fn get(&mut self, name: &str, stamp: u64) -> Option<ImageId> {
        let kept = self.by_name.get_mut(name).filter(|k| k.stamp == stamp)?;
        kept.used = self.build;
        Some(kept.id)
    }

    /// Keeps a `w x h` straight-alpha RGBA picture under `name`: in the room it had, else on the shelf kept for covers
    /// ([`ImageStore::keep_covers`]), else in new room, else in the room of
    /// the picture of the same size that was not drawn for the longest time. `None` when there is none of them.
    pub fn put(
        &mut self,
        images: &mut ImageStore,
        name: &str,
        stamp: u64,
        size: (u32, u32),
        rgba: &[u8],
    ) -> Option<ImageId> {
        let (w, h) = size;
        let own = self.by_name.get(name).filter(|k| k.size == size);
        // The rows a new picture takes from the page: none while it still fits the row the page is filling.
        let (x, _, row_h) = images.cursor();
        let rows = if x + w + 2 <= images.page.size().0 {
            (h + 2).saturating_sub(row_h)
        } else {
            h + 2
        };
        let id = if let Some(id) = own.map(|k| k.id) {
            images.replace(&id, w, h, rgba).then_some(id)?
        } else if let Some(id) = images.add_cover(w, h, rgba) {
            id
        } else if images.shelf_free() >= rows + KEPT_LEAVES_ROWS {
            images.add(w, h, rgba)?
        } else {
            let oldest = self
                .by_name
                .iter()
                .filter(|(_, k)| k.size == size && k.used < self.build)
                .min_by_key(|(_, k)| k.used)
                .map(|(n, _)| n.clone())?;
            let id = self.by_name.remove(&oldest)?.id;
            images.replace(&id, w, h, rgba).then_some(id)?
        };
        let used = self.build;
        self.by_name.insert(
            name.to_owned(),
            Kept {
                id,
                size,
                stamp,
                used,
            },
        );
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grey(w: u32, h: u32, v: u8) -> Vec<u8> {
        vec![v; (w * h * 4) as usize]
    }

    #[test]
    fn a_picture_is_added_once_and_a_new_file_takes_its_room() {
        let mut page = ImageStore::new(1024);
        let mut kept = KeptPictures::default();
        kept.begin_build();
        let a = kept.put(&mut page, "a", 1, (100, 150), &grey(100, 150, 9));
        let at = page.cursor();
        for _ in 0..50 {
            kept.begin_build();
            assert_eq!(kept.get("a", 1), a, "every visit finds the same picture");
        }
        assert_eq!(kept.get("a", 2), None, "the file changed: it is read again");
        assert_eq!(
            kept.put(&mut page, "a", 2, (100, 150), &grey(100, 150, 7)),
            a
        );
        assert_eq!(page.cursor(), at, "and takes no new room");
    }

    /// F-330: a page full of posters and icons, and a cover that arrives while others are on screen: every one stays.
    #[test]
    fn a_cover_that_arrives_on_a_full_page_takes_no_other_ones_room() {
        let mut page = ImageStore::with_size(1024, crate::cx::COVER_ROWS + 300);
        page.keep_covers();
        let block = grey(64, 64, 40);
        while page.add(64, 64, &block).is_some() {}
        let mut kept = KeptPictures::default();
        let (size, px) = ((142, 212), grey(142, 212, 9));
        kept.begin_build();
        let film = kept.put(&mut page, "film", 1, size, &px).expect("room");
        let other = kept.put(&mut page, "other", 1, size, &px).expect("room");
        kept.begin_build();
        let series = kept.put(&mut page, "series", 1, size, &px).expect("room");
        assert_eq!(kept.get("other", 1), Some(other));
        assert_eq!(kept.get("film", 1), Some(film), "the film keeps its cover");
        assert!(series != film && series != other);
        assert!(page.add(64, 64, &block).is_none(), "the rest is still full");
    }

    #[test]
    fn a_full_page_reuses_what_is_not_drawn_and_never_what_is() {
        let mut page = ImageStore::with_size(1024, KEPT_LEAVES_ROWS + 200);
        let mut kept = KeptPictures::default();
        let size = (500, 150);
        let px = grey(500, 150, 9);
        kept.begin_build();
        let a = kept.put(&mut page, "a", 1, size, &px).expect("room");
        assert!(kept.put(&mut page, "b", 1, size, &px).is_some());
        assert!(
            kept.put(&mut page, "c", 1, size, &px).is_none(),
            "both are drawn in this build"
        );
        kept.begin_build();
        assert!(kept.get("b", 1).is_some());
        assert_eq!(kept.put(&mut page, "c", 1, size, &px), Some(a));
        assert_eq!(kept.get("a", 1), None, "a lost its room");
        assert!(kept.get("b", 1).is_some());
        assert!(
            page.shelf_free() >= KEPT_LEAVES_ROWS,
            "the icons keep their rows"
        );
    }
}
