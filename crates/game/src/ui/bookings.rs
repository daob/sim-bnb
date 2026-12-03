//! Inbox: booking requests with accept / decline / counter-offer, and upcoming stays
//! (GDD "Demand and booking model"). Accepting shows the expected money effect first:
//! room revenue, the channel fee and the KOR line.

use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::guests::{
    Booking, BookingRequest, BookingStatus, Channel, DemandCommand, DemandTuning, InstantBook,
};
use sim_core::domain::rules::VatRegime;
use sim_core::ids::RequestId;
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{Cents, Day, PlayerCommand, World};
use std::collections::BTreeMap;

/// Counter-offer prices typed per request, in euros.
#[derive(Debug, Default)]
pub struct Form {
    counter: BTreeMap<RequestId, u32>,
}

/// The instant-book rules: on/off and the filters. Sends a command when they change.
fn instant_book(
    ui: &mut egui::Ui,
    rules: InstantBook,
    t: &DemandTuning,
    cmds: &mut Vec<PlayerCommand>,
) {
    let mut r = rules;
    ui.horizontal(|ui| {
        ui.checkbox(&mut r.enabled, "Instant book")
            .on_hover_text(format!(
                "Accept matching requests at once, so you don't have to answer them. Platforms \
             rank instant-book listings higher: about {:.0}% more requests. You can't turn \
             away a guest who matches.",
                (t.instant_book_visibility - 1.0) * 100.0
            ));
        ui.add_enabled_ui(r.enabled, |ui| {
            ui.label("up to");
            ui.add(egui::DragValue::new(&mut r.max_party).range(1..=t.max_guests as u8));
            ui.label("guests,");
            let max = r.max_nights;
            ui.add(egui::DragValue::new(&mut r.min_nights).range(1..=max));
            ui.label("to");
            let min = r.min_nights;
            ui.add(egui::DragValue::new(&mut r.max_nights).range(min..=28));
            ui.label("nights");
        });
    });
    ui.weak(if r.enabled {
        "Requests outside these rules wait here for you, for up to 24 game hours."
    } else {
        "Every request waits here for you, for up to 24 game hours."
    });
    if r != rules {
        cmds.push(PlayerCommand::Demand(DemandCommand::SetInstantBook(r)));
    }
}

/// Host fee on a booking through `channel` (GDD channel table).
pub fn channel_fee(t: &DemandTuning, channel: Channel, value: Cents) -> Cents {
    let bp = t
        .channels
        .iter()
        .find(|c| c.channel == channel)
        .map_or(0, |c| c.fee_bp);
    value.mul_bp(bp)
}

/// Expected effect of accepting `req`, one line for the hover and the row.
pub fn accept_effect(world: &World, t: &sim_core::Tuning, req: &BookingRequest) -> String {
    let total: Cents = req.prices.iter().copied().sum();
    let fee = channel_fee(&t.demand, req.channel, total);
    let mut s = format!(
        "+{total} room revenue, −{fee} {} fee",
        labels::channel(req.channel)
    );
    if world.rules.vat == VatRegime::Kor {
        let (line, warn) = t.rules.kor;
        let after = world.rules.turnover_ytd + total;
        if after >= line {
            s.push_str(&format!(
                ". Ends KOR: turnover this year {after} >= {line}, VAT from then on"
            ));
        } else if after >= warn {
            s.push_str(&format!(
                ". Turnover this year {after}, near the KOR line {line}"
            ));
        }
    }
    s
}

/// Draw the inbox.
pub fn show(ui: &mut egui::Ui, game: &GameState, form: &mut Form, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let t = game.engine.tuning();
    instant_book(ui, w.demand.instant_book, &t.demand, cmds);
    ui.add_space(8.0);
    ui.heading("Booking requests");
    if w.demand.requests.is_empty() {
        ui.weak(
            "No requests. Guests ask for rooms that are a guest room, have a bed, are priced \
             and open, on at least one listed channel. Platforms also need a registration \
             number (Permits tab).",
        );
    } else {
        egui::Grid::new("requests")
            .striped(true)
            .num_columns(8)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for h in [
                    "Guest", "Room", "Arrival", "Nights", "Channel", "Price", "Expires", "",
                ] {
                    ui.strong(h);
                }
                ui.end_row();
                for req in requests_by_expiry(w) {
                    request_row(ui, w, t, req, form, cmds);
                    ui.end_row();
                }
            });
    }
    form.counter
        .retain(|id, _| w.demand.requests.iter().any(|r| r.id == *id));

    ui.add_space(12.0);
    ui.heading("Upcoming and current stays");
    let today = w.today();
    let mut any = false;
    egui::Grid::new("bookings")
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            for b in upcoming_stays(w, today) {
                if !any {
                    for h in ["Guest", "Room", "Dates", "Party", "Total", "Status"] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    any = true;
                }
                ui.label(guest_name(w, b.guest));
                ui.label(room_name(w, b.room));
                ui.label(format!(
                    "{} – {} ({} n)",
                    short_date(w, b.arrival),
                    short_date(w, b.departure()),
                    b.nights
                ));
                ui.label(b.party.to_string());
                ui.label(b.total().to_string());
                ui.label(match b.status {
                    BookingStatus::CheckedIn => "in the house",
                    _ => "confirmed",
                });
                ui.end_row();
            }
        });
    if !any {
        ui.weak("No bookings yet.");
    }
}

/// Open requests, the one that expires first on top.
pub fn requests_by_expiry(w: &World) -> Vec<&BookingRequest> {
    let mut v: Vec<&BookingRequest> = w.demand.requests.iter().collect();
    v.sort_by_key(|r| (r.expires, r.id));
    v
}

/// Confirmed and checked-in stays that have not ended, soonest arrival first.
pub fn upcoming_stays(w: &World, today: Day) -> Vec<&Booking> {
    let mut v: Vec<&Booking> = w
        .demand
        .bookings
        .values()
        .filter(|b| {
            matches!(
                b.status,
                BookingStatus::Confirmed | BookingStatus::CheckedIn
            ) && b.departure() > today
        })
        .collect();
    v.sort_by_key(|b| (b.arrival, b.departure(), b.id));
    v
}

fn request_row(
    ui: &mut egui::Ui,
    w: &World,
    t: &sim_core::Tuning,
    req: &BookingRequest,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
) {
    let guest = w.demand.guests.get(&req.guest);
    let who = guest.map_or_else(
        || "?".to_string(),
        |g| {
            format!(
                "{} ({}, party of {})",
                g.first_name,
                labels::archetype(g.archetype),
                g.party
            )
        },
    );
    ui.label(who);
    ui.label(room_name(w, req.room));
    ui.label(short_date(w, req.arrival));
    ui.label(req.nights.to_string());
    ui.label(labels::channel(req.channel));
    let total: Cents = req.prices.iter().copied().sum();
    let avg = Cents(total.0 / req.prices.len().max(1) as i64);
    ui.label(format!("{total} ({avg}/n)"));
    let hours = req.expires.0.saturating_sub(w.now().0) / TICKS_PER_HOUR as u64;
    ui.colored_label(if hours < 6 { WARN } else { GOOD }, format!("{hours} h"));
    ui.horizontal(|ui| {
        let effect = accept_effect(w, t, req);
        if ui
            .button("Accept")
            .on_hover_text(format!("Expected effect: {effect}"))
            .clicked()
        {
            cmds.push(PlayerCommand::Demand(DemandCommand::Accept(req.id)));
        }
        if ui.button("Decline").clicked() {
            cmds.push(PlayerCommand::Demand(DemandCommand::Decline(req.id)));
        }
        let default_eur = (avg.0 / 100).max(1) as u32;
        let price = form.counter.entry(req.id).or_insert(default_eur);
        ui.add(
            egui::DragValue::new(price)
                .range(1..=1000)
                .prefix("€")
                .suffix("/n"),
        );
        let offered = Cents::euros(*price as i64);
        let hint = format!(
            "Offer {offered} a night ({} in total). If it is above what the guest will pay, \
             they walk away.",
            offered * req.nights as i64
        );
        if ui.button("Counter").on_hover_text(hint).clicked() {
            cmds.push(PlayerCommand::Demand(DemandCommand::CounterOffer {
                request: req.id,
                nightly: offered,
            }));
        }
        if effect.contains("Ends KOR") {
            ui.colored_label(BAD, "KOR!");
        }
    });
}

fn guest_name(w: &World, id: sim_core::ids::GuestId) -> String {
    w.demand
        .guests
        .get(&id)
        .map_or_else(|| "?".into(), |g| g.first_name.clone())
}

/// Room display name.
pub fn room_name(w: &World, id: sim_core::ids::RoomId) -> String {
    w.house
        .room(id)
        .map_or_else(|| format!("{id}"), |r| r.name.clone())
}

/// "Fri 1/1" style date for a day.
pub fn short_date(w: &World, day: sim_core::Day) -> String {
    let d = w.clock.date_of(day);
    format!("{:?} {}/{}", d.weekday(), d.day, d.month)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::CancellationPolicy;
    use sim_core::ids::{BookingId, GuestId, RoomId};
    use sim_core::{NewGameConfig, Tick, Tuning};

    fn booking(id: u32, arrival: u32, nights: u32, status: BookingStatus) -> Booking {
        Booking {
            id: BookingId(id),
            request: RequestId(id),
            guest: GuestId(id),
            room: RoomId(1),
            arrival: Day(arrival),
            nights,
            party: 2,
            channel: Channel::PlatformA,
            prices: vec![Cents::euros(90); nights as usize],
            extras: Cents::ZERO,
            policy: CancellationPolicy::Moderate,
            status,
            messages: Vec::new(),
            ticket_warning: None,
            review_asked: false,
        }
    }

    #[test]
    fn stays_are_listed_soonest_first() {
        let mut w = World::new(NewGameConfig::default(), &Tuning::default());
        // Inserted in id order, which is not date order.
        for b in [
            booking(1, 20, 2, BookingStatus::Confirmed),
            booking(2, 5, 3, BookingStatus::Confirmed),
            booking(3, 3, 4, BookingStatus::CheckedIn),
            booking(4, 1, 1, BookingStatus::Confirmed), // ended before day 4
            booking(5, 9, 2, BookingStatus::Cancelled { late: false }),
        ] {
            w.demand.bookings.insert(b.id, b);
        }
        let ids: Vec<u32> = upcoming_stays(&w, Day(4)).iter().map(|b| b.id.0).collect();
        assert_eq!(ids, vec![3, 2, 1]);
    }

    #[test]
    fn requests_that_expire_first_come_first() {
        let mut w = World::new(NewGameConfig::default(), &Tuning::default());
        for (id, expires) in [(7, 50), (8, 20), (9, 35)] {
            w.demand.requests.push(BookingRequest {
                id: RequestId(id),
                guest: GuestId(id),
                room: RoomId(1),
                arrival: Day(10),
                nights: 2,
                channel: Channel::PlatformA,
                prices: vec![Cents::euros(90); 2],
                wtp: Cents::euros(100),
                expires: Tick(expires),
            });
        }
        let ids: Vec<u32> = requests_by_expiry(&w).iter().map(|r| r.id.0).collect();
        assert_eq!(ids, vec![8, 9, 7]);
    }

    #[test]
    fn platform_a_takes_fifteen_percent() {
        let t = DemandTuning::default();
        assert_eq!(
            channel_fee(&t, Channel::PlatformA, Cents::euros(200)),
            Cents::euros(30)
        );
        assert_eq!(
            channel_fee(&t, Channel::HostNetwork, Cents::euros(200)),
            Cents::ZERO
        );
    }
}
