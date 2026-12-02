//! New-game screen: seed, difficulty and the day-1 opening choice (GDD "Progression",
//! "Events, seasons and variation" difficulty table).

use crate::driver::{GameState, Speed};
use bevy_egui::egui;
use sim_core::NewGameConfig;
use sim_core::PlayerCommand;
use sim_core::domain::events::Difficulty;
use sim_core::domain::household::{HouseholdCommand, OpeningChoice};
use sim_engine::Engine;

/// What the player picked.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    /// Master seed.
    pub seed: u64,
    /// Difficulty.
    pub difficulty: Difficulty,
    /// Opening choice, submitted as the first command.
    pub opening: OpeningChoice,
}

/// Form fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    setup: Setup,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            setup: Setup {
                seed: NewGameConfig::default().seed,
                difficulty: Difficulty::Normal,
                opening: OpeningChoice::QuitJob,
            },
        }
    }
}

/// Draw the screen. Returns the setup when the player presses Start.
pub fn show(ui: &mut egui::Ui, form: &mut Form) -> Option<Setup> {
    let s = &mut form.setup;
    let mut start = false;
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        ui.heading("SimBnB: a B&B in Diemen");
        ui.label("A terraced family house, 124 m², an empty attic and €9,000 in savings.");
        ui.add_space(16.0);
    });
    egui::Grid::new("new_game")
        .num_columns(2)
        .spacing([16.0, 10.0])
        .show(ui, |ui| {
            ui.strong("Seed");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut s.seed).range(0..=u32::MAX as u64));
                ui.weak("Same seed and same choices give the same game.");
            });
            ui.end_row();

            ui.strong("Difficulty");
            ui.vertical(|ui| {
                for (d, label, effect) in [
                    (
                        Difficulty::Cosy,
                        "Cosy",
                        "fewer events (×0.7), 30% bad, fines halved with warnings",
                    ),
                    (
                        Difficulty::Normal,
                        "Normal",
                        "events ×1.0, 45% bad, full fines",
                    ),
                    (
                        Difficulty::Realistic,
                        "Realistic",
                        "events ×1.2, 55% bad, fines without warnings",
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut s.difficulty, d, label);
                        ui.weak(effect);
                    });
                }
            });
            ui.end_row();

            ui.strong("Opening choice");
            ui.vertical(|ui| {
                for (o, label, effect) in [
                    (
                        OpeningChoice::QuitJob,
                        "Quit your job",
                        "all your hours for the B&B; B&B income only",
                    ),
                    (
                        OpeningChoice::PartTimeJob,
                        "Keep a part-time job",
                        "about 25 h a week free; +€1,400 a month",
                    ),
                    (
                        OpeningChoice::PartnerPartTime,
                        "Partner goes part-time",
                        "all hours plus a helping partner; partner income −40%",
                    ),
                ] {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut s.opening, o, label);
                        ui.weak(effect);
                    });
                }
            });
            ui.end_row();
        });
    ui.add_space(16.0);
    if ui.button("Start the game").clicked() {
        start = true;
    }
    start.then(|| s.clone())
}

/// Start a new game from the setup: a fresh engine (same tuning), then the opening choice
/// as the first player command. The game starts paused.
pub fn start(game: &mut GameState, setup: &Setup) {
    let config = NewGameConfig {
        seed: setup.seed,
        difficulty: setup.difficulty,
        ..NewGameConfig::default()
    };
    let tuning = game.engine.tuning().clone();
    game.engine = Engine::new_game(config, tuning);
    game.speed = Speed::Paused;
    game.carry = 0.0;
    let _ = game.submit(PlayerCommand::Household(HouseholdCommand::ChooseOpening(
        setup.opening,
    )));
}
