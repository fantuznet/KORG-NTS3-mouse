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
    fn check_display(&self, event: Action) -> Result<()> {
        if matches!(
            event,
            Action::Move(Mode::Absolute, _) | Action::LeftDown | Action::Click(_)
        ) {
            let (width, height) = self.mouse.main_display()?;
            ensure!(
                [width, height] == self.screen,
                "Main display size changed. Reconnect and verify the pointer area."
            );
        }
        Ok(())
    }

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
        self.send_checked(event, &|| Ok(()))
    }

    fn send_checked(&mut self, event: Action, check: &dyn Fn() -> Result<()>) -> Result<()> {
        // Always allow cleanup, even after a display or input failure.
        let result = if event == Action::LeftUp {
            self.release()
        } else {
            self.check_display(event)
                .and_then(|_| check())
                .and_then(|_| self.emit(event))
        };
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
    use crate::pad::{Config, StripMode};
    use crate::reliability::{capture_rows, replay_contacts, replay_contacts_with_shift};
    use enigo::{Axis, InputError, InputResult};

    struct Fake<'a> {
        log: &'a mut Vec<(Button, Direction)>,
        failures: &'a [Direction],
        size: (i32, i32),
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
            Ok(self.size)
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
            mouse: Fake {
                log,
                failures,
                size: (1920, 1080),
            },
            screen: [1920, 1080],
            pixels: Pixels::default(),
            held: None,
        }
    }

    const DOWN: (Button, Direction) = (Button::Left, Direction::Press);
    const UP: (Button, Direction) = (Button::Left, Direction::Release);

    #[test]
    fn resizing_the_display_blocks_old_coordinates_and_new_presses() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[]);
        desktop.pixels.area.set_size([25; 2]);
        desktop.mouse.size = (1280, 720);
        for action in [
            Action::Move(Mode::Absolute, [0.5, 0.5]),
            Action::LeftDown,
            Action::Click(Click::Right),
        ] {
            let e = desktop.send(action).unwrap_err();
            assert!(e.to_string().contains("display size changed"));
        }
        assert!(desktop.mouse.log.is_empty());
    }

    #[test]
    fn resizing_mid_stroke_releases_the_button_exactly_once() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[]);
        desktop.send(Action::LeftDown).unwrap();
        desktop.mouse.size = (1080, 1920);
        let e = desktop
            .send(Action::Move(Mode::Absolute, [0.2, 0.4]))
            .unwrap_err();
        assert!(e.to_string().contains("display size changed"));
        assert_eq!(*desktop.mouse.log, [DOWN, UP]);
        drop(desktop);
        assert_eq!(log, [DOWN, UP]);
    }

    #[test]
    fn invalidated_input_prevents_a_press_and_never_blocks_release() {
        let mut log = vec![];
        let mut desktop = fake(&mut log, &[]);
        let invalid = || anyhow::bail!("stale packet");
        assert!(desktop.send_checked(Action::LeftDown, &invalid).is_err());
        assert!(desktop.mouse.log.is_empty());
        desktop.send(Action::LeftDown).unwrap();
        desktop.send_checked(Action::LeftUp, &invalid).unwrap();
        assert_eq!(*desktop.mouse.log, [DOWN, UP]);
    }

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

    fn absolute_paths(csv: &str, frame_ms: u64) -> Vec<Vec<[i32; 2]>> {
        let cfg = Config {
            mode: Mode::Absolute,
            strip: StripMode::Off,
            ..Config::default()
        };
        let mut pixels = Pixels::default();
        let mut paths = Vec::new();
        for moves in replay_contacts(csv, cfg, frame_ms) {
            let mut path = Vec::new();
            for action in moves {
                let Action::Move(Mode::Absolute, xy) = action else {
                    panic!("Unexpected action {action:?}");
                };
                path.push(pixels.map(Mode::Absolute, xy, [1920, 1080]));
            }
            paths.push(path);
        }
        paths
    }

    #[test]
    fn windows_v012_absolute_reaches_each_observed_target_without_clicks() {
        let csv = include_str!("../tests/fixtures/windows-v012/absolute.csv");
        // Closest passes recorded by the browser, in physical contact order.
        let hits = [[958, 539], [930, 308], [1404, 533], [474, 536], [924, 832]];
        for frame_ms in [1, 16] {
            let contacts = absolute_paths(csv, frame_ms);
            assert_eq!(contacts.len(), hits.len());
            for (path, hit) in contacts.iter().zip(hits) {
                assert!(
                    path.contains(&hit),
                    "missed {hit:?} with {frame_ms} ms polls"
                );
            }
            assert_eq!(contacts.last().unwrap().last(), Some(&[956, 882]));
        }
    }

    #[test]
    fn windows_v012_fx2_web_matches_closest_passes_and_lift_positions() {
        let csv = include_str!("../tests/fixtures/windows-v012/fx2-web.csv");
        // Target centre, first mapped point, Chrome's closest pass, lift point.
        // Chrome also showed the final pointer separately from the lower hit.
        let targets = [
            ([960, 540], [958, 461], [958, 543], [995, 522]),
            ([1440, 540], [1764, 544], [1441, 510], [1441, 508]),
            ([960, 270], [1093, 181], [961, 261], [935, 252]),
            ([480, 540], [97, 541], [485, 541], [480, 561]),
            ([960, 810], [958, 885], [960, 799], [960, 751]),
        ];
        for ms in [1, 8, 16, 33] {
            let contacts = absolute_paths(csv, ms);
            assert_eq!(contacts.len(), targets.len());
            for (path, ([cx, cy], start, hit, end)) in contacts.iter().zip(targets) {
                assert_eq!(path.first(), Some(&start), "touch at {cx},{cy} at {ms} ms");
                // The page keeps the first closest point, even as the finger moves on.
                let closest = path
                    .iter()
                    .min_by_key(|&&[x, y]| (x - cx).pow(2) + (y - cy).pow(2));
                assert_eq!(closest, Some(&hit), "target {cx},{cy} at {ms} ms");
                assert_eq!(path.last(), Some(&end), "lift at {cx},{cy} at {ms} ms");
            }
        }
    }

    const FX3_WEB: &str = include_str!("../tests/fixtures/windows-v012/fx3-web.csv");

    fn absolute_draw() -> Config {
        Config {
            mode: Mode::Absolute,
            draw: true,
            ..Config::default()
        }
    }

    // A new contact must position the pointer before pressing. A normal
    // stroke has no button transitions between that press and the lift.
    fn draw_path(stroke: &[Action]) -> Vec<[i32; 2]> {
        let [start, Action::LeftDown, path @ .., Action::LeftUp] = stroke else {
            panic!("Expected one complete stroke");
        };
        assert!(!path.is_empty());
        let mut pixels = Pixels::default();
        pixels.area.set_size([25; 2]);
        std::iter::once(start)
            .chain(path)
            .map(|&action| {
                let Action::Move(Mode::Absolute, xy) = action else {
                    panic!("Unexpected action {action:?}");
                };
                let [x, y] = pixels.map(Mode::Absolute, xy, [1920, 1080]);
                assert!((720..=1199).contains(&x) && (405..=674).contains(&y));
                [x, y]
            })
            .collect()
    }

    #[test]
    fn windows_v012_draw_lifts_between_the_two_canvas_strokes() {
        let csv = include_str!("../tests/fixtures/windows-v012/draw.csv");
        for frame_ms in [1, 16] {
            let strokes = replay_contacts(csv, absolute_draw(), frame_ms);
            assert_eq!(strokes.len(), 2);
            for stroke in strokes {
                draw_path(&stroke);
            }
        }
    }

    #[test]
    fn windows_v012_fx3_web_six_contacts_stay_in_the_centred_drawing_area() {
        // No keyboard input in the capture. Each contact alone draws one line.
        let endpoints = [
            ([839, 463], [1065, 487]),
            ([720, 558], [1083, 552]),
            ([757, 475], [1008, 458]),
            ([743, 550], [1079, 544]),
            ([720, 609], [1071, 600]),
            ([769, 651], [818, 446]),
        ];
        let rows = capture_rows(FX3_WEB).collect::<Vec<_>>();
        assert_eq!(rows.len(), 3033);
        let touches: Vec<_> = rows
            .iter()
            .filter(|(_, bytes)| bytes[1] == 102)
            .map(|(ms, _)| *ms)
            .collect();
        assert_eq!(
            touches,
            [
                0, 1728, 2145, 3811, 14_808, 15_454, 16_079, 16_766, 18_182, 18_890, 72_001, 84_726
            ]
        );
        for ms in [1, 8, 16, 33] {
            let contacts = replay_contacts(FX3_WEB, absolute_draw(), ms);
            assert_eq!(contacts.len(), endpoints.len());
            for (contact, (start, end)) in contacts.iter().zip(endpoints) {
                let path = draw_path(contact);
                assert_eq!(path.first(), Some(&start), "touch at {ms} ms polls");
                assert_eq!(path.last(), Some(&end), "lift at {ms} ms polls");
            }
        }
    }

    #[test]
    fn windows_v012_fx3_web_three_shift_holds_split_one_touch_into_four_strokes() {
        // The operator confirmed three Shift holds. Simulate their timing
        // on three moving parts of the last contact (72,001 to 84,726 ms).
        let shift = [73_011..74_011, 76_511..77_511, 81_011..82_011];
        for ms in [1, 8, 16, 33] {
            let plain = replay_contacts(FX3_WEB, absolute_draw(), ms);
            let shifted = replay_contacts_with_shift(FX3_WEB, absolute_draw(), ms, &shift);
            assert_eq!(shifted.len(), 6);
            assert_eq!(shifted[..5], plain[..5]);
            let path = draw_path(&plain[5]);
            let mut points = plain[5]
                .iter()
                .filter(|a| matches!(a, Action::Move(..)))
                .zip(&path);
            let mut pointer = None;
            let mut down = false;
            let mut transitions = Vec::new();
            for action in &shifted[5] {
                match *action {
                    Action::Move(Mode::Absolute, _) => {
                        // Lifting the pen must leave the whole trajectory intact.
                        let (expected, &pixel) = points.next().expect("extra movement");
                        assert_eq!(action, expected);
                        pointer = Some(pixel);
                    }
                    Action::LeftDown | Action::LeftUp => {
                        assert_eq!(
                            *action,
                            if down {
                                Action::LeftUp
                            } else {
                                Action::LeftDown
                            }
                        );
                        down = !down;
                        transitions.push(pointer.expect("move before button"));
                    }
                    _ => panic!("Unexpected action {action:?}"),
                }
            }
            assert!(points.next().is_none(), "missing movement");
            assert!(!down);
            assert_eq!(transitions.len(), 8);
            assert_eq!(transitions[0], path[0]);
            assert_eq!(transitions[7], *path.last().unwrap());
            // All four segments must contain actual movement.
            for [start, end] in transitions.as_chunks::<2>().0 {
                assert_ne!(start, end, "empty stroke at {ms} ms polls");
            }
            // Avoid exact Shift coordinates because the poll can land on
            // either side of an XY update. All three gaps cross over 100 px.
            let (gaps, _) = transitions[1..7].as_chunks::<2>();
            for (gap, direction) in gaps.iter().zip([1, -1, 1]) {
                assert!(
                    (gap[1][0] - gap[0][0]) * direction > 100,
                    "{gap:?} at {ms} ms"
                );
            }
        }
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
