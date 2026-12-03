//! "Game" menu: save, load, export and import (SAV-1). The work is in [`crate::persist`].

use crate::driver::GameState;
use crate::persist::Persist;
use bevy_egui::egui;

/// The menu button and the last result. `in_game` is false on the new-game screen, where
/// there is nothing to save yet.
pub fn menu(ui: &mut egui::Ui, game: &mut GameState, persist: &mut Persist, in_game: bool) {
    ui.menu_button("Game", |ui| {
        if in_game
            && ui
                .button("Save")
                .on_hover_text("Save this game in this browser (or the save folder)")
                .clicked()
        {
            persist.save(game);
            ui.close();
        }
        if ui
            .button("Load")
            .on_hover_text("Load the saved game")
            .clicked()
        {
            persist.load();
            ui.close();
        }
        ui.separator();
        if in_game
            && ui
                .button("Export…")
                .on_hover_text("Download the game as a .simbnb file")
                .clicked()
        {
            persist.export(game);
            ui.close();
        }
        if cfg!(not(target_arch = "wasm32")) {
            ui.add(egui::TextEdit::singleline(&mut persist.import_path).desired_width(260.0));
        }
        if ui
            .button("Import…")
            .on_hover_text("Load a .simbnb file")
            .clicked()
        {
            persist.import();
            ui.close();
        }
    });
    if persist.busy() {
        ui.spinner();
    }
    match persist.status() {
        Some(Ok(m)) => {
            ui.weak(m.as_str());
        }
        Some(Err(e)) => {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
        }
        None => {}
    }
}
