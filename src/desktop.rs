//! Desktop access is constructed only on explicit activation after MIDI preview.
use crate::pad::{Action, Click, Mode};
use anyhow::{Context, Result, ensure};
use enigo::{Button, Coordinate, Direction, Enigo, Mouse, Settings};

#[derive(Default)]
struct Pixels {
    carry: [f32; 2],
}

impl Pixels {
    fn map(&mut self, mode: Mode, point: [f32; 2], size: [i32; 2]) -> [i32; 2] {
        std::array::from_fn(|i| {
            let scaled = point[i] * (size[i] - 1) as f32;
            match mode {
                Mode::Absolute => scaled.round().clamp(0.0, (size[i] - 1) as f32) as i32,
                Mode::Relative => {
                    let exact = scaled + self.carry[i];
                    let delta = exact.round();
                    self.carry[i] = exact - delta;
                    delta as i32
                }
            }
        })
    }
}

pub struct Desktop {
    mouse: Enigo,
    screen: [i32; 2],
    pixels: Pixels,
}

impl Desktop {
    pub fn open() -> Result<Self> {
        #[cfg(target_os = "linux")]
        ensure!(
            !std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"))
                && std::env::var_os("WAYLAND_DISPLAY").is_none(),
            "Wayland runs in preview only. Use an X11 session for desktop control."
        );
        let mouse = Enigo::new(&Settings {
            linux_delay: 0,
            windows_subject_to_mouse_speed_and_acceleration_level: true,
            ..Settings::default()
        })
        .context("Cannot enable the mouse. On macOS allow Accessibility for NTS-3 Mouse.")?;
        let (w, h) = mouse.main_display()?;
        ensure!(w > 1 && h > 1, "No usable main display.");
        Ok(Self {
            mouse,
            screen: [w, h],
            pixels: Pixels::default(),
        })
    }
}

impl crate::input::Output for Desktop {
    fn send(&mut self, event: Action) -> Result<()> {
        match event {
            Action::Click(side) => {
                let button = match side {
                    Click::Left => Button::Left,
                    Click::Right => Button::Right,
                };
                if let Err(e) = self.mouse.button(button, Direction::Click) {
                    // A backend might have posted only the down event.
                    let _ = self.mouse.button(button, Direction::Release);
                    return Err(e.into());
                }
            }
            Action::Move(mode, pos) => {
                let [x, y] = self.pixels.map(mode, pos, self.screen);
                if mode == Mode::Absolute || (x, y) != (0, 0) {
                    self.mouse.move_mouse(
                        x,
                        y,
                        match mode {
                            Mode::Absolute => Coordinate::Abs,
                            Mode::Relative => Coordinate::Rel,
                        },
                    )?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_edges_without_overshoot() {
        let mut p = Pixels::default();
        assert_eq!(p.map(Mode::Absolute, [0., 1.], [1920, 1080]), [0, 1079]);
        assert_eq!(p.map(Mode::Absolute, [1., 0.], [1920, 1080]), [1919, 0]);
    }

    #[test]
    fn subpixel_motion_accumulates_both_ways() {
        let mut p = Pixels::default();
        let sum = (0..10)
            .map(|_| p.map(Mode::Relative, [0.002, -0.003], [101, 101]))
            .fold([0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]);
        assert_eq!(sum, [2, -3]);
    }
}
