use super::*;
use crate::pad::{Action, Click, Config, GROUPS, Message, Mode, Pad, zone};

fn cc(cc: u8, value: u8) -> Message {
    Message::Cc { ch: 1, cc, value }
}

fn feed(p: &mut Pad, c: Config, t: u64, packets: &[(u8, u8)]) -> Vec<Action> {
    let mut out = vec![];
    for &(controller, val) in packets {
        p.input(c, t, cc(controller, val), &mut out);
    }
    p.flush(c, &mut out);
    out
}

#[test]
fn handles_only_complete_cc_and_program_messages() {
    assert_eq!(
        Message::parse(&[0xbf, 14, 0]),
        Some(Message::Cc {
            ch: 16,
            cc: 14,
            value: 0
        })
    );
    assert_eq!(Message::parse(&[0xc0, 0]), Some(Message::Program(1)));
    for bad in [
        &[0xb0, 12][..],
        &[0xb0, 12, 128],
        &[0xb0, 128, 1],
        &[0xf8],
        &[0x90, 14, 127],
        &[0xb0, 14, 1, 2],
        &[0xfe],
        &[],
    ] {
        assert_eq!(Message::parse(bad), None);
    }
}

#[test]
fn rapid_swipe_entirely_within_a_frame() {
    let mut pad = Pad::default();
    let cfg = Config {
        speed: 0.5,
        ..Config::default()
    };
    assert_eq!(
        feed(
            &mut pad,
            cfg,
            3,
            &[(102, 127), (12, 0), (13, 127), (12, 127), (102, 0)]
        ),
        [Action::Move(Mode::Relative, [0.5, 0.0])]
    );
}

#[test]
fn monitor_is_bounded_and_cleared_on_stop() {
    let start = Instant::now();
    let mut session = Session::new(Config::default(), start);
    let now = start + Duration::from_millis(50);
    let events = (0..100).map(|i| (now, cc(103, i)));
    assert!(session.batch(now, events).unwrap().is_empty());
    assert_eq!(session.monitor.len(), 32);
    assert_eq!(session.monitor.front(), Some(&(50, 1, 103, 68)));
    session.reset();
    assert!(session.monitor.is_empty());
}

#[test]
fn lower_left_upper_right_centre_silent() {
    for i in 0..=127 {
        let mut p = Pad::default();
        let expected = match i {
            0..=56 => Some(Click::Left),
            57..=70 => None,
            _ => Some(Click::Right),
        };
        assert_eq!(zone(i), expected);
        let got = feed(&mut p, Config::default(), 0, &[(14, i)]);
        assert_eq!(
            got,
            expected.map(Action::Click).into_iter().collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_single_slide_never_clicks_twice() {
    let mut p = Pad::default();
    let mut presses = vec![];
    for n in 0..=127 {
        presses.extend(feed(
            &mut p,
            Config::default(),
            n * 20,
            &[(14, n as u8), (46, 24)],
        ));
    }
    assert_eq!(presses, [Action::Click(Click::Left)]);
    assert!(feed(&mut p, Config::default(), 2739, &[(14, 90)]).is_empty());
    assert_eq!(
        feed(&mut p, Config::default(), 2939, &[(14, 90)]),
        [Action::Click(Click::Right)]
    );
}

#[test]
fn fine_depth_cannot_trigger_a_new_click() {
    let mut p = Pad::default();
    let c = Config::default();
    assert!(feed(&mut p, c, 0, &[(46, 127)]).is_empty());
    assert_eq!(feed(&mut p, c, 1, &[(14, 0)]), [Action::Click(Click::Left)]);
    for i in 1..=6 {
        assert!(feed(&mut p, c, i * 150, &[(46, 0)]).is_empty());
    }
    assert!(feed(&mut p, c, 999, &[(14, 126)]).is_empty());
}

#[test]
fn centre_reset_is_deliberate_and_can_swap() {
    let mut p = Pad::default();
    let c = Config {
        strip: crate::pad::StripMode::CentreReset,
        flip_depth: true,
        ..Config::default()
    };
    assert!(feed(&mut p, c, 0, &[(14, 99)]).is_empty());
    assert_eq!(
        feed(&mut p, c, 1, &[(14, 64), (14, 100)]),
        [Action::Click(Click::Left)]
    );
    assert!(feed(&mut p, c, 900, &[(14, 0)]).is_empty());
    assert_eq!(
        feed(&mut p, c, 901, &[(14, 65), (14, 1)]),
        [Action::Click(Click::Right)]
    );
}

#[test]
fn relative_retouch_and_repeated_touch_do_not_jump() {
    let c = Config::default();
    let mut p = Pad::default();
    assert!(feed(&mut p, c, 0, &[(102, 127), (12, 0), (13, 0)]).is_empty());
    assert_eq!(
        feed(&mut p, c, 10, &[(102, 127), (12, 127), (13, 127)]),
        [Action::Move(Mode::Relative, [1., -1.])]
    );
    assert!(feed(&mut p, c, 15, &[(102, 0), (102, 127), (12, 8), (13, 15)]).is_empty());
    assert!(feed(&mut p, c, 800, &[(12, 120), (13, 120)]).is_empty());
}

#[test]
fn no_old_coordinates_or_unverified_absolute_moves() {
    let c = Config {
        mode: Mode::Absolute,
        ..Config::default()
    };
    let mut p = Pad::default();
    assert!(feed(&mut p, c, 0, &[(12, 0), (13, 127)]).is_empty());
    assert!(feed(&mut p, c, 100, &[(102, 127), (12, 9)]).is_empty());
    assert!(!p.seen_stroke);
    assert_eq!(
        feed(&mut p, c, 105, &[(12, 127), (13, 127)]),
        [Action::Move(Mode::Absolute, [1., 0.])]
    );
    assert!(feed(&mut p, c, 106, &[(102, 0), (102, 127)]).is_empty());
}

#[test]
fn coordinates_before_touch_and_reversed_fine_pairs() {
    let c = Config {
        mode: Mode::Absolute,
        flip_y: true,
        ..Config::default()
    };
    let mut p = Pad::default();
    assert!(feed(&mut p, c, 0, &[(44, 127), (12, 127), (13, 0), (45, 1)]).is_empty());
    assert_eq!(
        feed(&mut p, c, 8, &[(102, 127)]),
        [Action::Move(Mode::Absolute, [1., 1. / 16383.])]
    );
    assert_eq!(
        feed(&mut p, c, 9, &[(45, 2)]),
        [Action::Move(Mode::Absolute, [1., 2. / 16383.])]
    );
}

#[test]
fn clicks_do_not_overtake_pending_movement() {
    let mut p = Pad::default();
    let c = Config {
        mode: Mode::Absolute,
        ..Config::default()
    };
    assert_eq!(
        feed(
            &mut p,
            c,
            0,
            &[(102, 127), (12, 0), (13, 127), (14, 122), (102, 0)]
        ),
        [
            Action::Move(Mode::Absolute, [0., 0.]),
            Action::Click(Click::Right)
        ]
    );
}

#[test]
fn fx_groups_use_the_documented_slots_without_mirroring() {
    for group in 0..GROUPS.len() {
        let mut p = Pad::default();
        let c = Config {
            group,
            mode: Mode::Absolute,
            ..Config::default()
        };
        let all = [(102, 12), (104, 16), (108, 20), (112, 24), (116, 28)];
        let mut events = vec![];
        for (touch, base) in all {
            events.extend([
                (touch, 127),
                (base, 127),
                (base + 1, 0),
                (base + 2, 100),
                (touch, 0),
            ]);
        }
        assert_eq!(
            feed(&mut p, c, 1, &events),
            [
                Action::Move(Mode::Absolute, [1., 1.]),
                Action::Click(Click::Right)
            ]
        );
        assert_eq!((c.touch(), c.base()), all[group]);
    }
}

#[test]
fn ignores_other_channels_mute_freeze_and_fx_selection() {
    let mut p = Pad::default();
    let c = Config {
        channel: 2,
        ..Config::default()
    };
    assert!(feed(&mut p, c, 0, &[(102, 127), (12, 0), (13, 127), (14, 127)]).is_empty());
    assert!(
        feed(
            &mut p,
            Config::default(),
            1,
            &[(15, 127), (103, 127), (80, 1), (106, 1)]
        )
        .is_empty()
    );
    assert!(!p.down && p.depth.is_none());
}

#[test]
fn preview_needs_real_connection_and_reset_forgets_events() {
    let mut app = App::new(Some(Rc::new(Cell::new(false))));
    let t = Instant::now() + Duration::from_millis(1);
    let _ = app
        .session
        .batch(
            t,
            [cc(102, 127), cc(12, 5), cc(13, 6), cc(102, 0)].map(|m| (t, m)),
        )
        .unwrap();
    assert!(app.session.preview_ready());
    assert!(!app.can_arm());
    app.toggle();
    assert!(!app.session.preview_ready());
    assert!(app.desktop.is_none());
}

#[test]
fn pre_arm_stale_and_program_change_batches_cannot_escape() {
    let start = Instant::now();
    let mut s = Session::new(Config::default(), start);
    let late = start + Duration::from_secs(1);
    assert!(s.batch(late, [(start, cc(14, 0))]).unwrap().is_empty());
    assert!(
        s.batch(late, [(start + Duration::from_millis(1), cc(14, 0))])
            .is_err()
    );
    assert!(
        s.batch(late, [(late, cc(14, 0)), (late, Message::Program(1))])
            .is_err()
    );
    assert_eq!(s.clicks, [0, 0]);
    s.reset();
    assert!(
        s.batch(late, [(late, Message::Program(2))])
            .unwrap()
            .is_empty()
    );
}
