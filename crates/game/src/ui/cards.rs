//! Decision cards (GDD "Events, seasons and variation", Event cards). A pending card opens
//! as a modal over the game; the driver keeps the game paused while any card is pending.
//! Each option lists what it does and its risk level. The player can set the card aside to
//! look around first; a banner brings it back.

use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui::{self, Color32};
use narrator::Source;
use sim_core::domain::events::{CardInstance, CardOption, EventCard, EventsCommand};
use sim_core::domain::events::{Effect, Risk};
use sim_core::domain::household::MemberRole;
use sim_core::ids::{CardInstanceId, NarrationId};
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{PlayerCommand, World};
use std::sync::OnceLock;

/// Form state: the card the player set aside for now.
#[derive(Debug, Default)]
pub struct Form {
    hidden: Option<CardInstanceId>,
}

/// The card definitions (same data the engine uses).
pub fn deck() -> &'static [EventCard] {
    static DECK: OnceLock<Vec<EventCard>> = OnceLock::new();
    DECK.get_or_init(|| sim_content::cards::event_deck().unwrap_or_default())
}

fn find(key: &str) -> Option<&'static EventCard> {
    deck().iter().find(|c| c.key == key)
}

/// Risk level shown for a risky option: words and colour from the chance.
pub fn risk_level(p: f64) -> (&'static str, Color32) {
    if p < 0.15 {
        ("low", GOOD)
    } else if p < 0.4 {
        ("medium", WARN)
    } else {
        ("high", BAD)
    }
}

fn signed(x: f64) -> String {
    if x >= 0.0 {
        format!("+{x:.0}")
    } else {
        format!("−{:.0}", -x)
    }
}

/// One effect in words, with whether it is good for the player. `fine_mult` is the
/// difficulty's fine multiplier.
pub fn effect_text(e: &Effect, fine_mult: f64) -> (String, bool) {
    match e {
        Effect::Cash(c) => {
            let sign = if c.0 >= 0 { "+" } else { "" };
            (format!("{sign}{c} cash"), c.0 >= 0)
        }
        Effect::Harmony(role, d) => {
            let who = match role {
                None => "Family".to_string(),
                Some(MemberRole::Host) => "Your".to_string(),
                Some(r) => labels::key(labels::member_role(*r)),
            };
            (format!("{who} harmony {}", signed(*d)), *d >= 0.0)
        }
        Effect::Stress(d) => (format!("Your stress {}", signed(*d)), *d <= 0.0),
        Effect::Energy(d) => (format!("Your energy {}", signed(*d)), *d >= 0.0),
        Effect::Goodwill(d) => (format!("Neighbour goodwill {}", signed(*d)), *d >= 0.0),
        Effect::Attitude(d) => (format!("Municipality attitude {}", signed(*d)), *d >= 0.0),
        Effect::StayDelta(d, tag) => (
            format!("Guest's stay {d:+.1} ({})", labels::fact(*tag)),
            *d >= 0.0,
        ),
        Effect::CloseRoom(n) => (format!("Room closed for {n} days"), false),
        Effect::Demand(m, days) => (format!("Bookings ×{m:.2} for {days} days"), *m >= 1.0),
        Effect::System(s, d) => (
            format!("{} condition {}", labels::system(*s), signed(*d)),
            *d >= 0.0,
        ),
        Effect::Complaint(k) => (
            format!("Neighbour complaint: {}", labels::key(k).to_lowercase()),
            false,
        ),
        Effect::Inspection(n) => (format!("Inspection within {n} days"), false),
        Effect::Fine(c) => {
            let euros = (c.0.unsigned_abs() as f64 * fine_mult / 100.0).round();
            (format!("Fine €{euros:.0}"), false)
        }
    }
}

/// Draw the banner for a card set aside (call inside the central panel).
pub fn banner(ui: &mut egui::Ui, game: &GameState, form: &mut Form) {
    let w = game.engine.world();
    let Some(inst) = w.events.pending.first() else {
        form.hidden = None;
        return;
    };
    if form.hidden != Some(inst.id) {
        return;
    }
    ui.horizontal(|ui| {
        ui.colored_label(
            WARN,
            format!(
                "Decision waiting: {}. The game stays paused until you choose.",
                labels::key(&inst.card)
            ),
        );
        if ui.button("Open").clicked() {
            form.hidden = None;
        }
    });
    ui.separator();
}

/// Draw the oldest pending card as a modal.
pub fn show(
    ctx: &egui::Context,
    game: &GameState,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
    seen: &mut Vec<NarrationId>,
) {
    let w = game.engine.world();
    let Some(inst) = w.events.pending.first() else {
        return;
    };
    if form.hidden == Some(inst.id) {
        return;
    }
    let t = game.engine.tuning();
    let fine_mult = t
        .events
        .difficulty
        .get(w.events.difficulty as usize)
        .map_or(1.0, |d| d.2);
    let card = find(&inst.card);
    egui::Modal::new(egui::Id::new(("decision_card", inst.id.0))).show(ctx, |ui| {
        ui.set_max_width(520.0);
        card_body(ui, game, inst, card, seen);
        ui.separator();
        match card {
            Some(card) => {
                for (i, opt) in card.options.iter().enumerate() {
                    if option(ui, opt, fine_mult, i == 0) {
                        cmds.push(PlayerCommand::Events(EventsCommand::Choose {
                            card: inst.id,
                            option: i,
                        }));
                    }
                    ui.add_space(6.0);
                }
            }
            None => {
                ui.weak("This card is not in the deck any more.");
                if ui.button("OK").clicked() {
                    cmds.push(PlayerCommand::Events(EventsCommand::Choose {
                        card: inst.id,
                        option: 0,
                    }));
                }
            }
        }
        ui.separator();
        ui.horizontal(|ui| {
            let hours = inst.deadline.0.saturating_sub(w.now().0) / TICKS_PER_HOUR as u64;
            ui.weak(format!(
                "Decide within {hours} game hours, or the first choice happens."
            ));
            if ui.button("Look around first").clicked() {
                form.hidden = Some(inst.id);
            }
        });
        if w.events.pending.len() > 1 {
            ui.weak(format!(
                "{} more decisions waiting.",
                w.events.pending.len() - 1
            ));
        }
    });
}

fn card_body(
    ui: &mut egui::Ui,
    game: &GameState,
    inst: &CardInstance,
    card: Option<&EventCard>,
    seen: &mut Vec<NarrationId>,
) {
    let w = game.engine.world();
    let narrated = inst
        .text
        .and_then(|id| game.narrator.text(id).map(|n| (id, n)));
    let title = narrated
        .and_then(|(_, n)| n.text.title.clone())
        .unwrap_or_else(|| labels::key(&inst.card));
    ui.horizontal(|ui| {
        if let Some(c) = card {
            ui.weak(labels::deck(c.deck));
        }
        ui.heading(title);
    });
    if let Some(name) = affected_guest(w, inst) {
        ui.label(format!("Guest: {name}"));
    }
    match narrated {
        Some((id, n)) => {
            ui.label(&n.text.body);
            if let Source::Model(_) = n.source {
                ui.weak("Written by the AI narrator.");
            }
            if !n.seen {
                seen.push(id);
            }
        }
        None => {
            ui.label(labels::key(&inst.card));
        }
    }
}

fn affected_guest(w: &World, inst: &CardInstance) -> Option<String> {
    let b = w.demand.bookings.get(&inst.booking?)?;
    Some(w.demand.guests.get(&b.guest)?.first_name.clone())
}

/// One option: a button, its effects and its risk. Returns true when chosen.
fn option(ui: &mut egui::Ui, opt: &CardOption, fine_mult: f64, default: bool) -> bool {
    let mut chosen = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            chosen = ui.button(labels::key(&opt.label)).clicked();
            if default {
                ui.weak("(if you do not choose)");
            }
        });
        ui.horizontal_wrapped(|ui| {
            for e in &opt.effects {
                let (text, good) = effect_text(e, fine_mult);
                ui.colored_label(if good { GOOD } else { BAD }, text);
            }
            if opt.effects.is_empty() {
                ui.weak("Nothing changes.");
            }
        });
        match &opt.risk {
            None => {
                ui.colored_label(GOOD, "Risk: none");
            }
            Some(Risk { p, effects }) => {
                let (level, color) = risk_level(*p);
                let what: Vec<String> = effects
                    .iter()
                    .map(|e| effect_text(e, fine_mult).0)
                    .collect();
                ui.colored_label(
                    color,
                    format!(
                        "Risk: {level} ({:.0}% chance): {}",
                        p * 100.0,
                        what.join(", ")
                    ),
                );
            }
        }
    });
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::Cents;
    use sim_core::domain::stay::FactTag;

    #[test]
    fn risk_levels_follow_the_chance() {
        assert_eq!(risk_level(0.1).0, "low");
        assert_eq!(risk_level(0.3).0, "medium");
        assert_eq!(risk_level(0.5).0, "high");
    }

    #[test]
    fn effects_read_as_words() {
        assert_eq!(
            effect_text(&Effect::Cash(Cents::euros(-20)), 1.0),
            ("−€20.00 cash".to_string(), false)
        );
        assert_eq!(
            effect_text(&Effect::Fine(Cents::euros(-500)), 0.5),
            ("Fine €250".to_string(), false)
        );
        let (t, good) = effect_text(&Effect::StayDelta(1.0, FactTag::HandledWell), 1.0);
        assert_eq!(t, "Guest's stay +1.0 (handled well)");
        assert!(good);
    }

    #[test]
    fn every_card_has_options_with_words() {
        for c in deck() {
            for o in &c.options {
                assert!(!labels::key(&o.label).contains('_'), "{}", o.label);
            }
        }
        assert!(deck().len() >= 20);
    }
}
