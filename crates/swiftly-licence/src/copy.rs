//! What a problem says on screen. The German sentence is the key of the catalogue, as everywhere.
//! These sentences are in the store builds: no price, no website, no other way to buy.

use crate::wire::Problem;

/// A sentence; `%@` in it stands for `date` (Unix seconds), which the host writes the way the system does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sentence {
    pub key: &'static str,
    pub date: Option<i64>,
}

// l10n:key-fns say say_on word
const fn say(key: &'static str) -> Sentence {
    Sentence { key, date: None }
}

/// A sentence with a day in it.
#[cfg(any(feature = "give", feature = "receive"))]
const fn say_on(key: &'static str, date: i64) -> Sentence {
    Sentence {
        key,
        date: Some(date),
    }
}

/// A single word of the catalogue.
#[cfg(feature = "give")]
const fn word(key: &'static str) -> &'static str {
    key
}

/// What a device is called that gave no name for itself.
#[cfg(feature = "give")]
pub fn kind(class: crate::device::DeviceClass) -> &'static str {
    use crate::device::DeviceClass as C;
    match class {
        C::Iphone => word("Handy"),
        // A phone or a tablet, nobody knows which. The word names a foreign system, so the versions of Apple's store,
        // the only ones without the receiving side, do not have it.
        #[cfg(feature = "receive")]
        C::Android => word("Android-Gerät"),
        #[cfg(not(feature = "receive"))]
        C::Android => word("Gerät"),
        C::Ipad => word("Tablet"),
        C::AppleTv | C::AndroidTv => word("Fernseher"),
        C::Mac | C::Linux | C::Windows => word("Computer"),
        C::Engine => word("Server"),
    }
}

/// What a device is called where it is only named: its own name, else its kind. `tr` translates.
#[cfg(feature = "give")]
pub fn called(
    class: crate::device::DeviceClass,
    name: Option<&str>,
    tr: impl Fn(&str) -> String,
) -> String {
    name.map_or_else(|| tr(kind(class)), str::to_owned)
}

/// What a device is called in a list: with the app it is, since Player and Music on one computer stand there twice.
#[cfg(feature = "give")]
pub fn listed(device: &crate::wire::Connected, tr: impl Fn(&str) -> String) -> String {
    use crate::wire::AskingApp;
    let name = called(device.platform, device.name.as_deref(), tr);
    match device.app {
        Some(AskingApp::Player) => format!("{name} \u{b7} Swiftly Player"),
        Some(AskingApp::Music) => format!("{name} \u{b7} Swiftly Music"),
        Some(AskingApp::Engine) | None => name,
    }
}

/// What a device is called in the question before it is connected. The name comes from the other device and can claim
/// anything, so the kind the service knows always stands there too, and first.
#[cfg(feature = "give")]
pub fn asked(
    class: crate::device::DeviceClass,
    name: Option<&str>,
    tr: impl Fn(&str) -> String,
) -> String {
    let kind = tr(kind(class));
    match name {
        Some(name) if name != kind => format!("{kind} \u{b7} {name}"),
        _ => kind,
    }
}

/// The sentence on the device that has the support.
#[cfg(feature = "give")]
pub fn giving(problem: Problem) -> Sentence {
    match problem {
        Problem::NotACode => say("Der Code hat acht Zeichen. Schau noch mal aufs andere Gerät."),
        Problem::UnknownCode => say("Den Code gibt es nicht. Schau noch mal aufs andere Gerät."),
        Problem::CodeExpired => {
            say("Der Code ist abgelaufen. Hol dir auf dem anderen Gerät einen neuen.")
        }
        Problem::CodeUsed => {
            say("Der Code wurde schon benutzt. Hol dir auf dem anderen Gerät einen neuen.")
        }
        Problem::PlaceTaken {
            move_after: Some(date),
        } => say_on(
            "Zwei solche Geräte sind schon verbunden. Entferne eins unter „Verbundene Geräte“ oder tausch es ab dem %@.",
            date,
        ),
        Problem::PlaceTaken { .. } => {
            say("Gerade wurde schon so ein Gerät verbunden. Gib den Code noch mal ein.")
        }
        Problem::PlaceReserved => {
            say("Dieses Gerät braucht keinen Code. Nimm dort denselben Apple Account.")
        }
        Problem::NoPurchase => say(
            "Auf diesem Gerät gibt es keinen eigenen Kauf. Scann den Code mit dem Gerät, auf dem du gekauft hast.",
        ),
        // Only a version that knows purchases of the website can hear this, so only it has the sentence.
        #[cfg(feature = "web-purchase")]
        Problem::SourceNotAccepted => {
            say("Swiftly aus dem Play Store kann diesen Kauf nicht übernehmen.")
        }
        Problem::ProofRefused | Problem::NotAllowed => say(
            "Dein Kauf ließ sich nicht bestätigen. Stell ihn wieder her und versuch es noch mal.",
        ),
        other => common(other),
    }
}

/// The sentence on the device that shows the code.
#[cfg(feature = "receive")]
pub fn receiving(problem: Problem) -> Sentence {
    match problem {
        Problem::CodeExpired | Problem::UnknownCode => {
            say("Der Code war zu lange offen. Hol dir einfach einen neuen.")
        }
        other => common(other),
    }
}

/// Why the support of this device ended.
#[cfg(feature = "receive")]
pub fn lapse(why: crate::standing::Lapse) -> Sentence {
    use crate::standing::Lapse;
    match why {
        Lapse::Expired => {
            say("Dein Abo ist abgelaufen. Verlängerst du es, geht es hier von selbst weiter.")
        }
        Lapse::Refunded => common(Problem::Refunded),
        Lapse::Removed => common(Problem::Removed),
    }
}

/// Why the support of this device ended although nobody ended it: its licence is gone ([`crate::hold::Hold::Lost`]).
#[cfg(feature = "receive")]
pub fn lost() -> Sentence {
    say("Die Verbindung zu deinem anderen Gerät ist weg. Verbinde dieses Gerät neu.")
}

#[cfg(any(feature = "give", feature = "receive"))]
fn common(problem: Problem) -> Sentence {
    match problem {
        Problem::PlaceWait { after } => say_on(
            "Diese Geräteart wurde zu oft gewechselt. Ab dem %@ geht es wieder.",
            after,
        ),
        Problem::TestPurchase => say("Mit einem Testkauf geht das Verbinden nicht."),
        Problem::Refunded => say("Der Kauf wurde erstattet."),
        Problem::Ended => say("Dein Abo ist abgelaufen."),
        Problem::Removed => say("Dieses Gerät wurde entfernt. Verbinde es neu."),
        Problem::UnknownDevice => say("Dieses Gerät ist schon entfernt."),
        Problem::TooManyTries { .. } => say("Zu viele Versuche. Warte ein paar Minuten."),
        Problem::Unreachable => {
            say("Verbinden geht gerade nicht. Prüf dein Internet und versuch es noch mal.")
        }
        Problem::SecureStore => {
            say("Swiftly kommt nicht an den sicheren Speicher dieses Geräts. Starte das Gerät neu.")
        }
        Problem::Clock => {
            say("Die Uhr dieses Geräts geht falsch. Stell sie und versuch es noch mal.")
        }
        _ => say("Das hat nicht geklappt."),
    }
}
