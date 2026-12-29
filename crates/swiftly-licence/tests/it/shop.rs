//! A stand-in for the service, in memory: the rules of `Gemeinsam/plan-2212/teilen-schnittstelle.md` as far as an app
//! can notice them. It checks every request signature and signs licences with a key made up here.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use swiftly_licence::key::Trust;
use swiftly_net::{ErrorKind, HttpRequest, HttpResponse, HttpTransport};

pub const DAY: i64 = 86_400;
const SEED: [u8; 32] = [7; 32];
const KEY_ID: u8 = 1;
/// Places of one kind.
const SEATS: usize = 2;

/// The trust that fits the licences of this shop.
pub fn trust() -> Trust {
    let public = SigningKey::from_bytes(&SEED).verifying_key().to_bytes();
    Trust {
        keys: vec![(KEY_ID, public)],
        test: false,
    }
}

#[derive(Clone)]
pub struct Purchase {
    /// `None` = lifetime.
    pub period_end: Option<i64>,
    pub refunded: bool,
    pub sandbox: bool,
    seats: Vec<Seat>,
    /// When a device of a kind replaced another one.
    moved: Vec<(String, i64)>,
    apple: bool,
}

#[derive(Clone)]
struct Seat {
    device: String,
    platform: String,
    name: Option<String>,
    added: i64,
}

impl Seat {
    fn listed(&self) -> Value {
        let mut out =
            json!({ "device_id": self.device, "platform": self.platform, "added": self.added });
        if let Some(name) = &self.name {
            out["name"] = name.as_str().into();
        }
        out
    }
}

struct Code {
    held: bool,
    device: String,
    platform: String,
    name: Option<String>,
    expires: i64,
    by: Option<String>,
    no_web: bool,
}

#[derive(Default)]
pub struct Inner {
    pub now: i64,
    /// Nothing reaches the service.
    pub offline: bool,
    /// The service acts, but its next answer is lost.
    pub lose_next_answer: bool,
    pub unavailable: bool,
    /// Something on the way answers with this redirect.
    pub redirect: Option<u16>,
    /// The devices that open a code now take no purchase of the website.
    pub no_web: bool,
    /// Happens after the service has answered and before the device hears it.
    pub late: Option<Box<dyn FnOnce() + Send>>,
    /// Stands in for the name every device sends.
    pub name: Option<String>,
    /// Happens on the device while its next request is under way.
    pub meanwhile: Option<Box<dyn FnOnce() + Send>>,
    purchases: HashMap<String, Purchase>,
    codes: HashMap<String, Code>,
    made: u32,
    wrong: u32,
    /// The name in the last request for a code, as it arrived.
    pub said: Option<String>,
    /// Every path that arrived.
    pub calls: Vec<String>,
}

/// Shared by all devices of a test.
#[derive(Clone, Default)]
pub struct Shop(Arc<Mutex<Inner>>);

type Refused = (u16, Value);

fn no(status: u16, word: &str) -> Refused {
    (status, json!({ "error": word }))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn unhex(text: &str) -> Vec<u8> {
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect()
}

fn base32(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut out, mut buffer, mut bits) = (String::new(), 0u32, 0);
    for b in bytes {
        buffer = (buffer << 8) | u32::from(*b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(LETTERS[(buffer >> bits) as usize & 31] as char);
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(LETTERS[(buffer << (5 - bits)) as usize & 31] as char);
    }
    out
}

fn licence_id(purchase: &str) -> String {
    hex(&Sha256::digest(purchase.as_bytes())[..16])
}

/// A signed licence text.
pub fn licence(
    key_id: u8,
    purchase: &str,
    device: &str,
    expires: Option<i64>,
    test: bool,
) -> String {
    let day = |t: i64| u16::try_from(t / DAY).unwrap().to_be_bytes();
    let mut p = vec![3, (key_id << 4) | u8::from(test), 1];
    p.push(if expires.is_some() { 1 } else { 2 });
    p.push(if purchase.starts_with("web") { 1 } else { 2 });
    p.extend(day(1_790_000_000));
    p.extend(expires.map_or([0, 0], day));
    p.extend(unhex(&licence_id(purchase)));
    p.extend(unhex(device));
    let mut message = b"SS3".to_vec();
    message.extend(&p);
    p.extend(SigningKey::from_bytes(&SEED).sign(&message).to_bytes());
    format!("SS3-{}", base32(&p))
}

impl Shop {
    pub fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        f(&mut self.0.lock().unwrap())
    }

    /// A purchase the "store" really made; its proof is its name.
    pub fn sell(&self, name: &str, period_end: Option<i64>) {
        self.with(|i| {
            i.purchases.insert(
                name.into(),
                Purchase {
                    period_end,
                    refunded: false,
                    sandbox: false,
                    seats: Vec::new(),
                    moved: Vec::new(),
                    apple: !name.starts_with("play") && !name.starts_with("web"),
                },
            )
        });
    }

    pub fn change(&self, name: &str, f: impl FnOnce(&mut Purchase)) {
        self.with(|i| f(i.purchases.get_mut(name).unwrap()));
    }

    pub fn calls(&self, path: &str) -> usize {
        self.with(|i| i.calls.iter().filter(|c| *c == path).count())
    }
}

impl HttpTransport for Shop {
    fn send(
        &self,
        request: HttpRequest,
    ) -> impl Future<Output = Result<HttpResponse, ErrorKind>> + Send {
        let gone = Err(ErrorKind::Network { code: -1009 });
        let answer = self.with(|i| {
            if i.offline {
                return gone;
            }
            i.calls.push(request.url.path().to_owned());
            assert!(
                request.no_redirects,
                "a purchase may never follow a redirect"
            );
            if let Some(status) = i.redirect {
                return Ok(HttpResponse::new(status, "{\"ok\":true}".to_owned()));
            }
            if let Some(f) = i.meanwhile.take() {
                f();
            }
            let (status, body) = i.answer(&request).unwrap_or_else(|refused| refused);
            if std::mem::take(&mut i.lose_next_answer) {
                return Err(ErrorKind::Network { code: -1001 });
            }
            Ok(HttpResponse::new(status, body.to_string()))
        });
        // Outside the lock: it talks to the service itself.
        if let Some(f) = self.with(|i| i.late.take()) {
            f();
        }
        std::future::ready(answer)
    }
}

impl Inner {
    fn answer(&mut self, r: &HttpRequest) -> Result<(u16, Value), Refused> {
        if self.unavailable {
            return Err(no(503, "unavailable"));
        }
        let body = r.body.clone().unwrap_or_default();
        let v: Value = serde_json::from_slice(&body).map_err(|_| no(400, "bad_request"))?;
        let caller = self.caller(r, &body)?;
        let text = |f: &str| v[f].as_str().unwrap_or_default().to_owned();
        let own = |id: &str| {
            if id == caller {
                Ok(())
            } else {
                Err(no(400, "bad_device"))
            }
        };
        let now = self.now;
        match r.url.path() {
            "/transfer/open" => {
                own(&text("device_id"))?;
                // Nothing to say is said by leaving the field out.
                if ["name", "accepts_web"]
                    .iter()
                    .any(|f| v.get(*f) == Some(&Value::Null))
                {
                    return Err(no(400, "bad_request"));
                }
                let said = v["name"].as_str().map(str::to_owned);
                self.said.clone_from(&said);
                self.codes
                    .retain(|_, c| c.device != caller || c.by.is_some());
                self.made += 1;
                let code = format!("ABCD{:04}", self.made);
                self.codes.insert(
                    code.clone(),
                    Code {
                        device: caller,
                        platform: text("platform"),
                        name: self.name.clone().or(said),
                        expires: now + 300,
                        by: None,
                        held: false,
                        no_web: self.no_web || v["accepts_web"] == false,
                    },
                );
                Ok((
                    200,
                    json!({ "code": code, "expires": now + 300, "now": now }),
                ))
            }
            "/transfer/hold" => {
                let code = text("code");
                let c = self.code(&code, "")?;
                let platform = c.platform.clone();
                let c = self.codes.get_mut(&code).unwrap();
                if !c.held {
                    (c.held, c.expires) = (true, now + 1800);
                }
                Ok((
                    200,
                    json!({ "platform": platform, "expires": c.expires, "now": now }),
                ))
            }
            "/transfer/poll" => {
                own(&text("device_id"))?;
                let c = self.codes.get(&text("code")).filter(|c| c.device == caller);
                let c = c.ok_or(no(404, "unknown_code"))?;
                match &c.by {
                    None if c.expires <= now => Err(no(403, "expired")),
                    None if c.held => Ok((
                        200,
                        json!({ "state": "waiting", "held": true, "expires": c.expires, "now": now }),
                    )),
                    None => Ok((200, json!({ "state": "waiting" }))),
                    Some(p) if !self.seated(p, &caller) => Err(no(403, "removed")),
                    Some(p) => {
                        let mut out = self.active(p, &caller);
                        out["state"] = "done".into();
                        Ok((200, out))
                    }
                }
            }
            "/transfer/peek" => {
                let name = self.proof(&v["proof"])?;
                let c = self.code(&text("code"), &name)?;
                let (device, platform, expires) = (c.device.clone(), c.platform.clone(), c.expires);
                let called = c.name.clone();
                let seat = self.seat(&name, &device, &platform);
                let mut out =
                    json!({ "platform": platform, "expires": expires, "now": now, "seat": seat });
                if let Some(called) = called {
                    out["name"] = called.into();
                }
                Ok((200, out))
            }
            "/transfer/approve" => {
                let name = self.proof(&v["proof"])?;
                let replace = v.get("replace").and_then(Value::as_str);
                let code = text("code");
                let c = self.code(&code, &name)?;
                let (device, platform) = (c.device.clone(), c.platform.clone());
                let called = c.name.clone();
                if c.by.is_none() {
                    let mut seat = self.seat(&name, &device, &platform);
                    let p = self.purchases.get_mut(&name).unwrap();
                    match seat["state"].as_str().unwrap() {
                        "reserved" => return Err(no(403, "seat_reserved")),
                        "taken" => {
                            let out = p.seats.iter().position(|s| {
                                s.platform == platform && Some(&*s.device) == replace
                            });
                            let Some(out) = out.filter(|_| seat["move_after"].is_null()) else {
                                let after = seat["move_after"].take();
                                return Err((
                                    403,
                                    json!({ "error": "seat_taken", "move_after": after }),
                                ));
                            };
                            p.seats.remove(out);
                            p.moved.push((platform.clone(), now));
                        }
                        _ => p.seats.retain(|s| s.device != device),
                    }
                    p.seats.push(Seat {
                        device,
                        platform: platform.clone(),
                        name: called,
                        added: now,
                    });
                    self.codes.get_mut(&code).unwrap().by = Some(name);
                }
                Ok((200, json!({ "ok": true, "platform": platform })))
            }
            "/devices" => {
                let name = self.proof(&v["proof"])?;
                let list: Vec<Value> = self.purchases[&name]
                    .seats
                    .iter()
                    .map(|s| {
                        let mut out = s.listed();
                        out["this"] = (s.device == caller).into();
                        out
                    })
                    .collect();
                Ok((200, json!({ "devices": list })))
            }
            "/devices/remove" => {
                let target = text("device_id");
                let name = if let Some(key) = v["proof"]["licence"].as_str() {
                    let found = self.purchases.iter().find(|(n, p)| {
                        let end = p.period_end.map(end_with_grace);
                        licence(KEY_ID, n, &caller, end, false) == key
                    });
                    if target != caller {
                        return Err(no(403, "not_allowed"));
                    }
                    found
                        .map(|(n, _)| n.clone())
                        .ok_or(no(403, "invalid_proof"))?
                } else {
                    self.proof(&v["proof"])?
                };
                let p = self.purchases.get_mut(&name).unwrap();
                let before = p.seats.len();
                p.seats.retain(|s| s.device != target);
                if p.seats.len() == before {
                    return Err(no(404, "unknown_device"));
                }
                Ok((200, json!({ "ok": true })))
            }
            "/licence/renew" => {
                let name = self.proof(&v["proof"])?;
                let p = &self.purchases[&name];
                Ok((
                    200,
                    json!({ "ok": true, "plan": "monthly", "period_end": p.period_end,
                            "connected": p.seats.len() }),
                ))
            }
            "/licence/status" => {
                own(&text("device_id"))?;
                let id = text("licence_id");
                let Some(name) = self.purchases.keys().find(|n| licence_id(n) == id).cloned()
                else {
                    return Ok((200, json!({ "state": "unknown" })));
                };
                let p = &self.purchases[&name];
                let state = if !self.seated(&name, &caller) {
                    "removed"
                } else if p.refunded {
                    "revoked"
                } else if p.period_end.is_some_and(|e| end_with_grace(e) <= now) {
                    "ended"
                } else {
                    return Ok((200, self.active(&name, &caller)));
                };
                Ok((200, json!({ "state": state })))
            }
            _ => Err(no(404, "not_found")),
        }
    }

    /// The device behind the signature.
    fn caller(&self, r: &HttpRequest, body: &[u8]) -> Result<String, Refused> {
        let header = |n: &str| r.header(n).unwrap_or_default().to_owned();
        let bad = || no(403, "bad_signature");
        let public = unhex(&header("X-Swiftly-Device"));
        let time = header("X-Swiftly-Time");
        let mut text = b"SWD1\0".to_vec();
        text.extend(r.url.path().as_bytes());
        text.push(0);
        text.extend(time.as_bytes());
        text.push(0);
        text.extend(Sha256::digest(body));
        let key = VerifyingKey::from_bytes(&public.clone().try_into().map_err(|_| bad())?);
        let signature = Signature::from_slice(&unhex(&header("X-Swiftly-Signature")));
        key.map_err(|_| bad())?
            .verify(&text, &signature.map_err(|_| bad())?)
            .map_err(|_| bad())?;
        if (time.parse::<i64>().map_err(|_| bad())? - self.now).abs() > 600 {
            return Err((403, json!({ "error": "clock", "now": self.now })));
        }
        Ok(hex(&Sha256::digest(&public)[..16]))
    }

    /// The name of the first purchase that counts; else the refusal of the first.
    fn proof(&self, v: &Value) -> Result<String, Refused> {
        let list = v.as_array().cloned().unwrap_or_else(|| vec![v.clone()]);
        // A purchase of the website is one object, never part of a list.
        if v.is_array() && list.iter().any(|one| one.get("key").is_some()) {
            return Err(no(400, "bad_request"));
        }
        let mut first = None;
        for one in &list {
            let name = one["apple"]["transaction"]
                .as_str()
                .or(one["play"]["purchase_json"].as_str())
                .or(one["key"].as_str())
                .unwrap_or_default();
            let refused = match self.purchases.get(name) {
                None => no(403, "invalid_proof"),
                Some(p) if p.sandbox => no(403, "sandbox"),
                Some(p) if p.refunded => no(403, "revoked"),
                Some(p) if p.period_end.is_some_and(|e| e <= self.now) => no(403, "ended"),
                Some(_) => return Ok(name.to_owned()),
            };
            first.get_or_insert(refused);
        }
        Err(first.unwrap_or(no(400, "bad_request")))
    }

    fn code(&mut self, code: &str, by: &str) -> Result<&Code, Refused> {
        if self.wrong >= 10 {
            return Err((429, json!({ "error": "rate_limited", "retry_after": 600 })));
        }
        let now = self.now;
        let Some(c) = self.codes.get(code) else {
            self.wrong += 1;
            return Err(no(404, "unknown_code"));
        };
        match &c.by {
            Some(other) if other != by => Err(no(403, "used")),
            _ if c.no_web && by.starts_with("web") => Err(no(403, "source_not_accepted")),
            None if c.expires <= now => Err(no(403, "expired")),
            _ => Ok(c),
        }
    }

    fn seat(&self, name: &str, device: &str, platform: &str) -> Value {
        let p = &self.purchases[name];
        if p.apple && ["iphone", "ipad", "mac", "appletv"].contains(&platform) {
            return json!({ "state": "reserved" });
        }
        let of_kind: Vec<&Seat> = p.seats.iter().filter(|s| s.platform == platform).collect();
        if of_kind.len() < SEATS || of_kind.iter().any(|s| s.device == device) {
            return json!({ "state": "free" });
        }
        // One move per place in 30 days: the older of the last two has to be over.
        let moves = p.moved.iter().rev().filter(|(kind, _)| kind == platform);
        let after = moves.map(|(_, at)| at + 30 * DAY).nth(SEATS - 1);
        json!({ "state": "taken", "devices": of_kind.iter().map(|s| s.listed()).collect::<Vec<_>>(),
                "move_after": after.filter(|a| *a > self.now) })
    }

    fn seated(&self, name: &str, device: &str) -> bool {
        self.purchases[name]
            .seats
            .iter()
            .any(|s| s.device == device)
    }

    fn active(&self, name: &str, device: &str) -> Value {
        let p = &self.purchases[name];
        let end = p.period_end.map(end_with_grace);
        json!({
            "state": "active",
            "key": licence(KEY_ID, name, device, end, false),
            "plan": if end.is_some() { "monthly" } else { "lifetime" },
            "expires": end,
            "period_end": p.period_end,
            "licence_id": licence_id(name),
        })
    }
}

/// The paid period rounded up to the day, plus ten days.
pub fn end_with_grace(period_end: i64) -> i64 {
    (period_end + DAY - 1) / DAY * DAY + 10 * DAY
}
