//! Event feed: the most recent simulation events.

use crate::driver::GameState;
use bevy_egui::egui;

/// Draw the feed.
pub fn show(ui: &mut egui::Ui, game: &GameState) {
    ui.heading("What happened");
    egui::ScrollArea::vertical().show(ui, |ui| {
        for e in game
            .engine
            .feed()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .take(100)
        {
            ui.label(format!("{:?}", e.kind));
        }
    });
}
