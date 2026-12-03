//! Prices and calendar: per-room nightly / weekend price, minimum stay, open or closed, a
//! four-week calendar to block nights, channels, channel manager, cancellation policy and
//! the own website (GDD "Demand and booking model").
//!
//! Before a price is applied the panel shows the expected share of guests who would book
//! at it, from the same willingness-to-pay model the engine uses (`sim_demand::wtp`).

use super::bookings::short_date;
use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui::{self, Color32};
use sim_core::domain::guests::{CancellationPolicy, Channel, DemandCommand, DemandTuning};
use sim_core::domain::house::Room;
use sim_core::domain::rules::ComplianceItem;
use sim_core::ids::RoomId;
use sim_core::{Cents, PlayerCommand, Tuning, World};
use sim_demand::wtp;
use std::collections::BTreeMap;

/// Nights shown in the calendar.
const CALENDAR_NIGHTS: u32 = 28;

/// Price fields for one room, in whole euros.
#[derive(Debug, Clone, PartialEq)]
struct RoomForm {
    nightly: u32,
    weekend_on: bool,
    weekend: u32,
    min_stay: u32,
}

/// Form state for the panel.
#[derive(Debug, Default)]
pub struct Form {
    rooms: BTreeMap<RoomId, RoomForm>,
}

/// Standard normal CDF (Abramowitz–Stegun 7.1.26, |error| < 1.5e-7). Display only.
fn normal_cdf(z: f64) -> f64 {
    let x = z.abs() / std::f64::consts::SQRT_2;
    let k = 1.0 / (1.0 + 0.327_591_1 * x);
    let poly = k
        * (0.254_829_592
            + k * (-0.284_496_736
                + k * (1.421_413_741 + k * (-1.453_152_027 + k * 1.061_405_429))));
    let erf = 1.0 - poly * sim_core::math::exp(-x * x);
    if z >= 0.0 {
        0.5 * (1.0 + erf)
    } else {
        0.5 * (1.0 - erf)
    }
}

/// Share of requesting guests (weighted by the archetype mix) who would book a room of
/// quality `q` at an average nightly `price`, on an ordinary night through `channel`.
/// Mirrors the engine's check `price ≤ WTP × acceptance` with log-normal WTP.
pub fn booking_share(
    t: &DemandTuning,
    q: f64,
    rating: f64,
    policy: CancellationPolicy,
    channel: Channel,
    price: Cents,
) -> f64 {
    let accept = wtp::acceptance_mult(t, policy, channel);
    if price.0 <= 0 {
        return 1.0;
    }
    if accept <= 0.0 || t.wtp_sigma <= 0.0 {
        return 0.0;
    }
    let total: f64 = t.archetypes.iter().map(|a| a.share).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let ln_p = sim_core::math::ln(price.0 as f64 / accept);
    t.archetypes
        .iter()
        .map(|a| {
            let m = wtp::wtp_median(t, a.segment, q, rating, 1.0);
            let z = (ln_p - sim_core::math::ln(m)) / t.wtp_sigma;
            a.share * (1.0 - normal_cdf(z))
        })
        .sum::<f64>()
        / total
}

fn room_form(w: &World, t: &DemandTuning, room: &Room) -> RoomForm {
    match w.demand.pricing.get(&room.id) {
        Some(p) => RoomForm {
            nightly: (p.nightly.0 / 100) as u32,
            weekend_on: p.weekend.is_some(),
            weekend: (p.weekend.unwrap_or(p.nightly).0 / 100) as u32,
            min_stay: p.min_stay,
        },
        None => {
            // Suggest the standard-segment median for this room's quality.
            let m = wtp::wtp_median(
                t,
                sim_core::domain::guests::Segment::Standard,
                room.quality(),
                w.stay.rating,
                1.0,
            );
            let eur = (m / 100.0).round().max(1.0) as u32;
            RoomForm {
                nightly: eur,
                weekend_on: false,
                weekend: eur,
                min_stay: t.default_min_stay,
            }
        }
    }
}

/// Draw the panel.
pub fn show(ui: &mut egui::Ui, game: &GameState, form: &mut Form, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let t = &game.engine.tuning().demand;
    ui.heading("Room prices");
    let guest_rooms: Vec<&Room> = w.house.guest_rooms().collect();
    if guest_rooms.is_empty() {
        ui.weak("No guest rooms yet. Make a room a guest room in the House tab.");
    }
    for room in &guest_rooms {
        price_row(ui, w, t, room, form, cmds);
        ui.separator();
    }

    ui.heading("Calendar");
    calendar(ui, w, &guest_rooms, cmds);

    ui.add_space(8.0);
    ui.heading("Channels");
    registration_note(ui, w, game.engine.tuning());
    channels(ui, w, game.engine.tuning(), cmds);

    ui.add_space(8.0);
    ui.heading("Cancellation policy");
    ui.horizontal(|ui| {
        for (p, label) in [
            (CancellationPolicy::Flexible, "Flexible"),
            (CancellationPolicy::Moderate, "Moderate"),
            (CancellationPolicy::Strict, "Strict"),
        ] {
            let (acc, cancel, days, payout) = t.policies[p.index()];
            let hint = format!(
                "Acceptance ×{acc:.2}, {:.0}% cancel; late cancels ({days} days) pay {:.0}%",
                cancel * 100.0,
                payout * 100.0
            );
            if ui
                .selectable_label(w.demand.policy == p, label)
                .on_hover_text(hint)
                .clicked()
                && w.demand.policy != p
            {
                cmds.push(PlayerCommand::Demand(DemandCommand::SetCancellationPolicy(
                    p,
                )));
            }
        }
    });
}

fn price_row(
    ui: &mut egui::Ui,
    w: &World,
    t: &DemandTuning,
    room: &Room,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
) {
    let current = w.demand.pricing.get(&room.id);
    let f = form
        .rooms
        .entry(room.id)
        .or_insert_with(|| room_form(w, t, room));
    ui.horizontal(|ui| {
        ui.strong(&room.name);
        ui.label(format!("quality q {:.2}", room.quality()));
        if room.bed_tier.is_none() {
            ui.colored_label(WARN, "no bed yet: furnish it in the House tab");
        }
        match current {
            None => {
                ui.colored_label(WARN, "not priced: no requests until you set a price");
            }
            Some(p) => {
                let wk = p
                    .weekend
                    .map_or(String::new(), |c| format!(", Fri/Sat {c}"));
                ui.weak(format!(
                    "now {}{wk}, min {} n, {}",
                    p.nightly,
                    p.min_stay,
                    if p.open { "open" } else { "closed" }
                ));
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("Sun–Thu");
        ui.add(
            egui::DragValue::new(&mut f.nightly)
                .range(1..=1000)
                .prefix("€"),
        );
        ui.checkbox(&mut f.weekend_on, "Fri/Sat");
        ui.add_enabled(
            f.weekend_on,
            egui::DragValue::new(&mut f.weekend)
                .range(1..=1000)
                .prefix("€"),
        );
        ui.label("Min stay");
        ui.add(
            egui::DragValue::new(&mut f.min_stay)
                .range(1..=14)
                .suffix(" n"),
        );
        let nightly = Cents::euros(f.nightly as i64);
        let weekend = f.weekend_on.then(|| Cents::euros(f.weekend as i64));
        let changed = current.is_none_or(|p| {
            p.nightly != nightly || p.weekend != weekend || p.min_stay != f.min_stay
        });
        if ui
            .add_enabled(changed, egui::Button::new("Apply"))
            .clicked()
        {
            cmds.push(PlayerCommand::Demand(DemandCommand::SetPrice {
                room: room.id,
                nightly,
                weekend,
            }));
            if current.is_none_or(|p| p.min_stay != f.min_stay) {
                cmds.push(PlayerCommand::Demand(DemandCommand::SetMinStay {
                    room: room.id,
                    nights: f.min_stay,
                }));
            }
        }
        if let Some(p) = current {
            let (label, open) = if p.open {
                ("Close for bookings", false)
            } else {
                ("Open for bookings", true)
            };
            if ui.button(label).clicked() {
                cmds.push(PlayerCommand::Demand(DemandCommand::SetRoomOpen {
                    room: room.id,
                    open,
                }));
            }
        }
    });
    // Expected effect before committing.
    let share = |eur: u32| {
        booking_share(
            t,
            room.quality(),
            w.stay.rating,
            w.demand.policy,
            Channel::PlatformA,
            Cents::euros(eur as i64),
        )
    };
    let s = share(f.nightly);
    let color = if s >= 0.5 {
        GOOD
    } else if s >= 0.25 {
        WARN
    } else {
        BAD
    };
    let mut text = format!(
        "At €{} about {:.0}% of guests who ask would book (ordinary night, platform A, rating {:.1})",
        f.nightly,
        s * 100.0,
        w.stay.rating
    );
    if f.weekend_on {
        text.push_str(&format!(
            "; Fri/Sat €{}: {:.0}%",
            f.weekend,
            share(f.weekend) * 100.0
        ));
    }
    ui.colored_label(color, text);
}

fn calendar(ui: &mut egui::Ui, w: &World, rooms: &[&Room], cmds: &mut Vec<PlayerCommand>) {
    if rooms.is_empty() {
        return;
    }
    let today = w.today();
    ui.weak("Click a free night to block it, a blocked night to free it. Hover for details.");
    egui::Grid::new("calendar")
        .spacing([2.0, 2.0])
        .show(ui, |ui| {
            ui.label("");
            for i in 0..CALENDAR_NIGHTS {
                let d = w.clock.date_of(today.plus(i));
                let wd = format!("{:?}", d.weekday());
                ui.weak(format!("{}\n{}", &wd[..2.min(wd.len())], d.day));
            }
            ui.end_row();
            for room in rooms {
                ui.label(&room.name);
                for i in 0..CALENDAR_NIGHTS {
                    let night = today.plus(i);
                    let booked = w.demand.in_house_on(night).find(|b| b.room == room.id);
                    let blocked = w.demand.is_blocked(room.id, night);
                    let (fill, hint): (Color32, String) = if let Some(b) = booked {
                        let name = w
                            .demand
                            .guests
                            .get(&b.guest)
                            .map_or("guest", |g| g.first_name.as_str());
                        (
                            Color32::from_rgb(70, 120, 200),
                            format!("Booked: {name}, {}", b.price_on(night).unwrap_or_default()),
                        )
                    } else if !room.bookable_on(night) {
                        (BAD, "Room closed or not ready".into())
                    } else if blocked {
                        (Color32::DARK_GRAY, "Blocked".into())
                    } else {
                        (GOOD, "Free".into())
                    };
                    let hint = format!("{}: {hint}", short_date(w, night));
                    let btn = egui::Button::new("")
                        .fill(fill)
                        .min_size(egui::vec2(18.0, 18.0));
                    if ui.add(btn).on_hover_text(hint).clicked() && booked.is_none() {
                        let cmd = if blocked {
                            DemandCommand::UnblockNights {
                                room: room.id,
                                from: night,
                                to: night,
                            }
                        } else {
                            DemandCommand::BlockNights {
                                room: room.id,
                                from: night,
                                to: night,
                            }
                        };
                        cmds.push(PlayerCommand::Demand(cmd));
                    }
                }
                ui.end_row();
            }
        });
}

/// Platforms delist a listing without a registration number; say so where the player lists.
fn registration_note(ui: &mut egui::Ui, w: &World, tuning: &Tuning) {
    if w.rules.has(ComplianceItem::RegistrationNumber) {
        return;
    }
    let countdown = super::permits::delisting_countdown(w, tuning);
    if countdown.is_empty() {
        ui.colored_label(
            WARN,
            format!(
                "Platforms need a registration number (Permits tab), or they delist you after \
                 {} days.",
                tuning.rules.regulation.delist_after_days
            ),
        );
    }
    for (channel, left) in countdown {
        ui.colored_label(
            BAD,
            format!(
                "{} delists you in {left} day(s): get a registration number in the Permits tab.",
                labels::channel(channel)
            ),
        );
    }
}

fn channels(ui: &mut egui::Ui, w: &World, tuning: &Tuning, cmds: &mut Vec<PlayerCommand>) {
    let t = &tuning.demand;
    egui::Grid::new("channels")
        .striped(true)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for spec in &t.channels {
                if spec.channel == Channel::HostNetwork {
                    // Referrals come from events, not a listing.
                    continue;
                }
                let mut listed = w
                    .demand
                    .channels
                    .get(&spec.channel)
                    .is_some_and(|l| l.listed);
                let vis = if spec.channel == Channel::OwnWebsite {
                    w.demand.website_visibility
                } else {
                    spec.visibility
                };
                if ui
                    .checkbox(&mut listed, labels::channel(spec.channel))
                    .on_hover_text(format!(
                        "Visibility {vis:.2}, host fee {:.1}%, acceptance ×{:.2}",
                        spec.fee_bp as f64 / 100.0,
                        spec.acceptance_mult
                    ))
                    .changed()
                {
                    cmds.push(PlayerCommand::Demand(DemandCommand::SetChannelListed {
                        channel: spec.channel,
                        listed,
                    }));
                }
                ui.weak(format!(
                    "visibility {vis:.2}, fee {:.1}%",
                    spec.fee_bp as f64 / 100.0
                ));
                if spec.channel == Channel::OwnWebsite {
                    let max = t.website_max_level;
                    ui.label(format!("level {}/{max}", w.demand.website_level));
                    if ui
                        .add_enabled(
                            w.demand.website_level < max,
                            egui::Button::new("Improve website"),
                        )
                        .on_hover_text(format!(
                            "Visibility {:.2} -> {:.2}",
                            w.demand.website_visibility,
                            (w.demand.website_visibility + t.website_visibility_per_level)
                                .min(t.website_visibility_max)
                        ))
                        .clicked()
                    {
                        cmds.push(PlayerCommand::Demand(DemandCommand::UpgradeWebsite));
                    }
                }
                ui.end_row();
            }
        });
    let mut cm = w.demand.channel_manager;
    let listed = w.demand.channels.values().filter(|l| l.listed).count();
    let hint = format!(
        "{}/month. Without it each extra channel adds a {:.0}% double-booking chance per booking \
         (you list on {listed}).",
        tuning.finance.channel_manager_month,
        t.double_booking_per_channel * 100.0
    );
    if ui
        .checkbox(&mut cm, "Channel manager (shared calendar)")
        .on_hover_text(hint)
        .changed()
    {
        cmds.push(PlayerCommand::Demand(DemandCommand::SetChannelManager(cm)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_cdf_matches_table() {
        assert!((normal_cdf(0.0) - 0.5).abs() < 1e-6);
        assert!((normal_cdf(1.0) - 0.841_344_7).abs() < 1e-6);
        assert!((normal_cdf(-1.96) - 0.024_997_9).abs() < 1e-6);
    }

    #[test]
    fn booking_share_falls_with_price() {
        let t = DemandTuning::default();
        let s = |eur| {
            booking_share(
                &t,
                1.0,
                8.0,
                CancellationPolicy::Moderate,
                Channel::PlatformA,
                Cents::euros(eur),
            )
        };
        assert!(s(40) > 0.9);
        assert!(s(60) > s(90));
        assert!(s(90) > s(150));
        assert!(s(400) < 0.01);
    }

    #[test]
    fn single_segment_share_is_half_at_the_median() {
        let mut t = DemandTuning::default();
        t.archetypes
            .retain(|a| a.segment == sim_core::domain::guests::Segment::Standard);
        let median = wtp::wtp_median(
            &t,
            sim_core::domain::guests::Segment::Standard,
            1.0,
            8.0,
            1.0,
        );
        let accept = wtp::acceptance_mult(&t, CancellationPolicy::Moderate, Channel::PlatformA);
        let price = Cents((median * accept).round() as i64);
        let s = booking_share(
            &t,
            1.0,
            8.0,
            CancellationPolicy::Moderate,
            Channel::PlatformA,
            price,
        );
        assert!((s - 0.5).abs() < 0.01, "share {s}");
    }
}
