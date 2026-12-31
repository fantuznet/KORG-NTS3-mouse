use super::*;
use crate::pen::Lift;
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
fn fast_key_polling_ends_when_only_a_new_touch_can_start_a_stroke() {
    let mut r = drawing(Absolute);
    assert!(!r.session.pad.needs_pen_poll());
    frame(&mut r, 10, &[(102, 127), (12, 50), (13, 60)]);
    assert!(r.session.pad.needs_pen_poll());
    r.poll(920).unwrap();
    assert!(r.session.pad.interrupted && !r.session.pad.needs_pen_poll());
    frame(&mut r, 940, &[(102, 0), (102, 127), (12, 50), (13, 60)]);
    r.session.pen_lift = Lift::Shift;
    r.poll(950).unwrap();
    assert!(r.session.pad.needs_pen_poll());
    r.session.pen_lift = Lift::Control;
    r.poll(960).unwrap();
    assert!(!r.session.pad.needs_pen_poll());
    r.session.pen_lift = Lift::None;
    frame(&mut r, 970, &[(102, 0), (102, 127), (12, 25), (13, 26)]);
    assert!(r.session.pad.needs_pen_poll() && r.session.pad.drawing);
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
fn shift_releases_without_midi_and_resumes_at_the_new_point() {
    for mode in [Relative, Absolute] {
        let mut r = drawing(mode);
        frame(&mut r, 10, &[(102, 127), (12, 0), (13, 127)]);
        assert!(r.session.pad.drawing);
        let trail = r.session.trail.clone();
        r.sink.0.clear();
        r.session.pen_lift = Lift::Shift;
        r.poll(20).unwrap();
        r.poll(30).unwrap();
        assert_eq!(r.sink.0, [LeftUp]);
        assert!(r.session.pad.move_only() && r.session.pad.down);
        frame(&mut r, 40, &[(12, 127), (13, 0), (14, 12)]);
        assert_eq!(r.sink.0, [LeftUp, Move(mode, [1., 1.])]);
        assert_eq!(r.session.trail, trail);
        r.session.pen_lift = Lift::None;
        r.poll(50).unwrap();
        r.poll(55).unwrap();
        assert_eq!(r.sink.0, [LeftUp, Move(mode, [1., 1.]), LeftDown]);
        assert_eq!(r.session.strokes, 2);
        assert_eq!(r.session.trail.len(), 1);
        assert_eq!(r.session.trail[0], [1., 1.]);
        frame(&mut r, 60, &[(102, 0)]);
        assert_eq!(r.sink.0.last(), Some(&LeftUp));
        assert!(!r.session.pad.drawing);
    }
}

#[test]
fn shift_held_before_touch_waits_for_the_last_pair_before_pressing() {
    let mut r = drawing(Absolute);
    r.session.pen_lift = Lift::Shift;
    frame(&mut r, 10, &[(102, 127), (12, 0), (13, 127)]);
    assert_eq!(r.sink.0, [Move(Absolute, [0., 0.])]);
    r.receive(30, &[0xb0, 12, 127]);
    r.session.pen_lift = Lift::None;
    r.poll(31).unwrap();
    assert!(!r.session.pad.drawing);
    r.receive(32, &[0xb0, 44, 127]);
    r.poll(34).unwrap();
    assert_eq!(
        r.sink.0,
        [Move(Absolute, [0., 0.]), Move(Absolute, [1., 0.]), LeftDown]
    );
}

#[test]
fn shift_can_resume_with_new_coordinates_in_every_frame() {
    let mut r = drawing(Absolute);
    r.session.pen_lift = Lift::Shift;
    frame(&mut r, 10, &[(102, 127), (12, 0), (13, 0)]);
    r.session.pen_lift = Lift::None;
    for ms in 20..=24 {
        r.receive(ms, &[0xb0, 12, ms as u8]);
        r.poll(ms).unwrap();
    }
    assert_eq!(r.sink.0.last(), Some(&LeftDown));
    assert_eq!(r.session.strokes, 1);
    assert_eq!(r.session.trail.len(), 1);
    assert_eq!(r.session.trail[0], [24.0 / 127.0, 1.]);
}

#[test]
fn shift_does_not_click_after_a_queued_lift_or_incomplete_contact() {
    let mut r = drawing(Relative);
    r.session.pen_lift = Lift::Shift;
    frame(&mut r, 5, &[(102, 127), (12, 5), (13, 12)]);
    r.receive(15, &[0xb0, 102, 0]);
    r.session.pen_lift = Lift::None;
    r.poll(16).unwrap();
    assert!(r.sink.0.is_empty());
    r.session.pen_lift = Lift::Shift;
    frame(&mut r, 30, &[(102, 127), (12, 6)]);
    r.session.pen_lift = Lift::None;
    r.poll(40).unwrap();
    frame(&mut r, 50, &[(102, 0)]);
    assert!(r.sink.0.is_empty());
}

#[test]
fn control_keeps_its_priority_until_lift_even_if_shift_changes() {
    let mut r = drawing(Relative);
    frame(&mut r, 10, &[(102, 127), (12, 0), (13, 0)]);
    r.session.pen_lift = Lift::from_keys(true, true);
    r.poll(20).unwrap();
    assert!(r.session.pad.parked());
    r.session.pen_lift = Lift::from_keys(true, false);
    frame(&mut r, 30, &[(12, 127), (102, 127)]);
    r.session.pen_lift = Lift::None;
    frame(&mut r, 40, &[(13, 127)]);
    assert_eq!(
        r.sink.0,
        [
            LeftDown,
            LeftUp,
            Move(Relative, [1., 0.]),
            Move(Relative, [0., -1.])
        ]
    );
    assert!(r.session.pad.parked());
    frame(&mut r, 50, &[(102, 0), (102, 127), (12, 60), (13, 60)]);
    assert!(r.session.pad.drawing && !r.session.pad.parked());
    assert_eq!(r.sink.0.last(), Some(&LeftDown));
}

#[test]
fn control_release_and_retouch_in_one_poll_draws_the_new_stroke() {
    let mut r = drawing(Relative);
    r.session.pen_lift = Lift::Control;
    frame(&mut r, 10, &[(102, 127), (12, 0), (13, 0)]);
    assert!(r.session.pad.parked());
    r.session.pen_lift = Lift::None;
    frame(
        &mut r,
        20,
        &[(12, 127), (102, 0), (102, 127), (12, 60), (13, 60)],
    );
    assert_eq!(r.sink.0, [Move(Relative, [1., 0.]), LeftDown]);
    assert!(r.session.pad.drawing && !r.session.pad.parked());
}

#[test]
fn releasing_control_above_the_pad_does_not_cancel_the_first_stroke() {
    let mut r = drawing(Absolute);
    r.session.pen_lift = Lift::Control;
    r.poll(10).unwrap();
    r.session.pen_lift = Lift::None;
    frame(&mut r, 20, &[(102, 127), (12, 0), (13, 127)]);
    assert_eq!(r.sink.0, [Move(Absolute, [0., 0.]), LeftDown]);
}

#[test]
fn holding_control_across_touches_only_moves_the_pointer() {
    let mut r = drawing(Absolute);
    r.session.pen_lift = Lift::from_keys(false, true);
    for ms in [10, 100, 200] {
        frame(
            &mut r,
            ms,
            &[(102, 127), (12, 54), (13, 68), (14, 127), (102, 0)],
        );
    }
    assert_eq!(r.sink.0.len(), 3);
    assert!(r.sink.0.iter().all(|a| matches!(a, Move(..))));
    assert_eq!(r.session.strokes, 0);
}

#[test]
fn a_lost_lift_cannot_repress_left_on_shift_release() {
    let mut r = drawing(Relative);
    frame(&mut r, 10, &[(102, 127), (12, 20), (13, 30)]);
    r.session.pen_lift = Lift::Shift;
    r.poll(20).unwrap();
    r.poll(1400).unwrap();
    r.session.pen_lift = Lift::None;
    r.poll(1410).unwrap();
    assert!(r.session.pad.interrupted);
    frame(&mut r, 1420, &[(12, 61), (13, 40)]);
    assert_eq!(r.sink.0, [LeftDown, LeftUp]);
    r.session.reset();
    assert_eq!(r.session.pen_lift, Lift::None);
    assert!(!r.session.pad.move_only());
}

#[test]
fn modifiers_in_normal_mouse_mode_cannot_change_clicks_or_press_left() {
    let mut r = Rig::new(Config::default());
    r.session.pen_lift = Lift::Control;
    frame(
        &mut r,
        10,
        &[(102, 127), (12, 0), (13, 47), (12, 127), (14, 1), (102, 0)],
    );
    assert_eq!(
        r.sink.0,
        [Move(Relative, [1., 0.]), Action::Click(Click::Left)]
    );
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
