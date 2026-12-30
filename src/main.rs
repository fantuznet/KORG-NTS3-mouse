#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod desktop;
mod midi;
mod pad;
mod session;
mod view;

#[cfg(test)]
mod tests;

use anyhow::{Result, anyhow, ensure};
use desktop::Desktop;
use eframe::egui;
use midi::{Connection, Port};
use session::{IDLE, Session};
use std::time::{Duration, Instant};
use std::{cell::Cell, rc::Rc};

struct App {
    ports: Vec<Port>,
    selected: Option<usize>,
    connected: Option<Connection>,
    checked: Instant,
    session: Session,
    desktop: Option<Desktop>,
    error: Option<String>,
    demo_drag: bool,
    smoke: Option<Rc<Cell<bool>>>,
}

impl App {
    fn new(smoke: Option<Rc<Cell<bool>>>) -> Self {
        let mut app = Self {
            ports: Vec::new(),
            selected: None,
            connected: None,
            checked: Instant::now(),
            session: Session::new(Default::default(), Instant::now()),
            desktop: None,
            error: None,
            demo_drag: false,
            smoke,
        };
        if app.smoke.is_none() {
            app.refresh();
        }
        app
    }

    fn refresh(&mut self) {
        self.ports.clear();
        self.selected = None;
        self.error = None;
        match midi::inputs() {
            Ok(ports) => {
                self.selected = midi::suggested(&ports);
                self.ports = ports;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    fn stop(&mut self) {
        self.desktop = None;
        self.session.reset();
        self.demo_drag = false;
        self.error = None;
    }

    fn connect(&mut self, ctx: &egui::Context) {
        self.stop();
        if self.connected.take().is_some() {
            return;
        }
        let Some(port) = self.selected.and_then(|i| self.ports.get(i)) else {
            return;
        };
        match Connection::open(port, ctx.clone()) {
            Ok(conn) => {
                self.connected = Some(conn);
                self.checked = Instant::now();
                self.session.reset();
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    fn can_arm(&self) -> bool {
        self.connected.is_some() && self.session.preview_ready() && self.desktop.is_none()
    }

    fn toggle(&mut self) {
        let start = self.can_arm();
        self.stop();
        if start {
            match Desktop::open() {
                Ok(desktop) => {
                    self.session.reset();
                    self.desktop = Some(desktop);
                }
                Err(e) => self.error = Some(format!("{e:#}")),
            }
        }
    }

    fn pump(&mut self, ctx: &egui::Context) -> Result<()> {
        let Some(link) = &self.connected else {
            return Ok(());
        };
        let now = Instant::now();
        ctx.request_repaint_after(Duration::from_secs(1));
        if now.duration_since(self.checked) >= Duration::from_secs(1) {
            ensure!(
                midi::inputs()?.contains(&link.port),
                "MIDI input disconnected. Refresh to reconnect."
            );
            self.checked = now;
        }
        ensure!(
            self.desktop.is_none() || now.duration_since(self.session.last_used) < IDLE,
            "Mouse stopped after five minutes of inactivity."
        );
        ensure!(!link.overrun(), "MIDI queue full. Reconnect to continue.");
        let events: Vec<_> = link.events.try_iter().take(512).collect();
        let output = self.session.batch(Instant::now(), events)?;
        ensure!(!link.overrun(), "MIDI queue full. Reconnect to continue.");
        if let Some(desktop) = &mut self.desktop {
            for event in output {
                desktop.send(event)?;
            }
        }
        Ok(())
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.viewport().close_requested()) {
            self.stop();
        }
        if let Err(error) = self.pump(ctx) {
            self.stop();
            self.connected = None;
            self.error = Some(format!("{error:#}"));
        }
        self.draw(ctx);
        if let Some(done) = &self.smoke {
            if done.get() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                match view::check_window(&image) {
                    Ok(()) => done.set(self.desktop.is_none() && self.connected.is_none()),
                    Err(err) => eprintln!("Window check failed. {err:#}"),
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if ctx.cumulative_pass_nr() > 60 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                if matches!(ctx.cumulative_pass_nr(), 2 | 12 | 30) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                }
                ctx.request_repaint();
            }
        }
    }
}

// Window launcher and smoke-test pattern adapted from OpenTheremin Bridge.
fn main() -> Result<()> {
    let smoke = std::env::args()
        .any(|a| a == "--smoke-window")
        .then(|| Rc::new(Cell::new(false)));
    let flag = smoke.clone();
    let options = eframe::NativeOptions {
        #[cfg(windows)]
        wgpu_options: {
            let mut gpu = eframe::egui_wgpu::WgpuConfiguration::default();
            if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut gpu.wgpu_setup {
                setup.power_preference = wgpu::PowerPreference::LowPower;
            }
            gpu
        },
        viewport: egui::ViewportBuilder::default()
            .with_title("NTS-3 Mouse")
            .with_inner_size([708.0, 614.0])
            .with_min_inner_size([630.0, 540.0]),
        ..Default::default()
    };
    eframe::run_native(
        "io.github.fantuznet.NTS3Mouse",
        options,
        Box::new(move |creation| {
            #[cfg(windows)]
            if flag.is_some()
                && let Some(gpu) = &creation.wgpu_render_state
            {
                let info = gpu.adapter.get_info();
                eprintln!(
                    "Renderer {:?}, {:?}, {}",
                    info.backend, info.device_type, info.name
                );
            }
            view::style(&creation.egui_ctx);
            Ok(Box::new(App::new(flag)))
        }),
    )
    .map_err(|e| anyhow!("Could not open NTS-3 Mouse. {e}"))?;
    ensure!(
        smoke.is_none_or(|f| f.get()),
        "Preview window did not finish starting"
    );
    Ok(())
}
