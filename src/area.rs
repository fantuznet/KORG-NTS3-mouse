//! Drawing rectangle in normalized display coordinates, measured from the top left.
use crate::pad::{Config, Mode};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Area {
    size: [u8; 2],
    center: [f32; 2],
}

impl Default for Area {
    fn default() -> Self {
        Self {
            size: [100; 2],
            center: [0.5; 2],
        }
    }
}

fn unit(value: f32) -> f32 {
    if value.is_nan() {
        0.5
    } else {
        value.clamp(0., 1.)
    }
}

impl Area {
    pub fn size(self) -> [u8; 2] {
        self.size
    }

    pub fn set_size(&mut self, percent: [u8; 2]) {
        self.size = percent.map(|n| n.clamp(10, 100));
        self.place(self.center);
    }

    pub fn center(self) -> [f32; 2] {
        self.center
    }

    pub fn place(&mut self, center: [f32; 2]) {
        self.center = std::array::from_fn(|i| {
            let half = f32::from(self.size[i]) / 200.;
            unit(center[i]).clamp(half, 1. - half)
        });
    }

    pub fn map(self, point: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|i| {
            let p = unit(point[i]);
            if self.size[i] == 100 {
                // Avoid losing precision by subtracting and adding 0.5.
                p
            } else {
                let scale = f32::from(self.size[i]) / 100.;
                (self.center[i] + (p - 0.5) * scale).clamp(0., 1.)
            }
        })
    }

    pub fn for_mode(self, cfg: Config) -> Self {
        if cfg.draw && cfg.mode == Mode::Absolute {
            self
        } else {
            Self::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn resize_preserves_the_center_until_an_edge_would_leave_the_screen() {
        let mut a = Area::default();
        assert_eq!(a.center(), [0.5; 2]);
        a.set_size([0, 255]);
        assert_eq!(a.size(), [10, 100]);
        a.set_size([25, 50]);
        a.place([0.25, 0.75]);
        assert_eq!(a.map([0.; 2]), [0.125, 0.5]);
        assert_eq!(a.map([1.; 2]), [0.375, 1.]);
        a.set_size([50, 25]);
        assert_eq!(a.center(), [0.25, 0.75]);
        a.set_size([75, 75]);
        assert_eq!(a.center(), [0.375, 0.625]);
        a.set_size([100; 2]);
        assert_eq!(a, Area::default());
    }

    #[test]
    fn only_absolute_drawing_uses_the_rectangle() {
        let mut a = Area::default();
        a.set_size([25, 75]);
        a.place([f32::NEG_INFINITY, f32::INFINITY]);
        assert_eq!(a.center(), [0.125, 0.625]);
        assert_eq!(a.map([f32::NAN; 2]), a.center());
        for (mode, draw, expected) in [
            (Mode::Relative, false, Area::default()),
            (Mode::Relative, true, Area::default()),
            (Mode::Absolute, false, Area::default()),
            (Mode::Absolute, true, a),
        ] {
            assert_eq!(
                a.for_mode(Config {
                    mode,
                    draw,
                    ..Config::default()
                }),
                expected
            );
        }
    }

    proptest! {
        #[test]
        fn full_display_is_bit_exact(point in prop::array::uniform2(0.0f32..=1.0)) {
            prop_assert_eq!(Area::default().map(point).map(f32::to_bits), point.map(f32::to_bits));
        }

        #[test]
        fn independent_axes_stay_inside_the_display(
            size in any::<[u8; 2]>(), center in any::<[f32; 2]>(), point in any::<[f32; 2]>()
        ) {
            let mut a = Area::default();
            a.set_size(size);
            a.place(center);
            let lo = a.map([0.; 2]);
            let hi = a.map([1.; 2]);
            let mapped = a.map(point);
            for i in 0..2 {
                prop_assert!(0. <= lo[i] && hi[i] <= 1.);
                prop_assert!((lo[i]..=hi[i]).contains(&mapped[i]));
                let span = f32::from(size[i].clamp(10, 100)) / 100.;
                prop_assert!((hi[i] - lo[i] - span).abs() <= f32::EPSILON);
            }
        }
    }
}
