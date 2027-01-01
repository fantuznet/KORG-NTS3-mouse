use super::*;
use crate::{App, Tool, pad::Mode};

fn cc(n: u8, value: u8) -> Message {
    Message::parse(&[0xb0, n, value]).unwrap()
}

fn route(
    g: &mut Gestures,
    t: Instant,
    controls: &[(u8, u8)],
    live: bool,
) -> (Decision, Vec<Packet>) {
    let mut v: Vec<_> = controls.iter().map(|&(n, x)| (t, cc(n, x))).collect();
    let r = g.route(t, 1, live, &mut v).unwrap();
    if r != Decision::Pass {
        v.clear();
    }
    (r, v)
}

fn cycle(g: &mut Gestures, t: Instant, n: u8) -> Decision {
    route(g, t, &[(102, 127), (n, 127), (102, 0), (n, 0)], false).0
}

fn verified() -> Gestures {
    let mut g = Gestures::default();
    let t = Instant::now();
    for _ in 0..2 {
        for n in [105, 109, 113, 117] {
            cycle(&mut g, t, n);
        }
    }
    assert!(g.enable());
    g
}

fn captured(name: &str, mut t: Instant) -> Vec<Packet> {
    let mut prev = None;
    let mut events = vec![];
    for line in include_str!("../../tests/fixtures/gestures.csv")
        .lines()
        .skip(1)
    {
        let mut fields = line.split(',');
        if fields.next() != Some(name) {
            continue;
        }
        let f: Vec<u64> = fields.map(|n| n.parse().unwrap()).collect();
        let [window, ms, ch, n, value] = f[..] else {
            panic!("Bad capture")
        };
        let gap = match prev {
            None => 1,
            Some((w, last)) if w == window => ms - last,
            // Recording paused between the two halves of FX4. Keep the
            // actual order, with a synthetic one-second inter-window gap.
            _ => 1000,
        };
        t += Duration::from_millis(gap);
        prev = Some((window, ms));
        events.push((
            t,
            Message::parse(&[0xaf + ch as u8, n as u8, value as u8]).unwrap(),
        ));
    }
    assert!(!events.is_empty());
    events
}

#[test]
fn physical_capture_verifies_each_shortcut_and_switches_only_in_preview() {
    for batch_ms in [0, 20, 100] {
        let mut app = App::new(Some(Default::default()));
        app.select_tool(Tool::Draw);
        app.session.cfg.group = 2;
        let cfg = app.session.cfg;
        let mut now = Instant::now();
        app.begin_gestures(now);
        let names = ["FX1", "FX2", "FX3", "FX4", "PERFORM"];
        for pass in 1..=3 {
            for (i, key) in names.iter().enumerate() {
                let events = captured(key, now);
                let mut pos = 0;
                while pos < events.len() {
                    let start = events[pos].0;
                    let mut end = pos + 1;
                    while batch_ms > 0
                        && end < events.len()
                        && events[end].0.duration_since(start) <= Duration::from_millis(batch_ms)
                    {
                        end += 1;
                    }
                    now = events[end - 1].0;
                    let mut poll = events[pos..end].to_vec();
                    let blocked = app.handle_gestures(now, &mut poll).unwrap();
                    // The last fine Y precedes HOLD with the same millisecond
                    // timestamp. Only the actual message order is authoritative.
                    if pass < 3
                        || (*key == "PERFORM" && events[..end].iter().any(|v| v.1 == cc(103, 127)))
                    {
                        assert!(blocked, "{key} pass {pass} range {pos}..{end}");
                    }
                    if !blocked && app.tool != Tool::Midi {
                        let _ = app.session.batch(now, poll).unwrap();
                        // USB traffic can pause for seconds. In the running
                        // UI the pair timer still fires between callbacks.
                        if let Some(delay) = app.session.flush_delay(now)
                            && events.get(end).is_none_or(|next| now + delay < next.0)
                        {
                            app.session.batch(now + delay, []).unwrap();
                        }
                    }
                    assert!(app.desktop.is_none() && app.router.sent().is_none() && !app.can_arm());
                    if blocked {
                        assert!(app.session.strokes == 0 && app.session.clicks == [0; 2]);
                    }
                    pos = end;
                }
                let p = app.physical.as_ref().unwrap();
                let g = p.gestures.as_ref().unwrap();
                assert!(g.clear(), "{key} pass {pass}");
                assert_eq!(g.progress(i), pass.min(2));
                if pass < 3 {
                    assert!(app.neutral() && !g.enabled());
                } else {
                    assert_eq!(p.slot, (i < 4).then_some(i));
                    assert_eq!(
                        app.tool,
                        [
                            Tool::Mouse,
                            Tool::Mouse,
                            Tool::Draw,
                            Tool::Midi,
                            Tool::Mouse
                        ][i]
                    );
                    assert_eq!(
                        app.session.cfg.mode,
                        if matches!(i, 1 | 2) {
                            Mode::Absolute
                        } else {
                            Mode::Relative
                        }
                    );
                }
            }
            if pass == 1 {
                app.enable_gestures(now);
                assert!(
                    !app.physical
                        .as_ref()
                        .unwrap()
                        .gestures
                        .as_ref()
                        .unwrap()
                        .enabled()
                );
            }
            if pass == 2 {
                app.enable_gestures(now);
                assert!(app.neutral());
            }
        }
        app.end_physical();
        assert_eq!(app.session.cfg, cfg);
        assert_eq!(app.tool, Tool::Draw);
        app.begin_gestures(now);
        let g = app.physical.as_ref().unwrap().gestures.as_ref().unwrap();
        assert_eq!(g.passes, [0; 5]);
        assert!(!g.enabled());
    }
}

#[test]
fn windows_v012_perform_parks_midi_until_the_reset_swipe_lifts() {
    let mut app = App::new(Some(Default::default()));
    let start = Instant::now();
    app.begin_gestures(start);
    // Only the four FX shortcuts were verified. PERFORM is still a stop.
    app.physical.as_mut().unwrap().gestures = Some(verified());
    let enter_midi = |app: &mut App, t| {
        let mut poll = [cc(102, 127), cc(117, 127), cc(102, 0), cc(117, 0)]
            .map(|msg| (t, msg))
            .to_vec();
        assert!(app.handle_gestures(t, &mut poll).unwrap());
        assert_eq!(app.tool, Tool::Midi);
        assert!(app.keys_clear() && app.router.sent().is_none());
    };
    enter_midi(&mut app, start + Duration::from_millis(1));

    let trace = include_str!("../../tests/fixtures/windows-v012/perform.csv");
    let mut parked = false;
    let mut reset_motion = false;
    let mut now = start;
    for (ms, raw) in crate::reliability::capture_rows(trace) {
        now = start + Duration::from_millis(ms + 2);
        let msg = Message::parse(&raw).unwrap();
        parked |= msg == cc(103, 127);
        let blocked = app.handle_gestures(now, &mut vec![(now, msg)]).unwrap();
        assert_eq!(blocked, parked, "at {ms} ms");
        assert_eq!(app.neutral(), parked);
        let g = app.physical.as_ref().unwrap().gestures.as_ref().unwrap();
        assert_eq!(g.clear(), msg == cc(102, 0));
        if raw[1] == 103 {
            assert_eq!(g.active(4), raw[2] == 127);
        }
        reset_motion |= parked && !g.active(4) && matches!(raw[1], 12 | 13);
    }
    assert!(reset_motion);
    let g = app.physical.as_ref().unwrap().gestures.as_ref().unwrap();
    assert!(g.clear() && g.enabled());
    assert_eq!(g.passes, [2, 2, 2, 2, 0]);
    enter_midi(&mut app, now + Duration::from_millis(1));
}

#[test]
fn hold_clears_live_output_and_consumes_delayed_reset_without_fresh_touch() {
    let mut g = verified();
    let t = Instant::now();
    assert_eq!(
        route(&mut g, t, &[(102, 127), (12, 30), (13, 60)], true)
            .1
            .len(),
        3
    );
    assert_eq!(
        route(&mut g, t, &[(14, 3), (103, 127), (12, 75)], true).0,
        Decision::Park
    );
    assert!(!g.clear());
    assert_eq!(route(&mut g, t, &[(103, 0)], false).0, Decision::Consume);
    assert!(g.status().contains("swipe"));
    let t = t + Duration::from_secs(65);
    assert_eq!(
        route(&mut g, t, &[(12, 0), (13, 127), (14, 40)], false).0,
        Decision::Consume
    );
    assert!(!g.clear());
    assert_eq!(
        route(&mut g, t, &[(102, 0), (14, 100)], false).0,
        Decision::Consume
    );
    assert!(g.clear());
    assert_eq!(cycle(&mut g, t, 113), Decision::Select(2));
}

#[test]
fn duplicates_noise_inactive_modules_and_overlaps_do_not_count() {
    let mut g = Gestures::default();
    let t = Instant::now();
    for q in [
        vec![(105, 127), (105, 0)],
        vec![
            (102, 127),
            (105, 126),
            (103, 1),
            (80, 127),
            (104, 127),
            (102, 0),
        ],
        vec![
            (102, 127),
            (105, 127),
            (109, 127),
            (102, 0),
            (109, 0),
            (105, 0),
        ],
        vec![
            (102, 127),
            (105, 127),
            (105, 0),
            (105, 127),
            (105, 0),
            (102, 0),
        ],
        vec![(110, 0), (102, 127), (109, 127), (109, 0), (102, 0)],
    ] {
        route(&mut g, t, &q, false);
        assert!(g.clear());
        assert_eq!(g.passes, [0; 5]);
    }
    route(
        &mut g,
        t,
        &[
            (102, 127),
            (105, 127),
            (105, 127),
            (102, 0),
            (105, 0),
            (105, 0),
        ],
        false,
    );
    assert_eq!(g.progress(0), 1);
    assert!(!g.enable());
    cycle(&mut g, t, 105);
    assert!(g.enable());
    assert_eq!(cycle(&mut g, t, 113), Decision::Park);
    assert_eq!(
        route(&mut g, t, &[(102, 127), (105, 127), (117, 127)], false).0,
        Decision::Park
    );
    assert!(!g.clear());
}

#[test]
fn wrong_channel_program_changes_and_stale_events_cannot_switch() {
    let mut g = verified();
    let t = Instant::now();
    let mut events = vec![
        (t, cc(102, 127)),
        (
            t,
            Message::Cc {
                ch: 2,
                cc: 105,
                value: 127,
            },
        ),
        (t, cc(102, 0)),
    ];
    assert_eq!(g.route(t, 1, false, &mut events).unwrap(), Decision::Pass);
    assert!(g.clear());
    assert!(
        g.route(t, 1, false, &mut vec![(t, Message::Program(1))])
            .is_err()
    );
    assert!(
        g.route(
            t + Duration::from_millis(251),
            1,
            false,
            &mut vec![(t, cc(102, 127))]
        )
        .is_err()
    );
    route(&mut g, t, &[(102, 127)], false);
    assert_eq!(
        route(&mut g, t + Duration::from_secs(12), &[(105, 127)], false).0,
        Decision::Park
    );
}

#[test]
fn corner_never_leaks_a_press_movement_depth_or_midi_touch_across_split_polls() {
    for order in [
        [(102, 127), (12, 15), (44, 100), (14, 1), (13, 112)],
        [(13, 127), (45, 100), (14, 1), (102, 127), (12, 0)],
        [(12, 3), (13, 120), (44, 10), (14, 127), (102, 127)],
    ] {
        for split in 1..=order.len() {
            let t = Instant::now();
            let mut g = verified();
            let mut result = Decision::Pass;
            for (idx, chunk) in order.chunks(split).enumerate() {
                let (decision, out) =
                    route(&mut g, t + Duration::from_millis(idx as u64), chunk, true);
                assert!(out.is_empty(), "{split} {chunk:?}");
                result = decision;
            }
            assert_eq!(result, Decision::Park);
            assert_eq!(
                route(&mut g, t + Duration::from_secs(1), &[(113, 127)], false).0,
                Decision::Select(2)
            );
            assert!(!g.clear());
        }
    }
}

#[test]
fn pre_touch_chatter_cannot_open_a_corner_contact_as_a_stroke() {
    let t = Instant::now();
    for events in [
        &[(12, 64), (12, 0), (13, 127), (102, 127)][..],
        &[(12, 64), (13, 42), (102, 127), (12, 0), (13, 127)],
        &[(102, 127), (12, 64), (12, 0), (13, 127)],
    ] {
        let mut g = verified();
        for (i, &e) in events.iter().enumerate() {
            let (decision, out) = route(&mut g, t, &[e], true);
            assert!(out.is_empty());
            assert_eq!(decision == Decision::Park, i == events.len() - 1);
        }
    }
}

#[test]
fn ordinary_pair_preserves_order_and_crossing_corner_mid_stroke_is_safe() {
    let t = Instant::now();
    for (x, y) in [(16, 112), (15, 111), (95, 63)] {
        let mut g = verified();
        let first = [(102, 127), (12, x), (44, 14)];
        let second = [(13, y), (45, 114)];
        assert!(route(&mut g, t, &first, true).1.is_empty());
        let (decision, out) = route(&mut g, t, &second, true);
        assert_eq!(decision, Decision::Pass);
        assert_eq!(
            out,
            first
                .into_iter()
                .chain(second)
                .map(|(n, v)| (t, cc(n, v)))
                .collect::<Vec<_>>()
        );
        let (decision, out) = route(&mut g, t, &[(12, 0), (13, 127), (102, 0)], true);
        assert_eq!((decision, out.len()), (Decision::Pass, 3));
        assert!(g.clear());
    }
}

#[test]
fn incomplete_pair_times_out_without_leaking_queued_input() {
    let mut g = verified();
    let t = Instant::now();
    assert!(
        route(&mut g, t, &[(102, 127), (12, 1), (14, 127)], true)
            .1
            .is_empty()
    );
    assert_eq!(g.deadline(t), Some(Duration::from_millis(40)));
    assert_eq!(
        route(&mut g, t + Duration::from_millis(40), &[], true).0,
        Decision::Park
    );
    assert!(!g.clear());
    assert!(g.deadline(t).is_none());
}
