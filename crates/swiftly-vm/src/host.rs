use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use swiftly_l10n::Locale;
use swiftly_library::Store;
use swiftly_livetv::time::{FixedOffset, ZoneOffset};
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

/// Runs the effects of a view model. The task must not be polled inside `spawn` (the caller
/// holds a lock); drop-in implementations: a tokio handle, a thread pool.
pub trait Spawner: Send + Sync {
    /// Starts the task and returns at once.
    fn spawn(&self, task: Pin<Box<dyn Future<Output = ()> + Send>>);
}

/// Waits for a time without blocking (a debounce). Separate from [`Host`] so the hosts that
/// only build a `HomeVm` need nothing new; tests pass one they release by hand.
pub trait Sleeper: Send + Sync {
    /// Resolves after `seconds`.
    fn sleep(&self, seconds: f64) -> Pin<Box<dyn Future<Output = ()> + Send>>;
}

/// Seconds on a consistent clock (the `Date` of the Swift code); the 30 s refresh rule reads it.
pub trait Clock: Send + Sync {
    /// Now, in seconds.
    fn now(&self) -> f64;
}

/// Wall-clock seconds since 1970.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        wall_secs()
    }
}

/// The wall clock in seconds since 1970: every clock-driven text and the guide read it. In debug builds (the render runner's)
/// the environment variable `SWIFTLY_FIXED_NOW` freezes it, so a picture of the Live TV guide, "Endet um" or "vor 2 Min." is
/// the same every run. Release builds do not read the variable.
#[must_use]
pub fn wall_secs() -> f64 {
    #[cfg(debug_assertions)]
    if let Some(t) = fixed_now() {
        return t;
    }
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The fixed instant of `SWIFTLY_FIXED_NOW`, read once: unix seconds, or RFC 3339 with an offset
/// (`2026-12-17T20:15:00+01:00`, `...Z`). Text that does not read is ignored (the real clock runs).
#[cfg(debug_assertions)]
fn fixed_now() -> Option<f64> {
    static FIXED: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *FIXED.get_or_init(|| {
        let v = std::env::var("SWIFTLY_FIXED_NOW").ok()?;
        let t = parse_instant(v.trim());
        if t.is_none() {
            eprintln!("SWIFTLY_FIXED_NOW: cannot read {v:?}; the real clock runs");
        }
        t
    })
}

/// Unix seconds, or `yyyy-mm-ddThh:mm:ss[.fff]` followed by `Z` or `+hh:mm` / `-hh:mm`.
#[cfg(any(debug_assertions, test))]
fn parse_instant(v: &str) -> Option<f64> {
    if let Ok(secs) = v.parse::<f64>() {
        return secs.is_finite().then_some(secs);
    }
    let (date, rest) = v.split_once(['T', ' '])?;
    let mut d = date.split('-');
    let (y, m, day): (i64, i64, i64) = (
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
        d.next()?.parse().ok()?,
    );
    let split = rest.find(['Z', 'z', '+', '-'])?;
    let (clock, zone) = rest.split_at(split);
    let mut c = clock.split(':');
    let (h, mi): (f64, f64) = (c.next()?.parse().ok()?, c.next()?.parse().ok()?);
    let sec: f64 = c.next().map_or(Some(0.0), |s| s.parse().ok())?;
    let offset = if zone.eq_ignore_ascii_case("z") {
        0.0
    } else {
        let sign = if zone.starts_with('-') { -1.0 } else { 1.0 };
        let (zh, zm) = zone[1..].split_once(':')?;
        sign * (zh.parse::<f64>().ok()? * 3600.0 + zm.parse::<f64>().ok()? * 60.0)
    };
    // Days since 1970-01-01 of a civil date (Howard Hinnant).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days as f64 * 86_400.0 + h * 3600.0 + mi * 60.0 + sec - offset)
}

#[cfg(test)]
mod fixed_now_tests {
    use super::parse_instant;

    #[test]
    fn the_fixed_instant_reads_unix_seconds_and_rfc3339() {
        assert_eq!(parse_instant("1797538500"), Some(1_797_538_500.0));
        assert_eq!(parse_instant("1970-01-02T00:00:00Z"), Some(86_400.0));
        assert_eq!(parse_instant("1970-01-01T01:00:00+01:00"), Some(0.0));
        assert_eq!(parse_instant("2026-12-17T20:15:00Z"), Some(1_797_538_500.0));
        assert_eq!(parse_instant("soon"), None);
    }
}

/// How old something stamped at `at` is at `now`, both read from the host's [`Clock`]. The age of a remembered answer is
/// always measured on that clock and never on `std::time::Instant`: on Apple `Instant` does not count the time the
/// device sleeps, so after a night in the background an answer from the evening would still count as a minute old.
/// A clock that went backwards (`now` before `at`) gives [`Duration::MAX`]: nothing can be said about the age, so it is
/// old.
pub(crate) fn age(now: f64, at: f64) -> Duration {
    if now >= at {
        Duration::try_from_secs_f64(now - at).unwrap_or(Duration::MAX)
    } else {
        Duration::MAX
    }
}

/// What a view model takes from its host.
#[derive(Clone)]
pub struct Host {
    /// Runs effects.
    pub spawner: Arc<dyn Spawner>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// Where the home page preview lives (one blob per account).
    pub store: Arc<dyn Store>,
    /// Language of the display text.
    pub locale: Locale,
    /// Shown in the server's device list.
    pub device_name: String,
    /// App version sent in the `Authorization` header.
    pub client_version: String,
    /// The persistent cache (first paint from disk, refresh in the background); `None`: every
    /// screen loads from the server only, as before the cache existed.
    pub cache: Option<crate::cache::ViewCache>,
    /// The local time zone (DST-correct), from the platform; the guide cuts its days and rounds its
    /// window to the half hour in it. Everything else in the core counts UTC.
    pub zone: Arc<dyn ZoneOffset + Send + Sync>,
}

/// A zone without any offset: for hosts that have no platform zone yet and for tests.
pub fn utc_zone() -> Arc<dyn ZoneOffset + Send + Sync> {
    Arc::new(FixedOffset(0))
}

/// The host's zone, installed once per process by [`set_zone_source`]; read at every use, so a zone the
/// host installs after a screen was built (or that changes while the app runs) is still followed.
static ZONE: std::sync::RwLock<Option<Arc<dyn ZoneOffset + Send + Sync>>> =
    std::sync::RwLock::new(None);

/// Installs (or, with `None`, removes) the platform's time zone for the whole process.
pub fn set_zone_source(zone: Option<Arc<dyn ZoneOffset + Send + Sync>>) {
    *ZONE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = zone;
}

struct SharedZone;

impl ZoneOffset for SharedZone {
    fn offset_minutes(&self, utc_ms: swiftly_livetv::UtcMs) -> i32 {
        ZONE.read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .map_or(0, |z| z.offset_minutes(utc_ms))
    }
}

/// The zone for a [`Host`]: the one the platform installed with [`set_zone_source`], UTC until then.
pub fn system_zone() -> Arc<dyn ZoneOffset + Send + Sync> {
    Arc::new(SharedZone)
}

impl Host {
    /// Runs `task` and calls `on_panic` if it panics, so a screen can show an error instead of waiting for an answer that
    /// never comes (the lost task left it on its loading tiles for good). The spawner keeps its worker either way.
    pub(crate) fn spawn_guarded(
        &self,
        task: Pin<Box<dyn Future<Output = ()> + Send>>,
        on_panic: impl FnOnce() + Send + 'static,
    ) {
        use futures_util::FutureExt;
        self.spawner.spawn(Box::pin(async move {
            if std::panic::AssertUnwindSafe(task)
                .catch_unwind()
                .await
                .is_err()
            {
                on_panic();
            }
        }));
    }

    /// Where the preview of the account `key` lives: the cache database (with the host store as
    /// the fallback for one written before) or, without a cache, the host store alone.
    pub(crate) fn preview_store(&self, key: &str) -> Arc<dyn Store> {
        match &self.cache {
            Some(cache) => cache.preview_store(
                &swiftly_cache::Scope(key.to_owned()),
                Arc::clone(&self.store),
            ),
            None => Arc::clone(&self.store),
        }
    }
}

/// A transport shared by the clients of several accounts.
pub struct Shared<T>(pub Arc<T>);

impl<T: HttpTransport> HttpTransport for Shared<T> {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        self.0.send(request)
    }
}

/// A host clock for tests that can jump ahead: the device sleeps through a night while the runtime's own clock
/// (`Instant`) stands still.
#[cfg(test)]
pub(crate) struct JumpClock(std::sync::Mutex<f64>);

#[cfg(test)]
impl JumpClock {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self(std::sync::Mutex::new(1_000_000.0)))
    }

    /// The device sleeps (or simply waits) this long.
    pub(crate) fn sleep_through(&self, seconds: f64) {
        *self.0.lock().unwrap() += seconds;
    }
}

#[cfg(test)]
impl Clock for JumpClock {
    fn now(&self) -> f64 {
        *self.0.lock().unwrap()
    }
}

#[cfg(test)]
mod age_tests {
    use super::*;

    #[test]
    fn the_age_is_the_difference_on_the_host_clock() {
        assert_eq!(age(110.5, 100.0), Duration::from_millis(10_500));
        assert_eq!(age(100.0, 100.0), Duration::ZERO);
    }

    #[test]
    fn a_clock_that_went_backwards_makes_it_old() {
        assert_eq!(age(99.0, 100.0), Duration::MAX);
        assert_eq!(age(f64::NAN, 100.0), Duration::MAX);
    }
}
