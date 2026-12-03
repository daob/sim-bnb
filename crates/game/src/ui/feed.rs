//! Event feed: the most recent simulation events as short lines, newest first. Routine
//! events (daily weather, task bookkeeping, message minutes) are left out. Lines marked
//! with "?" open an explanation (see [`super::explain`]) when clicked.

use super::bookings::{room_name, short_date};
use super::common::{BAD, GOOD, WARN};
use super::explain::{Explanation, explain};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui::{self, Color32};
use sim_core::domain::calendar::CalendarEvent as C;
use sim_core::domain::events::EventsEvent as E;
use sim_core::domain::guests::DemandEvent as D;
use sim_core::domain::house::HouseEvent as H;
use sim_core::domain::household::HouseholdEvent as F;
use sim_core::domain::ops::OpsEvent as O;
use sim_core::domain::progress::ProgressEvent as P;
use sim_core::domain::rules::RulesEvent as R;
use sim_core::domain::stay::StayEvent as S;
use sim_core::ids::{BookingId, CardInstanceId};
use sim_core::{SimEventKind, World};

/// How a line is coloured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Plain news.
    Plain,
    /// Good news.
    Good,
    /// Needs attention.
    Warn,
    /// Bad news.
    Bad,
}

impl Tone {
    fn color(self, ui: &egui::Ui) -> Color32 {
        match self {
            Tone::Plain => ui.visuals().text_color(),
            Tone::Good => GOOD,
            Tone::Warn => WARN,
            Tone::Bad => BAD,
        }
    }
}

/// Draw the feed.
pub fn show(ui: &mut egui::Ui, game: &GameState) {
    let w = game.engine.world();
    let tuning = game.engine.tuning();
    ui.heading("What happened");
    ui.weak("Click a line marked ? to see why it happened.");
    egui::ScrollArea::vertical().show(ui, |ui| {
        let lines = game
            .engine
            .feed()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .filter_map(|e| line(w, &e.kind).map(|l| (e, l)))
            .take(80);
        let mut last_day = None;
        for (e, (text, tone)) in lines {
            let at = e.at;
            if last_day != Some(at.day()) {
                last_day = Some(at.day());
                ui.add_space(4.0);
                ui.weak(short_date(w, at.day()));
            }
            let why = explain(w, tuning, &e.kind);
            // Same event at the same tick → same id, so a line stays open as the feed grows.
            let id = ui.id().with(("feed_why", at.0, format!("{:?}", e.kind)));
            let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!("{:02}:{:02}", at.hour(), at.minute()));
                let color = tone.color(ui);
                if why.is_some() {
                    let marker = if open { "▾" } else { "?" };
                    let label = egui::RichText::new(format!("{text} {marker}")).color(color);
                    let r = ui
                        .add(egui::Label::new(label).sense(egui::Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if open { "Hide" } else { "Why did this happen?" });
                    if r.clicked() {
                        open = !open;
                        ui.data_mut(|d| d.insert_temp(id, open));
                    }
                } else {
                    ui.colored_label(color, text);
                }
            });
            if let (true, Some(x)) = (open, &why) {
                explanation(ui, x);
            }
        }
    });
}

/// The opened explanation under a feed line.
fn explanation(ui: &mut egui::Ui, x: &Explanation) {
    egui::Frame::group(ui.style())
        .inner_margin(6.0)
        .show(ui, |ui| {
            let row = |ui: &mut egui::Ui, head: &str, body: &str| {
                if body.is_empty() {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.strong(head);
                    ui.label(body);
                });
            };
            row(ui, "Why:", &x.why);
            row(ui, "Effect:", &x.effect);
            row(ui, "What you can do:", &x.fix);
        });
}

fn guest(w: &World, b: BookingId) -> String {
    w.demand
        .bookings
        .get(&b)
        .and_then(|b| w.demand.guests.get(&b.guest))
        .map_or_else(|| "A guest".into(), |g| g.first_name.clone())
}

fn card_key(w: &World, id: CardInstanceId) -> Option<&str> {
    w.events
        .pending
        .iter()
        .chain(&w.events.history)
        .find(|c| c.id == id)
        .map(|c| c.card.as_str())
}

/// One readable line for an event, or `None` for routine events the feed hides.
pub fn line(w: &World, kind: &SimEventKind) -> Option<(String, Tone)> {
    use Tone::*;
    let l = match kind {
        SimEventKind::Calendar(c) => match c {
            C::WeatherToday(_) => return None,
            C::HeatwaveStarted => ("A heatwave starts".into(), Warn),
            C::MarketEventToday(m) => (format!("In town today: {}", labels::key(&m.key)), Good),
            C::SeasonChanged(s) => (format!("It is {} now", labels::season(*s)), Plain),
        },
        SimEventKind::Demand(d) => match d {
            D::RequestReceived(id) => {
                let who = w
                    .demand
                    .requests
                    .iter()
                    .find(|r| r.id == *id)
                    .and_then(|r| w.demand.guests.get(&r.guest))
                    .map_or_else(|| "A guest".into(), |g| g.first_name.clone());
                (format!("{who} asks for a room (Inbox)"), Good)
            }
            D::RequestExpired(_) => ("A booking request expired".into(), Warn),
            D::CounterRejected(_) => ("A guest turned down your counter-offer".into(), Warn),
            D::BookingConfirmed(b) => (format!("{} booked", guest(w, *b)), Good),
            D::BookingCancelled { booking, late } => (
                format!(
                    "{} cancelled{}",
                    guest(w, *booking),
                    if *late { " late" } else { "" }
                ),
                Warn,
            ),
            D::NoShow(b) => (format!("{} did not show up", guest(w, *b)), Bad),
            D::ArrivalDue(b) => (format!("{} arrives today", guest(w, *b)), Plain),
            D::DepartureDue(_) | D::HostMessageWork { .. } => return None,
            D::MessageReceived(b) => (
                format!("Message from {} (Messages tab)", guest(w, *b)),
                Plain,
            ),
            D::DoubleBooking { booking } => {
                (format!("Double booking for {}!", guest(w, *booking)), Bad)
            }
            D::BookingMoved { booking, to, .. } => (
                format!("{} moved to the {}", guest(w, *booking), room_name(w, *to)),
                Warn,
            ),
            D::HostCancelled { booking, reason } => (
                format!(
                    "You cancelled {}'s booking ({})",
                    guest(w, *booking),
                    labels::key(reason).to_lowercase()
                ),
                Bad,
            ),
            D::LateCheckIn(b) => (format!("{} checked in late", guest(w, *b)), Warn),
            D::CheckedOut(b) => (format!("{} checked out", guest(w, *b)), Plain),
            D::NoiseComplaint(b) => (format!("{} complained about noise", guest(w, *b)), Bad),
            D::MissedAttraction(b) => (
                format!("{} missed a sold-out attraction", guest(w, *b)),
                Warn,
            ),
        },
        SimEventKind::House(h) => match h {
            H::SystemFailed(s) => (format!("{} broke down", labels::system(*s)), Bad),
            H::SystemRepaired(s) => (format!("{} repaired", labels::system(*s)), Good),
            H::SystemWorn(s) => (format!("{} is getting worn", labels::system(*s)), Warn),
            H::RoleChanged { room, role } => (
                format!(
                    "{} is now: {}",
                    room_name(w, *room),
                    labels::room_role(*role).to_lowercase()
                ),
                Plain,
            ),
            H::UpgradeBought(u) => (format!("Bought: {}", labels::upgrade(*u)), Good),
            H::RoomClosed { room, until } => (
                format!(
                    "{} closed until {}",
                    room_name(w, *room),
                    short_date(w, *until)
                ),
                Warn,
            ),
            H::AreaCapExceeded => ("Over the B&B floor-area cap".into(), Bad),
            H::Furnished { .. } | H::SystemMaintained(_) => return None,
        },
        SimEventKind::Household(f) => match f {
            F::HarmonyBand { member, band } => {
                let name = w
                    .household
                    .member(*member)
                    .map_or("Someone", |m| m.name.as_str());
                let tone = if *band >= 70 {
                    Good
                } else if *band >= 40 {
                    Plain
                } else {
                    Bad
                };
                (format!("{name}'s harmony band: {band}+"), tone)
            }
            F::StressWarning => ("Your stress is high: take a day off".into(), Bad),
            F::Burnout { until } => (
                format!("Burnout! You are out until {}", short_date(w, *until)),
                Bad,
            ),
            F::FamilyCrisis => ("Family crisis".into(), Bad),
            F::SkillUp(s, l) => (format!("{} skill up to {l}", labels::skill(*s)), Good),
        },
        SimEventKind::Ops(o) => match o {
            O::TaskCreated(_) | O::TaskDone { .. } | O::CheckedIn(_) => return None,
            O::TaskOverdue(t) => (format!("Overdue: {}", task_name(w, *t)), Warn),
            O::Mistake { task, worker, .. } => {
                let who = match sim_ops::workers::role_of(w, *worker) {
                    Some(sim_ops::workers::Role::Host) => " (you)".to_string(),
                    _ => String::new(),
                };
                (format!("Mistake during {}{who}", task_name(w, *task)), Warn)
            }
            O::StockOut(k) => (format!("Out of {}", labels::key(k).to_lowercase()), Bad),
            O::NoShowStaff(s) => {
                let name = w
                    .ops
                    .staff
                    .iter()
                    .find(|x| x.id == *s)
                    .map_or("A helper", |x| x.name.as_str());
                (format!("{name} did not show up"), Warn)
            }
            O::Uncovered(t) => (format!("Nobody can do: {}", task_name(w, *t)), Bad),
        },
        SimEventKind::Stay(s) => match s {
            S::StayScored { .. } | S::RatingChanged { .. } => return None,
            S::ReviewPublished(id) => {
                let r = w.stay.reviews.iter().find(|r| r.id == *id)?;
                let tone = if r.score >= 8.5 {
                    Good
                } else if r.score >= 7.0 {
                    Plain
                } else {
                    Bad
                };
                (
                    format!("New review: {:.1} from {}", r.score, guest(w, r.booking)),
                    tone,
                )
            }
            S::TierReached(t) => (format!("Reputation: {}", labels::reputation(*t)), Good),
        },
        SimEventKind::Rules(r) => match r {
            R::PermitDecided { granted: true } => ("Permit granted".into(), Good),
            R::PermitDecided { granted: false } => ("Permit refused".into(), Bad),
            R::InspectionAnnounced(d) => (format!("Inspection on {}", short_date(w, *d)), Warn),
            R::InspectionDone { violations, .. } if violations.is_empty() => {
                ("Inspection passed".into(), Good)
            }
            R::InspectionDone { violations, fine } => {
                let v: Vec<_> = violations.iter().map(|r| labels::rule(*r)).collect();
                (format!("Inspection: {} (fine {fine})", v.join(", ")), Bad)
            }
            R::KorWarning => ("Turnover is near the KOR line".into(), Warn),
            R::KorEnded => ("Off the KOR: you now charge VAT".into(), Bad),
            R::ComplaintOpened(id) => {
                let k = w
                    .rules
                    .complaints
                    .iter()
                    .find(|c| c.id == *id)
                    .map_or_else(String::new, |c| labels::key(&c.kind).to_lowercase());
                (format!("Neighbour complaint: {k}"), Bad)
            }
            R::ComplaintResolved(_) => ("A neighbour complaint was resolved".into(), Good),
            R::QuarterFiled { tourist_tax, vat } => (
                format!("Quarter filed: tourist tax {tourist_tax}, VAT {vat}"),
                Plain,
            ),
            R::IncomeTaxSettled(c) => (format!("Income tax settled: {c}"), Plain),
            R::BankMeeting => ("The bank wants a meeting".into(), Bad),
            R::PolicyAnnounced(k) => (format!("New rule coming: {}", labels::key(k)), Warn),
            R::PolicyInEffect(k) => (format!("New rule in effect: {}", labels::key(k)), Warn),
            R::PermitWithdrawn => ("Permit withdrawn".into(), Bad),
            R::Delisted(c) => (format!("Delisted from {}", labels::channel(*c)), Bad),
            R::UnpermittedStay(b) => (format!("{} stays without a permit", guest(w, *b)), Bad),
        },
        SimEventKind::Events(e) => match e {
            E::CardDrawn(id) => (format!("Event: {}", labels::key(card_key(w, *id)?)), Warn),
            E::CardResolved { card, risk_hit, .. } => {
                let k = labels::key(card_key(w, *card)?);
                if *risk_hit {
                    (format!("{k}: it went wrong"), Bad)
                } else {
                    return None;
                }
            }
            E::InspectionTriggered(d) => (format!("Inspection due by {}", short_date(w, *d)), Warn),
        },
        SimEventKind::Progress(p) => match p {
            P::Warning { fail, earliest } => (
                format!(
                    "Warning: {} possible from {}",
                    labels::fail(*fail),
                    short_date(w, *earliest)
                ),
                Bad,
            ),
            P::WarningLifted(f) => (format!("Danger passed: {}", labels::fail(*f)), Good),
            P::Failed(f) => (format!("It happened: {}", labels::fail(*f)), Bad),
            P::DoctorsOrders { until } => (
                format!("Doctor's orders: closed until {}", short_date(w, *until)),
                Bad,
            ),
            P::AppealOpened { decision } => (
                format!(
                    "Permit appeal opened, decision {}",
                    short_date(w, *decision)
                ),
                Warn,
            ),
            P::AppealDecided { granted: true } => ("Appeal granted".into(), Good),
            P::AppealDecided { granted: false } => ("Appeal refused".into(), Bad),
            P::GoalMet(g) => (format!("Goal met: {}", labels::words(g)), Good),
            P::ChapterEnded { chapter, met, of } => (
                format!("{} ends: {met} of {of} goals", labels::words(chapter)),
                Plain,
            ),
            P::ChapterStarted(c) => (format!("New chapter: {}", labels::words(c)), Good),
            P::YearScored { year, life } => (format!("Year {year} done: Life score {life}"), Good),
            P::CampaignEnded(e) => (format!("The end: {}", labels::words(e)), Plain),
        },
        SimEventKind::Engine(k) => (labels::key(k), Plain),
    };
    Some(l)
}

fn task_name(w: &World, id: sim_core::ids::TaskId) -> String {
    w.ops
        .tasks
        .get(&id)
        .map_or_else(|| "a task".into(), |t| labels::task(t.kind).to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::calendar::Weather;
    use sim_core::domain::house::HouseSystem;
    use sim_core::{NewGameConfig, Tuning};

    #[test]
    fn weather_is_hidden_and_failures_read_as_words() {
        let w = World::new(NewGameConfig::default(), &Tuning::default());
        let weather = SimEventKind::Calendar(C::WeatherToday(Weather {
            temp_max_c: 12.0,
            rain_mm: 0.0,
            wind_bft: 3,
            heatwave: false,
        }));
        assert_eq!(line(&w, &weather), None);
        let fail = SimEventKind::House(H::SystemFailed(HouseSystem::Boiler));
        assert_eq!(
            line(&w, &fail),
            Some(("Boiler broke down".into(), Tone::Bad))
        );
        let req = SimEventKind::Demand(D::RequestReceived(sim_core::ids::RequestId(23)));
        let (text, _) = line(&w, &req).expect("shown");
        assert!(!text.contains("RequestId"), "{text}");
    }
}
