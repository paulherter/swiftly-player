//! Quick Connect, the approving side (`QuickConnect.swift`): this device is signed in and
//! authorizes the code another device shows.

use swiftly_net::{ErrorKind, HttpResponse, HttpTransport, Method, TransportReason};
use unicode_segmentation::UnicodeSegmentation;

use crate::client::{JellyfinClient, Query};

/// Jellyfin's 401 for Quick Connect switched off (`QuickConnectController`, the same sentence since 10.8), as a JSON string
/// or as plain text. It says nothing about the sign-in.
fn says_switched_off(response: &HttpResponse) -> bool {
    response.status == 401
        && String::from_utf8_lossy(&response.body)
            .trim()
            .trim_matches('"')
            .eq_ignore_ascii_case("Quick connect is disabled")
}

/// What the question for the signed-in user says about the sign-in.
enum SignIn {
    /// The server names the user: the token holds.
    Holds,
    /// The server refuses the token.
    Refused,
    /// No answer, or one that says neither.
    Unclear,
}

fn same_id(one: &str, other: &str) -> bool {
    one.replace('-', "")
        .eq_ignore_ascii_case(&other.replace('-', ""))
}

impl<T: HttpTransport> JellyfinClient<T> {
    /// `GET QuickConnect/Enabled` (`quickConnectAddBar`): whether the server offers Quick
    /// Connect at all. Jellyfin answers 200 with `true` or `false`, Emby 404. Any failure or a non-200 is `false`.
    pub async fn quick_connect_enabled(&self) -> bool {
        let Ok(req) = self.get("QuickConnect/Enabled", &Query::new()) else {
            return false;
        };
        let Ok(response) = self.execute(req).await else {
            return false;
        };
        response.status == 200
            && String::from_utf8_lossy(&response.body)
                .to_lowercase()
                .contains("true")
    }

    /// `POST QuickConnect/Authorize?code=` (`quickConnectShare`): approves a code shown on
    /// another device.
    ///
    /// No `userId` is sent: the signed-in user applies, and setting it would ask the server for
    /// access to that user (403 "Unknown user id"). A session is still required, without a
    /// token the call has no sender.
    ///
    /// # Errors
    /// [`ErrorKind::NotAuthenticated`] without a session; "Der Code ist zu kurz." for fewer than
    /// four characters; [`ErrorKind::QuickConnectExpired`] for a wrong or expired code: Jellyfin answers 404, the
    /// Engine a 401 without a word although the sign-in holds, others `false`;
    /// "Der Server hat die Freigabe abgelehnt." on 403; `QuickConnectDisabled` on a 401 that says so and on 503, unless the
    /// server says that it is starting; any other status as [`ErrorKind::Http`] with the first 200 bytes. A 401 that is left
    /// is a sign-in that ended; when the server does not say whether it did, "Der Server hat nicht geantwortet.".
    pub async fn quick_connect_share(&self, code: &str) -> Result<(), ErrorKind> {
        self.require_session()?;
        let clean = code.trim();
        if clean.graphemes(true).count() < 4 {
            return Err(ErrorKind::Transport(TransportReason::Other(
                swiftly_l10n::tr("Der Code ist zu kurz.").into(),
            )));
        }
        let q = Query::new().add("code", clean);
        let req = self.request("QuickConnect/Authorize", Method::Post, &q, None)?;
        let response = self.execute(req).await?;
        if response.status == 401 && !says_switched_off(&response) {
            match self.sign_in_state().await {
                SignIn::Holds => return Err(ErrorKind::QuickConnectExpired),
                SignIn::Unclear => {
                    return Err(ErrorKind::Transport(TransportReason::Other(
                        swiftly_l10n::tr("Der Server hat nicht geantwortet.").into(),
                    )));
                }
                SignIn::Refused => {}
            }
        }
        match response.status {
            200 => {
                if String::from_utf8_lossy(&response.body)
                    .to_lowercase()
                    .contains("false")
                {
                    return Err(ErrorKind::QuickConnectExpired);
                }
                Ok(())
            }
            404 => Err(ErrorKind::QuickConnectExpired),
            401 if says_switched_off(&response) => {
                Err(ErrorKind::Transport(TransportReason::QuickConnectDisabled))
            }
            403 => Err(ErrorKind::Transport(TransportReason::Other(
                swiftly_l10n::tr("Der Server hat die Freigabe abgelehnt.").into(),
            ))),
            503 if !swiftly_net::says_starting(&response) => {
                Err(ErrorKind::Transport(TransportReason::QuickConnectDisabled))
            }
            status => Err(ErrorKind::Http {
                status,
                body: response.text_prefix(200),
            }),
        }
    }

    /// Asks for the signed-in user.
    async fn sign_in_state(&self) -> SignIn {
        let Some(session) = self.current_session() else {
            return SignIn::Unclear;
        };
        let Ok(req) = self.get(&format!("Users/{}", session.user_id), &Query::new()) else {
            return SignIn::Unclear;
        };
        let Ok(response) = self.execute(req).await else {
            return SignIn::Unclear;
        };
        if response.refuses_sign_in() {
            return SignIn::Refused;
        }
        let named = response.status == 200
            && serde_json::from_slice::<serde_json::Value>(&response.body).is_ok_and(|user| {
                user["Id"]
                    .as_str()
                    .is_some_and(|id| same_id(id, &session.user_id))
            });
        if named {
            SignIn::Holds
        } else {
            SignIn::Unclear
        }
    }
}
