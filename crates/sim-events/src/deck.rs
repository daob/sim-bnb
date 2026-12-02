//! The deck, its conditions, the storyteller's weights and the daily draw.
//! GDD: "Events, seasons and variation" (Event cards, The storyteller).

use crate::effects;
use sim_core::domain::calendar::Season;
use sim_core::domain::events::{
    CardInstance, Condition, Deck, Effect, EventCard, EventsEvent, EventsState, EventsTuning,
};
use sim_core::event::SimEventKind;
use sim_core::ids::{BookingId, CardInstanceId};
use sim_core::math::clamp_finite;
use sim_core::narration::{NarrationCard, Priority};
use sim_core::rng::{self, StreamId};
use sim_core::time::{Day, TICKS_PER_HOUR, Tick};
use sim_core::{CommandOutcome, Ctx, World};
use std::sync::OnceLock;

/// The embedded deck from `sim-content/data/events.ron`, parsed once. Empty if the file
/// does not parse (a test in this crate and in `sim-content` makes sure it does).
pub fn deck() -> &'static [EventCard] {
    static DECK: OnceLock<Vec<EventCard>> = OnceLock::new();
    DECK.get_or_init(|| sim_content::cards::event_deck().unwrap_or_default())
}

/// Card by key.
pub fn find<'a>(cards: &'a [EventCard], key: &str) -> Option<&'a EventCard> {
    cards.iter().find(|c| c.key == key)
}

/// True if a single condition holds today.
pub fn condition_holds(world: &World, cond: &Condition) -> bool {
    let today = world.today();
    match cond {
        Condition::GuestsInHouse => world.demand.in_house_on(today).next().is_some(),
        Condition::Months(from, to) => {
            let m = world.date().month;
            if from <= to {
                (*from..=*to).contains(&m)
            } else {
                m >= *from || m <= *to
            }
        }
        Condition::CashBelow(c) => world.cash() < *c,
        Condition::HarmonyBelow(h) => world.household.household_harmony() < *h,
        Condition::SystemBelow(sys, c) => world
            .house
            .systems
            .get(sys)
            .is_some_and(|s| s.condition < *c),
        Condition::RatingAtLeast(r) => world.stay.rating >= *r,
        Condition::DayAtLeast(d) => today.0 >= *d,
    }
}

/// True if the card may be drawn today: all conditions hold, it is off cooldown and not
/// already waiting for an answer.
pub fn eligible(world: &World, card: &EventCard) -> bool {
    let today = world.today();
    world
        .events
        .cooldowns
        .get(&card.key)
        .is_none_or(|d| today >= *d)
        && !world.events.pending.iter().any(|p| p.card == card.key)
        && card.conditions.iter().all(|c| condition_holds(world, c))
}

/// A "costly house failure": a bad House card where some option costs money.
pub fn is_costly_failure(card: &EventCard) -> bool {
    card.deck == Deck::House
        && card.bad
        && card
            .options
            .iter()
            .flat_map(|o| o.effects.iter())
            .any(|e| matches!(e, Effect::Cash(c) if c.0 < 0))
}

/// Social and story decks, raised after a quiet stretch.
pub fn is_social(card: &EventCard) -> bool {
    matches!(card.deck, Deck::Guests | Deck::Family | Deck::Community)
}

/// Storyteller: true if bad cards are at half weight today. That is the case for
/// `bad_damp_days` after `bad_streak` bad events fell within `bad_window_days`.
pub fn bad_damped(state: &EventsState, today: Day, t: &EventsTuning) -> bool {
    let n = t.bad_streak as usize;
    if n == 0 || state.recent_bad.len() < n {
        return false;
    }
    state.recent_bad.windows(n).any(|w| {
        let (first, last) = (w[0], w[n - 1]);
        first.days_until(last) < t.bad_window_days as i64
            && last.days_until(today) >= 0
            && last.days_until(today) < t.bad_damp_days as i64
    })
}

/// Storyteller: true if no card was drawn for `quiet_days`.
pub fn is_quiet(state: &EventsState, today: Day, t: &EventsTuning) -> bool {
    let since = state
        .last_drawn
        .map_or(today.0 as i64 + 1, |d| d.days_until(today));
    since >= t.quiet_days as i64
}

/// Draw weights for every card in `cards` (0 for ineligible ones), after season and the
/// storyteller rules. Bad cards together get the difficulty's bad-event share before the
/// bad-streak damping, so the GDD's 30/45/55% holds on average.
pub fn weights(world: &World, cards: &[EventCard], t: &EventsTuning) -> Vec<f64> {
    let today = world.today();
    let season = Season::of_month(world.date().month) as usize;
    let low_cash = world.cash() < t.low_cash;
    let quiet = is_quiet(&world.events, today, t);
    let mut w: Vec<f64> = cards
        .iter()
        .map(|c| {
            if !eligible(world, c) {
                return 0.0;
            }
            let mut x = c.weight * c.season_mult.get(season).copied().unwrap_or(1.0);
            if low_cash && is_costly_failure(c) {
                x *= t.low_cash_failure_mult;
            }
            if quiet && is_social(c) {
                x *= t.quiet_social_mult;
            }
            clamp_finite(x, 0.0, f64::MAX, 0.0)
        })
        .collect();

    let bad_share = t
        .difficulty
        .get(world.events.difficulty as usize)
        .map_or(0.45, |d| d.1);
    let bad_share = clamp_finite(bad_share, 0.0, 1.0, 0.45);
    let sum = |bad: bool, w: &[f64]| -> f64 {
        cards
            .iter()
            .zip(w)
            .filter(|(c, _)| c.bad == bad)
            .map(|(_, x)| *x)
            .sum()
    };
    let (wb, wg) = (sum(true, &w), sum(false, &w));
    if wb > 0.0 && wg > 0.0 {
        for (c, x) in cards.iter().zip(w.iter_mut()) {
            *x *= if c.bad {
                bad_share / wb
            } else {
                (1.0 - bad_share) / wg
            };
        }
    }
    if bad_damped(&world.events, today, t) {
        for (c, x) in cards.iter().zip(w.iter_mut()) {
            if c.bad {
                *x *= t.bad_damp_mult;
            }
        }
    }
    w
}

/// True if the card needs an affected stay (guest condition, stay or room effects).
fn needs_booking(card: &EventCard) -> bool {
    card.conditions.contains(&Condition::GuestsInHouse)
        || card
            .options
            .iter()
            .flat_map(|o| {
                o.effects
                    .iter()
                    .chain(o.risk.iter().flat_map(|r| &r.effects))
            })
            .any(|e| matches!(e, Effect::StayDelta(..) | Effect::CloseRoom(_)))
}

/// Day-start housekeeping: drop expired demand modifiers, a passed inspection request
/// and bad-event days the storyteller no longer needs.
pub fn start_day(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    let t = &ctx.tuning.events;
    let ev = &mut world.events;
    ev.demand_mods.retain(|(_, last)| *last >= today);
    if ev.inspection_due.is_some_and(|d| d < today) {
        ev.inspection_due = None;
    }
    let keep = (t.bad_window_days + t.bad_damp_days) as i64;
    ev.recent_bad.retain(|d| d.days_until(today) < keep);
    ev.cooldowns.retain(|_, d| *d > today);
}

/// The daily draw (GDD: one notable event every 4–6 days, at most one decision card a day).
/// Returns the drawn instance id.
pub fn daily_draw(world: &mut World, ctx: &mut Ctx, cards: &[EventCard]) -> Option<CardInstanceId> {
    let t = &ctx.tuning.events;
    let rate_mult = t
        .difficulty
        .get(world.events.difficulty as usize)
        .map_or(1.0, |d| d.0);
    let p = t.base_rate_per_day * rate_mult;
    if !rng::chance(world.rng.stream(StreamId::Events), p) {
        return None;
    }
    let w = weights(world, cards, t);
    let idx = rng::weighted_index(world.rng.stream(StreamId::Events), &w)?;
    let card = &cards[idx];
    Some(draw_card(world, ctx, card))
}

/// Draw a specific card now: pick the affected stay, set cooldown and storyteller state,
/// request narration, and either resolve it (notification) or queue it (decision).
pub fn draw_card(world: &mut World, ctx: &mut Ctx, card: &EventCard) -> CardInstanceId {
    let today = world.today();
    let now = world.now();
    let booking = if needs_booking(card) {
        let ids: Vec<BookingId> = world.demand.in_house_on(today).map(|b| b.id).collect();
        if ids.is_empty() {
            None
        } else {
            let i =
                rng::range_inclusive(world.rng.stream(StreamId::Events), 0, ids.len() as i64 - 1);
            ids.get(i as usize).copied()
        }
    } else {
        None
    };

    let ev = &mut world.events;
    ev.cooldowns
        .insert(card.key.clone(), today.plus(card.cooldown_days));
    ev.last_drawn = Some(today);
    if card.bad {
        ev.recent_bad.push(today);
    }

    let id = world.ids.card();
    let text = Some(request_narration(world, ctx, card, booking));
    let deadline = Tick(now.0 + (ctx.tuning.events.card_deadline_hours * TICKS_PER_HOUR) as u64);
    let inst = CardInstance {
        id,
        card: card.key.clone(),
        drawn: now,
        booking,
        chosen: None,
        deadline,
        text,
    };
    ctx.emit(SimEventKind::Events(EventsEvent::CardDrawn(id)));
    if card.is_decision() {
        world.events.pending.push(inst);
    } else {
        resolve(world, ctx, inst, Some(card), 0);
    }
    id
}

/// Ask the narrator for the card's text: a letter for regulatory cards, flavour otherwise.
fn request_narration(
    world: &mut World,
    ctx: &Ctx,
    card: &EventCard,
    booking: Option<BookingId>,
) -> sim_core::ids::NarrationId {
    let narration = if card.deck == Deck::Regulatory {
        let mult = ctx
            .tuning
            .events
            .difficulty
            .get(world.events.difficulty as usize)
            .map_or(1.0, |d| d.2);
        let fine = card
            .options
            .iter()
            .flat_map(|o| {
                o.effects
                    .iter()
                    .chain(o.risk.iter().flat_map(|r| &r.effects))
            })
            .filter_map(|e| match e {
                Effect::Fine(c) => Some(effects::scaled_fine(*c, mult).abs().0 / 100),
                _ => None,
            })
            .max();
        NarrationCard::Letter {
            from: "municipality".into(),
            subject: card.key.clone(),
            fine_euros: fine,
        }
    } else {
        let names = booking
            .and_then(|b| world.demand.bookings.get(&b))
            .and_then(|b| world.demand.guests.get(&b.guest))
            .map(|g| vec![g.first_name.clone()])
            .unwrap_or_default();
        NarrationCard::EventFlavour {
            card: card.key.clone(),
            option: None,
            names,
        }
    };
    let now = world.now();
    world.request_narration(narration, Priority::Now, now)
}

/// Apply option `option` of `card` (and roll its risk), then file the instance in history.
fn resolve(
    world: &mut World,
    ctx: &mut Ctx,
    mut inst: CardInstance,
    card: Option<&EventCard>,
    option: usize,
) {
    let mut risk_hit = false;
    if let Some(opt) = card.and_then(|c| c.options.get(option).map(|o| (c, o))) {
        let (card, opt) = opt;
        effects::apply_all(world, ctx, card, inst.booking, &opt.effects);
        if let Some(risk) = &opt.risk {
            risk_hit = rng::chance(world.rng.stream(StreamId::Events), risk.p);
            if risk_hit {
                effects::apply_all(world, ctx, card, inst.booking, &risk.effects);
            }
        }
    }
    inst.chosen = Some(option);
    ctx.emit(SimEventKind::Events(EventsEvent::CardResolved {
        card: inst.id,
        option,
        risk_hit,
    }));
    world.events.history.push(inst);
}

/// Resolve every pending card whose deadline has come with option 0, oldest first.
pub fn auto_resolve(world: &mut World, ctx: &mut Ctx, cards: &[EventCard]) {
    let now = world.now();
    while let Some(i) = world.events.pending.iter().position(|p| p.deadline <= now) {
        let inst = world.events.pending.remove(i);
        let card = find(cards, &inst.card);
        resolve(world, ctx, inst, card, 0);
    }
}

/// `EventsCommand::Choose`: answer a pending card.
pub fn choose(
    world: &mut World,
    ctx: &mut Ctx,
    cards: &[EventCard],
    id: CardInstanceId,
    option: usize,
) -> CommandOutcome {
    let Some(i) = world.events.pending.iter().position(|p| p.id == id) else {
        return CommandOutcome::Rejected("card_not_pending".into());
    };
    let card = find(cards, &world.events.pending[i].card);
    if card.is_some_and(|c| option >= c.options.len()) {
        return CommandOutcome::Rejected("invalid_option".into());
    }
    let inst = world.events.pending.remove(i);
    resolve(world, ctx, inst, card, option);
    CommandOutcome::Applied
}

#[cfg(test)]
pub(crate) mod tests;
