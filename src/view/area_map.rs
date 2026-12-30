//! A schematic of the main display. This never reads the screen or moves
//! the system pointer. The adjacent preview still represents the whole pad.
use super::{
    Align2, Color, FontId, INK, MINT, OFF, ORANGE, Rect, Sense, Stroke, Ui, at, egui, pos2, small,
    vec2,
};
use crate::area::Area;

pub(super) fn controls(ui: &mut Ui, area: &mut Area) {
    ui.horizontal_wrapped(|ui| {
        ui.label(small("AREA"));
        let mut size = area.size();
        for (label, percent) in [("Full", 100), ("50%", 50), ("25%", 25)] {
            ui.selectable_value(&mut size, [percent; 2], label);
        }
        ui.separator();
        for (label, dimension) in ["Width", "Height"].into_iter().zip(&mut size) {
            ui.label(label);
            ui.add(
                egui::DragValue::new(dimension)
                    .range(10..=100)
                    .suffix("%")
                    .speed(0.5),
            )
            .on_hover_text("Drag or type a percentage of the main display.");
        }
        if size != area.size() {
            area.set_size(size);
        }
        if ui
            .add_enabled(area.center() != [0.5; 2], egui::Button::new("Centre"))
            .clicked()
        {
            area.place([0.5; 2]);
        }
    });
}

fn screen(panel: Rect) -> Rect {
    let w = panel.width() - 28.;
    Rect::from_center_size(panel.center(), vec2(w, w * 9. / 16.))
}

pub(super) fn display(ui: &Ui, panel: Rect, area: &mut Area, pointer: [f32; 2], live: bool) {
    let map = screen(panel);
    let full = area.size() == [100; 2];
    if !live && !full {
        let response = ui
            .interact(map, ui.id().with("place_area"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::Move)
            .on_hover_text("Click or drag to place the centre of the drawing area.");
        if (response.clicked() || response.dragged())
            && let Some(p) = response.interact_pointer_pos()
        {
            let relative = (p - map.min) / map.size();
            area.place([relative.x, relative.y]);
        }
    }
    let painter = ui.painter();
    let accent = if live { ORANGE } else { MINT };
    let bounds = Rect::from_min_max(at(map, area.map([0.; 2])), at(map, area.map([1.; 2])));
    painter.rect_filled(panel, 10., INK);
    painter.text(
        pos2(panel.left() + 14., map.top() - 17.),
        Align2::LEFT_CENTER,
        "MAIN DISPLAY",
        FontId::monospace(12.),
        Color::WHITE,
    );
    painter.text(
        pos2(panel.right() - 14., map.top() - 17.),
        Align2::RIGHT_CENTER,
        if live { "LOCKED" } else { "MAP" },
        FontId::monospace(11.),
        accent,
    );
    painter.rect_filled(map, 3., Color::from_rgb(55, 74, 89));
    painter.rect_filled(bounds, 2., OFF);
    for i in 1..4 {
        let t = i as f32 / 4.;
        let grid = Stroke::new(1.0_f32, Color::from_black_alpha(34));
        painter.line_segment([at(map, [t, 0.]), at(map, [t, 1.])], grid);
        painter.line_segment([at(map, [0., t]), at(map, [1., t])], grid);
    }
    painter.rect_stroke(
        bounds,
        2.,
        Stroke::new(2.0_f32, accent),
        egui::StrokeKind::Inside,
    );
    let dot = at(map, area.map(pointer));
    painter.circle_filled(dot, 4.5, INK);
    painter.circle_filled(dot, 2.5, accent);
    let hint = if live {
        "Stop to adjust"
    } else if full {
        "Full display"
    } else {
        "Drag to position"
    };
    painter.text(
        pos2(panel.center().x, map.bottom() + 17.),
        Align2::CENTER_CENTER,
        hint,
        FontId::proportional(13.),
        Color::WHITE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton, RawInput};

    #[test]
    fn screen_map_can_move_in_preview_but_is_inert_while_live() {
        for live in [false, true] {
            let mut area = Area::default();
            area.set_size([25, 50]);
            let ctx = egui::Context::default();
            let panel = Rect::from_min_size(pos2(20., 20.), vec2(196., 165.));
            let pos = screen(panel).right_bottom() - vec2(1., 1.);
            for pressed in [None, Some(true), Some(false)] {
                let mut input = RawInput::default();
                if let Some(pressed) = pressed {
                    input.events.push(Event::PointerMoved(pos));
                    input.events.push(Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    });
                }
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default()
                        .show(ctx, |ui| display(ui, panel, &mut area, [0.5; 2], live));
                });
            }
            assert_eq!(area.center(), if live { [0.5; 2] } else { [0.875, 0.75] });
        }
    }
}
