//! The player's episode stills keep a shelf of their own on the image page: a page the posters and icons filled up
//! still has room for every card of a ten-episode season, again for the next set, and never overlaps a picture.
#![allow(clippy::unwrap_used)]

use swiftly_ui::ImageStore;

const PAGE: u32 = 4096;

fn filled_page() -> ImageStore {
    let mut s = ImageStore::new(PAGE);
    s.keep_preview();
    let px = vec![200_u8; 300 * 450 * 4];
    while s.add(300, 450, &px).is_some() {}
    let small = vec![200_u8; 64 * 64 * 4];
    while s.add(64, 64, &small).is_some() {}
    s
}

fn rect(uv: [f32; 4]) -> [f32; 4] {
    uv.map(|v| v * PAGE as f32)
}

#[test]
fn a_full_page_still_has_room_for_ten_stills_and_then_ten_more() {
    let mut s = filled_page();
    assert!(
        s.reserve(360, 203).is_none(),
        "the shared shelf is full, as in a long session"
    );
    for round in 0..2 {
        s.reset_stills();
        let mut taken: Vec<[f32; 4]> = Vec::new();
        for i in 0..10 {
            // The running card is 1.25 x the others.
            let (w, h) = if i == 4 { (450, 254) } else { (360, 203) };
            let slot = s
                .reserve_still(w, h)
                .unwrap_or_else(|| panic!("round {round}: still {i} found no room"));
            let r = rect(slot.id.uv);
            for o in &taken {
                let apart = r[2] <= o[0] || o[2] <= r[0] || r[3] <= o[1] || o[3] <= r[1];
                assert!(apart, "still {i} overlaps another one: {r:?} {o:?}");
            }
            taken.push(r);
            let px = vec![9_u8; (w * h * 4) as usize];
            assert!(s.rewrite(&slot, w, h, &px));
        }
    }
}

/// F-336: a cell takes one picture after another, a smaller one without a rest of the one before; a larger one is refused.
#[test]
fn a_cell_shows_one_picture_after_another() {
    let mut s = filled_page();
    let slot = s.reserve_still(520, 293).unwrap();
    let px = |v: u8, w: u32, h: u32| vec![v; (w * h * 4) as usize];
    let full = s.fill(&slot, 520, 293, &px(9, 520, 293)).unwrap();
    assert_eq!(full, slot.id);
    let small = rect(s.fill(&slot, 320, 180, &px(7, 320, 180)).unwrap().uv);
    let cell = rect(slot.id.uv);
    assert_eq!((small[0], small[1]), (cell[0], cell[1]));
    assert!(
        (small[2] - small[0] - 320.0).abs() < 0.01 && (small[3] - small[1] - 180.0).abs() < 0.01
    );
    assert!(s.fill(&slot, 521, 293, &px(5, 521, 293)).is_none());
}

/// F-327: a season's cards fill the still shelf, and the next-episode card still gets its picture, in a place no card
/// and no preview uses.
#[test]
fn the_next_episode_card_has_room_beside_a_full_still_shelf() {
    let mut s = filled_page();
    let mut taken: Vec<[f32; 4]> = Vec::new();
    while let Some(slot) = s.reserve_still(650, 366) {
        taken.push(rect(slot.id.uv));
    }
    assert!(!taken.is_empty() && s.reserve_still(640, 360).is_none());
    taken.push(rect(s.reserve_preview(640, 360).unwrap().id.uv));
    let slot = s.reserve_card_still(640, 360).unwrap();
    let r = rect(slot.id.uv);
    for o in &taken {
        let apart = r[2] <= o[0] || o[2] <= r[0] || r[3] <= o[1] || o[3] <= r[1];
        assert!(
            apart,
            "the card's picture overlaps another one: {r:?} {o:?}"
        );
    }
    assert!(s.rewrite(&slot, 640, 360, &vec![9_u8; 640 * 360 * 4]));
    // A new set of cards does not take the place away.
    s.reset_stills();
    let next = s.reserve_still(650, 366).unwrap();
    let o = rect(next.id.uv);
    assert!(r[3] <= o[1] || o[3] <= r[1]);
    assert_eq!(s.reserve_card_still(640, 360).unwrap().id, slot.id);
}
