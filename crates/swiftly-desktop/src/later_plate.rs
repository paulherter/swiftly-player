//! The disk cache of the pictures, written behind the screens' back. A write flushes the file and its folder to the disk; while the
//! disk is busy that takes seconds, and the loader writes a fetched picture before it decodes it: posters that had long
//! arrived stayed grey (F-397). Here a write only hands the bytes over.

use std::collections::HashMap;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use swiftly_images::{DiskCache, Url};

/// Bytes that may wait for the disk. What comes on top is not kept: a missing file is fetched again.
const WAITING_LIMIT: usize = 64 * 1024 * 1024;

type Waiting = HashMap<String, Arc<Vec<u8>>>;

/// The disk cache of the pictures as the screens' loader uses it.
pub(crate) fn later(plate: Arc<dyn DiskCache>) -> Arc<dyn DiskCache> {
    Arc::new(LaterPlate::new(plate))
}

/// A [`DiskCache`] over `plate` whose writes run on a thread of their own, one after the other. A picture that still waits is
/// read from memory.
struct LaterPlate {
    plate: Arc<dyn DiskCache>,
    waiting: Arc<Mutex<Waiting>>,
    names: Sender<Later>,
}

/// What the writing thread does next.
enum Later {
    /// The bytes that wait under this name.
    Write(String),
    /// The note where this picture came from.
    Note(String, Url),
}

fn lock(waiting: &Mutex<Waiting>) -> MutexGuard<'_, Waiting> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

impl LaterPlate {
    /// Starts the writing thread. It writes what waits and ends once the cache is gone.
    fn new(plate: Arc<dyn DiskCache>) -> LaterPlate {
        let (names, taken) = channel::<Later>();
        let waiting = Arc::new(Mutex::new(Waiting::new()));
        let (to, from) = (Arc::clone(&plate), Arc::clone(&waiting));
        std::thread::spawn(move || {
            for next in taken {
                let name = match next {
                    Later::Write(name) => name,
                    Later::Note(name, url) => {
                        to.note(&name, &url);
                        continue;
                    }
                };
                let Some(data) = lock(&from).get(&name).cloned() else {
                    continue;
                };
                to.write(&data, &name);
                let mut waiting = lock(&from);
                // Newer bytes under the same name wait for their own turn.
                if waiting.get(&name).is_some_and(|d| Arc::ptr_eq(d, &data)) {
                    waiting.remove(&name);
                }
            }
        });
        LaterPlate {
            plate,
            waiting,
            names,
        }
    }

    fn hand_over(&self, data: &[u8], name: &str) {
        let mut waiting = lock(&self.waiting);
        let held: usize = waiting.values().map(|d| d.len()).sum();
        if held + data.len() > WAITING_LIMIT {
            return;
        }
        waiting.insert(name.to_owned(), Arc::new(data.to_vec()));
        drop(waiting);
        let _ = self.names.send(Later::Write(name.to_owned()));
    }
}

impl DiskCache for LaterPlate {
    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let held = lock(&self.waiting).get(name).cloned();
        held.map_or_else(|| self.plate.read(name), |d| Some(d.to_vec()))
    }

    fn write(&self, data: &[u8], name: &str) {
        if !data.is_empty() {
            self.hand_over(data, name);
        }
    }

    fn clean_up(&self) -> usize {
        self.plate.clean_up()
    }

    fn note(&self, name: &str, url: &Url) {
        let _ = self.names.send(Later::Note(name.to_owned(), url.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::later;
    use std::sync::{Arc, Condvar, Mutex};
    use std::time::{Duration, Instant};
    use swiftly_images::fixture::FixtureImages;
    use swiftly_images::{Device, DiskCache, ImageLoader, MemoryPlate, Priority, Slot, Url};

    /// A disk that takes no write to its end before it is let go.
    struct Stuck {
        plate: MemoryPlate,
        free: Mutex<bool>,
        changed: Condvar,
    }

    impl DiskCache for Stuck {
        fn read(&self, name: &str) -> Option<Vec<u8>> {
            self.plate.read(name)
        }
        fn write(&self, data: &[u8], name: &str) {
            let mut free = self.free.lock().unwrap();
            while !*free {
                free = self.changed.wait(free).unwrap();
            }
            drop(free);
            self.plate.write(data, name);
        }
        fn clean_up(&self) -> usize {
            0
        }
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let t = Instant::now();
        while !done() {
            assert!(t.elapsed() < Duration::from_secs(5), "{what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// F-397: after an episode the posters of Start were fetched and stayed grey while the disk was busy.
    #[test]
    fn posters_show_while_the_disk_is_busy() {
        let disk = Arc::new(Stuck {
            plate: MemoryPlate::new(1 << 24),
            free: Mutex::new(false),
            changed: Condvar::new(),
        });
        let plate = later(Arc::clone(&disk) as Arc<dyn DiskCache>);
        let loader = ImageLoader::new(
            Arc::new(FixtureImages),
            Some(Arc::clone(&plate)),
            Device::Mac,
        );
        let urls: Vec<Url> = (0..8)
            .map(|i| {
                let address =
                    format!("http://fixture.test/Items/m{i}/Images/Primary?tag=t&maxHeight=360");
                Url::parse(&address).unwrap()
            })
            .collect();
        until("the posters wait for the disk", || {
            let _ = loader.poll();
            urls.iter()
                .all(|u| matches!(loader.request(u, 360, Priority::Visible), Slot::Ready(_)))
        });
        // The pictures that wait are read from memory, and reach the disk once it answers.
        let names: Vec<String> = urls.iter().filter_map(swiftly_images::name).collect();
        assert_eq!(names.len(), urls.len());
        assert!(names.iter().all(|n| plate.read(n).is_some()));
        assert!(names.iter().all(|n| disk.read(n).is_none()));
        *disk.free.lock().unwrap() = true;
        disk.changed.notify_all();
        until("the disk gets the pictures", || {
            names.iter().all(|n| disk.read(n).is_some())
        });
    }
}
