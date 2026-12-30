//! Learn four distinct button CCs from two guided passes. The stock NTS-3
//! has no confirmed independent button messages. Never infer them from FX state.
use crate::pad::Message;
use std::time::{Duration, Instant};

const IDLE: Duration = Duration::from_secs(1);
const QUIET: Duration = Duration::from_millis(250);
const FINISH: Duration = Duration::from_millis(500);
const TIMEOUT: Duration = Duration::from_secs(8);

pub struct Detector {
    channel: u8,
    keys: [u8; 4],
    step: usize,
    held: Option<u8>,
    // Once a key has shown a release it must release before another press.
    releases: [bool; 4],
    next: Instant,
    ready: bool,
    failure: Option<&'static str>,
}

impl Detector {
    pub fn new(channel: u8, now: Instant) -> Self {
        Self {
            channel,
            keys: [0; 4],
            step: 0,
            held: None,
            releases: [false; 4],
            next: now + IDLE,
            ready: false,
            failure: (!(1..=16).contains(&channel))
                .then_some("Select a MIDI channel from 1 to 16."),
        }
    }

    pub fn ready(&self) -> bool {
        self.ready && self.failure.is_none()
    }

    pub fn clear(&self, at: Instant) -> bool {
        self.ready() && !self.waiting_for_release() && at >= self.next
    }

    pub fn failure(&self) -> Option<&'static str> {
        self.failure
    }

    pub fn tick(&mut self, now: Instant) {
        if self.failure.is_some() {
            return;
        }
        if self.ready {
            if self.waiting_for_release() && now.saturating_duration_since(self.next) >= TIMEOUT {
                self.failure = Some("No FX button release. Restart the check.");
            }
            return;
        }
        if self.step == 8 && now >= self.next && !self.waiting_for_release() {
            self.ready = true;
        } else if now.saturating_duration_since(self.next) >= TIMEOUT {
            self.failure = Some("No separate FX key signal. Use the on-screen controls.");
        }
    }

    fn waiting_for_release(&self) -> bool {
        self.held.is_some_and(|held| {
            self.keys
                .iter()
                .position(|&k| k == held)
                .is_some_and(|i| self.releases[i])
        })
    }

    pub fn prompt(&self, now: Instant) -> String {
        if let Some(reason) = self.failure {
            return reason.into();
        }
        if self.ready {
            if let Some(i) = self
                .held
                .and_then(|cc| self.keys.iter().position(|&k| k == cc))
                && !self.releases[i]
            {
                return format!("FX keys ready. Choose a key other than FX{} first.", i + 1);
            }
            return "FX keys ready. Press a key to select it.".into();
        }
        if self.waiting_for_release() {
            return "Release the FX key.".into();
        }
        if now < self.next || self.step == 8 {
            return "Leave the controls untouched.".into();
        }
        format!(
            "Pass {} of 2. Tap FX{} once.",
            1 + self.step / 4,
            1 + self.step % 4
        )
    }

    pub fn feed(&mut self, at: Instant, message: Message) -> Option<usize> {
        self.tick(at);
        let Message::Cc { ch, cc, value } = message else {
            return None;
        };
        // Deliberately narrow. Exclude pad, strip, mute, effect selection,
        // on/off, freeze, touch, data entry, RPN/NRPN and channel modes.
        if self.failure.is_some()
            || ch != self.channel
            || !matches!(cc, 3 | 9 | 35 | 41 | 70..=79 | 85..=89)
        {
            return None;
        }
        let slot = self.keys.iter().position(|&key| key == cc);
        if value == 0 && self.held == Some(cc) {
            self.held = None;
            let index = slot?;
            if self.step > 4 && !self.releases[index] {
                self.failure = Some("FX release pattern changed. Repeat both passes.");
                return None;
            }
            self.releases[index] = true;
            if !self.ready {
                self.next = at + if self.step == 8 { FINISH } else { QUIET };
            }
            return None;
        }
        if self.ready {
            let index = slot?;
            if value != 127 || self.held == Some(cc) {
                return None;
            }
            if self.waiting_for_release() {
                self.failure = Some("Two FX keys overlap. Release them and repeat the check.");
                return None;
            }
            // Pulse-only keys can be selected again after a different key.
            // Latch even a debounced press so a held repeat cannot fire later.
            self.held = Some(cc);
            if at < self.next {
                return None;
            }
            self.next = at + QUIET;
            return Some(index);
        }
        let index = self.step % 4;
        if value != 127 || at < self.next || self.step == 8 || self.waiting_for_release() {
            self.failure = Some("Unclear FX key signal. Restart and tap one key at a time.");
        } else if self.step < 4 && slot.is_some() {
            self.failure = Some("Two keys sent the same control. Four distinct keys are required.");
        } else if self.step >= 4 && slot != Some(index) {
            self.failure = Some("FX keys differed on the second pass. Restart to try again.");
        } else {
            self.keys[index] = cc;
            self.held = Some(cc);
            self.step += 1;
            self.next = at + if self.step == 8 { FINISH } else { QUIET };
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEYS: [u8; 4] = [88, 85, 87, 86];

    fn cc(cc: u8, value: u8) -> Message {
        Message::Cc { ch: 1, cc, value }
    }

    fn learn(release: bool) -> (Detector, Instant) {
        let start = Instant::now();
        let mut d = Detector::new(1, start);
        let mut at = start + IDLE;
        for pass in 1..=2 {
            for (i, key) in KEYS.into_iter().enumerate() {
                assert!(
                    d.prompt(at)
                        .contains(&format!("Pass {pass} of 2. Tap FX{}", i + 1))
                );
                assert_eq!(d.feed(at, cc(key, 127)), None);
                if release {
                    assert_eq!(d.feed(at + Duration::from_millis(40), cc(key, 0)), None);
                }
                assert!(!d.ready());
                at += Duration::from_millis(600);
            }
        }
        d.tick(at - QUIET);
        assert!(!d.ready());
        d.tick(at);
        assert!(d.ready() && d.failure().is_none());
        (d, at)
    }

    #[test]
    fn released_taps_can_toggle_the_same_slot_but_holds_and_bounce_cannot() {
        let (mut d, mut at) = learn(true);
        for i in [3, 0, 1, 2, 2] {
            let key = KEYS[i];
            assert_eq!(d.feed(at, cc(key, 127)), Some(i));
            assert_eq!(d.feed(at + QUIET, cc(key, 127)), None);
            assert_eq!(d.feed(at + QUIET, cc(key, 0)), None);
            at += FINISH;
        }
        assert_eq!(d.feed(at, cc(85, 127)), Some(1));
        assert_eq!(d.feed(at, cc(85, 0)), None);
        assert_eq!(d.feed(at, cc(85, 127)), None);
        assert_eq!(d.feed(at + FINISH, cc(85, 127)), None);
    }

    #[test]
    fn pulse_only_keys_need_a_different_key_after_the_last_assignment() {
        let (mut d, at) = learn(false);
        assert_eq!(d.feed(at, cc(KEYS[3], 127)), None);
        assert_eq!(d.feed(at + QUIET, cc(KEYS[0], 127)), Some(0));
        assert_eq!(d.feed(at + FINISH, cc(KEYS[3], 127)), Some(3));
    }

    #[test]
    fn silence_clocks_other_channels_and_reserved_controls_cannot_teach_keys() {
        let start = Instant::now();
        let mut d = Detector::new(1, start);
        let at = start + IDLE;
        assert!(Message::parse(&[0xf8]).is_none());
        assert_eq!(d.feed(at, Message::Program(1)), None);
        assert_eq!(
            d.feed(
                at,
                Message::Cc {
                    ch: 2,
                    cc: 85,
                    value: 127
                }
            ),
            None
        );
        for key in (12..=31)
            .chain(44..=63)
            .chain(80..=83)
            .chain(96..=127)
            .chain([0, 6, 32, 38])
        {
            assert_eq!(d.feed(at, cc(key, 127)), None);
        }
        assert!(d.prompt(at).contains("FX1"));
        d.tick(at + TIMEOUT);
        assert!(d.failure().is_some() && !d.ready());
    }

    #[test]
    fn a_key_must_repeat_its_release_pattern_in_pass_two() {
        let start = Instant::now();
        for release_first in [true, false] {
            let mut d = Detector::new(1, start);
            let mut at = start + IDLE;
            for key in KEYS {
                d.feed(at, cc(key, 127));
                if release_first {
                    d.feed(at + Duration::from_millis(40), cc(key, 0));
                }
                at += FINISH;
            }
            assert!(d.failure().is_none());
            d.feed(at, cc(KEYS[0], 127));
            if release_first {
                d.tick(at + QUIET + TIMEOUT);
            } else {
                d.feed(at + Duration::from_millis(40), cc(KEYS[0], 0));
            }
            assert!(d.failure().is_some() && !d.ready());
        }
    }

    #[test]
    fn early_analog_duplicate_and_out_of_order_input_lock_the_guide() {
        let start = Instant::now();
        for events in [
            vec![(88, 63)],
            vec![(88, 0)],
            vec![(88, 127), (88, 127)],
            vec![(88, 127), (85, 127), (87, 127), (86, 127), (85, 127)],
        ] {
            let mut d = Detector::new(1, start);
            let mut at = start + IDLE;
            for (key, value) in events {
                assert_eq!(d.feed(at, cc(key, value)), None);
                at += FINISH;
            }
            assert!(d.failure().is_some() && !d.ready());
        }
        let mut d = Detector::new(1, start);
        assert_eq!(d.feed(start + QUIET, cc(85, 127)), None);
        assert!(d.failure().is_some());
    }
}
