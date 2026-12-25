//! "Zufällig abspielen" of a series (`AppModel.shuffleStart`, `episodePost`): all episodes mixed once, not yet watched first.
//! The run holds as long as the playing episode belongs to it; any other title ends it.

use crate::live::Core;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Mutex, PoisonError};
use swiftly_library::shuffle_run::{ShuffleRun, SplitMix};
use swiftly_model::Item;
use swiftly_playback::media_server::MediaServer;
use swiftly_vm::{AccountRef, ServerClient};

/// The running order, if there is one.
static RUN: Mutex<Option<ShuffleRun>> = Mutex::new(None);

/// What comes after title `id` in the running order: `Some(None)` is its end. `None`: no run, the series' own order counts.
pub(crate) fn after(id: &str) -> Option<Option<Item>> {
    after_in(&mut RUN.lock().unwrap_or_else(PoisonError::into_inner), id)
}

/// Ends the running order: its episodes belong to the account that was signed in.
pub(crate) fn forget() {
    *RUN.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

fn after_in(run: &mut Option<ShuffleRun>, id: &str) -> Option<Option<Item>> {
    if !run.as_ref()?.contains(id) {
        *run = None;
        return None;
    }
    run.as_ref().map(|r| r.next_after(id).cloned())
}

/// The episodes of a series on their way: [`ShuffleRead::poll`] yields the first one of the run once.
pub(crate) struct ShuffleRead {
    rx: Receiver<Option<String>>,
}

impl ShuffleRead {
    /// Reads all episodes of `series` off-thread and mixes them. `None` without a client.
    pub(crate) fn start(core: &Core, account: &AccountRef, series: &str) -> Option<ShuffleRead> {
        let server = core.server_for(account).ok()?;
        let series = series.to_owned();
        let (tx, rx) = channel();
        core.spawn(async move {
            let all = match &server {
                ServerClient::Jellyfin(c) => c.episodes(&series, None).await,
                ServerClient::Plex(c) => MediaServer::episodes(&**c, &series, None).await,
            };
            let run = all
                .ok()
                .map(|all| ShuffleRun::mixed(all, &mut SplitMix::from_clock()));
            let first = run.as_ref().and_then(|r| r.episodes.first());
            let first = first.map(|e| e.id.clone());
            if first.is_some() {
                *RUN.lock().unwrap_or_else(PoisonError::into_inner) = run;
            }
            let _ = tx.send(first);
        });
        Some(ShuffleRead { rx })
    }

    /// `None`: still on its way. `Some(None)`: no answer, or a series without episodes.
    pub(crate) fn poll(&self) -> Option<Option<String>> {
        match self.rx.try_recv() {
            Ok(first) => Some(first),
            Err(TryRecvError::Disconnected) => Some(None),
            Err(TryRecvError::Empty) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Next episode" walks the mixed order to its end; another title ends the run.
    #[test]
    fn the_run_names_the_next_episode_until_another_title_plays() {
        let episodes = ["e7", "e2", "e5"].map(|i| Item::new(i, i, None));
        let mut run = Some(ShuffleRun {
            episodes: episodes.to_vec(),
        });
        let next =
            |run: &mut Option<ShuffleRun>, id: &str| after_in(run, id).map(|n| n.map(|e| e.id));
        assert_eq!(next(&mut run, "e7"), Some(Some("e2".to_owned())));
        assert_eq!(next(&mut run, "e5"), Some(None), "the end of the run");
        assert_eq!(next(&mut run, "film"), None);
        assert!(run.is_none(), "the run is over");
        assert_eq!(next(&mut run, "e7"), None);
    }
}
