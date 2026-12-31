//! Boundary between the driver's callback and the UI. Both threads can stop
//! the connection. A failed input must be dropped, never replayed on another port.
use crate::pad::{Action, Message};
use crate::session::{IDLE, Session};
use anyhow::{Result, bail, ensure};
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{self, Receiver, SyncSender, TryRecvError},
};
use std::time::{Duration, Instant};

const CAPACITY: usize = 512;
// Three nominal 300 ms Active Sensing periods. A little slack avoids
// treating a single missed USB packet as a disconnect.
const SILENCE_MS: u64 = 900;
type Packet = (Instant, Message);

struct Health {
    opened: Instant,
    // Zero until an FE byte has actually arrived. Some drivers filter FE.
    last_signal: AtomicU64,
    clock_ticks: AtomicU64,
    timed_out: AtomicBool,
    closed: AtomicBool,
    overflow: AtomicBool,
}

impl Health {
    fn tick(&self, now: Instant) -> u64 {
        now.saturating_duration_since(self.opened).as_millis() as u64 + 1
    }

    fn check(&self, now: Instant) -> Result<()> {
        ensure!(
            !self.closed.load(Ordering::Acquire),
            "MIDI connection closed. Reconnect to continue."
        );
        ensure!(
            !self.overflow.load(Ordering::Acquire),
            "MIDI queue full. Reconnect to continue."
        );
        let last = self.last_signal.load(Ordering::Acquire);
        if self.timed_out.load(Ordering::Acquire)
            || (last != 0 && self.tick(now).saturating_sub(last) > SILENCE_MS)
        {
            bail!("MIDI signal lost. Reconnect to continue.");
        }
        Ok(())
    }
}

pub struct Capture {
    tx: SyncSender<Packet>,
    health: Arc<Health>,
}

pub struct Inbox {
    rx: Receiver<Packet>,
    health: Arc<Health>,
}

pub fn channel(opened: Instant) -> (Capture, Inbox) {
    let (tx, rx) = mpsc::sync_channel(CAPACITY);
    let health = Arc::new(Health {
        opened,
        last_signal: 0.into(),
        clock_ticks: 0.into(),
        timed_out: false.into(),
        closed: false.into(),
        overflow: false.into(),
    });
    (
        Capture {
            tx,
            health: health.clone(),
        },
        Inbox { rx, health },
    )
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.health.closed.store(true, Ordering::Release);
    }
}

impl Capture {
    // No blocking, allocation or mouse access in the MIDI callback.
    // Realtime messages maintain liveness without filling the control queue.
    pub fn receive(&self, at: Instant, bytes: &[u8]) -> bool {
        if bytes.is_empty() {
            return false;
        }
        if bytes == [0xf8] {
            self.health.clock_ticks.fetch_add(1, Ordering::Relaxed);
        }
        let last = self.health.last_signal.load(Ordering::Acquire);
        if last != 0 || bytes == [0xfe] {
            let tick = self.health.tick(at);
            if last != 0 && tick.saturating_sub(last) > SILENCE_MS {
                // A late packet cannot hide a lost connection between UI polls.
                self.health.timed_out.store(true, Ordering::Release);
                return true;
            }
            self.health.last_signal.store(tick, Ordering::Release);
        }
        if let Some(msg) = Message::parse(bytes) {
            if self.tx.try_send((at, msg)).is_err() {
                self.health.overflow.store(true, Ordering::Release);
            }
            true
        } else {
            false
        }
    }
}

pub trait Output {
    fn send(&mut self, event: Action) -> Result<()>;
}

impl Inbox {
    pub fn clock_ticks(&self) -> u64 {
        self.health.clock_ticks.load(Ordering::Relaxed)
    }

    pub fn poll_interval(&self) -> Duration {
        if self.health.last_signal.load(Ordering::Acquire) != 0 {
            Duration::from_millis(200)
        } else {
            Duration::from_secs(1)
        }
    }

    pub fn drain(&self, now: Instant) -> Result<Vec<Packet>> {
        self.health.check(now)?;
        let mut packets = Vec::new();
        for _ in 0..CAPACITY {
            match self.rx.try_recv() {
                Ok(packet) => packets.push(packet),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    bail!("MIDI connection closed. Reconnect to continue.")
                }
            }
        }
        self.health.check(now)?;
        Ok(packets)
    }

    #[cfg(test)]
    pub fn pump(
        &self,
        session: &mut Session,
        now: Instant,
        output: Option<&mut dyn Output>,
    ) -> Result<()> {
        self.deliver(session, now, self.drain(now)?, output)
    }

    pub fn deliver(
        &self,
        session: &mut Session,
        now: Instant,
        packets: Vec<Packet>,
        output: Option<&mut dyn Output>,
    ) -> Result<()> {
        ensure!(
            output.is_none() || now.saturating_duration_since(session.last_used) < IDLE,
            "Mouse stopped after five minutes of inactivity."
        );
        let actions = session.batch(now, packets)?;
        self.health.check(now)?;
        if let Some(sink) = output {
            for action in actions {
                self.health.check(now)?;
                sink.send(action)?;
            }
        }
        Ok(())
    }
}
