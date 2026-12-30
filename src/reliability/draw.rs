use super::*;
use Action::{LeftDown, LeftUp, Move};
use Mode::{Absolute, Relative};

fn drawing(mode: Mode) -> Rig {
    Rig::new(Config {
        mode,
        draw: true,
        ..Config::default()
    })
}

#[test]
fn clock_and_duplicate_messages_cannot_leave_the_button_down() {
    let mut r = drawing(Relative);
    frame(&mut r, 10, &[(102, 127), (12, 30), (13, 30)]);
    assert!(r.session.pad.drawing);
    assert_eq!(
        r.session.flush_delay(r.base + Duration::from_millis(110)),
        Some(Duration::from_millis(800))
    );
    for t in [200, 400, 600, 800] {
        r.receive(t, &[0xf8]);
        frame(&mut r, t, &[(102, 127), (14, 1), (12, 30), (13, 30)]);
    }
    r.poll(909).unwrap();
    assert!(r.session.pad.drawing);
    r.poll(910).unwrap();
    assert_eq!(r.sink.0, [LeftDown, LeftUp]);
    assert!(r.session.pad.interrupted && !r.session.pad.drawing);
    frame(&mut r, 950, &[(102, 127), (12, 20), (13, 15)]);
    assert_eq!(r.sink.0, [LeftDown, LeftUp]);
    frame(
        &mut r,
        980,
        &[(102, 0), (102, 127), (12, 15), (13, 30), (102, 0)],
    );
    assert_eq!(r.sink.0, [LeftDown, LeftUp, LeftDown, LeftUp]);
}

#[test]
fn filtered_tails_and_fine_jitter_do_not_extend_the_hold() {
    let mut r = drawing(Relative);
    r.session.cfg.smooth = true;
    frame(&mut r, 10, &[(102, 127), (12, 30), (13, 30)]);
    frame(&mut r, 50, &[(12, 34), (44, 64)]);
    for i in 1..=8 {
        frame(
            &mut r,
            50 + i * 100,
            &[(12, 34), (44, if i % 2 == 0 { 48 } else { 80 })],
        );
    }
    r.poll(950).unwrap();
    assert_eq!(r.sink.0.last(), Some(&LeftUp));
}

#[test]
fn even_a_continuous_stream_has_a_bounded_button_hold() {
    let mut r = drawing(Absolute);
    frame(&mut r, 10, &[(102, 127), (12, 10), (13, 10)]);
    for i in 1..=60 {
        frame(&mut r, 10 + 500 * i, &[(12, i as u8)]);
    }
    assert!(!r.session.pad.drawing);
    assert_eq!(r.sink.0.last(), Some(&LeftUp));
    assert_eq!(r.sink.0.iter().filter(|&&a| a == LeftUp).count(), 1);
}

#[test]
fn a_full_xy_sweep_cannot_arm_drawing_without_touch_and_release() {
    let mut r = drawing(Absolute);
    for (ms, x) in [(1, 0), (30, 60), (60, 127)] {
        frame(&mut r, ms, &[(12, x), (13, x)]);
    }
    r.poll(400).unwrap();
    assert!(!r.session.xy_ready() && !r.session.preview_ready());
    assert!(r.sink.0.is_empty());
}

#[test]
fn a_new_line_clears_the_preview_trail_without_a_bridge() {
    let mut r = drawing(Absolute);
    frame(
        &mut r,
        10,
        &[(102, 127), (12, 0), (13, 0), (12, 80), (13, 80), (102, 0)],
    );
    assert_eq!(r.session.strokes, 1);
    assert_eq!(r.session.trail.len(), 2);
    frame(&mut r, 60, &[(102, 127), (12, 127), (13, 0), (102, 0)]);
    assert_eq!(r.session.strokes, 2);
    assert_eq!(
        r.session.trail.iter().copied().collect::<Vec<_>>(),
        [[1., 1.]]
    );
}

fn frame(r: &mut Rig, ms: u64, events: &[(u8, u8)]) {
    for &(cc, value) in events {
        r.receive(ms, &[0xb0, cc, value]);
    }
    r.poll(ms + 5).unwrap();
}

#[test]
fn drawing_waits_for_the_full_pair_and_releases_after_the_last_move() {
    for mode in [Absolute, Relative] {
        let mut r = drawing(mode);
        frame(&mut r, 10, &[(102, 127), (12, 0)]);
        assert!(r.sink.0.is_empty());
        frame(&mut r, 30, &[(13, 0)]);
        match mode {
            Absolute => assert_eq!(r.sink.0, [Move(Absolute, [0., 1.]), LeftDown]),
            Relative => assert_eq!(r.sink.0, [LeftDown]),
        }
        r.sink.0.clear();
        frame(&mut r, 50, &[(102, 127), (12, 127)]);
        frame(&mut r, 70, &[(13, 127), (102, 0), (102, 0)]);
        let first = if mode == Absolute { [1., 1.] } else { [1., 0.] };
        let last = if mode == Absolute {
            [1., 0.]
        } else {
            [0., -1.]
        };
        assert_eq!(r.sink.0, [Move(mode, first), Move(mode, last), LeftUp]);
    }
}

#[test]
fn a_swipe_within_one_poll_preserves_the_start_and_end_of_the_line() {
    for mode in [Absolute, Relative] {
        let mut r = drawing(mode);
        frame(
            &mut r,
            10,
            &[(102, 127), (12, 0), (13, 0), (12, 127), (13, 127), (102, 0)],
        );
        match mode {
            Absolute => assert_eq!(
                r.sink.0,
                [
                    Move(Absolute, [0., 1.]),
                    LeftDown,
                    Move(Absolute, [1., 0.]),
                    LeftUp
                ]
            ),
            Relative => assert_eq!(r.sink.0, [LeftDown, Move(Relative, [1., -1.]), LeftUp]),
        }
    }
}

#[test]
fn drawing_disables_depth_clicks_even_when_the_strip_is_set_to_tap() {
    let mut r = drawing(Relative);
    frame(&mut r, 10, &[(14, 0), (46, 127)]);
    frame(&mut r, 230, &[(102, 127), (12, 40), (13, 60), (14, 127)]);
    frame(&mut r, 250, &[(102, 0)]);
    frame(&mut r, 450, &[(14, 0)]);
    assert_eq!(r.sink.0, [LeftDown, LeftUp]);
    assert_eq!(r.session.clicks, [0, 0]);
}

#[test]
fn coordinates_alone_or_an_invalid_or_incomplete_contact_cannot_draw() {
    for mode in [Absolute, Relative] {
        let mut r = drawing(mode);
        for (at, value) in [(10, 20), (30, 40), (50, 60)] {
            frame(&mut r, at, &[(12, value), (13, value)]);
        }
        r.poll(350).unwrap();
        r.receive(370, &[0xb1, 102, 127]);
        frame(&mut r, 370, &[(12, 20), (13, 30), (102, 0)]);
        frame(&mut r, 390, &[(102, 64), (12, 0), (13, 127), (102, 0)]);
        r.receive(410, &[0xb1, 13, 60]);
        frame(&mut r, 410, &[(102, 127), (12, 40), (45, 127), (102, 0)]);
        assert!(r.sink.0.is_empty());
        assert!(!r.session.preview_ready());
    }
}
