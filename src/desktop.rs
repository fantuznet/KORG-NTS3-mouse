//! Desktop access is constructed only on explicit activation after MIDI preview.
use crate::area::Area;
use crate::pad::{Action, Click, Mode};
use anyhow::{Context, Result, ensure};
use enigo::{Button, Coordinate, Direction, Enigo, Mouse, Settings};

#[derive(Default)]
struct Pixels {
    carry: [f32; 2],
    area: Area,
}

impl Pixels {
    fn map(&mut self, mode: Mode, point: [f32; 2], size: [i32; 2]) -> [i32; 2] {
        // Keep the whole NTS-3 surface available. Crop only the final
        // destination, after smoothing and before rounding to pixels.
        let point = match mode {
            Mode::Absolute => self.area.map(point),
            Mode::Relative => point,
        };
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

pub struct Desktop<M: Mouse = Enigo> {
    mouse: M,
    screen: [i32; 2],
    pixels: Pixels,
    held: Option<Button>,
}

impl Desktop {
    pub fn open(area: Area) -> Result<Self> {
        #[cfg(target_os = "linux")]
        ensure!(
            !std::env::var("XDG_SESSION_TYPE").is_ok_and(|s| s.eq_ignore_ascii_case("wayland"))
                && std::env::var_os("WAYLAND_DISPLAY").is_none(),
            "Wayland runs in preview only. Use an X11 session for desktop control."
        );
        let mouse = Enigo::new(&Settings {
            linux_delay: 0,
            // Keep relative drags on the current monitor. Enigo's alternative
            // converts movement to absolute coordinates on the primary display.
            windows_subject_to_mouse_speed_and_acceleration_level: true,
            ..Settings::default()
        })
        .context("Cannot enable the mouse. On macOS allow Accessibility for NTS-3 Mouse.")?;
        let (w, h) = mouse.main_display()?;
        ensure!(w > 1 && h > 1, "No usable main display.");
        Ok(Self {
            mouse,
            screen: [w, h],
            pixels: Pixels {
                area,
                ..Pixels::default()
            },
            held: None,
        })
    }
}

impl<M: Mouse> Desktop<M> {
    fn release(&mut self) -> Result<()> {
        if let Some(button) = self.held {
            self.mouse.button(button, Direction::Release)?;
            self.held = None;
        }
        Ok(())
    }

    fn emit(&mut self, event: Action) -> Result<()> {
        match event {
            Action::LeftUp => self.release()?,
            Action::LeftDown | Action::Click(_) if self.held.is_some() => {}
            Action::LeftDown => {
                // A backend can post a press before reporting an error.
                self.held = Some(Button::Left);
                self.mouse.button(Button::Left, Direction::Press)?;
            }
            Action::Click(side) => {
                let button = match side {
                    Click::Left => Button::Left,
                    Click::Right => Button::Right,
                };
                self.held = Some(button);
                self.mouse.button(button, Direction::Click)?;
                self.held = None;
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

impl<M: Mouse> crate::input::Output for Desktop<M> {
    fn send(&mut self, event: Action) -> Result<()> {
        let result = self.emit(event);
        if result.is_err() {
            let _ = self.release();
        }
        result
    }
}

impl<M: Mouse> Drop for Desktop<M> {
    fn drop(&mut self) {
        // Stop and disconnect drop Desktop. Enigo only releases keyboard keys.
        if self.release().is_err() {
            let _ = self.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Output;
    use enigo::{Axis, InputError, InputResult};

    struct Fake<'a> {
        log: &'a mut Vec<(Button, Direction)>,
        failures: &'a [Direction],
    }

    impl Mouse for Fake<'_> {
        fn button(&mut self, button: Button, direction: Direction) -> InputResult<()> {
            self.log.push((button, direction));
            if self.failures.first() == Some(&direction) {
                self.failures = &self.failures[1..];
                return Err(InputError::Simulate("button failed"));
            }
            Ok(())
        }

        fn move_mouse(&mut self, _: i32, _: i32, _: Coordinate) -> InputResult<()> {
            Err(InputError::Simulate("move failed"))
        }

        fn scroll(&mut self, _: i32, _: Axis) -> InputResult<()> {
            unreachable!()
        }

        fn main_display(&self) -> InputResult<(i32, i32)> {
            unreachable!()
        }

        fn location(&self) -> InputResult<(i32, i32)> {
            unreachable!()
        }
    }

    fn fake<'a>(
        log: &'a mut Vec<(Button, Direction)>,
        failures: &'a [Direction],
    ) -> Desktop<Fake<'a>> {
        Desktop {
            mouse: Fake { log, failures },
            screen: [1920, 1080],
            pixels: Pixels::default(),
            held: None,
        }
    }

    const DOWN: (Button, Direction) = (Button::Left, Direction::Press);
    const UP: (Button, Direction) = (Button::Left, Direction::Release);

    #[test]
    fn only_the_adapter_owned_drag_is_released() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[]);
        desktop.send(Action::LeftUp).unwrap();
        desktop.send(Action::LeftDown).unwrap();
        desktop.send(Action::LeftDown).unwrap();
        desktop.send(Action::Click(Click::Right)).unwrap();
        desktop.send(Action::LeftUp).unwrap();
        desktop.send(Action::LeftUp).unwrap();
        desktop.send(Action::Click(Click::Left)).unwrap();
        drop(desktop);
        assert_eq!(log, [DOWN, UP, (Button::Left, Direction::Click)]);
    }

    #[test]
    fn stop_during_a_drag_releases_even_after_a_transient_error() {
        for failures in [&[][..], &[Direction::Release][..]] {
            let mut log = vec![];
            let mut desktop = fake(&mut log, failures);
            desktop.send(Action::LeftDown).unwrap();
            drop(desktop);
            assert_eq!(log, [DOWN, UP, UP][..2 + failures.len()]);
        }
    }

    #[test]
    fn failed_press_releases_immediately() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[Direction::Press]);
        assert!(desktop.send(Action::LeftDown).is_err());
        assert_eq!(*desktop.mouse.log, [DOWN, UP]);
    }

    #[test]
    fn failed_move_releases_immediately() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[]);
        desktop.send(Action::LeftDown).unwrap();
        let movement = Action::Move(Mode::Relative, [0.1, 0.]);
        assert!(desktop.send(movement).is_err());
        assert_eq!(*desktop.mouse.log, [DOWN, UP]);
    }

    #[test]
    fn failed_release_keeps_ownership_for_drop() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[Direction::Release; 2]);
        desktop.send(Action::LeftDown).unwrap();
        assert!(desktop.send(Action::LeftUp).is_err());
        drop(desktop);
        assert_eq!(log, [DOWN, UP, UP, UP]);
    }

    #[test]
    fn failed_click_releases_the_correct_button() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[Direction::Click]);
        assert!(desktop.send(Action::Click(Click::Right)).is_err());
        drop(desktop);
        assert_eq!(
            log,
            [
                (Button::Right, Direction::Click),
                (Button::Right, Direction::Release)
            ]
        );
    }

    #[test]
    fn maps_edges_without_overshoot() {
        let mut p = Pixels::default();
        assert_eq!(p.map(Mode::Absolute, [0., 1.], [1920, 1080]), [0, 1079]);
        assert_eq!(p.map(Mode::Absolute, [1., 0.], [1920, 1080]), [1919, 0]);
    }

    #[test]
    fn absolute_area_maps_to_pixels_without_scaling_relative_deltas() {
        let mut p = Pixels::default();
        p.area.set_size([50, 25]);
        let screen = [1601, 1201];
        assert_eq!(p.map(Mode::Absolute, [0., 0.], screen), [400, 450]);
        assert_eq!(p.map(Mode::Absolute, [1., 1.], screen), [1200, 750]);
        assert_eq!(p.map(Mode::Relative, [-0.5, 0.25], screen), [-800, 300]);
        p.area.place([1., 1.]);
        assert_eq!(p.map(Mode::Absolute, [1., 1.], screen), [1600, 1200]);
        assert_eq!(p.map(Mode::Absolute, [0., 0.], screen), [800, 900]);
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
