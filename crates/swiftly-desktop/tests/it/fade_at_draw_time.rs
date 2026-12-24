//! A picture that fades in is faded when the frame is drawn, not when the view is built (ledger row d-fps1): the view is
//! built once when the picture arrives and once when its fade has ended, never once per step of the fade, so a title page
//! with fifteen fading pictures is not laid out again on every frame.
#![allow(clippy::unwrap_used)]

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_desktop::hub::{HubSlot, HubSlotExt, ImageHub, REVEAL_MS, RemoteSlot};
use swiftly_images::fixture::FixtureImages;
use swiftly_images::{Device, ImageLoader, Priority};
use swiftly_render::{Color, DrawList, Rect};
use swiftly_ui::{Cx, Env, Idiom, Ui};
use swiftly_vm::{ImageKind, ImageRef};

fn picture(id: &str) -> ImageRef {
    ImageRef {
        address: format!("http://fixture.test/Items/{id}/Images/Primary?tag=t&maxHeight=225"),
        kind: ImageKind::Poster,
        wanted_width: 150,
        wanted_height: 225,
    }
}

/// The tint the screen's draw list gives the picture `shown` (an image quad with the full tint the node carries).
fn drawn(screen: &HubSlot, shown: RemoteSlot) -> Option<f32> {
    let RemoteSlot::Ready { image, .. } = shown else {
        return None;
    };
    let mut list = DrawList::new(400.0, 400.0, 1.0);
    list.image(
        Rect::new(0.0, 0.0, 150.0, 225.0),
        image.uv,
        Color::new(1.0, 1.0, 1.0, 1.0),
        0.0,
    );
    screen.finish(&mut list);
    list.quads().first().map(|q| q.color.a)
}

#[test]
fn the_stamp_stays_put_while_a_picture_fades_and_the_quad_carries_the_fade() {
    let cx = Cx::deterministic().with_image_page(4096);
    let loader = ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac);
    let hub = ImageHub::new(Box::new(loader), &cx, 1.0, Device::Mac);
    let screen: HubSlot = Rc::new(RefCell::new(None));
    screen.attach(Rc::clone(&hub));
    let image = picture("fade");

    // First build: the picture is asked for.
    screen.begin_build();
    assert!(matches!(
        hub.slot(Some(&image), 150.0, 225.0, Priority::Visible),
        RemoteSlot::Loading
    ));
    screen.finish(&mut DrawList::new(400.0, 400.0, 1.0));

    // It arrives at t = 1000 ms: the page is built again once and sees the picture.
    hub.settle(1000.0);
    screen.begin_build();
    let shown = hub.slot(Some(&image), 150.0, 225.0, Priority::Visible);
    assert!(matches!(shown, RemoteSlot::Ready { .. }));
    let arrived = screen.stamp();
    let first = drawn(&screen, shown).unwrap();
    assert!(first < 0.05, "a picture starts invisible, not at {first}");

    // The fade runs: the frames move on and the stamp never changes, so no screen builds its view again.
    let mut last = first;
    // The design's ease-out is quick at its start (half way after 26 of 200 ms), so the steps are short.
    for step in 1..10 {
        screen.frame(1000.0 + f64::from(step) * 3.0);
        assert_eq!(screen.stamp(), arrived, "the stamp moved during the fade");
        let a = drawn(&screen, shown).unwrap();
        assert!(a >= last, "the fade went backwards: {last} then {a}");
        last = a;
    }
    assert!(last > 0.2 && last < 0.95, "the fade is under way: {last}");
    assert!(
        screen.busy(),
        "the screen still wants frames while it fades"
    );

    // The fade has ended: one rebuild is asked for (a placeholder under the picture can go), and the picture is opaque.
    screen.frame(1000.0 + REVEAL_MS + 20.0);
    assert_ne!(
        screen.stamp(),
        arrived,
        "the end of the fade asks for a rebuild"
    );
    assert!((drawn(&screen, shown).unwrap() - 1.0).abs() < 1e-6);
    assert!(!screen.busy());
    let settled = screen.stamp();
    screen.frame(2000.0);
    assert_eq!(
        screen.stamp(),
        settled,
        "nothing moves once the fade is over"
    );
}

/// `Picture.cover` (`Sources/Shared/Picture.swift`): the place of a picture breathes while the picture is on its way and
/// under its fade; once the picture stands the view is still again and asks for no frame.
#[test]
fn a_loading_picture_breathes_and_the_breath_ends_with_the_fade() {
    let cx = Cx::deterministic().with_image_page(4096);
    let loader = ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac);
    let hub = ImageHub::new(Box::new(loader), &cx, 1.0, Device::Mac);
    let of_view = Rc::clone(&hub);
    let mut ui = Ui::new(
        move |_: &u32, _: &Env, _: &Cx| of_view.node(Some(&picture("breath")), 150.0, 225.0, 0.0),
        0,
        Env::new(swiftly_layout::Size::new(400.0, 400.0), 1.0, Idiom::Desktop),
        cx.clone(),
    );
    hub.begin_build();
    let _ = ui.frame(0.0);
    assert!(ui.needs_frame(), "the place breathes while it loads");

    hub.settle(1000.0);
    hub.begin_build();
    ui.set_parts(1);
    let _ = ui.frame(1000.0);
    assert!(ui.needs_frame(), "and under the fade");

    let end = 1000.0 + REVEAL_MS + 20.0;
    hub.frame(end);
    hub.begin_build();
    ui.set_parts(2);
    let _ = ui.frame(end);
    assert!(!ui.needs_frame(), "the picture stands: nothing moves");
}
