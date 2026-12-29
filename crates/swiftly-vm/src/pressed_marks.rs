//! **A press on "Gesehen" or the watchlist wins over every load that was already on its way** (F-548).
//!
//! A title page switches at once and then asks the server. The answer to a load that began before the server had taken the
//! press still carries the old mark; it must not put the button back. A load that begins after that is believed again, and
//! when the server refuses the press, the page goes back to what the server last said. The same rule as Android's
//! `PressedMarks.kt`. Loads are the numbers a page counts them with as they start.

use swiftly_model::Item;

/// One mark of the title on the page.
#[derive(Default)]
pub(crate) struct PressedMark {
    /// The number of the last press.
    presses: u64,
    /// The last press while the server is asked: its number and what it wants.
    asking: Option<(u64, bool)>,
    /// The last press the server took: its number and the last load that had begun by then.
    taken: Option<(u64, u64)>,
    /// What the server has, as far as the page knows.
    server: bool,
}

impl PressedMark {
    /// A press; `shown` is what the page showed until now. Returns the number of the press.
    pub(crate) fn pressed(&mut self, on: bool, shown: bool) -> u64 {
        if self.asking.is_none() {
            self.server = shown;
        }
        self.presses += 1;
        self.asking = Some((self.presses, on));
        self.presses
    }

    /// The server took a press; `load` is the last load that has begun. Returns what the page shows now, `None` while a
    /// later press decides that.
    pub(crate) fn taken(&mut self, press: u64, on: bool, load: u64) -> Option<bool> {
        let last = self.taken.map_or(0, |(number, _)| number);
        if press > last {
            self.server = on;
        }
        self.taken = Some((press.max(last), load));
        if self.is_last(press) {
            self.asking = None;
        }
        self.asking.is_none().then_some(self.server)
    }

    /// The server refused a press. Returns what the page goes back to, `None` when a later press decides that.
    pub(crate) fn refused(&mut self, press: u64) -> Option<bool> {
        if !self.is_last(press) {
            return None;
        }
        self.asking = None;
        Some(self.server)
    }

    fn is_last(&self, press: u64) -> bool {
        self.asking.is_some_and(|(number, _)| number == press)
    }

    /// Whether `load` began before the server had taken the last press.
    pub(crate) fn outdates(&self, load: u64) -> bool {
        self.asking.is_some() || self.is_older(load)
    }

    /// What the server has, as far as the page knows: a press it was not yet heard on does not count.
    pub(crate) fn server(&self) -> bool {
        self.server
    }

    /// The answer to `load` says `said`. Returns what the page shows.
    fn answered(&mut self, load: u64, said: bool) -> bool {
        if !self.is_older(load) {
            self.server = said;
        }
        self.asking.map_or(self.server, |(_, on)| on)
    }

    fn is_older(&self, load: u64) -> bool {
        self.taken.is_some_and(|(_, last)| load <= last)
    }
}

/// The two marks a title page switches.
#[derive(Default)]
pub(crate) struct PressedMarks {
    pub(crate) watched: PressedMark,
    pub(crate) watchlist: PressedMark,
}

impl PressedMarks {
    pub(crate) fn of(&mut self, watchlist: bool) -> &mut PressedMark {
        if watchlist {
            &mut self.watchlist
        } else {
            &mut self.watched
        }
    }

    /// The title `load` brought. An old mark in it is replaced by the server's present one, so neither the page nor the
    /// stored copy keeps it. Returns what the page shows: watched, on the watchlist.
    pub(crate) fn over(&mut self, title: &mut Item, load: u64) -> (bool, bool) {
        let data = title.user_data.as_ref();
        let played = data.and_then(|d| d.played).unwrap_or(false);
        let favorite = data.and_then(|d| d.is_favorite).unwrap_or(false);
        let shown = (
            self.watched.answered(load, played),
            self.watchlist.answered(load, favorite),
        );
        if self.watched.server() != played {
            title.user_data.get_or_insert_default().played = Some(self.watched.server());
        }
        if self.watchlist.server() != favorite {
            title.user_data.get_or_insert_default().is_favorite = Some(self.watchlist.server());
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::PressedMark;

    #[test]
    fn a_press_counts_until_a_load_that_began_after_the_server_took_it() {
        let mut mark = PressedMark::default();
        let press = mark.pressed(true, false);
        assert!(mark.answered(1, false), "while the server is asked");
        assert_eq!(mark.taken(press, true, 2), Some(true));
        assert!(mark.answered(1, false) && mark.answered(2, false));
        assert!(!mark.answered(3, false), "switched back somewhere else");
    }

    #[test]
    fn a_refusal_goes_back_to_what_the_server_last_said() {
        let mut mark = PressedMark::default();
        let press = mark.pressed(true, false);
        assert_eq!(mark.refused(press), Some(false));
        let press = mark.pressed(true, false);
        mark.answered(1, true);
        assert_eq!(mark.refused(press), Some(true));
    }

    #[test]
    fn the_last_of_several_presses_counts() {
        let mut mark = PressedMark::default();
        let (on, off) = (mark.pressed(true, false), mark.pressed(false, true));
        assert_eq!(mark.taken(on, true, 1), None);
        assert!(!mark.answered(1, true));
        assert_eq!(mark.refused(off), Some(true), "the first one was taken");
        assert!(mark.answered(1, false), "that load is still older");

        // The answers come in the wrong order.
        let mut mark = PressedMark::default();
        let (on, off) = (mark.pressed(true, false), mark.pressed(false, true));
        assert_eq!(mark.taken(off, false, 1), Some(false));
        assert_eq!(mark.taken(on, true, 1), Some(false));

        let mut mark = PressedMark::default();
        let (on, off) = (mark.pressed(true, false), mark.pressed(false, true));
        assert_eq!((mark.refused(on), mark.refused(off)), (None, Some(false)));
    }
}
