//! Reviews: rating and tier, the published reviews with their narrated text, reply buttons,
//! and "ask for a review" for guests in the house (GDD "Guests, satisfaction and reviews":
//! Reviews, Reputation tiers). A review's text counts as seen once it is on screen, so a
//! late model text no longer replaces it.

use super::bookings::short_date;
use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui::{self, Color32};
use narrator::Source;
use sim_core::domain::stay::{FactTag, Review, ReviewReplyTone, StayCommand, StayTuning};
use sim_core::ids::NarrationId;
use sim_core::{PlayerCommand, World};

/// Reviews shown at most (newest first).
const SHOWN: usize = 40;

/// A review counts as new for this many days after it goes public.
const NEW_DAYS: u32 = 2;

/// Colour for a 0–10 review score.
pub fn score_color(score: f64) -> Color32 {
    if score >= 8.5 {
        GOOD
    } else if score >= 7.0 {
        WARN
    } else {
        BAD
    }
}

/// True for fact tags that are complaints.
pub fn is_complaint(tag: FactTag) -> bool {
    use FactTag::*;
    matches!(
        tag,
        Dusty
            | TooHot
            | TooCold
            | LateBreakfast
            | DietMissed
            | SlowReplies
            | CheckInWait
            | ThinWalls
            | NoisyKids
            | WeakWifi
            | ColdShower
            | Leak
            | SharedBathroom
            | MissedAttraction
            | CatAllergy
            | Overpriced
    )
}

/// What a reply of `tone` to `review` does (GDD: calm after a bad review +2% acceptance for
/// 90 days, defensive −3%; both take 15 minutes).
pub fn reply_effect(t: &StayTuning, review: &Review, tone: ReviewReplyTone) -> String {
    let effect = match tone {
        ReviewReplyTone::Calm if review.score < t.bad_review_below => Some(t.calm_reply_effect),
        ReviewReplyTone::Calm => None,
        ReviewReplyTone::Defensive => Some(t.defensive_reply_effect),
    };
    let what = match effect {
        Some(e) => format!(
            "Booking acceptance {:+.0}% for {} days",
            e * 100.0,
            t.reply_effect_days
        ),
        None => "No effect on bookings (the review is not bad)".into(),
    };
    format!("{what}. Takes {} minutes.", t.reply_minutes)
}

/// Draw the panel.
pub fn show(
    ui: &mut egui::Ui,
    game: &GameState,
    cmds: &mut Vec<PlayerCommand>,
    seen: &mut Vec<NarrationId>,
) {
    let w = game.engine.world();
    let t = &game.engine.tuning().stay;
    let today = w.today();
    let stay = &w.stay;
    ui.horizontal(|ui| {
        ui.heading(format!("Rating {:.1}", stay.rating));
        ui.label(format!(
            "{} · {} published reviews",
            labels::reputation(stay.tier),
            stay.review_count
        ));
        let waiting = stay.reviews.iter().filter(|r| r.publish > today).count();
        if waiting > 0 {
            ui.weak(format!("{waiting} written, not public yet"));
        }
        let mult = stay.reply_acceptance_mult(today);
        if (mult - 1.0).abs() > 1e-9 {
            ui.colored_label(
                if mult > 1.0 { GOOD } else { BAD },
                format!("Replies: acceptance {:+.0}%", (mult - 1.0) * 100.0),
            );
        }
    });

    ask_for_reviews(ui, w, cmds);
    ui.separator();

    let mut published: Vec<&Review> = stay.published_on(today).collect();
    published.sort_by_key(|r| std::cmp::Reverse((r.publish, r.id)));
    if published.is_empty() {
        ui.weak("No reviews yet. Guests write one after checkout, sometimes.");
    }
    for r in published.into_iter().take(SHOWN) {
        review(ui, game, w, t, r, cmds, seen);
        ui.add_space(6.0);
    }
}

fn ask_for_reviews(ui: &mut egui::Ui, w: &World, cmds: &mut Vec<PlayerCommand>) {
    if w.stay.open.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("Guests in the house:");
        for (b, rec) in &w.stay.open {
            let name = w
                .demand
                .bookings
                .get(b)
                .and_then(|b| w.demand.guests.get(&b.guest))
                .map_or("?", |g| g.first_name.as_str());
            if rec.review_asked {
                ui.weak(format!("{name} (asked)"));
            } else if ui
                .button(format!("Ask {name} for a review"))
                .on_hover_text("A polite ask at checkout: +10 points chance they write one.")
                .clicked()
            {
                cmds.push(PlayerCommand::Stay(StayCommand::AskForReview(*b)));
            }
        }
    });
}

fn review(
    ui: &mut egui::Ui,
    game: &GameState,
    w: &World,
    t: &StayTuning,
    r: &Review,
    cmds: &mut Vec<PlayerCommand>,
    seen: &mut Vec<NarrationId>,
) {
    let narrated = r
        .text
        .and_then(|id| game.narrator.text(id).map(|n| (id, n)));
    let resp = egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.colored_label(
                score_color(r.score),
                egui::RichText::new(format!("{:.1}", r.score)).strong(),
            )
            .on_hover_ui(|ui| {
                for (f, v) in &r.factors {
                    ui.label(format!("{}: {v:.1}", labels::factor(*f)));
                }
            });
            let guest = w.demand.guests.get(&r.guest);
            let who = guest.map_or_else(
                || "A guest".into(),
                |g| format!("{} ({})", g.first_name, labels::archetype(g.archetype)),
            );
            ui.strong(who);
            ui.weak(format!(
                "{} · {}",
                labels::channel(r.channel),
                short_date(w, r.publish)
            ));
            // "New" by date: the text is marked seen the moment it is on screen.
            if w.today().0.saturating_sub(r.publish.0) <= NEW_DAYS {
                ui.colored_label(GOOD, "new");
            }
        });
        match narrated {
            Some((_, n)) => {
                if let Some(title) = &n.text.title {
                    ui.strong(title);
                }
                ui.label(&n.text.body);
                if let Source::Model(_) = n.source {
                    ui.weak("Written by the AI narrator.");
                }
            }
            None => {
                ui.weak("(no text)");
            }
        }
        ui.horizontal_wrapped(|ui| {
            for tag in &r.tags {
                let c = if is_complaint(*tag) { BAD } else { GOOD };
                ui.colored_label(c, format!("#{}", labels::fact(*tag)));
            }
        });
        ui.horizontal(|ui| match r.reply {
            Some(tone) => {
                ui.weak(format!("You replied ({}).", labels::reply_tone(tone)));
            }
            None => {
                for (label, tone) in [
                    ("Reply calmly", ReviewReplyTone::Calm),
                    ("Reply defensively", ReviewReplyTone::Defensive),
                ] {
                    if ui
                        .button(label)
                        .on_hover_text(reply_effect(t, r, tone))
                        .clicked()
                    {
                        cmds.push(PlayerCommand::Stay(StayCommand::ReplyToReview {
                            review: r.id,
                            tone,
                        }));
                    }
                }
            }
        });
    });
    if let Some((id, n)) = narrated
        && !n.seen
        && ui.is_rect_visible(resp.response.rect)
    {
        seen.push(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::domain::guests::Channel;
    use sim_core::ids::{BookingId, GuestId, ReviewId};
    use sim_core::time::Day;

    fn review(score: f64) -> Review {
        Review {
            id: ReviewId(1),
            booking: BookingId(1),
            guest: GuestId(1),
            channel: Channel::PlatformA,
            written: Day(0),
            publish: Day(1),
            score,
            factors: Default::default(),
            tags: vec![],
            text: None,
            reply: None,
        }
    }

    #[test]
    fn reply_hover_matches_the_gdd() {
        let t = StayTuning::default();
        let bad = review(5.0);
        assert!(
            reply_effect(&t, &bad, ReviewReplyTone::Calm)
                .starts_with("Booking acceptance +2% for 90 days")
        );
        assert!(reply_effect(&t, &review(9.0), ReviewReplyTone::Calm).starts_with("No effect"));
        assert!(
            reply_effect(&t, &bad, ReviewReplyTone::Defensive)
                .starts_with("Booking acceptance -3%")
        );
    }

    #[test]
    fn complaints_are_flagged() {
        assert!(is_complaint(FactTag::ColdShower));
        assert!(!is_complaint(FactTag::ComfyBed));
    }
}
