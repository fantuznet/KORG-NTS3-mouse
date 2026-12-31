//! MIDI input discovery and bounded event delivery, adapted from
//! OpenTheremin Bridge's ports.rs and GUI monitor. See LICENSE and README.
use crate::input::{self, Inbox};
use anyhow::{Context, Result, anyhow, ensure};
use eframe::egui;
use midir::{Ignore, MidiInput, MidiInputConnection, MidiInputPort};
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

fn endpoints(input: &MidiInput) -> Result<Vec<(Port, MidiInputPort)>> {
    input
        .ports()
        .into_iter()
        .map(|port| {
            let name = sanitize_display_text(&input.port_name(&port)?);
            Ok((
                Port {
                    name,
                    id: port.id(),
                },
                port,
            ))
        })
        .collect()
}

pub fn inputs() -> Result<Vec<Port>> {
    let input = MidiInput::new(NAME).context("MIDI input unavailable")?;
    Ok(endpoints(&input)?.into_iter().map(|(p, _)| p).collect())
}

// A WinMM interface ID can identify several endpoints. Keep the device
// handle from this enumeration, and require exactly one ID + name match.
fn resolve<T>(selected: &Port, available: Vec<(Port, T)>) -> Result<T> {
    let mut matches = available.into_iter().filter(|(p, _)| p == selected);
    let (_, endpoint) = matches
        .next()
        .context("Input changed or disappeared. Refresh the list.")?;
    ensure!(
        matches.next().is_none(),
        "Duplicate MIDI input. Connect one kit at a time."
    );
    Ok(endpoint)
}

pub fn is_kit(name: &str) -> bool {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
        .contains("nts3")
}

pub fn suggested(ports: &[Port]) -> Option<usize> {
    let mut matches = ports.iter().enumerate().filter(|(_, p)| is_kit(&p.name));
    let (index, _) = matches.next()?;
    let Some((other, _)) = matches.next() else {
        return Some(index);
    };
    if matches.next().is_some() || ports[index].id != ports[other].id {
        return None;
    }
    // The Windows MIDI Services pair observed on the physical kit carries
    // controls on MIDIIN2. Never guess from the order or two generic matches.
    let pair = [index, other];
    pair.iter()
        .any(|&i| ports[i].name.eq_ignore_ascii_case("NTS-3 kaoss pad kit"))
        .then_some(())?;
    pair.into_iter().find(|&i| {
        ports[i]
            .name
            .eq_ignore_ascii_case("MIDIIN2 (NTS-3 kaoss pad kit)")
    })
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
        let endpoint = resolve(port, endpoints(&input)?)?;
        let (capture, inbox) = input::channel(Instant::now());
        let connection = input
            .connect(
                &endpoint,
                NAME,
                move |_, bytes, ()| {
                    if capture.receive_and_wake(Instant::now(), bytes) {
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
    fn prefer_only_the_known_windows_controller_pair_in_either_order() {
        let port = |name: &str| Port {
            name: name.into(),
            id: "shared".into(),
        };
        let mut ports = vec![
            port("NTS-3 kaoss pad kit"),
            port("Keyboard"),
            port("MIDIIN2 (NTS-3 kaoss pad kit)"),
        ];
        assert_eq!(suggested(&ports), Some(2));
        ports.reverse();
        assert_eq!(suggested(&ports), Some(0));
        ports.push(port("NTS-3 kaoss pad kit"));
        assert_eq!(suggested(&ports), None);
        ports.pop();
        ports[2].id = "other".into();
        assert_eq!(suggested(&ports), None);
        ports[2] = port("NTS-3 MIDI out");
        assert_eq!(suggested(&ports), None);
    }

    #[test]
    fn shared_id_still_opens_only_the_exact_selected_endpoint() {
        let first = Port {
            name: "NTS-3 kaoss pad kit".into(),
            id: "same".into(),
        };
        let second = Port {
            name: "MIDIIN2 (NTS-3 kaoss pad kit)".into(),
            id: "same".into(),
        };
        assert_eq!(
            resolve(&second, vec![(first.clone(), 0), (second.clone(), 1)]).unwrap(),
            1
        );
        assert!(resolve(&second, vec![(first, 0)]).is_err());
        let replaced = Port {
            id: "new".into(),
            ..second.clone()
        };
        assert!(resolve(&second, vec![(replaced, 0)]).is_err());
        assert!(resolve(&second, vec![(second.clone(), 0), (second.clone(), 1)]).is_err());
    }

    #[test]
    fn strip_driver_control_characters() {
        assert_eq!(sanitize_display_text(" NTS-3\tMIDI\0hidden"), "NTS-3 MIDI");
    }
}
