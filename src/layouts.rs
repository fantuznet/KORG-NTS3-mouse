//! Session-only layouts. Selection and enabling output are separate actions.
use crate::{
    App, Tool,
    fx_keys::Detector,
    gestures::{Decision, Gestures},
    pad::{Config, Message, Mode},
    session::ensure_fresh,
};
use anyhow::{Result, ensure};
use std::time::Instant;

pub const NAMES: [&str; 4] = [
    "FX1 · Relative",
    "FX2 · Absolute",
    "FX3 · Draw",
    "FX4 · MIDI",
];

pub struct Physical {
    original: (Tool, Config),
    started: Instant,
    pub keys: Detector,
    pub probe: crate::fx_probe::Probe,
    pub clocks_at_start: u64,
    pub slot: Option<usize>,
    pub gestures: Option<Gestures>,
}

impl App {
    pub fn keys_clear(&self) -> bool {
        self.physical.as_ref().is_none_or(|p| {
            p.slot.is_some()
                && p.gestures
                    .as_ref()
                    .map_or_else(|| p.keys.clear(Instant::now()), Gestures::clear)
        })
    }

    pub fn neutral(&self) -> bool {
        self.physical.as_ref().is_some_and(|p| p.slot.is_none())
    }

    pub fn begin_physical(&mut self, now: Instant) {
        self.end_physical();
        self.stop();
        let cfg = self.session.cfg;
        self.physical = Some(Physical {
            original: (self.tool, cfg),
            started: now,
            keys: Detector::new(cfg.channel, now),
            probe: crate::fx_probe::Probe::new(cfg.channel),
            clocks_at_start: self.connected.as_ref().map_or(0, |c| c.inbox.clock_ticks()),
            slot: None,
            gestures: None,
        });
        self.tool = Tool::Mouse;
        self.session.cfg.group = 0;
        self.session.cfg.draw = false;
    }

    pub fn end_physical(&mut self) {
        if let Some(p) = self.physical.take() {
            self.stop();
            (self.tool, self.session.cfg) = p.original;
        }
    }

    pub fn begin_gestures(&mut self, now: Instant) {
        self.begin_physical(now);
        if let Some(p) = &mut self.physical {
            p.gestures = Some(Gestures::default());
        }
    }

    pub fn enable_gestures(&mut self, now: Instant) {
        if let Some(p) = &mut self.physical
            && let Some(g) = &mut p.gestures
            && g.enable()
        {
            p.started = now;
            self.select_slot(None);
        }
    }

    pub fn park_gestures(&mut self, now: Instant) {
        if let Some(p) = &mut self.physical
            && let Some(g) = &mut p.gestures
        {
            p.started = now;
            g.park();
            self.select_slot(None);
        }
    }

    pub fn handle_gestures(
        &mut self,
        now: Instant,
        packets: &mut Vec<(Instant, Message)>,
    ) -> Result<bool> {
        let live = self.desktop.is_some() || self.router.sent().is_some();
        let Some(p) = &mut self.physical else {
            return Ok(false);
        };
        let Some(g) = &mut p.gestures else {
            return Ok(false);
        };
        packets.retain(|(at, _)| *at > p.started);
        match g.route(now, self.session.cfg.channel, live, packets)? {
            Decision::Pass => return Ok(p.slot.is_none()),
            Decision::Consume => {}
            Decision::Park => self.select_slot(None),
            Decision::Select(idx) => self.select_slot(Some(idx)),
        }
        Ok(true)
    }

    fn select_slot(&mut self, slot: Option<usize>) {
        self.stop();
        let Some(p) = &mut self.physical else { return };
        p.slot = slot;
        self.tool = match p.slot {
            Some(2) => Tool::Draw,
            Some(3) => Tool::Midi,
            _ => Tool::Mouse,
        };
        self.session.cfg.group = 0;
        self.session.cfg.draw = self.tool == Tool::Draw;
        self.session.cfg.mode = match p.slot {
            Some(1 | 2) => Mode::Absolute,
            _ => Mode::Relative,
        };
        // Keep the monitored input so the next physical key can be heard.
        // Only enumerate outputs. Starting the route requires a fresh choice.
        if self.tool == Tool::Midi
            && self.smoke.is_none()
            && let Err(e) = self.router.refresh()
        {
            self.error = Some(format!("{e:#}"));
        }
    }

    // Intercept the entire switching batch. Never deliver queued pad or
    // strip data to either the old or the newly selected destination.
    pub fn handle_keys(&mut self, now: Instant, packets: &[(Instant, Message)]) -> Result<bool> {
        let Some(p) = &mut self.physical else {
            return Ok(false);
        };
        let mut change = None;
        for &(at, msg) in packets {
            if at <= p.started {
                continue;
            }
            ensure_fresh(now, at)?;
            if p.slot.is_none() {
                p.probe.observe(msg);
            }
            ensure!(
                msg != Message::Program(self.session.cfg.channel),
                "Program changed. Reconnect to check the FX buttons again."
            );
            if let Some(index) = p.keys.feed(at, msg) {
                change = Some(index);
            }
        }
        p.keys.tick(now);
        if p.keys.failure().is_some() {
            if p.slot.take().is_some() {
                self.stop();
                self.tool = Tool::Mouse;
                self.session.cfg.draw = false;
            }
            return Ok(true);
        }
        if let Some(index) = change {
            // A second press of a standalone key returns to neutral.
            let slot = (p.slot != Some(index)).then_some(index);
            self.select_slot(slot);
            return Ok(true);
        }
        Ok(p.slot.is_none() || !p.keys.clear(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn cc(n: u8, v: u8) -> Message {
        Message::Cc {
            ch: 1,
            cc: n,
            value: v,
        }
    }
    fn at(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    fn press(app: &mut App, start: Instant, ms: u64, n: u8) {
        let t = at(start, ms);
        let events = [
            (t, cc(14, 9)),
            (t, cc(n, 127)),
            (at(t, 40), cc(n, 0)),
            (at(t, 41), cc(102, 127)),
        ];
        assert!(app.handle_keys(at(t, 42), &events).unwrap());
        assert!(app.desktop.is_none() && app.router.sent().is_none());
        assert!(!app.session.preview_ready() && !app.session.xy_ready());
    }

    #[test]
    fn matching_passes_only_unlock_selection_and_each_switch_starts_disarmed() {
        let mut app = App::new(Some(Default::default()));
        app.session.cfg.group = 3;
        app.session.cfg.smooth = true;
        let original = app.session.cfg;
        let start = Instant::now();
        app.begin_physical(start);
        for i in 0..8 {
            let t = at(start, 1100 + i * 500);
            let n = 85 + (i % 4) as u8;
            assert!(
                app.handle_keys(at(t, 40), &[(t, cc(n, 127)), (at(t, 40), cc(n, 0))])
                    .unwrap()
            );
            assert!(app.neutral());
        }
        assert!(app.handle_keys(at(start, 5300), &[]).unwrap());
        assert!(app.physical.as_ref().unwrap().keys.ready());
        app.select_tool(Tool::Draw);
        assert_eq!(app.tool, Tool::Mouse);
        for (idx, (tool, mode)) in [
            (Tool::Mouse, Mode::Relative),
            (Tool::Mouse, Mode::Absolute),
            (Tool::Draw, Mode::Absolute),
            (Tool::Midi, Mode::Relative),
        ]
        .into_iter()
        .enumerate()
        {
            press(&mut app, start, 5500 + idx as u64 * 500, 85 + idx as u8);
            assert_eq!(app.tool, tool);
            assert_eq!(app.session.cfg.mode, mode);
            assert_eq!(app.session.cfg.draw, tool == Tool::Draw);
            assert_eq!(app.session.cfg.group, 0);
            assert!(!app.neutral());
        }
        press(&mut app, start, 7600, 88);
        assert!(app.neutral());
        app.end_physical();
        assert_eq!(app.session.cfg, original);
        assert!(app.physical.is_none());
    }

    #[test]
    fn overlapping_switches_block_the_whole_batch_and_park_in_neutral() {
        let mut app = App::new(Some(Default::default()));
        let start = Instant::now();
        app.begin_physical(start);
        for i in 0..8 {
            let t = at(start, 1100 + i * 500);
            let n = 85 + (i % 4) as u8;
            assert!(
                app.handle_keys(at(t, 40), &[(t, cc(n, 127)), (at(t, 40), cc(n, 0))])
                    .unwrap()
            );
        }
        let t = at(start, 5500);
        assert!(app.handle_keys(t, &[(t, cc(85, 127))]).unwrap());
        assert!(!app.neutral());
        assert!(!app.physical.as_ref().unwrap().keys.clear(at(t, 400)));
        let t = at(t, 600);
        assert!(
            app.handle_keys(t, &[(t, cc(86, 127)), (t, cc(14, 10))])
                .unwrap()
        );
        assert!(app.neutral());
        assert_eq!(app.session.clicks, [0; 2]);
        assert!(app.physical.as_ref().unwrap().keys.failure().is_some());
    }

    #[test]
    fn freeze_reports_remain_visible_after_timeout_but_cannot_unlock_or_click() {
        let mut app = App::new(Some(Default::default()));
        let start = Instant::now();
        app.begin_physical(start);
        let t = at(start, 10000);
        assert!(app.handle_keys(t, &[]).unwrap());
        for n in [102, 105, 109, 113, 117, 14] {
            assert!(app.handle_keys(t, &[(t, cc(n, 127))]).unwrap());
        }
        let p = app.physical.as_ref().unwrap();
        assert_eq!(p.probe.modules(), [1; 4]);
        assert!(app.neutral() && !app.can_arm() && !p.keys.ready());
        assert_eq!(app.session.clicks, [0, 0]);
        app.begin_physical(at(t, 200));
        assert!(!app.physical.as_ref().unwrap().probe.has_data());
    }

    #[test]
    fn pad_markers_and_silence_never_select_a_layout() {
        let mut app = App::new(Some(Default::default()));
        let start = Instant::now();
        app.begin_physical(start);
        for ms in [1100, 2200, 6100, 6800] {
            let t = at(start, ms);
            assert!(
                app.handle_keys(
                    t,
                    &[
                        (t, cc(102, 127)),
                        (t, cc(12, 64)),
                        (t, cc(13, 64)),
                        (t, cc(102, 0))
                    ]
                )
                .unwrap()
            );
        }
        assert!(app.handle_keys(at(start, 10000), &[]).unwrap());
        assert!(app.physical.as_ref().unwrap().keys.failure().is_some());
        assert!(app.neutral() && !app.can_arm());
        assert!(app.session.monitor.is_empty() && !app.session.preview_ready());
    }
}
