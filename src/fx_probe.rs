//! Passive evidence for the pad + FX freeze gesture. A freeze report describes
//! an effect state, never a physical key press. This probe has no output path.
use crate::pad::Message;

#[derive(Default)]
pub struct Probe {
    channel: u8,
    held: bool,
    controls: u32,
    other_channel: u32,
    last_channel: u8,
    programs: u32,
    other_fx: u32,
    outside_touch: u32,
    last: [Option<u8>; 4],
    counts: [u32; 4],
}

impl Probe {
    pub fn new(channel: u8) -> Self {
        Self {
            channel,
            ..Self::default()
        }
    }

    pub fn observe(&mut self, m: Message) {
        let ch = match m {
            Message::Cc { ch, .. } | Message::Program(ch) => ch,
        };
        if !(1..=16).contains(&ch) {
            return;
        }
        if ch != self.channel {
            self.other_channel = self.other_channel.saturating_add(1);
            self.last_channel = ch;
            return;
        }
        let Message::Cc { cc, value, .. } = m else {
            // A program can restore different freeze states. Require a fresh
            // pad contact and a new baseline, preserving the session counts.
            self.programs = self.programs.saturating_add(1);
            self.held = false;
            self.last = [None; 4];
            return;
        };
        self.controls = self.controls.saturating_add(1);
        // KORG MIDI Implementation §1-1. Transmitted switches use the two
        // endpoints only. The wider ranges in §2-1 describe received data.
        match (cc, value) {
            (102, 0 | 127) => self.held = value == 127,
            (105 | 109 | 113 | 117, 0 | 127) => {
                if !self.held {
                    self.outside_touch = self.outside_touch.saturating_add(1);
                    return;
                }
                // Compare only samples taken during a real Total FX touch.
                // Lifting and retouching alone must not count a repeated state.
                let i = usize::from((cc - 105) / 4);
                if self.last[i] != Some(value) {
                    self.last[i] = Some(value);
                    self.counts[i] = self.counts[i].saturating_add(1);
                }
            }
            // Effect type, global freeze, per-module touch and on/off.
            (80..=83, _) | (103 | 104 | 106 | 108 | 110 | 112 | 114 | 116 | 118, 0 | 127) => {
                self.other_fx = self.other_fx.saturating_add(1);
            }
            _ => {}
        }
    }

    pub fn modules(&self) -> [u32; 4] {
        self.counts
    }

    pub fn has_data(&self) -> bool {
        self.controls != 0 || self.programs != 0 || self.other_channel != 0
    }

    pub fn summary(&self, clocks: u64) -> String {
        let seen = self.counts.iter().filter(|&&n| n > 0).count();
        if seen > 0 {
            format!("Freeze detected on {seen} of 4 modules while touching the pad.")
        } else if self.controls == 0 && self.other_channel > 0 {
            format!(
                "Messages on other channels ({}). Last seen on channel {}. Check channel {}.",
                self.other_channel, self.last_channel, self.channel
            )
        } else if self.outside_touch > 0 {
            format!(
                "Freeze reports without pad contact ({}). Hold the pad while pressing an FX key.",
                self.outside_touch
            )
        } else if self.held {
            "Pad held. Try an FX key and watch for a freeze signal.".into()
        } else if self.other_fx > 0 {
            format!(
                "Other FX messages received ({}). No module freeze detected.",
                self.other_fx
            )
        } else if self.controls > 0 {
            "Controls received. Hold the pad and press an FX key to test freeze.".into()
        } else if self.programs > 0 {
            "Program changed. Touch the pad again to start a new check.".into()
        } else if clocks > 0 {
            "MIDI clock only. No control changes received.".into()
        } else {
            "Waiting for MIDI clock or controls. Try touching the pad.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cc(ch: u8, cc: u8, value: u8) -> Message {
        Message::Cc { ch, cc, value }
    }

    #[test]
    fn distinguishes_silence_clock_and_wrong_channel() {
        let mut p = Probe::new(1);
        assert!(p.summary(0).contains("Waiting"));
        assert!(p.summary(400).contains("clock only"));
        assert!(!p.has_data());
        p.observe(cc(12, 102, 127));
        p.observe(cc(12, 105, 127));
        assert!(p.has_data());
        assert!(p.summary(400).contains("channel 12"));
        p.observe(cc(1, 105, 127));
        assert!(p.summary(400).contains("without pad contact"));
        assert_eq!(p.modules(), [0; 4]);
    }

    #[test]
    fn first_report_and_changes_are_independent_per_module() {
        let mut p = Probe::new(16);
        p.observe(cc(16, 102, 127));
        for key in [105, 109, 113, 117] {
            for value in [0, 0, 127, 127, 0] {
                p.observe(cc(16, key, value));
            }
        }
        p.observe(cc(16, 113, 127));
        assert_eq!(p.modules(), [3, 3, 4, 3]);
        assert!(p.summary(0).contains("4 of 4"));
    }

    #[test]
    fn module_touch_or_effect_state_cannot_replace_a_pad_contact() {
        let mut p = Probe::new(1);
        for key in [80, 81, 82, 83, 103, 104, 106, 108, 110, 112, 114, 116, 118] {
            p.observe(cc(1, key, 127));
        }
        assert!(p.summary(30).contains("Other FX messages"));
        for key in [105, 109, 113, 117] {
            p.observe(cc(1, key, 127));
        }
        assert_eq!(p.modules(), [0; 4]);
    }

    #[test]
    fn only_total_touch_and_exact_switch_values_qualify() {
        let mut p = Probe::new(1);
        for value in 1..127 {
            p.observe(cc(1, 102, value));
            p.observe(cc(1, 105, 127));
        }
        p.observe(cc(1, 102, 127));
        for key in 0..=127 {
            if matches!(key, 105 | 109 | 113 | 117) {
                for value in 1..127 {
                    p.observe(cc(1, key, value));
                }
            } else {
                p.observe(cc(1, key, 127));
            }
        }
        assert_eq!(p.modules(), [0; 4]);
    }

    #[test]
    fn touch_boundaries_and_program_changes_do_not_invent_edges() {
        let mut p = Probe::new(1);
        p.observe(cc(1, 102, 127));
        p.observe(cc(2, 102, 0));
        p.observe(Message::Program(2));
        p.observe(cc(1, 109, 127));
        p.observe(cc(1, 102, 0));
        p.observe(cc(1, 109, 0));
        p.observe(cc(1, 102, 127));
        p.observe(cc(1, 109, 127));
        assert_eq!(p.modules(), [0, 1, 0, 0]);
        p.observe(Message::Program(1));
        p.observe(cc(1, 109, 0));
        assert_eq!(p.modules(), [0, 1, 0, 0]);
        p.observe(cc(1, 102, 127));
        p.observe(cc(1, 109, 0));
        assert_eq!(p.modules(), [0, 2, 0, 0]);
    }
}
