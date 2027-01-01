//! Start at the same boundary as the midir callback. The output is an
//! in-memory recorder, even under a graphical test session.
use super::*;
use crate::input::{Capture, Inbox, Output};
use crate::pad::{Action, Click, Config, GROUPS, Message, Mode, StripMode};
use proptest::prelude::*;

mod draw;
mod landing;
mod relative;

#[test]
fn offer_only_observed_pad_groups_and_never_auto_switch() {
    for group in 0..GROUPS.len() {
        let cfg = Config {
            group,
            channel: 7,
            ..Config::default()
        };
        let mut r = Rig::new(cfg);
        let other = (group + 1) % GROUPS.len();
        let other_cfg = Config {
            group: other,
            ..cfg
        };
        for cc in [14, 80, 101, 103, 105, 106, 119] {
            r.receive(1, &[0xb0, cc, 64]);
        }
        r.poll(6).unwrap();
        assert_eq!(r.session.other_pad(), None);
        for (t, cc) in [
            other_cfg.touch(),
            other_cfg.base(),
            other_cfg.base() + 1,
            other_cfg.base() + 32,
            other_cfg.base() + 33,
        ]
        .into_iter()
        .enumerate()
        {
            r.receive(10 + t as u64, &[0xb0, cc, 127]);
        }
        r.poll(20).unwrap();
        assert_eq!(r.session.other_pad(), Some((other, 1)));
        assert_eq!(r.session.cfg, cfg);
        assert!(r.sink.0.is_empty());
        r.receive(25, &[0xb6, cfg.base(), 60]);
        r.receive(26, &[0xb0, other_cfg.base(), 60]);
        r.poll(30).unwrap();
        assert_eq!(r.session.other_pad(), None);
    }
}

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

pub(crate) fn capture_rows(csv: &str) -> impl Iterator<Item = (u64, [u8; 3])> + '_ {
    let mut lines = csv.lines();
    assert_eq!(lines.next(), Some("elapsed_ms,channel,cc,value"));
    let mut last = 0;
    lines.map(move |line| {
        let mut fields = line.split(',');
        let ms: u64 = fields.next().unwrap().parse().unwrap();
        let [ch, cc, value]: [u8; 3] =
            std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
        assert!(fields.next().is_none() && ms >= last, "{line}");
        assert!(
            (1..=16).contains(&ch) && cc <= 127 && value <= 127,
            "{line}"
        );
        last = ms;
        (ms, [0xb0 | (ch - 1), cc, value])
    })
}

// Compare the last X known 100 ms before lift with the last X before CC102
// goes low. Preserve wire order when X and lift share a timestamp.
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

#[test]
fn windows_v012_fx2_web_has_five_releases_without_the_fx1_rightward_pull() {
    let csv = include_str!("../tests/fixtures/windows-v012/fx2-web.csv");
    assert_eq!(capture_rows(csv).count(), 961);
    assert_eq!(
        lift_x(csv),
        [(67, 66), (96, 96), (62, 62), (32, 32), (64, 64)]
    );
}

fn replay(csv: &str, redraw_every: usize) -> Rig {
    let mut r = Rig::new(Config::default());
    let mut last = 0;
    for (i, (ms, raw)) in capture_rows(csv).enumerate() {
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

// Keep a single mapper across lifts. Advance a virtual clock so pairing and
// pen timeouts also run during gaps, without sleeping or opening a device.
pub(crate) fn replay_contacts(csv: &str, cfg: Config, frame_ms: u64) -> Vec<Vec<Action>> {
    replay_contacts_with_shift(csv, cfg, frame_ms, &[])
}

// Keyboard state is sampled when the app polls, separately from the MIDI
// queue. Shift intervals use the CSV clock, starting at zero.
pub(crate) fn replay_contacts_with_shift(
    csv: &str,
    cfg: Config,
    frame_ms: u64,
    shift: &[std::ops::Range<u64>],
) -> Vec<Vec<Action>> {
    assert!(frame_ms > 0);
    let mut rig = Rig::new(cfg);
    let poll = |rig: &mut Rig, ms: u64| {
        let held = shift.iter().any(|window| window.contains(&(ms - 1)));
        rig.session.pen_lift = pen::Lift::from_keys(held, false);
        rig.poll(ms).unwrap();
        if held {
            assert!(!rig.session.pad.drawing, "pen down during Shift at {ms} ms");
        }
    };
    let mut contacts = Vec::new();
    let mut next_poll = frame_ms;
    let mut landed = Some(rig.session.pointer);
    for (elapsed, raw) in capture_rows(csv) {
        let ms = elapsed + 1; // Session excludes events at or before activation.
        while next_poll < ms {
            poll(&mut rig, next_poll);
            if let Some(point) = landed {
                assert_eq!(rig.session.pointer, point);
                assert!(rig.sink.0.is_empty());
            }
            next_poll += frame_ms;
        }
        assert!(rig.receive(ms, &raw));
        if raw[1..] == [cfg.touch(), 127] {
            assert!(landed.take().is_some());
        } else if raw[1..] == [cfg.touch(), 0] {
            assert!(landed.is_none());
            assert!(!rig.session.pad.interrupted);
            poll(&mut rig, ms);
            assert!(rig.session.preview_ready() && !rig.session.pad.drawing);
            contacts.push(std::mem::take(&mut rig.sink.0));
            landed = Some(rig.session.pointer);
        }
    }
    poll(&mut rig, next_poll + 250);
    assert_eq!(landed, Some(rig.session.pointer));
    assert!(rig.sink.0.is_empty());
    assert_eq!(rig.session.clicks, [0; 2]);
    contacts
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

mod coordinate_input {
    use super::*;

    const STROKE: [(u64, u8, u8); 3] = [(20, 8, 10), (40, 40, 45), (60, 117, 116)];

    fn pair(r: &mut Rig, ms: u64, x: u8, y: u8) {
        r.receive(ms, &[0xb0, 12, x]);
        r.receive(ms, &[0xb0, 13, y]);
        r.poll(ms + 5).unwrap();
    }

    fn verified_preview() -> Rig {
        let mut r = Rig::new(Config::default());
        for (ms, x, y) in STROKE {
            pair(&mut r, ms, x, y);
        }
        let [x, y] = r.session.preview_pointer();
        assert!((x - 117. / 127.).abs() < 0.01 && (y - (1. - 116. / 127.)).abs() < 0.01);
        r.poll(300).unwrap();
        assert!(!r.session.xy_ready());
        r.poll(360).unwrap();
        assert!(r.session.xy_ready());
        assert_eq!(r.session.pointer, [0.5, 0.5]);
        assert!(r.sink.0.is_empty());
        r
    }

    #[test]
    fn partial_travel_or_a_spring_back_cannot_unlock_xy_control() {
        for points in [
            [(126, 52), (61, 25), (85, 49), (127, 89), (127, 53)],
            [(60, 26), (75, 41), (88, 59), (104, 77), (127, 89)],
            [(1, 2), (64, 65), (120, 121), (60, 61), (1, 2)],
            [(10, 5), (30, 35), (65, 70), (90, 95), (120, 52)],
        ] {
            for mode in [Mode::Relative, Mode::Absolute] {
                let mut r = Rig::new(Config {
                    mode,
                    ..Config::default()
                });
                for (i, (x, y)) in points.into_iter().enumerate() {
                    pair(&mut r, 20 + i as u64 * 20, x, y);
                }
                r.poll(400).unwrap();
                assert!(!r.session.xy_ready());
                assert!(r.session.xy.short_travel);
                assert!(r.sink.0.is_empty());
                assert!(r.session.xy.preview.is_some());
            }
        }
    }

    #[test]
    fn last_stroke_must_still_qualify_and_a_reverse_diagonal_can_recover() {
        let mut r = verified_preview();
        pair(&mut r, 410, 127, 52);
        r.poll(700).unwrap();
        assert!(!r.session.xy_ready() && r.session.xy.short_travel);
        pair(&mut r, 710, 120, 114);
        pair(&mut r, 730, 68, 52);
        pair(&mut r, 750, 24, 18);
        r.poll(1000).unwrap();
        assert!(r.session.xy_ready() && !r.session.xy.short_travel);
        assert!(r.sink.0.is_empty());
    }

    #[test]
    fn verified_coordinates_still_need_explicit_activation() {
        let mut r = verified_preview();
        pair(&mut r, 400, 10, 20);
        pair(&mut r, 420, 80, 40);
        assert_eq!(r.session.pointer, [0.5, 0.5]);
        assert!(r.sink.0.is_empty());
    }

    #[test]
    fn both_coarse_axes_must_vary_on_the_same_channel_in_one_stroke() {
        for (name, status, ys, spacing) in [
            ("fine only", 0xb0, [None; 3], 1),
            ("missing Y", 0xb0, [None; 3], 1),
            ("wrong channel", 0xb1, [Some(30), Some(45), Some(60)], 1),
            ("stationary Y", 0xb0, [Some(30); 3], 1),
            ("small range", 0xb0, [Some(30), Some(33), Some(37)], 1),
            ("two values", 0xb0, [Some(30), Some(45), Some(45)], 1),
            ("long gaps", 0xb0, [Some(30), Some(45), Some(60)], 40),
        ] {
            let mut r = Rig::new(Config::default());
            for ((ms, x, y), coarse_y) in STROKE.into_iter().zip(ys) {
                let at = ms * spacing;
                r.receive(at, &[0xf8]);
                r.receive(at, &[0xb0, 44, x]);
                r.receive(at, &[0xb0, 45, y]);
                if name != "fine only" {
                    r.receive(at, &[0xb0, 12, x]);
                }
                if let Some(v) = coarse_y {
                    r.receive(at, &[status, 13, v]);
                }
                r.poll(at + 5).unwrap();
            }
            r.poll(60 * spacing + 300).unwrap();
            assert!(!r.session.xy_ready(), "{name}");
            assert!(r.sink.0.is_empty());
        }
    }

    #[test]
    fn armed_coordinates_need_fresh_anchors_and_ignore_fine_jitter() {
        let mut r = verified_preview();
        r.session.arm_xy(r.base + Duration::from_millis(380));
        pair(&mut r, 400, 20, 30);
        assert!(r.sink.0.is_empty());
        pair(&mut r, 420, 40, 45);
        pair(&mut r, 440, 70, 60);
        let mut total = [0., 0.];
        for action in r.sink.0.drain(..) {
            let Action::Move(Mode::Relative, [dx, dy]) = action else {
                panic!("Unexpected output {action:?}");
            };
            total[0] += dx;
            total[1] += dy;
        }
        assert!(total[0] > 0. && total[1] < 0.);
        r.receive(460, &[0xb0, 44, 127]);
        r.receive(460, &[0xb0, 45, 127]);
        r.poll(465).unwrap();
        assert!(r.sink.0.is_empty());
        pair(&mut r, 1200, 5, 120);
        assert!(r.sink.0.is_empty());
    }

    #[test]
    fn resting_pair_after_pause_cannot_anchor_the_next_contact() {
        for mode in [Mode::Relative, Mode::Absolute] {
            let mut r = verified_preview();
            r.session.cfg.mode = mode;
            r.session.arm_xy(r.base + Duration::from_millis(380));
            pair(&mut r, 400, 40, 60);
            pair(&mut r, 700, 41, 59);
            pair(&mut r, 710, 40, 60);
            pair(&mut r, 720, 10, 100);
            assert!(r.sink.0.is_empty());
            pair(&mut r, 740, 25, 100);
            let [Action::Move(actual, [x, y])] = r.sink.0.as_slice() else {
                panic!("Expected only the new stroke, got {:?}", r.sink.0);
            };
            assert_eq!(*actual, mode);
            let expected = match mode {
                Mode::Relative => [15. / 127., 0.],
                Mode::Absolute => [25. / 127., 27. / 127.],
            };
            assert!((*x - expected[0]).abs() < 0.0001);
            assert!((*y - expected[1]).abs() < 0.0001);
        }
    }

    #[test]
    fn horizontal_stroke_after_pause_reacquires_unchanged_y_without_jumping() {
        let mut r = verified_preview();
        r.session.arm_xy(r.base + Duration::from_millis(380));
        pair(&mut r, 400, 40, 60);
        pair(&mut r, 700, 10, 60);
        assert!(r.sink.0.is_empty());
        pair(&mut r, 720, 25, 60);
        pair(&mut r, 740, 40, 60);
        assert_eq!(r.sink.0.len(), 2);
        for action in r.sink.0 {
            let Action::Move(Mode::Relative, [dx, dy]) = action else {
                panic!("Unexpected output {action:?}");
            };
            assert!((dx - 15. / 127.).abs() < 0.0001);
            assert_eq!(dy, 0.);
        }
    }

    #[test]
    fn absolute_stroke_accepts_stationary_x_first_but_never_a_stale_x() {
        let mut r = verified_preview();
        r.session.cfg.mode = Mode::Absolute;
        r.session.arm_xy(r.base + Duration::from_millis(380));
        pair(&mut r, 400, 40, 60);
        r.receive(700, &[0xb0, 12, 40]);
        r.poll(705).unwrap();
        // The isolated X must expire before Y-only activity.
        for (ms, y) in [(1000, 20), (1020, 40), (1040, 80)] {
            r.receive(ms, &[0xb0, 13, y]);
            r.poll(ms + 5).unwrap();
        }
        pair(&mut r, 1340, 40, 10);
        pair(&mut r, 1360, 41, 11);
        assert!(r.sink.0.is_empty());
        pair(&mut r, 1380, 40, 25);
        assert!(matches!(
            r.sink.0.as_slice(),
            [Action::Move(Mode::Absolute, [x, y])] if *x == 40. / 127. && *y == 102. / 127.
        ));
    }

    #[test]
    fn resting_chatter_preserves_proof_and_does_not_hide_a_new_spring_back() {
        let mut r = verified_preview();
        pair(&mut r, 400, 118, 115);
        assert!(r.session.xy_ready());
        r.poll(700).unwrap();
        assert!(r.session.xy_ready());
        // Starting at the preceding endpoint still counts as the true origin.
        pair(&mut r, 710, 117, 116);
        pair(&mut r, 730, 5, 10);
        pair(&mut r, 750, 70, 65);
        pair(&mut r, 770, 117, 116);
        r.poll(1070).unwrap();
        assert!(!r.session.xy_ready() && r.session.xy.short_travel);
        assert!(r.sink.0.is_empty());
    }

    #[test]
    fn touch_messages_preclude_coordinate_only_proof() {
        for touch in [0, 64, 127] {
            let mut r = Rig::new(Config::default());
            r.receive(1, &[0xb0, 102, touch]);
            for (ms, x, y) in STROKE {
                pair(&mut r, ms, x, y);
            }
            if touch == 127 {
                r.receive(80, &[0xb0, 102, 0]);
                r.poll(85).unwrap();
                assert!(r.session.preview_ready() && !r.sink.0.is_empty());
            }
            r.poll(380).unwrap();
            assert!(!r.session.xy_ready());
        }
    }

    #[test]
    fn real_touch_takes_over_live_xy_and_fine_noise_cannot_keep_it_moving() {
        let mut r = verified_preview();
        r.session.arm_xy(r.base + Duration::from_millis(380));
        pair(&mut r, 400, 20, 30);
        r.receive(430, &[0xb0, 102, 127]);
        pair(&mut r, 440, 20, 30);
        assert!(!r.session.xy.live);
        assert!(r.session.pad.down);
        assert!(r.sink.0.is_empty());
        r.receive(460, &[0xb0, 102, 0]);
        r.poll(470).unwrap();
        assert!(r.session.preview_ready());
        for (ms, x, y) in STROKE {
            pair(&mut r, ms + 500, x, y);
        }
        r.poll(880).unwrap();
        assert!(r.sink.0.is_empty() && !r.session.xy_ready());
    }

    #[test]
    fn coordinate_only_absolute_rearm_discards_preview_and_queued_data() {
        let mut r = verified_preview();
        r.session.cfg.mode = Mode::Absolute;
        r.receive(370, &[0xb0, 14, 10]);
        r.session.arm_xy(r.base + Duration::from_millis(380));
        pair(&mut r, 400, 30, 60);
        assert!(r.sink.0.is_empty());
        pair(&mut r, 430, 65, 90);
        assert!(
            matches!(r.sink.0.last(),Some(Action::Move(Mode::Absolute, [x,y]))
            if (*x-65./127.).abs()<0.001 && (*y-37./127.).abs()<0.001)
        );
        assert_eq!(r.session.clicks, [0; 2]);
        r.session.reset();
        assert!(!r.session.xy.live && !r.session.xy_ready());
    }
}
