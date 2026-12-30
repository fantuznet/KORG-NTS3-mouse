use crate::pad::{Action, Click, Config, Message, Mode, Pad};
use anyhow::{Result, bail, ensure};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_secs(300);
const MAX_AGE: Duration = Duration::from_millis(250);

pub struct Session {
    pub pad: Pad,
    pub cfg: Config,
    pub pointer: [f32; 2],
    pub clicks: [u32; 2],
    pub monitor: VecDeque<(u64, u8, u8, u8)>,
    pub last_used: Instant,
    since: Instant,
}

impl Session {
    pub fn new(cfg: Config, since: Instant) -> Self {
        Self {
            pad: Pad::default(),
            cfg,
            pointer: [0.5, 0.5],
            clicks: [0; 2],
            monitor: VecDeque::with_capacity(32),
            last_used: since,
            since,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.cfg, Instant::now());
    }

    pub fn preview_ready(&self) -> bool {
        self.pad.seen_stroke && !self.pad.down
    }

    // Validate the entire batch before passing anything to the desktop.
    pub fn batch(
        &mut self,
        now: Instant,
        events: impl IntoIterator<Item = (Instant, Message)>,
    ) -> Result<Vec<Action>> {
        let mut out = Vec::new();
        for (at, msg) in events {
            if at <= self.since {
                continue;
            } // queued before an arm / config change
            ensure!(
                now.saturating_duration_since(at) <= MAX_AGE,
                "Delayed MIDI data. Reconnect to continue."
            );
            if msg == Message::Program(self.cfg.channel) {
                bail!("Program changed. Reconnect to resume.");
            }
            let elapsed = (at - self.since).as_millis() as u64;
            if let Message::Cc { ch, cc, value } = msg {
                if self.monitor.len() == 32 {
                    self.monitor.pop_front();
                }
                self.monitor.push_back((elapsed, ch, cc, value));
            }
            self.pad.input(self.cfg, elapsed, msg, &mut out);
        }
        self.pad.flush(self.cfg, &mut out);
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
            }
        }
        Ok(out)
    }
}
