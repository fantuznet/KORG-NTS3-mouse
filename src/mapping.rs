//! Route coarse NTS-3 controls independently of desktop pointer settings.
use crate::pad::{Config, GROUPS, Message};
use anyhow::{Result, ensure};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mapping {
    /// MIDI output channel, numbered 1 through 16.
    pub channel: u8,
    /// Output controllers for X, Y, FX DEPTH and touch. None disables a route.
    pub targets: [Option<u8>; 4],
}

impl Default for Mapping {
    fn default() -> Self {
        Self {
            channel: 1,
            targets: [Some(12), Some(13), Some(14), Some(102)],
        }
    }
}

impl Mapping {
    pub fn validate(&self) -> Result<()> {
        ensure!(
            (1..=16).contains(&self.channel),
            "Choose a MIDI output channel from 1 to 16."
        );
        ensure!(
            self.targets.iter().any(Option::is_some),
            "Enable at least one MIDI control."
        );
        for (i, &target) in self.targets.iter().enumerate() {
            if let Some(cc) = target {
                ensure!(cc <= 119, "Use output CC numbers from 0 to 119.");
                ensure!(
                    !self.targets[..i].contains(&target),
                    "Output CC {cc} is assigned more than once."
                );
            }
        }
        Ok(())
    }

    fn packet(&self, slot: usize, value: u8) -> Option<[u8; 3]> {
        let target = self.targets[slot]?;
        self.validate().ok()?;
        Some([0xb0 | (self.channel - 1), target, value])
    }

    pub fn map(&self, cfg: Config, msg: Message) -> Option<[u8; 3]> {
        let Message::Cc { ch, cc, value } = msg else {
            return None;
        };
        if ch != cfg.channel || !(1..=16).contains(&ch) || cfg.group >= GROUPS.len() || value > 127
        {
            return None;
        }
        let slot = if cc == cfg.touch() {
            3
        } else {
            match cc.checked_sub(cfg.base())? {
                n @ 0..=2 => usize::from(n),
                _ => return None,
            }
        };
        self.packet(slot, value)
    }

    pub fn neutral_touch(&self) -> Option<[u8; 3]> {
        self.packet(3, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(ch: u8, cc: u8, value: u8) -> Message {
        Message::Cc { ch, cc, value }
    }

    #[test]
    fn default_routes_total_fx_unchanged() {
        let mapping = Mapping::default();
        mapping.validate().unwrap();
        for cc in [12, 13, 14, 102] {
            for value in 0..=127 {
                assert_eq!(
                    mapping.map(Config::default(), control(1, cc, value)),
                    Some([0xb0, cc, value])
                );
            }
        }
        assert_eq!(mapping.neutral_touch(), Some([0xb0, 102, 0]));
    }

    #[test]
    fn each_group_routes_only_the_selected_channel_and_four_controllers() {
        let mapping = Mapping {
            channel: 16,
            targets: [Some(0), Some(119), Some(7), Some(32)],
        };
        for (group, sources) in [
            [12, 13, 14, 102],
            [16, 17, 18, 104],
            [20, 21, 22, 108],
            [24, 25, 26, 112],
            [28, 29, 30, 116],
        ]
        .into_iter()
        .enumerate()
        {
            let cfg = Config {
                channel: 9,
                group,
                flip_y: true,
                flip_depth: true,
                smooth: true,
                ..Config::default()
            };
            for cc in 0..=127 {
                let expected = sources
                    .iter()
                    .position(|&source| source == cc)
                    .map(|i| [0xbf, [0, 119, 7, 32][i], 39]);
                assert_eq!(mapping.map(cfg, control(9, cc, 39)), expected);
                assert_eq!(mapping.map(cfg, control(16, cc, 39)), None);
            }
            assert_eq!(mapping.map(cfg, Message::Program(9)), None);
            assert_eq!(
                mapping.map(cfg, control(9, sources[3], 0)),
                mapping.neutral_touch()
            );
        }
        assert_eq!(mapping.neutral_touch(), Some([0xbf, 32, 0]));
        for raw in [&[0xf8][..], &[0xfe], &[0x90, 12, 64]] {
            assert_eq!(
                Message::parse(raw).and_then(|m| mapping.map(Config::default(), m)),
                None
            );
        }
    }

    #[test]
    fn disabled_routes_are_silent_including_touch_cleanup() {
        let mapping = Mapping {
            channel: 2,
            targets: [None, None, Some(0), None],
        };
        mapping.validate().unwrap();
        for cc in [12, 13, 102] {
            assert_eq!(mapping.map(Config::default(), control(1, cc, 127)), None);
        }
        assert_eq!(
            mapping.map(Config::default(), control(1, 14, 0)),
            Some([0xb1, 0, 0])
        );
        assert_eq!(mapping.neutral_touch(), None);
    }

    #[test]
    fn malformed_source_configuration_and_data_are_ignored() {
        let mapping = Mapping::default();
        for (channel, group, value) in [(0, 0, 1), (17, 0, 1), (1, GROUPS.len(), 1), (1, 0, 128)] {
            let cfg = Config {
                channel,
                group,
                ..Config::default()
            };
            assert_eq!(mapping.map(cfg, control(channel, 12, value)), None);
        }
    }

    #[test]
    fn invalid_mappings_never_emit_packets() {
        for (channel, targets) in [
            (0, Mapping::default().targets),
            (17, Mapping::default().targets),
            (1, [None; 4]),
            (1, [Some(7), None, None, Some(7)]),
            (1, [Some(120), None, None, Some(1)]),
            (1, [Some(0), Some(255), None, Some(2)]),
        ] {
            let mapping = Mapping { channel, targets };
            assert!(mapping.validate().is_err());
            assert_eq!(mapping.map(Config::default(), control(1, 12, 127)), None);
            assert_eq!(mapping.neutral_touch(), None);
        }
    }
}
