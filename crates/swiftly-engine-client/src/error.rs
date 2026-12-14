use swiftly_net::ErrorKind;
use swiftly_proto::v1::ErrorBody;

/// The stable `code` of a v1 error body (`docs/api-v1-errors.md`). New codes may appear, so unknown
/// words are kept as [`ApiCode::Other`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiCode {
    /// 404.
    NotFound,
    /// 403.
    Forbidden,
    /// 401.
    Unauthorized,
    /// 400.
    InvalidRequest,
    /// 413.
    PayloadTooLarge,
    /// 415.
    UnsupportedMediaType,
    /// 429.
    RateLimited,
    /// 503, busy.
    Overloaded,
    /// 503, media folder not reachable.
    Offline,
    /// 502.
    ExternalFailed,
    /// 507.
    DiskFull,
    /// 410: the sync cursor is too old, start a full sync.
    CursorExpired,
    /// 409: the server restarted, send the capability profile again.
    CapabilitiesUnknown,
    /// 500.
    Internal,
    /// A code this client does not know.
    Other(String),
}

impl ApiCode {
    /// Maps the `code` word of an error body.
    pub fn from_code(code: &str) -> Self {
        match code {
            "not_found" => Self::NotFound,
            "forbidden" => Self::Forbidden,
            "unauthorized" => Self::Unauthorized,
            "invalid_request" => Self::InvalidRequest,
            "payload_too_large" => Self::PayloadTooLarge,
            "unsupported_media_type" => Self::UnsupportedMediaType,
            "rate_limited" => Self::RateLimited,
            "overloaded" => Self::Overloaded,
            "offline" => Self::Offline,
            "external_failed" => Self::ExternalFailed,
            "disk_full" => Self::DiskFull,
            "cursor_expired" => Self::CursorExpired,
            "capabilities_unknown" => Self::CapabilitiesUnknown,
            "internal" => Self::Internal,
            other => Self::Other(other.to_string()),
        }
    }
}

/// What an Engine call can fail with.
#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    /// A call that needs a sign-in was made without a token.
    NotSignedIn,
    /// The server address or a path could not be turned into a request address.
    InvalidUrl,
    /// The request did not get through (network, certificate, timeout).
    Transport(ErrorKind),
    /// The Engine answered with a v1 error body.
    Api {
        /// HTTP status.
        status: u16,
        /// The mapped `code`.
        code: ApiCode,
        /// The whole body (`message`, `requestId`).
        body: ErrorBody,
    },
    /// A non-2xx answer that is not a v1 error body (a gateway, a proxy).
    Status {
        /// HTTP status.
        status: u16,
        /// First bytes of the answer as text.
        body: Option<String>,
    },
    /// A 2xx answer that does not decode; the decoder's text, for the log only.
    Decode(String),
}

impl EngineError {
    /// The v1 error code, if the Engine sent one.
    pub fn code(&self) -> Option<&ApiCode> {
        match self {
            Self::Api { code, .. } => Some(code),
            _ => None,
        }
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotSignedIn => f.write_str("not signed in"),
            Self::InvalidUrl => f.write_str("invalid server address"),
            Self::Transport(e) => write!(f, "transport: {e:?}"),
            Self::Api { status, body, .. } => write!(f, "{status} {}: {}", body.code, body.message),
            Self::Status { status, .. } => write!(f, "unexpected status {status}"),
            Self::Decode(e) => write!(f, "decode: {e}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<ErrorKind> for EngineError {
    fn from(e: ErrorKind) -> Self {
        Self::Transport(e)
    }
}
