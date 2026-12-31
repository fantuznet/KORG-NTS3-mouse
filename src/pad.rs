//! Pure NTS-3 mapping. Times are monotonic milliseconds at MIDI reception.
//! Neither the simulator nor these tests need MIDI or desktop permissions.

use crate::pen::Lift;

const PRE_TOUCH_MS: u64 = 40;
const PAUSE_MS: u64 = 500;
// Releasing early during a long pause is preferable to leaving a desktop
// button held if the device disappears or the lift message is lost.
const DRAW_IDLE_MS: u64 = 900;
const MAX_DRAW_MS: u64 = 30_000;
pub const DEPTH_GAP_MS: u64 = 200;
pub const GROUPS: [&str; 5] = ["Total FX", "FX 1", "FX 2", "FX 3", "FX 4"];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripMode {
    Tap,
    CentreReset,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub channel: u8,
    pub group: usize,
    pub mode: Mode,
    pub speed: f32,
    pub smooth: bool,
    pub draw: bool,
    pub flip_y: bool,
    pub flip_depth: bool,
    pub strip: StripMode,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            channel: 1,
            group: 0,
            mode: Mode::Relative,
            speed: 1.0,
            smooth: false,
            draw: false,
            flip_y: false,
            flip_depth: false,
            strip: StripMode::Tap,
        }
    }
}

impl Config {
    pub fn base(self) -> u8 {
        12 + 4 * self.group as u8
    }
    pub fn touch(self) -> u8 {
        [102, 104, 108, 112, 116][self.group]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Cc { ch: u8, cc: u8, value: u8 },
    Program(u8),
}

impl Message {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match *bytes {
            [s @ 0xb0..=0xbf, cc @ 0..=127, value @ 0..=127] => Some(Self::Cc {
                ch: (s & 15) + 1,
                cc,
                value,
            }),
            [s @ 0xc0..=0xcf, 0..=127] => Some(Self::Program((s & 15) + 1)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Left,
    Right,
}

pub fn zone(depth: u8) -> Option<Click> {
    match depth {
        0..=56 => Some(Click::Left),
        71..=127 => Some(Click::Right),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    // Fractions of a display, measured from its top left.
    Move(Mode, [f32; 2]),
    Click(Click),
    LeftDown,
    LeftUp,
}

#[derive(Default, Debug)]
struct Axis {
    coarse: Option<(u8, u64)>,
    fine: Option<(u8, u64)>,
}

impl Axis {
    // Allow position just before TOUCH in either message order. Never let the
    // previous stroke's endpoint become the next stroke's start.
    fn fresh(&mut self, at: u64) {
        self.coarse = self
            .coarse
            .filter(|(_, t)| at.saturating_sub(*t) <= PRE_TOUCH_MS);
        self.fine = self
            .fine
            .filter(|(_, t)| at.saturating_sub(*t) <= PRE_TOUCH_MS);
    }

    fn value(&self) -> Option<f32> {
        let (hi, _) = self.coarse?;
        Some(match self.fine {
            Some((lo, _)) => ((hi as u16) * 128 + lo as u16) as f32 / 16383.0,
            None => hi as f32 / 127.0,
        })
    }
}

#[derive(Default, Debug)]
pub struct Pad {
    axes: [Axis; 2],
    pub down: bool,
    pub drawing: bool,
    pub interrupted: bool,
    lift: Lift,
    parked: bool,
    touch_start: u64,
    draw_motion: u64,
    draw_reference: Option<[f32; 2]>,
    last_xy: Option<u64>,
    anchor: Option<[f32; 2]>,
    changed: bool,
    pub depth: Option<u8>,
    last_depth: Option<u64>,
    ready: bool,
    pub seen_stroke: bool,
}

impl Pad {
    pub fn needs_pen_poll(&self) -> bool {
        // A parked or timed-out stroke can resume only with new MIDI.
        // The input callback wakes us on the next packet.
        self.down && !self.interrupted && !self.parked()
    }

    pub fn move_only(&self) -> bool {
        self.lift != Lift::None || self.parked
    }

    pub fn parked(&self) -> bool {
        self.parked || self.lift == Lift::Control
    }

    // Release before processing any queued XY, including a pending fine
    // pair. Leave the anchor in place for continuous relative motion.
    pub fn lift_pen(&mut self, lift: Lift, out: &mut Vec<Action>) {
        if lift != Lift::None {
            self.lift = lift;
            self.parked |= self.down && lift == Lift::Control;
            self.end_draw(out);
        } else if self.parked() {
            // Ctrl parks only the contact already in progress. A lift and
            // retouch can be waiting together in this batch. The new touch
            // must see the current key state, even if Ctrl was released
            // between polls. Only Shift needs a deferred re-press.
            self.lift = Lift::None;
        }
    }

    // The batch may contain a real pad-up or a final position. Wait until
    // both are processed before deciding whether Shift can start a new line.
    pub fn release_keys(&mut self, now: u64, out: &mut Vec<Action>) {
        if self.lift == Lift::None {
            return;
        }
        self.lift = Lift::None;
        if !self.down || self.parked || self.interrupted {
            return;
        }
        // A lost lift or a long pause must never become a new click.
        self.check_draw(now, out);
        if !self.interrupted && self.anchor.is_some() {
            self.drawing = true;
            out.push(Action::LeftDown);
        }
    }

    pub fn draw_remaining(&self, now: u64) -> Option<u64> {
        if !self.down || self.interrupted || self.move_only() {
            return None;
        }
        let idle = DRAW_IDLE_MS.saturating_sub(now.saturating_sub(self.draw_motion));
        let limit = MAX_DRAW_MS.saturating_sub(now.saturating_sub(self.touch_start));
        Some(idle.min(limit))
    }

    // After a timeout ignore coordinates until a real lift and a new touch.
    // Clock, duplicate touch, strip messages and static fine data cannot
    // extend the hold.
    pub fn check_draw(&mut self, at: u64, out: &mut Vec<Action>) {
        if self.draw_remaining(at) == Some(0) {
            self.end_draw(out);
            self.interrupted = true;
            self.changed = false;
            self.anchor = None;
        }
    }

    fn end_draw(&mut self, out: &mut Vec<Action>) {
        if self.drawing {
            out.push(Action::LeftUp);
            self.drawing = false;
        }
    }

    pub fn pending_xy(&self) -> bool {
        self.down && self.changed && self.axes.iter().all(|axis| axis.coarse.is_some())
    }

    pub fn position(&self, cfg: Config) -> Option<[f32; 2]> {
        let [x, y] = [self.axes[0].value()?, self.axes[1].value()?];
        Some([x, if cfg.flip_y { y } else { 1.0 - y }])
    }

    fn strip(&mut self, at: u64, value: u8, cfg: Config) -> Option<Click> {
        let depth = if cfg.flip_depth { 127 - value } else { value };
        self.depth = Some(depth);
        let gap = self
            .last_depth
            .replace(at)
            .is_none_or(|t| at.saturating_sub(t) >= DEPTH_GAP_MS);
        let button = zone(depth);
        if cfg.draw || cfg.strip == StripMode::Off {
            return None;
        }
        if cfg.strip == StripMode::CentreReset {
            // A full excursion from neutral per click. Lingering in a zone
            // cannot repeat, even if the device only sends changed values.
            let armed = self.ready;
            self.ready = button.is_none();
            return button.filter(|_| armed);
        }
        // No documented depth release. A slide (even across centre) counts
        // as one burst. Zero is a valid position, not a button-up event.
        button.filter(|_| gap)
    }

    pub fn input(&mut self, cfg: Config, at: u64, msg: Message, out: &mut Vec<Action>) {
        let Message::Cc { ch, cc, value } = msg else {
            return;
        };
        if ch != cfg.channel {
            return;
        }
        if cc == cfg.touch() {
            if value == 0 {
                self.flush(cfg, out);
                self.end_draw(out);
                self.interrupted = false;
                self.parked = false;
                self.down = false;
                self.anchor = None;
                self.last_xy = None;
                self.axes = Default::default();
                self.changed = false;
            } else if value == 127 && !self.down {
                // The NTS-3's transmitted touch values are 0 and 127.
                // Other values are not evidence of a new contact.
                for axis in &mut self.axes {
                    axis.fresh(at);
                }
                self.down = true;
                self.parked = self.lift == Lift::Control;
                self.touch_start = at;
                self.draw_motion = at;
                self.draw_reference = None;
                self.changed = true;
            }
            return;
        }
        match cc.checked_sub(cfg.base()) {
            Some(n @ (0 | 1 | 32 | 33)) => {
                if self.interrupted {
                    return;
                }
                if self.down
                    && !cfg.draw
                    && self
                        .last_xy
                        .is_some_and(|t| at.saturating_sub(t) > PAUSE_MS)
                {
                    self.anchor = None;
                    self.axes = Default::default();
                }
                // A quick swipe can begin and end inside one redraw. Keep
                // its first complete XY pair as the relative origin.
                if (cfg.mode == Mode::Relative || cfg.draw) && n < 2 && self.anchor.is_none() {
                    self.flush(cfg, out);
                }
                self.last_xy = Some(at);
                let axis = &mut self.axes[(n & 1) as usize];
                if n < 32 {
                    axis.coarse = Some((value, at));
                } else {
                    axis.fine = Some((value, at));
                }
                self.changed = true;
            }
            Some(2) => {
                if let Some(click) = self.strip(at, value, cfg) {
                    self.flush(cfg, out);
                    out.push(Action::Click(click));
                }
            }
            Some(34) => {
                // Fine depth is never a tap by itself, but ongoing fine
                // adjustments are part of the same gesture.
                if self
                    .last_depth
                    .is_some_and(|t| at.saturating_sub(t) < DEPTH_GAP_MS)
                {
                    self.last_depth = Some(at);
                }
            }
            _ => {}
        }
    }

    // Coalesce component messages before moving. Also flush before clicks and
    // on pad-up, so the final position precedes a click in the same frame.
    pub fn flush(&mut self, cfg: Config, out: &mut Vec<Action>) {
        if !self.down || self.interrupted || !self.changed {
            return;
        }
        let Some(pos) = self.position(cfg) else {
            return;
        };
        self.changed = false;
        self.seen_stroke = true;
        // A tail of filtered points or stationary fine-controller noise
        // must never prolong a button hold after the actual movement stops.
        if cfg.draw
            && self
                .draw_reference
                .is_none_or(|p| (pos[0] - p[0]).hypot(pos[1] - p[1]) > 0.25 / 128.)
        {
            self.draw_reference = Some(pos);
            self.draw_motion = self
                .last_xy
                .unwrap_or(self.touch_start)
                .max(self.touch_start);
        }
        // Smooth only within a contact. A new touch sets the origin exactly,
        // so the filtered tail of a stroke can never follow a finger lift.
        let pos = if cfg.smooth
            && let Some(prev) = self.anchor
        {
            smooth_point(prev, pos)
        } else {
            pos
        };
        let last = self.anchor.replace(pos);
        // Position before pressing in absolute mode. Relative strokes start
        // at the existing cursor. A retouch never connects two strokes.
        if cfg.draw && last.is_none() && !self.move_only() {
            if cfg.mode == Mode::Absolute {
                out.push(Action::Move(Mode::Absolute, pos));
            }
            self.drawing = true;
            out.push(Action::LeftDown);
            return;
        }
        let movement = match cfg.mode {
            Mode::Absolute => pos,
            Mode::Relative => {
                let Some(prev) = last else { return };
                [
                    (pos[0] - prev[0]) * cfg.speed,
                    (pos[1] - prev[1]) * cfg.speed,
                ]
            }
        };
        if last != Some(pos) {
            out.push(Action::Move(cfg.mode, movement));
        }
    }
}

// The observed pad emits updates about every 21 ms. Suppress stationary
// chatter (< 1/4 of a coarse MIDI step) and follow large sweeps more closely.
// Compare against the filtered endpoint so slow motion can accumulate.
fn smooth_point(previous: [f32; 2], point: [f32; 2]) -> [f32; 2] {
    let distance = (point[0] - previous[0]).hypot(point[1] - previous[1]);
    if distance < 0.25 / 128. {
        return previous;
    }
    let amount = (0.22 + distance * 16.).min(0.9);
    std::array::from_fn(|i| previous[i] + amount * (point[i] - previous[i]))
}
