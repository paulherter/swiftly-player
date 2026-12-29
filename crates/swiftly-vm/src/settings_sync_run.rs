//! One run of the settings sync, for every host that is written in Rust: the Mac and the phones reach it through the
//! uniffi model (`SettingsSyncModel`), the Linux and Windows app calls it directly. The server's own display
//! preferences under the client name "Swiftly" carry the settings; the newer side wins as a whole set.
//!
//! * [`SettingsSyncCore::round`] is the exchange with the server (fetch, decide, write), over plain text values.
//! * [`StoreSync::run`] is the host side for a [`KeyValueStore`]: it reads the synced keys of the store, runs a round
//!   and writes what the server sent back into the store, with the same bookkeeping keys as `SettingsSyncRun.swift`.

use std::collections::BTreeMap;
use std::sync::Arc;

use swiftly_jellyfin::{OwnHeaders, PrefsReply, classify_prefs_status};
use swiftly_net::{ErrorKind, HttpRequest, HttpTransport, Method, Url};
use swiftly_settings::KeyValueStore;
use swiftly_sync::{Decision, DisplayPreferencesCopy, SettingsSync, Value};

use crate::{AccountRef, Host};

use swiftly_settings::sync::DISMISSED_NAME as DISMISSED;

/// The device's list value under a synced name (empty when not set or not a list).
fn local_list(local: &[(String, String)], name: &str) -> Vec<String> {
    local
        .iter()
        .find(|(n, _)| n == name)
        .and_then(|(_, t)| serde_json::from_str::<Vec<String>>(t).ok())
        .unwrap_or_default()
}

/// The server's list value under a synced name.
fn remote_list(remote: &swiftly_sync::settings::Remote, name: &str) -> Vec<String> {
    match remote.values.get(name) {
        Some(Value::List(l)) => l.clone(),
        _ => Vec::new(),
    }
}

/// Values the device takes from the server although its own document is newer: the union of the closed arrival
/// banners (when the server knows ids this device does not) and the entries that follow the server on a device without
/// its own value.
fn local_gaps(
    local: &[(String, String)],
    remote: &swiftly_sync::settings::Remote,
) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mine = local_list(local, DISMISSED);
    let union = swiftly_settings::sync::union_dismissed(&mine, &remote_list(remote, DISMISSED));
    if union != mine {
        out.insert(DISMISSED.to_owned(), Value::List(union).encoded());
    }
    for name in swiftly_settings::sync::ADOPT_IF_MISSING {
        if !local.iter().any(|(n, _)| n == name)
            && let Some(v) = remote.values.get(name)
        {
            out.insert(name.to_owned(), v.encoded());
        }
    }
    out
}

/// Whether a person entered this value of a setting that says where Seerr (or the music server beside it) is and how it is
/// looked for. The automatic search stores the address it finds under the same name; only the mode and the music server are
/// never written by anybody but a person. An address that does not say where it came from is not taken for a person's.
pub fn seerr_setting_is_by_hand(name: &str, text: &str) -> bool {
    name != "seerrServer"
        || swiftly_seerr::SeerrServerConfig::from_json(text.as_bytes())
            .is_some_and(|config| config.is_typed())
}

/// Where Seerr is, as the server's copy of the settings says.
fn place_of_seerr(
    remote: &swiftly_sync::settings::Remote,
) -> Option<swiftly_seerr::SeerrServerConfig> {
    let text = remote.values.get("seerrServer")?.encoded();
    swiftly_seerr::SeerrServerConfig::from_json(text.as_bytes())
}

/// Whether the server's Seerr settings still have to come to this profile (`remote_seen`: the server's change time at its
/// last run): a sign-out took them off the device (below zero), or it never met its server's copy here (`None`, or zero next
/// to a profile that has met its own). Until then nothing the app found or did by itself about Seerr goes out.
fn awaits_seerr(remote_seen: Option<f64>) -> bool {
    remote_seen.is_none_or(|t| t <= 0.0)
}

/// Whether `mine` is the Seerr at `theirs`: the same address, or the same host on https in place of http (every device moves
/// there by itself).
fn is_same_seerr(theirs: &str, mine: &str) -> bool {
    let host = |address: &str| {
        let url = Url::parse(address.trim()).ok()?;
        url.host_str().map(str::to_ascii_lowercase)
    };
    swiftly_seerr::same_address(theirs, mine)
        || swiftly_seerr::has_scheme(theirs, "http")
            && swiftly_seerr::has_scheme(mine, "https")
            && host(theirs).is_some_and(|h| host(mine) == Some(h))
}

/// The values of a device that still awaits the server's Seerr settings, without what it found by itself. `signed_in`: the
/// connection a person made here. The address the search had found for it is the person's from then on when the server's
/// copy names another one, or the two would not fit together. Where the server knows nothing of Seerr all of it goes out.
fn without_what_was_found(
    local: &[(String, String)],
    prefs: &BTreeMap<String, String>,
    remote: &swiftly_sync::settings::Remote,
    signed_in: Option<&swiftly_seerr::SeerrAccess>,
) -> Vec<(String, String)> {
    use swiftly_seerr::{SeerrServerConfig, same_address};
    let known =
        prefs.contains_key(SettingsSync::SEERR_KEY) || remote.values.contains_key("seerrServer");
    let theirs = place_of_seerr(remote);
    local
        .iter()
        .filter_map(|(name, text)| {
            let as_it_is = || Some((name.clone(), text.clone()));
            let is_seerrs = swiftly_settings::sync::NEVER_INHERITED.contains(&name.as_str());
            if !is_seerrs || !known || seerr_setting_is_by_hand(name, text) {
                return as_it_is();
            }
            let mine = SeerrServerConfig::from_json(text.as_bytes())?;
            // The address another device's search found, moved to https here.
            if theirs.as_ref().is_some_and(|theirs| {
                theirs.is_found()
                    && !same_address(&theirs.address, &mine.address)
                    && is_same_seerr(&theirs.address, &mine.address)
            }) {
                return as_it_is();
            }
            let access = signed_in.filter(|a| same_address(&mine.address, &a.address))?;
            match &theirs {
                Some(theirs) if same_address(&theirs.address, &access.address) => None,
                Some(_) => Some((name.clone(), SeerrServerConfig::of(access).to_json())),
                None => as_it_is(),
            }
        })
        .collect()
}

/// What becomes of `mine`, a connection the app made by itself while the server's Seerr settings are awaited: the server's
/// connection takes its place, else one to the address the server's copy names, where this device then signs in itself (no
/// cookie goes along). Where somebody disconnected it ends, also when the server still names an address. Only a server that
/// knows nothing of Seerr is told of it.
fn app_connection_step(
    prefs: &BTreeMap<String, String>,
    remote: &swiftly_sync::settings::Remote,
    mine: &swiftly_seerr::SeerrAccess,
) -> swiftly_sync::settings::SeerrStep {
    use swiftly_seerr::SeerrAccess;
    use swiftly_sync::settings::SeerrStep;
    let theirs = SettingsSync::seerr_step(prefs, None, false);
    if let SeerrStep::Adopt(Some(access), _) = &theirs {
        let same = is_same_seerr(&access.address, &mine.address) && access.headers == mine.headers;
        return if same { SeerrStep::Nothing } else { theirs };
    }
    // Disconnected on another device: nobody asked for a new connection since.
    if matches!(theirs, SeerrStep::Adopt(None, _)) {
        return theirs;
    }
    let place = place_of_seerr(remote)
        .filter(|place| place.trusted() && !is_same_seerr(&place.address, &mine.address));
    match place {
        Some(place) => {
            let access = SeerrAccess::new(&place.address, "", &place.headers);
            SeerrStep::Adopt(Some(access), remote.changed.unwrap_or(0.0))
        }
        // Something is there that this version cannot read.
        None if prefs.contains_key(SettingsSync::SEERR_KEY) => SeerrStep::Nothing,
        None => SeerrStep::Push,
    }
}

/// What the settings part of a round did.
#[derive(Debug, Clone, PartialEq)]
pub enum SyncOutcome {
    /// The server's values are newer (or this is another account): write them locally and remember `changed`
    /// (seconds since 1970) as the local change time. Values are `(synced name, stored text)`.
    Apply {
        /// The values to write.
        values: Vec<(String, String)>,
        /// The server's change time.
        changed: f64,
    },
    /// The local values were written to the server; remember `changed` as the change time.
    Pushed {
        /// The change time that was written.
        changed: f64,
    },
    /// Both sides agree.
    Nothing,
    /// The server did not answer; try again later.
    Unreachable,
    /// The server refused the write: this user may not save settings there (MISSING 9).
    ReadOnly,
    /// The server has no display preferences to read or write (an Emby that answers 404/405).
    NoCapability,
}

/// What the Seerr part of a round did.
#[derive(Debug, Clone, PartialEq)]
pub enum SeerrOutcome {
    /// Nothing to do.
    Nothing,
    /// Take the server's connection (JSON, empty text = disconnected).
    Adopt {
        /// The connection.
        access: String,
        /// Its change time (seconds since 1970).
        changed: f64,
    },
    /// The device's connection was written.
    Pushed {
        /// Its change time.
        changed: f64,
    },
}

/// A round: the settings, the server's change time and the Seerr part.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRound {
    /// The settings part.
    pub settings: SyncOutcome,
    /// The change time of the server's copy (seconds since 1970, `0` = none).
    pub remote_changed: f64,
    /// The Seerr part.
    pub seerr: SeerrOutcome,
}

/// The exchange with one account's server.
pub struct SettingsSyncCore<T: HttpTransport> {
    transport: Arc<T>,
    base: String,
    user_id: String,
    headers: Vec<(String, String)>,
    kind: swiftly_jellyfin::ServerKind,
}

impl<T: HttpTransport + 'static> SettingsSyncCore<T> {
    /// The exchange for `account` over `transport`.
    ///
    /// # Errors
    /// The client for the account could not be built.
    pub fn new(transport: &Arc<T>, host: &Host, account: &AccountRef) -> Result<Self, ErrorKind> {
        let client = crate::account_client(transport, host, account)?;
        let headers = vec![
            ("Authorization".into(), client.authorization_header()),
            ("Accept".into(), "application/json".into()),
        ];
        Ok(Self {
            transport: Arc::clone(transport),
            base: account.base_url.trim_end_matches('/').to_owned(),
            user_id: account.user_id.clone(),
            headers,
            kind: account.server_kind,
        })
    }

    fn request(&self, method: Method, body: Option<Vec<u8>>) -> Option<HttpRequest> {
        // `swiftly` / `Swiftly` are `SettingsSync::DISPLAY_ID` / `CLIENT_NAME`; Emby has the root `/emby`.
        let url = Url::parse(&format!(
            "{}/{}",
            self.base,
            swiftly_jellyfin::display_preferences_path(self.kind, &self.user_id)
        ))
        .ok()?;
        let mut req = HttpRequest::new(method, url);
        for (n, v) in &self.headers {
            req.set_header(n, v);
        }
        OwnHeaders::apply(&mut req);
        if let Some(b) = body {
            req.set_header("Content-Type", "application/json");
            req.body = Some(b);
        }
        Some(req)
    }

    async fn post(&self, body: Vec<u8>) -> PrefsReply {
        let Some(post) = self.request(Method::Post, Some(body)) else {
            return PrefsReply::Unreachable;
        };
        let answer = self.transport.send(post).await;
        match answer.and_then(|a| a.of_server(Method::Post, &[])) {
            Ok(a) => classify_prefs_status(a.status, true),
            Err(_) => PrefsReply::Unreachable,
        }
    }

    /// One run that also carries the Seerr connection: `local` are the current local values (synced name, text),
    /// `local_changed` when they last changed (`None` = never synced), `remote_seen` the server's change time at the
    /// last run (below zero: since then a sign-out took where Seerr is and how it is looked for off this device, see
    /// [`keys::REMOTE`]), `other_account` whether the last sync was for another account, `now` seconds since 1970, `seerr`
    /// this server's connection as stored (JSON, `None` = none) and `seerr_changed` when it last changed here
    /// (below zero: the device's own doing, see `SettingsSync::seerr_step`).
    ///
    /// After such a sign-out, and before the first run of a profile, only the server's copy knows the Seerr settings. What the
    /// device found by itself meanwhile is not sent when the server knows of a Seerr, the server's comes in every case; what a
    /// person entered here stays and is sent. The same goes for the connection: with a change time above zero a person signed
    /// in, below zero the app did (`app_connection_step`).
    #[allow(clippy::too_many_arguments)]
    pub async fn round(
        &self,
        local: &[(String, String)],
        local_changed: Option<f64>,
        remote_seen: Option<f64>,
        other_account: bool,
        now: f64,
        seerr: Option<&str>,
        seerr_changed: Option<f64>,
    ) -> SyncRound {
        use swiftly_seerr::SeerrAccess;
        use swiftly_settings::sync::NEVER_INHERITED;
        use swiftly_sync::settings::SeerrStep;
        let seerr_gone = remote_seen.is_some_and(|t| t < 0.0);
        let awaits = awaits_seerr(remote_seen);
        let remote_seen = remote_seen.map(f64::abs);
        let is_seerrs = |name: &str| NEVER_INHERITED.contains(&name);
        let failed = |settings| SyncRound {
            settings,
            remote_changed: 0.0,
            seerr: SeerrOutcome::Nothing,
        };
        let unreachable = || failed(SyncOutcome::Unreachable);
        // What a refused write means: this user may not save, the server has no such call, or just no answer.
        let refused = |reply: PrefsReply| {
            failed(match reply {
                PrefsReply::ReadOnly => SyncOutcome::ReadOnly,
                PrefsReply::NoCapability => SyncOutcome::NoCapability,
                _ => SyncOutcome::Unreachable,
            })
        };
        let Some(get) = self.request(Method::Get, None) else {
            return unreachable();
        };
        // "No such call" counts only from the server asked, not from another one the way led to.
        let answer = self.transport.send(get).await;
        let copy = match answer.and_then(|a| a.of_server(Method::Get, &[404, 405, 501])) {
            Ok(a) => match classify_prefs_status(a.status, false) {
                PrefsReply::Ok => DisplayPreferencesCopy::from_body(&a.body),
                PrefsReply::NoCapability => return failed(SyncOutcome::NoCapability),
                _ => None,
            },
            Err(_) => None,
        };
        let Some(copy) = copy else {
            return unreachable();
        };
        let prefs = copy.custom_prefs();
        let access: Option<SeerrAccess> = seerr
            .filter(|t| !t.is_empty())
            .and_then(|t| serde_json::from_str(t).ok());
        let remote = SettingsSync::remote(&prefs);
        let by_person = seerr_changed.is_some_and(|t| t > 0.0);
        // Without a time (from before connections were synced) only a sign-out tells whose it is.
        let by_app = if seerr_gone {
            !by_person
        } else {
            awaits && seerr_changed.is_some_and(|t| t < 0.0)
        };
        let step = match &access {
            Some(mine) if by_app => app_connection_step(&prefs, &remote, mine),
            _ => SettingsSync::seerr_step(&prefs, seerr_changed, access.is_some()),
        };
        let stays = by_person && !matches!(step, SeerrStep::Adopt(..));
        let on_device = local;
        let local = if awaits {
            without_what_was_found(local, &prefs, &remote, access.as_ref().filter(|_| stays))
        } else {
            local.to_vec()
        };
        let local = local.as_slice();
        let mut seerr_out = SeerrOutcome::Nothing;
        let mut seerr_fields = BTreeMap::new();
        match step {
            SeerrStep::Adopt(theirs, changed) => {
                seerr_out = SeerrOutcome::Adopt {
                    access: theirs
                        .map(|a| a.keeping_session_of(access.as_ref()))
                        .and_then(|a| serde_json::to_string(&a).ok())
                        .unwrap_or_default(),
                    changed,
                };
            }
            SeerrStep::Push => {
                let stamp = seerr_changed.map_or(now, f64::abs);
                seerr_out = SeerrOutcome::Pushed { changed: stamp };
                seerr_fields = SettingsSync::seerr_fields(access.as_ref(), stamp);
            }
            SeerrStep::Nothing => {}
        }
        let remote_changed = remote.changed.unwrap_or(0.0);
        let times = SettingsSync::key_times(&prefs);
        let decision = match SettingsSync::decide_with_history(
            &remote,
            local_changed,
            remote_seen,
            other_account,
        ) {
            // The same time on both sides says nothing about what a sign-out took.
            Decision::Nothing if seerr_gone && remote.present() => Decision::Apply,
            decision => decision,
        };
        // Entered here before the server's settings came: it stays, unless another device changed the same setting after that.
        // Versions up to 1.1.1 write no time for a single setting (or leave an old one), so a document newer than the entry
        // counts as such a change where it holds the setting. The address of the connection a person made goes with that one.
        let whole_ms = |t: f64| (t * 1000.0).round();
        let last_here = whole_ms(local_changed.unwrap_or(0.0).max(remote_seen.unwrap_or(0.0)));
        let by_hand: BTreeMap<String, Value> = local
            .iter()
            .filter(|(name, _)| awaits && is_seerrs(name))
            .filter(|(name, text)| {
                let connection = access.as_ref().filter(|a| {
                    stays
                        && name == "seerrServer"
                        && swiftly_seerr::SeerrServerConfig::from_json(text.as_bytes())
                            .is_some_and(|c| swiftly_seerr::same_address(&c.address, &a.address))
                });
                let entered = match connection {
                    Some(_) => last_here.max(whole_ms(seerr_changed.unwrap_or(0.0))),
                    None => last_here,
                };
                let newer_document =
                    remote.values.contains_key(name) && whole_ms(remote_changed) > entered;
                times.get(name).is_none_or(|t| whole_ms(*t) <= entered)
                    && (connection.is_some() || !newer_document)
            })
            .filter_map(|(name, text)| {
                let entry = SettingsSync::ENTRIES.iter().find(|e| e.name == name)?;
                Some((name.clone(), Value::decode(text, entry.kind)?))
            })
            .collect();
        // An account that may not save here takes the server's settings all the same; only its own stay on this device.
        let may_not =
            |reply: PrefsReply| matches!(reply, PrefsReply::ReadOnly | PrefsReply::NoCapability);
        let mut not_saved = None;
        // Each write replaces all of CustomPrefs from the copy: Seerr goes alone only without a push.
        if decision != Decision::Push && !seerr_fields.is_empty() {
            let reply = self.post(copy.merged(&seerr_fields)).await;
            if may_not(reply) {
                not_saved = Some(reply);
                seerr_out = SeerrOutcome::Nothing;
            } else if reply != PrefsReply::Ok {
                return refused(reply);
            }
        }
        let done = |settings| SyncRound {
            settings,
            remote_changed,
            seerr: seerr_out.clone(),
        };
        // A push that was refused: what it was to take from the server is taken, nothing counts as sent.
        let push_refused = |reply, extra: BTreeMap<String, String>, stamp| {
            let mut round = refused(reply);
            if !may_not(reply) {
                return round;
            }
            if matches!(seerr_out, SeerrOutcome::Adopt { .. }) {
                round.seerr = seerr_out.clone();
            }
            if !extra.is_empty() {
                round.remote_changed = remote_changed;
                round.settings = SyncOutcome::Apply {
                    values: extra.into_iter().collect(),
                    changed: stamp,
                };
            }
            round
        };
        match decision {
            Decision::Apply => {
                let mut values: BTreeMap<String, String> = remote
                    .values
                    .iter()
                    .map(|(name, v)| {
                        let text = v.encoded();
                        (name.clone(), merged_memory(name, &text, local))
                    })
                    .collect();
                let mut changed = remote_changed;
                // The closed arrival banners never lose to the newer document: the union of both lists is applied, and
                // when this device knew ids the server lacked, the union is written back at once.
                let mine = local_list(local, DISMISSED);
                let theirs = remote_list(&remote, DISMISSED);
                let union = swiftly_settings::sync::union_dismissed(&mine, &theirs);
                if !union.is_empty() {
                    values.insert(DISMISSED.to_owned(), Value::List(union.clone()).encoded());
                }
                let mut own: BTreeMap<String, Value> = by_hand
                    .into_iter()
                    .filter(|(name, mine)| remote.values.get(name) != Some(mine))
                    .collect();
                let stamp = remote_changed + 0.001;
                let own_times = SettingsSync::time_fields(&own, &remote, &times, stamp);
                for (name, mine) in &own {
                    values.insert(name.clone(), mine.encoded());
                }
                let entered = !own.is_empty();
                if union != theirs {
                    own.insert(DISMISSED.to_owned(), Value::List(union));
                }
                if !own.is_empty() && not_saved.is_none() {
                    let mut fields = SettingsSync::fields(&own, stamp);
                    fields.extend(own_times);
                    fields.extend(seerr_fields.clone());
                    match self.post(copy.merged(&fields)).await {
                        PrefsReply::Ok => changed = stamp,
                        // Where nothing may be saved it stays on this device; otherwise the next run sends it.
                        reply if entered && !may_not(reply) => return refused(reply),
                        _ => {}
                    }
                }
                SyncRound {
                    settings: SyncOutcome::Apply {
                        values: values.into_iter().collect(),
                        changed,
                    },
                    remote_changed: changed,
                    seerr: seerr_out.clone(),
                }
            }
            Decision::Nothing => {
                let extra = local_gaps(local, &remote);
                if let (true, Some(reply)) = (extra.is_empty(), not_saved) {
                    refused(reply)
                } else if extra.is_empty() {
                    done(SyncOutcome::Nothing)
                } else {
                    done(SyncOutcome::Apply {
                        values: extra.into_iter().collect(),
                        changed: remote_changed,
                    })
                }
            }
            Decision::Push => {
                let mut values: BTreeMap<String, Value> = local
                    .iter()
                    .filter_map(|(name, text)| {
                        let entry = SettingsSync::ENTRIES.iter().find(|e| e.name == name)?;
                        Some((name.clone(), Value::decode(text, entry.kind)?))
                    })
                    .collect();
                // What this device lacks of the server's: ids closed elsewhere, an order it never set.
                let mut extra = local_gaps(local, &remote);
                if awaits {
                    let missing = remote
                        .values
                        .iter()
                        .filter(|(name, _)| is_seerrs(name) && !values.contains_key(*name));
                    extra.extend(missing.map(|(name, theirs)| (name.clone(), theirs.encoded())));
                    // The address that is the person's now, on this device as well.
                    extra.extend(local.iter().filter(|one| !on_device.contains(one)).cloned());
                }
                // **A setting another device changed after this one last saw the server stays the server's** (an old
                // value here must not overwrite a newer one there just because something else changed here later).
                // The settings with their own merge (closed banners, track memory) are excluded, and what was entered here
                // before the server's came.
                let own_merge: Vec<String> = values
                    .keys()
                    .filter(|n| {
                        n.as_str() == DISMISSED || is_track_memory(n) || by_hand.contains_key(*n)
                    })
                    .cloned()
                    .collect();
                let probe: BTreeMap<String, Value> = values
                    .iter()
                    .filter(|(n, _)| !own_merge.contains(n))
                    .map(|(n, v)| (n.clone(), v.clone()))
                    .collect();
                for name in SettingsSync::kept_by_server(&probe, &remote, &times, remote_seen) {
                    values.remove(&name);
                    if let Some(theirs) = remote.values.get(&name) {
                        extra.insert(name, theirs.encoded());
                    }
                }
                // The same for one this device has no value for: it follows its default here, and the newer choice counts.
                let seen = remote_seen.map(whole_ms);
                for (name, theirs) in &remote.values {
                    let newer = seen
                        .is_some_and(|seen| times.get(name).is_some_and(|t| whole_ms(*t) > seen));
                    if newer && !is_seerrs(name) && !local.iter().any(|(mine, _)| mine == name) {
                        extra
                            .entry(name.clone())
                            .or_insert_with(|| theirs.encoded());
                    }
                }
                // The closed banners of the server stay in what is written.
                if values.contains_key(DISMISSED) {
                    let union = swiftly_settings::sync::union_dismissed(
                        &local_list(local, DISMISSED),
                        &remote_list(&remote, DISMISSED),
                    );
                    values.insert(DISMISSED.to_owned(), Value::List(union));
                }
                // Nothing of the device's own to write: only the connection travels, if there is one.
                if values.is_empty() {
                    if !seerr_fields.is_empty() {
                        let reply = self.post(copy.merged(&seerr_fields)).await;
                        if reply != PrefsReply::Ok {
                            return push_refused(reply, extra, remote_changed);
                        }
                    }
                    if !extra.is_empty() {
                        return done(SyncOutcome::Apply {
                            values: extra.into_iter().collect(),
                            changed: remote_changed,
                        });
                    }
                    return done(SyncOutcome::Nothing);
                }
                let stamp =
                    local_changed.unwrap_or_else(|| SettingsSync::change_time(now, remote_seen));
                let values: BTreeMap<String, Value> = values
                    .into_iter()
                    .map(|(name, v)| match (&v, remote.values.get(&name)) {
                        (Value::Json(mine), Some(Value::Json(theirs)))
                            if is_track_memory(&name) =>
                        {
                            let merged = swiftly_playback::track_rule::merge_memory(mine, theirs);
                            (name, Value::Json(merged))
                        }
                        _ => (name, v),
                    })
                    .collect();
                let mut fields = SettingsSync::fields(&values, stamp);
                fields.extend(SettingsSync::time_fields(&values, &remote, &times, stamp));
                fields.extend(seerr_fields);
                match self.post(copy.merged(&fields)).await {
                    PrefsReply::Ok if extra.is_empty() => {
                        done(SyncOutcome::Pushed { changed: stamp })
                    }
                    // Written, and the device takes over the gaps; its stamp is the one just written. That is also what the
                    // server has now: else the next change here would take this device's own write for another device's.
                    PrefsReply::Ok => SyncRound {
                        remote_changed: stamp,
                        ..done(SyncOutcome::Apply {
                            values: extra.into_iter().collect(),
                            changed: stamp,
                        })
                    },
                    reply => push_refused(reply, extra, stamp),
                }
            }
        }
    }
}

/// What a finished run means for the sync state ([`swiftly_settings::sync_state`]); `None` for a run that never started
/// (switch off). `first_pull_on_device` is true when this device had never taken the server's values before.
pub fn sync_event(
    ran: Ran,
    now: f64,
    first_pull_on_device: bool,
) -> Option<swiftly_settings::sync_state::SyncEvent> {
    use swiftly_settings::sync_state::{Fail, SyncEvent};
    Some(match ran {
        Ran::Off => return None,
        Ran::Unreachable => SyncEvent::Failed {
            now,
            fail: Fail::Net,
        },
        Ran::ReadOnly => SyncEvent::Failed {
            now,
            fail: Fail::ReadOnly,
        },
        Ran::NoCapability => SyncEvent::Capability {
            available: false,
            stored_on: true,
            last: None,
        },
        Ran::Applied => SyncEvent::Pulled {
            now,
            first_on_device: first_pull_on_device,
        },
        Ran::Pushed => SyncEvent::Pushed { now },
        Ran::Nothing => SyncEvent::Agreed { now },
    })
}

/// Bookkeeping keys of the device (the names of `SettingsSyncRun.swift`).
pub mod keys {
    /// The switch ("Auf allen Geräten gleich"), on by default.
    pub const ON: &str = "einstellungenSync";
    /// When the synced values last changed here or were taken from the server (milliseconds).
    pub const TIME: &str = "einstellungenSyncZeit";
    /// The account key of the last sync.
    pub const ACCOUNT: &str = "einstellungenSyncKonto";
    /// The server's change time at the last run (milliseconds). Below zero: since that time (without the sign) a sign-out took
    /// where Seerr is and how it is looked for off this device ([`super::forget_seerr`]), or the first run could not take them.
    pub const REMOTE: &str = "einstellungenSyncServer";
    /// When a run last ended well, whatever it did (milliseconds since 1970); not the time of a change.
    pub const SYNCED: &str = "einstellungenSyncAbgeglichen";
    /// The account key of the account the waiting (not yet synced) change was made on.
    pub const SET_BY: &str = "einstellungenSyncVorKonto";
    /// The account key of the account whose change time and server time [`TIME`] and [`REMOTE`] hold.
    pub const BOOK: &str = "einstellungenSyncStandVon";
}

/// What a store run did (for the log and the tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ran {
    /// The switch is off.
    Off,
    /// The server did not answer.
    Unreachable,
    /// The server does not let this user save (shown as unavailable, never retried in a loop).
    ReadOnly,
    /// The server has no display preferences (shown as "Server kann nicht abgleichen").
    NoCapability,
    /// The server's values went into the store.
    Applied,
    /// The device's values went to the server.
    Pushed,
    /// Both sides agree.
    Nothing,
}

/// The two per-title track memories travel as whole documents; they merge by title, not by document.
fn is_track_memory(name: &str) -> bool {
    name == swiftly_playback::track_rule::SUBTITLE_KEY
        || name == swiftly_playback::track_rule::AUDIO_KEY
}

/// The server's text of a synced value; a track memory also keeps the titles only this device knows.
fn merged_memory(name: &str, remote: &str, local: &[(String, String)]) -> String {
    if !is_track_memory(name) {
        return remote.to_owned();
    }
    match local.iter().find(|(n, _)| n == name) {
        Some((_, mine)) => swiftly_playback::track_rule::merge_memory(remote, mine),
        None => remote.to_owned(),
    }
}

/// The synced values of the store by synced name, as stored text.
pub fn synced_values(store: &dyn KeyValueStore, suffix: &str) -> Vec<(String, String)> {
    swiftly_settings::sync::collect(suffix, |key, kind| {
        swiftly_settings::sync::read_from_store(store, key, kind)
    })
    .into_iter()
    .map(|(n, v)| (n, v.encoded()))
    .collect()
}

/// Notes that the user changed a synced value now: the time every run compares. Never earlier than the server's.
pub fn stamp_change(store: &dyn KeyValueStore, now_seconds: f64) {
    let remote = server_time(store).0.map(|ms| ms / 1000.0);
    let stamp = SettingsSync::change_time(now_seconds, remote);
    let _ = store.set(keys::TIME, swiftly_settings::Value::Double(stamp * 1000.0));
}

/// [`stamp_change`] for a change made while `account_key` was signed in: the change waits for that account's sync and is
/// never written into another account's server copy (u4-13). When another account is in front by now, its own change time
/// stays as it is (F-405).
pub fn stamp_change_for(store: &Arc<dyn KeyValueStore>, account_key: &str, now_seconds: f64) {
    {
        let _slots = slots_lock();
        if book_holder(&**store).is_none_or(|h| h == account_key) {
            let _ = store.set(
                keys::SET_BY,
                swiftly_settings::Value::Str(account_key.to_owned()),
            );
        }
    }
    stamp_change(
        &ProfileStore::new(Arc::clone(store), "", account_key),
        now_seconds,
    );
}

/// Where a time of the sync (`TIME`, `REMOTE`) of `owner` is parked while another account is in front.
fn parked_book_key(name: &str, owner: &str) -> String {
    format!("{name}Parked|{owner}")
}

/// The account the sync's times belong to; versions before [`keys::BOOK`] noted who made the waiting change or who synced
/// last.
fn book_holder(store: &dyn KeyValueStore) -> Option<String> {
    [keys::SET_BY, keys::BOOK, keys::ACCOUNT]
        .iter()
        .find_map(|key| store.get_string(key).filter(|v| !v.is_empty()))
}

/// Held while values move between the profiles and while a [`ProfileStore`] looks up where one of them is: the pages switch the
/// profile on their own thread, in the middle of a sync run.
static SLOTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn slots_lock() -> std::sync::MutexGuard<'static, ()> {
    SLOTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The settings of one profile, wherever the device keeps them at the moment: in the slots the pages read while the profile
/// is in front, else parked under its key. So a sync run reads and writes only what belongs to its account, also when
/// another profile comes to the front before the server has answered (F-405).
///
/// Covers the synced settings, the Seerr session and the times of the sync; every other key is the device's.
pub struct ProfileStore {
    store: Arc<dyn KeyValueStore>,
    suffix: String,
    account_key: String,
}

impl ProfileStore {
    /// The settings of `account_key`, whose per-server keys carry `suffix`.
    pub fn new(store: Arc<dyn KeyValueStore>, suffix: &str, account_key: &str) -> Self {
        Self {
            store,
            suffix: suffix.to_owned(),
            account_key: account_key.to_owned(),
        }
    }

    /// Where `key` is now; `None`: it describes the account in front only, and that is another one. Hold [`SLOTS`].
    fn place(&self, key: &str) -> Option<String> {
        let store = &*self.store;
        let front =
            |holder: Option<String>| holder.is_none_or(|h| h.is_empty() || h == self.account_key);
        let here = key.to_owned();
        if key == keys::TIME || key == keys::REMOTE {
            return Some(if front(book_holder(store)) {
                here
            } else {
                parked_book_key(key, &self.account_key)
            });
        }
        if key == keys::SYNCED || key == keys::ACCOUNT {
            return front(book_holder(store)).then_some(here);
        }
        let seerr = [seerr_key(&self.suffix), seerr_time_key(&self.suffix)];
        if let Some(at) = seerr.iter().position(|k| k == key) {
            let (session, time) = seerr_parked_keys(&self.suffix, &self.account_key);
            return Some(if front(store.get_string(&seerr_owner_key(&self.suffix))) {
                here
            } else if at == 0 {
                session
            } else {
                time
            });
        }
        let entry = swiftly_settings::sync::ENTRIES.iter().find(|e| {
            e.owner == swiftly_settings::sync::Owner::Profile
                && if e.per_server {
                    swiftly_settings::server_key(e.name, &self.suffix) == key
                } else {
                    e.name == key
                }
        });
        let Some(entry) = entry else {
            return Some(here);
        };
        let group = if entry.per_server { &*self.suffix } else { "" };
        Some(if front(store.get_string(&slots_owner_key(group))) {
            here
        } else {
            parked_key(entry.name, group, &self.account_key)
        })
    }
}

impl KeyValueStore for ProfileStore {
    fn get(&self, key: &str) -> Option<swiftly_settings::Value> {
        let _slots = slots_lock();
        self.store.get(&self.place(key)?)
    }
    fn set(
        &self,
        key: &str,
        value: swiftly_settings::Value,
    ) -> Result<(), swiftly_settings::StoreError> {
        let _slots = slots_lock();
        match self.place(key) {
            Some(at) => self.store.set(&at, value),
            None => Ok(()),
        }
    }
    fn remove(&self, key: &str) -> Result<(), swiftly_settings::StoreError> {
        let _slots = slots_lock();
        match self.place(key) {
            Some(at) => self.store.remove(&at),
            None => Ok(()),
        }
    }
    fn keys(&self) -> Vec<String> {
        self.store.keys()
    }
    fn is_unreadable(&self, key: &str) -> bool {
        let _slots = slots_lock();
        self.place(key)
            .is_some_and(|at| self.store.is_unreadable(&at))
    }
}

/// Gives a change that waits to sync back to the account it was made on (u4-13), like `scope_seerr` does for the Seerr
/// session. A foreign waiting change has its stamp parked and, before the profile slots are scoped, its values assigned
/// to its account, so `scope_profile_slots` parks them too. This account's own parked stamp comes back. Call before
/// `scope_profile_slots`. For the cloud run, whose hosts keep the other times themselves; `scope_sync_times` does the whole of it.
pub(crate) fn scope_waiting_change(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    if let Some(by) = store
        .get_string(keys::SET_BY)
        .filter(|b| !b.is_empty() && b != account_key)
    {
        let mut groups = vec![""];
        if !suffix.is_empty() {
            groups.push(suffix);
        }
        for group in groups {
            let owner_key = slots_owner_key(group);
            if store.get_string(&owner_key).is_none() {
                let _ = store.set(&owner_key, swiftly_settings::Value::Str(by.clone()));
            }
        }
        move_value(store, keys::TIME, &parked_book_key(keys::TIME, &by));
        let _ = store.remove(keys::SET_BY);
    }
    let parked = parked_book_key(keys::TIME, account_key);
    if store.get(keys::TIME).is_none() && store.get(&parked).is_some() {
        move_value(store, &parked, keys::TIME);
        let _ = store.set(
            keys::SET_BY,
            swiftly_settings::Value::Str(account_key.to_owned()),
        );
    }
}

/// Makes the times of the sync the ones of `account_key` (u4-13, F-405), like `scope_seerr` does for the Seerr session: the
/// times of the account before are parked under its own key, so a change of it that still waits is sent when it is back, and
/// this account's parked ones come back. Values without an owner go to the account before first, so they are parked
/// too: call it before `scope_profile_slots`. Only for a host that syncs with [`StoreSync`]; the others keep these times
/// themselves.
pub fn scope_sync_times(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    let _slots = slots_lock();
    // Up to 1.1.1 the server time was the one of the account that synced last, also when the change that waits is another's.
    let synced = store
        .get_string(keys::ACCOUNT)
        .filter(|last| !last.is_empty());
    if let (None, Some(last), Some(by)) = (
        store.get_string(keys::BOOK),
        synced,
        store.get_string(keys::SET_BY).filter(|b| !b.is_empty()),
    ) && last != by
        && store.get(keys::REMOTE).is_some()
    {
        move_value(store, keys::REMOTE, &parked_book_key(keys::REMOTE, &last));
        let _ = store.set(keys::REMOTE, swiftly_settings::Value::Double(0.0));
    }
    let holder = book_holder(store).or_else(|| store.get_string(&slots_owner_key("")));
    if let Some(by) = holder.filter(|h| !h.is_empty() && h != account_key) {
        let mut groups = vec![""];
        if !suffix.is_empty() {
            groups.push(suffix);
        }
        for group in groups {
            let owner_key = slots_owner_key(group);
            if store.get_string(&owner_key).is_none() {
                let _ = store.set(&owner_key, swiftly_settings::Value::Str(by.clone()));
            }
        }
        let met = store.get(keys::REMOTE).is_some();
        for name in [keys::TIME, keys::REMOTE] {
            move_value(store, name, &parked_book_key(name, &by));
            move_value(store, &parked_book_key(name, account_key), name);
        }
        // The device met a server copy, only not this account's: what it holds is not from before the first sync.
        if met && store.get(keys::REMOTE).is_none() {
            let _ = store.set(keys::REMOTE, swiftly_settings::Value::Double(0.0));
        }
        let _ = store.remove(keys::SET_BY);
        let _ = store.remove(keys::SYNCED);
    }
    if store.get_string(keys::BOOK).as_deref() != Some(account_key) {
        let _ = store.set(
            keys::BOOK,
            swiftly_settings::Value::Str(account_key.to_owned()),
        );
    }
}

/// The store key of a server's Seerr session (`seerr|<server>`; the suffix is the account's per-server suffix).
pub fn seerr_key(suffix: &str) -> String {
    format!("seerr{suffix}")
}

/// The store key of the time (ms since 1970) the server's Seerr session last changed on this device.
fn seerr_time_key(suffix: &str) -> String {
    format!("seerrSyncTime{suffix}")
}

/// The profile that owns the session in the server's slot (`account_key`); absent until the first start after the update.
fn seerr_owner_key(suffix: &str) -> String {
    format!("seerrOwner{suffix}")
}

/// Where a profile's session waits while another profile of the same server is signed in (`session`, `time`).
fn seerr_parked_keys(suffix: &str, owner: &str) -> (String, String) {
    (
        format!("seerrParked{suffix}|{owner}"),
        format!("seerrParkedTime{suffix}|{owner}"),
    )
}

/// Makes the server's Seerr slot the slot of the profile `account_key`. A Seerr session belongs to the profile that signed
/// in to it, never to the server's other profiles: when another profile owned the slot, its session (and change time) is
/// parked under its own key and this profile's parked one (if any) is loaded; so no run, push or read ever sees the
/// other profile's cookie. A slot without an owner (a value from before profiles were told apart) goes to the profile
/// signed in at the first start after the update. Idempotent; call it before every read or write of the slot.
pub fn scope_seerr(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    let _slots = slots_lock();
    let owner_key = seerr_owner_key(suffix);
    let owner = store.get_string(&owner_key);
    if owner.as_deref() == Some(account_key) {
        return;
    }
    let (slot, time) = (seerr_key(suffix), seerr_time_key(suffix));
    if let Some(previous) = owner {
        let (p_slot, p_time) = seerr_parked_keys(suffix, &previous);
        let (n_slot, n_time) = seerr_parked_keys(suffix, account_key);
        // A session that cannot be read now cannot be moved either. The slot stays the other profile's; the next call tries
        // again.
        if store.is_unreadable(&slot) || store.is_unreadable(&n_slot) {
            return;
        }
        move_value(store, &slot, &p_slot);
        move_value(store, &time, &p_time);
        move_value(store, &n_slot, &slot);
        move_value(store, &n_time, &time);
    }
    let _ = store.set(
        &owner_key,
        swiftly_settings::Value::Str(account_key.to_owned()),
    );
}

/// Owner key of the profile slots: one per server (`profileSlotsOwner|<server>`) for the per-server settings and one
/// for the whole device (`profileSlotsOwner`) for the device-wide ones. An empty `suffix` means the device-wide group.
fn slots_owner_key(suffix: &str) -> String {
    format!("{}{suffix}", swiftly_settings::keys::PROFILE_IN_FRONT)
}

/// The store keys of one group of profile slots, for the profile `account_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotKeys {
    /// Whose values the slots hold.
    pub owner: String,
    /// Set once the values from before the update are kept ([`SlotPlan::copies`]).
    pub kept: String,
    /// Set once this profile had the slots: from then on a missing value is its own choice (a reset).
    pub begun: String,
}

/// See [`SlotKeys`].
pub fn profile_slot_keys(suffix: &str, account_key: &str) -> SlotKeys {
    SlotKeys {
        owner: slots_owner_key(suffix),
        kept: format!("profileSlotsKept{suffix}"),
        begun: format!("profileSlotsBegun{suffix}|{account_key}"),
    }
}

/// One move of a value to another key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotMove {
    /// The key to take the value from.
    pub from: String,
    /// The key to put it under.
    pub to: String,
    /// `from` holds nothing: copy the value of this key. Nothing there either: `to` is cleared.
    pub otherwise: Option<String>,
}

/// What to do to the slots of one group, in this order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlotPlan {
    /// Values to copy (`from` keeps its value; one without a value is skipped).
    pub copies: Vec<(String, String)>,
    /// Values to move.
    pub moves: Vec<SlotMove>,
    /// The owner to write (`None` = already the owner).
    pub owner: Option<String>,
    /// Keys to set to `"1"`.
    pub marks: Vec<String>,
}

/// Where a profile's value waits while another profile is in front.
fn parked_key(name: &str, suffix: &str, account_key: &str) -> String {
    format!("{name}Parked{suffix}|{account_key}")
}

/// Where the value from before the update is kept for the profiles that have none of their own.
fn kept_key(name: &str, suffix: &str) -> String {
    format!("{name}Kept{suffix}")
}

/// What it takes to make `account_key` the owner of the profile slots of one group: `suffix` empty = the device-wide
/// profile settings (taste: languages, subtitle style, next-up, rating display ...), else the per-server ones of that
/// server. A slot without an owner (a value from before profiles were told apart) goes to the first profile that asks.
/// Device-owned entries (`Owner::Device`) are in no group: they keep one owner key, the device.
///
/// `kept` and `begun`: whether the keys of [`profile_slot_keys`] are set. The first run after the update keeps the values
/// that applied to everybody until then (`FORMERLY_SHARED`); a profile that never had the slots starts with them. That is the
/// way for a host that did not name its accounts first ([`inherit_profile_slots`], which sets `kept`).
pub fn profile_slot_plan(
    suffix: &str,
    owner: Option<&str>,
    account_key: &str,
    kept: bool,
    begun: bool,
) -> SlotPlan {
    use swiftly_settings::sync::{FORMERLY_SHARED, profile_names};
    let previous = owner.filter(|o| !o.is_empty());
    let names = profile_names(!suffix.is_empty());
    let mut plan = SlotPlan::default();
    if !kept {
        plan.copies = names
            .iter()
            .filter(|name| FORMERLY_SHARED.contains(name))
            .map(|name| (format!("{name}{suffix}"), kept_key(name, suffix)))
            .collect();
        plan.marks.push(profile_slot_keys(suffix, account_key).kept);
        let holder = previous.unwrap_or(account_key);
        if holder != account_key {
            plan.marks.push(profile_slot_keys(suffix, holder).begun);
        }
    }
    if !begun {
        plan.marks
            .push(profile_slot_keys(suffix, account_key).begun);
    }
    if owner == Some(account_key) {
        return plan;
    }
    if let Some(previous) = previous {
        for name in names {
            let slot = format!("{name}{suffix}");
            plan.moves.push(SlotMove {
                from: slot.clone(),
                to: parked_key(name, suffix, previous),
                otherwise: None,
            });
            plan.moves.push(SlotMove {
                from: parked_key(name, suffix, account_key),
                to: slot,
                otherwise: (!begun && FORMERLY_SHARED.contains(&name))
                    .then(|| kept_key(name, suffix)),
            });
        }
    }
    plan.owner = Some(account_key.to_owned());
    plan
}

/// Makes the profile-owned settings the ones of the profile `account_key`, the way `scope_seerr` does for the Seerr
/// session: the previous profile's values are parked under its own key and this profile's parked ones are loaded. Both
/// groups (device-wide and, with a non-empty `suffix`, the server's). Idempotent; call it before every read or write of
/// these keys (the sync run does).
pub fn scope_profile_slots(store: &dyn KeyValueStore, suffix: &str, account_key: &str) {
    let _slots = slots_lock();
    let mut groups = vec![""];
    if !suffix.is_empty() {
        groups.push(suffix);
    }
    for group in groups {
        let keys = profile_slot_keys(group, account_key);
        let owner = store.get_string(&keys.owner);
        let plan = profile_slot_plan(
            group,
            owner.as_deref(),
            account_key,
            store.get(&keys.kept).is_some(),
            store.get(&keys.begun).is_some(),
        );
        // See `scope_seerr`: nothing moves while a value that has to cannot be read.
        if plan.moves.iter().any(|m| store.is_unreadable(&m.from)) {
            continue;
        }
        for (from, to) in plan.copies {
            if let Some(v) = store.get(&from) {
                let _ = store.set(&to, v);
            }
        }
        for m in plan.moves {
            let instead = m.otherwise.and_then(|k| store.get(&k));
            match instead {
                Some(v) if store.get(&m.from).is_none() => {
                    let _ = store.set(&m.to, v);
                }
                _ => move_value(store, &m.from, &m.to),
            }
        }
        if let Some(next) = plan.owner {
            let _ = store.set(&keys.owner, swiftly_settings::Value::Str(next));
        }
        for mark in plan.marks {
            let _ = store.set(&mark, swiftly_settings::Value::Str("1".into()));
        }
    }
}

/// An account that is signed in on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotAccount {
    /// Its account key, as [`scope_profile_slots`] gets it.
    pub key: String,
    /// The suffix of its server's settings, `|<server>`.
    pub suffix: String,
}

/// The settings of one group (`suffix` as in [`profile_slot_plan`]) and the accounts they belong to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InheritGroup {
    /// The group: empty for the device-wide settings, else `|<server>`.
    pub suffix: String,
    /// The signed-in accounts of the group; the first one holds the slots when nobody is noted as their owner.
    pub accounts: Vec<String>,
}

/// The groups to settle at the start of the app: the device-wide settings and those of every server somebody is signed in on.
/// `active` is the account in front. No accounts (they could not be read): nothing, a later start does it.
pub fn inherit_groups(active: &str, accounts: &[SlotAccount]) -> Vec<InheritGroup> {
    let mut out: Vec<InheritGroup> = Vec::new();
    let in_front_first = accounts
        .iter()
        .filter(|a| a.key == active)
        .chain(accounts.iter().filter(|a| a.key != active));
    for a in in_front_first {
        for suffix in ["", a.suffix.as_str()] {
            let at = out.iter().position(|g| g.suffix == suffix);
            let at = at.unwrap_or_else(|| {
                out.push(InheritGroup {
                    suffix: suffix.to_owned(),
                    accounts: Vec::new(),
                });
                out.len() - 1
            });
            if !out[at].accounts.contains(&a.key) {
                out[at].accounts.push(a.key.clone());
            }
        }
    }
    out
}

/// What the first start after an update does to one group, once (`kept` of [`profile_slot_keys`] is not set yet): the
/// signed-in profiles get a parked copy of what applied to all of them until then. Without an owner (1.1.0 and older) that is
/// every setting, else only `FORMERLY_SHARED`; `NEVER_INHERITED` stays with the owner in both cases. **A copy never replaces
/// a value**: what a profile holds is its own. A profile that signs in later is not among the `accounts` and inherits nothing.
///
/// The copies carry no change time: at the profile's next sync its server's values go before them.
pub fn inherit_plan(suffix: &str, owner: Option<&str>, accounts: &[String]) -> SlotPlan {
    use swiftly_settings::sync::{FORMERLY_SHARED, NEVER_INHERITED, profile_names};
    let noted = owner.filter(|o| !o.is_empty());
    let Some(holder) = noted.or(accounts.first().map(String::as_str)) else {
        return SlotPlan::default();
    };
    let names: Vec<&str> = profile_names(!suffix.is_empty())
        .into_iter()
        .filter(|name| !NEVER_INHERITED.contains(name))
        .filter(|name| noted.is_none() || FORMERLY_SHARED.contains(name))
        .collect();
    SlotPlan {
        copies: accounts
            .iter()
            .filter(|a| a.as_str() != holder)
            .flat_map(|a| {
                names
                    .iter()
                    .map(move |name| (format!("{name}{suffix}"), parked_key(name, suffix, a)))
            })
            .collect(),
        moves: Vec::new(),
        owner: noted.is_none().then(|| holder.to_owned()),
        marks: vec![profile_slot_keys(suffix, holder).kept],
    }
}

/// Carries out [`inherit_plan`] for every group that was not settled yet. Call it at the start of the app with all signed-in
/// accounts, before the first [`scope_profile_slots`] (F-395).
pub fn inherit_profile_slots(store: &dyn KeyValueStore, active: &str, accounts: &[SlotAccount]) {
    let _slots = slots_lock();
    for group in inherit_groups(active, accounts) {
        let keys = profile_slot_keys(&group.suffix, active);
        if store.get(&keys.kept).is_some() {
            continue;
        }
        let owner = store.get_string(&keys.owner);
        let plan = inherit_plan(&group.suffix, owner.as_deref(), &group.accounts);
        for (from, to) in plan.copies {
            if store.get(&to).is_none()
                && let Some(v) = store.get(&from)
            {
                let _ = store.set(&to, v);
            }
        }
        if let Some(next) = plan.owner {
            let _ = store.set(&keys.owner, swiftly_settings::Value::Str(next));
        }
        for mark in plan.marks {
            let _ = store.set(&mark, swiftly_settings::Value::Str("1".into()));
        }
    }
}

/// Moves a value to another key (removing `to` when `from` holds nothing).
fn move_value(store: &dyn KeyValueStore, from: &str, to: &str) {
    match store.get(from) {
        Some(v) => {
            let _ = store.set(to, v);
            let _ = store.remove(from);
        }
        None => {
            let _ = store.remove(to);
        }
    }
}

/// The Seerr session this device keeps for a server, if any.
pub fn stored_seerr(store: &dyn KeyValueStore, suffix: &str) -> Option<swiftly_seerr::SeerrAccess> {
    match store.get(&seerr_key(suffix))? {
        swiftly_settings::Value::Data(d) => serde_json::from_slice(&d).ok(),
        _ => None,
    }
}

/// Keeps (or, with `None`, drops) a server's Seerr session and stamps the change, so the next sync run carries it to the
/// server's other devices (or takes the disconnect there). Every write of the session goes through here.
pub fn store_seerr(
    store: &dyn KeyValueStore,
    suffix: &str,
    access: Option<&swiftly_seerr::SeerrAccess>,
    now_seconds: f64,
) {
    let key = seerr_key(suffix);
    match access.and_then(|a| serde_json::to_vec(a).ok()) {
        Some(data) => {
            let _ = store.set(&key, swiftly_settings::Value::Data(data));
        }
        None => {
            let _ = store.remove(&key);
        }
    }
    let _ = store.set(
        &seerr_time_key(suffix),
        swiftly_settings::Value::Double((now_seconds * 1000.0).round()),
    );
}

/// [`store_seerr`] for a change made here. Never earlier than the change this device knows of already: with the clock of another
/// device ahead of this one, a sign-in made here just now would otherwise lose against the older session from there (F-620).
pub fn change_seerr(
    store: &dyn KeyValueStore,
    suffix: &str,
    access: Option<&swiftly_seerr::SeerrAccess>,
    now_seconds: f64,
) {
    let known = millis(store, &seerr_time_key(suffix)).map(|ms| ms.abs() / 1000.0);
    let time = SettingsSync::change_time(now_seconds, known);
    store_seerr(store, suffix, access, time);
}

/// Drops a server's Seerr session on this device only: the app gave it up by itself (an address the automatic mode does not
/// use any more), nobody signed out. The change time stays with a minus sign, so the sync does not tell the other devices
/// (a disconnect also deletes the stored password there), even when the session never got to them; a newer sign-in or a real
/// disconnect there still arrives here.
pub fn drop_seerr(store: &dyn KeyValueStore, suffix: &str) {
    let _ = store.remove(&seerr_key(suffix));
    seerr_own_doing(store, suffix);
}

/// The settings of a media server that hold a session or the headers of a gateway: they belong in the protected place of a
/// device ([`swiftly_settings::ProtectedPlace`]), not in a readable file. The sessions of Seerr (also the one without
/// a server in its key), where Seerr and the music server are, and the headers of the servers.
pub fn is_protected_setting(key: &str) -> bool {
    let name = key.split('|').next().unwrap_or(key);
    key == OWN_HEADERS_KEY || matches!(name, "seerr" | "seerrParked") || {
        let name = name
            .strip_suffix("Parked")
            .or_else(|| name.strip_suffix("Kept"))
            .unwrap_or(name);
        matches!(name, "seerrServer" | "droppedneedleServer")
    }
}

/// The settings key of the own headers of all servers.
pub const OWN_HEADERS_KEY: &str = "net.ownHeaders";

/// The Seerr session of `account_key` goes with its sign-out, on this device only: the other devices are not told. The other
/// profiles of the server keep theirs. With `last` ([`swiftly_accounts::is_last_of_server`]) everything of Seerr on that
/// server goes: where it is, its headers, the mode, and what profiles left that are gone. Whoever lost them that way gets
/// them back from the server's copy after a new sign-in, though both sides have the same change time ([`StoreSync::run`]).
pub fn forget_seerr(store: &dyn KeyValueStore, suffix: &str, account_key: &str, last: bool) {
    let _slots = slots_lock();
    if last {
        let mut lost = vec![account_key.to_owned()];
        for key in store.keys() {
            if is_seerr_of(&key, suffix) {
                lost.extend(parked_for(&key).map(str::to_owned));
                let _ = store.remove(&key);
            }
        }
        for who in lost {
            note_seerr_gone(store, &who);
        }
        return;
    }
    let (parked, parked_time) = seerr_parked_keys(suffix, account_key);
    let mut gone = vec![parked, parked_time];
    // The owner stays noted: the next profile parks the empty slot and brings its own session (`scope_seerr`).
    if store.get_string(&seerr_owner_key(suffix)).as_deref() == Some(account_key) {
        gone.extend([seerr_key(suffix), seerr_time_key(suffix)]);
    }
    for key in gone {
        let _ = store.remove(&key);
    }
}

/// The profile whose Seerr address or mode is put aside under `key`.
fn parked_for(key: &str) -> Option<&str> {
    let (name, rest) = key.split_once('|')?;
    let name = name.strip_suffix("Parked")?;
    swiftly_settings::sync::NEVER_INHERITED
        .contains(&name)
        .then(|| rest.split_once('|'))?
        .map(|(_, who)| who)
}

/// Puts the minus sign before the server time of `who`, see [`keys::REMOTE`]. A profile that never met its server's copy has
/// none and takes that copy anyway.
fn note_seerr_gone(store: &dyn KeyValueStore, who: &str) {
    let at = if book_holder(store).is_none_or(|holder| holder == who) {
        keys::REMOTE.to_owned()
    } else {
        parked_book_key(keys::REMOTE, who)
    };
    if let Some(ms) = millis(store, &at).filter(|ms| *ms > 0.0) {
        let _ = store.set(&at, swiftly_settings::Value::Double(-ms));
    }
}

/// The server's change time at the last run (milliseconds), and whether a sign-out took the Seerr settings since
/// ([`keys::REMOTE`]).
fn server_time(store: &dyn KeyValueStore) -> (Option<f64>, bool) {
    let kept = millis(store, keys::REMOTE);
    (kept.map(f64::abs), kept.is_some_and(|ms| ms < 0.0))
}

/// Whether the profile of `store` still awaits its server's Seerr settings: a sign-out took them off this device, or no run
/// has met the server's copy yet. The next one brings them.
pub fn seerr_settings_gone(store: &ProfileStore) -> bool {
    awaits_seerr(millis(store, keys::REMOTE))
}

/// Whether `key` is an entry of Seerr (or of the music server beside it) for the server of `suffix`, however its address is
/// written.
fn is_seerr_of(key: &str, suffix: &str) -> bool {
    const NAMES: [&str; 8] = [
        "seerr",
        "seerrSyncTime",
        "seerrOwner",
        "seerrParked",
        "seerrParkedTime",
        "seerrServer",
        "seerrModus",
        "droppedneedleServer",
    ];
    let server = |s: &str| swiftly_accounts::identity_of_address(s.trim_start_matches('|'));
    let Some((name, rest)) = key.split_once('|') else {
        return false;
    };
    let plain = name
        .strip_suffix("Parked")
        .or_else(|| name.strip_suffix("Kept"))
        .unwrap_or(name);
    (NAMES.contains(&name) || NAMES.contains(&plain))
        && !suffix.is_empty()
        && server(rest.split('|').next().unwrap_or(rest)) == server(suffix)
}

/// Keeps a server's Seerr session after the silent move to https. Every device moves by itself, so the sync is not told: the
/// others would take the address without a cookie and lose the session they have.
pub fn move_seerr(store: &dyn KeyValueStore, suffix: &str, access: &swiftly_seerr::SeerrAccess) {
    if let Ok(data) = serde_json::to_vec(access) {
        let _ = store.set(&seerr_key(suffix), swiftly_settings::Value::Data(data));
        seerr_own_doing(store, suffix);
    }
}

/// The change time below zero: what the device holds now is its own doing (`SettingsSync::seerr_step`).
fn seerr_own_doing(store: &dyn KeyValueStore, suffix: &str) {
    if let Some(changed) = millis(store, &seerr_time_key(suffix)) {
        let _ = store.set(
            &seerr_time_key(suffix),
            swiftly_settings::Value::Double(-changed.abs()),
        );
    }
}

/// The store key of the Seerr cookie of one profile on one server, in the secret store (never in the key-value store).
pub fn seerr_cookie_name(suffix: &str, account_key: &str) -> String {
    format!("seerr-cookie|{suffix}|{account_key}")
}

/// [`store_seerr`] with the cookie kept apart: the key-value store gets the address and headers, the `secrets` get the
/// cookie under [`seerr_cookie_name`]. With `None` both are dropped.
pub fn store_seerr_with(
    store: &dyn KeyValueStore,
    secrets: &dyn swiftly_accounts::SecretStore,
    suffix: &str,
    account_key: &str,
    access: Option<&swiftly_seerr::SeerrAccess>,
    now_seconds: f64,
) {
    let name = seerr_cookie_name(suffix, account_key);
    match access {
        Some(a) if !a.cookie.is_empty() => secrets.set(&name, &a.cookie),
        _ => secrets.remove(&name),
    }
    let blank = access.map(|a| swiftly_seerr::SeerrAccess {
        cookie: String::new(),
        ..a.clone()
    });
    store_seerr(store, suffix, blank.as_ref(), now_seconds);
}

/// [`stored_seerr`] with the cookie read from the `secrets`.
pub fn stored_seerr_with(
    store: &dyn KeyValueStore,
    secrets: &dyn swiftly_accounts::SecretStore,
    suffix: &str,
    account_key: &str,
) -> Option<swiftly_seerr::SeerrAccess> {
    let mut access = stored_seerr(store, suffix)?;
    access.cookie = secrets
        .get(&seerr_cookie_name(suffix, account_key))
        .unwrap_or_default();
    Some(access)
}

/// The settings sync of one account over a [`KeyValueStore`].
pub struct StoreSync<T: HttpTransport> {
    core: SettingsSyncCore<T>,
    store: Arc<dyn KeyValueStore>,
    suffix: String,
    account_key: String,
    takes_the_slots: bool,
    owner_mark: Option<String>,
}

/// Records that a sync run ended well at `now` (seconds since 1970).
pub(crate) fn note_synced(store: &dyn KeyValueStore, now: f64) {
    let _ = store.set(
        keys::SYNCED,
        swiftly_settings::Value::Double((now * 1000.0).round()),
    );
}

/// When the settings sync last ended well on this device (seconds since 1970); `None` = never.
pub fn last_synced(store: &dyn KeyValueStore) -> Option<f64> {
    millis(store, keys::SYNCED).map(|ms| ms / 1000.0)
}

/// The sync state as the device itself stored it: off when the switch is off, otherwise idle with the last good run.
pub fn stored_sync_state(store: &dyn KeyValueStore) -> swiftly_settings::sync_state::SyncState {
    use swiftly_settings::sync_state::SyncState;
    if store.get_bool(keys::ON) == Some(false) {
        SyncState::Off
    } else {
        SyncState::Idle {
            last: last_synced(store),
        }
    }
}

pub(crate) fn millis(store: &dyn KeyValueStore, key: &str) -> Option<f64> {
    match store.get(key)? {
        swiftly_settings::Value::Double(d) => Some(d),
        #[allow(clippy::cast_precision_loss)]
        swiftly_settings::Value::Int(i) => Some(i as f64),
        _ => None,
    }
}

impl<T: HttpTransport + 'static> StoreSync<T> {
    /// The sync of the account `account_key` (`Session.accountKey`) whose per-server keys carry `suffix`.
    pub fn new(
        core: SettingsSyncCore<T>,
        store: Arc<dyn KeyValueStore>,
        suffix: &str,
        account_key: &str,
    ) -> Self {
        Self {
            core,
            store,
            suffix: suffix.to_owned(),
            account_key: account_key.to_owned(),
            takes_the_slots: true,
            owner_mark: None,
        }
    }

    /// Where the host notes whose Seerr account the session is (`swiftly_seerr::own_account_slot`): the note goes when a run
    /// stores another session a device up to 1.1.1 sent along. `None` where Seerr could not say it anew: the note stays then.
    pub fn owner_noted_at(mut self, slot: Option<String>) -> Self {
        self.owner_mark = slot;
        self
    }

    /// The sync of an account that may not be in front (any more): a run leaves the slots to the profile that has them and
    /// works on the account's own values, see [`ProfileStore`]. For a host that brings the profile to the front itself.
    pub fn in_place(mut self) -> Self {
        self.takes_the_slots = false;
        self
    }

    /// The account's own settings, wherever they are.
    fn mine(&self) -> ProfileStore {
        ProfileStore::new(Arc::clone(&self.store), &self.suffix, &self.account_key)
    }

    /// One run; `now` is seconds since 1970.
    ///
    /// A profile that signed in again after its sign-out took the Seerr settings gets them from the server's copy, once. A
    /// change of its user's that still waits goes out in the same run.
    pub async fn run(&self, now: f64) -> Ran {
        let store = &self.mine();
        if store.get_bool(keys::ON) == Some(false) {
            return Ran::Off;
        }
        if self.takes_the_slots {
            scope_seerr(&*self.store, &self.suffix, &self.account_key);
            scope_sync_times(&*self.store, &self.suffix, &self.account_key);
            scope_profile_slots(&*self.store, &self.suffix, &self.account_key);
        }
        // A session or an address the device cannot read now is not one it has not got: the server is not told so, and the
        // next run looks again.
        let held_back = ["seerr", "seerrServer", "droppedneedleServer"]
            .iter()
            .any(|name| store.is_unreadable(&format!("{name}{}", self.suffix)));
        if held_back {
            return Ran::Unreachable;
        }
        let started = millis(store, keys::TIME);
        let (remote_seen, seerr_gone) = server_time(store);
        let awaits = seerr_settings_gone(store);
        // In whole milliseconds, as the rules compare.
        let waits = matches!((started, remote_seen), (Some(mine), Some(theirs)) if mine.round() > theirs.round());
        let regains = seerr_gone && !waits;
        // The times are the account's own: one that synced here before is no other account when it is back.
        let other = regains
            || self.store.get_string(keys::ACCOUNT).as_deref() != Some(self.account_key.as_str())
                && remote_seen.is_none_or(|ms| ms <= 0.0);
        // The minus sign stays until the server's Seerr settings were taken, also when a sign-out sets it during this run, and
        // comes when a first run could not take them.
        let keep_remote = |ms: f64, taken: bool| {
            let gone = seerr_settings_gone(store) && !taken;
            let _ = store.set(
                keys::REMOTE,
                swiftly_settings::Value::Double(if gone { -ms } else { ms }),
            );
        };
        let local_before = synced_values(store, &self.suffix);
        // The Seerr session of this server travels with the settings: taken over from the server's other devices,
        // written when this one connected last.
        let seerr_before = stored_seerr(store, &self.suffix);
        let seerr_json = seerr_before
            .as_ref()
            .and_then(|a| serde_json::to_string(a).ok());
        let seerr_changed = millis(store, &seerr_time_key(&self.suffix)).map(|ms| ms / 1000.0);
        let round = self
            .core
            .round(
                &synced_values(store, &self.suffix),
                started.map(|ms| ms / 1000.0),
                remote_seen.map(|ms| ms / if seerr_gone { -1000.0 } else { 1000.0 }),
                other,
                now,
                seerr_json.as_deref(),
                seerr_changed,
            )
            .await;
        // Not when the user connected or disconnected while the answer was on its way.
        if stored_seerr(store, &self.suffix) == seerr_before {
            match &round.seerr {
                SeerrOutcome::Adopt { access, changed } => {
                    let adopted: Option<swiftly_seerr::SeerrAccess> =
                        serde_json::from_str(access).ok();
                    store_seerr(store, &self.suffix, adopted.as_ref(), *changed);
                    if let Some(mark) = &self.owner_mark
                        && adopted.is_some_and(|a| a.brings_another_session(seerr_before.as_ref()))
                    {
                        let _ = self.store.remove(mark);
                    }
                }
                SeerrOutcome::Pushed { changed } => {
                    let _ = store.set(
                        &seerr_time_key(&self.suffix),
                        swiftly_settings::Value::Double((changed * 1000.0).round()),
                    );
                }
                SeerrOutcome::Nothing => {}
            }
        }
        if round.remote_changed > 0.0 {
            keep_remote(round.remote_changed * 1000.0, false);
        }
        match round.settings {
            SyncOutcome::Unreachable => Ran::Unreachable,
            SyncOutcome::ReadOnly => Ran::ReadOnly,
            SyncOutcome::NoCapability => Ran::NoCapability,
            SyncOutcome::Apply { values, changed } => {
                let current = millis(store, keys::TIME);
                let here = synced_values(store, &self.suffix);
                let unstamped = current == started && here != local_before;
                let step = settle(Settled::Applied { changed }, started, current);
                let mut typed: BTreeMap<String, swiftly_settings::sync::SyncValue> = values
                    .iter()
                    .filter_map(|(name, text)| {
                        let entry = swiftly_settings::sync::ENTRIES
                            .iter()
                            .find(|e| e.name == name)?;
                        Some((
                            name.clone(),
                            swiftly_settings::sync::SyncValue::decode(text, entry.kind)?,
                        ))
                    })
                    .collect();
                // Edited here while the answer was on its way: that setting stays and goes out with the next run. The others
                // are taken now. The server's time is noted above, so the next run would write their old values over them.
                if unstamped || !step.apply_values {
                    let value = |of: &[(String, String)], name: &str| {
                        of.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone())
                    };
                    typed.retain(|name, _| value(&here, name) == value(&local_before, name));
                    let _ = swiftly_settings::sync::apply_to_store(store, &self.suffix, &typed);
                    // By a shell that does not stamp at the edit.
                    if unstamped {
                        stamp_change(store, now);
                    }
                    return if typed.is_empty() {
                        Ran::Nothing
                    } else {
                        Ran::Applied
                    };
                }
                let _ = swiftly_settings::sync::apply_to_store(store, &self.suffix, &typed);
                self.remember(&step, now);
                if awaits {
                    keep_remote(changed * 1000.0, true);
                }
                Ran::Applied
            }
            SyncOutcome::Pushed { changed } => {
                let step = settle(
                    Settled::Pushed { changed },
                    started,
                    millis(store, keys::TIME),
                );
                self.remember(&step, now);
                keep_remote(changed * 1000.0, awaits);
                Ran::Pushed
            }
            SyncOutcome::Nothing => {
                let step = settle(Settled::Nothing, started, millis(store, keys::TIME));
                self.remember(&step, now);
                if let (true, Some(ms)) = (awaits, server_time(store).0) {
                    keep_remote(ms, true);
                }
                Ran::Nothing
            }
        }
    }

    /// Carries out what [`settle`] decided.
    fn remember(&self, step: &Settle, now: f64) {
        let store = &self.mine();
        note_synced(store, now);
        if let Some(ms) = step.write_time {
            let _ = store.set(keys::TIME, swiftly_settings::Value::Double(ms));
        }
        if step.write_account {
            let _ = store.set(
                keys::ACCOUNT,
                swiftly_settings::Value::Str(self.account_key.clone()),
            );
        }
    }
}

/// Whether the device last synced with another account (so its change stamp belongs to that one and must be dropped
/// before this account's first run). A device that never synced (`stored` is `None`) keeps its stamp.
pub fn account_switched(stored: Option<&str>, account: &str) -> bool {
    stored.is_some_and(|s| !s.is_empty() && s != account)
}

/// How a settings run ended, for [`settle`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Settled {
    /// The server's values were (to be) taken; `changed` is the server's change time in seconds.
    Applied {
        /// The server's change time (seconds).
        changed: f64,
    },
    /// The device's values went to the server with this change time (seconds).
    Pushed {
        /// The change time written (seconds).
        changed: f64,
    },
    /// Both sides agree, or there was nothing to write.
    Nothing,
}

/// What the device's sync bookkeeping does after a run. The store runner and the Apple and Android shells all use
/// it; no shell keeps a copy of these rules.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Settle {
    /// The synced values may be written into the store (applied runs only).
    pub apply_values: bool,
    /// The new change time of the device's values, in milliseconds.
    pub write_time: Option<f64>,
    /// Remember the account of this run.
    pub write_account: bool,
    /// Something changed while the answer was on its way: run once more.
    pub again: bool,
}

/// The bookkeeping after a run. `started` is the change time before the run, `current` the one now: a user change that
/// stamped in between must survive (a push answer never sets the stamp back over it, an apply never overwrites it).
pub fn settle(outcome: Settled, started: Option<f64>, current: Option<f64>) -> Settle {
    let edited = current != started;
    match outcome {
        Settled::Applied { changed } => {
            if edited {
                return Settle {
                    again: true,
                    ..Settle::default()
                };
            }
            Settle {
                apply_values: true,
                write_time: Some(changed * 1000.0),
                write_account: true,
                ..Settle::default()
            }
        }
        Settled::Pushed { changed } => Settle {
            write_time: (!edited).then_some(changed * 1000.0),
            write_account: true,
            again: edited,
            ..Settle::default()
        },
        Settled::Nothing => Settle {
            write_account: true,
            ..Settle::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use swiftly_net::HttpResponse;
    use swiftly_settings::{MemoryStore, Value as Stored};

    #[test]
    fn a_push_answer_never_sets_back_a_stamp_made_during_the_push() {
        let step = settle(Settled::Pushed { changed: 1.0 }, Some(1000.0), Some(1500.0));
        assert_eq!(step.write_time, None);
        assert!(step.again && step.write_account);
        let step = settle(Settled::Pushed { changed: 1.0 }, Some(1000.0), Some(1000.0));
        assert_eq!(step.write_time, Some(1000.0));
        assert!(!settle(Settled::Applied { changed: 2.0 }, Some(1.0), Some(2.0)).apply_values);
        assert!(account_switched(Some("a"), "b") && !account_switched(None, "b"));
    }

    const HOME: &str = "https://home.example.de";

    /// Seerr of two servers: anna in front at `HOME`, ben parked there, cleo at the other one.
    fn two_seerrs() -> MemoryStore {
        let store = MemoryStore::new();
        for key in [
            "net.ownHeaders",
            "seerr|https://home.example.de",
            "seerrSyncTime|https://home.example.de",
            "seerrParked|https://home.example.de|https://home.example.de|ben",
            "seerrParkedTime|https://home.example.de|https://home.example.de|ben",
            "seerrServer|https://home.example.de",
            "seerrServerParked|https://home.example.de|https://home.example.de|ben",
            "seerrModus|https://home.example.de",
            "droppedneedleServer|https://home.example.de",
            "startReihenfolge|https://home.example.de",
            "seerr|https://away.example.de",
            "seerrServer|https://away.example.de",
            "seerrModus|https://away.example.de",
        ] {
            store.set(key, Stored::Str(key.to_owned())).unwrap();
        }
        for (server, who) in [(HOME, "anna"), ("https://away.example.de", "cleo")] {
            let owner = Stored::Str(format!("{server}|{who}"));
            store.set(&format!("seerrOwner|{server}"), owner).unwrap();
        }
        store
    }

    #[test]
    fn a_sign_out_forgets_the_session_of_that_account_only() {
        let (suffix, before) = (format!("|{HOME}"), two_seerrs().keys());
        let gone = |who: &str| {
            let store = two_seerrs();
            forget_seerr(&store, &suffix, &format!("{HOME}|{who}"), false);
            let left = store.keys();
            let mut gone = before.clone();
            gone.retain(|k| !left.contains(k));
            gone
        };
        assert_eq!(
            gone("anna"),
            [
                "seerrSyncTime|https://home.example.de",
                "seerr|https://home.example.de"
            ]
        );
        assert_eq!(
            gone("ben"),
            [
                "seerrParkedTime|https://home.example.de|https://home.example.de|ben",
                "seerrParked|https://home.example.de|https://home.example.de|ben"
            ]
        );
        assert!(gone("dora").is_empty());

        // Who comes next finds their own session, and nobody parks anything for the one who left.
        let (store, ben) = (two_seerrs(), format!("{HOME}|ben"));
        forget_seerr(&store, &suffix, &format!("{HOME}|anna"), false);
        scope_seerr(&store, &suffix, &ben);
        let session = store.get_string(&seerr_key(&suffix)).unwrap();
        assert!(session.ends_with("|ben"));
        assert!(!store.keys().iter().any(|k| k.ends_with("|anna")));
    }

    #[test]
    fn the_last_sign_out_forgets_seerr_of_that_server_only() {
        // Also when the address of the settings is written differently.
        for suffix in ["|https://home.example.de", "|https://Home.example.de/"] {
            let store = two_seerrs();
            forget_seerr(&store, suffix, &format!("{HOME}|anna"), true);
            assert_eq!(
                store.keys(),
                [
                    "net.ownHeaders",
                    "seerrModus|https://away.example.de",
                    "seerrOwner|https://away.example.de",
                    "seerrServer|https://away.example.de",
                    "seerr|https://away.example.de",
                    "startReihenfolge|https://home.example.de",
                ],
                "{suffix}"
            );
        }
    }

    /// The minus sign goes to the one who signs out and to those whose settings were put aside there, wherever their time is.
    #[test]
    fn the_last_sign_out_notes_who_lost_the_seerr_settings() {
        let store = two_seerrs();
        let (anna, ben) = (format!("{HOME}|anna"), format!("{HOME}|ben"));
        let cleo = parked_book_key(keys::REMOTE, "https://away.example.de|cleo");
        let bens = parked_book_key(keys::REMOTE, &ben);
        store.set(keys::BOOK, Stored::Str(anna.clone())).unwrap();
        for key in [keys::REMOTE, &cleo, &bens] {
            store.set(key, Stored::Double(5000.0)).unwrap();
        }
        for _ in 0..2 {
            forget_seerr(&store, &format!("|{HOME}"), &anna, true);
            assert_eq!(millis(&store, keys::REMOTE), Some(-5000.0));
            assert_eq!(millis(&store, &bens), Some(-5000.0));
            assert_eq!(millis(&store, &cleo), Some(5000.0));
        }
        // One of two: nothing of the server's goes.
        let store = two_seerrs();
        store.set(keys::REMOTE, Stored::Double(5000.0)).unwrap();
        forget_seerr(&store, &format!("|{HOME}"), &anna, false);
        assert_eq!(millis(&store, keys::REMOTE), Some(5000.0));
    }

    #[test]
    fn sessions_and_headers_are_protected_settings() {
        for key in two_seerrs().keys() {
            let name = key.split('|').next().unwrap();
            let expected = [
                "net.ownHeaders",
                "seerr",
                "seerrParked",
                "seerrServer",
                "seerrServerParked",
                "droppedneedleServer",
            ];
            assert_eq!(
                is_protected_setting(&key),
                expected.contains(&name),
                "{key}"
            );
        }
        assert!(is_protected_setting("seerr") && is_protected_setting("seerrServerKept|a|b"));
        assert!(!is_protected_setting("seerrModusParked|a|b"));
    }

    /// A store whose vault fails for one key.
    struct Failing(MemoryStore, String);

    impl KeyValueStore for Failing {
        fn get(&self, key: &str) -> Option<Stored> {
            self.0.get(key).filter(|_| key != self.1)
        }
        fn set(&self, key: &str, value: Stored) -> Result<(), swiftly_settings::StoreError> {
            self.0.set(key, value)
        }
        fn remove(&self, key: &str) -> Result<(), swiftly_settings::StoreError> {
            self.0.remove(key)
        }
        fn keys(&self) -> Vec<String> {
            self.0.keys()
        }
        fn is_unreadable(&self, key: &str) -> bool {
            key == self.1
        }
    }

    #[test]
    fn what_cannot_be_read_does_not_change_places() {
        let ben = format!("{HOME}|ben");
        for key in [
            format!("seerr|{HOME}"),
            format!("seerrParked|{HOME}|{ben}"),
            format!("seerrServer|{HOME}"),
            format!("seerrServerParked|{HOME}|{ben}"),
        ] {
            let store = Failing(two_seerrs(), key.clone());
            scope_seerr(&store, &format!("|{HOME}"), &ben);
            scope_profile_slots(&store, &format!("|{HOME}"), &ben);
            assert_eq!(store.0.get_string(&key), Some(key));
        }
    }

    #[test]
    fn a_session_that_cannot_be_read_is_not_synced_as_missing() {
        let server = Arc::new(Server(Mutex::new(b"{}".to_vec())));
        let store = Arc::new(Failing(two_seerrs(), format!("seerr|{HOME}")));
        store.0.set(keys::TIME, Stored::Double(9e12)).unwrap();
        let core = SettingsSyncCore {
            transport: Arc::clone(&server),
            base: HOME.into(),
            user_id: "u1".into(),
            headers: Vec::new(),
            kind: swiftly_jellyfin::ServerKind::Jellyfin,
        };
        let who = format!("{HOME}|anna");
        let suffix = format!("|{HOME}");
        let sync = StoreSync::new(core, Arc::<Failing>::clone(&store), &suffix, &who);
        let before = store.0.keys();
        let ran = futures_executor::block_on(sync.run(10_000.0));
        assert!(matches!(ran, Ran::Unreachable));
        assert_eq!(*server.0.lock().unwrap(), b"{}");
        assert!(before.iter().all(|k| store.0.contains(k)));
    }

    /// A server that keeps one display-preferences document, like Jellyfin does.
    struct Server(Mutex<Vec<u8>>);

    impl HttpTransport for Server {
        async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            assert!(
                r.url
                    .as_str()
                    .contains("DisplayPreferences/swiftly?userId=u1&client=Swiftly"),
                "{}",
                r.url
            );
            let mut doc = self.0.lock().unwrap();
            if let Some(body) = r.body {
                *doc = body;
                return Ok(HttpResponse::new(204, Vec::new()));
            }
            Ok(HttpResponse::new(200, doc.clone()))
        }
    }

    /// A server that has no such call, or a gateway's other server that has none: only the first one says something about
    /// the settings, the second is no answer and is asked again.
    #[test]
    fn a_missing_call_counts_only_from_the_server_asked() {
        struct Missing(u16, bool);
        impl HttpTransport for Missing {
            async fn send(&self, _: HttpRequest) -> Result<HttpResponse, ErrorKind> {
                let mut answer = HttpResponse::new(self.0, Vec::new());
                answer.elsewhere = self.1;
                Ok(answer)
            }
        }
        for status in [404, 405, 501] {
            for (elsewhere, expected) in [(false, Ran::NoCapability), (true, Ran::Unreachable)] {
                let core = SettingsSyncCore {
                    transport: Arc::new(Missing(status, elsewhere)),
                    base: "https://server.test".into(),
                    user_id: "u1".into(),
                    headers: Vec::new(),
                    kind: swiftly_jellyfin::ServerKind::Jellyfin,
                };
                let store = Arc::new(MemoryStore::new());
                let sync = StoreSync::new(core, store, "https://server.test", "acct");
                let ran = futures_executor::block_on(sync.run(1000.0));
                assert_eq!(ran, expected, "{status}, elsewhere: {elsewhere}");
            }
        }
    }

    fn device(server: &Arc<Server>) -> (Arc<MemoryStore>, StoreSync<Server>) {
        let store = Arc::new(MemoryStore::new());
        let core = SettingsSyncCore {
            transport: Arc::clone(server),
            base: "https://server.test".into(),
            user_id: "u1".into(),
            headers: Vec::new(),
            kind: swiftly_jellyfin::ServerKind::Jellyfin,
        };
        let sync = StoreSync::new(
            core,
            Arc::<MemoryStore>::clone(&store),
            "https://server.test",
            "acct",
        );
        (store, sync)
    }

    fn list(items: &[&str]) -> Stored {
        Stored::StrList(items.iter().map(|s| (*s).to_owned()).collect())
    }

    #[test]
    fn live_tv_switched_off_on_the_phone_is_off_on_the_tablet() {
        // Live TV switched off on the iPhone must stay off here too; the row still sat on top.
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (tablet, tablet_run) = device(&server);
        let (phone, phone_run) = device(&server);
        tablet.set("liveAktiv", Stored::Bool(true)).unwrap();
        stamp_change(&*tablet, 1000.0);
        assert_eq!(
            futures_executor::block_on(tablet_run.run(1001.0)),
            Ran::Pushed
        );
        // Both devices are in step before the switch (the phone has synced once).
        futures_executor::block_on(phone_run.run(1500.0));
        assert_eq!(phone.get("liveAktiv"), Some(Stored::Bool(true)));
        phone.set("liveAktiv", Stored::Bool(false)).unwrap();
        stamp_change(&*phone, 2000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(2001.0)),
            Ran::Pushed
        );
        assert_eq!(
            futures_executor::block_on(tablet_run.run(2100.0)),
            Ran::Applied
        );
        assert_eq!(tablet.get("liveAktiv"), Some(Stored::Bool(false)));
    }

    #[test]
    fn closed_arrival_banners_of_an_old_phone_survive_a_newer_tablet_document() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (tablet, tablet_run) = device(&server);
        let (phone, phone_run) = device(&server);
        // The phone closed 1 and 5 weeks ago and synced then; the tablet closed 5 and 9 just now.
        phone
            .set("seerrArrivalDismissed", list(&["1", "5"]))
            .unwrap();
        stamp_change(&*phone, 1000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(1001.0)),
            Ran::Pushed
        );
        tablet
            .set("seerrArrivalDismissed", list(&["5", "9"]))
            .unwrap();
        stamp_change(&*tablet, 2000.0);
        // The tablet's document is newer: the phone applies it, yet keeps 1, and writes the union back.
        let again = futures_executor::block_on(tablet_run.run(2001.0));
        assert!(matches!(again, Ran::Pushed | Ran::Applied), "{again:?}");
        assert_eq!(
            futures_executor::block_on(phone_run.run(2100.0)),
            Ran::Applied
        );
        let ids = |s: &MemoryStore| match s.get("seerrArrivalDismissed") {
            Some(Stored::StrList(l)) => l,
            other => panic!("{other:?}"),
        };
        assert_eq!(ids(&phone), ["1", "5", "9"]);
        // The tablet learns 1 from the server on its next runs.
        for t in [2200.0, 2300.0] {
            futures_executor::block_on(tablet_run.run(t));
        }
        assert_eq!(ids(&tablet), ["1", "5", "9"]);
    }

    #[test]
    fn a_device_without_its_own_start_order_takes_the_servers_even_when_it_is_newer() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (tablet, tablet_run) = device(&server);
        let key = swiftly_settings::key::server_key("startReihenfolge", "https://server.test");
        phone.set(&key, list(&["neueSerien", "seerr"])).unwrap();
        phone.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*phone, 1000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(1001.0)),
            Ran::Pushed
        );
        // The tablet met the server already (took the document), then lost its order and changed another setting later:
        // the order still comes back to it although its own stamp is newer.
        assert_eq!(
            futures_executor::block_on(tablet_run.run(1500.0)),
            Ran::Applied
        );
        tablet.remove(&key).unwrap();
        tablet.set("zurueckSek", Stored::Int(30)).unwrap();
        stamp_change(&*tablet, 2000.0);
        futures_executor::block_on(tablet_run.run(2001.0));
        assert_eq!(tablet.get(&key), Some(list(&["neueSerien", "seerr"])));
        assert_eq!(tablet.get_int("zurueckSek"), Some(30));
        // With its own order the newer device keeps it (last writer wins).
        tablet.set(&key, list(&["seerr"])).unwrap();
        stamp_change(&*tablet, 3000.0);
        futures_executor::block_on(tablet_run.run(3001.0));
        assert_eq!(tablet.get(&key), Some(list(&["seerr"])));
    }

    /// The last account of a server signs out and in again: both sides have the same change time, and the mode and the typed
    /// address come back all the same. A change that still waited then is kept, here and there.
    #[test]
    fn after_the_last_sign_out_the_seerr_settings_come_back() {
        const SERVER: &str = "https://server.test";
        let mode = swiftly_settings::key::server_key("seerrModus", SERVER);
        let place = swiftly_settings::key::server_key("seerrServer", SERVER);
        let typed = Stored::Data(br#"{"address":"https://seerr.test","source":"typed"}"#.to_vec());
        for waiting in [false, true] {
            let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
            let (store, sync) = device(&server);
            let run = |now: f64| futures_executor::block_on(sync.run(now));
            store.set(&mode, Stored::Str("manual".into())).unwrap();
            store.set(&place, typed.clone()).unwrap();
            store.set("vorSek", Stored::Int(30)).unwrap();
            stamp_change(&*store, 1000.0);
            assert_eq!(run(1001.0), Ran::Pushed);
            if waiting {
                store.set("vorSek", Stored::Int(10)).unwrap();
                stamp_change(&*store, 2000.0);
            }

            forget_seerr(&*store, SERVER, "acct", true);
            assert_eq!((store.get(&mode), store.get(&place)), (None, None));
            assert_eq!(run(3000.0), Ran::Applied);
            assert_eq!(store.get_string(&mode).as_deref(), Some("manual"));
            assert_eq!(store.get(&place), Some(typed.clone()));
            let kept = if waiting { 10 } else { 30 };
            assert_eq!(store.get_int("vorSek"), Some(kept));
            let there = String::from_utf8(server.0.lock().unwrap().clone()).unwrap();
            assert!(
                there.contains(&format!(r#""swiftly.vorSek":"{kept}""#)),
                "{there}"
            );

            // Once: an address the person removes later stays away.
            store.remove(&place).unwrap();
            stamp_change(&*store, 4000.0);
            assert_eq!(run(4001.0), Ran::Pushed);
            assert_eq!(run(4100.0), Ran::Nothing);
            assert_eq!(store.get(&place), None);
        }
    }

    /// Signed in again after the last sign-out, and the automatic search stored an address before the first run got an answer:
    /// the one a person typed stays on the server and comes back, whatever else waited and however often the server was away.
    #[test]
    fn a_found_seerr_address_never_replaces_the_typed_one_on_the_server() {
        const SERVER: &str = "https://server.test";
        let mode = swiftly_settings::key::server_key("seerrModus", SERVER);
        let place = swiftly_settings::key::server_key("seerrServer", SERVER);
        let typed = Stored::Data(br#"{"address":"https://seerr.test","source":"typed"}"#.to_vec());
        let found = Stored::Data(br#"{"address":"https://found.test","source":"found"}"#.to_vec());
        // Whether the shell noted the found address as a change, and whether a change of the person's waits as well.
        for (stamped, waiting) in [(true, false), (true, true), (false, false)] {
            let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
            let (store, sync) = device(&server);
            let run = |now: f64| futures_executor::block_on(sync.run(now));
            let doc = || String::from_utf8(server.0.lock().unwrap().clone()).unwrap();
            store.set(&mode, Stored::Str("manual".into())).unwrap();
            store.set(&place, typed.clone()).unwrap();
            store.set("vorSek", Stored::Int(30)).unwrap();
            stamp_change(&*store, 1000.0);
            assert_eq!(run(1001.0), Ran::Pushed);

            forget_seerr(&*store, SERVER, "acct", true);
            store.set(&place, found.clone()).unwrap();
            if waiting {
                store.set("vorSek", Stored::Int(10)).unwrap();
            }
            if stamped {
                stamp_change(&*store, 2000.0);
            }
            let there = std::mem::replace(&mut *server.0.lock().unwrap(), b"none".to_vec());
            assert_eq!(run(2001.0), Ran::Unreachable);
            *server.0.lock().unwrap() = there;

            assert_eq!(run(3000.0), Ran::Applied);
            assert_eq!(store.get(&place), Some(typed.clone()));
            assert_eq!(store.get_string(&mode).as_deref(), Some("manual"));
            let kept = if waiting { 10 } else { 30 };
            assert_eq!(store.get_int("vorSek"), Some(kept));
            assert!(
                doc().contains("https://seerr.test") && !doc().contains("https://found.test"),
                "{}",
                doc()
            );
            assert!(
                doc().contains(&format!(r#""swiftly.vorSek":"{kept}""#)),
                "{}",
                doc()
            );
            // It is over: the next runs change nothing.
            assert_eq!(run(4000.0), Ran::Nothing);
            assert_eq!(store.get(&place), Some(typed.clone()));
        }
    }

    /// The same moment, but a person entered the address, the mode and the music server by hand: all of it stays and reaches
    /// the server, also when the shell has not noted the change yet. What the person left alone comes from the server.
    #[test]
    fn what_a_person_enters_before_the_first_run_stays_and_is_sent() {
        const SERVER: &str = "https://server.test";
        let mode = swiftly_settings::key::server_key("seerrModus", SERVER);
        let place = swiftly_settings::key::server_key("seerrServer", SERVER);
        let music = swiftly_settings::key::server_key("droppedneedleServer", SERVER);
        let typed = |host: &str| {
            Stored::Data(format!(r#"{{"address":"https://{host}","source":"typed"}}"#).into_bytes())
        };
        let needle =
            |host: &str| Stored::Data(format!(r#"{{"address":"https://{host}"}}"#).into_bytes());
        for (stamped, all) in [(true, true), (true, false), (false, true)] {
            let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
            let (store, sync) = device(&server);
            let run = |now: f64| futures_executor::block_on(sync.run(now));
            store.set(&mode, Stored::Str("manual".into())).unwrap();
            store.set(&place, typed("old.test")).unwrap();
            store.set(&music, needle("old-music.test")).unwrap();
            stamp_change(&*store, 1000.0);
            assert_eq!(run(1001.0), Ran::Pushed);

            forget_seerr(&*store, SERVER, "acct", true);
            store.set(&place, typed("new.test")).unwrap();
            if all {
                store.set(&mode, Stored::Str("auto".into())).unwrap();
                store.set(&music, needle("new-music.test")).unwrap();
            }
            if stamped {
                stamp_change(&*store, 2000.0);
            }
            assert!(matches!(run(3000.0), Ran::Applied | Ran::Pushed));
            let (its_mode, its_music) = if all {
                ("auto", "new-music.test")
            } else {
                ("manual", "old-music.test")
            };
            let holds = |store: &MemoryStore| {
                assert_eq!(store.get(&place), Some(typed("new.test")));
                assert_eq!(store.get_string(&mode).as_deref(), Some(its_mode));
                assert_eq!(store.get(&music), Some(needle(its_music)));
            };
            holds(&store);
            assert_eq!(run(4000.0), Ran::Nothing);
            holds(&store);
            // Another device gets the same.
            let (other, other_sync) = device(&server);
            assert_eq!(
                futures_executor::block_on(other_sync.run(5000.0)),
                Ran::Applied
            );
            holds(&other);
        }
    }

    const PLACE: &str = "https://server.test";

    fn seerr_doc(server: &Server) -> BTreeMap<String, String> {
        let body = server.0.lock().unwrap().clone();
        DisplayPreferencesCopy::from_body(&body)
            .unwrap()
            .custom_prefs()
    }

    /// A device after the last sign-out and a new sign-in, next to a server that holds the settings `there` (from 1000 s). The
    /// search has found Seerr at `found.test` and there is a session of `cookie` at it, made at 2000 s.
    fn found_and_signed_in(
        there: &[(&str, &str)],
        by_hand: bool,
    ) -> (Arc<MemoryStore>, StoreSync<Server>, Arc<Server>) {
        let mut prefs = BTreeMap::from([
            ("swiftly.vorSek", "30"),
            ("swiftly.changed", "1000000"),
            ("swiftly.format", "1"),
        ]);
        prefs.extend(there.iter().copied());
        let doc = serde_json::json!({ "CustomPrefs": prefs }).to_string();
        let server = Arc::new(Server(Mutex::new(doc.into_bytes())));
        let (store, sync) = device(&server);
        assert_eq!(futures_executor::block_on(sync.run(1001.0)), Ran::Applied);
        forget_seerr(&*store, PLACE, "acct", true);
        let _ = store.remove(&seerr_key(PLACE));
        let _ = store.remove(&seerr_time_key(PLACE));
        let place = swiftly_settings::key::server_key("seerrServer", PLACE);
        let found = br#"{"address":"https://found.test","source":"found"}"#;
        store.set(&place, Stored::Data(found.to_vec())).unwrap();
        stamp_change(&*store, 2000.0);
        let session =
            swiftly_seerr::SeerrAccess::new("https://found.test", "connect.sid=made-up", &[]);
        store_seerr(&*store, PLACE, Some(&session), 2000.0);
        if !by_hand {
            move_seerr(&*store, PLACE, &session);
        }
        (store, sync, server)
    }

    /// The app signed in by itself where the search found Seerr, before the server had answered: what the server knows wins,
    /// the connection there or the address typed there, and neither the found address nor the cookie gets to it.
    #[test]
    fn a_connection_the_app_made_gives_way_to_the_servers() {
        let access = r#"{"adresse":"https://seerr.test","keks":""}"#;
        let typed = r#"{"address":"https://seerr.test","source":"typed"}"#;
        let connection = [
            ("swiftly.seerr", access),
            ("swiftly.seerrChanged", "900000"),
            ("swiftly.seerrServer", typed),
        ];
        for there in [&connection[..], &connection[2..], &connection[..2]] {
            let (store, sync, server) = found_and_signed_in(there, false);
            futures_executor::block_on(sync.run(3000.0));
            let session = stored_seerr(&*store, PLACE).unwrap();
            assert_eq!(session.address, "https://seerr.test");
            assert_eq!(
                session.cookie, "",
                "the old cookie belongs to another address"
            );
            for now in [4000.0, 5000.0] {
                let doc = seerr_doc(&server);
                assert!(
                    doc.values()
                        .all(|v| !v.contains("found.test") && !v.contains("made-up")),
                    "{doc:?}"
                );
                futures_executor::block_on(sync.run(now));
            }
        }
    }

    /// The server knows the same address: the session stays, and nothing is written about it.
    #[test]
    fn a_connection_the_app_made_stays_at_the_servers_own_address() {
        let there = [
            (
                "swiftly.seerr",
                r#"{"adresse":"https://found.test","keks":""}"#,
            ),
            ("swiftly.seerrChanged", "900000"),
        ];
        let (store, sync, server) = found_and_signed_in(&there, false);
        futures_executor::block_on(sync.run(3000.0));
        let session = stored_seerr(&*store, PLACE).unwrap();
        assert_eq!(session.cookie, "connect.sid=made-up");
        assert_eq!(seerr_doc(&server)["swiftly.seerrChanged"], "900000");
    }

    /// A server that knows nothing of Seerr hears of the connection as ever, without the cookie.
    #[test]
    fn a_connection_the_app_made_is_told_only_where_nothing_is_known() {
        let (store, sync, server) = found_and_signed_in(&[], false);
        futures_executor::block_on(sync.run(3000.0));
        let doc = seerr_doc(&server);
        assert!(doc["swiftly.seerr"].contains("https://found.test"));
        assert!(!doc["swiftly.seerr"].contains("made-up"));
        assert_eq!(doc["swiftly.seerrChanged"], "2000000");
        assert!(stored_seerr(&*store, PLACE).is_some());
    }

    /// Somebody disconnected on another device: a connection the app made ends, whether or not the server still names an
    /// address. One a person made since then stays and is sent.
    #[test]
    fn a_connection_the_app_made_ends_where_somebody_disconnected() {
        let gone = [
            ("swiftly.seerr", ""),
            ("swiftly.seerrChanged", "900000"),
            (
                "swiftly.seerrServer",
                r#"{"address":"https://seerr.test","source":"typed"}"#,
            ),
        ];
        for there in [&gone[..], &gone[..2]] {
            let (store, sync, server) = found_and_signed_in(there, false);
            for now in [3000.0, 4000.0, 5000.0] {
                futures_executor::block_on(sync.run(now));
                assert_eq!(stored_seerr(&*store, PLACE), None);
                let doc = seerr_doc(&server);
                assert_eq!(doc["swiftly.seerr"], "");
                assert_eq!(doc["swiftly.seerrChanged"], "900000");
            }
            // The mark of the disconnect: a session that is gone, at a time above zero.
            assert_eq!(millis(&*store, &seerr_time_key(PLACE)), Some(900_000.0));

            let (store, sync, server) = found_and_signed_in(there, true);
            futures_executor::block_on(sync.run(3000.0));
            assert!(stored_seerr(&*store, PLACE).is_some());
            assert!(seerr_doc(&server)["swiftly.seerr"].contains("https://found.test"));
        }
    }

    /// A person signed in there by hand: their connection stays with its cookie and is sent, and its address is theirs.
    #[test]
    fn a_connection_made_by_hand_stays_and_is_sent() {
        let there = [
            (
                "swiftly.seerr",
                r#"{"adresse":"https://seerr.test","keks":""}"#,
            ),
            ("swiftly.seerrChanged", "900000"),
            (
                "swiftly.seerrServer",
                r#"{"address":"https://seerr.test","source":"typed"}"#,
            ),
        ];
        let (store, sync, server) = found_and_signed_in(&there, true);
        futures_executor::block_on(sync.run(3000.0));
        let session = stored_seerr(&*store, PLACE).unwrap();
        assert_eq!(session.address, "https://found.test");
        assert_eq!(session.cookie, "connect.sid=made-up");
        let doc = seerr_doc(&server);
        assert!(doc["swiftly.seerr"].contains("https://found.test"));
        assert!(!doc["swiftly.seerr"].contains("made-up"));
        let place = swiftly_settings::key::server_key("seerrServer", PLACE);
        let Some(Stored::Data(here)) = store.get(&place) else {
            panic!("no address here");
        };
        for text in [
            doc["swiftly.seerrServer"].clone(),
            String::from_utf8(here).unwrap(),
        ] {
            let config = swiftly_seerr::SeerrServerConfig::from_json(text.as_bytes()).unwrap();
            assert!(config.is_typed() && config.address == "https://found.test");
        }
    }

    /// A device that has never met the server's copy ([`found_and_signed_in`] without the time before).
    fn new_device(
        there: &[(&str, &str)],
        by_hand: bool,
        met: Option<f64>,
    ) -> (Arc<MemoryStore>, StoreSync<Server>, Arc<Server>) {
        let (store, sync, server) = found_and_signed_in(there, by_hand);
        let _ = store.remove(keys::REMOTE);
        let _ = store.remove(keys::ACCOUNT);
        // Zero: another profile of this device has met its own.
        if let Some(ms) = met {
            store.set(keys::REMOTE, Stored::Double(ms)).unwrap();
        }
        (store, sync, server)
    }

    /// The same before the very first run: what the server knows wins over the app's own connection and the found address, and
    /// neither gets there, also not when the answer could not be taken the first time.
    #[test]
    fn a_new_device_sends_nothing_it_found_before_the_servers_settings_came() {
        let access = r#"{"adresse":"https://seerr.test","keks":""}"#;
        let typed = r#"{"address":"https://seerr.test","source":"typed"}"#;
        let connection = [
            ("swiftly.seerr", access),
            ("swiftly.seerrChanged", "900000"),
            ("swiftly.seerrServer", typed),
        ];
        let place = swiftly_settings::key::server_key("seerrServer", PLACE);
        for there in [&connection[..], &connection[2..], &connection[..2]] {
            for met in [None, Some(0.0)] {
                let (store, sync, server) = new_device(there, false, met);
                let doc = std::mem::replace(&mut *server.0.lock().unwrap(), b"none".to_vec());
                futures_executor::block_on(sync.run(2500.0));
                assert!(stored_seerr(&*store, PLACE).is_some(), "no answer yet");
                *server.0.lock().unwrap() = doc;
                futures_executor::block_on(sync.run(3000.0));
                let session = stored_seerr(&*store, PLACE).unwrap();
                assert_eq!(session.address, "https://seerr.test");
                assert_eq!(session.cookie, "");
                if there.len() != 2 {
                    assert_eq!(
                        store.get(&place),
                        Some(Stored::Data(typed.as_bytes().to_vec()))
                    );
                }
                let doc = seerr_doc(&server);
                assert!(
                    doc.values()
                        .all(|v| !v.contains("found.test") && !v.contains("made-up")),
                    "{doc:?}"
                );
            }
        }
    }

    /// The first user of a server that knows nothing of Seerr, or nothing at all, is not left hanging: connection and found
    /// address go out with the first answer, without the cookie.
    #[test]
    fn a_first_user_tells_the_server_what_was_found() {
        for empty in [false, true] {
            let (store, sync, server) = new_device(&[], false, None);
            if empty {
                *server.0.lock().unwrap() = br#"{"CustomPrefs":{}}"#.to_vec();
            }
            futures_executor::block_on(sync.run(3000.0));
            let doc = seerr_doc(&server);
            assert!(doc["swiftly.seerr"].contains("https://found.test"));
            assert!(doc["swiftly.seerrServer"].contains("https://found.test"));
            assert!(doc.values().all(|v| !v.contains("made-up")), "{doc:?}");
            let session = stored_seerr(&*store, PLACE).unwrap();
            assert_eq!(session.cookie, "connect.sid=made-up");
            assert_eq!(futures_executor::block_on(sync.run(4000.0)), Ran::Nothing);
            assert_eq!(seerr_doc(&server), doc);
        }
    }

    /// A person signed in at the found Seerr before the first run: that is their choice, connection and address stay and go out.
    #[test]
    fn a_new_device_keeps_the_connection_a_person_made() {
        let there = [(
            "swiftly.seerrServer",
            r#"{"address":"https://seerr.test","source":"typed"}"#,
        )];
        let (store, sync, server) = new_device(&there, true, None);
        futures_executor::block_on(sync.run(3000.0));
        let session = stored_seerr(&*store, PLACE).unwrap();
        assert_eq!(session.cookie, "connect.sid=made-up");
        let doc = seerr_doc(&server);
        assert!(doc["swiftly.seerr"].contains("https://found.test"));
        assert!(doc["swiftly.seerrServer"].contains("https://found.test"));
        assert!(!doc["swiftly.seerr"].contains("made-up"));
    }

    /// A device of version 1.1.1 changed the address after a person had typed one here: it writes no time for the single setting,
    /// or leaves the old one, and its newer document wins. An older document does not, nor one without an address.
    #[test]
    fn a_newer_document_without_a_time_for_the_setting_wins() {
        let place = swiftly_settings::key::server_key("seerrServer", PLACE);
        let config = |host: &str| format!(r#"{{"address":"https://{host}","source":"typed"}}"#);
        let (mine, theirs) = (config("mine.test"), config("seerr.test"));
        for first_run in [false, true] {
            for (changed, time, there, wins) in [
                ("2500000", None, true, &theirs),
                ("2500000", Some("900000"), true, &theirs),
                ("2500000", Some("2500000"), true, &theirs),
                ("1500000", None, true, &mine),
                ("1500000", Some("900000"), true, &mine),
                ("2500000", None, false, &mine),
            ] {
                let (store, sync, server) = if first_run {
                    new_device(&[], false, None)
                } else {
                    found_and_signed_in(&[], false)
                };
                let _ = store.remove(&seerr_key(PLACE));
                let _ = store.remove(&seerr_time_key(PLACE));
                store
                    .set(&place, Stored::Data(mine.clone().into_bytes()))
                    .unwrap();
                let mut doc = seerr_doc(&server);
                doc.insert("swiftly.changed".into(), changed.into());
                if there {
                    doc.insert("swiftly.seerrServer".into(), theirs.clone());
                }
                if let Some(time) = time {
                    let name = format!("swiftly.seerrServer{}", SettingsSync::KEY_TIME_SUFFIX);
                    doc.insert(name, time.into());
                }
                let doc = serde_json::json!({ "CustomPrefs": doc }).to_string();
                *server.0.lock().unwrap() = doc.into_bytes();

                let case = format!("{first_run} {changed} {time:?} {there}");
                futures_executor::block_on(sync.run(3000.0));
                let here = Stored::Data(wins.clone().into_bytes());
                assert_eq!(store.get(&place), Some(here), "{case}");
                assert_eq!(&seerr_doc(&server)["swiftly.seerrServer"], wins, "{case}");
            }
        }
    }

    /// The same newer document next to a connection a person made here: connection and address stay together.
    #[test]
    fn the_address_of_a_connection_made_by_hand_goes_with_it() {
        let there = [(
            "swiftly.seerrServer",
            r#"{"address":"https://seerr.test","source":"typed"}"#,
        )];
        let (store, sync, server) = new_device(&there, true, None);
        let mut doc = seerr_doc(&server);
        doc.insert("swiftly.changed".into(), "2500000".into());
        let doc = serde_json::json!({ "CustomPrefs": doc }).to_string();
        *server.0.lock().unwrap() = doc.into_bytes();
        futures_executor::block_on(sync.run(3000.0));
        let session = stored_seerr(&*store, PLACE).unwrap();
        assert_eq!(session.address, "https://found.test");
        let doc = seerr_doc(&server);
        assert!(doc["swiftly.seerr"].contains("https://found.test"));
        assert!(doc["swiftly.seerrServer"].contains("https://found.test"));
    }

    /// A server where this account may read its settings but not save them.
    struct ReadsOnly(Arc<Server>);

    impl HttpTransport for ReadsOnly {
        async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            if r.body.is_some() {
                return Ok(HttpResponse::new(403, Vec::new()));
            }
            self.0.send(r).await
        }
    }

    /// An account that may not save its settings takes the server's all the same, whether its own connection, its own change or
    /// nothing at all was to be sent. What is its own stays on the device.
    #[test]
    fn an_account_that_may_not_save_still_takes_the_servers_settings() {
        let access = r#"{"adresse":"https://seerr.test","keks":""}"#;
        let typed = r#"{"address":"https://seerr.test","source":"typed"}"#;
        let connection = [
            ("swiftly.seerr", access),
            ("swiftly.seerrChanged", "900000"),
            ("swiftly.seerrServer", typed),
            ("swiftly.seerrModus", "manual"),
        ];
        let mode = swiftly_settings::key::server_key("seerrModus", PLACE);
        let place = swiftly_settings::key::server_key("seerrServer", PLACE);
        for (first_run, by_hand) in [(true, true), (true, false), (false, true), (false, false)] {
            let case = format!("first run: {first_run}, by hand: {by_hand}");
            let (store, _, server) = if first_run {
                new_device(&connection, by_hand, None)
            } else {
                found_and_signed_in(&connection, by_hand)
            };
            store.set("vorSek", Stored::Int(45)).unwrap();
            let there = seerr_doc(&server);
            let core = SettingsSyncCore {
                transport: Arc::new(ReadsOnly(Arc::clone(&server))),
                base: PLACE.into(),
                user_id: "u1".into(),
                headers: Vec::new(),
                kind: swiftly_jellyfin::ServerKind::Jellyfin,
            };
            let kept: Arc<dyn KeyValueStore> = Arc::<MemoryStore>::clone(&store);
            let sync = StoreSync::new(core, kept, PLACE, "acct");
            let ran = futures_executor::block_on(sync.run(3000.0));
            assert_eq!(ran, Ran::Applied, "{case}");
            assert_eq!(store.get_string(&mode).as_deref(), Some("manual"), "{case}");
            // A change of the person's on a device that has synced before stays; a new device takes the server's.
            let skip = if first_run { 30 } else { 45 };
            assert_eq!(store.get_int("vorSek"), Some(skip), "{case}");
            let session = stored_seerr(&*store, PLACE).unwrap();
            let Some(Stored::Data(address)) = store.get(&place) else {
                panic!("no address, {case}");
            };
            let address = String::from_utf8(address).unwrap();
            let (host, cookie) = if by_hand {
                ("https://found.test", "connect.sid=made-up")
            } else {
                ("https://seerr.test", "")
            };
            assert_eq!(session.address, host, "{case}");
            assert_eq!(session.cookie, cookie, "{case}");
            assert!(address.contains(host), "{address}, {case}");
            assert!(!seerr_settings_gone(&sync.mine()), "{case}");
            assert_eq!(seerr_doc(&server), there, "{case}");
            // Afterwards the state says what it is, and nothing changes any more.
            for now in [4000.0, 5000.0] {
                let ran = futures_executor::block_on(sync.run(now));
                let sends = by_hand || !first_run;
                let expected = if sends { Ran::ReadOnly } else { Ran::Nothing };
                assert_eq!(ran, expected, "{case}");
                assert_eq!(stored_seerr(&*store, PLACE), Some(session.clone()));
            }
        }
    }

    /// The server's connection is still on http and this device moved to the same Seerr on https by itself: it stays.
    #[test]
    fn a_connection_moved_to_https_is_the_servers_own() {
        for (theirs, stays) in [
            ("http://found.test:5055", true),
            ("http://other.test", false),
            ("http://sub.found.test", false),
        ] {
            let access = format!(r#"{{"adresse":"{theirs}","keks":""}}"#);
            let there = [
                ("swiftly.seerr", access.as_str()),
                ("swiftly.seerrChanged", "900000"),
            ];
            let (store, sync, _) = new_device(&there, false, None);
            futures_executor::block_on(sync.run(3000.0));
            let session = stored_seerr(&*store, PLACE).unwrap();
            assert_eq!(session.address == "https://found.test", stays, "{theirs}");
            assert_eq!(session.cookie.is_empty(), !stays, "{theirs}");
        }
    }

    /// Without an answer nothing is lost: the next run brings the settings.
    #[test]
    fn the_seerr_settings_wait_for_a_server_that_is_away() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (store, sync) = device(&server);
        let mode = swiftly_settings::key::server_key("seerrModus", "https://server.test");
        store.set(&mode, Stored::Str("manual".into())).unwrap();
        stamp_change(&*store, 1000.0);
        futures_executor::block_on(sync.run(1001.0));
        forget_seerr(&*store, "https://server.test", "acct", true);
        let there = std::mem::replace(&mut *server.0.lock().unwrap(), b"none".to_vec());
        assert_eq!(
            futures_executor::block_on(sync.run(2000.0)),
            Ran::Unreachable
        );
        *server.0.lock().unwrap() = there;
        assert_eq!(futures_executor::block_on(sync.run(3000.0)), Ran::Applied);
        assert_eq!(store.get_string(&mode).as_deref(), Some("manual"));
    }

    #[test]
    fn a_fresh_device_takes_the_profile_values_over_defaults_it_wrote_before_its_first_pull() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let key = swiftly_settings::key::server_key("startReihenfolge", "https://server.test");
        phone.set("vorSek", Stored::Int(10)).unwrap();
        phone.set("zurueckSek", Stored::Int(10)).unwrap();
        phone
            .set(&key, list(&["seerr:arrival", "weiterschauen"]))
            .unwrap();
        stamp_change(&*phone, 1000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(1001.0)),
            Ran::Pushed
        );
        // The iPad is new: its defaults are written (and stamped like any change) before the first pull.
        let (pad, pad_run) = device(&server);
        // Same account as the phone, but it never met a server copy (no REMOTE time).
        pad.set(keys::ACCOUNT, Stored::Str("acct".into())).unwrap();
        pad.set("vorSek", Stored::Int(30)).unwrap();
        pad.set("zurueckSek", Stored::Int(30)).unwrap();
        pad.set(&key, list(&[])).unwrap();
        stamp_change(&*pad, 5000.0);
        assert_eq!(
            futures_executor::block_on(pad_run.run(5001.0)),
            Ran::Applied
        );
        assert_eq!(pad.get_int("vorSek"), Some(10));
        assert_eq!(pad.get_int("zurueckSek"), Some(10));
        assert_eq!(
            pad.get(&key),
            Some(list(&["seerr:arrival", "weiterschauen"]))
        );
        // And the phone's profile was not overwritten by the defaults.
        assert_eq!(
            futures_executor::block_on(phone_run.run(5100.0)),
            Ran::Nothing
        );
        assert_eq!(phone.get_int("vorSek"), Some(10));
    }

    #[test]
    fn a_change_on_the_desktop_reaches_the_server_and_comes_back_to_another_device() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (desktop, desktop_run) = device(&server);
        let (phone, phone_run) = device(&server);

        desktop.set("utSprache", Stored::Str("fr".into())).unwrap();
        desktop.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*desktop, 1000.0);
        let ran = futures_executor::block_on(desktop_run.run(1001.0));
        assert_eq!(ran, Ran::Pushed);
        let doc = String::from_utf8(server.0.lock().unwrap().clone()).unwrap();
        assert!(
            doc.contains("swiftly.utSprache") && doc.contains("\"fr\""),
            "{doc}"
        );
        assert!(doc.contains("swiftly.zurueckSek"), "{doc}");

        // The other device has nothing of its own yet and takes the server's set.
        let ran = futures_executor::block_on(phone_run.run(1100.0));
        assert_eq!(ran, Ran::Applied);
        assert_eq!(phone.get_string("utSprache").as_deref(), Some("fr"));
        assert_eq!(phone.get_int("zurueckSek"), Some(15));

        // The phone changes one value later; the desktop takes it on its next run.
        phone.set("zurueckSek", Stored::Int(30)).unwrap();
        stamp_change(&*phone, 2000.0);
        assert_eq!(
            futures_executor::block_on(phone_run.run(2001.0)),
            Ran::Pushed
        );
        assert_eq!(
            futures_executor::block_on(desktop_run.run(2100.0)),
            Ran::Applied
        );
        assert_eq!(desktop.get_int("zurueckSek"), Some(30));
        // Both sides agree now.
        assert_eq!(
            futures_executor::block_on(desktop_run.run(2200.0)),
            Ran::Nothing
        );
    }

    #[test]
    fn the_switch_off_stops_the_run() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (store, run) = device(&server);
        store.set(keys::ON, Stored::Bool(false)).unwrap();
        assert_eq!(futures_executor::block_on(run.run(1.0)), Ran::Off);
        assert_eq!(
            server.0.lock().unwrap().as_slice(),
            br#"{"CustomPrefs":{}}"#
        );
    }

    /// A server that answers with fixed statuses and records the addresses asked.
    struct Scripted {
        get_status: u16,
        post_status: u16,
        urls: Mutex<Vec<String>>,
    }

    impl HttpTransport for Scripted {
        async fn send(&self, r: HttpRequest) -> Result<HttpResponse, ErrorKind> {
            self.urls.lock().unwrap().push(r.url.to_string());
            if r.body.is_some() {
                return Ok(HttpResponse::new(self.post_status, Vec::new()));
            }
            Ok(HttpResponse::new(
                self.get_status,
                br#"{"CustomPrefs":{}}"#.to_vec(),
            ))
        }
    }

    fn scripted_device(
        kind: swiftly_jellyfin::ServerKind,
        get_status: u16,
        post_status: u16,
    ) -> (Arc<Scripted>, Arc<MemoryStore>, StoreSync<Scripted>) {
        let server = Arc::new(Scripted {
            get_status,
            post_status,
            urls: Mutex::new(Vec::new()),
        });
        let store = Arc::new(MemoryStore::new());
        let core = SettingsSyncCore {
            transport: Arc::clone(&server),
            base: "https://server.test".into(),
            user_id: "u1".into(),
            headers: Vec::new(),
            kind,
        };
        let sync = StoreSync::new(
            core,
            Arc::<MemoryStore>::clone(&store),
            "https://server.test",
            "acct",
        );
        (server, store, sync)
    }

    #[test]
    fn settings_sync_run_emby_asks_under_the_emby_root() {
        let (server, store, run) = scripted_device(swiftly_jellyfin::ServerKind::Emby, 200, 204);
        store.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*store, 1000.0);
        assert_eq!(futures_executor::block_on(run.run(1001.0)), Ran::Pushed);
        let urls = server.urls.lock().unwrap().clone();
        assert!(
            urls.iter().all(|u| u.starts_with(
                "https://server.test/emby/DisplayPreferences/swiftly?userId=u1&client=Swiftly"
            )),
            "{urls:?}"
        );
        // Jellyfin keeps the plain path.
        let (server, store, run) =
            scripted_device(swiftly_jellyfin::ServerKind::Jellyfin, 200, 204);
        store.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*store, 1000.0);
        futures_executor::block_on(run.run(1001.0));
        assert!(
            server.urls.lock().unwrap()[0].starts_with("https://server.test/DisplayPreferences/")
        );
    }

    #[test]
    fn settings_sync_run_a_server_without_the_call_is_no_capability() {
        for status in [404, 405] {
            let (_, store, run) = scripted_device(swiftly_jellyfin::ServerKind::Emby, status, 204);
            store.set("zurueckSek", Stored::Int(15)).unwrap();
            stamp_change(&*store, 1000.0);
            assert_eq!(
                futures_executor::block_on(run.run(1001.0)),
                Ran::NoCapability
            );
            // The edit stays: nothing was marked as synced.
            assert_eq!(store.get_int("zurueckSek"), Some(15));
        }
    }

    #[test]
    fn settings_sync_run_a_read_only_user_lands_in_unavailable_not_failed() {
        use swiftly_settings::sync_state::{SyncEvent, SyncState, Why, reduce};
        let (_, store, run) = scripted_device(swiftly_jellyfin::ServerKind::Jellyfin, 200, 403);
        store.set("zurueckSek", Stored::Int(15)).unwrap();
        stamp_change(&*store, 1000.0);
        let ran = futures_executor::block_on(run.run(1001.0));
        assert_eq!(ran, Ran::ReadOnly);
        // The outcome feeds the state machine.
        let running = SyncState::Running {
            since: 1000.0,
            failures: 0,
        };
        let event = sync_event(ran, 1001.0, false).unwrap();
        assert_eq!(
            reduce(running, event).0,
            SyncState::Unavailable {
                why: Why::ReadOnlyUser
            }
        );
        // Net trouble stays a failure with a retry; a missing call is "no capability".
        assert!(matches!(
            reduce(running, sync_event(Ran::Unreachable, 5.0, false).unwrap()).0,
            SyncState::Failed { .. }
        ));
        assert_eq!(
            reduce(running, sync_event(Ran::NoCapability, 5.0, false).unwrap()).0,
            SyncState::Unavailable {
                why: Why::NoCapability
            }
        );
        assert!(matches!(
            reduce(running, sync_event(Ran::Applied, 5.0, true).unwrap()).1,
            swiftly_settings::sync_state::Effect::ToastFromServer
        ));
        assert_eq!(sync_event(Ran::Off, 5.0, false), None::<SyncEvent>);
    }

    fn session(address: &str) -> swiftly_seerr::SeerrAccess {
        swiftly_seerr::SeerrAccess::new(address, "connect.sid=abc", &[])
    }

    // Rewritten from `a_seerr_session_of_the_phone_is_taken_over_without_a_sign_in` (owner decision, 30.11.): only the
    // address and the headers travel in the sync blob, never the cookie; each device signs in to Seerr once.
    #[test]
    fn a_seerr_session_of_the_phone_takes_over_the_address_and_asks_once() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";

        // Nothing anywhere: nothing is stored, nothing is written.
        futures_executor::block_on(desktop_run.run(500.0));
        assert!(stored_seerr(&*desktop, suffix).is_none());

        store_seerr(
            &*phone,
            suffix,
            Some(&session("https://seerr.test")),
            1000.0,
        );
        futures_executor::block_on(phone_run.run(1001.0));
        // The server's document never holds the cookie.
        let doc = String::from_utf8(server.0.lock().unwrap().clone()).unwrap();
        assert!(doc.contains("seerr.test"), "{doc}");
        assert!(!doc.contains("connect.sid"), "{doc}");
        futures_executor::block_on(desktop_run.run(1100.0));
        // The desktop knows the address, but has no session: it asks once.
        let taken = stored_seerr(&*desktop, suffix).expect("address taken over");
        assert_eq!(taken.address, "https://seerr.test");
        assert!(taken.cookie.is_empty());
        // The phone keeps its own cookie through the later runs.
        futures_executor::block_on(phone_run.run(1200.0));
        assert_eq!(
            stored_seerr(&*phone, suffix),
            Some(session("https://seerr.test"))
        );

        // Disconnected on the desktop later: the phone drops it on its next run.
        store_seerr(&*desktop, suffix, None, 2000.0);
        futures_executor::block_on(desktop_run.run(2001.0));
        futures_executor::block_on(phone_run.run(2100.0));
        assert!(stored_seerr(&*phone, suffix).is_none());
    }

    /// Red: `cargo test -p swiftly-vm a_dropped_seerr_session` with `store_seerr(&*desktop, suffix, None, 2000.0)` in place of
    /// `drop_seerr(&*desktop, suffix)`.
    #[test]
    fn a_dropped_seerr_session_does_not_sign_the_other_devices_out() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";
        let old = session("http://seerr.test");
        store_seerr(&*phone, suffix, Some(&old), 1000.0);
        futures_executor::block_on(phone_run.run(1001.0));
        futures_executor::block_on(desktop_run.run(1100.0));
        assert!(stored_seerr(&*desktop, suffix).is_some());

        drop_seerr(&*desktop, suffix);
        futures_executor::block_on(desktop_run.run(2001.0));
        futures_executor::block_on(phone_run.run(2100.0));
        assert_eq!(stored_seerr(&*phone, suffix), Some(old));
        assert!(
            stored_seerr(&*desktop, suffix).is_none(),
            "it stays dropped"
        );

        // A sign-in on the other device still arrives, and so does a real disconnect.
        store_seerr(
            &*phone,
            suffix,
            Some(&session("https://seerr.test")),
            3000.0,
        );
        futures_executor::block_on(phone_run.run(3001.0));
        futures_executor::block_on(desktop_run.run(3100.0));
        let taken = stored_seerr(&*desktop, suffix).expect("taken over");
        assert_eq!(taken.address, "https://seerr.test");
        store_seerr(&*phone, suffix, None, 4000.0);
        futures_executor::block_on(phone_run.run(4001.0));
        futures_executor::block_on(desktop_run.run(4100.0));
        assert!(stored_seerr(&*desktop, suffix).is_none());
    }

    /// The sign-in was newer than what the server holds and never got there before the app gave it up.
    /// Red: `cargo test -p swiftly-vm a_never_synced_seerr_session` with the call of `seerr_own_doing` in `drop_seerr`
    /// deleted.
    #[test]
    fn a_never_synced_seerr_session_dropped_by_the_app_signs_no_other_device_out() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";
        let on_the_phone = session("https://seerr.test");
        store_seerr(&*phone, suffix, Some(&on_the_phone), 1000.0);
        futures_executor::block_on(phone_run.run(1001.0));

        store_seerr(
            &*desktop,
            suffix,
            Some(&session("http://seerr.test")),
            2000.0,
        );
        drop_seerr(&*desktop, suffix);
        // Dropped twice is dropped once.
        drop_seerr(&*desktop, suffix);
        for now in [2001.0, 2002.0] {
            futures_executor::block_on(desktop_run.run(now));
        }
        futures_executor::block_on(phone_run.run(2100.0));
        assert_eq!(stored_seerr(&*phone, suffix), Some(on_the_phone));

        // Signed in and disconnected by hand afterwards: that does reach the phone.
        store_seerr(
            &*desktop,
            suffix,
            Some(&session("https://seerr.test")),
            3000.0,
        );
        store_seerr(&*desktop, suffix, None, 3001.0);
        futures_executor::block_on(desktop_run.run(3002.0));
        futures_executor::block_on(phone_run.run(3100.0));
        assert!(stored_seerr(&*phone, suffix).is_none());
    }

    /// F-620: the tablet's clock is ahead. A sign-in, and a disconnect, made on the phone after it took the tablet's
    /// connection are the newer change all the same.
    /// Red: `cargo test -p swiftly-vm a_change_here_is_newer` with `known` in `change_seerr` replaced by `None`.
    #[test]
    fn a_change_here_is_newer_than_what_this_device_took_from_one_with_its_clock_ahead() {
        let suffix = "https://server.test";
        for signs_in in [true, false] {
            let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
            let (phone, phone_run) = device(&server);
            let (tablet, tablet_run) = device(&server);
            change_seerr(
                &*tablet,
                suffix,
                Some(&session("https://tablet.test")),
                1300.0,
            );
            futures_executor::block_on(tablet_run.run(1300.0));
            futures_executor::block_on(phone_run.run(1001.0));
            assert_eq!(
                stored_seerr(&*phone, suffix).map(|a| a.address),
                Some("https://tablet.test".to_owned())
            );

            let mine = signs_in.then(|| session("https://phone.test"));
            change_seerr(&*phone, suffix, mine.as_ref(), 1002.0);
            futures_executor::block_on(phone_run.run(1003.0));
            assert_eq!(stored_seerr(&*phone, suffix), mine);
            futures_executor::block_on(tablet_run.run(1304.0));
            assert_eq!(
                stored_seerr(&*tablet, suffix).map(|a| a.address),
                mine.map(|a| a.address)
            );
        }
    }

    /// One device moves its session to https; the other has a running one on http. With a sign-in that had reached the server
    /// and with one that had not.
    /// Red: `cargo test -p swiftly-vm a_silent_seerr_move` with `store_seerr(&*phone, suffix, Some(&moved), 3000.0)` in place of
    /// `move_seerr(&*phone, suffix, &moved)`.
    #[test]
    fn a_silent_seerr_move_leaves_the_other_devices_session_alone() {
        for synced in [true, false] {
            let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
            let (phone, phone_run) = device(&server);
            let (desktop, desktop_run) = device(&server);
            let suffix = "https://server.test";
            let running = session("http://seerr.test");
            store_seerr(&*desktop, suffix, Some(&running), 1000.0);
            futures_executor::block_on(desktop_run.run(1001.0));
            futures_executor::block_on(phone_run.run(1002.0));
            store_seerr(&*phone, suffix, Some(&running), 2000.0);
            if synced {
                futures_executor::block_on(phone_run.run(2001.0));
                futures_executor::block_on(desktop_run.run(2002.0));
            }

            let moved = session("https://seerr.test");
            move_seerr(&*phone, suffix, &moved);
            futures_executor::block_on(phone_run.run(3001.0));
            futures_executor::block_on(desktop_run.run(3002.0));
            futures_executor::block_on(phone_run.run(3003.0));
            assert_eq!(stored_seerr(&*desktop, suffix), Some(running), "{synced}");
            assert_eq!(stored_seerr(&*phone, suffix), Some(moved), "{synced}");

            // A disconnect by hand on either side still arrives.
            store_seerr(&*desktop, suffix, None, 4000.0);
            futures_executor::block_on(desktop_run.run(4001.0));
            futures_executor::block_on(phone_run.run(4002.0));
            assert!(stored_seerr(&*phone, suffix).is_none());
        }
    }

    #[test]
    fn the_seerr_cookie_lives_in_the_secret_store_not_the_key_value_store() {
        let store = MemoryStore::new();
        let secrets = swiftly_accounts::MemorySecretStore::default();
        let suffix = "https://server.test";
        store_seerr_with(
            &store,
            &secrets,
            suffix,
            "acct",
            Some(&session("https://seerr.test")),
            1000.0,
        );
        let in_kv = format!("{:?}", stored_seerr(&store, suffix));
        assert!(!in_kv.contains("connect.sid"), "{in_kv}");
        assert_eq!(
            stored_seerr_with(&store, &secrets, suffix, "acct"),
            Some(session("https://seerr.test"))
        );
        // Another profile of the server never sees this cookie.
        assert!(
            stored_seerr_with(&store, &secrets, suffix, "other")
                .is_none_or(|a| a.cookie.is_empty())
        );
        store_seerr_with(&store, &secrets, suffix, "acct", None, 2000.0);
        assert!(stored_seerr_with(&store, &secrets, suffix, "acct").is_none());
    }

    #[test]
    fn the_newer_seerr_connection_wins_on_both_devices() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (desktop, desktop_run) = device(&server);
        let suffix = "https://server.test";
        store_seerr(
            &*phone,
            suffix,
            Some(&session("https://seerr.test")),
            1000.0,
        );
        futures_executor::block_on(phone_run.run(1001.0));
        // The desktop already holds its own, newer connection: it wins and goes to the server.
        store_seerr(
            &*desktop,
            suffix,
            Some(&session("https://other.test")),
            3000.0,
        );
        futures_executor::block_on(desktop_run.run(3001.0));
        futures_executor::block_on(phone_run.run(3100.0));
        // Reason of the change: the winning connection arrives as address only (no cookie travels).
        let got = stored_seerr(&*phone, suffix).expect("adopted");
        assert_eq!(got.address, "https://other.test");
        assert!(got.cookie.is_empty());
    }

    /// F-577. Two devices of one person, each with its own session: a new sign-in on one leaves the other's alone, however often
    /// both sync. A disconnect still arrives.
    ///
    /// Red: `cargo test -p swiftly-vm a_new_sign_in_leaves` after
    /// `perl -pi -e 's/\.map\(\|a\| a\.keeping_session_of.*//' crates/swiftly-vm/src/settings_sync_run.rs`.
    #[test]
    fn a_new_sign_in_leaves_the_other_devices_session_alone() {
        let server = Arc::new(Server(Mutex::new(br#"{"CustomPrefs":{}}"#.to_vec())));
        let (phone, phone_run) = device(&server);
        let (tablet, tablet_run) = device(&server);
        let suffix = "https://server.test";
        let with =
            |cookie: &str| swiftly_seerr::SeerrAccess::new("https://seerr.test", cookie, &[]);
        store_seerr(&*phone, suffix, Some(&with("connect.sid=one")), 1000.0);
        futures_executor::block_on(phone_run.run(1001.0));
        futures_executor::block_on(tablet_run.run(1002.0));
        store_seerr(&*tablet, suffix, Some(&with("connect.sid=two")), 2000.0);
        for now in [2001.0, 2100.0, 2200.0] {
            futures_executor::block_on(tablet_run.run(now));
            futures_executor::block_on(phone_run.run(now + 1.0));
            assert_eq!(stored_seerr(&*phone, suffix), Some(with("connect.sid=one")));
            assert_eq!(
                stored_seerr(&*tablet, suffix),
                Some(with("connect.sid=two"))
            );
        }
        store_seerr(&*tablet, suffix, None, 3000.0);
        futures_executor::block_on(tablet_run.run(3001.0));
        futures_executor::block_on(phone_run.run(3002.0));
        assert!(stored_seerr(&*phone, suffix).is_none());
    }
}
