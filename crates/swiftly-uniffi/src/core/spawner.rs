//! Feeds the core runtime to the view models (`swiftly_vm::Spawner`). Apart from `runtime.rs` so that file has no
//! dependency on the view model crate.

use std::future::Future;
use std::pin::Pin;

use swiftly_net::{Priority, RequestOptions, scoped};
use swiftly_vm::Spawner;

use super::runtime::CoreRuntime;

/// Runs view model effects on `handle`. Every effect belongs to a screen that is showing, so its
/// requests go out as `Priority::Visible` (ahead of prefetch and background work).
pub(crate) struct CoreSpawner {
    pub(crate) handle: tokio::runtime::Handle,
    /// Keeps an owned runtime alive as long as a view model can still spawn.
    pub(crate) _owner: Option<std::sync::Arc<CoreRuntime>>,
}

impl Spawner for CoreSpawner {
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>) {
        // Detached on purpose: a view model aborts its own runs.
        drop(self.handle.spawn(scoped(
            RequestOptions::with_priority(Priority::Visible),
            task,
        )));
    }
}
