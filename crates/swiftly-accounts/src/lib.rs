//! Saved accounts of the Swiftly core, ported from `AccountBundle.swift`, `ServerBundles.swift`
//! and `AccountSwitchCurve.swift`.
//!
//! The crate knows no keychain and no file: [`SecretStore`] is the seam the host implements
//! (same shape as the foreign trait in `swiftly-uniffi`). JSON keys are the Swift Codable keys
//! (`konten`, `aktiveKennung`), so a bundle written by the app reads here and back.
#![deny(missing_docs)]

mod account;
mod bundle;
mod bundles;
mod curve;
mod flow;
mod session;
mod store;

pub use account::{Account, identity_of_address};
pub use bundle::AccountBundle;
pub use bundles::{
    POINTER_KEY, ServerBundles, SignInHint, SignInRow, StartState, bundle_storage_key,
};
pub use curve::AccountSwitchCurve;
pub use flow::{
    AddOutcome, CameFrom, RevokedOutcome, add_account, is_last_of_server, server_is_unused,
    settle_session, sign_out_revoked,
};
pub use session::{Session, SessionEvent, SignInMethod};
pub use store::{
    MemorySecretStore, SecretRead, SecretStore, load_bundles, refresh_bundles, save_bundles,
    save_or_put_back, waiting_names,
};
