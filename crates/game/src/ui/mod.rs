//! egui panels. One module per panel; each exposes `fn show(ui, game)`.

mod feed;
mod top_bar;

use crate::driver::GameState;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};

/// Draw all panels.
pub fn draw(mut contexts: EguiContexts, mut game: ResMut<GameState>) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut root = egui::Ui::new(
        ctx.clone(),
        "simbnb_root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    egui::Panel::top("top_bar").show(&mut root, |ui| top_bar::show(ui, &mut game));
    egui::Panel::right("feed")
        .default_size(280.0)
        .show(&mut root, |ui| feed::show(ui, &game));
    egui::CentralPanel::default().show(&mut root, |ui| {
        ui.heading("Your B&B");
        ui.label("Panels for bookings, house, family, money and reviews arrive in UI-1/UI-2.");
    });
    Ok(())
}
