//! # sim-calendar
//!
//! Weather, seasons and the market-event calendar. Owns `World::calendar`
//! (`sim_core::domain::calendar`). Ticket CAL-1.
//!
//! * [`weather`]: seeded daily weather from monthly normals, heatwave detection, a 7-day
//!   forecast that is already rolled (forecast = actual).
//! * [`market`]: the yearly market-event calendar (fixed dates + rolled concert nights).
//!   Demand reads it through `CalendarState::event_mult(day)` (the E factor).
//!
//! All randomness comes from [`StreamId::Calendar`].
//!
//! Hooks:
//! * `on_new_game`: roll today's weather and the forecast, fill the market calendar for the
//!   start year and `market_years_ahead` years after it.
//! * `on_day_start`: move the forecast on by a day; on 1 January drop past market nights and
//!   fill the next year; emit `WeatherToday`, `HeatwaveStarted`, `MarketEventToday` (one per
//!   event tonight) and `SeasonChanged` (on the first day of a new season).

pub mod market;
pub mod weather;

use sim_core::domain::calendar::{CalendarEvent, Season};
use sim_core::{Ctx, SimEventKind, StreamId, Subsystem, SubsystemId, World};

/// The sim-calendar subsystem. Registered in `sim-engine`.
#[derive(Debug, Default, Clone, Copy)]
pub struct CalendarSystem;

/// Roll the first day's weather and fill the market calendar. Emits nothing.
fn init(world: &mut World, ctx: &Ctx) {
    let t = &ctx.tuning.calendar;
    let date = world.date();
    let rng = world.rng.stream(StreamId::Calendar);
    weather::start(rng, t, &mut world.calendar, date);
    world.calendar.weather_day = world.today();
    fill_market(world, ctx);
}

/// Keep the market calendar filled through `market_years_ahead` years after this one.
fn fill_market(world: &mut World, ctx: &Ctx) {
    let t = &ctx.tuning.calendar;
    let year = world.date().year;
    let rng = world.rng.stream(StreamId::Calendar);
    market::ensure_filled(
        rng,
        t,
        &world.clock,
        &mut world.calendar,
        year,
        year + t.market_years_ahead as i32,
    );
}

impl Subsystem for CalendarSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Calendar
    }

    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        init(world, ctx);
    }

    fn on_day_start(&self, world: &mut World, ctx: &mut Ctx) {
        if !world.calendar.started {
            init(world, ctx);
        }
        let today = world.today();
        let date = world.date();
        while world.calendar.weather_day < today {
            let next = world.clock.date_of(world.calendar.weather_day.plus(1));
            let rng = world.rng.stream(StreamId::Calendar);
            weather::advance(rng, &ctx.tuning.calendar, &mut world.calendar, next);
        }
        if date.month == 1 && date.day == 1 {
            market::prune_before(&mut world.calendar, today);
        }
        fill_market(world, ctx);

        let cal = &world.calendar;
        ctx.emit(SimEventKind::Calendar(CalendarEvent::WeatherToday(
            cal.today.clone(),
        )));
        if cal.today.heatwave && cal.hot_streak == ctx.tuning.calendar.heatwave_min_days.max(1) {
            ctx.emit(SimEventKind::Calendar(CalendarEvent::HeatwaveStarted));
        }
        let tonight: Vec<_> = cal.events_on(today).cloned().collect();
        for e in tonight {
            ctx.emit(SimEventKind::Calendar(CalendarEvent::MarketEventToday(e)));
        }
        if today.0 > 0 {
            let yesterday = world.clock.date_of(sim_core::Day(today.0 - 1));
            let season = Season::of_month(date.month);
            if season != Season::of_month(yesterday.month) {
                ctx.emit(SimEventKind::Calendar(CalendarEvent::SeasonChanged(season)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
