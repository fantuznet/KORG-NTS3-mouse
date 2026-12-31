//! Session-only check for the NTS-3's pad + effect gestures.
use super::{
    Color, Frame, GREEN, INK, MINT, MUTED, ORANGE, RichText, Ui, control, egui, small, vec2,
};
use crate::gestures::Gestures;

const ROWS: [(&str, &str, &str); 5] = [
    ("FX1", "Relative mouse", "CC105"),
    ("FX2", "Absolute mouse", "CC109"),
    ("FX3", "Draw", "CC113"),
    ("FX4", "MIDI", "CC117"),
    ("PERFORM", "Neutral", "CC103"),
];

pub(super) fn indicator(ui: &mut Ui, g: &Gestures, live: bool) {
    let text = if live {
        "To switch, choose Switch layout before touching, or start in the pad’s top-left corner."
    } else {
        g.status()
    };
    ui.label(RichText::new(text).size(13.).color(if live { INK } else { GREEN }))
        .on_hover_text("During live output the top-left eighth of the physical pad in each direction is reserved. Flip Y does not change this corner. Starting elsewhere may draw or send MIDI.");
}

fn readings(ui: &mut Ui, g: &Gestures) {
    let width = ui.available_width();
    egui::Grid::new("gesture-readings")
        .num_columns(5)
        .striped(true)
        .min_col_width(66.)
        .min_row_height(22.)
        .spacing(vec2(((width - 448.) / 4.).clamp(10., 65.), 4.))
        .show(ui, |ui| {
            for title in ["BUTTON", "LAYOUT", "SIGNAL", "LIVE STATE", "CHECK"] {
                ui.label(small(title));
            }
            ui.end_row();
            for (i, (button, layout, signal)) in ROWS.iter().enumerate() {
                let passes = g.progress(i);
                let (state, color) = if g.active(i) {
                    (if i == 4 { "HOLD" } else { "Frozen" }, INK)
                } else if i < 4 && g.module_on(i) == Some(false) {
                    ("Module off", MUTED)
                } else if passes > 0 {
                    ("Released", GREEN)
                } else if i < 4 && g.module_on(i) == Some(true) {
                    ("Module on", GREEN)
                } else {
                    ("Waiting", MUTED)
                };
                ui.strong(*button);
                ui.label(*layout);
                ui.label(RichText::new(*signal).monospace().size(13.).color(MUTED));
                let label = RichText::new(state).color(color);
                if g.active(i) {
                    ui.label(label.strong().background_color(ORANGE));
                } else {
                    ui.label(label);
                }
                if passes == 2 {
                    ui.label(RichText::new("Verified").strong().color(GREEN));
                } else if i == 4 && g.enabled() {
                    ui.label(small("STOP"));
                } else if g.enabled() {
                    ui.label(small("LOCKED"));
                } else {
                    ui.label(format!("{passes} / 2"));
                }
                ui.end_row();
            }
        });
}

/// The guide never changes a layout or starts an output. The only action
/// offered here is explicit confirmation of the verified shortcuts.
pub(super) fn guide(ui: &mut Ui, g: &Gestures, channel: u8) -> bool {
    let title = if g.enabled() {
        "SELECT A LAYOUT"
    } else {
        "CHECK GESTURES"
    };
    Frame::new()
        .fill(INK)
        .corner_radius(10)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 5.;
            ui.label(RichText::new(format!("{title}     /     CH {channel}     /     OUTPUT OFF"))
                .size(12.).strong().color(MINT));
            ui.label(RichText::new(g.status()).size(17.).strong().color(Color::WHITE));
            let hint = if g.enabled() {
                "Each layout opens in preview. Pad + PERFORM always returns to Neutral."
            } else {
                "Mute audio in Perform mode. These gestures change the sound. An FX module must be on."
            };
            ui.label(RichText::new(hint).color(Color::WHITE));
        });
    ui.add_space(4.);
    if !g.enabled() {
        ui.label("Touch the pad and tap one lit FX key or PERFORM. Lift, then long-press the same key and release it with the pad clear. Complete two passes for each shortcut you want.");
    }
    ui.add_space(3.);
    readings(ui, g);
    ui.separator();
    if g.enabled() {
        ui.label("To clear a freeze or HOLD, lift and long-press the blinking key, then release. If prompted after HOLD, swipe once and lift.");
        ui.label(small(
            "To add shortcuts, exit FX layouts and run Pad + FX again.",
        ));
        false
    } else {
        ui.horizontal_wrapped(|ui| {
            let use_verified = ui.add_enabled(g.can_enable(),
                control("Use verified gestures", GREEN, 182.))
                .on_disabled_hover_text("Verify at least one FX key, then clear all freezes and HOLD and lift off the pad.")
                .clicked();
            ui.label("Verify at least one FX key. HOLD always stops output.");
            use_verified
        }).inner
    }
}
