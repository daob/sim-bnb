//! Subsystem tests and the CAL-1 acceptance checks.

use super::*;
use sim_core::domain::calendar::Weather;
use sim_core::{Date, Day, NewGameConfig, SimEvent, Tuning};

fn new_world(seed: u64, start: Date, tuning: &Tuning) -> World {
    let config = NewGameConfig {
        seed,
        start,
        ..NewGameConfig::default()
    };
    let mut world = World::new(config, tuning);
    let mut events = Vec::new();
    let mut ctx = Ctx::new(tuning, world.now(), &mut events);
    CalendarSystem.on_new_game(&mut world, &mut ctx);
    world
}

/// Run `on_day_start` for `day`, returning the events.
fn day_start(world: &mut World, tuning: &Tuning, day: Day) -> Vec<SimEvent> {
    world.clock.now = day.start();
    let mut events = Vec::new();
    let mut ctx = Ctx::new(tuning, world.now(), &mut events);
    CalendarSystem.on_day_start(world, &mut ctx);
    events
}

fn calendar_events(events: &[SimEvent]) -> Vec<CalendarEvent> {
    events
        .iter()
        .filter_map(|e| match &e.kind {
            SimEventKind::Calendar(c) => Some(c.clone()),
            _ => None,
        })
        .collect()
}

/// One simulated year: (date, weather, calendar events) per day.
fn run_year(seed: u64, tuning: &Tuning) -> Vec<(Date, Weather, Vec<CalendarEvent>)> {
    let mut world = new_world(seed, Date::GAME_START, tuning);
    (0..365)
        .map(|d| {
            let ev = day_start(&mut world, tuning, Day(d));
            (
                world.date(),
                world.calendar.today.clone(),
                calendar_events(&ev),
            )
        })
        .collect()
}

#[test]
fn new_game_rolls_today_forecast_and_market() {
    let tuning = Tuning::default();
    let world = new_world(1, Date::GAME_START, &tuning);
    let cal = &world.calendar;
    assert!(cal.started);
    assert_eq!(cal.forecast.len(), 7);
    assert_eq!(cal.weather_day, Day(0));
    assert_eq!(cal.market_filled_through, 2028);
    assert!(cal.weather_on(Day(7)).is_some());
    assert!(cal.weather_on(Day(8)).is_none());
}

#[test]
fn day_start_emits_weather_and_market_events() {
    let tuning = Tuning::default();
    let mut world = new_world(1, Date::GAME_START, &tuning);
    let ny = world.clock.day_of(Date::new(2027, 12, 31)).unwrap();
    let ev = calendar_events(&day_start(&mut world, &tuning, ny));
    assert!(matches!(ev[0], CalendarEvent::WeatherToday(_)));
    assert!(ev.iter().any(
        |e| matches!(e, CalendarEvent::MarketEventToday(m) if m.key == "new_years_eve" && m.demand_mult == 2.0)
    ));
}

#[test]
fn year_start_prunes_and_fills_next_year() {
    let tuning = Tuning::default();
    let mut world = new_world(4, Date::GAME_START, &tuning);
    let jan1 = world.clock.day_of(Date::new(2028, 1, 1)).unwrap();
    for d in 1..=jan1.0 {
        day_start(&mut world, &tuning, Day(d));
    }
    let cal = &world.calendar;
    assert_eq!(cal.market_filled_through, 2029);
    assert!(cal.market.iter().all(|(d, _)| *d >= jan1));
    assert!(
        cal.market
            .iter()
            .any(|(d, e)| e.key == "kings_day" && world.clock.date_of(*d).year == 2029)
    );
}

#[test]
fn season_changes_on_first_day_of_season() {
    let tuning = Tuning::default();
    let year = run_year(2, &tuning);
    let changes: Vec<(Date, Season)> = year
        .iter()
        .flat_map(|(date, _, ev)| {
            ev.iter().filter_map(move |e| match e {
                CalendarEvent::SeasonChanged(s) => Some((*date, *s)),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        changes,
        vec![
            (Date::new(2027, 3, 1), Season::Spring),
            (Date::new(2027, 6, 1), Season::Summer),
            (Date::new(2027, 9, 1), Season::Autumn),
            (Date::new(2027, 12, 1), Season::Winter),
        ]
    );
}

#[test]
fn heatwave_started_matches_flags() {
    let tuning = Tuning::default();
    for seed in 0..10 {
        let year = run_year(seed, &tuning);
        for w in year.windows(2) {
            let started = w[1].2.contains(&CalendarEvent::HeatwaveStarted);
            assert_eq!(started, w[1].1.heatwave && !w[0].1.heatwave, "seed {seed}");
        }
    }
}

#[test]
fn starting_without_new_game_still_works() {
    let tuning = Tuning::default();
    let mut world = World::new(NewGameConfig::default(), &tuning);
    let ev = calendar_events(&day_start(&mut world, &tuning, Day(0)));
    assert!(world.calendar.started);
    assert!(matches!(ev[0], CalendarEvent::WeatherToday(_)));
}

// --- Acceptance (docs/work-breakdown.md, CAL-1) ---

/// Mean July max temperature and heatwaves per summer over `seeds` seeded years.
fn summer_stats(seeds: u64, tuning: &Tuning) -> (f64, f64) {
    let (mut july, mut n, mut waves) = (0.0, 0u32, 0u32);
    for seed in 0..seeds {
        for (date, w, ev) in run_year(seed, tuning) {
            if date.month == 7 {
                july += w.temp_max_c;
                n += 1;
            }
            if (6..=8).contains(&date.month) && ev.contains(&CalendarEvent::HeatwaveStarted) {
                waves += 1;
            }
        }
    }
    (july / n as f64, waves as f64 / seeds as f64)
}

#[test]
fn acceptance_july_temperature_and_heatwaves() {
    let tuning = Tuning::default();
    let (july, waves) = summer_stats(50, &tuning);
    println!("50 seeded years: mean July max {july:.2} °C, heatwaves per summer {waves:.2}");
    assert!(
        (july - tuning.calendar.temp_mean_c[6]).abs() <= 1.0,
        "July {july}"
    );
    assert!((1.0..=2.0).contains(&waves), "heatwaves {waves}");
}

#[test]
fn acceptance_kings_day_and_ade() {
    let tuning = Tuning::default();
    for seed in 0..20 {
        let world = new_world(seed, Date::GAME_START, &tuning);
        let cal = &world.calendar;
        let kd = world.clock.day_of(Date::new(2027, 4, 27)).unwrap();
        assert_eq!(cal.event_mult(kd), 2.0);
        let ade: Vec<Day> = cal
            .market
            .iter()
            .filter(|(d, e)| e.key == "ade" && world.clock.date_of(*d).year == 2027)
            .map(|(d, _)| *d)
            .collect();
        assert_eq!(ade.len(), 5);
        for d in ade {
            assert_eq!(world.clock.date_of(d).month, 10);
            assert_eq!(cal.event_mult(d), 1.8);
        }
    }
}

#[test]
fn acceptance_same_seed_same_weather() {
    let tuning = Tuning::default();
    let a = run_year(7, &tuning);
    let b = run_year(7, &tuning);
    let c = run_year(8, &tuning);
    assert_eq!(a, b);
    assert_ne!(a, c);
    let wa = new_world(7, Date::GAME_START, &tuning);
    let wb = new_world(7, Date::GAME_START, &tuning);
    let wc = new_world(8, Date::GAME_START, &tuning);
    assert_eq!(wa.calendar, wb.calendar);
    assert_ne!(wa.calendar.market, wc.calendar.market);
}
