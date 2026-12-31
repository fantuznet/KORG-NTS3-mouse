use crate::coordinates::Coordinates;
use crate::pad::{Action, Click, Config, Message, Mode, Pad};
use crate::pen::Lift;
use anyhow::{Result, bail, ensure};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_secs(300);
const MAX_AGE: Duration = Duration::from_millis(250);
// Give the two fine controllers a bounded opportunity to arrive. The
// deadline starts at the first complete XY and never extends on a stream.
const PAIR_WINDOW: Duration = Duration::from_millis(4);

pub fn ensure_fresh(now: Instant, at: Instant) -> Result<()> {
    ensure!(
        now.saturating_duration_since(at) <= MAX_AGE,
        "Delayed MIDI data. Reconnect to continue."
    );
    Ok(())
}

pub struct Session {
    pub xy: Coordinates,
    pub pad: Pad,
    pub pen_lift: Lift,
    pub cfg: Config,
    pub pointer: [f32; 2],
    pub clicks: [u32; 2],
    pub strokes: u32,
    pub trail: VecDeque<[f32; 2]>,
    tracing: bool,
    pub monitor: VecDeque<(u64, u8, u8, u8)>,
    pub last_used: Instant,
    since: Instant,
    pending_since: Option<Instant>,
    shift_released: Option<Instant>,
}

impl Session {
    pub fn new(cfg: Config, since: Instant) -> Self {
        Self {
            xy: Coordinates::default(),
            pad: Pad::default(),
            pen_lift: Lift::None,
            cfg,
            pointer: [0.5, 0.5],
            clicks: [0; 2],
            strokes: 0,
            trail: VecDeque::new(),
            tracing: false,
            monitor: VecDeque::with_capacity(32),
            last_used: since,
            since,
            pending_since: None,
            shift_released: None,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.cfg, Instant::now());
    }

    pub fn preview_ready(&self) -> bool {
        self.pad.seen_stroke && !self.pad.down
    }

    pub fn xy_ready(&self) -> bool {
        !self.cfg.draw && self.xy.ready()
    }

    pub fn preview_pointer(&self) -> [f32; 2] {
        if self.xy.live {
            self.pointer
        } else {
            self.xy.preview.unwrap_or(self.pointer)
        }
    }

    pub fn arm_xy(&mut self, now: Instant) {
        let verified = self.xy_ready();
        *self = Self::new(self.cfg, now);
        self.xy.live = verified;
    }

    pub fn trace_csv(&self) -> String {
        use std::fmt::Write as _;
        let mut csv = String::from("elapsed_ms,channel,cc,value\n");
        for (ms, ch, cc, v) in &self.monitor {
            writeln!(csv, "{ms},{ch},{cc},{v}").expect("writing to String");
        }
        csv
    }

    // Inspect the raw input without changing the active filter. A second
    // group should never override a matching stream. Ignore freeze, on/off
    // and effect selection messages, which are not pad coordinates.
    pub fn other_pad(&self) -> Option<(usize, u8)> {
        let mut alternative = None;
        for &(_, channel, cc, _) in self.monitor.iter().rev() {
            for group in 0..crate::pad::GROUPS.len() {
                let cfg = Config { group, ..self.cfg };
                if cc != cfg.touch() && !matches!(cc.checked_sub(cfg.base()), Some(0 | 1 | 32 | 33))
                {
                    continue;
                }
                if group == self.cfg.group && channel == self.cfg.channel {
                    return None;
                }
                alternative.get_or_insert((group, channel));
            }
        }
        alternative
    }

    pub fn flush_delay(&self, now: Instant) -> Option<Duration> {
        let elapsed = now.saturating_duration_since(self.since).as_millis() as u64;
        let watchdog = if self.cfg.draw {
            self.pad.draw_remaining(elapsed).map(Duration::from_millis)
        } else {
            None
        };
        self.pending_since
            .map(|first| PAIR_WINDOW.saturating_sub(now.saturating_duration_since(first)))
            .into_iter()
            .chain(
                self.shift_released
                    .map(|first| PAIR_WINDOW.saturating_sub(now.saturating_duration_since(first))),
            )
            .chain(self.xy.delay(now))
            .chain(watchdog)
            .min()
    }

    fn flush_due(&mut self, at: Instant, out: &mut Vec<Action>) -> Result<()> {
        self.xy.settle(at);
        if self.cfg.draw {
            let elapsed = at.saturating_duration_since(self.since).as_millis() as u64;
            self.pad.check_draw(elapsed, out);
        }
        if let Some(first) = self.pending_since {
            let age = at.saturating_duration_since(first);
            ensure!(age <= MAX_AGE, "Stale pointer data. Reconnect to continue.");
            if age >= PAIR_WINDOW {
                self.pending_since = None;
                self.pad.flush(self.cfg, out);
            }
        }
        Ok(())
    }

    pub fn monitor_control(&mut self, at: Instant, msg: Message) -> bool {
        let Message::Cc { ch, cc, value } = msg else {
            return false;
        };
        if at <= self.since {
            return false;
        }
        if self.monitor.len() == 32 {
            self.monitor.pop_front();
        }
        self.monitor
            .push_back(((at - self.since).as_millis() as u64, ch, cc, value));
        true
    }

    // One batch may generate several ordered actions, including a press
    // from a coordinate pair deferred by the previous poll. Keep its age.
    pub fn delivery_start(&self, now: Instant, packets: &[(Instant, Message)]) -> Instant {
        self.pending_since
            .into_iter()
            .chain(
                packets
                    .iter()
                    .find(|(at, _)| *at > self.since)
                    .map(|&(at, _)| at),
            )
            .min()
            .unwrap_or(now)
    }

    // Validate the entire batch before passing anything to the desktop.
    pub fn batch(
        &mut self,
        now: Instant,
        events: impl IntoIterator<Item = (Instant, Message)>,
    ) -> Result<Vec<Action>> {
        let mut out = Vec::new();
        if self.cfg.draw {
            self.pad.lift_pen(self.pen_lift, &mut out);
        }
        for (at, msg) in events {
            if at <= self.since {
                continue;
            } // queued before an arm / config change
            ensure_fresh(now, at)?;
            if msg == Message::Program(self.cfg.channel) {
                bail!("Program changed. Reconnect to resume.");
            }
            self.flush_due(at, &mut out)?;
            let elapsed = (at - self.since).as_millis() as u64;
            self.monitor_control(at, msg);
            self.xy.observe(self.cfg, at, msg, &mut out);
            self.pad.input(self.cfg, elapsed, msg, &mut out);
            if self.pad.pending_xy() {
                self.pending_since.get_or_insert(at);
            } else {
                self.pending_since = None;
            }
        }
        self.flush_due(now, &mut out)?;
        if self.cfg.draw && self.pen_lift == Lift::None && self.pad.move_only() {
            // A continuously moving pad can supply a new pending pair every
            // frame. Give the final fine CCs one window, never an endless wait.
            if self.pending_since.is_some() && !self.pad.parked() {
                let first = *self.shift_released.get_or_insert(now);
                if now.saturating_duration_since(first) >= PAIR_WINDOW {
                    self.pad.flush(self.cfg, &mut out);
                    self.pending_since = None;
                }
            }
            if self.pending_since.is_none() || self.pad.parked() {
                let elapsed = now.saturating_duration_since(self.since).as_millis() as u64;
                self.pad.release_keys(elapsed, &mut out);
                self.shift_released = None;
            }
        } else {
            self.shift_released = None;
        }
        for action in &out {
            self.last_used = now;
            match *action {
                Action::Move(Mode::Absolute, xy) => self.pointer = xy,
                Action::Move(Mode::Relative, delta) => {
                    for (p, d) in self.pointer.iter_mut().zip(delta) {
                        *p = (*p + d).clamp(0.0, 1.0);
                    }
                }
                Action::Click(click) => self.clicks[usize::from(click == Click::Right)] += 1,
                Action::LeftDown => {
                    self.strokes += 1;
                    self.trail.clear();
                    self.tracing = true;
                }
                Action::LeftUp => self.tracing = false,
            }
            if self.tracing {
                if self.trail.len() == 512 {
                    self.trail.pop_front();
                }
                self.trail.push_back(self.pointer);
            }
        }
        Ok(out)
    }
}
