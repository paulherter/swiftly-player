//! What the "Reihe hinzufügen" page offers: the libraries, collections and genres of the server of the
//! account (`AppModel.startSelection()` / `AppModel.genres()`). The page talks to [`HomeChoices`]; the demo uses
//! [`ScriptedChoices`], the real app [`LiveChoices`], which asks the server on the Core runtime.

use std::sync::{Arc, Mutex};
use swiftly_library::start_libraries::{StartLibraries, StartLibrary};

/// The answer of the server to one list.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Offer<T> {
    /// Not asked yet.
    #[default]
    Idle,
    /// The question is out.
    Loading,
    /// The server did not answer (the page offers a retry).
    Failed,
    /// The entries.
    Ready(Vec<T>),
}

/// The lists as the pages use them.
pub trait HomeChoices {
    /// The libraries the server has that carry a poster row, and its collections.
    fn libraries(&self) -> Offer<StartLibrary>;
    /// The genre names of the server.
    fn genres(&self) -> Offer<String>;
    /// The account's views as the server listed them (for the libraries switches); empty while unknown.
    fn views(&self) -> Vec<swiftly_model::Item> {
        Vec::new()
    }
    /// Asks the server for the libraries (every time the page opens).
    fn load_libraries(&self);
    /// Asks the server for the genres.
    fn load_genres(&self);
}

/// A fixed answer (the demo and the tests).
pub struct ScriptedChoices {
    libraries: Mutex<Offer<StartLibrary>>,
    genres: Mutex<Offer<String>>,
}

impl ScriptedChoices {
    /// Answers at once with these lists.
    pub fn new(libraries: Vec<StartLibrary>, genres: Vec<String>) -> Self {
        Self {
            libraries: Mutex::new(Offer::Ready(libraries)),
            genres: Mutex::new(Offer::Ready(genres)),
        }
    }

    /// A server that does not answer.
    pub fn failing() -> Self {
        Self {
            libraries: Mutex::new(Offer::Failed),
            genres: Mutex::new(Offer::Failed),
        }
    }
}

fn read<T: Clone>(m: &Mutex<Offer<T>>) -> Offer<T> {
    m.lock().map(|g| g.clone()).unwrap_or(Offer::Failed)
}

impl HomeChoices for ScriptedChoices {
    fn libraries(&self) -> Offer<StartLibrary> {
        read(&self.libraries)
    }
    fn genres(&self) -> Offer<String> {
        read(&self.genres)
    }
    fn load_libraries(&self) {}
    fn load_genres(&self) {}
}

/// The real lists over the Core runtime.
pub struct LiveChoices {
    core: Arc<crate::live::Core>,
    libraries: Arc<Mutex<Offer<StartLibrary>>>,
    genres: Arc<Mutex<Offer<String>>>,
    views: Arc<Mutex<Vec<swiftly_model::Item>>>,
}

impl LiveChoices {
    /// Nothing is asked until a page opens.
    pub fn new(core: Arc<crate::live::Core>) -> Self {
        Self {
            core,
            libraries: Arc::default(),
            genres: Arc::default(),
            views: Arc::default(),
        }
    }
}

fn set<T>(m: &Mutex<Offer<T>>, v: Offer<T>) {
    if let Ok(mut g) = m.lock() {
        *g = v;
    }
}

/// The libraries that carry a poster row, then the collections (`AppModel.startSelection()`). What is on Home already is
/// left out by the page, which knows the rows of the moment.
fn offered(
    views: Vec<swiftly_model::Item>,
    directory: Option<swiftly_library::collection_directory::CollectionDirectory>,
) -> Vec<StartLibrary> {
    let libraries: Vec<_> = views
        .into_iter()
        .filter(StartLibraries::selectable)
        .collect();
    let collections: Vec<_> = directory
        .map(|d| d.all.into_iter().map(|c| c.item).collect())
        .unwrap_or_default();
    StartLibraries::pick(&libraries, &collections, &[])
        .iter()
        .map(StartLibrary::from_item)
        .collect()
}

impl HomeChoices for LiveChoices {
    fn libraries(&self) -> Offer<StartLibrary> {
        read(&self.libraries)
    }
    fn genres(&self) -> Offer<String> {
        read(&self.genres)
    }

    fn views(&self) -> Vec<swiftly_model::Item> {
        self.views.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn load_libraries(&self) {
        let (core, out) = (Arc::clone(&self.core), Arc::clone(&self.libraries));
        let all_views = Arc::clone(&self.views);
        let Some(account) = core.account() else {
            set(&out, Offer::Failed);
            return;
        };
        set(&out, Offer::Loading);
        let worker = Arc::clone(&core);
        core.spawn(async move {
            let views = match worker.server_for(&account) {
                Ok(server) => crate::live_server::views_and_shares(&server).await.ok(),
                Err(_) => None,
            };
            let answer = match views {
                Some((views, _)) => {
                    if let Ok(mut g) = all_views.lock() {
                        *g = views.clone();
                    }
                    // The collections come from the account's shared directory, as on the library pages. Without it the
                    // libraries alone are offered (the Mac does the same).
                    let directory = match worker.client_for(&account) {
                        Ok(c) => swiftly_vm::account_directory(&c, &worker.host(), &account).await,
                        Err(_) => None,
                    };
                    Some(offered(views, directory))
                }
                None => None,
            };
            set(&out, answer.map_or(Offer::Failed, Offer::Ready));
        });
    }

    fn load_genres(&self) {
        let (core, out) = (Arc::clone(&self.core), Arc::clone(&self.genres));
        let Some(account) = core.account() else {
            set(&out, Offer::Failed);
            return;
        };
        set(&out, Offer::Loading);
        let worker = Arc::clone(&core);
        core.spawn(async move {
            let answer = match worker.server_for(&account) {
                Ok(server) => crate::live_server::genres(&server).await.ok(),
                Err(_) => None,
            };
            set(&out, answer.map_or(Offer::Failed, Offer::Ready));
        });
    }
}
