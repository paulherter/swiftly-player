//! Wave E (CORE-PLAN 3.4, 3.5, S-6, S-8): the code wait, the profile PIN, the token hand-over.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use futures_executor::block_on;
use swiftly_jellyfin::{
    ClientConfig, JellyfinClient, LoginCode, QuickConnectState, QuickConnectWait, ServerKind,
    Session, WaitEvent,
};
use swiftly_net::MockTransport;
use swiftly_vm::code_wait::{
    CodeEffect, CodeEvent, CodeWait, PollAnswer, WaitState, backoff_after,
};
use swiftly_vm::profile_pin::{PinAnswer, PinEffect, PinEvent, PinState, ProfilePin};

// ---- E1: CodeWait ---------------------------------------------------------------------------

fn started(poll: f64, expires: f64) -> CodeWait {
    let mut w = CodeWait::new(poll);
    w.reduce(CodeEvent::Started {
        code: "123456".into(),
        now: 0.0,
        expires_at: expires,
    });
    w
}

fn ticket_at(w: &mut CodeWait, now: f64) -> u32 {
    match w.reduce(CodeEvent::Tick { now }) {
        Some(CodeEffect::Poll { ticket }) => ticket,
        other => panic!("no poll at {now}: {other:?}"),
    }
}

fn next_poll(w: &CodeWait) -> f64 {
    match w.state() {
        WaitState::Waiting { next_poll_at, .. } => *next_poll_at,
        other => panic!("not waiting: {other:?}"),
    }
}

#[test]
fn backoff_runs_1_2_4_8_15_15() {
    let seq: Vec<u8> = (1..=6).map(backoff_after).collect();
    assert_eq!(seq, [1, 2, 4, 8, 15, 15]);
}

#[test]
fn a_poll_goes_out_only_when_due_and_never_two_at_once() {
    let mut w = started(2.0, 300.0);
    assert_eq!(w.reduce(CodeEvent::Tick { now: 1.0 }), None);
    let t = ticket_at(&mut w, 2.0);
    // one in flight: later ticks ask nothing
    assert_eq!(w.reduce(CodeEvent::Tick { now: 4.0 }), None);
    assert_eq!(w.reduce(CodeEvent::Tick { now: 9.0 }), None);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now: 9.0,
        answer: PollAnswer::Pending,
    });
    // the answer came late: the beat is already due
    ticket_at(&mut w, 10.0);
}

#[test]
fn network_errors_back_off_and_the_fifth_in_a_row_gives_up() {
    let mut w = started(1.0, 1000.0);
    let mut now = 1.0;
    for expected_next in [2.0, 4.0, 8.0, 16.0] {
        let t = ticket_at(&mut w, now);
        w.reduce(CodeEvent::Answer {
            ticket: t,
            now,
            answer: PollAnswer::Net,
        });
        assert_eq!(next_poll(&w), expected_next);
        // too early: nothing
        assert_eq!(w.reduce(CodeEvent::Tick { now: now + 0.5 }), None);
        now = expected_next;
    }
    let t = ticket_at(&mut w, now);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now,
        answer: PollAnswer::Net,
    });
    assert_eq!(w.state(), &WaitState::GaveUp);
    assert_eq!(w.reduce(CodeEvent::Tick { now: now + 100.0 }), None);
}

#[test]
fn a_quiet_answer_resets_the_count_and_the_backoff() {
    let mut w = started(1.0, 1000.0);
    let mut now = 1.0;
    for _ in 0..4 {
        let t = ticket_at(&mut w, now);
        w.reduce(CodeEvent::Answer {
            ticket: t,
            now,
            answer: PollAnswer::Net,
        });
        now = next_poll(&w);
    }
    let t = ticket_at(&mut w, now);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now,
        answer: PollAnswer::Pending,
    });
    match w.state() {
        WaitState::Waiting {
            failures,
            backoff_s,
            ..
        } => assert_eq!((*failures, *backoff_s), (0, 1)),
        other => panic!("{other:?}"),
    }
    // four more errors do not give up
    let mut now = next_poll(&w);
    for _ in 0..4 {
        let t = ticket_at(&mut w, now);
        w.reduce(CodeEvent::Answer {
            ticket: t,
            now,
            answer: PollAnswer::Net,
        });
        now = next_poll(&w);
    }
    assert!(matches!(w.state(), WaitState::Waiting { .. }));
}

#[test]
fn a_429_waits_for_retry_after_and_is_not_a_failure() {
    let mut w = started(2.0, 1000.0);
    let t = ticket_at(&mut w, 2.0);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now: 2.0,
        answer: PollAnswer::RateLimited { retry_after: 30.0 },
    });
    assert_eq!(next_poll(&w), 32.0);
    assert_eq!(w.reduce(CodeEvent::Tick { now: 31.0 }), None);
    ticket_at(&mut w, 32.0);
    match w.state() {
        WaitState::Waiting { failures, .. } => assert_eq!(*failures, 0),
        other => panic!("{other:?}"),
    }
}

#[test]
fn approval_ends_the_wait() {
    let mut w = started(2.0, 300.0);
    let t = ticket_at(&mut w, 2.0);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now: 2.0,
        answer: PollAnswer::Approved,
    });
    assert_eq!(w.state(), &WaitState::Approved);
    assert_eq!(w.reduce(CodeEvent::Tick { now: 4.0 }), None);
}

#[test]
fn expiry_asks_for_a_new_code_at_most_once_a_minute() {
    let mut w = started(2.0, 10.0);
    assert_eq!(
        w.reduce(CodeEvent::Tick { now: 10.0 }),
        Some(CodeEffect::NewCode)
    );
    assert_eq!(w.state(), &WaitState::Expired);
    w.reduce(CodeEvent::Started {
        code: "222222".into(),
        now: 10.0,
        expires_at: 20.0,
    });
    // the second expiry within a minute: expired, but no new code is asked for
    assert_eq!(w.reduce(CodeEvent::Tick { now: 20.0 }), None);
    assert_eq!(w.state(), &WaitState::Expired);
    w.reduce(CodeEvent::Started {
        code: "333333".into(),
        now: 20.0,
        expires_at: 400.0,
    });
    assert_eq!(
        w.reduce(CodeEvent::Tick { now: 400.0 }),
        Some(CodeEffect::NewCode)
    );
}

#[test]
fn the_server_saying_gone_is_an_expiry() {
    let mut w = started(2.0, 300.0);
    let t = ticket_at(&mut w, 2.0);
    let e = w.reduce(CodeEvent::Answer {
        ticket: t,
        now: 2.0,
        answer: PollAnswer::Gone,
    });
    assert_eq!(e, Some(CodeEffect::NewCode));
    assert_eq!(w.state(), &WaitState::Expired);
}

#[test]
fn a_late_answer_after_cancel_or_a_new_code_is_ignored() {
    let mut w = started(2.0, 300.0);
    let t = ticket_at(&mut w, 2.0);
    w.reduce(CodeEvent::Cancel);
    w.reduce(CodeEvent::Answer {
        ticket: t,
        now: 3.0,
        answer: PollAnswer::Approved,
    });
    assert_eq!(w.state(), &WaitState::Cancelled);

    let mut w = started(2.0, 300.0);
    let old = ticket_at(&mut w, 2.0);
    w.reduce(CodeEvent::Started {
        code: "999999".into(),
        now: 5.0,
        expires_at: 305.0,
    });
    w.reduce(CodeEvent::Answer {
        ticket: old,
        now: 6.0,
        answer: PollAnswer::Approved,
    });
    assert!(matches!(w.state(), WaitState::Waiting { code, .. } if code == "999999"));
}

#[test]
fn the_ring_counts_rounded_up() {
    let w = started(2.0, 300.0);
    assert_eq!(w.seconds_left(0.0), 300);
    assert_eq!(w.seconds_left(0.2), 300);
    assert_eq!(w.seconds_left(299.5), 1);
    assert_eq!(w.seconds_left(400.0), 0);
}

// ---- E2: Quick Connect delegates -------------------------------------------------------------

#[test]
fn quick_connect_wait_gives_up_after_five_failed_questions_in_a_row() {
    let mut w = QuickConnectWait::with(0.0, 1000.0, 1.0);
    let mut now = 0.0;
    let mut last = None;
    for _ in 0..40 {
        now += 1.0;
        let step = w.tick(now);
        if step.ask {
            last = w.answer(QuickConnectState::Failed);
            if last.is_some() {
                break;
            }
        }
    }
    assert_eq!(last, Some(WaitEvent::End(QuickConnectState::Failed)));
    assert!(w.is_finished());
}

#[test]
fn quick_connect_wait_backs_off_after_a_failed_question() {
    let mut w = QuickConnectWait::with(0.0, 1000.0, 1.0);
    assert!(w.tick(1.0).ask);
    w.answer(QuickConnectState::Failed);
    assert!(!w.tick(1.5).ask);
    assert!(w.tick(2.0).ask);
    w.answer(QuickConnectState::Failed);
    // second failure: two seconds
    assert!(!w.tick(3.0).ask);
    assert!(w.tick(4.0).ask);
}

// ---- E3: ProfilePin --------------------------------------------------------------------------

fn type_digits(p: &mut ProfilePin, text: &str) -> Option<PinEffect> {
    let mut last = None;
    for c in text.chars() {
        last = p.reduce(PinEvent::Digit(c));
    }
    last
}

#[test]
fn digits_fill_up_to_four_and_the_fourth_checks() {
    let mut p = ProfilePin::new();
    assert_eq!(type_digits(&mut p, "12"), None);
    assert_eq!(p.filled(), 2);
    p.reduce(PinEvent::Digit('x'));
    assert_eq!(p.filled(), 2);
    p.reduce(PinEvent::Delete);
    assert_eq!(p.filled(), 1);
    let effect = type_digits(&mut p, "345");
    assert!(matches!(&effect, Some(PinEffect::Check(pin)) if pin.expose() == "1345"));
    assert_eq!(p.state(), &PinState::Checking);
    // nothing more while the check runs
    p.reduce(PinEvent::Digit('9'));
    p.reduce(PinEvent::Delete);
    assert_eq!(p.state(), &PinState::Checking);
}

#[test]
fn a_wrong_pin_shakes_and_clears_after_the_pause() {
    let mut p = ProfilePin::new();
    type_digits(&mut p, "1111");
    p.reduce(PinEvent::Answer(PinAnswer::Wrong));
    assert_eq!(p.state(), &PinState::Wrong { shake: 1 });
    assert_eq!(p.filled(), 4);
    p.reduce(PinEvent::Digit('2'));
    assert_eq!(p.state(), &PinState::Wrong { shake: 1 });
    p.reduce(PinEvent::Settled);
    assert_eq!(p.state(), &PinState::Entering { filled: 0 });
    type_digits(&mut p, "2222");
    p.reduce(PinEvent::Answer(PinAnswer::Wrong));
    assert_eq!(p.state(), &PinState::Wrong { shake: 2 });
}

#[test]
fn the_right_pin_is_ok_and_the_lockout_text_is_the_servers() {
    let mut p = ProfilePin::new();
    type_digits(&mut p, "1234");
    p.reduce(PinEvent::Answer(PinAnswer::Ok));
    assert_eq!(p.state(), &PinState::Ok);

    let mut p = ProfilePin::new();
    type_digits(&mut p, "1234");
    p.reduce(PinEvent::Answer(PinAnswer::Locked(
        "Too many attempts. Try again in 5 minutes.".into(),
    )));
    assert_eq!(
        p.state(),
        &PinState::Locked {
            text: "Too many attempts. Try again in 5 minutes.".into()
        }
    );
    p.reduce(PinEvent::Digit('1'));
    p.reduce(PinEvent::Settled);
    assert!(matches!(p.state(), PinState::Locked { .. }));
}

#[test]
fn the_pin_never_shows_in_debug_output() {
    let mut p = ProfilePin::new();
    let effect = type_digits(&mut p, "7391");
    assert!(!format!("{p:?} {effect:?}").contains("7391"));
}

// ---- E4: the token hand-over -----------------------------------------------------------------

#[test]
fn quick_connect_sign_in_then_download_uses_the_new_token() {
    let mock = MockTransport::new().route(
        "/Users/AuthenticateWithQuickConnect",
        200,
        r#"{"AccessToken":"NEW-TOKEN","User":{"Id":"u1","Name":"n"}}"#,
    );
    let c = JellyfinClient::new(
        mock,
        "https://tv.example.de",
        ClientConfig::new("dev1", "Test", "1.0"),
    )
    .expect("client");
    let old = Session {
        access_token: "OLD-TOKEN".into(),
        user_id: "u1".into(),
        user_name: "n".into(),
        server_url: "https://tv.example.de".into(),
        kind: ServerKind::Jellyfin,
    };
    c.set_session(Some(old.clone()));
    let before = c.download_url("m1", None, None, None).unwrap().to_string();
    assert!(before.contains("OLD-TOKEN"));

    let code = LoginCode {
        code: "123456".into(),
        confidential: "sec".into(),
    };
    let new = block_on(c.sign_in_with_quick_connect(&code)).unwrap();

    // the session value is replaced, not mutated: the one held before keeps its token
    assert_eq!(old.access_token, "OLD-TOKEN");
    assert_eq!(new.access_token, "NEW-TOKEN");
    let after = c.download_url("m1", None, None, None).unwrap().to_string();
    assert!(after.contains("NEW-TOKEN") && !after.contains("OLD-TOKEN"));
    assert_eq!(c.current_session().unwrap().access_token, "NEW-TOKEN");
}

// ---- LoginFlow: the code steps run on CodeWait -------------------------------------------------

mod flow {
    use super::*;
    use swiftly_net::ErrorKind;
    use swiftly_vm::login_flow::{CheckedServer, Effect, Entry, Event, LoginFlow, Step, WhoUser};
    use swiftly_vm::plex_sign_in::{PlexAnswer, PlexProfileChoice};

    fn who_user(id: &str) -> WhoUser {
        WhoUser {
            id: id.into(),
            name: id.into(),
            image: None,
            passwordless: false,
        }
    }

    fn login_code() -> LoginCode {
        LoginCode {
            code: "123456".into(),
            confidential: "sec".into(),
        }
    }

    /// At "Who", Quick Connect on offer; `side` = the TV layout with the code beside the list.
    fn who(side: bool) -> (LoginFlow, Vec<Effect>) {
        let (mut f, _) = LoginFlow::start(Entry::FirstRun);
        f.set_side_code(side);
        f.reduce(Event::PickKind(ServerKind::Jellyfin));
        f.reduce(Event::EditAddress("jf.example.com".into()));
        f.reduce(Event::Connect);
        let mark = match f.step() {
            Step::Checking { mark, .. } => *mark,
            other => panic!("{other:?}"),
        };
        f.reduce(Event::Checked {
            mark,
            result: Ok(CheckedServer {
                kind: ServerKind::Jellyfin,
                name: "Home".into(),
                version: None,
            }),
        });
        f.reduce(Event::UsersLoaded(vec![who_user("anna"), who_user("ben")]));
        f.reduce(Event::QuickOffered(true));
        let effects = f.reduce(Event::FoundShown);
        (f, effects)
    }

    fn side_with_code() -> LoginFlow {
        let (mut f, _) = who(true);
        // The host's clock is known before the code arrives (a code before the first tick starts at that tick).
        f.reduce(Event::CodeTick(0.0));
        f.reduce(Event::CodeStarted(Ok(login_code())));
        f
    }

    fn poll_ticket(effects: &[Effect]) -> u32 {
        effects
            .iter()
            .find_map(|e| match e {
                Effect::PollQuickConnect { ticket, .. } => Some(*ticket),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no poll in {effects:?}"))
    }

    #[test]
    fn the_code_waits_beside_who_without_a_key() {
        let (f, effects) = who(true);
        assert!(matches!(f.step(), Step::Who { .. }));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect))
        );
        let (g, effects) = who(false);
        assert!(matches!(g.step(), Step::Who { .. }));
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect))
        );
        assert!(g.code_part().is_none());
    }

    #[test]
    fn the_code_goes_with_the_person_to_the_password_and_stops_when_the_flow_leaves() {
        let mut f = side_with_code();
        f.reduce(Event::PickUser("anna".into()));
        assert!(matches!(f.step(), Step::Password { .. }), "{:?}", f.step());
        assert_eq!(f.code_part().unwrap().code.as_deref(), Some("123456"));
        // the same code keeps waiting: the move asks for no second one
        let ticked = f.reduce(Event::CodeTick(2.0));
        assert!(
            ticked
                .iter()
                .all(|e| !matches!(e, Effect::StartQuickConnect))
        );
        // an approved code signs in from the password step
        let t = poll_ticket(&ticked);
        let effects = f.reduce(Event::CodePolled {
            ticket: t,
            answer: PollAnswer::Approved,
        });
        assert!(matches!(
            effects.as_slice(),
            [Effect::SignInWithQuickConnect(c)] if c.code == "123456"
        ));
        // back to the list keeps the panel, back to the address page removes it
        let mut g = side_with_code();
        g.reduce(Event::PickUser("anna".into()));
        g.reduce(Event::Back);
        assert!(matches!(g.step(), Step::Who { .. }));
        assert!(g.code_part().is_some());
        let effects = g.reduce(Event::Back);
        assert!(!matches!(
            g.step(),
            Step::Who { .. } | Step::Password { .. }
        ));
        assert!(g.code_part().is_none());
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StopQuickConnect)),
            "{effects:?}"
        );
    }

    #[test]
    fn without_quick_connect_on_the_server_there_is_no_panel() {
        let (mut f, _) = LoginFlow::start(Entry::FirstRun);
        f.set_side_code(true);
        f.reduce(Event::PickKind(ServerKind::Jellyfin));
        f.reduce(Event::EditAddress("jf.example.com".into()));
        f.reduce(Event::Connect);
        let mark = match f.step() {
            Step::Checking { mark, .. } => *mark,
            other => panic!("{other:?}"),
        };
        f.reduce(Event::Checked {
            mark,
            result: Ok(CheckedServer {
                kind: ServerKind::Jellyfin,
                name: "Home".into(),
                version: None,
            }),
        });
        f.reduce(Event::UsersLoaded(vec![who_user("anna"), who_user("ben")]));
        f.reduce(Event::QuickOffered(false));
        let effects = f.reduce(Event::FoundShown);
        assert!(matches!(f.step(), Step::Who { .. }));
        assert!(f.code_part().is_none());
        assert!(!f.offers_code(), "no button for what the server has off");
        assert!(
            !effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect))
        );
        f.reduce(Event::PickUser("anna".into()));
        assert!(matches!(f.step(), Step::Password { .. }));
        assert!(f.code_part().is_none());
        assert!(!f.offers_code());
        assert!(f.reduce(Event::UseQuickConnect).is_empty());
    }

    /// F-263: the button stands where the server offers a code and none is on screen yet.
    #[test]
    fn the_button_is_offered_at_who_and_password_unless_the_panel_shows_the_code() {
        let (mut f, _) = who(false);
        assert!(f.offers_code());
        f.reduce(Event::PickUser("anna".into()));
        assert!(matches!(f.step(), Step::Password { .. }));
        assert!(f.offers_code());
        f.reduce(Event::UseQuickConnect);
        assert!(matches!(f.step(), Step::Code { .. }));
        assert!(!f.offers_code());

        assert!(!side_with_code().offers_code(), "the panel is the offer");
    }

    #[test]
    fn switching_the_side_panel_on_at_the_list_asks_for_the_code_and_off_stops_it() {
        let (mut f, _) = who(false);
        assert!(f.code_part().is_none());
        let effects = f.set_side_code(true);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect)),
            "{effects:?}"
        );
        f.reduce(Event::CodeTick(0.0));
        f.reduce(Event::CodeStarted(Ok(login_code())));
        assert_eq!(f.code_part().unwrap().code.as_deref(), Some("123456"));
        let effects = f.set_side_code(false);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StopQuickConnect)),
            "{effects:?}"
        );
        assert!(f.code_part().is_none());
    }

    #[test]
    fn the_code_shows_and_the_ring_follows_the_clock() {
        let mut f = side_with_code();
        let part = f.code_part().unwrap();
        assert_eq!(part.code.as_deref(), Some("123456"));
        assert_eq!(part.seconds_left, 300);
        assert!(!part.gave_up);
        f.reduce(Event::CodeTick(10.0));
        assert_eq!(f.code_part().unwrap().seconds_left, 290);
        assert!(matches!(f.step(), Step::Who { .. }));
    }

    #[test]
    fn an_approved_poll_signs_in_and_a_late_one_is_dropped() {
        let mut f = side_with_code();
        let t = poll_ticket(&f.reduce(Event::CodeTick(2.0)));
        let effects = f.reduce(Event::CodePolled {
            ticket: t,
            answer: PollAnswer::Approved,
        });
        assert!(matches!(
            effects.as_slice(),
            [Effect::SignInWithQuickConnect(c)] if c.code == "123456"
        ));
        let mut g = side_with_code();
        let t = poll_ticket(&g.reduce(Event::CodeTick(2.0)));
        g.reduce(Event::Back);
        let late = g.reduce(Event::CodePolled {
            ticket: t,
            answer: PollAnswer::Approved,
        });
        assert!(late.is_empty(), "{late:?}");
    }

    fn session() -> Session {
        Session {
            access_token: "T".into(),
            user_id: "u1".into(),
            user_name: "anna".into(),
            server_url: "https://jf.example.com".into(),
            kind: ServerKind::Jellyfin,
        }
    }

    /// Android TV regression: the code beside the list was approved, the sign-in worked, and the flow stayed on
    /// the list because `SignedIn` was only taken at the password or code page.
    #[test]
    fn the_sign_in_after_an_approval_beside_the_list_finishes_the_flow() {
        for pick_user in [false, true] {
            let mut f = side_with_code();
            if pick_user {
                f.reduce(Event::PickUser("anna".into()));
            }
            let t = poll_ticket(&f.reduce(Event::CodeTick(2.0)));
            f.reduce(Event::CodePolled {
                ticket: t,
                answer: PollAnswer::Approved,
            });
            f.reduce(Event::SignedIn(Ok(session())));
            assert!(
                matches!(f.step(), Step::WelcomeIn { name } if name == "anna"),
                "{:?}",
                f.step()
            );
        }
    }

    /// A sign-in that fails after the approval must not leave "getting a code" on screen for good:
    /// the panel offers a new code.
    #[test]
    fn a_failed_sign_in_after_an_approval_beside_the_list_offers_a_new_code() {
        let mut f = side_with_code();
        let t = poll_ticket(&f.reduce(Event::CodeTick(2.0)));
        f.reduce(Event::CodePolled {
            ticket: t,
            answer: PollAnswer::Approved,
        });
        f.reduce(Event::SignedIn(Err(ErrorKind::Http {
            status: 500,
            body: Some(String::new()),
        })));
        assert!(matches!(f.step(), Step::Who { .. }));
        assert!(f.code_part().unwrap().gave_up);
        let effects = f.reduce(Event::UseQuickConnect);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect)),
            "{effects:?}"
        );
    }

    #[test]
    fn back_stops_polling() {
        let mut f = side_with_code();
        f.reduce(Event::CodeTick(2.0));
        let effects = f.reduce(Event::Back);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StopQuickConnect)),
            "{effects:?}"
        );
        assert!(f.code_part().is_none());
        // later ticks ask nothing
        assert!(f.reduce(Event::CodeTick(4.0)).is_empty());
    }

    #[test]
    fn a_code_that_runs_out_is_replaced_by_itself() {
        let mut f = side_with_code();
        let effects = f.reduce(Event::CodeTick(300.0));
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect))
        );
        assert_eq!(f.code_part().unwrap().code, None);
        f.reduce(Event::CodeStarted(Ok(LoginCode {
            code: "654321".into(),
            confidential: "sec2".into(),
        })));
        assert_eq!(f.code_part().unwrap().code.as_deref(), Some("654321"));
    }

    #[test]
    fn five_failed_polls_show_the_button_and_the_button_asks_again() {
        let mut f = side_with_code();
        let mut now = 2.0;
        for _ in 0..5 {
            let t = poll_ticket(&f.reduce(Event::CodeTick(now)));
            f.reduce(Event::CodePolled {
                ticket: t,
                answer: PollAnswer::Net,
            });
            now += 20.0;
        }
        assert!(f.code_part().unwrap().gave_up);
        assert!(matches!(f.step(), Step::Who { .. }));
        let effects = f.reduce(Event::UseQuickConnect);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StartQuickConnect))
        );
        assert!(!f.code_part().unwrap().gave_up);
        assert!(matches!(f.step(), Step::Who { .. }));
    }

    #[test]
    fn the_phone_code_page_polls_through_the_same_machine() {
        let (mut f, _) = who(false);
        f.reduce(Event::UseQuickConnect);
        assert!(matches!(f.step(), Step::Code { .. }));
        f.reduce(Event::CodeTick(0.0));
        f.reduce(Event::CodeStarted(Ok(login_code())));
        let t = poll_ticket(&f.reduce(Event::CodeTick(2.0)));
        match f.step() {
            Step::Code { seconds_left, .. } => assert_eq!(*seconds_left, 298),
            other => panic!("{other:?}"),
        }
        f.reduce(Event::CodePolled {
            ticket: t,
            answer: PollAnswer::Pending,
        });
        let effects = f.reduce(Event::Back);
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::StopQuickConnect)),
            "{effects:?}"
        );
    }

    #[test]
    fn back_from_the_phone_code_page_returns_to_the_page_before() {
        let (mut f, _) = who(false);
        f.reduce(Event::UseQuickConnect);
        f.reduce(Event::CodeStarted(Ok(login_code())));
        assert!(matches!(f.step(), Step::Code { .. }));
        f.reduce(Event::Back);
        assert!(matches!(f.step(), Step::Who { .. }), "{:?}", f.step());
        // also while the code is still being asked for
        let (mut g, _) = who(false);
        g.reduce(Event::UseQuickConnect);
        g.reduce(Event::Back);
        assert!(matches!(g.step(), Step::Who { .. }), "{:?}", g.step());
    }

    fn at_pin() -> LoginFlow {
        let (mut f, _) = LoginFlow::start(Entry::FirstRun);
        f.reduce(Event::PickKind(ServerKind::Plex));
        f.reduce(Event::Plex(PlexAnswer::Waiting {
            url: Some("u".into()),
            code: None,
            seconds_left: 300,
        }));
        f.reduce(Event::Plex(PlexAnswer::Profiles {
            account: Some("paul".into()),
            profiles: vec![
                PlexProfileChoice {
                    id: "a".into(),
                    name: "a".into(),
                    image: None,
                    protected: false,
                },
                PlexProfileChoice {
                    id: "b".into(),
                    name: "b".into(),
                    image: None,
                    protected: true,
                },
            ],
        }));
        f.reduce(Event::PlexPickProfile("b".into()));
        assert!(matches!(f.step(), Step::PlexPin { .. }));
        f
    }

    #[test]
    fn pin_digits_fill_check_shake_and_clear() {
        let mut f = at_pin();
        for c in "123".chars() {
            assert!(f.reduce(Event::PlexPinDigit(c)).is_empty());
        }
        assert_eq!(f.pin_part().unwrap().filled, 3);
        let effects = f.reduce(Event::PlexPinDigit('4'));
        assert!(matches!(
            effects.as_slice(),
            [Effect::CheckPlexPinDigits(pin)] if pin.expose() == "1234"
        ));
        assert!(!format!("{effects:?}").contains("1234"));
        assert!(matches!(f.step(), Step::PlexPin { checking: true, .. }));
        f.reduce(Event::PlexPinAnswered(PinAnswer::Wrong));
        let part = f.pin_part().unwrap();
        assert_eq!((part.shake, part.filled), (1, 4));
        assert!(matches!(
            f.step(),
            Step::PlexPin {
                wrong: true,
                checking: false,
                ..
            }
        ));
        // A digit while the cells still shake is not taken and takes the sentence away from nobody.
        f.reduce(Event::PlexPinDigit('9'));
        assert!(matches!(f.step(), Step::PlexPin { wrong: true, .. }));
        f.reduce(Event::PlexPinSettled);
        assert_eq!(f.pin_part().unwrap().filled, 0);
        assert!(matches!(f.step(), Step::PlexPin { wrong: true, .. }));
        f.reduce(Event::PlexPinDigit('1'));
        assert_eq!(f.pin_part().unwrap().filled, 1);
        assert!(matches!(f.step(), Step::PlexPin { wrong: false, .. }));
    }

    #[test]
    fn pin_hint_follows_the_pin_and_the_device() {
        use swiftly_l10n::{Locale, Translator};
        use swiftly_vm::login_flow::PinInput;
        let de = Translator::new(Locale::parse("de"));
        let en = Translator::new(Locale::parse("en"));
        let mut f = at_pin();
        assert_eq!(f.pin_hint(&de), "");
        f.set_pin_input(PinInput::AppleTvRemote);
        assert_eq!(f.pin_hint(&de), "OK öffnet die Ziffern.");
        assert_eq!(f.pin_hint(&en), "OK opens the number pad.");
        f.set_pin_input(PinInput::AndroidTvRemote);
        assert_eq!(
            f.pin_hint(&de),
            "Ziffern mit der Fernbedienung oder der Tastatur."
        );
        for c in "1234".chars() {
            f.reduce(Event::PlexPinDigit(c));
        }
        assert_eq!(f.pin_hint(&de), "Wird geprüft…");
        f.reduce(Event::PlexPinAnswered(PinAnswer::Wrong));
        assert_eq!(f.pin_hint(&de), "Die PIN passt nicht. Versuchs noch mal.");
        assert_eq!(f.pin_hint(&en), "That PIN doesn't match. Try again.");
        // It stays when the cells are empty again, until the next digit.
        f.reduce(Event::PlexPinSettled);
        assert_eq!(f.pin_hint(&de), "Die PIN passt nicht. Versuchs noch mal.");
        f.reduce(Event::PlexPinDigit('1'));
        assert_eq!(
            f.pin_hint(&de),
            "Ziffern mit der Fernbedienung oder der Tastatur."
        );
    }

    #[test]
    fn pin_hint_is_empty_during_a_lockout() {
        use swiftly_l10n::{Locale, Translator};
        use swiftly_vm::login_flow::PinInput;
        let mut f = at_pin();
        f.set_pin_input(PinInput::AppleTvRemote);
        for c in "1234".chars() {
            f.reduce(Event::PlexPinDigit(c));
        }
        f.reduce(Event::PlexPinAnswered(PinAnswer::Locked("Wait.".into())));
        assert_eq!(f.pin_hint(&Translator::new(Locale::parse("de"))), "");
    }

    #[test]
    fn quick_connect_expiry_line_counts_in_minutes_and_seconds() {
        use swiftly_l10n::{Locale, Translator};
        use swiftly_vm::login_flow::quick_connect_expires_in;
        let de = Translator::new(Locale::parse("de"));
        assert_eq!(quick_connect_expires_in(&de, 299), "Läuft ab in 4:59");
        assert_eq!(quick_connect_expires_in(&de, 65), "Läuft ab in 1:05");
        assert_eq!(quick_connect_expires_in(&de, -3), "Läuft ab in 0:00");
        let en = Translator::new(Locale::parse("en"));
        assert_eq!(quick_connect_expires_in(&en, 300), "Expires in 5:00");
    }

    #[test]
    fn a_lockout_shows_the_servers_sentence() {
        let mut f = at_pin();
        for c in "1234".chars() {
            f.reduce(Event::PlexPinDigit(c));
        }
        f.reduce(Event::PlexPinAnswered(PinAnswer::Locked(
            "Try again in 5 minutes.".into(),
        )));
        assert_eq!(
            f.pin_part().unwrap().locked.as_deref(),
            Some("Try again in 5 minutes.")
        );
        assert!(matches!(
            f.step(),
            Step::PlexPin {
                checking: false,
                ..
            }
        ));
        let _ = ErrorKind::QuickConnectExpired;
    }

    #[test]
    fn the_right_pin_moves_on_to_the_servers() {
        let mut f = at_pin();
        for c in "1234".chars() {
            f.reduce(Event::PlexPinDigit(c));
        }
        f.reduce(Event::PlexPinAnswered(PinAnswer::Ok));
        assert!(!matches!(f.step(), Step::PlexPin { .. }));
    }
}
