//! Opt-in, per-connection recognition of the NTS-3's *state changes*.
//! Neither a standalone FX press nor an effect selection is a layout key.
//! Require both releases, even if HOLD delays the pad's lift until a reset swipe.
use crate::{pad::Message, session::ensure_fresh};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

mod corner;
#[cfg(test)]
mod tests;
use corner::Corner;

type Packet = (Instant, Message);

#[derive(Default, Debug, PartialEq, Eq)]
pub enum Decision {
    #[default]
    Pass,
    Consume,
    Park,
    Select(usize),
}

#[derive(Default)]
pub struct Gestures {
    enabled: bool,
    passes: [u8; 5],
    on: [bool; 5],
    modules: [Option<bool>; 4],
    touch: Option<Instant>,
    candidate: Option<usize>,
    ignore_contact: bool,
    corner: Corner,
    note: Option<&'static str>,
}

impl Gestures {
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn progress(&self, i: usize) -> u8 {
        self.passes[i]
    }
    pub fn active(&self, i: usize) -> bool {
        self.on[i]
    }
    pub fn module_on(&self, i: usize) -> Option<bool> {
        self.modules[i]
    }
    fn blocked(&self) -> bool {
        self.ignore_contact || self.candidate.is_some() || self.on.contains(&true)
    }
    pub fn clear(&self) -> bool {
        self.touch.is_none() && !self.blocked()
    }
    pub fn can_enable(&self) -> bool {
        !self.enabled && self.clear() && self.passes[..4].contains(&2)
    }
    pub fn enable(&mut self) -> bool {
        if !self.can_enable() {
            return false;
        }
        self.enabled = true;
        self.note = None;
        true
    }
    pub fn park(&mut self) {
        self.corner.clear();
        self.ignore_contact = self.touch.is_some();
        self.candidate = None;
        self.note = None;
    }
    pub fn deadline(&self, now: Instant) -> Option<Duration> {
        self.corner.deadline(now)
    }

    pub fn status(&self) -> &'static str {
        if self.on[4] {
            "Lift, then hold PERFORM and release to clear HOLD."
        } else if self.on.contains(&true) {
            "Lift, then hold the blinking FX key and release it."
        } else if self.touch.is_some() && self.blocked() {
            "Waiting for lift. After HOLD, swipe once and lift to reset."
        } else if self.touch.is_some() {
            "Pad down. Tap one active FX key or PERFORM."
        } else if let Some(note) = self.note {
            note
        } else if self.enabled {
            "Ready. Touch the pad and tap a verified key."
        } else if self.can_enable() {
            "Ready to enable. You can also check more shortcuts."
        } else {
            "Touch the pad and tap a lit FX key or PERFORM."
        }
    }

    fn finish(&mut self) {
        if self.touch.is_some() || self.on.contains(&true) {
            return;
        }
        self.ignore_contact = false;
        if let Some(i) = self.candidate.take()
            && !self.enabled
        {
            self.passes[i] = (self.passes[i] + 1).min(2);
            self.note = Some(if self.passes[i] == 1 {
                "First pass complete. Repeat with a fresh touch."
            } else if i == 4 && !self.can_enable() {
                "HOLD verified. Check a lit FX key to enable switching."
            } else {
                "Two passes complete. Check another key or enable."
            });
        }
    }

    fn edge(&mut self, at: Instant, i: usize, on: bool) -> Decision {
        if self.on[i] == on {
            return Decision::Pass;
        }
        self.on[i] = on;
        if !on {
            self.finish();
            return Decision::Consume;
        }
        let valid = self
            .touch
            .is_some_and(|start| at.saturating_duration_since(start) <= Duration::from_secs(10))
            && !self.ignore_contact
            && self.candidate.is_none()
            && self.on.iter().filter(|&&v| v).count() == 1
            && (i == 4 || self.modules[i] != Some(false));
        if !valid {
            self.candidate = None;
            self.ignore_contact = self.touch.is_some();
            self.note = Some("Ambiguous gesture. Start again with a fresh touch.");
            return Decision::Park;
        }
        self.candidate = Some(i);
        if !self.enabled {
            return Decision::Consume;
        }
        // HOLD is always a safety stop, even before its optional check.
        if i == 4 || self.passes[i] != 2 {
            if i != 4 {
                self.note = Some("Unverified key. Exit and run its check before use.");
            }
            Decision::Park
        } else {
            Decision::Select(i)
        }
    }

    fn observe(&mut self, at: Instant, cc: u8, value: u8) -> Decision {
        if !matches!(value, 0 | 127) {
            return Decision::Pass;
        }
        let on = value == 127;
        match cc {
            102 => {
                if on && self.touch.is_none() {
                    self.touch = Some(at);
                    self.note = None;
                    // A new contact while a previous switch is latched cannot qualify.
                    if self.blocked() {
                        self.ignore_contact = true;
                        self.candidate = None;
                    }
                } else if !on {
                    self.touch = None;
                    self.finish();
                }
            }
            106 | 110 | 114 | 118 => {
                let i = usize::from((cc - 106) / 4);
                self.modules[i] = Some(on);
                if !on && self.candidate == Some(i) {
                    self.park();
                    return Decision::Park;
                }
            }
            103 => return self.edge(at, 4, on),
            105 | 109 | 113 | 117 => return self.edge(at, usize::from((cc - 105) / 4), on),
            _ => {}
        }
        Decision::Pass
    }

    // Inspect the complete poll before allowing even its first action through.
    // A stop discards old pending draws and the entire switching poll.
    pub fn route(
        &mut self,
        now: Instant,
        channel: u8,
        live: bool,
        packets: &mut Vec<Packet>,
    ) -> Result<Decision> {
        let mut result = if self.blocked() || !self.enabled {
            Decision::Consume
        } else {
            Decision::Pass
        };
        for &(at, msg) in packets.iter() {
            ensure_fresh(now, at)?;
            ensure!(
                msg != Message::Program(channel),
                "Program changed. Reconnect to check pad gestures again."
            );
            let Message::Cc { ch, cc, value } = msg else {
                continue;
            };
            if ch != channel {
                continue;
            }
            let action = self.observe(at, cc, value);
            match (&result, action) {
                (Decision::Park, _)
                | (Decision::Select(_), Decision::Select(_))
                | (_, Decision::Park) => result = Decision::Park,
                (_, Decision::Select(i)) => result = Decision::Select(i),
                (Decision::Pass, Decision::Consume) => result = Decision::Consume,
                _ => {}
            }
        }
        if live && result == Decision::Pass {
            if self.corner.filter(now, channel, packets) {
                self.note = Some("Output paused. Start a new touch to select a layout.");
                result = Decision::Park;
            }
        } else {
            self.corner.clear();
        }
        Ok(result)
    }
}
