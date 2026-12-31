//! Reserve only the start of a live contact. Buffer the first coordinate
//! pair across callbacks so neither the desktop nor a MIDI receiver can see
//! a press while the switch corner is still being classified.
use super::{Duration, Instant, Message, Packet};

const WINDOW: Duration = Duration::from_millis(40);
const LIMIT: usize = 48;

#[derive(Default)]
pub(super) struct Corner {
    prefix: Vec<Packet>,
    waiting: Option<Instant>,
    passing: bool,
}

impl Corner {
    pub(super) fn deadline(&self, now: Instant) -> Option<Duration> {
        self.waiting
            .map(|at| WINDOW.saturating_sub(now.saturating_duration_since(at)))
    }

    pub(super) fn clear(&mut self) {
        self.prefix.clear();
        self.waiting = None;
        self.passing = false;
    }

    // Pre-touch reports can identify a switch but must never authorize
    // live output. Require a fresh pair before passing anything downstream.
    fn classify(&self) -> Option<(bool, usize)> {
        let mut down = None;
        let mut before = [None; 2];
        let mut after = [None; 2];
        for (i, &(_, msg)) in self.prefix.iter().enumerate() {
            if let Message::Cc { cc, value, .. } = msg {
                match cc {
                    102 if down.is_none() && value == 127 => down = Some(i),
                    12 | 13 => {
                        let axis = usize::from(cc - 12);
                        if down.is_none() {
                            before[axis] = Some(value);
                        } else {
                            after[axis] = Some(value);
                        }
                    }
                    _ => {}
                }
            }
        }
        let x = after[0].or(before[0])?;
        let y = after[1].or(before[1])?;
        let corner = x < 16 && y >= 112;
        if !corner && after.contains(&None) {
            return None;
        }
        Some((corner, down?))
    }

    // True means disarm. The caller discards *all* output for this poll.
    pub(super) fn filter(&mut self, now: Instant, channel: u8, packets: &mut Vec<Packet>) -> bool {
        if packets.is_empty() {
            if self.deadline(now) == Some(Duration::ZERO) {
                self.clear();
                return true;
            }
            return false;
        }
        // Most polls during a stroke contain only movement. Preserve that
        // allocation and the original monitoring order in the fast path.
        if self.passing
            && !packets
                .iter()
                .any(|(_, m)| matches!(m,Message::Cc{ch,cc:102,value:0} if *ch==channel))
        {
            return false;
        }
        let mut ready = Vec::new();
        for packet @ (at, msg) in packets.drain(..) {
            let Message::Cc { ch, cc, value } = msg else {
                continue;
            };
            if ch != channel {
                continue;
            }
            if self.deadline(at) == Some(Duration::ZERO) {
                self.clear();
                return true;
            }
            if self.passing {
                if cc == 102 && value == 0 {
                    self.passing = false;
                }
                ready.push(packet);
                continue;
            }
            if self.waiting.is_none() {
                self.prefix
                    .retain(|(t, _)| at.saturating_duration_since(*t) <= WINDOW);
                match (cc, value) {
                    (102, 127) => self.waiting = Some(at),
                    (102, 0) => {
                        self.clear();
                        continue;
                    }
                    (12 | 13 | 44 | 45, _) => {}
                    // Do not let strip data interleaved with a partial XY
                    // report escape as a click or a MIDI control.
                    (14 | 46, _) if !self.prefix.is_empty() => continue,
                    _ => {
                        ready.push(packet);
                        continue;
                    }
                }
            } else if cc == 102 && value == 0 {
                // An incomplete tap cannot press the pen or leave a MIDI
                // receiver waiting for a release.
                self.clear();
                continue;
            }
            if self.prefix.len() == LIMIT {
                self.clear();
                return true;
            }
            self.prefix.push(packet);
            if self.waiting.is_some()
                && let Some((corner, down)) = self.classify()
            {
                if corner {
                    self.clear();
                    return true;
                }
                self.passing = true;
                self.waiting = None;
                ready.extend_from_slice(&self.prefix[down..]);
                self.prefix.clear();
            }
        }
        *packets = ready;
        if self.deadline(now) == Some(Duration::ZERO) {
            self.clear();
            return true;
        }
        false
    }
}
