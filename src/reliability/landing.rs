use super::*;

fn frame(r: &mut Rig, ms: u64, controls: &[(u8, u8)]) {
    for &(cc, value) in controls {
        r.receive(ms, &[0xb0, cc, value]);
    }
    r.poll(ms + 5).unwrap();
}

fn assert_position(r: &Rig, expected: [f32; 2]) {
    for (actual, wanted) in r.session.pointer.into_iter().zip(expected) {
        assert!((actual - wanted).abs() < 1e-6, "{actual} != {wanted}");
    }
    assert_eq!(r.session.preview_pointer(), r.session.pointer);
}

fn stroke(mode: Mode) -> Rig {
    let mut r = Rig::new(Config {
        mode,
        ..Config::default()
    });
    frame(&mut r, 10, &[(102, 127), (12, 30), (13, 45)]);
    // Lift in the same frame as the last pair. This must flush the endpoint.
    frame(&mut r, 30, &[(12, 55), (13, 60), (102, 0)]);
    assert!(r.session.preview_ready());
    assert!(!r.session.xy_ready());
    r
}

fn assert_idle_holds_endpoint(r: &mut Rig) {
    let landed = r.session.pointer;
    r.sink.0.clear();
    for (ms, controls) in [
        (50, &[(45, 16)][..]),
        (70, &[(45, 112)]),
        (90, &[(12, 0), (13, 127)]),
        (110, &[(45, 127)]),
        (450, &[]),
    ] {
        frame(r, ms, controls);
        assert_position(r, landed);
        assert!(r.sink.0.is_empty());
    }
}

#[test]
fn relative_lift_holds_position_and_next_touch_only_reanchors() {
    let mut r = stroke(Mode::Relative);
    assert_eq!(r.sink.0.len(), 1);
    let landed = [0.5 + 25. / 127., 0.5 - 15. / 127.];
    assert_position(&r, landed);
    assert_idle_holds_endpoint(&mut r);
    frame(&mut r, 500, &[(102, 127), (12, 115), (13, 10)]);
    assert_position(&r, landed);
    assert!(r.sink.0.is_empty());
    frame(&mut r, 520, &[(12, 105), (13, 18), (102, 0)]);
    assert_eq!(r.sink.0.len(), 1);
    assert_position(&r, [landed[0] - 10. / 127., landed[1] - 8. / 127.]);
}

#[test]
fn absolute_lift_holds_position_until_next_touch() {
    let mut r = stroke(Mode::Absolute);
    assert_eq!(r.sink.0.len(), 2);
    assert_position(&r, [55. / 127., 1. - 60. / 127.]);
    assert_idle_holds_endpoint(&mut r);
    frame(&mut r, 500, &[(102, 127), (12, 115), (13, 10)]);
    assert_eq!(r.sink.0.len(), 1);
    assert_position(&r, [115. / 127., 1. - 10. / 127.]);
}
