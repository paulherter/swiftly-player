//! Support once, have it on all your own devices: the shared core of every platform.
//!
//! - [`device`]: the key pair of this installation, the id made from it, the device classes.
//! - [`codes`]: the short code and the text of the QR code.
//! - [`wire`]: requests, answers and error words of the service. The only file that knows the wire format.
//! - [`call`]: one signed exchange with the service (time limit, clock correction).
//! - [`key`]: the licence bound to this device, checked offline (`receive`).
//! - [`standing`]: whether the licence counts, one enum and one `reduce()` (`receive`).
//! - [`hold`]: what the app's status remembers of a received support, and what happens when its licence is gone
//!   (`receive`).
//! - [`receive`]: this device shows a code and becomes a supporter (`receive`).
//! - [`copy`]: what a problem says on screen.
//! - [`target`]: which service this build talks to.
//! - [`give`]: this device confirms a code, lists and removes devices (`give`).

pub mod call;
pub mod codes;
#[cfg(any(feature = "give", feature = "receive"))]
pub mod copy;
pub mod device;
#[cfg(feature = "give")]
pub mod give;
#[cfg(feature = "receive")]
pub mod hold;
#[cfg(feature = "receive")]
pub mod key;
#[cfg(feature = "receive")]
pub mod receive;
#[cfg(feature = "receive")]
pub mod standing;
pub mod target;
pub mod wire;

/// Where the service lives.
pub const SERVICE: &str = "https://pass.swiftlyplayer.com";
