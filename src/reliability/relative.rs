//! FX1 on Windows, v0.1.2. Compare the kit's coarse X reports with a
//! separate replay through the actual coarse/fine mapper, without a mouse.
use super::*;

const BEFORE: &str = include_str!("../../tests/fixtures/windows-v012/fx1-before-restart.csv");
const AFTER: &str = include_str!("../../tests/fixtures/windows-v012/fx1-after-restart.csv");
const WEB: &str = include_str!("../../tests/fixtures/windows-v012/fx1-web.csv");
const POLLS: [u64; 4] = [1, 8, 16, 33];

fn relative() -> Config {
    Config {
        speed: 0.5,
        strip: StripMode::Off,
        ..Config::default()
    }
}

// Compare the last X known 100 ms before lift with the last X before CC102
// goes low. Keep wire order: two final X reports share the lift timestamp.
fn lift_x(csv: &str) -> Vec<(u8, u8)> {
    let mut xs = Vec::new();
    let mut lifts = Vec::new();
    for (ms, [_, cc, value]) in capture_rows(csv) {
        match (cc, value) {
            (102, 127) => xs.clear(),
            (12, x) => xs.push((ms, x)),
            (102, 0) => {
                let &(_, start) = xs.iter().rfind(|(t, _)| t + 100 <= ms).unwrap();
                lifts.push((start, xs.last().unwrap().1));
            }
            _ => {}
        }
    }
    lifts
}

fn movement(action: &Action) -> [f32; 2] {
    let Action::Move(Mode::Relative, delta) = *action else {
        panic!("Unexpected FX1 output {action:?}");
    };
    delta
}

#[test]
fn windows_v012_fx1_rightward_pull_precedes_the_release() {
    assert_eq!(lift_x(BEFORE), [(21, 80), (28, 86), (20, 88)]);
    // The bad trajectory belongs to the input. Don't require a future
    // filter to reproduce it. replay_contacts checks silence after each lift.
    for ms in POLLS {
        let contacts = replay_contacts(BEFORE, relative(), ms);
        assert_eq!(contacts.len(), 3);
        for moves in contacts {
            assert!(!moves.is_empty());
            for action in &moves {
                movement(action);
            }
        }
    }
}

#[test]
fn windows_v012_fx1_stationary_retouches_do_not_bridge_the_pad_after_restart() {
    let lifts = lift_x(AFTER);
    assert_eq!(lifts.len(), 15);
    for trio @ [centre, left, right] in lifts.as_chunks::<3>().0 {
        assert!(left.0 < centre.0 && centre.0 < right.0);
        assert_eq!(left.0, left.1);
        assert!(trio.iter().all(|(x, end)| x.abs_diff(*end) <= 2));
    }
    for ms in POLLS {
        let contacts = replay_contacts(AFTER, relative(), ms);
        assert_eq!(contacts.len(), lifts.len());
        for action in contacts.iter().flatten() {
            let [dx, _] = movement(action);
            assert!(dx.abs() < 0.01, "jump of {dx} screen widths at {ms} ms");
        }
    }
}

#[test]
fn windows_v012_fx1_web_swipes_continue_from_the_previous_endpoint() {
    let lifts = lift_x(WEB);
    assert_eq!(lifts.len(), 13);
    assert!(lifts.iter().all(|(x, end)| x.abs_diff(*end) <= 2));
    for ms in POLLS {
        let contacts = replay_contacts(WEB, relative(), ms);
        assert_eq!(contacts.len(), lifts.len());
        // Even the full preview sweep stays below 3% of the display per
        // horizontal step. Reusing a previous contact's X would exceed it.
        for action in contacts.iter().flatten() {
            let [dx, _] = movement(action);
            assert!(dx.abs() < 0.03, "jump of {dx} screen widths at {ms} ms");
        }
        // Right, two upward contacts, left. These are replay deltas on a
        // 1920 x 1080 reference display, before OS and browser processing.
        let expected = [[432, -26], [-5, -12], [18, -68], [-467, 8]];
        for (moves, want) in contacts[9..].iter().zip(expected) {
            let [dx, dy] = moves
                .iter()
                .map(movement)
                .fold([0.0; 2], |[x, y], [dx, dy]| [x + dx, y + dy]);
            let pixels = [(dx * 1919.).round() as i32, (dy * 1079.).round() as i32];
            assert_eq!(pixels, want, "{ms} ms polls");
        }
    }
}
