//! Messages: the guests' pre-arrival messages, with reply buttons and the "book your tickets
//! early" tip (GDD "Pre-arrival messaging" and "Warn about big attractions").
//!
//! Before this panel the feed said "Message from …" but the UI had no way to read the text or
//! to send `DemandCommand::ReplyToMessage`, so every message went unanswered: after 24 hours
//! the booking fell to the slow tier (cancel ×1.3, a "slow replies" note at check-in) and the
//! wishlist stayed hidden until arrival, so the ticket tip was never possible.
//!
//! A message's text counts as seen once it is on screen, as with reviews.

use super::bookings::{room_name, short_date};
use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use narrator::Source;
use sim_core::domain::guests::{
    Booking, BookingStatus, DemandCommand, DemandTuning, Guest, GuestMessage, ReplyStyle,
};
use sim_core::ids::NarrationId;
use sim_core::time::TICKS_PER_HOUR;
use sim_core::{PlayerCommand, Tick, World};
use sim_demand::messages::{ReplyTier, completed_stays, in_ticket_peak, reply_tier};

/// Bookings whose messages the host can still answer.
fn live(b: &Booking) -> bool {
    matches!(
        b.status,
        BookingStatus::Confirmed | BookingStatus::CheckedIn
    )
}

/// Messages that have arrived by `now`.
fn arrived(b: &Booking, now: Tick) -> impl Iterator<Item = &GuestMessage> {
    b.messages.iter().filter(move |m| m.at <= now)
}

/// Unanswered messages on live bookings (the tab count).
pub fn unanswered(w: &World) -> usize {
    let now = w.now();
    w.demand
        .bookings
        .values()
        .filter(|b| live(b))
        .map(|b| arrived(b, now).filter(|m| m.reply.is_none()).count())
        .sum()
}

/// Whole hours from `from` to `to` (0 if `to` is earlier).
fn hours(from: Tick, to: Tick) -> u64 {
    to.0.saturating_sub(from.0) / TICKS_PER_HOUR as u64
}

/// What answering a message now does, and how urgent it is. `age_h` is the message's age.
pub fn reply_window(t: &DemandTuning, age_h: u64) -> (String, egui::Color32) {
    let personal = t.reply_personal_hours as u64;
    let slow = t.reply_slow_hours as u64;
    if age_h < personal {
        (
            format!(
                "{} h left for a personal reply (cancel risk ×{}, guest feels like a friend)",
                personal - age_h,
                t.reply_cancel_mult[0]
            ),
            GOOD,
        )
    } else if age_h < slow {
        (
            format!(
                "{} h left before it counts as slow (cancel risk ×{})",
                slow - age_h,
                t.reply_cancel_mult[2]
            ),
            WARN,
        )
    } else {
        (
            format!(
                "Waiting {age_h} h: counts as a slow reply (cancel risk ×{})",
                t.reply_cancel_mult[2]
            ),
            BAD,
        )
    }
}

/// One line on the booking's reply tier so far.
fn tier_line(t: &DemandTuning, tier: ReplyTier) -> Option<(String, egui::Color32)> {
    match tier {
        ReplyTier::None => None,
        ReplyTier::Personal => Some((
            format!(
                "Personal replies: cancel risk ×{}, +{} host at check-in",
                t.reply_cancel_mult[0], t.reply_host_delta[0]
            ),
            GOOD,
        )),
        ReplyTier::Saved => Some((
            format!(
                "Friendly replies: cancel risk ×{}, +{} host at check-in",
                t.reply_cancel_mult[1], t.reply_host_delta[1]
            ),
            GOOD,
        )),
        ReplyTier::Slow => Some((
            format!(
                "Slow replies: cancel risk ×{}, {} host at check-in",
                t.reply_cancel_mult[2], t.reply_host_delta[2]
            ),
            BAD,
        )),
    }
}

/// Draw the panel.
pub fn show(
    ui: &mut egui::Ui,
    game: &GameState,
    cmds: &mut Vec<PlayerCommand>,
    seen: &mut Vec<NarrationId>,
) {
    let w = game.engine.world();
    let t = &game.engine.tuning().demand;
    let now = w.now();
    ui.heading("Guest messages");
    ui.weak(format!(
        "Guests write before they arrive. A personal reply within {} h makes them less likely \
         to cancel and warmer at check-in; no reply within {} h does the opposite. Answering \
         within {} h also tells you their plans, so you can tip them to book tickets early.",
        t.reply_personal_hours, t.reply_slow_hours, t.reply_slow_hours
    ));
    ui.add_space(6.0);

    let mut list: Vec<&Booking> = w
        .demand
        .bookings
        .values()
        .filter(|b| live(b) && arrived(b, now).next().is_some())
        .collect();
    // Unanswered first, then the oldest waiting message, then arrival.
    list.sort_by_key(|b| {
        let oldest = arrived(b, now)
            .filter(|m| m.reply.is_none())
            .map(|m| m.at)
            .min();
        (oldest.is_none(), oldest, b.arrival, b.id)
    });
    if list.is_empty() {
        ui.weak("No messages from upcoming guests.");
        return;
    }
    let saved_ok = completed_stays(w) >= t.saved_replies_after_stays;
    for b in list {
        conversation(ui, game, w, t, b, saved_ok, cmds, seen);
        ui.add_space(6.0);
    }
}

#[allow(clippy::too_many_arguments)]
fn conversation(
    ui: &mut egui::Ui,
    game: &GameState,
    w: &World,
    t: &DemandTuning,
    b: &Booking,
    saved_ok: bool,
    cmds: &mut Vec<PlayerCommand>,
    seen: &mut Vec<NarrationId>,
) {
    let now = w.now();
    let guest = w.demand.guests.get(&b.guest);
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let who = guest.map_or_else(
                || "A guest".into(),
                |g| {
                    format!(
                        "{} ({}, party of {})",
                        g.first_name,
                        labels::archetype(g.archetype),
                        g.party
                    )
                },
            );
            ui.strong(who);
            ui.weak(format!(
                "{} · arrives {} · {} n",
                room_name(w, b.room),
                short_date(w, b.arrival),
                b.nights
            ));
            if b.status == BookingStatus::CheckedIn {
                ui.weak("· in the house");
            }
        });
        if let Some((line, c)) = tier_line(t, reply_tier(b, now, t)) {
            ui.colored_label(c, line);
        }

        for m in arrived(b, now) {
            message(ui, game, w, m, seen);
        }

        if let Some(m) = arrived(b, now).find(|m| m.reply.is_none()) {
            let (line, c) = reply_window(t, hours(m.at, now));
            ui.colored_label(c, line);
            ui.horizontal(|ui| {
                let (lo, hi) = t.reply_minutes_personal;
                if ui
                    .button("Write a personal reply")
                    .on_hover_text(format!(
                        "Takes {lo}–{hi} minutes of your time. Best result if sent within {} h.",
                        t.reply_personal_hours
                    ))
                    .clicked()
                {
                    cmds.push(PlayerCommand::Demand(DemandCommand::ReplyToMessage {
                        booking: b.id,
                        style: ReplyStyle::Personal,
                    }));
                }
                let saved = ui
                    .add_enabled(saved_ok, egui::Button::new("Send a saved reply"))
                    .on_hover_text(format!(
                        "Takes {} minutes. Friendly, but less personal.",
                        t.reply_minutes_saved
                    ))
                    .on_disabled_hover_text(format!(
                        "Saved replies unlock after {} finished stays.",
                        t.saved_replies_after_stays
                    ));
                if saved.clicked() {
                    cmds.push(PlayerCommand::Demand(DemandCommand::ReplyToMessage {
                        booking: b.id,
                        style: ReplyStyle::Saved,
                    }));
                }
            });
        }

        if let Some(g) = guest {
            plans(ui, w, t, b, g, cmds);
        }
    });
}

fn message(
    ui: &mut egui::Ui,
    game: &GameState,
    w: &World,
    m: &GuestMessage,
    seen: &mut Vec<NarrationId>,
) {
    let now = w.now();
    let narrated = m
        .narration
        .and_then(|id| game.narrator.text(id).map(|n| (id, n)));
    let resp = ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.weak(format!(
                "{} · {} h ago",
                labels::message_topic(m.topic),
                hours(m.at, now)
            ));
            if m.reply.is_none() {
                ui.colored_label(WARN, "unanswered");
            }
        });
        match &narrated {
            Some((_, n)) => {
                ui.label(egui::RichText::new(format!("“{}”", n.text.body)).italics());
                if let Source::Model(_) = n.source {
                    ui.weak("Written by the AI narrator.");
                }
            }
            None => {
                ui.weak("(the message is still loading)");
            }
        }
        if let Some((style, at)) = m.reply {
            let how = match style {
                ReplyStyle::Personal => "a personal reply",
                ReplyStyle::Saved => "a saved reply",
            };
            ui.weak(format!("You sent {how} after {} h.", hours(m.at, at)));
        }
    });
    if let Some((id, n)) = narrated
        && !n.seen
        && ui.is_rect_visible(resp.response.rect)
    {
        seen.push(id);
    }
}

/// The guest's plans once known, and the ticket tip.
fn plans(
    ui: &mut egui::Ui,
    w: &World,
    t: &DemandTuning,
    b: &Booking,
    g: &Guest,
    cmds: &mut Vec<PlayerCommand>,
) {
    if !g.wishlist_known {
        return;
    }
    if g.wishlist.is_empty() {
        ui.weak("Plans: nothing special, just a relaxed stay.");
        return;
    }
    let list: Vec<&str> = g.wishlist.iter().map(|a| labels::attraction(*a)).collect();
    ui.label(format!("Plans: {}.", list.join(", ")));
    let ticketed: Vec<&str> = g
        .wishlist
        .iter()
        .filter(|a| t.ticket_attractions.contains(a))
        .map(|a| labels::attraction(*a))
        .collect();
    if ticketed.is_empty() {
        return;
    }
    if let Some(day) = b.ticket_warning {
        let before = day.days_until(b.arrival);
        ui.weak(format!(
            "You told them to book tickets {before} days before arrival."
        ));
        return;
    }
    if b.status != BookingStatus::Confirmed {
        return;
    }
    let days = w.today().days_until(b.arrival);
    let peak = in_ticket_peak(t, w.clock.date_of(b.arrival));
    let early = days >= t.ticket_early_days as i64;
    let (miss_now, miss_never) = (
        if early {
            t.ticket_miss[0]
        } else {
            t.ticket_miss[1]
        },
        if peak {
            t.ticket_miss[2]
        } else {
            t.ticket_miss[3]
        },
    );
    ui.horizontal_wrapped(|ui| {
        let resp = ui.button("Tip: book tickets early").on_hover_text(format!(
            "Takes {} minutes. {} sells out{}. Tip now ({days} days ahead): {:.0}% chance they \
             still miss out{}. No tip: {:.0}%, and a bad mark at check-in if they miss it.",
            t.ticket_warning_minutes,
            ticketed.join(" and "),
            if peak { ", and it is peak season" } else { "" },
            miss_now * 100.0,
            if early {
                ", and they thank you for it"
            } else {
                ""
            },
            miss_never * 100.0
        ));
        if resp.clicked() {
            cmds.push(PlayerCommand::Demand(DemandCommand::SendTicketWarning(
                b.id,
            )));
        }
        let c = if early { GOOD } else { WARN };
        ui.colored_label(
            c,
            format!(
                "{} {} tickets ahead; arrival in {days} days.",
                ticketed.join(" and "),
                if ticketed.len() > 1 { "need" } else { "needs" }
            ),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reply_window_moves_from_personal_to_slow() {
        let t = DemandTuning::default();
        assert_eq!(reply_window(&t, 0).1, GOOD);
        assert!(reply_window(&t, 0).0.starts_with("12 h left"));
        assert_eq!(reply_window(&t, 12).1, WARN);
        assert!(reply_window(&t, 12).0.starts_with("12 h left before"));
        assert_eq!(reply_window(&t, 24).1, BAD);
    }
}
