//! "Gerät verbinden" and "Verbundene Geräte" for the host: the device with the support looks at a code, asks the
//! owner, connects, lists and removes. Rules, states and sentences are `swiftly-licence`; the host draws one look per
//! case of [`ShareStep`] and hands in all current purchases of its store with every call.

use std::sync::Arc;

use swiftly_l10n::{Locale, Translator};
use swiftly_licence::call::Service;
use swiftly_licence::copy::{self, Sentence};
use swiftly_licence::device::DeviceClass;
use swiftly_licence::give::{Devices, GiveState, Giver};
use swiftly_licence::target;
use swiftly_licence::wire::{Again, Connected, Problem, Proof};

use crate::accounts::SecretsAdapter;
use crate::core::Core;
use crate::error::CoreError;
use crate::transport::ForeignTransport;

/// What kind of device it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShareDevice {
    Iphone,
    Ipad,
    Mac,
    AppleTv,
    Android,
    AndroidTv,
    Linux,
    Windows,
    /// A Swiftly Engine.
    Engine,
}

impl From<DeviceClass> for ShareDevice {
    fn from(c: DeviceClass) -> Self {
        match c {
            DeviceClass::Iphone => Self::Iphone,
            DeviceClass::Ipad => Self::Ipad,
            DeviceClass::Mac => Self::Mac,
            DeviceClass::AppleTv => Self::AppleTv,
            DeviceClass::Android => Self::Android,
            DeviceClass::AndroidTv => Self::AndroidTv,
            DeviceClass::Linux => Self::Linux,
            DeviceClass::Windows => Self::Windows,
            DeviceClass::Engine => Self::Engine,
        }
    }
}

impl From<ShareDevice> for DeviceClass {
    fn from(d: ShareDevice) -> Self {
        match d {
            ShareDevice::Iphone => Self::Iphone,
            ShareDevice::Ipad => Self::Ipad,
            ShareDevice::Mac => Self::Mac,
            ShareDevice::AppleTv => Self::AppleTv,
            ShareDevice::Android => Self::Android,
            ShareDevice::AndroidTv => Self::AndroidTv,
            ShareDevice::Linux => Self::Linux,
            ShareDevice::Windows => Self::Windows,
            ShareDevice::Engine => Self::Engine,
        }
    }
}

/// A sentence in the language of the app. With a `date` (Unix seconds) it contains one `%@` for it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ShareText {
    pub text: String,
    pub date: Option<f64>,
}

pub(crate) fn text(tr: &Translator, s: Sentence) -> ShareText {
    ShareText {
        text: tr.t(s.key),
        date: s.date.map(|d| d as f64),
    }
}

/// One purchase of this device's store. It is sent to be checked and never kept.
///
/// Hand in all current purchases, the running one first (four are sent at most). Apple: an ended subscription belongs
/// behind a newer purchase (`Transaction.latest(for:)`), only so the service knows the same supporter again.
#[derive(Clone, uniffi::Enum)]
pub enum SharePurchase {
    /// StoreKit 2: `Transaction` as `jwsRepresentation`.
    Apple { transaction: String },
    /// Play Billing: `getOriginalJson()` and `getSignature()`.
    Play { json: String, signature: String },
    /// The key stored on this device (direct builds only). It counts only when there is no store purchase.
    #[cfg(feature = "share-web")]
    Web { key: String },
}

fn proofs(purchases: Vec<SharePurchase>) -> Vec<Proof> {
    purchases
        .into_iter()
        .map(|p| match p {
            SharePurchase::Apple { transaction } => Proof::Apple { transaction },
            SharePurchase::Play { json, signature } => Proof::Play { json, signature },
            #[cfg(feature = "share-web")]
            SharePurchase::Web { key } => Proof::Web { key },
        })
        .collect()
}

/// What helps on after a problem with a code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ShareAgain {
    /// A button "try again" that sends the same code.
    SameCode,
    /// The field is emptied for another code.
    NewCode,
    /// Neither: trying again changes nothing.
    Never,
}

/// Where the sheet stands. `name`: what the device calls itself, or a word for its kind.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ShareStep {
    /// The code is typed.
    Idle,
    /// The code is being looked up.
    Looking,
    /// "Dieses Gerät verbinden?" `replaces`: both places of its kind are taken, and one of these devices leaves
    /// for it. The owner chooses which and hands its `id` to `confirm`; nobody is chosen beforehand. Empty = none has to.
    Confirm {
        device: ShareDevice,
        name: String,
        replaces: Vec<SharedDevice>,
    },
    Connecting {
        device: ShareDevice,
        name: String,
    },
    Done {
        device: ShareDevice,
        name: String,
    },
    Failed {
        why: ShareText,
        again: ShareAgain,
    },
}

/// One connected device.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SharedDevice {
    /// To hand back to `remove`.
    pub id: String,
    pub device: ShareDevice,
    /// What it calls itself, or a word for its kind; behind it the app ("PC · Swiftly Music").
    pub name: String,
    /// Since when, Unix seconds.
    pub since: f64,
}

/// The list of connected devices.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum SharedDevices {
    Loading,
    /// `leaving`: the `id` of the device being removed right now.
    List {
        devices: Vec<SharedDevice>,
        leaving: Option<String>,
    },
    Failed {
        why: ShareText,
    },
}

/// One per app.
#[derive(uniffi::Object)]
pub struct ShareModel {
    giver: Arc<Giver<ForeignTransport>>,
    tr: Translator,
}

pub(crate) fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0)
}

/// The service over the host's HTTP.
pub(crate) fn service(transport: ForeignTransport) -> Result<Service<ForeignTransport>, CoreError> {
    Service::new(transport, &target::address(), Arc::new(unix_now)).ok_or_else(|| {
        CoreError::Failed {
            message: "bad service address".to_owned(),
        }
    })
}

#[uniffi::export]
impl Core {
    /// Connecting devices to the support of this one.
    pub fn share_model(&self, locale: String) -> Result<Arc<ShareModel>, CoreError> {
        let secrets = Arc::new(SecretsAdapter::new(self.secrets_handle()));
        let service = service(self.transport_handle().foreign().clone())?;
        // The one of this app, in whatever language it is asked for.
        let giver = self
            .support_giver
            .get(&target::address(), || Some(Giver::new(service, secrets)));
        Ok(Arc::new(ShareModel {
            giver: giver.ok_or_else(|| CoreError::Failed {
                message: "no giver".to_owned(),
            })?,
            tr: Translator::new(Locale::parse(&locale)),
        }))
    }
}

/// The states of the core in the words of the app.
struct Words<'a>(&'a Translator);

impl Words<'_> {
    fn step(&self, state: GiveState) -> ShareStep {
        match state {
            GiveState::Idle => ShareStep::Idle,
            GiveState::Looking => ShareStep::Looking,
            GiveState::Confirm {
                class,
                name,
                replaces,
            } => ShareStep::Confirm {
                device: class.into(),
                name: self.asked(class, name),
                replaces: self.shared(replaces),
            },
            GiveState::Connecting { class, name } => ShareStep::Connecting {
                device: class.into(),
                name: self.asked(class, name),
            },
            GiveState::Done { class, name } => ShareStep::Done {
                device: class.into(),
                name: self.called(class, name),
            },
            GiveState::Failed(problem) => ShareStep::Failed {
                why: self.why(problem),
                again: match problem.again() {
                    Again::SameCode => ShareAgain::SameCode,
                    Again::NewCode => ShareAgain::NewCode,
                    Again::Never => ShareAgain::Never,
                },
            },
        }
    }

    fn list(&self, devices: Devices) -> SharedDevices {
        match devices {
            Devices::Loading => SharedDevices::Loading,
            Devices::Shown { devices, leaving } => SharedDevices::List {
                devices: self.shared(devices),
                leaving,
            },
            Devices::Failed(problem) => SharedDevices::Failed {
                why: self.why(problem),
            },
        }
    }

    fn shared(&self, devices: Vec<Connected>) -> Vec<SharedDevice> {
        devices
            .into_iter()
            .map(|d| SharedDevice {
                name: copy::listed(&d, |key| self.0.t(key)),
                id: d.device_id,
                device: d.platform.into(),
                since: d.added as f64,
            })
            .collect()
    }

    fn called(&self, class: DeviceClass, name: Option<String>) -> String {
        copy::called(class, name.as_deref(), |key| self.0.t(key))
    }

    /// In the question the kind of the device always stands with its name.
    fn asked(&self, class: DeviceClass, name: Option<String>) -> String {
        copy::asked(class, name.as_deref(), |key| self.0.t(key))
    }

    fn why(&self, problem: Problem) -> ShareText {
        text(self.0, copy::giving(problem))
    }
}

impl ShareModel {
    fn step(&self, state: GiveState) -> ShareStep {
        Words(&self.tr).step(state)
    }

    fn list(&self, devices: Devices) -> SharedDevices {
        Words(&self.tr).list(devices)
    }

    fn why(&self, problem: Problem) -> ShareText {
        Words(&self.tr).why(problem)
    }
}

#[uniffi::export]
impl ShareModel {
    pub fn state(&self) -> ShareStep {
        self.step(self.giver.state())
    }

    /// Looks at the device behind a typed code, a scanned QR code or an opened link.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn look(
        &self,
        code: String,
        purchases: Vec<SharePurchase>,
    ) -> Result<ShareStep, CoreError> {
        Ok(self.step(self.giver.look(&code, proofs(purchases)).await))
    }

    /// Someone without a purchase scanned a code: it waits half an hour while they buy; then `look` with the same code,
    /// nothing is scanned again. Answers with what went wrong, or nothing.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn hold(&self, code: String) -> Result<Option<ShareText>, CoreError> {
        Ok(self.giver.hold(&code).await.err().map(|p| self.why(p)))
    }

    /// The owner tapped "Verbinden". `replace`: the `id` of the device they chose, when `Confirm` names some; without it
    /// nothing happens then. Only does something while `Confirm` is on screen. Answers with what came of it,
    /// also when the sheet was closed meanwhile; then read the list again.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn confirm(&self, replace: Option<String>) -> Result<ShareStep, CoreError> {
        Ok(self.step(self.giver.confirm(replace.as_deref()).await))
    }

    /// The sheet was closed or the code is typed anew.
    pub fn close(&self) {
        self.giver.close();
    }

    /// The list as it stands. Show this after every call below: answers overtake each other, the core sorts them out.
    pub fn devices(&self) -> SharedDevices {
        self.list(self.giver.devices())
    }

    /// Right before `load`: "Erneut versuchen" shows at once that something happens. A list on screen stays.
    pub fn loading(&self) -> SharedDevices {
        self.list(self.giver.loading())
    }

    /// Reads the list anew.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn load(&self, purchases: Vec<SharePurchase>) -> Result<SharedDevices, CoreError> {
        Ok(self.list(self.giver.load(&proofs(purchases)).await))
    }

    /// Right before `remove`: the row shows that it is going. `false`: one is going already, call nothing.
    pub fn removing(&self, device_id: String) -> bool {
        self.giver.removing(&device_id)
    }

    /// Takes a device off the service and off the list. Answers with what went wrong, or nothing.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn remove(
        &self,
        device_id: String,
        purchases: Vec<SharePurchase>,
    ) -> Result<Option<ShareText>, CoreError> {
        Ok(self
            .giver
            .remove(&proofs(purchases), &device_id)
            .await
            .err()
            .map(|p| self.why(p)))
    }

    /// At start, with a monthly plan or more than one purchase: keeps connected devices alive. Sends nothing when no
    /// device was ever connected from here, and at most once a day.
    #[uniffi::method(async_runtime = "tokio")]
    pub async fn renew(&self, purchases: Vec<SharePurchase>) -> Result<bool, CoreError> {
        Ok(self.giver.renew(&proofs(purchases)).await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_question_every_host_shows_has_the_kind_of_the_device_in_it() {
        let tr = Translator::new(Locale::parse("de"));
        let (class, name) = (DeviceClass::AndroidTv, Some("Pauls iPhone".to_owned()));
        let asked = "Fernseher \u{b7} Pauls iPhone";
        let confirm = GiveState::Confirm {
            class,
            name: name.clone(),
            replaces: Vec::new(),
        };
        assert!(
            matches!(Words(&tr).step(confirm), ShareStep::Confirm { name, .. } if name == asked)
        );
        let connecting = GiveState::Connecting {
            class,
            name: name.clone(),
        };
        assert!(
            matches!(Words(&tr).step(connecting), ShareStep::Connecting { name, .. } if name == asked)
        );
        let nameless = GiveState::Confirm {
            class,
            name: None,
            replaces: Vec::new(),
        };
        assert!(
            matches!(Words(&tr).step(nameless), ShareStep::Confirm { name, .. } if name == "Fernseher")
        );
    }
}
