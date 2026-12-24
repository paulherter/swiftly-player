//! Where a Plex server is asked, for the requests and addresses a shell still makes itself. The rule and the one search are the
//! core's (`swiftly_plex::SharedRoute`), shared with the view models of the account.

use std::sync::Arc;

use swiftly_plex::PlexClient;
use swiftly_vm::{AccountRef, ImageAddresses, Shared};

use crate::core::Core;
use crate::error::CoreError;
use crate::plex_sign_in::PlexRouteInfo;
use crate::transport::CoreTransport;

/// The address and token to build a picture or file address from.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlexAddress {
    /// The server.
    pub uri: String,
    /// The token, or a stand-in that opens nothing: the fetch asks `settled_picture` for the real address.
    pub token: String,
}

/// One account's way to its server.
#[derive(uniffi::Object)]
pub struct PlexRoute {
    client: Arc<PlexClient<Shared<CoreTransport>>>,
    addresses: ImageAddresses,
}

#[uniffi::export]
impl Core {
    /// The way to the server of a Plex account; `None` for any other account.
    pub fn plex_route(&self, account: AccountRef) -> Result<Option<Arc<PlexRoute>>, CoreError> {
        let host = self.host("en")?;
        let transport = Arc::new(self.transport.clone());
        let client = swiftly_vm::plex_client_for(&transport, &host, &account)?;
        let addresses = swiftly_vm::image_addresses_for(&transport, &host, &account);
        Ok(client
            .zip(addresses)
            .map(|(client, addresses)| Arc::new(PlexRoute { client, addresses })))
    }
}

#[uniffi::export]
impl PlexRoute {
    /// Waits until it is decided where the server is asked; nothing with the token may go out before. The address to use
    /// instead of the account's, `None` when that one is right. An error: the server counts as not answering.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn settle(&self) -> Result<Option<PlexRouteInfo>, CoreError> {
        self.client
            .settle_route()
            .await
            .map_err(|e| CoreError::from(e.into_kind()))?;
        Ok(self.client.found_route().map(|route| {
            let token = route.token;
            PlexRouteInfo::of(route.connection, &token)
        }))
    }

    /// For a file the player opens right away. A stand-in while it is not decided where the server is asked.
    pub fn address(&self) -> PlexAddress {
        match self.client.ready_route() {
            Some((base, token)) => PlexAddress {
                uri: base.to_string(),
                token,
            },
            None => self.picture_address(),
        }
    }

    /// For pictures. On http always with a stand-in: a picture may be fetched long after its address was built.
    pub fn picture_address(&self) -> PlexAddress {
        let now = self.addresses.now();
        PlexAddress {
            uri: now.base.to_string(),
            token: now.token.unwrap_or_default(),
        }
    }
}

/// The address to fetch a picture from: one that waits (its token starts with `held-`) is settled first. `None`: nobody
/// proved to be the server, nothing may be asked.
#[uniffi::export(async_runtime = "tokio")]
pub async fn settled_picture(address: String) -> Result<Option<String>, CoreError> {
    let Ok(url) = swiftly_images::Url::parse(&address) else {
        return Ok(None);
    };
    Ok(swiftly_vm::settled_picture(&url).await.map(Into::into))
}

/// The app reports that the device is in another network, or may be: a Plex server on http at home has to prove itself again
/// before it gets the token.
#[uniffi::export]
pub fn network_changed() {
    swiftly_vm::network_changed();
}
