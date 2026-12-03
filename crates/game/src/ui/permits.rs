//! Permits panel: the registration number that keeps platform listings up, the B&B permit,
//! the other compliance items, fire safety and neighbour complaints (GDD "Rules and
//! regulation").
//!
//! Before this panel the UI had no way to send a `RulesCommand`, so a player who listed on a
//! platform was delisted after `delist_after_days` and never got another booking request.

use super::common::{self, BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::guests::Channel;
use sim_core::domain::house::Upgrade;
use sim_core::domain::rules::{ComplianceItem, PermitStatus, RulesCommand};
use sim_core::{Cents, PlayerCommand, Tuning, World};

/// Compliance items in the order a new host needs them.
const ITEMS: [ComplianceItem; 5] = [
    ComplianceItem::RegistrationNumber,
    ComplianceItem::FoodHygiene,
    ComplianceItem::BusinessSetup,
    ComplianceItem::GoodLandlordship,
    ComplianceItem::MusicLicence,
];

/// Platform channels that need a registration number to stay listed.
const PLATFORMS: [Channel; 2] = [Channel::PlatformA, Channel::PlatformB];

/// Name and one line on why it matters.
pub fn item_text(item: ComplianceItem) -> (&'static str, &'static str) {
    match item {
        ComplianceItem::RegistrationNumber => (
            "Registration number",
            "Platforms delist you without one, and then no guest finds you.",
        ),
        ComplianceItem::FoodHygiene => (
            "Food hygiene registration",
            "Needed to serve breakfast; inspectors fine you without it.",
        ),
        ComplianceItem::BusinessSetup => (
            "Business set-up",
            "Chamber of Commerce, insurance and lender consent.",
        ),
        ComplianceItem::GoodLandlordship => (
            "House rules and 24-hour contact",
            "Without them, neighbour complaints count double.",
        ),
        ComplianceItem::MusicLicence => (
            "Music licence",
            "Only needed if music plays in shared rooms.",
        ),
    }
}

/// Days left before a platform delists an unregistered listing, per listed platform.
/// Empty once the host has a registration number.
pub fn delisting_countdown(w: &World, t: &Tuning) -> Vec<(Channel, i64)> {
    if w.rules.has(ComplianceItem::RegistrationNumber) {
        return Vec::new();
    }
    let grace = t.rules.regulation.delist_after_days as i64;
    let today = w.today();
    PLATFORMS
        .into_iter()
        .filter(|c| w.demand.channels.get(c).is_some_and(|l| l.listed))
        .map(|c| {
            let left = w
                .rules
                .unregistered_listing
                .get(&c)
                .map_or(grace, |since| grace - since.days_until(today));
            (c, left.max(0))
        })
        .collect()
}

/// Things on this panel that need the player now: a listing about to be delisted, a
/// platform listing lost for lack of a registration number, and open complaints.
pub fn attention(w: &World) -> usize {
    let unregistered = !w.rules.has(ComplianceItem::RegistrationNumber);
    let listed_unregistered = unregistered
        && PLATFORMS
            .iter()
            .any(|c| w.demand.channels.get(c).is_some_and(|l| l.listed));
    usize::from(listed_unregistered) + w.rules.open_complaints()
}

fn compliance_cost(t: &Tuning, item: ComplianceItem) -> Cents {
    t.rules
        .compliance_costs
        .iter()
        .find(|(i, _)| *i == item)
        .map_or(Cents::ZERO, |&(_, c)| c)
}

/// Draw the panel.
pub fn show(ui: &mut egui::Ui, game: &GameState, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let t = game.engine.tuning();
    let limit = t.finance.overdraft_limit;

    for (channel, left) in delisting_countdown(w, t) {
        ui.colored_label(
            BAD,
            format!(
                "{} delists you in {left} day(s) unless you get a registration number.",
                labels::channel(channel)
            ),
        );
    }

    ui.heading("B&B permit");
    let (fee, days) = t.rules.permit;
    let today = w.today();
    match w.rules.permit {
        PermitStatus::None => {
            ui.colored_label(
                WARN,
                "No permit yet. Paid stays without one are a serious violation.",
            );
        }
        PermitStatus::Applied { decision } => {
            ui.label(format!(
                "Applied: decision on {} (in {} days).",
                w.clock.date_of(decision),
                today.days_until(decision).max(0)
            ));
        }
        PermitStatus::Granted { since } => {
            ui.colored_label(GOOD, format!("Granted since {}.", w.clock.date_of(since)));
        }
        PermitStatus::Refused { until } => {
            ui.colored_label(
                BAD,
                format!(
                    "Refused. You can apply again after {}.",
                    w.clock.date_of(until)
                ),
            );
        }
        PermitStatus::Withdrawn { since } => {
            ui.colored_label(
                BAD,
                format!(
                    "Withdrawn on {} after serious violations.",
                    w.clock.date_of(since)
                ),
            );
        }
    }
    let can_apply = match w.rules.permit {
        PermitStatus::None => true,
        PermitStatus::Refused { until } => today >= until,
        _ => false,
    };
    if can_apply {
        let hours = t.rules.regulation.permit_paperwork_minutes as f64 / 60.0;
        let extra =
            format!("{hours:.0} h of paperwork; the municipality decides in about {days} days.");
        if common::buy_button(ui, w, limit, "Apply for the permit", fee, &extra) {
            cmds.push(PlayerCommand::Rules(RulesCommand::ApplyForPermit));
        }
    }

    ui.add_space(8.0);
    ui.heading("Paperwork");
    egui::Grid::new("compliance")
        .striped(true)
        .num_columns(3)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for item in ITEMS {
                let (name, why) = item_text(item);
                ui.label(name);
                if w.rules.has(item) {
                    ui.colored_label(GOOD, "done");
                } else {
                    let cost = compliance_cost(t, item);
                    let minutes = t.rules.regulation.minutes_for(item);
                    let extra = format!("{why}\n{minutes} min of paperwork.");
                    if common::buy_button(ui, w, limit, "Do it", cost, &extra) {
                        cmds.push(PlayerCommand::Rules(RulesCommand::Complete(item)));
                    }
                }
                ui.weak(why);
                ui.end_row();
            }
            ui.label("Fire safety kit");
            if w.house.has_upgrade(Upgrade::FireSafetyKit) {
                ui.colored_label(GOOD, "done");
            } else {
                ui.colored_label(WARN, "buy it in the House tab");
            }
            ui.weak("Detectors, extinguisher and blanket; inspectors check it.");
            ui.end_row();
        });

    ui.add_space(8.0);
    ui.heading("Neighbours");
    ui.label(format!("Goodwill {:.0}", w.rules.goodwill));
    let open: Vec<_> = w
        .rules
        .complaints
        .iter()
        .filter(|c| c.resolved.is_none())
        .collect();
    if open.is_empty() {
        ui.weak("No open complaints.");
    }
    let (talk_minutes, talk_goodwill) = t.rules.regulation.talk;
    for c in open {
        ui.horizontal(|ui| {
            ui.colored_label(
                WARN,
                format!(
                    "{} complaint (severity {}) since {}",
                    labels::key(&c.kind),
                    c.severity,
                    w.clock.date_of(c.opened)
                ),
            );
            if ui
                .button("Talk to them")
                .on_hover_text(format!(
                    "{talk_minutes} min of your time; goodwill +{talk_goodwill:.0}"
                ))
                .clicked()
            {
                cmds.push(PlayerCommand::Rules(RulesCommand::TalkToNeighbour(c.id)));
            }
        });
    }

    if !w.rules.violations.is_empty() {
        ui.add_space(8.0);
        ui.heading("Violations");
        for v in w.rules.violations.iter().rev() {
            ui.colored_label(
                if v.serious { BAD } else { WARN },
                format!(
                    "{}: {}, fine {}{}",
                    w.clock.date_of(v.day),
                    labels::rule(v.rule),
                    v.fine,
                    if v.serious { " (serious)" } else { "" }
                ),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::ChannelListing;
    use sim_core::{Day, NewGameConfig};

    fn world(t: &Tuning) -> World {
        World::new(NewGameConfig::default(), t)
    }

    fn list(w: &mut World, ch: Channel) {
        w.demand.channels.insert(
            ch,
            ChannelListing {
                listed: true,
                since: Some(Day(0)),
            },
        );
    }

    #[test]
    fn countdown_shows_days_left_for_unregistered_platform_listings() {
        let t = Tuning::default();
        let mut w = world(&t);
        assert!(delisting_countdown(&w, &t).is_empty());
        assert_eq!(attention(&w), 0);

        list(&mut w, Channel::PlatformA);
        list(&mut w, Channel::OwnWebsite);
        let grace = t.rules.regulation.delist_after_days as i64;
        assert_eq!(
            delisting_countdown(&w, &t),
            vec![(Channel::PlatformA, grace)]
        );
        assert_eq!(attention(&w), 1);

        w.rules
            .compliance
            .insert(ComplianceItem::RegistrationNumber);
        assert!(delisting_countdown(&w, &t).is_empty());
        assert_eq!(attention(&w), 0);
    }

    #[test]
    fn every_item_has_words() {
        for item in ITEMS {
            let (name, why) = item_text(item);
            assert!(!name.is_empty() && !why.is_empty());
        }
    }
}
