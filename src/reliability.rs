//! Start at the same boundary as the midir callback. The output is an
//! in-memory recorder, even under a graphical test session.
use super::*;
use crate::input::{Capture, Inbox, Output};
use crate::pad::{Action, Click, Config, GROUPS, Message, Mode, StripMode};
use proptest::prelude::*;

#[derive(Default)]
struct Recorder(Vec<Action>);
impl Output for Recorder {
    fn send(&mut self, a: Action) -> Result<()> {
        self.0.push(a);
        Ok(())
    }
}

struct Rig {
    base: Instant,
    src: Capture,
    input: Inbox,
    session: Session,
    sink: Recorder,
}

impl Rig {
    fn new(cfg: Config) -> Self {
        let base = Instant::now();
        let (src, input) = input::channel(base);
        Self {
            base,
            src,
            input,
            session: Session::new(cfg, base),
            sink: Recorder::default(),
        }
    }

    fn receive(&self, ms: u64, raw: &[u8]) -> bool {
        self.src.receive(self.base + Duration::from_millis(ms), raw)
    }

    fn poll(&mut self, ms: u64) -> Result<()> {
        self.input.pump(
            &mut self.session,
            self.base + Duration::from_millis(ms),
            Some(&mut self.sink),
        )
    }
}

#[test]
fn absolute_fine_pair_waits_four_ms_and_moves_once_without_more_packets() {
    let mut r = Rig::new(Config {
        mode: Mode::Absolute,
        ..Config::default()
    });
    for (ms, cc, v) in [
        (1, 102, 127),
        (1, 12, 127),
        (1, 13, 0),
        (2, 44, 127),
        (3, 45, 0),
    ] {
        r.receive(ms, &[0xb0, cc, v]);
        r.poll(ms).unwrap();
    }
    assert!(r.sink.0.is_empty());
    assert_eq!(
        r.session.flush_delay(r.base + Duration::from_millis(4)),
        Some(Duration::from_millis(1))
    );
    r.poll(5).unwrap();
    r.poll(12).unwrap();
    assert_eq!(r.sink.0, [Action::Move(Mode::Absolute, [1., 1.])]);
}

#[test]
fn an_expired_pending_coordinate_cannot_jump_after_a_pause() {
    let mut r = Rig::new(Config {
        mode: Mode::Absolute,
        ..Default::default()
    });
    for (cc, v) in [(102, 127), (12, 44), (13, 111)] {
        r.receive(1, &[0xb0, cc, v]);
    }
    r.poll(1).unwrap();
    assert!(r.poll(252).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn disconnected_port_cannot_feed_reused_group_or_channel() {
    let mut r = Rig::new(Config::default());
    r.receive(1, &[0xb0, 102, 127]);
    r.receive(1, &[0xb0, 12, 127]);
    r.poll(2).unwrap();
    let (new_src, new_input) = input::channel(r.base);
    r.receive(3, &[0xb0, 14, 0]);
    r.input = new_input;
    r.src = new_src;
    r.session = Session::new(Config::default(), r.base + Duration::from_millis(4));
    for (cc, v) in [(13, 2), (12, 64), (102, 0)] {
        r.receive(6, &[0xb0, cc, v]);
    }
    r.poll(7).unwrap();
    assert!(!r.session.preview_ready());
    assert!(r.sink.0.is_empty());
}

fn replay(csv: &str, redraw_every: usize) -> Rig {
    let mut r = Rig::new(Config::default());
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("elapsed_ms,channel,cc,value"));
    let mut last = 0;
    for (i, line) in lines.enumerate() {
        let columns: Vec<_> = line.split(',').collect();
        assert_eq!(columns.len(), 4);
        let ms = columns[0].parse::<u64>().unwrap();
        assert!(ms >= last);
        let ch = columns[1].parse::<u8>().unwrap();
        assert!((1..=16).contains(&ch));
        let raw = [
            0xb0 | (ch - 1),
            columns[2].parse().unwrap(),
            columns[3].parse().unwrap(),
        ];
        if ms - last > 100 {
            r.poll(last + 5).unwrap();
        }
        assert!(r.receive(ms, &raw));
        if (i + 1) % redraw_every == 0 {
            r.poll(ms).unwrap();
        }
        last = ms;
    }
    r.poll(last + 5).unwrap();
    r
}

#[test]
fn performance_fixture_is_independent_of_redraw_batching() {
    let csv = include_str!("../tests/fixtures/xy-depth.csv").replace("\r\n", "\n");
    for batch in 1..=32 {
        let r = replay(&csv, batch);
        assert_eq!(
            r.sink.0,
            [
                Action::Move(Mode::Relative, [1., -1.]),
                Action::Click(Click::Left),
                Action::Click(Click::Right)
            ]
        );
        assert_eq!(r.session.trace_csv(), csv);
        assert!(r.session.preview_ready());
    }
}

#[test]
fn unrelated_and_incomplete_fixture_never_moves_or_arms() {
    let r = replay(include_str!("../tests/fixtures/incomplete.csv"), 1);
    assert!(r.sink.0.is_empty());
    assert!(!r.session.preview_ready());
}

#[test]
fn ten_thousand_strokes_have_no_residual_drift_or_extra_clicks() {
    let mut r = Rig::new(Config::default());
    for pass in 0..10_000 {
        let at = 1 + pass * 300;
        for (cc, v) in [
            (102, 127),
            (12, 0),
            (13, 0),
            (12, 127),
            (102, 0),
            (14, 127),
            (46, 127),
        ] {
            r.receive(at, &[0xb0, cc, v]);
        }
        r.poll(at).unwrap();
        assert_eq!(
            r.sink.0,
            [
                Action::Move(Mode::Relative, [1., 0.]),
                Action::Click(Click::Right)
            ]
        );
        r.sink.0.clear();
    }
    assert_eq!(r.session.monitor.len(), 32);
    assert_eq!(r.session.clicks, [0, 10_000]);
}

#[test]
fn one_touch_split_across_redraws_is_not_a_swipe() {
    let mut r = Rig::new(Config::default());
    for (ms, cc, v) in [
        (1, 102, 127),
        (1, 12, 0),
        (1, 13, 127),
        (2, 44, 127),
        (3, 45, 0),
        (6, 102, 0),
    ] {
        r.receive(ms, &[0xb0, cc, v]);
        r.poll(ms).unwrap();
    }
    assert!(r.session.preview_ready());
    assert_eq!(r.sink.0, []);
}

#[test]
fn all_intermediate_touch_values_are_inert() {
    for v in 1..127 {
        let mut r = Rig::new(Config {
            mode: Mode::Absolute,
            ..Default::default()
        });
        for (cc, val) in [(102, v), (12, 60), (13, 60), (102, 0)] {
            r.receive(2, &[0xb0, cc, val]);
        }
        r.poll(8).unwrap();
        assert!(!r.session.preview_ready());
        assert!(r.sink.0.is_empty());
    }
}

#[test]
fn optional_sensing_does_not_require_a_heartbeat_from_silent_devices() {
    let mut r = Rig::new(Config::default());
    r.poll(4000).unwrap();
    assert!(!r.receive(4100, &[0xfe]));
    r.poll(5000).unwrap();
    assert!(r.poll(5001).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn no_recovery_by_late_click_between_polls() {
    let mut r = Rig::new(Config::default());
    r.receive(1, &[0xfe]);
    r.receive(910, &[0xb0, 14, 127]);
    r.receive(911, &[0xfe]);
    assert!(r.poll(912).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn clock_flood_keeps_the_link_alive_without_using_queue_slots() {
    let mut r = Rig::new(Config::default());
    r.receive(1, &[0xfe]);
    for i in 2..50_000 {
        assert!(!r.receive(i, &[0xf8]));
    }
    assert!(r.receive(50_000, &[0xb0, 14, 0]));
    r.poll(50_001).unwrap();
    assert_eq!(r.sink.0, [Action::Click(Click::Left)]);
    assert_eq!(r.session.monitor.len(), 1);
}

#[test]
fn closing_input_discards_pending_clicks_and_reopening_has_no_old_gesture() {
    let mut r = Rig::new(Config::default());
    r.receive(1, &[0xb0, 14, 127]);
    drop(r.src);
    assert!(
        r.input
            .pump(
                &mut r.session,
                r.base + Duration::from_millis(2),
                Some(&mut r.sink)
            )
            .is_err()
    );
    assert!(r.sink.0.is_empty());
    let mut new = Rig::new(Config::default());
    new.poll(1).unwrap();
    assert!(new.sink.0.is_empty());
    assert!(!new.session.preview_ready());
}

#[test]
fn overflow_stops_the_whole_batch_including_earlier_clicks() {
    let mut r = Rig::new(Config::default());
    r.receive(1, &[0xb0, 14, 0]);
    for _ in 0..512 {
        r.receive(2, &[0xb0, 12, 3]);
    }
    assert!(r.poll(4).is_err());
    assert!(r.poll(5).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn program_change_in_the_same_batch_suppresses_the_pending_click() {
    let mut r = Rig::new(Config::default());
    r.receive(3, &[0xb0, 14, 127]);
    r.receive(3, &[0xc0, 3]);
    assert!(r.poll(4).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn preview_cannot_replay_previously_queued_actions_when_enabled() {
    let mut r = Rig::new(Config::default());
    r.receive(10, &[0xb0, 14, 0]);
    r.input
        .pump(&mut r.session, r.base + Duration::from_millis(10), None)
        .unwrap();
    assert_eq!(r.session.clicks, [1, 0]);
    r.receive(400, &[0xb0, 14, 127]);
    r.session = Session::new(r.session.cfg, r.base + Duration::from_millis(500));
    r.poll(510).unwrap();
    assert!(r.sink.0.is_empty());
    assert_eq!(r.session.clicks, [0, 0]);
}

#[test]
fn idle_expiry_precedes_new_input() {
    let mut r = Rig::new(Config::default());
    r.receive(300_000, &[0xb0, 14, 0]);
    assert!(r.poll(300_000).is_err());
    assert!(r.sink.0.is_empty());
}

#[test]
fn output_failure_aborts_remaining_actions() {
    #[derive(Default)]
    struct Broken(u32);
    impl Output for Broken {
        fn send(&mut self, _: Action) -> Result<()> {
            self.0 += 1;
            anyhow::bail!("simulated output failure")
        }
    }
    let mut r = Rig::new(Config::default());
    let mut broken = Broken::default();
    r.receive(1, &[0xb0, 14, 0]);
    r.receive(205, &[0xb0, 14, 127]);
    let result = r.input.pump(
        &mut r.session,
        r.base + Duration::from_millis(209),
        Some(&mut broken),
    );
    assert!(result.is_err());
    assert_eq!(broken.0, 1);
    r.poll(212).unwrap();
    assert!(r.sink.0.is_empty());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]
    #[test]
    fn arbitrary_packets_never_produce_invalid_midi(bytes in prop::collection::vec(any::<u8>(),0..=8)) {
        match Message::parse(&bytes) {
            Some(Message::Cc { ch,cc,value }) => {
                prop_assert!((1..=16).contains(&ch) && cc<128 && value<128);
                prop_assert_eq!(bytes,vec![0xb0 | (ch-1),cc,value]);
            }
            Some(Message::Program(ch))=>{
                prop_assert!((1..=16).contains(&ch));
                prop_assert_eq!(bytes.len(),2);
                prop_assert_eq!(bytes[0],0xc0 | (ch-1));
                prop_assert!(bytes[1]<128);
            }
            None=>{}
        }
    }

    #[test]
    fn moving_only_never_clicks(group in 0..GROUPS.len(),channel in 1u8..=16, data in prop::collection::vec((0u8..128,0u8..128),1..128)) {
        let cfg=Config{group,channel,strip:StripMode::Off,..Default::default()};
        let mut r=Rig::new(cfg);
        for (i,(cc,v)) in data.into_iter().enumerate() {
            let at=i as u64 + 1;
            r.receive(at, &[0xb0 | (channel-1),cc,v]);
            r.receive(at, &[0xb0 | (channel-1),cfg.base()+2,v]);
        }
        r.poll(150).unwrap();
        prop_assert!(r.sink.0.iter().all(|a|matches!(a,Action::Move(..))));
        prop_assert_eq!(r.session.clicks,[0,0]);
    }

    #[test]
    fn one_burst_any_group_cannot_repeat(channel in 1u8..=16,group in 0..GROUPS.len(),depths in prop::collection::vec(0u8..128,1..90)) {
        let cfg=Config{channel,group,..Default::default()};
        let mut r=Rig::new(cfg);
        for (i,v) in depths.into_iter().enumerate() {
            let ms=1+i as u64*2;
            r.receive(ms,&[0xb0 | (channel-1),cfg.base()+2,v]);
            r.receive(ms+1,&[0xb0 | (channel-1),cfg.base()+34,v]);
        }
        r.poll(190).unwrap();
        prop_assert!(r.sink.0.len()<=1);
    }
}
