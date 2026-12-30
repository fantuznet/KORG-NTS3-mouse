//! An explicit, read-only hardware check. Both mappers run in memory.
//! This module never opens a desktop controller or a MIDI output.
use crate::midi::{self, Connection};
use crate::pad::{Action, Click, Config, DEPTH_GAP_MS, Message, Mode, zone};
use crate::session::{Session, ensure_fresh};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(DEPTH_GAP_MS);

const TAPS: [Click; 4] = [Click::Left, Click::Right, Click::Left, Click::Right];

#[derive(Default)]
struct Burst {
    last: Option<Instant>,
    button: Option<Click>,
    crossed: bool,
}

struct Check {
    relative: Session,
    absolute: Session,
    controls: usize,
    stroke: [f32; 2],
    first: Option<[f32; 2]>,
    last: [f32; 2],
    swipes: [bool; 2],
    burst: Burst,
    isolated: [u32; 2],
    sequence: usize,
    reversed: usize,
    crossed: usize,
}

impl Check {
    fn new(now: Instant) -> Self {
        Self {
            relative: Session::new(Config::default(), now),
            absolute: Session::new(
                Config {
                    mode: Mode::Absolute,
                    ..Config::default()
                },
                now,
            ),
            controls: 0,
            stroke: [0.; 2],
            first: None,
            last: [0.; 2],
            swipes: [false; 2],
            burst: Burst::default(),
            isolated: [0; 2],
            sequence: 0,
            reversed: 0,
            crossed: 0,
        }
    }

    // A continuous slide can generate a virtual click in Tap mode. Never
    // count it as evidence of an isolated press in either zone.
    fn settle(&mut self, now: Instant) {
        if self
            .burst
            .last
            .is_some_and(|t| now.saturating_duration_since(t) >= QUIET)
        {
            let burst = std::mem::take(&mut self.burst);
            if burst.crossed {
                self.crossed += 1;
                self.sequence = 0;
                self.reversed = 0;
            } else if let Some(button) = burst.button {
                self.isolated[usize::from(button == Click::Right)] += 1;
                for (count, observed) in [
                    (&mut self.sequence, button),
                    (
                        &mut self.reversed,
                        if button == Click::Right {
                            Click::Left
                        } else {
                            Click::Right
                        },
                    ),
                ] {
                    if TAPS.get(*count) == Some(&observed) {
                        *count += 1;
                    } else {
                        *count = usize::from(observed == TAPS[0]);
                    }
                }
            }
        }
    }

    fn update(&mut self, at: Instant, msg: Option<Message>) -> Result<()> {
        self.settle(at);
        let was_down = self.relative.pad.down;
        let events = msg.map(|m| (at, m));
        let mut click = None;
        for action in self.relative.batch(at, events)? {
            match action {
                Action::Move(_, [dx, dy]) => {
                    self.stroke[0] += dx;
                    self.stroke[1] += dy;
                }
                Action::Click(button) => click = Some(button),
                Action::LeftDown | Action::LeftUp => {
                    unreachable!("MIDI check runs in pointer mode")
                }
            }
        }
        for action in self.absolute.batch(at, events)? {
            if let Action::Move(_, xy) = action {
                self.first.get_or_insert(xy);
                self.last = xy;
            }
        }
        let cfg = self.relative.cfg;
        if let Some(Message::Cc { ch, cc, value }) = msg {
            self.controls += 1;
            if ch == cfg.channel && cc == cfg.base() + 2 {
                if self.burst.last.is_none() {
                    self.burst.button = click;
                }
                self.burst.crossed |= zone(value) != self.burst.button;
                self.burst.last = Some(at);
            } else if ch == cfg.channel && cc == cfg.base() + 34 && self.burst.last.is_some() {
                self.burst.last = Some(at);
            }
        }
        if was_down && !self.relative.pad.down {
            if let Some([x, y]) = self.first.take() {
                let [dx, dy] = self.stroke;
                // Require two distinct directed swipes with lift. A single
                // diagonal, retouch or stationary point cannot pass both.
                self.swipes[0] |= dx > 0.4 && dy.abs() < 0.25 && self.last[0] - x > 0.4;
                self.swipes[1] |= -dy > 0.4 && dx.abs() < 0.25 && y - self.last[1] > 0.4;
            }
            self.stroke = [0.; 2];
        }
        Ok(())
    }

    fn poll(&mut self, inbox: &crate::input::Inbox, now: Instant) -> Result<()> {
        for (at, msg) in inbox.drain(now)? {
            ensure_fresh(now, at)?;
            self.update(at, Some(msg))?;
        }
        self.update(now, None)
    }

    fn passed(&self) -> bool {
        self.swipes == [true, true]
            && self.relative.preview_ready()
            && self.absolute.preview_ready()
            && self.sequence == TAPS.len()
            && self.relative.clicks == self.absolute.clicks
            && self.burst.last.is_none()
    }
}

pub fn run(seconds: u64) -> Result<()> {
    ensure!(
        (2..=300).contains(&seconds),
        "Use a duration from 2 to 300 seconds."
    );
    let ports = midi::inputs()?;
    let index = midi::suggested(&ports).ok_or_else(|| {
        anyhow::anyhow!("No unambiguous NTS-3 input. Connect one kit and check MIDI access.")
    })?;
    let port = &ports[index];
    let start = Instant::now();
    let link = Connection::open(port, Default::default())?;
    println!(
        "Input: {} | Channel 1 | Total FX | {seconds} seconds",
        port.name
    );
    println!("Mouse output disabled. Swipe left to right, lift, then bottom to top and lift.");
    println!("Tap bottom, top, bottom, top on FX DEPTH. Leave half a second between taps.");
    let mut check = Check::new(start);
    let mut last_check = start;
    let mut reported_xy = false;
    let mut warned = false;
    let mut last_state = (check.swipes, check.isolated, check.sequence);
    while start.elapsed() < Duration::from_secs(seconds) {
        if last_check.elapsed() >= Duration::from_secs(1) {
            ensure!(
                midi::inputs()?.contains(port),
                "The MIDI input disappeared."
            );
            last_check = Instant::now();
        }
        check.poll(&link.inbox, Instant::now())?;
        if !warned && check.relative.xy.short_travel {
            warned = true;
            println!(
                "Limited XY travel without CC102. Try opposite corners. If the point springs back, check HOLD and restart with the pad clear."
            );
        }
        if !reported_xy && check.relative.xy_ready() {
            reported_xy = true;
            println!("Full XY travel without CC102. This test still requires touch and release.");
        }
        let state = (check.swipes, check.isolated, check.sequence);
        if state != last_state {
            println!(
                "Rightward {} | Upward {} | Isolated low {} | Isolated high {} | Sequence {}/4",
                state.0[0], state.0[1], state.1[0], state.1[1], state.2
            );
            if check.reversed == TAPS.len() {
                println!(
                    "Detected high, low, high, low. If you started at the bottom, verify Swap clicks in preview."
                );
            }
            last_state = state;
        }
        if check.passed() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    println!(
        "Clock pulses {} | Control changes {} | Cross-zone bursts {}",
        link.inbox.clock_ticks(),
        check.controls,
        check.crossed
    );
    println!(
        "Virtual Tap clicks: left {}, right {}",
        check.relative.clicks[0], check.relative.clicks[1]
    );
    drop(link);
    ensure!(
        midi::inputs()?.contains(port),
        "The input was disconnected."
    );
    drop(Connection::open(port, Default::default())?);
    println!("Input released and reopened successfully.");
    ensure!(
        check.passed(),
        "Incomplete gesture test. Check channel 1, Total FX and separate taps."
    );
    println!("PASS: both axes and both click zones, relative and absolute preview.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(check: &mut Check, start: Instant, ms: u64, cc: u8, value: u8) {
        let msg = Message::Cc { ch: 1, cc, value };
        check
            .update(start + Duration::from_millis(ms), Some(msg))
            .unwrap();
    }

    #[test]
    fn two_directed_swipes_and_separate_taps_pass_only_after_quiet() {
        let start = Instant::now();
        let mut check = Check::new(start);
        for (at, control, value) in [
            (1, 102, 127),
            (1, 12, 0),
            (1, 44, 0),
            (1, 13, 59),
            (1, 45, 64),
            (23, 12, 127),
            (23, 44, 127),
            (44, 102, 0),
            (80, 102, 127),
            (80, 12, 63),
            (80, 44, 112),
            (80, 13, 0),
            (122, 13, 123),
            (122, 45, 64),
            (144, 102, 0),
            (300, 14, 15),
            (800, 14, 112),
            (1300, 14, 18),
            (1800, 14, 100),
            (1810, 46, 32),
        ] {
            cc(&mut check, start, at, control, value);
        }
        assert_eq!(check.swipes, [true, true]);
        assert!(!check.passed());
        check
            .update(start + Duration::from_millis(2010), None)
            .unwrap();
        assert_eq!(check.isolated, [2, 2]);
        assert!(check.passed());
    }

    #[test]
    fn a_sweep_is_not_an_isolated_tap_and_fine_values_alone_are_silent() {
        let start = Instant::now();
        let mut check = Check::new(start);
        for (ms, control, value) in [
            (1, 46, 64),
            (12, 46, 96),
            (500, 14, 5),
            (610, 14, 19),
            (730, 14, 59),
            (830, 14, 127),
            (1200, 14, 124),
            (1300, 14, 120),
        ] {
            cc(&mut check, start, ms, control, value);
        }
        check.update(start + Duration::from_secs(2), None).unwrap();
        assert_eq!(check.relative.clicks, [1, 1]);
        assert_eq!(check.isolated, [0, 1]);
        assert_eq!(check.crossed, 1);
        assert!(!check.passed());
    }

    #[test]
    fn one_diagonal_and_an_unreleased_touch_cannot_pass() {
        let start = Instant::now();
        let mut check = Check::new(start);
        for (at, control, value) in [
            (1, 102, 127),
            (1, 12, 0),
            (1, 13, 0),
            (40, 12, 127),
            (40, 13, 127),
            (55, 102, 0),
            (85, 102, 127),
            (85, 12, 0),
            (85, 13, 60),
            (124, 12, 127),
        ] {
            cc(&mut check, start, at, control, value);
        }
        assert_eq!(check.swipes, [false, false]);
        assert!(!check.passed());
    }

    #[test]
    fn out_of_order_clicks_cannot_pass_and_old_data_is_rejected() {
        let start = Instant::now();
        let mut check = Check::new(start);
        for (ms, value) in [(1, 0), (301, 10), (601, 124), (901, 120)] {
            cc(&mut check, start, ms, 14, value);
        }
        check
            .update(start + Duration::from_millis(1200), None)
            .unwrap();
        assert_eq!(check.isolated, [2, 2]);
        assert_eq!(check.sequence, 0);
        let (capture, inbox) = crate::input::channel(start);
        capture.receive(start + Duration::from_millis(1500), &[0xb0, 14, 0]);
        assert!(check.poll(&inbox, start + Duration::from_secs(2)).is_err());
        assert_eq!(check.relative.clicks, [2, 2]);
    }

    #[test]
    fn alternating_high_first_does_not_confirm_low_first() {
        let start = Instant::now();
        let mut check = Check::new(start);
        for (ms, value) in [(1, 120), (301, 10), (601, 124), (901, 3)] {
            cc(&mut check, start, ms, 14, value);
        }
        check
            .update(start + Duration::from_millis(1200), None)
            .unwrap();
        assert_eq!(check.isolated, [2, 2]);
        assert_eq!(check.reversed, 4);
        assert_ne!(check.sequence, 4);
    }

    #[test]
    fn clock_alone_proves_traffic_but_cannot_unlock_the_mouse() {
        let start = Instant::now();
        let (capture, inbox) = crate::input::channel(start);
        let mut check = Check::new(start);
        for i in 1..=1000 {
            assert!(!capture.receive(start + Duration::from_millis(i), &[0xf8]));
        }
        let now = start + Duration::from_secs(1);
        assert!(inbox.drain(now).unwrap().is_empty());
        check.update(now, None).unwrap();
        assert_eq!(inbox.clock_ticks(), 1000);
        assert!(!check.relative.preview_ready());
        assert!(!check.passed());
    }
}
