//! MIDI input discovery and bounded event delivery, adapted from
//! OpenTheremin Bridge's ports.rs and GUI monitor. See LICENSE and README.
use crate::input::{self, Inbox};
use anyhow::{Context, Result, anyhow, ensure};
use eframe::egui;
use midir::{Ignore, MidiInput, MidiInputConnection};
use std::time::Instant;

const NAME: &str = "NTS-3 Mouse";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Port {
    pub name: String,
    id: String,
}

fn sanitize_display_text(value: &str) -> String {
    value
        .split('\0')
        .next()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

pub fn inputs() -> Result<Vec<Port>> {
    let input = MidiInput::new(NAME).context("MIDI input unavailable")?;
    input
        .ports()
        .iter()
        .map(|port| {
            let name = sanitize_display_text(&input.port_name(port)?);
            Ok(Port {
                name,
                id: port.id(),
            })
        })
        .collect()
}

pub fn suggested(ports: &[Port]) -> Option<usize> {
    let mut matches = ports.iter().enumerate().filter(|(_, p)| {
        p.name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .collect::<String>()
            .to_ascii_lowercase()
            .contains("nts3")
    });
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

pub struct Connection {
    _input: MidiInputConnection<()>,
    pub inbox: Inbox,
    pub port: Port,
}

impl Connection {
    pub fn open(port: &Port, ctx: egui::Context) -> Result<Self> {
        let mut input = MidiInput::new(NAME)?;
        // Let the health check observe realtime traffic. Only parsed control
        // changes and program changes ever enter the bounded queue.
        input.ignore(Ignore::Sysex);
        let endpoint = input
            .find_port_by_id(&port.id)
            .context("Input disappeared. Refresh the list.")?;
        ensure!(
            sanitize_display_text(&input.port_name(&endpoint)?) == port.name,
            "Input changed. Refresh the list."
        );
        let (capture, inbox) = input::channel(Instant::now());
        let connection = input
            .connect(
                &endpoint,
                NAME,
                move |_, bytes, ()| {
                    if capture.receive(Instant::now(), bytes) {
                        ctx.request_repaint();
                    }
                },
                (),
            )
            .map_err(|e| anyhow!("Cannot open MIDI input. {e}"))?;
        Ok(Self {
            _input: connection,
            inbox,
            port: port.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_suggest_one_matching_input() {
        let mut ports = vec![Port {
            name: "Keys".into(),
            id: "abc".into(),
        }];
        assert_eq!(suggested(&ports), None);
        ports.push(Port {
            name: "KORG NTS-3 MIDI IN".into(),
            id: "1".into(),
        });
        assert_eq!(suggested(&ports), Some(1));
        ports.push(Port {
            name: "NTS3".into(),
            id: "2".into(),
        });
        assert_eq!(suggested(&ports), None);
    }

    #[test]
    fn strip_driver_control_characters() {
        assert_eq!(sanitize_display_text(" NTS-3\tMIDI\0hidden"), "NTS-3 MIDI");
    }
}
