use super::*;

#[derive(Default)]
struct Recorder {
    writes: Vec<[u8; 3]>,
    fail_next: bool,
}

impl Sink for &mut Recorder {
    fn write(&mut self, msg: &[u8; 3]) -> Result<()> {
        self.writes.push(*msg);
        ensure!(
            !std::mem::take(&mut self.fail_next),
            "Simulated send failure"
        );
        Ok(())
    }
}

fn cc(ch: u8, cc: u8, value: u8) -> Message {
    Message::Cc { ch, cc, value }
}

fn mapping() -> Mapping {
    Mapping {
        channel: 16,
        targets: [Some(4), None, Some(11), Some(80)],
    }
}

#[test]
fn windows_v012_fx4_matches_the_independent_loopback_receiver() {
    use crate::reliability::capture_rows;

    let input = include_str!("../../tests/fixtures/windows-v012/fx4-input.csv");
    let received = include_str!("../../tests/fixtures/windows-v012/fx4-received.csv");
    let start = Instant::now();
    let mut log = Recorder::default();
    let mut active = Active::new(&mut log, Config::default(), Mapping::default(), start);

    // Keep even the fine CCs and timestamp ties. Arm just before the first touch.
    let mut controls = 0;
    for (ms, bytes) in capture_rows(input) {
        let at = start + Duration::from_millis(ms + 1);
        active.send(at, Message::parse(&bytes).unwrap()).unwrap();
        controls += 1;
    }
    assert_eq!(controls, 1_210);
    assert_eq!(active.sent, 452);
    assert!(!active.touched);
    drop(active); // Stopping after a lift must not add another release.

    // The receiver has its own clock. Compare every message in arrival order.
    assert_eq!(log.writes.len(), 452);
    let mut expected = capture_rows(received).map(|(_, bytes)| bytes);
    for (i, actual) in log.writes.iter().enumerate() {
        assert_eq!(Some(*actual), expected.next(), "receiver message {}", i + 1);
    }
    assert_eq!(expected.next(), None);
    let touches: Vec<_> = log
        .writes
        .iter()
        .filter(|msg| msg[1] == 102)
        .map(|msg| msg[2])
        .collect();
    assert_eq!(touches, [127, 0, 127, 0, 127, 0, 127, 0]);
}

#[test]
fn only_selected_controls_received_after_start_reach_the_sink() {
    let before = Instant::now();
    let start = before + Duration::from_millis(1);
    let later = start + Duration::from_millis(1);
    let source = Config {
        channel: 3,
        group: 2,
        ..Config::default()
    };
    let mut log = Recorder::default();
    let mut active = Active::new(&mut log, source, mapping(), start);
    active.send(before, cc(3, 20, 9)).unwrap();
    active.send(start, cc(3, 108, 127)).unwrap();
    for msg in [
        Message::Program(3),
        cc(2, 20, 5), // another channel
        cc(3, 12, 6), // another FX group
        cc(3, 52, 7), // fine X
        cc(3, 21, 8), // unassigned Y
        cc(3, 108, 127),
        cc(3, 20, 99),
        cc(3, 22, 42),
        cc(3, 108, 0),
    ] {
        active.send(later, msg).unwrap();
    }
    assert_eq!(active.sent, 4);
    drop(active);
    assert_eq!(
        log.writes,
        [
            [0xbf, 80, 127],
            [0xbf, 4, 99],
            [0xbf, 11, 42],
            [0xbf, 80, 0]
        ]
    );
}

#[test]
fn stopping_while_touched_sends_one_mapped_release() {
    let start = Instant::now();
    let mut log = Recorder::default();
    let mut active = Active::new(&mut log, Config::default(), mapping(), start);
    for ms in [1, 2] {
        active
            .send(start + Duration::from_millis(ms), cc(1, 102, 127))
            .unwrap();
    }
    drop(active);
    assert_eq!(
        log.writes,
        [[0xbf, 80, 127], [0xbf, 80, 127], [0xbf, 80, 0]]
    );
}

#[test]
fn failed_touch_messages_still_attempt_a_neutral_on_cleanup() {
    let start = Instant::now();
    let at = start + Duration::from_millis(1);
    for value in [127, 0] {
        let mut log = Recorder::default();
        let mut active = Active::new(&mut log, Config::default(), mapping(), start);
        if value == 0 {
            active.send(at, cc(1, 102, 127)).unwrap();
        }
        active.sink.fail_next = true;
        assert!(active.send(at, cc(1, 102, value)).is_err());
        assert_eq!(active.sent, u64::from(value == 0));
        drop(active);
        assert_eq!(log.writes.len(), if value == 0 { 3 } else { 2 });
        assert_eq!(log.writes.last(), Some(&[0xbf, 80, 0]));
    }
}

#[test]
fn rate_limit_counts_only_routed_packets_and_resets_every_hundred_ms() {
    let start = Instant::now();
    let mut log = Recorder::default();
    let mut active = Active::new(&mut log, Config::default(), mapping(), start);
    for ms in [1, 100] {
        let at = start + Duration::from_millis(ms);
        for _ in 0..96 {
            active.send(at, cc(1, 44, 0)).unwrap();
            active.send(at, cc(1, 12, 50)).unwrap();
        }
    }
    assert!(
        active
            .send(start + Duration::from_millis(199), cc(1, 12, 51))
            .is_err()
    );
    assert_eq!(active.sent, 192);
    drop(active);
    assert_eq!(log.writes, vec![[0xbf, 4, 50]; 192]);
}

#[test]
fn monitoring_a_stroke_updates_values_without_mouse_or_drawing_actions() {
    let start = Instant::now();
    let (_capture, inbox) = crate::input::channel(start);
    let at = start + Duration::from_millis(20);
    for draw in [false, true] {
        let mut router = Router::default();
        let mut session = Session::new(
            Config {
                draw,
                ..Config::default()
            },
            start,
        );
        let packets = vec![
            (start, cc(1, 12, 127)),
            (at, Message::Program(1)),
            (at, cc(1, 102, 127)),
            (at, cc(1, 12, 10)),
            (at, cc(1, 13, 20)),
            (at, cc(1, 12, 90)),
            (at, cc(1, 14, 110)),
            (at, cc(2, 12, 30)),
            (at, cc(1, 16, 40)),
        ];
        router.receive(&mut session, at, packets, &inbox).unwrap();
        assert_eq!(router.sent(), None);
        assert_eq!(router.values, [Some(90), Some(20), Some(110), Some(127)]);
        assert_eq!(session.monitor.len(), 7);
        assert!(!session.pad.down && !session.pad.drawing);
        assert_eq!(session.flush_delay(at), None);
        router
            .receive(&mut session, at, vec![(at, cc(1, 102, 0))], &inbox)
            .unwrap();
        assert_eq!(router.values[3], Some(0));
        assert_eq!(session.pointer, [0.5; 2]);
        assert_eq!(session.clicks, [0; 2]);
        assert_eq!(session.strokes, 0);
        assert!(session.trail.is_empty());
        assert!(!session.preview_ready() && !session.xy_ready());
        router.stop();
        assert_eq!(router.values, [None; 4]);
    }
}

#[test]
fn stale_packet_rejects_the_entire_batch_before_monitoring() {
    let start = Instant::now();
    let (_capture, inbox) = crate::input::channel(start);
    let now = start + Duration::from_millis(300);
    let mut session = Session::new(Config::default(), start);
    let mut router = Router::default();
    let packets = vec![
        (now, cc(1, 102, 127)),
        (start + Duration::from_millis(49), cc(1, 14, 42)),
    ];
    assert!(router.receive(&mut session, now, packets, &inbox).is_err());
    assert!(session.monitor.is_empty());
    assert_eq!(router.values, [None; 4]);
}

#[test]
fn disconnect_during_a_write_suppresses_following_controls_but_still_releases() {
    struct Disconnect<'a> {
        listener: Option<crate::input::Capture>,
        writes: &'a mut Vec<[u8; 3]>,
    }
    impl Sink for Disconnect<'_> {
        fn write(&mut self, msg: &[u8; 3]) -> Result<()> {
            self.writes.push(*msg);
            drop(self.listener.take());
            Ok(())
        }
    }
    let start = Instant::now();
    let at = start + Duration::from_millis(1);
    let (capture, inbox) = crate::input::channel(start);
    let mut writes = vec![];
    let sink = Disconnect {
        listener: Some(capture),
        writes: &mut writes,
    };
    let mut active = Active::new(sink, Config::default(), mapping(), start);
    active.forward(&inbox, at, at, cc(1, 102, 127)).unwrap();
    let e = active.forward(&inbox, at, at, cc(1, 12, 34)).unwrap_err();
    assert!(e.to_string().contains("closed"));
    drop(active);
    assert_eq!(writes, [[0xbf, 80, 127], [0xbf, 80, 0]]);
}

#[test]
fn delayed_forwarding_checks_packet_age_again() {
    let start = Instant::now();
    let at = start + Duration::from_millis(1);
    let (_capture, inbox) = crate::input::channel(start);
    let mut log = Recorder::default();
    let mut active = Active::new(&mut log, Config::default(), mapping(), start);
    let late = at + Duration::from_millis(251);
    assert!(active.forward(&inbox, late, at, cc(1, 12, 91)).is_err());
    drop(active);
    assert!(log.writes.is_empty());
}
