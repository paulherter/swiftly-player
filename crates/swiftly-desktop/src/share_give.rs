//! "Verbundene Geräte" on Windows and Linux: the owner of a key looks at the code of another device, says yes, and that
//! device has the looks as well; the list shows and removes them. Rules, states and problem texts are `swiftly-licence`;
//! the page talks to [`GiveLink`], the real app to [`LiveGive`] over the Core runtime. Only with the feature `share`.

use std::sync::{Arc, Mutex, PoisonError};

use swiftly_licence::call::Service;
use swiftly_licence::codes;
use swiftly_licence::copy::{self, Sentence};
use swiftly_licence::device::DeviceClass;
use swiftly_licence::give::{Devices, GiveState, Giver};
use swiftly_licence::target;
use swiftly_licence::wire::{Again, Connected, Problem, Proof};
use swiftly_livetv::time::ZoneOffset;
use swiftly_vm::Shared;

use crate::live::Core;
use crate::net::AppTransport;

/// A connected device as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// The id it is removed by.
    pub id: String,
    /// The symbol of its kind.
    pub symbol: &'static str,
    /// Its name.
    pub name: String,
    /// "Verbunden am 3. Januar 2027".
    pub since: String,
    /// It is being removed right now.
    pub leaving: bool,
}

/// The list of connected devices. One look per case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ListStep {
    /// Being read.
    #[default]
    Loading,
    /// The devices, possibly none.
    Shown(Vec<Device>),
    /// Not read, and why.
    Failed(String),
}

/// Where connecting another device stands. One look per case.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CodeStep {
    /// The code is being typed.
    #[default]
    Entering,
    /// The device behind the code is being looked up.
    Looking,
    /// "Dieses Gerät verbinden?"
    Confirm {
        /// The symbol of its kind.
        symbol: &'static str,
        /// The device, and that one has to leave for it.
        line: String,
        /// The devices one of which leaves for it, chosen by the owner; empty = nobody has to.
        replaces: Vec<Device>,
    },
    /// The owner said yes; it is being connected.
    Connecting {
        /// The symbol of its kind.
        symbol: &'static str,
        /// What the page says meanwhile.
        line: String,
    },
    /// It is connected.
    Done {
        /// The symbol of its kind.
        symbol: &'static str,
        /// What the page says about it.
        line: String,
    },
    /// It did not work.
    Failed {
        /// What the page says about it.
        why: String,
        /// What "again" does.
        again: Again,
    },
}

/// What the pages show.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GiveNow {
    /// The list of devices.
    pub list: ListStep,
    /// Connecting another one.
    pub step: CodeStep,
    /// Why the last device could not be removed.
    pub problem: Option<String>,
}

/// Which of the two pages is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GivePage {
    /// "Verbundene Geräte".
    List,
    /// "Gerät verbinden".
    Code,
}

/// What the support page draws of it.
#[derive(Clone, Default, PartialEq)]
pub struct GiveView {
    /// This device has a purchase of its own, so it can give.
    pub gives: bool,
    /// The page that is open, if any.
    pub page: Option<GivePage>,
    /// What the pages show.
    pub now: GiveNow,
    /// The code as typed.
    pub code: String,
    /// The id of the device the owner chose to replace.
    pub leaves: Option<String>,
    /// The code field has the keyboard.
    pub focus: bool,
    /// What the editor of the code field shows.
    pub edit: Option<swiftly_text::Display>,
    /// The device "Entfernen" asks about, and where the question hangs.
    pub ask: Option<String>,
    /// The spot that question hangs under.
    pub ask_at: Option<(f32, f32)>,
}

/// Giving as the support page uses it.
pub trait GiveLink {
    /// The current state (polled every frame while a page of it is open).
    fn state(&self) -> GiveNow;
    /// Reads the list anew.
    fn load(&self);
    /// Takes the device `id` off.
    fn remove(&self, id: &str);
    /// Looks at the device behind a code.
    fn look(&self, code: &str);
    /// The owner said yes to the device on screen; `replace` is the id of the one that leaves for it.
    fn confirm(&self, replace: Option<&str>);
    /// The owner said no, or left.
    fn close(&self);
}

/// What a field for the code keeps of the typed text. A pasted link carries the code behind its "#".
pub fn typed_code(text: &str) -> String {
    text.rsplit('#')
        .next()
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(codes::LENGTH)
        .collect()
}

fn symbol(class: DeviceClass) -> &'static str {
    use DeviceClass as C;
    match class {
        C::Iphone | C::Android => "device-mobile",
        C::Ipad => "device-tablet",
        C::AppleTv | C::AndroidTv => "television",
        C::Mac | C::Linux | C::Windows => "laptop",
        C::Engine => "hard-drives",
    }
}

fn called(class: DeviceClass, name: Option<&str>) -> String {
    copy::called(class, name, swiftly_l10n::t)
}

/// In the question the kind of the device always stands with its name.
fn asked(class: DeviceClass, name: Option<&str>) -> String {
    copy::asked(class, name, swiftly_l10n::t)
}

/// "3. Januar 2027", in the zone of this device.
fn day(seconds: i64) -> String {
    let zone = crate::live_tv::DeviceZone.offset_minutes(seconds.saturating_mul(1000));
    let days = seconds
        .saturating_add(i64::from(zone) * 60)
        .div_euclid(86_400);
    let (y, m, d) = civil(days);
    crate::live_person::long_date(
        &format!("{y:04}-{m:02}-{d:02}"),
        &swiftly_l10n::current_locale(),
    )
    .unwrap_or_default()
}

/// Year, month and day of a count of days since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

fn sentence(s: Sentence) -> String {
    match s.date {
        Some(date) => swiftly_l10n::t_args(s.key, &[day(date).into()]),
        None => swiftly_l10n::t(s.key),
    }
}

fn list(devices: Devices) -> ListStep {
    match devices {
        Devices::Loading => ListStep::Loading,
        Devices::Failed(problem) => ListStep::Failed(sentence(copy::giving(problem))),
        Devices::Shown { devices, leaving } => ListStep::Shown(rows(devices, leaving.as_deref())),
    }
}

fn rows(devices: Vec<Connected>, leaving: Option<&str>) -> Vec<Device> {
    devices
        .into_iter()
        .map(|d| Device {
            symbol: symbol(d.platform),
            name: copy::listed(&d, swiftly_l10n::t),
            since: swiftly_l10n::t_args("Verbunden am %@", &[day(d.added).into()]),
            leaving: leaving == Some(d.device_id.as_str()),
            id: d.device_id,
        })
        .collect()
}

fn step(state: GiveState) -> CodeStep {
    match state {
        GiveState::Idle => CodeStep::Entering,
        GiveState::Looking => CodeStep::Looking,
        GiveState::Confirm {
            class,
            name,
            replaces,
        } => {
            let name = asked(class, name.as_deref());
            CodeStep::Confirm {
                symbol: symbol(class),
                line: if replaces.is_empty() {
                    name
                } else {
                    swiftly_l10n::t_args(
                        "%@. Zwei solche Geräte sind schon verbunden. Welches soll es ersetzen?",
                        &[name.into()],
                    )
                },
                replaces: rows(replaces, None),
            }
        }
        GiveState::Connecting { class, name } => CodeStep::Connecting {
            symbol: symbol(class),
            line: asked(class, name.as_deref()),
        },
        GiveState::Done { class, name } => CodeStep::Done {
            symbol: symbol(class),
            line: swiftly_l10n::t_args(
                "%@ hat jetzt deine Looks und Icons.",
                &[called(class, name.as_deref()).into()],
            ),
        },
        GiveState::Failed(problem) => CodeStep::Failed {
            why: sentence(copy::giving(problem)),
            again: problem.again(),
        },
    }
}

/// No network (the demo, goldens): a fixed state that every step moves on at once.
#[derive(Default)]
pub struct ScriptedGive(pub Arc<Mutex<GiveNow>>);

impl ScriptedGive {
    fn change(&self, change: impl FnOnce(&mut GiveNow)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl GiveLink for ScriptedGive {
    fn state(&self) -> GiveNow {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
    fn load(&self) {
        self.change(|now| {
            if !matches!(now.list, ListStep::Shown(_)) {
                now.list = ListStep::Shown(Vec::new());
            }
        });
    }
    fn remove(&self, id: &str) {
        self.change(|now| {
            if let ListStep::Shown(devices) = &mut now.list {
                devices.retain(|d| d.id != id);
            }
        });
    }
    fn look(&self, code: &str) {
        let known = codes::from_text(code).is_some();
        self.change(|now| {
            now.step = step(if known {
                GiveState::Confirm {
                    class: DeviceClass::AndroidTv,
                    name: None,
                    replaces: Vec::new(),
                }
            } else {
                GiveState::Failed(Problem::NotACode)
            });
        });
    }
    fn confirm(&self, replace: Option<&str>) {
        self.change(|now| {
            let class = DeviceClass::AndroidTv;
            now.step = step(GiveState::Done { class, name: None });
            let new = Device {
                id: "scripted".to_owned(),
                symbol: symbol(class),
                name: called(class, None),
                since: swiftly_l10n::t_args("Verbunden am %@", &[day(1_798_000_000).into()]),
                leaving: false,
            };
            match &mut now.list {
                ListStep::Shown(devices) => {
                    devices.retain(|d| Some(d.id.as_str()) != replace);
                    devices.insert(0, new);
                }
                other => *other = ListStep::Shown(vec![new]),
            }
        });
    }
    fn close(&self) {
        self.change(|now| now.step = CodeStep::Entering);
    }
}

type Run = Giver<Shared<AppTransport>>;

fn run(core: &Core) -> Option<Arc<Run>> {
    let address = target::address();
    core.support_giver.get(&address, || {
        let wall = Arc::new(|| crate::support_key::wall_ms() / 1000);
        let service = Service::new(Shared(Arc::clone(&core.net)), &address, wall)?;
        Some(Giver::new(service, Arc::clone(&core.secrets)))
    })
}

/// The purchase of this device: the key that counts here. A support from another device cannot be passed on.
fn proofs(core: &Core) -> Vec<Proof> {
    let store = crate::support_card::Shared(Arc::clone(&core.settings));
    crate::support_key::own_key(&store, crate::support_key::wall_ms())
        .map(|key| Proof::Web { key })
        .into_iter()
        .collect()
}

/// At start, in the background: the connected devices live on with the key of this device. The core sends nothing when
/// there are none, and at most once a day. A lifetime key is sent as well: it may have taken the place of a monthly one.
pub fn renew_at_start(core: &Core) {
    let proof = proofs(core);
    if proof.is_empty() {
        return;
    }
    if let Some(run) = run(core) {
        core.spawn(async move {
            run.renew(&proof).await;
        });
    }
}

/// The real thing over the Core runtime.
pub struct LiveGive {
    core: Arc<Core>,
    run: Option<Arc<Run>>,
    problem: Arc<Mutex<Option<String>>>,
}

impl LiveGive {
    /// Giving with the purchase of this device.
    pub fn new(core: Arc<Core>) -> LiveGive {
        let run = run(&core);
        LiveGive {
            core,
            run,
            problem: Arc::default(),
        }
    }

    fn trouble(&self, text: Option<String>) {
        *self.problem.lock().unwrap_or_else(PoisonError::into_inner) = text;
    }
}

impl GiveLink for LiveGive {
    fn state(&self) -> GiveNow {
        let Some(run) = &self.run else {
            return GiveNow {
                list: list(Devices::Failed(Problem::Unexpected)),
                ..GiveNow::default()
            };
        };
        GiveNow {
            list: list(run.devices()),
            step: step(run.state()),
            problem: self
                .problem
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        }
    }

    fn load(&self) {
        self.trouble(None);
        let Some(run) = self.run.clone() else { return };
        let proof = proofs(&self.core);
        run.loading();
        self.core.spawn(async move {
            run.load(&proof).await;
        });
    }

    fn remove(&self, id: &str) {
        self.trouble(None);
        let Some(run) = self.run.clone() else { return };
        if !run.removing(id) {
            return;
        }
        let (proof, id) = (proofs(&self.core), id.to_owned());
        let problem = Arc::clone(&self.problem);
        self.core.spawn(async move {
            if let Err(why) = run.remove(&proof, &id).await {
                *problem.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(sentence(copy::giving(why)));
            }
        });
    }

    fn look(&self, code: &str) {
        let Some(run) = self.run.clone() else { return };
        let (proof, code) = (proofs(&self.core), code.to_owned());
        self.core.spawn(async move {
            run.look(&code, proof).await;
        });
    }

    fn confirm(&self, replace: Option<&str>) {
        let Some(run) = self.run.clone() else { return };
        let (proof, replace) = (proofs(&self.core), replace.map(str::to_owned));
        self.core.spawn(async move {
            // The new device belongs on the list, also when the page was left meanwhile.
            if matches!(
                run.confirm(replace.as_deref()).await,
                GiveState::Done { .. }
            ) {
                run.load(&proof).await;
            }
        });
    }

    fn close(&self) {
        if let Some(run) = &self.run {
            run.close();
        }
    }
}

impl Drop for LiveGive {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use swiftly_licence::wire::AskingApp;

    #[test]
    fn a_field_keeps_eight_characters_and_reads_a_pasted_link() {
        assert_eq!(typed_code("abcd-efgh"), "ABCDEFGH");
        assert_eq!(typed_code(" ab cd efgh99"), "ABCDEFGH");
        assert_eq!(typed_code(&codes::qr_text("ABCDEFGH")), "ABCDEFGH");
        assert_eq!(typed_code("swiftly://t#ABCDEFGH"), "ABCDEFGH");
        assert_eq!(typed_code("ä"), "");
    }

    #[test]
    fn a_day_is_read_from_the_seconds() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(-1), (1969, 12, 31));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(20_818), (2026, 12, 31));
    }

    #[test]
    fn a_device_without_a_name_is_called_by_its_kind_and_a_date_stands_in_its_sentence() {
        let CodeStep::Confirm { line, .. } = step(GiveState::Confirm {
            class: DeviceClass::Windows,
            name: None,
            replaces: Vec::new(),
        }) else {
            panic!("the question");
        };
        assert_eq!(line, swiftly_l10n::t("Computer"));
        let CodeStep::Confirm { line, replaces, .. } = step(GiveState::Confirm {
            class: DeviceClass::Windows,
            name: Some("Büro".to_owned()),
            replaces: vec![Connected {
                device_id: "a".to_owned(),
                platform: DeviceClass::Windows,
                name: None,
                app: Some(AskingApp::Music),
                added: 1_798_000_000,
            }],
        }) else {
            panic!("the question");
        };
        assert!(line.starts_with("Computer \u{b7} Büro. "), "{line}");
        assert!(
            replaces[0].name.ends_with(" \u{b7} Swiftly Music"),
            "{}",
            replaces[0].name
        );
        for text in [
            replaces[0].since.clone(),
            sentence(copy::giving(Problem::PlaceWait {
                after: 1_798_000_000,
            })),
        ] {
            assert!(text.contains("202") && !text.contains('%'), "{text}");
        }
    }

    #[test]
    fn the_device_being_removed_says_so_and_the_others_do_not() {
        let device = |id: &str| Connected {
            device_id: id.to_owned(),
            platform: DeviceClass::Linux,
            name: None,
            app: None,
            added: 1_798_000_000,
        };
        let ListStep::Shown(rows) = list(Devices::Shown {
            devices: vec![device("a"), device("b")],
            leaving: Some("b".to_owned()),
        }) else {
            panic!("the list");
        };
        assert_eq!(
            rows.iter().map(|r| r.leaving).collect::<Vec<_>>(),
            [false, true]
        );
        assert!(rows.iter().all(|r| !r.name.is_empty()));
    }

    #[test]
    fn a_failure_says_whether_the_same_code_can_be_tried_again() {
        let again = |p| match step(GiveState::Failed(p)) {
            CodeStep::Failed { again, why } => {
                assert!(!why.is_empty());
                again
            }
            other => panic!("{other:?}"),
        };
        assert_eq!(again(Problem::Unreachable), Again::SameCode);
        assert_eq!(again(Problem::CodeExpired), Again::NewCode);
        assert_eq!(again(Problem::NoPurchase), Again::Never);
        assert_eq!(again(Problem::SourceNotAccepted), Again::Never);
    }
}
