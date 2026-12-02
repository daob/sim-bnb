//! Top bar: date, time, speed, cash, rating, harmony.

use crate::driver::{GameState, Speed};
use bevy_egui::egui;

/// Draw the top bar.
pub fn show(ui: &mut egui::Ui, game: &mut GameState) {
    let w = game.engine.world();
    let now = w.now();
    let date = w.date();
    let cash = w.cash();
    let rating = w.stay.rating;
    let harmony = w.household.household_harmony();
    ui.horizontal(|ui| {
        ui.strong("SimBnB");
        ui.separator();
        ui.label(format!(
            "{} {:?} {:02}:{:02}",
            date,
            date.weekday(),
            now.hour(),
            now.minute()
        ));
        ui.separator();
        for (label, s) in [
            ("⏸", Speed::Paused),
            ("1×", Speed::X1),
            ("2×", Speed::X2),
            ("4×", Speed::X4),
            ("⏩", Speed::Fast),
        ] {
            if ui.selectable_label(game.speed == s, label).clicked() {
                game.speed = s;
            }
        }
        ui.separator();
        ui.label(format!("Cash {cash}"));
        ui.label(format!("Rating {rating:.1}"));
        ui.label(format!("Family {harmony:.0}"));
    });
}
