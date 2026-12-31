#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod area;
mod coordinates;
mod desktop;
mod fx_keys;
mod fx_probe;
mod gestures;
mod hardware;
mod input;
mod layouts;
mod mapping;
mod midi;
mod output;
mod pad;
mod pen;
mod router;
mod session;
mod view;

#[cfg(test)]
mod reliability;
#[cfg(test)]
mod tests;

use anyhow::{Result, anyhow, ensure};
use desktop::Desktop;
use eframe::egui;
use midi::{Connection, Port};
use session::Session;
use std::time::{Duration, Instant};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Mouse,
    Draw,
    Midi,
}

struct App {
    tool: Tool,
    area: area::Area,
    physical: Option<layouts::Physical>,
    router: router::Router,
    ports: Vec<Port>,
    selected: Option<usize>,
    connected: Option<Connection>,
    checked: Instant,
    session: Session,
    desktop: Option<Desktop>,
    pen_keys: Option<pen::Keys>,
    error: Option<String>,
    demo_drag: bool,
    smoke: Option<Rc<Cell<bool>>>,
}

impl App {
    fn new(smoke: Option<Rc<Cell<bool>>>) -> Self {
        let mut app = Self {
            tool: Tool::Mouse,
            area: area::Area::default(),
            physical: None,
            router: router::Router::default(),
            ports: Vec::new(),
            selected: None,
            connected: None,
            checked: Instant::now(),
            session: Session::new(Default::default(), Instant::now()),
            desktop: None,
            pen_keys: None,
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
        self.pen_keys = None;
        self.router.stop();
        self.session.reset();
        self.demo_drag = false;
        self.error = None;
    }

    fn select_tool(&mut self, next: Tool) {
        if self.physical.is_some() || self.tool == next {
            return;
        }
        // Drop any owned button before closing the input. A DAW may need
        // exclusive access. Returning from MIDI always requires reconnecting.
        self.stop();
        if next == Tool::Midi || self.tool == Tool::Midi {
            self.connected = None;
        }
        self.session.cfg.draw = next == Tool::Draw;
        self.tool = next;
        if self.tool == Tool::Midi
            && self.smoke.is_none()
            && let Err(e) = self.router.refresh()
        {
            self.error = Some(format!("{e:#}"));
        }
    }

    fn connect(&mut self, ctx: &egui::Context) {
        self.end_physical();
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
        self.tool != Tool::Midi
            && self.keys_clear()
            && self.connected.is_some()
            && (self.session.preview_ready() || self.allow_xy())
            && self.desktop.is_none()
    }

    // A safe switching corner requires explicit touch boundaries.
    fn allow_xy(&self) -> bool {
        self.session.xy_ready() && !self.physical.as_ref().is_some_and(|p| p.gestures.is_some())
    }

    fn toggle(&mut self) {
        if !self.can_arm() {
            self.stop();
            return;
        }
        let output = Desktop::open(self.area.for_mode(self.session.cfg)).and_then(|desktop| {
            let keys = self.session.cfg.draw.then(pen::Keys::open).transpose()?;
            Ok((desktop, keys))
        });
        match output {
            Ok((desktop, keys)) => {
                if self.allow_xy() {
                    self.session.arm_xy(Instant::now());
                } else {
                    self.session.reset();
                }
                self.desktop = Some(desktop);
                self.pen_keys = keys;
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
    }

    fn pump(&mut self, ctx: &egui::Context) -> Result<()> {
        if self.session.cfg.draw && self.desktop.is_none() {
            self.session.pen_lift =
                ctx.input(|i| pen::Lift::from_keys(i.modifiers.shift, i.modifiers.ctrl));
        }
        let Some(link) = &self.connected else {
            return Ok(());
        };
        let now = Instant::now();
        ctx.request_repaint_after(link.inbox.poll_interval());
        if now.duration_since(self.checked) >= Duration::from_secs(1) {
            ensure!(
                midi::inputs()?.contains(&link.port),
                "MIDI input disconnected. Refresh to reconnect."
            );
            self.checked = now;
            self.router.check()?;
        }
        let now = Instant::now();
        let mut packets = link.inbox.drain(now)?;
        if self.physical.is_some() {
            if self.physical.as_ref().is_some_and(|p| p.gestures.is_some()) {
                if self.handle_gestures(now, &mut packets)? {
                    return Ok(());
                }
                if let Some(delay) = self
                    .physical
                    .as_ref()
                    .and_then(|p| p.gestures.as_ref())
                    .and_then(|g| g.deadline(now))
                {
                    ctx.request_repaint_after(delay);
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
                if self.handle_keys(now, &packets)? {
                    return Ok(());
                }
            }
        }
        let Some(link) = self.connected.as_ref() else {
            return Ok(());
        };
        if self.tool == Tool::Midi {
            return self
                .router
                .receive(&mut self.session, now, packets, &link.inbox);
        }
        if let Some(keys) = &self.pen_keys {
            self.session.pen_lift = keys.read()?;
        }
        link.inbox.deliver(
            &mut self.session,
            Instant::now(),
            packets,
            self.desktop.as_mut().map(|d| d as &mut dyn input::Output),
        )
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.viewport().close_requested()) {
            self.end_physical();
            self.stop();
        }
        if let Err(error) = self.pump(ctx) {
            self.end_physical();
            self.stop();
            self.connected = None;
            self.error = Some(format!("{error:#}"));
        }
        self.draw(ctx);
        if self.pen_keys.is_some() && self.session.pad.needs_pen_poll() {
            // A stationary finger can produce no MIDI. Shift must still
            // release a held button while the canvas owns keyboard focus.
            // egui budgets one frame from this interval. Avoid turning
            // a short delay into a continuous immediate repaint request.
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if let Some(delay) = self.session.flush_delay(Instant::now()) {
            ctx.request_repaint_after(delay);
        }
        if let Some(done) = &self.smoke {
            if done.get() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else if let Some(image) = ctx.input(|i| {
                i.events.iter().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            }) {
                match view::check_window(&image, self.session.cfg.draw, self.neutral()) {
                    Ok(()) => done.set(
                        self.desktop.is_none()
                            && self.connected.is_none()
                            && self.pen_keys.is_none(),
                    ),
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
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--check-midi") {
        ensure!(
            args[0] == "--check-midi" && args.len() <= 2,
            "Usage: --check-midi [seconds]"
        );
        let seconds = args
            .get(1)
            .map(|v| v.to_string_lossy().parse::<u64>())
            .transpose()?
            .unwrap_or(45);
        return hardware::run(seconds);
    }
    let draw_preview = args.iter().any(|arg| arg == "--smoke-draw");
    let gesture_preview = args.iter().any(|a| a == "--smoke-gestures");
    let smoke = (draw_preview || gesture_preview || args.iter().any(|a| a == "--smoke-window"))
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
            let mut app = App::new(flag);
            if gesture_preview {
                app.begin_gestures(Instant::now());
            } else if draw_preview {
                app.select_tool(Tool::Draw);
                app.session.cfg.mode = pad::Mode::Absolute;
                app.area.set_size([25; 2]);
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow!("Could not open NTS-3 Mouse. {e}"))?;
    ensure!(
        smoke.is_none_or(|f| f.get()),
        "Preview window did not finish starting"
    );
    Ok(())
}
