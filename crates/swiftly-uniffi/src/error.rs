use std::fmt;

use swiftly_net::ErrorKind;

/// Every async export returns this: a cancelled Swift `Task` surfaces as `CancellationError`
/// in Swift, so a call must be able to throw (see the xtask patch of the generated Swift).
#[derive(Debug, uniffi::Error)]
pub enum CoreError {
    /// The thing being observed is gone.
    Closed,
    /// Anything else, with a message that never contains a secret.
    Failed {
        /// What went wrong.
        message: String,
    },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("closed"),
            Self::Failed { message } => write!(f, "failed: {message}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl CoreError {
    /// A failed page call of the Compose shells: the message starts with the cause's word (`abgelehnt`, `offline`, ...),
    /// so a refused token is not shown as "the server went dark" (`swiftly_vm::legacy_failure_message`).
    #[must_use]
    pub fn page(kind: &ErrorKind) -> Self {
        Self::Failed {
            message: swiftly_vm::legacy_failure_message(kind),
        }
    }
}

impl From<ErrorKind> for CoreError {
    fn from(kind: ErrorKind) -> Self {
        Self::Failed {
            message: format!("{kind:?}"),
        }
    }
}
