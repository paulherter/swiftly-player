//! **A picture address without the token.** Where a Plex server is asked over http, its picture addresses always carry
//! `held-<number>` in the place of the token: an address given out at home may be fetched in another network. The caches
//! leave the token out of their names, so a picture that is on the device is found as ever, without a request. Only a fetch
//! asks the settler for the real address, at that moment.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use swiftly_jellyfin::HELD_TOKEN;
use url::Url;

/// Gives the real address of a held one, `None` when nobody proved to be the server.
pub type Settler =
    Arc<dyn Fn(Url) -> Pin<Box<dyn Future<Output = Option<Url>> + Send>> + Send + Sync>;

static SETTLER: OnceLock<Settler> = OnceLock::new();

/// Registers who settles held addresses (once per process; the first registration stays).
pub fn set_settler(settler: Settler) {
    let _ = SETTLER.set(settler);
}

/// The number of a held address.
pub fn held_number(url: &Url) -> Option<u64> {
    url.query_pairs()
        .find(|(name, _)| name == "X-Plex-Token")
        .and_then(|(_, value)| value.strip_prefix(HELD_TOKEN)?.parse().ok())
}

pub(crate) async fn settle(url: Url) -> Option<Url> {
    let real = SETTLER.get()?(url).await?;
    held_number(&real).is_none().then_some(real)
}
