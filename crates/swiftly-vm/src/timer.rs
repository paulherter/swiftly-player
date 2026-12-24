//! The timer of the Plex address search: one thread for all waits, the same in every app. The clients are built where no
//! runtime is at hand, and a limit that depended on one being installed would silently not exist without it.

use std::future::{Future, poll_fn};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::task::{Poll, Waker};
use std::time::{Duration, Instant};

use swiftly_plex::Sleep;

struct Wait {
    number: u64,
    until: Instant,
    waker: Waker,
}

#[derive(Default)]
struct Timer {
    /// The waits that run, and the number of the last one.
    waits: Mutex<(Vec<Wait>, u64)>,
    changed: Condvar,
}

impl Timer {
    fn lock(&self) -> MutexGuard<'_, (Vec<Wait>, u64)> {
        self.waits.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes what is due, then rests until the next one is.
    fn run(&self) {
        let mut waits = self.lock();
        loop {
            let now = Instant::now();
            let (due, later) = std::mem::take(&mut waits.0)
                .into_iter()
                .partition::<Vec<_>, _>(|w| w.until <= now);
            waits.0 = later;
            if !due.is_empty() {
                drop(waits);
                due.into_iter().for_each(|w| w.waker.wake());
                waits = self.lock();
                continue;
            }
            waits = match waits.0.iter().map(|w| w.until).min() {
                Some(next) => {
                    self.changed
                        .wait_timeout(waits, next - now)
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .changed
                    .wait(waits)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    /// Runs until `duration` from now has passed. Dropped earlier, it is forgotten.
    fn wait(self: Arc<Self>, duration: Duration) -> impl Future<Output = ()> + Send {
        let until = Instant::now() + duration;
        let mut entry = Entry {
            timer: self,
            number: None,
        };
        poll_fn(move |cx| {
            if Instant::now() >= until {
                return Poll::Ready(());
            }
            entry.set(until, cx.waker());
            Poll::Pending
        })
    }
}

/// One wait's place in the list.
struct Entry {
    timer: Arc<Timer>,
    number: Option<u64>,
}

impl Entry {
    fn set(&mut self, until: Instant, waker: &Waker) {
        let mut waits = self.timer.lock();
        if let Some(own) = waits.0.iter_mut().find(|w| Some(w.number) == self.number) {
            let old = std::mem::replace(&mut own.waker, waker.clone());
            // Outside the lock: the last waker of a task drops the task, and with it perhaps another wait.
            drop(waits);
            drop(old);
            return;
        }
        waits.1 += 1;
        let number = waits.1;
        self.number = Some(number);
        waits.0.push(Wait {
            number,
            until,
            waker: waker.clone(),
        });
        drop(waits);
        self.timer.changed.notify_one();
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        let own = {
            let waits = &mut self.timer.lock().0;
            let place = waits.iter().position(|w| Some(w.number) == self.number);
            place.map(|i| waits.swap_remove(i))
        };
        drop(own);
    }
}

/// The timer of this process. Should its thread not start, a wait is over at once: a request then fails or goes on early,
/// but never hangs.
pub(crate) fn sleep() -> Sleep {
    static TIMER: OnceLock<Option<Arc<Timer>>> = OnceLock::new();
    let timer = TIMER.get_or_init(|| {
        let timer = Arc::new(Timer::default());
        let own = Arc::clone(&timer);
        std::thread::Builder::new()
            .name("plex-timer".into())
            .spawn(move || own.run())
            .ok()
            .map(|_| timer)
    });
    Arc::new(move |duration| match timer {
        Some(timer) => Box::pin(Arc::clone(timer).wait(duration)),
        None => Box::pin(std::future::ready(())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_executor::block_on;
    use futures_util::future::{FutureExt, join};

    #[test]
    fn a_wait_ends_when_its_time_is_over() {
        let (sleep, start) = (sleep(), Instant::now());
        let long = Duration::from_millis(60);
        let mut gone = sleep(Duration::from_secs(3600));
        assert!(gone.as_mut().now_or_never().is_none());
        // A shorter one that comes later is not held up by the longer ones.
        block_on(join(sleep(long), async {
            sleep(Duration::from_millis(10)).await;
            assert!(start.elapsed() < Duration::from_secs(5));
        }));
        assert!(start.elapsed() >= long);
        drop(gone);
    }
}
