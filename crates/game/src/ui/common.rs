//! Small helpers shared by the management panels: words for reason keys, the status line,
//! meters and the "cash after" preview.

use bevy_egui::egui::{self, Color32};
use sim_core::{Cents, CommandOutcome, PlayerCommand, World};

/// Green for good news and income.
pub const GOOD: Color32 = Color32::from_rgb(80, 170, 90);
/// Amber for warnings.
pub const WARN: Color32 = Color32::from_rgb(220, 160, 40);
/// Red for refusals, costs and broken things.
pub const BAD: Color32 = Color32::from_rgb(210, 70, 60);

/// Outcome of the last submitted command, shown next to the tabs.
#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    text: String,
    ok: bool,
}

impl Status {
    /// Status line for a command and its outcome.
    pub fn from_outcome(cmd: &PlayerCommand, outcome: &CommandOutcome) -> Status {
        let what = command_label(cmd);
        match outcome {
            CommandOutcome::Applied => Status {
                text: format!("Done: {what}"),
                ok: true,
            },
            CommandOutcome::Rejected(key) => Status {
                text: format!("Not done: {what}: {}", reason_text(key)),
                ok: false,
            },
            CommandOutcome::NotHandled => Status {
                text: format!("Not done: {what}: nobody handles this yet"),
                ok: false,
            },
        }
    }

    /// Draw it.
    pub fn show(&self, ui: &mut egui::Ui) {
        ui.colored_label(if self.ok { GOOD } else { BAD }, &self.text);
    }
}

/// Short player-facing name of a command.
pub fn command_label(cmd: &PlayerCommand) -> String {
    use sim_core::domain::guests::DemandCommand as D;
    use sim_core::domain::house::HouseCommand as H;
    match cmd {
        PlayerCommand::Demand(d) => match d {
            D::SetPrice { .. } => "set price".into(),
            D::SetMinStay { .. } => "set minimum stay".into(),
            D::SetRoomOpen { open, .. } => if *open { "open room" } else { "close room" }.into(),
            D::BlockNights { .. } => "block night".into(),
            D::UnblockNights { .. } => "unblock night".into(),
            D::SetCancellationPolicy(p) => format!("policy {p:?}"),
            D::SetChannelListed { channel, listed } => {
                format!(
                    "{} {channel:?}",
                    if *listed { "list on" } else { "delist from" }
                )
            }
            D::SetChannelManager(on) => format!("channel manager {}", on_off(*on)),
            D::UpgradeWebsite => "upgrade website".into(),
            D::Accept(_) => "accept request".into(),
            D::Decline(_) => "decline request".into(),
            D::CounterOffer { nightly, .. } => format!("counter-offer {nightly}"),
            D::ReplyToMessage { .. } => "reply".into(),
            D::SendTicketWarning(_) => "ticket tip".into(),
            D::SetCatDisclosed(on) => format!("cat on listing {}", on_off(*on)),
        },
        PlayerCommand::House(h) => match h {
            H::SetRole { role, .. } => format!("make {role:?}"),
            H::Furnish { item, tier, .. } => format!("buy {tier:?} {item:?}"),
            H::BuyUpgrade { upgrade, .. } => format!("buy {upgrade:?}"),
            H::Maintain(s) => format!("maintain {s:?}"),
            H::Repair { system, replace } => {
                format!("{} {system:?}", if *replace { "replace" } else { "repair" })
            }
            H::SetRiskyBuild(on) => format!("risky build {}", on_off(*on)),
        },
        other => format!("{other:?}"),
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Words for a reason key from `CommandOutcome::Rejected`.
pub fn reason_text(key: &str) -> String {
    match key {
        "area_cap_exceeded" => "over the B&B floor-area cap".into(),
        "insufficient_funds" => "not enough cash (overdraft limit)".into(),
        "room_has_bookings" => "the room still has bookings".into(),
        "already_owned" => "you already have this".into(),
        "needs_bike_shed" => "build a bike shed first".into(),
        "system_broken" => "it is broken: repair it first".into(),
        "not_broken" => "it is not broken".into(),
        "room_not_priced" => "set a price for the room first".into(),
        "bad_price" => "the price must be above zero".into(),
        "bad_min_stay" => "minimum stay must be at least one night".into(),
        "room_not_bookable" => "the room cannot take guests then".into(),
        "night_blocked" => "a night is blocked".into(),
        "room_taken" => "the room is already booked".into(),
        "guest_cap" => "more than 4 guests in the house".into(),
        "unknown_request" => "the request is gone".into(),
        "max_level" => "already at the highest level".into(),
        "not_implemented" => "not available yet".into(),
        other => other.replace('_', " "),
    }
}

/// Horizontal meter with a label inside.
pub fn meter(ui: &mut egui::Ui, frac: f64, text: impl Into<egui::WidgetText>, color: Color32) {
    let f = if frac.is_finite() {
        frac.clamp(0.0, 1.0)
    } else {
        0.0
    };
    ui.add(
        egui::ProgressBar::new(f as f32)
            .desired_width(260.0)
            .fill(color)
            .text(text),
    );
}

/// Colour for a 0–100 condition.
pub fn condition_color(c: f64) -> Color32 {
    if c >= 60.0 {
        GOOD
    } else if c >= 30.0 {
        WARN
    } else {
        BAD
    }
}

/// "Cash after" preview for spending `cost`, with a warning when it dips into the overdraft
/// or past the limit (where the engine refuses).
pub fn cash_after(world: &World, limit: Cents, cost: Cents) -> String {
    let after = world.cash() - cost;
    let note = if after < limit {
        " (over the overdraft limit: refused)"
    } else if after < Cents::ZERO {
        " (overdrawn)"
    } else {
        ""
    };
    format!("Cost {cost}. Cash after: {after}{note}")
}

/// A button labelled with its cost, disabled when the purchase would be refused for lack of
/// money, with the cash-after preview on hover.
pub fn buy_button(
    ui: &mut egui::Ui,
    world: &World,
    limit: Cents,
    label: &str,
    cost: Cents,
    extra: &str,
) -> bool {
    let affordable = world.cash() - cost >= limit;
    let mut hover = cash_after(world, limit, cost);
    if !extra.is_empty() {
        hover = format!("{extra}\n{hover}");
    }
    ui.add_enabled(affordable, egui::Button::new(format!("{label} {cost}")))
        .on_hover_text(&hover)
        .on_disabled_hover_text(&hover)
        .clicked()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::house::{HouseCommand, RoomRole};
    use sim_core::ids::RoomId;

    #[test]
    fn reasons_have_words_and_unknown_keys_fall_back() {
        assert_eq!(
            reason_text("area_cap_exceeded"),
            "over the B&B floor-area cap"
        );
        assert_eq!(reason_text("some_new_key"), "some new key");
    }

    #[test]
    fn status_reports_refusals() {
        let cmd = PlayerCommand::House(HouseCommand::SetRole {
            room: RoomId(1),
            role: RoomRole::Guest,
        });
        let s = Status::from_outcome(&cmd, &CommandOutcome::Rejected("area_cap_exceeded".into()));
        assert!(!s.ok);
        assert!(s.text.contains("floor-area cap"));
        assert!(Status::from_outcome(&cmd, &CommandOutcome::Applied).ok);
    }
}
