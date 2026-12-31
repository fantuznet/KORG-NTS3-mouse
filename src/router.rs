//! Forward only explicitly selected performance controls. No desktop actions.
use crate::input::Inbox;
use crate::mapping::Mapping;
use crate::output::{Destination, Route, destinations};
use crate::pad::{Config, Message};
use crate::session::{Session, ensure_fresh};
use anyhow::{Result, ensure};
use std::time::{Duration, Instant};

trait Sink {
    fn write(&mut self, msg: &[u8; 3]) -> Result<()>;
}

impl Sink for Route {
    fn write(&mut self, msg: &[u8; 3]) -> Result<()> {
        self.send(msg)
    }
}

struct Active<S: Sink> {
    sink: S,
    source: Config,
    map: Mapping,
    since: Instant,
    touched: bool,
    window: Instant,
    count: usize,
    sent: u64,
}

impl<S: Sink> Active<S> {
    fn new(sink: S, source: Config, map: Mapping, since: Instant) -> Self {
        Self {
            sink,
            source,
            map,
            since,
            touched: false,
            window: since,
            count: 0,
            sent: 0,
        }
    }

    fn forward(&mut self, inbox: &Inbox, now: Instant, at: Instant, msg: Message) -> Result<()> {
        // A previous write may have blocked while the source disappeared,
        // the queue overflowed, or the packet expired. Only Drop's neutral
        // touch is allowed to bypass these checks.
        inbox.check_delivery(Instant::now().max(now), at)?;
        self.send(at, msg)
    }

    fn send(&mut self, at: Instant, msg: Message) -> Result<()> {
        if at <= self.since {
            return Ok(());
        }
        let Some(bytes) = self.map.map(self.source, msg) else {
            return Ok(());
        };
        // A virtual port can be wired back to the input outside this app.
        if at.saturating_duration_since(self.window) >= Duration::from_millis(100) {
            self.count = 0;
            self.window = at;
        }
        self.count += 1;
        ensure!(
            self.count <= 96,
            "MIDI rate too high. Check for a routing loop."
        );
        let touch = matches!(msg,Message::Cc{cc,..} if cc==self.source.touch());
        if touch && bytes[2] != 0 {
            self.touched = true;
        }
        self.sink.write(&bytes)?;
        if touch && bytes[2] == 0 {
            self.touched = false;
        }
        self.sent += 1;
        Ok(())
    }
}

impl<S: Sink> Drop for Active<S> {
    fn drop(&mut self) {
        if self.touched
            && let Some(off) = self.map.neutral_touch()
        {
            let _ = self.sink.write(&off);
        }
    }
}

#[derive(Default)]
pub struct Router {
    pub ports: Vec<Destination>,
    pub selected: Option<Destination>,
    pub map: Mapping,
    pub values: [Option<u8>; 4],
    active: Option<Active<Route>>,
}

impl Router {
    pub fn refresh(&mut self) -> Result<()> {
        self.stop();
        self.ports.clear();
        self.selected = None;
        self.ports = destinations()?;
        Ok(())
    }

    pub fn start(&mut self, source: &str, cfg: Config) -> Result<()> {
        ensure!(self.active.is_none(), "Stop forwarding first.");
        self.map.validate()?;
        let port = self
            .selected
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("Select a MIDI output."))?;
        let route = Route::open(source, port)?;
        self.active = Some(Active::new(route, cfg, self.map, Instant::now()));
        Ok(())
    }

    pub fn sent(&self) -> Option<u64> {
        self.active.as_ref().map(|a| a.sent)
    }
    pub fn stop(&mut self) {
        self.active = None;
        self.values = [None; 4];
    }
    pub fn check(&self) -> Result<()> {
        if let Some(a) = &self.active {
            ensure!(
                destinations()?.contains(&a.sink.port),
                "MIDI output disconnected. Refresh outputs."
            );
        }
        Ok(())
    }

    pub fn receive(
        &mut self,
        session: &mut Session,
        now: Instant,
        packets: Vec<(Instant, Message)>,
        inbox: &Inbox,
    ) -> Result<()> {
        let cfg = session.cfg;
        let base = cfg.base();
        for &(at, _) in &packets {
            ensure_fresh(now, at)?;
        }
        for (at, msg) in packets {
            if !session.monitor_control(at, msg) {
                continue;
            }
            if let Message::Cc { ch, cc, value } = msg
                && ch == cfg.channel
                && let Some(i) = [base, base + 1, base + 2, cfg.touch()]
                    .iter()
                    .position(|&k| k == cc)
            {
                self.values[i] = Some(value);
            }
            if let Some(a) = self.active.as_mut() {
                a.forward(inbox, now, at, msg)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
