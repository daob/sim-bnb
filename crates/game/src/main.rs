//! SimBnB game binary (native and wasm).
//!
//! Layout: [`driver`] runs the simulation at the chosen speed; [`ui`] draws egui panels,
//! one file per panel so UI tickets do not collide. The house view (Bevy 2D) comes in
//! ticket UI-3.

mod driver;
mod persist;
mod ui;

use bevy::prelude::*;
use bevy_egui::{EguiPlugin, EguiPrimaryContextPass};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "SimBnB".into(),
                canvas: Some("#simbnb".into()),
                fit_canvas_to_parent: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .insert_resource(driver::GameState::new_default())
        .init_resource::<persist::Persist>()
        .add_systems(Startup, setup)
        .add_systems(Update, (driver::advance, persist::poll))
        .add_systems(EguiPrimaryContextPass, ui::draw)
        .run();
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
}
