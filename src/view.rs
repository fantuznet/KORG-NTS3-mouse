use crate::pad::{GROUPS, Message, Mode, StripMode};
use crate::{App, Tool};
use eframe::egui::{
    self, Align2, Button, Color32 as Color, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke, Ui,
    pos2, vec2,
};
use std::time::Instant;

mod area_map;
mod gestures;

const INK: Color = Color::from_rgb(24, 37, 50);
const MUTED: Color = Color::from_rgb(81, 99, 110);
const PAPER: Color = Color::from_rgb(245, 246, 244);
const GREEN: Color = Color::from_rgb(0, 108, 94);
const MINT: Color = Color::from_rgb(106, 235, 196);
const ORANGE: Color = Color::from_rgb(255, 176, 112);
const DANGER: Color = Color::from_rgb(168, 48, 33);
const OFF: Color = Color::from_rgb(187, 201, 206);

// Capture the application's own framebuffer before swap. No desktop capture.
pub fn check_window(image: &egui::ColorImage, draw: bool, guide: bool) -> anyhow::Result<()> {
    if std::env::args().any(|s| s == "--snapshot") {
        let file = std::fs::File::create_new("nts3-preview.png")?;
        let mut encoder = png::Encoder::new(file, image.width() as u32, image.height() as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
        encoder.write_header()?.write_image_data(&bytes)?;
    }
    let expected_colors: &[Color] = if guide {
        &[PAPER, INK]
    } else if draw {
        &[OFF, INK]
    } else {
        &[MINT, ORANGE, INK]
    };
    for expected in expected_colors {
        let matches = image
            .pixels
            .iter()
            .filter(|c| {
                c.r().abs_diff(expected.r()) < 6
                    && c.g().abs_diff(expected.g()) < 6
                    && c.b().abs_diff(expected.b()) < 6
            })
            .count();
        anyhow::ensure!(matches > 250, "Missing strip or pad in preview");
    }
    Ok(())
}

pub fn style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::light();
        s.spacing.item_spacing = vec2(9., 8.);
        s.spacing.interact_size.y = 30.;
        s.spacing.button_padding = vec2(11., 6.);
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(14.));
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(14.));
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = Color::from_rgb(181, 235, 216);
        s.visuals.selection.stroke = Stroke::new(1.0_f32, GREEN);
        s.visuals.widgets.inactive.weak_bg_fill = Color::from_rgb(226, 232, 231);
    });
}

fn small(text: impl Into<String>) -> RichText {
    RichText::new(text).size(12.).color(MUTED).strong()
}

fn control(label: &str, color: Color, width: f32) -> Button<'_> {
    Button::new(RichText::new(label).strong().color(Color::WHITE))
        .fill(color)
        .corner_radius(7)
        .min_size(vec2(width, 34.))
}

impl App {
    fn pad_hint(&mut self, ui: &mut Ui) {
        if self.physical.is_some() {
            return;
        }
        if let Some((group, channel)) = self.session.other_pad() {
            let name = GROUPS[group];
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(GREEN, format!("Incoming pad   {name} · CH {channel}"));
                if self.desktop.is_none()
                    && self.router.sent().is_none()
                    && ui.button("Use this input").clicked()
                {
                    self.stop();
                    self.session.cfg.group = group;
                    self.session.cfg.channel = channel;
                }
            });
        }
    }

    pub fn draw(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(PAPER).inner_margin(22))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        let live = self.desktop.is_some();
                        let online = self.connected.is_some();
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(40., 40.), Sense::hover());
                            let p = ui.painter();
                            p.rect_filled(r, 10., INK);
                            for (i, color) in [ORANGE, MINT].iter().enumerate() {
                                p.rect_filled(
                                    Rect::from_min_size(
                                        r.min + vec2(7., 8. + i as f32 * 13.),
                                        vec2(5., 11.),
                                    ),
                                    2.,
                                    *color,
                                );
                            }
                            p.circle_filled(r.center() + vec2(4., 0.), 6., MINT);
                            p.circle_stroke(
                                r.center() + vec2(4., 0.),
                                10.,
                                Stroke::new(1.0_f32, MINT),
                            );
                            ui.label(RichText::new("NTS-3 Mouse").size(28.).strong());
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (label, bg, fg) = if self.neutral() {
                                        ("TOTAL · NEUTRAL",INK,Color::WHITE)
                                    } else if self.router.sent().is_some() {
                                        ("FORWARDING", ORANGE, INK)
                                    } else if self.tool == Tool::Midi && online {
                                        ("MONITORING", MINT, INK)
                                    } else if self.tool == Tool::Midi {
                                        ("INPUT CLOSED", INK, Color::WHITE)
                                    } else if live && self.session.cfg.draw && self.session.pad.move_only() {
                                        ("MOVE ONLY", ORANGE, INK)
                                    } else if live && self.session.cfg.draw {
                                        ("DRAW ON", DANGER, Color::WHITE)
                                    } else if live {
                                        ("MOUSE ON", DANGER, Color::WHITE)
                                    } else if online && self.session.xy.preview.is_some() {
                                        ("XY PREVIEW", MINT, INK)
                                    } else if online {
                                        ("MIDI PREVIEW", MINT, INK)
                                    } else {
                                        ("TRY THE PAD", INK, Color::WHITE)
                                    };
                                    Frame::new()
                                        .fill(bg)
                                        .corner_radius(16)
                                        .inner_margin(egui::Margin::symmetric(13, 7))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(label).size(12.).strong().color(fg),
                                            );
                                        });
                                },
                            );
                        });
                        ui.add_space(5.);
                        if self.layout_row(ui) { ctx.request_repaint(); return; }
                        ui.add_space(3.);
                        ui.horizontal(|ui| {
                            let name = self
                                .selected
                                .and_then(|i| self.ports.get(i))
                                .map_or(
                                    if self.ports.is_empty() {
                                        "No MIDI inputs found"
                                    } else {
                                        "Choose MIDI input"
                                    },
                                    |p| p.name.as_str(),
                                )
                                .to_owned();
                            let width = (ui.available_width() - 215.).max(160.);
                            ui.add_enabled_ui(!online && self.smoke.is_none(), |ui| {
                                egui::ComboBox::from_id_salt("port")
                                    .selected_text(name)
                                    .width(width)
                                    .truncate()
                                    .show_ui(ui, |ui| {
                                        for (i, p) in self.ports.iter().enumerate() {
                                            ui.selectable_value(
                                                &mut self.selected,
                                                Some(i),
                                                format!("{}   {}", i + 1, p.name),
                                            );
                                        }
                                    });
                                if ui.button("Refresh").clicked() {
                                    self.refresh();
                                }
                            });
                            if ui
                                .add_enabled(
                                    online || self.selected.is_some(),
                                    control(
                                        if self.tool == Tool::Midi {
                                            if online { "Close input" } else { "Monitor" }
                                        } else if online { "Disconnect" } else { "Connect" },
                                        INK,
                                        106.,
                                    ),
                                )
                                .clicked()
                            {
                                self.connect(ctx);
                                ctx.request_repaint();
                            }
                        });
                        if self.neutral() {
                            self.key_guide(ui);
                            return;
                        }
                        if self.connected.is_some() {
                            self.pad_hint(ui);
                        }
                        ui.add_space(2.);
                        if self.tool == Tool::Midi {
                            self.midi_panel(ui);
                            return;
                        }
                        let previous_area = self.area;
                        self.surface(ui);
                        ui.horizontal(|ui| {
                            let [left, right] = self.session.clicks;
                            if self.session.cfg.draw {
                                let pen = if self.session.pad.drawing {
                                    "PEN DOWN"
                                } else if self.session.pad.parked() {
                                    "MOVE ONLY · CTRL"
                                } else if self.session.pad.move_only() {
                                    "MOVE ONLY · SHIFT"
                                } else {
                                    "PEN UP"
                                };
                                ui.label(small(format!("{pen}       STROKES    {}", self.session.strokes)));
                            } else {
                                ui.label(small(format!("LEFT    {left}        RIGHT    {right}")));
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let text = match self.session.monitor.back() {
                                        Some((_, ch, cc, v)) => {
                                            format!("CH {ch}    CC {cc}    {v:03}")
                                        }
                                        None if online => "Listening for MIDI".into(),
                                        _ if self.session.cfg.draw => "Drag to preview your stroke".into(),
                                        _ => "Drag on the pad or tap a click zone".into(),
                                    };
                                    ui.label(small(text));
                                },
                            );
                        });
                        ui.separator();
                        let prev = self.session.cfg;
                        ui.add_enabled_ui(!live, |ui| {
                            let cfg = &mut self.session.cfg;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(small("POINTER"));
                                if self.physical.is_none() {
                                    ui.selectable_value(&mut cfg.mode, Mode::Relative, "Relative");
                                    ui.selectable_value(&mut cfg.mode, Mode::Absolute, "Absolute");
                                } else {
                                    ui.label(if cfg.mode==Mode::Relative {"Relative"}else{"Absolute"});
                                }
                                ui.add_space(7.);
                                if cfg.mode == Mode::Relative {
                                    ui.label("Speed");
                                    ui.add(
                                        egui::Slider::new(&mut cfg.speed, 0.25..=2.)
                                            .fixed_decimals(2)
                                            .suffix("x"),
                                    );
                                } else if !cfg.draw {
                                    ui.label("Map pad to display");
                                }
                                ui.checkbox(&mut cfg.smooth, "Smooth").on_hover_text(
                                    "Dampen small motions during touch. Each new touch starts fresh.",
                                );
                            });
                            if cfg.draw && cfg.mode == Mode::Absolute {
                                area_map::controls(ui, &mut self.area);
                            }
                            ui.horizontal(|ui| {
                                if self.physical.is_some(){
                                    ui.label(small(format!("TOTAL FX    CH {}",cfg.channel)));
                                } else {
                                ui.label(small("CC GROUP")).on_hover_text("Filters incoming pad controls. Start with Total FX. This does not change the instrument.");
                                egui::ComboBox::from_id_salt("group")
                                    .selected_text(GROUPS[cfg.group])
                                    .width(91.)
                                    .show_ui(ui, |ui| {
                                        for (i, name) in GROUPS.iter().enumerate() {
                                            ui.selectable_value(&mut cfg.group, i, *name);
                                        }
                                    });
                                ui.label("Channel");
                                egui::ComboBox::from_id_salt("channel")
                                    .selected_text(cfg.channel.to_string())
                                    .width(57.)
                                    .show_ui(ui, |ui| {
                                        for i in 1..=16 {
                                            ui.selectable_value(&mut cfg.channel, i, i.to_string());
                                        }
                                    });
                                }
                                ui.checkbox(&mut cfg.flip_y, "Flip Y");
                                if !cfg.draw {
                                    ui.checkbox(&mut cfg.flip_depth, "Swap clicks");
                                }
                            });
                            if !cfg.draw {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(small("FX DEPTH"));
                                    ui.selectable_value(&mut cfg.strip, StripMode::Tap, "Tap");
                                    ui.selectable_value(
                                        &mut cfg.strip,
                                        StripMode::CentreReset,
                                        "Centre reset",
                                    );
                                    ui.selectable_value(&mut cfg.strip, StripMode::Off, "Off");
                                    ui.label(
                                        RichText::new(match cfg.strip {
                                            StripMode::CentreReset => "Touch centre before each click.",
                                            StripMode::Tap => "Pause 200 ms between taps.",
                                            StripMode::Off => "Movement only. Clicks disabled.",
                                        })
                                        .color(MUTED)
                                        .size(13.),
                                    );
                                });
                            }
                        });
                        if self.session.cfg.draw {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(small("PEN UP"));
                                ui.strong("Shift");
                                ui.label("Move, release to draw");
                                ui.separator();
                                ui.strong("Ctrl");
                                ui.label("Move until you lift");
                            });
                        }
                        if prev != self.session.cfg || previous_area != self.area {
                            self.stop();
                            ctx.request_repaint();
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    live || self.can_arm(),
                                    control(
                                        if live { "Stop mouse" } else if self.session.cfg.draw { "Enable drawing" } else { "Enable mouse" },
                                        if live { DANGER } else { GREEN },
                                        145.,
                                    ),
                                )
                                .clicked()
                            {
                                self.toggle();
                            }
                            let hint = if !live && !self.keys_clear() && self.physical.as_ref().is_some_and(|p| p.gestures.is_some()) {
                                "Finish the gesture and lift before enabling output."
                            } else if !self.keys_clear() && !live {
                                "Release the FX button and pause before starting."
                            } else if self.session.pad.interrupted {
                                "Stroke paused for safety. Lift completely before drawing again."
                            } else if self.session.cfg.draw && self.session.pad.parked() {
                                "Release Ctrl and lift your finger. Touch again to draw."
                            } else if self.session.cfg.draw && self.session.pad.move_only() {
                                "Release Shift on the pad to draw from here."
                            } else if live && self.session.cfg.draw {
                                "Left press on touch. Lift to release. Esc stops here."
                            } else if live && self.session.xy.live {
                                "XY tracking. Pause to reposition. Esc stops control here."
                            } else if live {
                                "Esc stops control while this window is focused."
                            } else if !online && self.session.cfg.draw {
                                "Preview only. Drag on the pad to try a stroke."
                            } else if !online {
                                "Preview only. Connect an NTS-3 to enable the mouse."
                            } else if self.session.cfg.draw && self.session.preview_ready() {
                                "Ready. Position your canvas before drawing."
                            } else if self.session.cfg.draw {
                                "Draw needs touch and lift. Try one stroke with a full lift."
                            } else if self.allow_xy() {
                                "Full XY travel verified. Pause to reposition."
                            } else if self.session.pad.down {
                                "Lift your finger to finish the preview. Check HOLD if it stays down."
                            } else if self.physical.as_ref().is_some_and(|p| p.gestures.is_some()) && self.session.xy.preview.is_some() {
                                "Pad + FX needs touch and lift. Exit FX layouts to use XY alone."
                            } else if self.session.xy.short_travel {
                                "No lift. Try corner to corner. If it springs back, check HOLD and restart with the pad clear."
                            } else if self.session.xy.preview.is_some() {
                                "No touch signal. Swipe corner to opposite corner and pause."
                            } else if self.session.monitor.is_empty() {
                                "Waiting for pad data. On Windows, try MIDIIN2."
                            } else if !self.can_arm() {
                                "Move both axes and lift. Check CC group and channel."
                            } else if self.session.cfg.strip==StripMode::Off {
                                "Preview ready. Only the pointer will move."
                            } else {
                                "Preview ready. Check both clicks before enabling."
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.error.as_deref().unwrap_or(hint))
                                        .color(if self.error.is_some() { DANGER } else { MUTED })
                                        .size(13.),
                                )
                                .wrap(),
                            );
                        });
                        if online {
                            self.monitor_panel(ui);
                        }
                    });
            });
    }

    fn layout_row(&mut self, ui: &mut Ui) -> bool {
        if let Some(p) = &self.physical {
            let mut park = false;
            let name = p
                .slot
                .map(|i| crate::layouts::NAMES[i])
                .unwrap_or("Total · Neutral");
            let exit = ui
                .horizontal(|ui| {
                    ui.label(small(if p.gestures.is_some() { "PAD + FX" } else { "STANDALONE FX" }));
                    ui.strong(name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let exit = ui.button("Exit FX layouts").clicked();
                        if p.gestures.is_some() && p.slot.is_some() {
                            park = ui.button("Switch layout")
                                .on_hover_text("Stop output and return to Neutral. Keep verified gestures for this connection.")
                                .clicked();
                        }
                        exit
                    })
                    .inner
                })
                .inner;
            if exit {
                self.end_physical();
            } else if park {
                self.park_gestures(Instant::now());
            } else if let Some(g) = &p.gestures
                && p.slot.is_some()
            {
                let live = self.desktop.is_some() || self.router.sent().is_some();
                gestures::indicator(ui, g, live);
            }
            return exit || park;
        }
        let mut tool = self.tool;
        let mut check = false;
        let mut gestures = false;
        ui.horizontal(|ui|{
            ui.label(small("MODE"));
            ui.selectable_value(&mut tool, Tool::Mouse, "Mouse");
            ui.selectable_value(&mut tool, Tool::Draw, "Draw");
            ui.selectable_value(&mut tool, Tool::Midi, "MIDI");
            if self.connected.as_ref().is_some_and(|c|crate::midi::is_kit(&c.port.name)) {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    let idle = self.desktop.is_none() && self.router.sent().is_none();
                    gestures = ui.add_enabled(idle, Button::new("Pad + FX"))
                        .on_hover_text("Check pad gestures for FX1–4 and PERFORM. Gestures change the sound. Mute audio before testing.")
                        .on_disabled_hover_text("Stop live output before checking gestures.")
                        .clicked();
                    check = ui.add_enabled(idle, Button::new("Standalone FX"))
                        .on_hover_text("For kits that send distinct button presses without touching the pad.")
                        .on_disabled_hover_text("Stop live output before checking buttons.")
                        .clicked();
                });
            }
        });
        if gestures {
            self.begin_gestures(Instant::now());
            return true;
        }
        if check {
            self.begin_physical(Instant::now());
            return true;
        }
        if tool != self.tool {
            self.select_tool(tool);
            return true;
        }
        false
    }

    fn key_guide(&mut self, ui: &mut Ui) {
        let Some(p) = &self.physical else { return };
        if let Some(g) = &p.gestures {
            if gestures::guide(ui, g, self.session.cfg.channel) {
                self.enable_gestures(Instant::now());
                ui.ctx().request_repaint();
            }
            return;
        }
        ui.add_space(10.);
        let failed = p.keys.failure().is_some();
        let ready = p.keys.ready();
        Frame::new()
            .fill(INK)
            .corner_radius(10)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "PHYSICAL FX CHECK    /    CH {}",
                        self.session.cfg.channel
                    ))
                    .color(MINT)
                    .size(12.)
                    .strong(),
                );
                ui.add_space(6.);
                ui.label(
                    RichText::new(p.keys.prompt(Instant::now()))
                        .size(18.)
                        .strong()
                        .color(if failed { ORANGE } else { Color::WHITE }),
                );
                ui.add_space(5.);
                let hint = if ready {
                    "Select with a physical button. Each layout opens in preview."
                } else if failed {
                    "Layouts stay locked. Choose Exit FX layouts to use Mouse, Draw or MIDI."
                } else {
                    "Mute audio. Tap only the requested button. Keep the pad, strip and knob clear."
                };
                ui.label(RichText::new(hint).color(Color::WHITE));
            });
        ui.add_space(10.);
        if failed {
            let clocks = self
                .connected
                .as_ref()
                .map_or(0, |c| c.inbox.clock_ticks())
                .saturating_sub(p.clocks_at_start);
            ui.label(small("INPUT CHECK   /   OUTPUT OFF"));
            ui.strong(p.probe.summary(clocks));
            ui.label("For a freeze test, mute audio in Perform mode. Touch the pad and tap one active FX key. Lift, then long-press the blinking key with the pad clear and release it.");
            ui.horizontal_wrapped(|ui| {
                for (i, n) in p.probe.modules().into_iter().enumerate() {
                    ui.label(
                        RichText::new(format!("FX{}   {n}", i + 1))
                            .strong()
                            .color(if n > 0 { GREEN } else { MUTED }),
                    );
                    ui.add_space(9.);
                }
                if !p.probe.has_data() && clocks > 0 {
                    ui.label(small("CLOCK SEEN"));
                }
            });
            ui.label("These counters show freeze changes. They cannot identify a standalone button press.");
            ui.separator();
            let mut exit = false;
            let mut retry = false;
            let mut gestures = false;
            ui.horizontal(|ui| {
                gestures = ui.add(control("Try Pad + FX", GREEN, 142.)).clicked();
                exit = ui.button("Use normal modes").clicked();
                retry = ui.button("Try again").clicked();
            });
            if gestures {
                self.begin_gestures(Instant::now());
            } else if exit {
                self.end_physical();
            } else if retry {
                self.begin_physical(Instant::now());
            }
            return;
        }
        ui.label(small("LAYOUTS   /   PHYSICAL BUTTONS ONLY"));
        for (name, detail) in crate::layouts::NAMES.iter().zip([
            "Move from the current pointer position.",
            "Map the pad to the main display.",
            "Touch to draw, lift to release.",
            "Monitor controls or choose a MIDI destination.",
        ]) {
            ui.horizontal_wrapped(|ui| {
                ui.add_sized(
                    [137., 25.],
                    egui::Label::new(RichText::new(*name).strong()).halign(egui::Align::Min),
                );
                ui.label(detail);
            });
        }
        ui.separator();
        ui.label("Two matching passes unlock the layouts for this connection only. The app stays in Total until a fresh press.");
    }

    fn monitor_panel(&self, ui: &mut Ui) {
        ui.collapsing("MIDI monitor", |ui| {
            ui.horizontal(|ui| {
                ui.label(small(
                    "All groups and channels · Last 32 controls, newest first",
                ));
                if ui
                    .add_enabled(!self.session.monitor.is_empty(), Button::new("Copy trace"))
                    .on_hover_text(
                        "Copy time, MIDI channel, controller and value as CSV, oldest first",
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(self.session.trace_csv());
                }
            });
            for (ms, ch, cc, v) in self.session.monitor.iter().rev() {
                ui.monospace(format!("{ms:>7} ms    CH {ch:>2}    CC {cc:>3}    {v:>3}"));
            }
        });
    }

    fn midi_panel(&mut self, ui: &mut Ui) {
        let forwarding = self.router.sent().is_some();
        let keys_clear = self.keys_clear();
        ui.separator();
        if self.connected.is_none() {
            ui.label(
                "Use the NTS-3 directly in your DAW, or choose Monitor here to route its controls.",
            );
        } else {
            ui.label("Listen to the destination in your DAW. Disable its direct NTS-3 input to avoid duplicates.");
        }
        ui.add_space(5.);
        let cfg = &mut self.session.cfg;
        let old = *cfg;
        let router = &mut self.router;
        ui.add_enabled_ui(!forwarding, |ui| {
            ui.horizontal_wrapped(|ui| {
                if self.physical.is_some() {
                    ui.label(small(format!("TOTAL FX    CH {}",cfg.channel)));
                    return;
                }
                ui.label(small("CC GROUP")).on_hover_text("Filters incoming pad controls. Start with Total FX. This does not change the instrument.");
                egui::ComboBox::from_id_salt("midi-group")
                    .selected_text(GROUPS[cfg.group])
                    .width(95.)
                    .show_ui(ui, |ui| {
                        for (i, name) in GROUPS.iter().enumerate() {
                            ui.selectable_value(&mut cfg.group, i, *name);
                        }
                    });
                ui.label("Input channel");
                ui.add(egui::DragValue::new(&mut cfg.channel).range(1..=16));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(small("OUTPUT"));
                let label = router
                    .selected
                    .as_ref()
                    .map_or("Select an existing MIDI port", |p| p.name.as_str());
                egui::ComboBox::from_id_salt("midi-output")
                    .selected_text(label)
                    .width((ui.available_width() - 305.).clamp(150., 355.))
                    .truncate()
                    .show_ui(ui, |ui| {
                        if router.ports.is_empty() {
                            ui.label("No MIDI destinations found.");
                        }
                        for p in &router.ports {
                            let safe =
                                self.connected.as_ref().is_some_and(|link| {
                                    crate::output::safe_route(&link.port.name, p)
                                }) && router
                                    .ports
                                    .iter()
                                    .filter(|other| p.name.eq_ignore_ascii_case(&other.name))
                                    .count()
                                    == 1;
                            ui.add_enabled_ui(safe, |ui| {
                                ui.selectable_value(&mut router.selected, Some(p.clone()), &p.name);
                            });
                        }
                    });
                if ui.button("Rescan").clicked() {
                    self.error = router.refresh().err().map(|e| e.to_string());
                }
                ui.label("Channel");
                ui.add(egui::DragValue::new(&mut router.map.channel).range(1..=16));
            });
        });
        if old != *cfg {
            router.values = [None; 4];
        }
        ui.add_space(6.);
        let base = cfg.base();
        let source = [base, base + 1, base + 2, cfg.touch()];
        let defaults = crate::mapping::Mapping::default();
        let width = (ui.available_width() - 349.).clamp(82., 292.);
        egui::Grid::new("midi-cc-grid")
            .spacing([16., 6.])
            .show(ui, |ui| {
                for title in ["CONTROL", "INPUT", "VALUE", "SEND", "OUTPUT"] {
                    ui.label(small(title));
                }
                ui.end_row();
                for (i, name) in ["Pad X", "Pad Y", "FX DEPTH", "Touch"]
                    .into_iter()
                    .enumerate()
                {
                    ui.strong(name);
                    ui.monospace(format!("CC {:03}", source[i]));
                    let value = router.values[i];
                    let (meter, _) = ui.allocate_exact_size(vec2(width, 20.), Sense::hover());
                    ui.painter()
                        .rect_filled(meter, 5., Color::from_rgb(222, 229, 228));
                    if let Some(v) = value
                        && v != 0
                    {
                        let mut fill = meter;
                        fill.set_width(width * f32::from(v) / 127.);
                        ui.painter()
                            .rect_filled(fill, 5., if i == 2 { ORANGE } else { MINT });
                    }
                    ui.painter().text(
                        meter.center(),
                        Align2::CENTER_CENTER,
                        value.map_or("–".to_owned(), |v| v.to_string()),
                        FontId::monospace(12.),
                        INK,
                    );
                    let target = &mut router.map.targets[i];
                    let mut enabled = target.is_some();
                    if ui
                        .add_enabled(!forwarding, egui::Checkbox::without_text(&mut enabled))
                        .on_hover_text(format!("Send {name}"))
                        .changed()
                    {
                        *target = if enabled { defaults.targets[i] } else { None };
                    }
                    if let Some(v) = target {
                        ui.add_enabled(
                            !forwarding,
                            egui::DragValue::new(v).range(0..=119).prefix("CC "),
                        );
                    } else {
                        ui.label("Off");
                    }
                    ui.end_row();
                }
            });
        ui.add_space(8.);
        ui.separator();
        let validation = router.map.validate().err();
        let safe = self
            .connected
            .as_ref()
            .zip(router.selected.as_ref())
            .map(|(link, p)| crate::output::safe_route(&link.port.name, p));
        ui.horizontal_wrapped(|ui| {
            if let Some(n) = router.sent() {
                if ui.add(control("Stop forwarding", DANGER, 164.)).clicked() {
                    router.stop();
                }
                ui.label(format!("{n} messages sent"));
            } else {
                if ui
                    .add_enabled(
                        keys_clear && safe == Some(true) && validation.is_none(),
                        control("Start forwarding", GREEN, 164.),
                    )
                    .clicked()
                    && let Some(link) = &self.connected
                {
                    self.error = router
                        .start(&link.port.name, *cfg)
                        .err()
                        .map(|e| e.to_string());
                }
                if ui.button("Reset mapping").clicked() {
                    router.map = defaults;
                    self.error = None;
                }
                if let Some(e) = validation {
                    ui.colored_label(DANGER, e.to_string());
                } else if safe == Some(false) {
                    ui.colored_label(DANGER, "Choose a different output to avoid feedback.");
                }
            }
        });
        if let Some(e) = &self.error {
            ui.colored_label(DANGER, e);
        }
        ui.label(small(
            "7-bit CC only   ·   Desktop control off   ·   Esc stops forwarding here",
        ));
        #[cfg(target_os = "windows")]
        ui.label(small(
            "Use a dedicated output. Closing a shared MIDI port can interrupt playing notes.",
        ));
        if self.connected.is_some() {
            self.monitor_panel(ui);
        }
    }

    fn surface(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let cfg = self.session.cfg;
        let show_map = cfg.draw && cfg.mode == Mode::Absolute;
        let rows = if show_map { 270. } else { 236. };
        let h = (ui.available_height() - rows).clamp(165., 355.);
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let strip = Rect::from_min_size(r.min, vec2(if show_map { 196. } else { 107. }, h));
        let xy = Rect::from_min_max(pos2(strip.right() + 9., r.top()), r.max);
        let demo = self.connected.is_none() && self.desktop.is_none();
        if demo {
            let touch = ui
                .interact(xy, ui.id().with("xy"), Sense::drag())
                .on_hover_cursor(egui::CursorIcon::Crosshair);
            let depth = ui.interact(
                strip,
                ui.id().with("strip"),
                if show_map {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );
            if !show_map && !cfg.draw && cfg.strip != StripMode::Off {
                depth
                    .clone()
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let now = Instant::now();
            let mut messages = Vec::new();
            let mut send = |cc, value| {
                messages.push((
                    now,
                    Message::Cc {
                        ch: cfg.channel,
                        cc,
                        value,
                    },
                ))
            };
            if let Some(p) = touch.interact_pointer_pos().filter(|_| touch.dragged()) {
                if !self.demo_drag {
                    send(cfg.touch(), 127);
                }
                self.demo_drag = true;
                send(cfg.base(), coarse(p.x, xy.x_range()));
                send(cfg.base() + 1, 127 - coarse(p.y, xy.y_range()));
            } else if self.demo_drag {
                self.demo_drag = false;
                send(cfg.touch(), 0);
            }
            if !show_map
                && depth.clicked()
                && let Some(p) = depth.interact_pointer_pos()
            {
                send(cfg.base() + 2, 127 - coarse(p.y, strip.y_range()));
            }
            // The simulator feeds the same mapping but never the desktop sink.
            if self.session.batch(now, messages).is_err() {
                self.stop();
            }
        }
        if show_map {
            area_map::display(
                ui,
                strip,
                &mut self.area,
                self.session.pointer,
                self.desktop.is_some(),
            );
        } else {
            self.depth_strip(ui, strip);
        }
        let p = ui.painter();
        p.rect_filled(xy, 10., INK);
        self.paint_pad(p, xy, demo);
    }

    fn depth_strip(&self, ui: &Ui, strip: Rect) {
        let cfg = self.session.cfg;
        let h = strip.height();
        let p = ui.painter();
        p.rect_filled(strip, 10., INK);
        let top = Rect::from_min_max(strip.min, pos2(strip.right(), strip.top() + h * 57. / 128.));
        let bot = Rect::from_min_max(
            pos2(strip.left(), strip.bottom() - h * 57. / 128.),
            strip.max,
        );
        let mut zones = [("Right", ORANGE), ("Left", MINT)];
        if cfg.draw || cfg.strip == StripMode::Off {
            zones = [("Off", OFF); 2];
        }
        if cfg.flip_depth {
            zones.swap(0, 1);
        }
        for (area, (label, color)) in [top, bot].into_iter().zip(zones) {
            p.rect_filled(area.shrink(3.), 8., color);
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(19.),
                INK,
            );
        }
        p.text(
            strip.center(),
            Align2::CENTER_CENTER,
            "FX DEPTH",
            FontId::monospace(11.),
            Color::WHITE,
        );
        if let Some(v) = self.session.pad.depth {
            let amount = if cfg.flip_depth { v } else { 127 - v };
            p.circle_filled(
                pos2(
                    strip.left() + 13.,
                    strip.top() + 8. + (h - 16.) * amount as f32 / 127.,
                ),
                4.,
                Color::WHITE,
            );
        }
    }

    fn paint_pad(&self, p: &egui::Painter, xy: Rect, demo: bool) {
        let cfg = self.session.cfg;
        let grid = Color::from_rgb(48, 67, 81);
        for i in 1..16 {
            let x = xy.left() + i as f32 * xy.width() / 16.;
            p.line_segment(
                [pos2(x, xy.top()), pos2(x, xy.bottom())],
                Stroke::new(1.0_f32, grid),
            );
        }
        for j in 1..8 {
            let y = xy.top() + j as f32 * xy.height() / 8.;
            p.line_segment(
                [pos2(xy.left(), y), pos2(xy.right(), y)],
                Stroke::new(1.0_f32, grid),
            );
        }
        let caption = if cfg.draw && self.session.pad.move_only() {
            "XY  /  MOVE ONLY"
        } else if demo {
            "XY  /  SIMULATOR"
        } else if self.session.xy.live || self.session.xy.preview.is_some() {
            "XY  /  COORDINATES"
        } else {
            "XY  /  MIDI"
        };
        p.text(
            xy.min + vec2(14., 12.),
            Align2::LEFT_TOP,
            caption,
            FontId::monospace(12.),
            Color::from_rgb(182, 199, 209),
        );
        let [x, y] = self.session.preview_pointer();
        let cursor = at(xy.shrink(14.), [x, y]);
        let color = if self.desktop.is_some() { ORANGE } else { MINT };
        if cfg.draw && self.session.trail.len() > 1 {
            let points = self
                .session
                .trail
                .iter()
                .map(|&v| at(xy.shrink(14.), v))
                .collect();
            p.add(egui::Shape::line(points, Stroke::new(2.5_f32, color)));
        }
        p.circle_stroke(cursor, 12., Stroke::new(1.5_f32, color));
        if !cfg.draw || !self.session.pad.move_only() {
            p.circle_filled(cursor, 5., color);
        }
        if self.session.pad.down
            && let Some(raw) = self.session.pad.position(cfg)
        {
            p.circle_stroke(
                at(xy.shrink(14.), raw),
                8.,
                Stroke::new(1.0_f32, Color::WHITE),
            );
        }
        p.text(
            xy.max - vec2(14., 12.),
            Align2::RIGHT_BOTTOM,
            format!("X {:03}   Y {:03}", (x * 100.).round(), (y * 100.).round()),
            FontId::monospace(12.),
            Color::from_rgb(182, 199, 209),
        );
    }
}

fn coarse(v: f32, range: egui::Rangef) -> u8 {
    (egui::remap_clamp(v, range.min..=range.max, 0.0..=127.)).round() as u8
}
fn at(r: Rect, [x, y]: [f32; 2]) -> Pos2 {
    r.min + vec2(x * r.width(), y * r.height())
}

#[cfg(test)]
mod simulator {
    use super::*;
    use egui::{Event, PointerButton, RawInput};

    // Draw the actual surface and send synthetic egui events only. This
    // deliberately bypasses the OS window, MIDI hardware and mouse backend.
    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<Event>) -> Rect {
        let mut strip = Rect::NOTHING;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(670., 500.))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.surface(ui);
                strip = ctx.read_response(ui.id().with("strip")).unwrap().rect;
            });
        });
        strip
    }

    fn press(pos: Pos2, pressed: bool) -> Vec<Event> {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]
    }

    fn demo() -> (App, egui::Context) {
        let mut app = App::new(Some(Default::default()));
        let ctx = egui::Context::default();
        style(&ctx);
        app.session = crate::Session::new(
            Default::default(),
            Instant::now() - std::time::Duration::from_secs(1),
        );
        (app, ctx)
    }

    #[test]
    fn pad_fx_check_shows_every_signal_and_exits_to_manual_preview() {
        let (mut app, ctx) = demo();
        app.select_tool(Tool::Draw);
        app.begin_gestures(Instant::now());
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(708., 614.));
        let render = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(viewport),
                    events,
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            )
        };
        // Give the grid a pass to measure its columns.
        render(&mut app, vec![]);
        let window = render(&mut app, vec![]);
        let position = |label: &str| {
            window
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        let center = t.visual_bounding_rect().center();
                        assert!(
                            viewport.contains(center) && clipped.clip_rect.contains(center),
                            "{label}"
                        );
                        Some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"))
        };
        for signal in ["CC105", "CC109", "CC113", "CC117", "CC103"] {
            position(signal);
        }
        let enable = position("Use verified gestures");
        let exit = position("Exit FX layouts");
        for down in [true, false] {
            render(&mut app, press(enable, down));
        }
        assert!(app.neutral() && !app.can_arm());
        assert!(
            !app.physical
                .as_ref()
                .unwrap()
                .gestures
                .as_ref()
                .unwrap()
                .enabled()
        );
        for down in [true, false] {
            render(&mut app, press(exit, down));
        }
        assert!(app.physical.is_none());
        assert_eq!(app.tool, Tool::Draw);
        assert!(app.desktop.is_none() && app.router.sent().is_none());
    }

    #[test]
    fn coordinate_only_input_moves_the_rendered_marker_without_unlocking_the_simulator() {
        let (mut app, ctx) = demo();
        let now = Instant::now();
        let draw = |app: &mut App| {
            let output = ctx.run(RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.surface(ui));
            });
            output
                .shapes
                .into_iter()
                .find_map(|shape| match shape.shape {
                    egui::Shape::Circle(c) if c.fill == MINT && c.radius == 5.0 => Some(c.center),
                    _ => None,
                })
                .expect("visible pointer dot")
        };
        let centre = draw(&mut app);
        let data = [(12, 5), (13, 8), (12, 70), (13, 80), (12, 110), (13, 110)];
        let events = data.map(|(cc, value)| (now, Message::Cc { ch: 1, cc, value }));
        assert!(app.session.batch(now, events).unwrap().is_empty());
        let moved = draw(&mut app);
        assert!(moved.x > centre.x && moved.y < centre.y);
        app.session
            .batch(now + std::time::Duration::from_millis(300), [])
            .unwrap();
        assert!(app.session.xy_ready());
        assert!(!app.can_arm());
    }

    #[test]
    fn the_display_map_accepts_a_drag_without_drawing_or_tapping_the_strip() {
        let (mut app, ctx) = demo();
        app.select_tool(Tool::Draw);
        app.session.cfg.mode = Mode::Absolute;
        app.area.set_size([25; 2]);
        let panel = frame(&mut app, &ctx, vec![]);
        let origin = panel.center();
        let target = origin + vec2(60., 32.);
        frame(&mut app, &ctx, press(origin, true));
        frame(&mut app, &ctx, vec![Event::PointerMoved(target)]);
        frame(&mut app, &ctx, press(target, false));
        let [x, y] = app.area.center();
        assert!(x > 0.8 && y > 0.8);
        assert_eq!(app.session.strokes, 0);
        assert_eq!(app.session.clicks, [0; 2]);
        assert!(app.session.monitor.is_empty() && !app.can_arm());
        let saved = app.area;
        app.select_tool(Tool::Mouse);
        assert_eq!(
            app.area.for_mode(app.session.cfg),
            crate::area::Area::default()
        );
        app.select_tool(Tool::Draw);
        assert_eq!(app.area.for_mode(app.session.cfg), saved);
    }

    #[test]
    fn area_preset_invalidates_the_old_preview_and_full_restores_the_display() {
        let (mut app, ctx) = demo();
        app.select_tool(Tool::Draw);
        app.session.cfg.mode = Mode::Absolute;
        let render = |app: &mut App, events| {
            ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(630., 540.))),
                    events,
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            )
        };
        for (label, width) in [("25%", 25), ("50%", 50), ("Full", 100)] {
            let window = render(&mut app, vec![]);
            let pos = window
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .expect("area preset visible");
            app.session.pad.seen_stroke = true;
            render(&mut app, press(pos, true));
            render(&mut app, press(pos, false));
            assert_eq!(app.area.size(), [width; 2]);
            assert!(!app.session.preview_ready() && app.desktop.is_none());
        }
    }

    #[test]
    fn simulated_regions_match_what_they_display() {
        for (y, swap, off, counts) in [
            (0.2, false, false, [0, 1]),
            (0.5, false, false, [0, 0]),
            (0.8, false, false, [1, 0]),
            (0.8, true, false, [0, 1]),
            (0.8, false, true, [0, 0]),
        ] {
            let (mut app, ctx) = demo();
            app.session.cfg.flip_depth = swap;
            if off {
                app.session.cfg.strip = StripMode::Off;
            }
            let strip = frame(&mut app, &ctx, vec![]);
            let pos = at(strip, [0.5, y]);
            frame(&mut app, &ctx, press(pos, true));
            frame(&mut app, &ctx, press(pos, false));
            assert_eq!(app.session.clicks, counts);
            assert!(app.desktop.is_none() && !app.can_arm());
        }
    }

    #[test]
    fn changing_tools_clears_strokes_and_never_routes_automatically() {
        let (mut app, ctx) = demo();
        for mode in [Tool::Draw, Tool::Midi, Tool::Mouse] {
            app.select_tool(mode);
            let _ = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(708., 614.))),
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            );
            assert!(app.router.sent().is_none() && app.connected.is_none());
            assert!(app.desktop.is_none() && !app.can_arm());
            assert_eq!(app.session.cfg.draw, mode == Tool::Draw);
            assert!(app.session.trail.is_empty());
            if mode == Tool::Draw {
                let strip = frame(&mut app, &ctx, vec![]);
                let from = strip.center() + vec2(180., 0.);
                let to = from + vec2(120., -50.);
                frame(&mut app, &ctx, press(from, true));
                frame(&mut app, &ctx, vec![Event::PointerMoved(to)]);
                frame(&mut app, &ctx, press(to, false));
                assert_eq!(app.session.strokes, 1);
                assert!(!app.session.pad.drawing);
                assert!(app.session.trail.len() >= 2);
            }
        }
    }

    #[test]
    fn draw_preview_reads_only_window_modifiers_and_clears_them_on_exit() {
        use crate::pen::Lift;
        let (mut app, ctx) = demo();
        app.select_tool(Tool::Draw);
        for (shift, ctrl, expected) in [
            (true, false, Lift::Shift),
            (true, true, Lift::Control),
            (false, false, Lift::None),
            (false, true, Lift::Control),
        ] {
            let _ = ctx.run(
                RawInput {
                    modifiers: egui::Modifiers {
                        shift,
                        ctrl,
                        ..Default::default()
                    },
                    ..Default::default()
                },
                |ctx| {
                    app.pump(ctx).unwrap();
                    app.draw(ctx);
                },
            );
            assert_eq!(app.session.pen_lift, expected);
            assert_eq!(app.session.pad.move_only(), expected != Lift::None);
            assert!(app.desktop.is_none() && app.pen_keys.is_none());
        }
        app.select_tool(Tool::Mouse);
        assert!(!app.session.pad.move_only());
        assert_eq!(app.session.pen_lift, Lift::None);
    }

    #[test]
    fn simulator_swipe_moves_only_the_preview_pointer() {
        let (mut app, ctx) = demo();
        let strip = frame(&mut app, &ctx, vec![]);
        let from = strip.center() + vec2(180., 0.);
        let to = from + vec2(120., -50.);
        frame(&mut app, &ctx, press(from, true));
        frame(&mut app, &ctx, vec![Event::PointerMoved(to)]);
        frame(&mut app, &ctx, press(to, false));
        assert!(app.session.pointer[0] > 0.5 && app.session.pointer[1] < 0.5);
        assert!(app.session.preview_ready());
        assert!(app.desktop.is_none() && !app.can_arm());
    }
}
