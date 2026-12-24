//! What another device of the account plays, over the pages: the mini player at the bottom and the player it opens. The
//! app tells it once per frame what the hub knows; it sends the hub what the clicks asked for.

use crate::mini_player::{MiniPlayer, Playing, Tap, cover_size};
use crate::remote_player::{Act, Cover, RemotePlayer};
use crate::together::{Hub, Picture, Steer};
use swiftly_render::DrawList;
use swiftly_ui::a11y::A11yNode;
use swiftly_ui::{Cx, Env};

/// How long the page has to leave before the playback comes here (`RemotePlayerScreen.continueHere`), in ms.
const LEAVES_FOR: f64 = 600.0;

/// The mini player and the page of the other device's playback.
pub struct ElsewhereLayer {
    mini: MiniPlayer,
    /// The page over the whole window.
    pub page: RemotePlayer,
    cx: Cx,
    env: Env,
    /// The mini player's cover for the session and the title in front (`None` inside: the title has no picture), and
    /// whether it is on its way or fading in.
    cover: Option<((String, String), Option<Cover>)>,
    coming: bool,
    pressed: bool,
    taps: Vec<Tap>,
    /// The session to continue here, and when.
    here: Option<(String, f64)>,
    /// Another device plays, whether or not the page in front shows it.
    plays: bool,
}

impl ElsewhereLayer {
    /// Nothing plays elsewhere yet.
    pub fn new(env: Env, cx: Cx) -> ElsewhereLayer {
        ElsewhereLayer {
            mini: MiniPlayer::new(env, cx.clone()),
            page: RemotePlayer::new(env, cx.clone()),
            cx,
            env,
            cover: None,
            coming: false,
            pressed: false,
            taps: Vec::new(),
            here: None,
            plays: false,
        }
    }

    /// The room a page keeps free at its foot: the same on every page while another device plays, so none jumps when the one
    /// in front changes.
    pub fn room(&self) -> f32 {
        if self.plays {
            crate::mini_player::ROOM
        } else {
            0.0
        }
    }

    /// Once per frame: what plays elsewhere and what the clicks asked for. `shown` says whether the page in front carries
    /// the mini player, `jumps` are the seconds of the skip arrows.
    pub fn tick(
        &mut self,
        hub: Option<&Hub>,
        shown: bool,
        jumps: impl Fn() -> (i64, i64),
        now: f64,
    ) {
        let Some(hub) = hub else {
            self.mini.set(None);
            self.page.close();
            (self.cover, self.here, self.coming) = (None, None, false);
            self.taps.clear();
            self.plays = false;
            return;
        };
        // The count first: a list that arrives in between is newer than it, never older.
        let answers = hub.answers();
        let list = hub.elsewhere();
        self.plays = !list.is_empty();
        self.page.heard(&list, answers, now);
        for act in self.page.take_acts() {
            match act {
                Act::Steer(session, step) => hub.steer(&session, step),
                Act::Here(session) => self.here = Some((session, now + LEAVES_FOR)),
            }
        }
        if let Some((session, _)) = self.here.take_if(|(_, at)| now >= *at) {
            hub.takeover_here(&session);
        }
        for tap in std::mem::take(&mut self.taps) {
            match tap {
                Tap::Pause(session, pause) => hub.steer(&session, Steer::Pause(pause)),
                Tap::Open(session) => {
                    if let Some(e) = list.iter().find(|e| e.session == session) {
                        let ground = hub.picture(&session, Picture::Ground);
                        let cover = hub.picture(&session, Picture::Cover);
                        self.page.show(e.clone(), jumps(), ground, cover, now);
                    }
                }
            }
        }
        let playing = list.into_iter().next().filter(|_| shown).map(|e| {
            let of = (e.session.clone(), e.item_id);
            if self.cover.as_ref().is_none_or(|(k, _)| *k != of) {
                let size = cover_size(self.env.scale);
                let source = hub.picture(&e.session, Picture::Small);
                self.cover = Some((of, source.map(|s| Cover::new(s, "mini-cover", size))));
            }
            let mut picture = self.cover.as_mut().and_then(|(_, c)| c.as_mut());
            let reduce = self.env.reduce_motion;
            Playing {
                session: e.session,
                title: e.title,
                device: e.device,
                symbol: crate::together_ui::device_symbol(e.kind).to_owned(),
                paused: e.paused,
                cover: picture.as_mut().and_then(|c| c.poll(&self.cx, now, reduce)),
            }
        });
        let picture = self.cover.as_ref().and_then(|(_, c)| c.as_ref());
        self.coming = playing.is_some() && picture.is_some_and(|c| c.moving(now));
        self.mini.set(playing);
    }

    /// The device did not take a pause: both show its own state again.
    pub fn refused(&mut self, session: &str) {
        self.mini.refused();
        self.page.refused(session);
    }

    /// Whether `(x, y)` (content points) is on the mini player: the page under it does not see the pointer.
    pub fn hits(&self, x: f32, y: f32) -> bool {
        self.mini.hits(x, y)
    }

    /// The pointer goes down at `(x, y)` (content points); whether the mini player took it.
    pub fn press(&mut self, x: f32, y: f32, now: f64) -> bool {
        self.pressed = self.mini.hits(x, y);
        if self.pressed {
            self.mini.touch_down(x, y, now);
        }
        self.pressed
    }

    /// The held pointer moves; whether the press was the mini player's.
    pub fn drag(&mut self, x: f32, y: f32, now: f64) -> bool {
        if self.pressed {
            self.mini.touch_move(x, y, now);
        }
        self.pressed
    }

    /// The pointer is let go; whether the press was the mini player's.
    pub fn release(&mut self, x: f32, y: f32, now: f64) -> bool {
        let mine = std::mem::take(&mut self.pressed);
        if mine {
            self.taps.extend(self.mini.touch_up(x, y, now));
        }
        mine
    }

    /// The press is taken back; whether it was the mini player's or the page's.
    pub fn cancel(&mut self, now: f64) -> bool {
        if self.page.open() {
            self.page.touch_cancel(now);
            return true;
        }
        let mine = std::mem::take(&mut self.pressed);
        if mine {
            self.mini.touch_cancel(now);
        }
        mine
    }

    /// The mini player over the content of `env`, in content points, and whether it still wants frames.
    pub fn frame_mini(&mut self, env: Env, now: f64) -> (DrawList, bool) {
        self.env = env;
        self.mini.set_env(env);
        self.mini.frame(now)
    }

    /// The mini player's part of the reading list, in content points.
    pub fn a11y_mini(&self) -> Vec<A11yNode> {
        self.mini.a11y_nodes()
    }

    /// Whether a frame is wanted without a new event.
    pub fn wants_frame(&self) -> bool {
        self.coming
            || self.here.is_some()
            || !self.taps.is_empty()
            || self.mini.wants_frame()
            || self.page.wants_frame()
    }
}
