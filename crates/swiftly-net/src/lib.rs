//! The network seam of the Swiftly core.
//!
//! * [`HttpTransport`]: one async call, request in, response out. Every client
//!   (Jellyfin, Emby, later Plex and Seerr) is generic over it.
//! * [`ReqwestTransport`] (feature `reqwest`, default): reqwest with rustls and the
//!   platform certificate verifier, cookies, the timeouts of
//!   `NetworkSession.swift` and its own redirect rules.
//! * [`MockTransport`]: replays recorded fixtures and records what was asked,
//!   for tests that never touch a network.
//! * [`ErrorKind`]: the error cases of `JellyfinError` without any user text.
#![deny(missing_docs)]

#[cfg(feature = "reqwest")]
mod cookies;
mod error;
mod http;
mod layer;
mod mock;
mod reach;
pub mod redact;
mod redirects;
mod refusal;
#[cfg(feature = "reqwest")]
mod reqwest_transport;
mod scheme_policy;
mod server_move;
mod sign_in;
mod starting;
mod transport;

pub use error::{
    CertificateReason, ErrorKind, ErrorTopic, NOT_TLS_ERRSSL_CODES, TransportReason,
    certificate_reason, peer_is_not_tls, url_error,
};
pub use http::{BodyStream, HttpRequest, HttpResponse, HttpStream, Method};
#[cfg(feature = "reqwest")]
pub use layer::TokioTimer;
pub use layer::{
    LayerConfig, LayeredTransport, NetCounters, NetEvent, NetEventKind, NetMetrics, Priority,
    RequestOptions, Scoped, Timer, scoped, scoped_options,
};
pub use mock::{MockTransport, Recorded};
pub use reach::{Reach, reach};
pub use redirects::{HopAnswer, MAX_REDIRECTS, WHOLE_WAY, follow};
pub use refusal::{note_refusal, refusal_sentence, refusal_sentence_in};
#[cfg(feature = "reqwest")]
pub use reqwest_transport::{
    ReqwestTransport, TlsOptions, TransportConfig, map_error as map_reqwest_error, pem_certificates,
};
pub use scheme_policy::{
    HostKind, InsecureChoice, SchemeFallback, host_kind, scheme_fallback, starts_on_http,
};
pub use server_move::{ServerMove, same_server};
pub use sign_in::carries_sign_in;
pub use starting::{
    is_starting, may_be_starting, note_start, says_starting, server_starting, starting_wait,
};
pub use transport::HttpTransport;
pub use url::Url;

pub use sign_in::without_sign_in;
