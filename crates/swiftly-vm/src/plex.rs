//! The Plex client of a view model: built from the same [`AccountRef`] as the Jellyfin one.
//!
//! A Plex account is an `AccountRef` with `server_kind == ServerKind::Plex`: `base_url` is the
//! address in use, `token` the token the **server** accepts, `user_id` the plex.tv user. When the
//! address is http and the account names its machine and its plex.tv token, the clients of the account
//! first find out together where the server is asked, and at home whether it is the server
//! ([`swiftly_plex::SharedRoute`]); an https address is used as it is.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use futures_util::future::BoxFuture;
use swiftly_images::ImageAddress;
use swiftly_images::held::{held_number, set_settler};
use swiftly_jellyfin::ServerKind;
use swiftly_net::{ErrorKind, HttpTransport, Url};
use swiftly_plex::{
    PlexClient, PlexError, PlexIdentity, PlexSessionDetails, SharedRoute, WatchlistMemory,
};

use crate::account::AccountRef;
use crate::host::{Host, Shared};

/// The Plex client of a view model.
pub(crate) type Plex<T> = PlexClient<Shared<T>>;

/// Whether the account is a Plex account.
pub(crate) fn is_plex(account: &AccountRef) -> bool {
    account.server_kind == ServerKind::Plex
}

/// The platform name Plex shows in its device list.
fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "ios" => "iOS",
        "windows" => "Windows",
        "android" => "Android",
        "linux" => "Linux",
        other => other,
    }
}

/// The Merkliste memory of an account (server address + token). The Merkliste page, the film and series lists, the
/// detail and the home each build their own client; they all get this one, so what the Merkliste resolved marks the
/// titles of every other list too (and a Merken clears it for all). One place for every platform's shell.
pub(crate) fn memory_of(account: &AccountRef) -> WatchlistMemory {
    static ACCOUNTS: std::sync::OnceLock<
        std::sync::Mutex<std::collections::HashMap<String, WatchlistMemory>>,
    > = std::sync::OnceLock::new();
    let key = format!("{}|{}", account.base_url, account.token);
    ACCOUNTS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

/// Where the server of each account is asked (stored address, token and machine).
static ROUTES: OnceLock<Mutex<HashMap<String, SharedRoute>>> = OnceLock::new();

/// The device is in another network, or may be (every app reports it): an http address in the home network has to prove
/// again that it is the server before it gets the token.
pub fn network_changed() {
    let Some(routes) = ROUTES.get() else { return };
    let routes: Vec<SharedRoute> = routes
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .values()
        .cloned()
        .collect();
    routes.iter().for_each(SharedRoute::forget_proof);
}

/// Where the server of an account is asked, one place for all its clients.
fn route_of(account: &AccountRef, machine: &str) -> SharedRoute {
    let key = format!(
        "{}|{}|{machine}|{}",
        account.base_url,
        account.token,
        account.is_at_home()
    );
    ROUTES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

/// Lets `client` find out where the server is asked before anything goes to an http address. An account that does not
/// name its machine or its plex.tv token cannot search: it stays on its address.
fn with_route<T: HttpTransport + 'static>(
    client: Plex<T>,
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Plex<T> {
    let filled = |v: &Option<String>| v.clone().filter(|v| !v.is_empty());
    let (Some(machine), Some(token)) = (
        filled(&account.plex_machine_id),
        filled(&account.plex_account_token),
    ) else {
        return client;
    };
    let shared = route_of(account, &machine);
    let mut details = PlexSessionDetails::new(&machine, "", &token);
    details.is_local = account.is_at_home();
    let (net, identity) = (Arc::clone(transport), client.identity.clone());
    let (sleep, spawner) = (crate::timer::sleep(), Arc::clone(&host.spawner));
    let (grace, clock) = (Arc::clone(&sleep), Arc::clone(&host.clock));
    let listed = shared.clone();
    client.with_shared_route(
        &shared,
        details,
        Arc::new(move |details| {
            let listed = listed.clone();
            Box::pin(swiftly_plex::find_route(
                Arc::new(Shared(Arc::clone(&net))),
                identity.clone(),
                Arc::clone(&grace),
                details,
                move |https| listed.set_https(https),
            ))
        }),
        sleep,
        Arc::new(move |search| spawner.spawn(search)),
        Arc::new(move || clock.now()),
    )
}

type Settle = Arc<dyn Fn() -> BoxFuture<'static, Option<(Url, String)>> + Send + Sync>;

/// Who gives the real address of a picture, by [`PlexClient::route_number`], and the account's own address.
static WAITING: Mutex<Option<HashMap<u64, (Url, Settle)>>> = Mutex::new(None);

/// Registers the account of `client` for the picture addresses it gives out ([`settled_picture`]).
fn register<T: HttpTransport + 'static>(
    client: &Plex<T>,
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) {
    let Some(number) = client.route_number() else {
        return;
    };
    let mut waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
    let known = waiting.get_or_insert_default();
    if known.contains_key(&number) {
        return;
    }
    let (transport, host, account) = (Arc::clone(transport), host.clone(), account.clone());
    let settle: Settle = Arc::new(move || {
        let client = build_plex_client(&transport, &host, &account);
        Box::pin(async move {
            let client = client.ok()?;
            let mut settled = client.settle_route().await;
            // At its limit while the search goes on: once more, to the end of the search.
            if let Err(PlexError::Request(ErrorKind::Network { code: -1001 })) = settled {
                settled = client.settle_route().await;
            }
            settled.ok()?;
            client.ready_route()
        })
    });
    known.insert(number, (client.base_url(), settle));
    set_settler(Arc::new(|url| {
        Box::pin(async move { settled_picture(&url).await })
    }));
}

/// The address to fetch a picture from, for this moment only. An address with a stand-in ([`held_number`]) gets the token
/// when the server has proven itself just now: `None` when nobody did; then nothing may be asked. Any other address is what
/// it is.
pub async fn settled_picture(url: &Url) -> Option<Url> {
    let Some(number) = held_number(url) else {
        return Some(url.clone());
    };
    let (from, settle) = {
        let waiting = WAITING.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.as_ref()?.get(&number)?.clone()
    };
    let (base, token) = settle().await?;
    // The folder of the server, when it has one: the account's address or the one in use gave it.
    let path = [&from, &base]
        .into_iter()
        .map(|at| at.path().trim_end_matches('/'))
        .filter(|folder| !folder.is_empty())
        .find_map(|folder| url.path().strip_prefix(folder))
        .unwrap_or_else(|| url.path());
    let mut real = base.clone();
    real.set_path(&format!("{}{path}", base.path().trim_end_matches('/')));
    // The rest of the query stays letter by letter.
    let query: Vec<String> = url
        .query()
        .unwrap_or_default()
        .split('&')
        .map(|item| match item.strip_prefix("X-Plex-Token=") {
            Some(_) => format!("X-Plex-Token={token}"),
            None => item.to_owned(),
        })
        .collect();
    real.set_query(Some(&query.join("&")));
    Some(real)
}

/// The picture addresses of an account, made anew at every use: a Plex server can move while a page is open.
#[derive(Clone)]
pub struct ImageAddresses(Arc<dyn Fn() -> ImageAddress + Send + Sync>);

impl ImageAddresses {
    /// Addresses that never change.
    pub(crate) fn fixed(addresses: ImageAddress) -> Self {
        Self(Arc::new(move || addresses.clone()))
    }

    /// The addresses of a Plex client.
    pub(crate) fn of_plex<T: HttpTransport + 'static>(client: Arc<Plex<T>>) -> Self {
        Self(Arc::new(move || {
            let (base, token) = client.picture_route();
            ImageAddress::new(base, Some(token), ServerKind::Plex)
        }))
    }

    /// The addresses now. Those of a Plex server on http carry no token ([`settled_picture`]): the picture caches know them, a
    /// fetch gets the real one.
    pub fn now(&self) -> ImageAddress {
        (self.0)()
    }
}

/// The picture addresses of `account`; `None` when its address cannot be used.
pub fn image_addresses_for<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Option<ImageAddresses> {
    if is_plex(account) {
        return build_plex_client(transport, host, account)
            .ok()
            .map(|c| ImageAddresses::of_plex(Arc::new(c)));
    }
    let base = Url::parse(&account.base_url).ok()?;
    Some(ImageAddresses::fixed(ImageAddress::new(
        base,
        Some(account.token.clone()),
        account.server_kind,
    )))
}

/// A `PlexClient` for `account` (`PlexClient(session:identity:)`).
///
/// # Errors
/// [`ErrorKind::InvalidServerUrl`] if the address is not an http(s) address.
pub(crate) fn build_plex_client<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<Plex<T>, ErrorKind> {
    if let Some(cache) = &host.cache {
        cache.note_client(account);
    }
    let base = Url::parse(&account.base_url).map_err(|_| ErrorKind::InvalidServerUrl)?;
    if !matches!(base.scheme(), "http" | "https") {
        return Err(ErrorKind::InvalidServerUrl);
    }
    let identity = PlexIdentity::new(
        &account.device_id,
        &host.client_version,
        platform(),
        &host.device_name,
        &host.device_name,
    );
    let client = PlexClient::new(
        base,
        &account.token,
        identity,
        Arc::new(Shared(Arc::clone(transport))),
    )
    .with_memory(&memory_of(account));
    let client = with_route(client, transport, host, account);
    register(&client, transport, host, account);
    Ok(client)
}

/// Builds the Plex client for `account` if it is a Plex account.
pub fn plex_client_for<T: HttpTransport + 'static>(
    transport: &Arc<T>,
    host: &Host,
    account: &AccountRef,
) -> Result<Option<Arc<PlexClient<Shared<T>>>>, ErrorKind> {
    if !is_plex(account) {
        return Ok(None);
    }
    build_plex_client(transport, host, account).map(|c| Some(Arc::new(c)))
}
