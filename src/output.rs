//! Explicit MIDI destinations. Never auto-connect or fall back to another port.
use anyhow::{Context, Result, anyhow, ensure};
use midir::{MidiOutput, MidiOutputConnection, MidiOutputPort};

const NAME: &str = "NTS-3 Mouse";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub name: String,
    id: String,
}

fn display_name(name: &str) -> String {
    name.split('\0')
        .next()
        .unwrap_or_default()
        .replace(char::is_control, " ")
        .trim()
        .to_owned()
}

fn endpoints(output: &MidiOutput) -> Result<Vec<(Destination, MidiOutputPort)>> {
    output
        .ports()
        .into_iter()
        .map(|port| {
            let dest = Destination {
                name: display_name(&output.port_name(&port)?),
                id: port.id(),
            };
            Ok((dest, port))
        })
        .collect()
}

pub fn destinations() -> Result<Vec<Destination>> {
    let output = MidiOutput::new(NAME).context("MIDI output unavailable")?;
    Ok(endpoints(&output)?.into_iter().map(|(d, _)| d).collect())
}

// Compare recognizable aliases for loop prevention only. Opening a port
// requires the exact, unique selection below. External routing is invisible.
fn route_key(name: &str) -> String {
    let label = display_name(name).to_lowercase();
    // ALSA appends a client:port address that can differ by direction.
    let label = match label.rsplit_once(' ') {
        Some((title, address))
            if address
                .split_once(':')
                .is_some_and(|(c, p)| c.parse::<u32>().is_ok() && p.parse::<u32>().is_ok()) =>
        {
            title
        }
        _ => label.as_str(),
    };
    let mut key = String::new();
    let mut direction = false;
    for word in label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        // WinMM can wrap a port as MIDIIN2 (name) or MIDIOUT2 (name).
        let stem = word.trim_end_matches(|c: char| c.is_ascii_digit());
        if matches!(
            stem,
            "in" | "out" | "input" | "output" | "midiin" | "midiout" | "midiinput" | "midioutput"
        ) {
            direction = true;
            continue;
        }
        if !(word == "midi" || direction && stem.is_empty()) {
            key.push_str(word);
        }
        direction = false;
    }
    key
}

pub fn safe_route(source: &str, dest: &Destination) -> bool {
    let input = route_key(source);
    let output = route_key(&dest.name);
    !input.is_empty() && !output.is_empty() && !output.contains("nts3") && input != output
}

fn resolve<T>(selected: &Destination, available: Vec<(Destination, T)>) -> Result<T> {
    // Two identical labels are ambiguous to the person making the selection.
    // Distinct labels can share an interface ID on Windows. Some WinMM
    // software outputs report an empty ID. Match the whole pair, including
    // an empty ID, and never accept a replacement with a different ID.
    let mut matches = available
        .into_iter()
        .filter(|(port, _)| port.name.eq_ignore_ascii_case(&selected.name));
    let (port, endpoint) = matches
        .next()
        .context("MIDI output disappeared. Refresh the list.")?;
    ensure!(
        matches.next().is_none(),
        "Multiple MIDI outputs have that name. Choose a unique output."
    );
    ensure!(&port == selected, "MIDI output changed. Refresh the list.");
    Ok(endpoint)
}

fn check_cc(msg: &[u8; 3]) -> Result<()> {
    ensure!(
        matches!(*msg, [0xb0..=0xbf, 0..=119, 0..=127]),
        "Only MIDI control changes 0–119 can be forwarded."
    );
    Ok(())
}

pub struct Route {
    pub port: Destination,
    connection: MidiOutputConnection,
}

impl Route {
    pub fn open(source: &str, dest: &Destination) -> Result<Self> {
        ensure!(
            safe_route(source, dest),
            "Choose a named output separate from the input and the NTS-3."
        );
        let output = MidiOutput::new(NAME).context("MIDI output unavailable")?;
        let endpoint = resolve(dest, endpoints(&output)?)?;
        let connection = output
            .connect(&endpoint, NAME)
            .map_err(|e| anyhow!("Cannot open MIDI output. {e}"))?;
        Ok(Self {
            port: dest.clone(),
            connection,
        })
    }

    pub fn send(&mut self, msg: &[u8; 3]) -> Result<()> {
        check_cc(msg)?;
        self.connection.send(msg).context("MIDI output failed")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(name: &str, id: &str) -> Destination {
        Destination {
            name: name.into(),
            id: id.into(),
        }
    }

    #[test]
    fn reject_kit_aliases_and_unnamed_routes() {
        for name in [
            "NTS-3",
            "MIDIOUT2 (Korg NTS 3)",
            "nts_3:KAOSS 20:0",
            "  ",
            "???",
        ] {
            assert!(!safe_route("Input A", &port(name, "1")));
        }
        assert!(!safe_route("", &port("DAW", "1")));
        assert!(safe_route("MIDIIN2 (NTS-3)", &port("IAC Bus 1", "1")));
        assert_eq!(display_name("  Bus\tA\0hidden"), "Bus A");
    }

    #[test]
    fn empty_driver_id_still_requires_a_unique_unchanged_label_and_id() {
        let synth = port("Microsoft GS Wavetable Synth", "");
        let bus = port("Studio Bus", "");
        assert!(safe_route("MIDIIN2 (NTS-3 kaoss pad kit)", &synth));
        assert_eq!(
            resolve(&synth, vec![(bus, 0), (synth.clone(), 1)]).unwrap(),
            1
        );
        assert!(resolve(&synth, vec![(synth.clone(), 1), (synth.clone(), 2)]).is_err());
        assert!(resolve(&synth, vec![(port(&synth.name, "new id"), 2)]).is_err());
        assert!(!safe_route(
            "MIDIIN2 (NTS-3)",
            &port("MIDIOUT2 (NTS-3)", "")
        ));
    }

    #[test]
    fn reject_feedback_across_driver_naming_conventions() {
        for (input, output) in [
            ("Loop-A", "Loop A"),
            ("MIDIIN2 (Loop A)", "MIDIOUT2 (loop-a)"),
            ("MIDI IN 2 (Loop A)", "Loop A"),
            ("Bus:Bus MIDI Input 20:0", "Bus:Bus MIDI Output 20:1"),
            ("IAC Driver Bus 1", "iac driver bus 1"),
        ] {
            assert!(!safe_route(input, &port(output, "1")));
        }
        assert!(safe_route(
            "IAC Driver Bus 1",
            &port("IAC Driver Bus 2", "2")
        ));
    }

    #[test]
    fn resolve_only_the_selected_unique_name_and_id() {
        let selected = port("Bus A", "shared");
        let other = port("Bus B", "shared");
        let replaced = port("Bus A", "another");
        let available = vec![(other.clone(), 0), (selected.clone(), 1)];
        assert_eq!(resolve(&selected, available).unwrap(), 1);
        assert!(resolve(&selected, vec![(other, 0)]).is_err());
        assert!(resolve(&selected, vec![(replaced.clone(), 0)]).is_err());
        assert!(resolve(&selected, vec![(selected.clone(), 0), (replaced, 1)]).is_err());
        assert!(
            resolve(
                &selected,
                vec![(selected.clone(), 0), (selected.clone(), 1)]
            )
            .is_err()
        );
    }

    #[test]
    fn accept_only_well_formed_cc_and_exclude_channel_mode() {
        for channel in 0..16 {
            assert!(check_cc(&[0xb0 | channel, 0, 0]).is_ok());
            assert!(check_cc(&[0xb0 | channel, 119, 127]).is_ok());
            for cc in 120..=255 {
                assert!(check_cc(&[0xb0 | channel, cc, 0]).is_err());
            }
        }
        for msg in [[0x90, 12, 0], [0xb0, 12, 128], [0xf0, 12, 0], [0xf8, 0, 0]] {
            assert!(check_cc(&msg).is_err());
        }
    }
}
