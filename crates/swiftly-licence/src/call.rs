//! One signed exchange with the service.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde::de::DeserializeOwned;
use swiftly_net::{HttpRequest, HttpTransport, Method, Url};

use crate::device::DeviceKey;
use crate::wire::{self, Problem, Refusal, Request};

/// The longest a request may take.
pub const TIMEOUT: Duration = Duration::from_secs(15);

/// The wall clock in Unix seconds.
pub type Wall = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The service as one device sees it.
pub struct Service<T> {
    http: T,
    base: Url,
    wall: Wall,
    /// Seconds to add to the device clock (a TV without the right time is common).
    offset: AtomicI64,
}

impl<T: HttpTransport> Service<T> {
    /// `None` when `base` is not an address.
    pub fn new(http: T, base: &str, wall: Wall) -> Option<Self> {
        Some(Self {
            http,
            base: Url::parse(base).ok()?,
            wall,
            offset: AtomicI64::new(0),
        })
    }

    /// The device clock.
    pub fn wall(&self) -> i64 {
        (self.wall)()
    }

    /// Sends a request signed by this device. A clock that is off is corrected once with the time of the service.
    pub async fn call<A: DeserializeOwned>(
        &self,
        key: &DeviceKey,
        request: &Request,
    ) -> Result<A, Problem> {
        match self.once(key, request).await? {
            Ok(answer) => Ok(answer),
            Err(now) => {
                self.offset
                    .store(now.saturating_sub(self.wall()), Ordering::Relaxed);
                self.once(key, request).await?.map_err(|_| Problem::Clock)
            }
        }
    }

    /// `Ok(Err(now))`: the service refused the time.
    async fn once<A: DeserializeOwned>(
        &self,
        key: &DeviceKey,
        request: &Request,
    ) -> Result<Result<A, i64>, Problem> {
        let mut url = self.base.clone();
        url.set_path(request.path);
        let body = request.body.as_bytes();
        let time = self
            .wall()
            .saturating_add(self.offset.load(Ordering::Relaxed));
        let mut http = HttpRequest::new(Method::Post, url);
        http.set_header("Content-Type", "application/json");
        http.set_header("Accept", "application/json");
        http.set_header(wire::HEADER_DEVICE, &key.public_hex());
        http.set_header(wire::HEADER_TIME, &time.to_string());
        http.set_header(wire::HEADER_SIGNATURE, &key.sign(request.path, time, body));
        http.body = Some(body.to_vec());
        http.timeout = Some(TIMEOUT);
        // The service never redirects. Whoever does (a guest network, a wrong address) gets no purchase to see.
        http.no_redirects = true;
        let asked = http.url.clone();
        let answer = self
            .http
            .send(http)
            .await
            .map_err(|_| Problem::Unreachable)?;
        // A hotel or guest network answers with its own page: the service was not reached. An answer from another
        // address is none of the service either.
        if answer.is_login_page()
            || (300..400).contains(&answer.status)
            || answer.url.as_ref().is_some_and(|from| *from != asked)
        {
            return Err(Problem::Unreachable);
        }
        if answer.is_success() {
            return wire::parse(&answer.body).map(Ok);
        }
        match wire::refusal(answer.status, &answer.body) {
            Refusal::Clock { now } => Ok(Err(now)),
            Refusal::Problem(p) => Err(p),
        }
    }
}

/// The one model of an app for the service at an address. Two of them would not know of each other's questions, so
/// everything that wants one asks here.
pub struct OnePerApp<M>(Mutex<Option<(String, Arc<M>)>>);

impl<M> Default for OnePerApp<M> {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl<M> OnePerApp<M> {
    /// The model for the service at `address`; `make` is asked the first time. (Only a debug build ever changes the
    /// address, see [`crate::target::address`].)
    pub fn get(&self, address: &str, make: impl FnOnce() -> Option<M>) -> Option<Arc<M>> {
        let mut one = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, model)) = one.as_ref()
            && at == address
        {
            return Some(Arc::clone(model));
        }
        let made = Arc::new(make()?);
        *one = Some((address.to_owned(), Arc::clone(&made)));
        Some(made)
    }
}
