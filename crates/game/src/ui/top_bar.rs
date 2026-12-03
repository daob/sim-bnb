//! Top bar: date, time, speed, cash, rating, harmony, and the "AI guests" switch.

use crate::driver::{GameState, Speed};
use bevy_egui::egui;
use narrator::Source;
use narrator_webllm::Phase;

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
        for (label, s, tip) in [
            ("⏸", Speed::Paused, "Pause"),
            ("1×", Speed::X1, "A game day per minute"),
            ("2×", Speed::X2, "A game day per 30 seconds"),
            ("4×", Speed::X4, "A game day per 15 seconds"),
            (
                "⏩",
                Speed::Fast,
                "Skip ahead (two days per second) until something needs you: a decision, \
                 a booking request, or a task running late",
            ),
        ] {
            if ui
                .selectable_label(game.speed == s, label)
                .on_hover_text(tip)
                .clicked()
            {
                game.speed = s;
            }
        }
        ui.checkbox(&mut game.pause_on_request, "Pause on requests")
            .on_hover_text(
                "Pause when a guest asks for a room. Requests expire after 24 game hours \
                 (a minute at 1×). Skipping ahead always stops for requests.",
            );
        ui.separator();
        ui.label(format!("Cash {cash}"));
        ui.label(format!("Rating {rating:.1}"));
        ui.label(format!("Family {harmony:.0}"));
        ui.separator();
        ai_guests(ui, game);
    });
}

/// "AI guests" switch with model status and download progress (NAR-2). Off by default: the
/// model is a large one-time download, and the game is complete with templates.
fn ai_guests(ui: &mut egui::Ui, game: &mut GameState) {
    let backend = game.narrator.backend();
    let mut on = backend.is_enabled();
    let phase = backend.phase().clone();
    let writing = backend.inflight() > 0;
    let toggle = ui
        .checkbox(&mut on, "AI guests")
        .on_hover_ui(|ui| ai_details(ui, game));
    if toggle.changed() {
        let backend = game.narrator.backend_mut();
        if on {
            backend.enable();
        } else {
            backend.disable();
        }
    }
    match phase {
        Phase::Off => {}
        Phase::Detecting => {
            ui.weak("checking GPU…");
        }
        Phase::Loading { pct, text } => {
            ui.add(
                egui::ProgressBar::new(f32::from(pct) / 100.0)
                    .desired_width(110.0)
                    .text(format!("model {pct}%")),
            )
            .on_hover_text(text);
        }
        Phase::Ready { .. } if game.gpu.paused() => {
            ui.weak("paused (frame rate)");
        }
        Phase::Ready { .. } => {
            ui.weak(if writing { "writing…" } else { "ready" });
        }
        Phase::Unavailable { reason } => {
            ui.weak("templates only").on_hover_text(reason);
        }
    }
}

/// Hover details: model, tier and the numbers for the manual test plan.
fn ai_details(ui: &mut egui::Ui, game: &GameState) {
    let backend = game.narrator.backend();
    ui.label("Guests write their own reviews and messages with a small AI model that runs on your GPU. Off: hand-written templates.");
    match backend.phase() {
        Phase::Ready { model } => {
            ui.label(format!("Model: {model}"));
        }
        Phase::Loading { text, .. } => {
            ui.label(text.as_str());
        }
        Phase::Unavailable { reason } => {
            ui.label(format!("Not available: {reason}"));
        }
        Phase::Off | Phase::Detecting => {}
    }
    let s = backend.stats();
    if s.jobs > 0 {
        let model_texts = game
            .narrator
            .store()
            .texts
            .values()
            .filter(|t| matches!(t.source, Source::Model(_)))
            .count();
        let fallback = 100.0 * (1.0 - model_texts as f64 / f64::from(s.jobs)).max(0.0);
        ui.label(format!(
            "{} texts sent to the model, {model_texts} used, fallback {fallback:.0}%",
            s.jobs
        ));
        ui.label(format!(
            "{:.2} s per job on average ({} replies, {} errors, {} retries)",
            s.avg_s(),
            s.replies,
            s.errors,
            s.submissions - s.jobs
        ));
    }
}
