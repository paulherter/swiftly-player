//! The rows of the account that is being left do not start picture requests: they show what is in memory and nothing
//! else. The tap on an account builds the leaving rows again (`begin_rail_out`); a tile of those rows whose picture was
//! dropped from memory (the loader discards the result of a job that was cancelled while it ran) asked the server of the
//! account being left for it again, in the middle of the account switch (`account_switch_live`: "a kept being asked
//! after the switch back", red in about 2 of 5 runs, depending on whether the cancel came before the result was taken
//! over). The backend here forgets every picture once the page stands, as that loader does for the cancelled one, and
//! counts what is asked of it.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use swiftly_desktop::home::HomeScreen;
use swiftly_desktop::home_data::Scenario;
use swiftly_desktop::hub::{Backend, ImageHub};
use swiftly_images::fixture::FixtureImages;
use swiftly_images::{Device, ImageLoader, Priority, Slot, Url};
use swiftly_layout::Size;
use swiftly_ui::{Cx, Env, Idiom};

const STEP: f64 = 1000.0 / 60.0;

/// The fixture loader that can lose every picture it holds and counts the requests that came after that.
struct Forgetful {
    inner: ImageLoader<FixtureImages>,
    forgotten: Rc<Cell<bool>>,
    asked_after: Rc<Cell<usize>>,
}

impl Backend for Forgetful {
    fn request(&self, url: &Url, border: u32, priority: Priority) -> Slot {
        if self.forgotten.get() {
            self.asked_after.set(self.asked_after.get() + 1);
            return Slot::Loading;
        }
        self.inner.request(url, border, priority)
    }
    fn cancel(&self, url: &Url) {
        self.inner.cancel(url);
    }
    fn poll(&self) -> Vec<String> {
        self.inner.poll()
    }
    fn tones(&self, url: &Url) -> Option<Vec<f64>> {
        self.inner.tones(url)
    }
    fn settle(&self) {
        self.inner.settle();
    }
}

#[test]
fn leaving_rows_start_no_picture_requests() {
    let forgotten = Rc::new(Cell::new(false));
    let asked_after = Rc::new(Cell::new(0));
    let cx = Cx::deterministic().with_image_page(4096);
    let backend = Forgetful {
        inner: ImageLoader::new(Arc::new(FixtureImages), None, Device::Mac),
        forgotten: Rc::clone(&forgotten),
        asked_after: Rc::clone(&asked_after),
    };
    let hub = ImageHub::new(Box::new(backend), &cx, 1.0, Device::Mac);
    let env = Env::new(Size::new(1280.0, 800.0), 1.0, Idiom::Desktop);
    let mut home = HomeScreen::new(env, cx, Scenario::Ready).with_images(Rc::clone(&hub));
    let mut now = 0.0;
    for _ in 0..30 {
        home.settle_images(now);
        now += STEP;
        let _ = home.frame(now);
    }
    home.settle_images(now);
    let (list, _) = home.frame(now + 400.0);
    assert!(
        hub.in_region(
            list.quads()
                .iter()
                .find(|q| hub.in_region(q.uv))
                .expect("a picture is drawn")
                .uv
        ),
        "the page shows pictures before the tap"
    );
    forgotten.set(true);
    home.begin_rail_out();
    for _ in 0..40 {
        now += STEP;
        let _ = home.frame(now);
    }
    assert_eq!(
        asked_after.get(),
        0,
        "the rows that are leaving asked for pictures"
    );
}
