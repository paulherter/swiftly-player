//! The words for a failed tune, in the user's language, resolved in the core so every shell shows the same line.
// l10n:key-fns plain

use swiftly_l10n::{Arg, Translator};
use swiftly_livetv::{EndFailure, TuneFailure};

/// What the shell shows for a failed tune: one short line and, sometimes, who holds the tuner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TuneFailureText {
    /// The line.
    pub text: String,
    /// A second line (who holds the tuner); `None` when there is nothing more to say.
    pub detail: Option<String>,
}

/// The text of a failed tune.
#[must_use]
pub fn tune_failure_text(t: &Translator, failure: &TuneFailure) -> TuneFailureText {
    let plain = |key: &str| TuneFailureText {
        text: t.t(key),
        detail: None,
    };
    match failure {
        TuneFailure::TunerBusy {
            holder: Some(holder),
            ..
        } => TuneFailureText {
            text: t.t("Alle Tuner sind belegt."),
            detail: Some(t.t_args("Belegt von %@", &[Arg::from(holder.as_str())])),
        },
        // Jellyfin answers a busy tuner and a dead source alike (J9).
        TuneFailure::TunerBusy { holder: None, .. } => plain("Tuner belegt oder Quelle gestört"),
        TuneFailure::SourceDown => plain("Der Server kommt an die Quelle nicht ran."),
        TuneFailure::NotFound => plain("Sender nicht gefunden"),
        TuneFailure::Denied => plain("Keine Berechtigung für diesen Sender"),
        TuneFailure::SessionExpired => plain("Die Anmeldung gilt nicht mehr."),
        TuneFailure::Timeout => plain("Zeitüberschreitung."),
        TuneFailure::Server(_) => plain("Der Server hat einen Fehler gemeldet."),
        TuneFailure::Offline => plain("Kein Netz"),
        TuneFailure::Stale => plain("Verbindung unterbrochen"),
    }
}

/// The text of a failed tune after the user tried to end the other stream: a refusal takes the second line, so the press is
/// answered. Any other failure keeps its own words.
#[must_use]
pub fn tune_failure_text_after_end(
    t: &Translator,
    failure: &TuneFailure,
    refused: Option<EndFailure>,
) -> TuneFailureText {
    let mut text = tune_failure_text(t, failure);
    if let (TuneFailure::TunerBusy { .. }, Some(refused)) = (failure, refused) {
        text.detail = Some(t.t(refused.text_key()));
    }
    text
}
