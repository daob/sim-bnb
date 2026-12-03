//! Small helpers shared by the management panels: words for reason keys, the status line,
//! meters and the "cash after" preview.

use super::labels;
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
    use sim_core::domain::events::EventsCommand as E;
    use sim_core::domain::guests::DemandCommand as D;
    use sim_core::domain::house::HouseCommand as H;
    use sim_core::domain::household::HouseholdCommand as F;
    use sim_core::domain::ops::OpsCommand as O;
    use sim_core::domain::rules::RulesCommand as R;
    use sim_core::domain::stay::StayCommand as S;
    match cmd {
        PlayerCommand::Demand(d) => match d {
            D::SetPrice { .. } => "set price".into(),
            D::SetMinStay { .. } => "set minimum stay".into(),
            D::SetRoomOpen { open, .. } => if *open { "open room" } else { "close room" }.into(),
            D::BlockNights { .. } => "block night".into(),
            D::UnblockNights { .. } => "unblock night".into(),
            D::SetCancellationPolicy(p) => format!("policy {}", labels::policy(*p)),
            D::SetChannelListed { channel, listed } => format!(
                "{} {}",
                if *listed { "list on" } else { "delist from" },
                labels::channel(*channel)
            ),
            D::SetChannelManager(on) => format!("channel manager {}", on_off(*on)),
            D::UpgradeWebsite => "upgrade website".into(),
            D::Accept(_) => "accept request".into(),
            D::Decline(_) => "decline request".into(),
            D::CounterOffer { nightly, .. } => format!("counter-offer {nightly}"),
            D::ReplyToMessage { .. } => "reply".into(),
            D::SendTicketWarning(_) => "ticket tip".into(),
            D::SetCatDisclosed(on) => format!("cat on listing {}", on_off(*on)),
            D::SetInstantBook(r) => format!("instant book {}", on_off(r.enabled)),
        },
        PlayerCommand::House(h) => match h {
            H::SetRole { role, .. } => {
                format!("make {}", labels::room_role(*role).to_lowercase())
            }
            H::Furnish { item, tier, .. } => format!(
                "buy {} {}",
                labels::tier(*tier).to_lowercase(),
                labels::furnish_item(*item)
            ),
            H::BuyUpgrade { upgrade, .. } => {
                format!("buy {}", labels::upgrade(*upgrade).to_lowercase())
            }
            H::Maintain(s) => format!("maintain {}", labels::system(*s).to_lowercase()),
            H::Repair { system, replace } => format!(
                "{} {}",
                if *replace { "replace" } else { "repair" },
                labels::system(*system).to_lowercase()
            ),
            H::SetRiskyBuild(on) => format!("risky build {}", on_off(*on)),
        },
        PlayerCommand::Household(f) => match f {
            F::ChooseOpening(_) => "opening choice".into(),
            F::PlanFamilyTime { kind, .. } => {
                format!("plan {}", labels::family_time(*kind).to_lowercase())
            }
            F::TakeDayOff(_) => "day off".into(),
            F::SetQuietHours(_) => "quiet hours".into(),
            F::SetTeenDeal(_) => "teen deal".into(),
            F::TakeCourse(s) => format!("{} course", labels::skill(*s).to_lowercase()),
        },
        PlayerCommand::Ops(o) => match o {
            O::Assign { .. } => "assign task".into(),
            O::Unassign(_) => "let the game choose".into(),
            O::SetUsual { kind, worker } => format!(
                "{} {}",
                labels::task(*kind).to_lowercase(),
                if worker.is_some() {
                    "has a usual person"
                } else {
                    "automatic"
                }
            ),
            O::SetBreakfastTier(t) => {
                format!("{} breakfast", labels::tier(*t).to_lowercase())
            }
            O::SetToiletriesTier(t) => {
                format!("{} toiletries", labels::tier(*t).to_lowercase())
            }
            O::SetChatMinutes(m) => format!("chat {m} min"),
            O::Hire(k) => format!("hire {}", labels::help(*k).to_lowercase()),
            O::Fire(_) => "let helper go".into(),
            O::SetLaundryService(on) => format!("laundry service {}", on_off(*on)),
            O::SetGroceryDelivery(on) => format!("grocery delivery {}", on_off(*on)),
        },
        PlayerCommand::Stay(s) => match s {
            S::ReplyToReview { tone, .. } => format!("{} reply", labels::reply_tone(*tone)),
            S::AskForReview(_) => "ask for a review".into(),
        },
        PlayerCommand::Events(E::Choose { .. }) => "decision".into(),
        PlayerCommand::Rules(r) => match r {
            R::ApplyForPermit => "apply for a permit".into(),
            R::Complete(_) => "compliance item".into(),
            R::TalkToNeighbour(_) => "talk to the neighbour".into(),
            R::TakeLoan(c) => format!("loan {c}"),
        },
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
        "worker_cannot_do_task" => "that person cannot do this task".into(),
        "unknown_task" => "the task is gone".into(),
        "host_only_task" => "only you can do this task".into(),
        "day_in_past" => "that day has passed".into(),
        "already_planned" => "already planned".into(),
        "trip_needs_resident" => "guests stay then: someone must be home".into(),
        "already_replied" => "you already replied".into(),
        "review_not_published" => "the review is not public yet".into(),
        "stay_not_open" => "the guest is not in the house".into(),
        "card_not_pending" => "the decision was already made".into(),
        "skill_maxed" => "already at the top level".into(),
        "no_candidates" => "nobody is available to hire".into(),
        "chat_too_long" => "too many minutes".into(),
        "invalid_hours" => "start and end must differ".into(),
        "saved_replies_locked" => "saved replies unlock after 20 finished stays".into(),
        "no_message" => "no unanswered message".into(),
        "booking_not_live" | "booking_not_upcoming" => "the booking is over or cancelled".into(),
        "unknown_booking" => "the booking is gone".into(),
        "already_warned" => "you already sent the tip".into(),
        "wishlist_unknown" => "you do not know their plans yet".into(),
        "no_ticketed_attraction" => "nothing on their list needs tickets ahead".into(),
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
