//! Coordinate-only MIDI. Some sessions report CC12/13 but no CC102.
//! A preview can show a pair immediately. Desktop output requires a verified
//! gesture, a quiet interval and an explicit click on Enable mouse.
use crate::pad::{Action, Config, Message, Mode};
use std::time::{Duration, Instant};

const PAUSE: Duration = Duration::from_millis(250);
const MIN_SPAN: u8 = 8;

#[derive(Default)]
struct Axis {
    last: Option<u8>,
    samples: u128,
}

impl Axis {
    fn observe(&mut self, v: u8) -> bool {
        // Ignore one-step chatter about a resting value, even after a pause.
        if self.last.is_some_and(|old| old.abs_diff(v) < 2) {
            return false;
        }
        self.last = Some(v);
        self.samples |= 1u128 << v;
        true
    }

    fn swept(&self) -> bool {
        // One bit per possible coarse CC. Repeated endpoints cannot prove a stroke.
        self.samples.count_ones() >= 3
            && 127 - self.samples.leading_zeros() - self.samples.trailing_zeros()
                >= u32::from(MIN_SPAN)
    }
}

#[derive(Default)]
pub struct Coordinates {
    axes: [Axis; 2],
    last_change: Option<Instant>,
    last_point: Option<[f32; 2]>,
    pub preview: Option<[f32; 2]>,
    pub explicit_touch: bool,
    pub live: bool,
    verified: bool,
}

impl Coordinates {
    pub fn ready(&self) -> bool {
        self.verified && self.last_change.is_none() && !self.explicit_touch && !self.live
    }

    pub fn delay(&self, now: Instant) -> Option<Duration> {
        self.last_change
            .map(|t| PAUSE.saturating_sub(now.saturating_duration_since(t)))
    }

    pub fn settle(&mut self, at: Instant) {
        if self.delay(at) == Some(Duration::ZERO) {
            self.verified |= self.axes.iter().all(Axis::swept);
            self.last_change = None;
            self.last_point = None;
            for axis in &mut self.axes {
                axis.samples = 0;
            }
        }
    }

    pub fn observe(&mut self, cfg: Config, at: Instant, msg: Message, out: &mut Vec<Action>) {
        let Message::Cc { ch, cc, value } = msg else {
            return;
        };
        if ch != cfg.channel || self.explicit_touch {
            return;
        }
        if cc == cfg.touch() {
            // A real touch stream takes priority until disconnect/reset. Never
            // infer a release from a pause during an explicitly held touch.
            *self = Self {
                explicit_touch: true,
                ..Self::default()
            };
            return;
        }
        let Some(axis @ 0..=1) = cc.checked_sub(cfg.base()) else {
            return;
        };
        if !self.axes[axis as usize].observe(value) {
            return;
        }
        self.last_change = Some(at);
        let [Some(x), Some(y)] = self.axes.each_ref().map(|a| a.last) else {
            return;
        };
        let point = [
            x as f32 / 127.,
            if cfg.flip_y { y } else { 127 - y } as f32 / 127.,
        ];
        self.preview = Some(point);
        if !self.live || self.axes.iter().any(|a| a.samples == 0) {
            return;
        }
        let Some(previous) = self.last_point.replace(point) else {
            return;
        };
        let movement = match cfg.mode {
            Mode::Relative => [
                (point[0] - previous[0]) * cfg.speed,
                (point[1] - previous[1]) * cfg.speed,
            ],
            Mode::Absolute => point,
        };
        out.push(Action::Move(cfg.mode, movement));
    }
}
