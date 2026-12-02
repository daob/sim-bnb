//! Calendar domain: weather, seasons and the market-event calendar (concerts, King's Day…).
//! Owner: `sim-calendar`. GDD: "Events, seasons and variation" (Weather, Seasons) and
//! "Demand and booking model" (Events E).

use crate::time::Day;
use serde::{Deserialize, Serialize};

/// Meteorological season.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Season {
    /// Dec–Feb.
    Winter,
    /// Mar–May.
    Spring,
    /// Jun–Aug.
    Summer,
    /// Sep–Nov.
    Autumn,
}

impl Season {
    /// Season for a calendar month (1–12).
    pub fn of_month(month: u32) -> Season {
        match month {
            3..=5 => Season::Spring,
            6..=8 => Season::Summer,
            9..=11 => Season::Autumn,
            _ => Season::Winter,
        }
    }
}

/// One day's weather.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct Weather {
    /// Daily maximum temperature, °C.
    pub temp_max_c: f64,
    /// Rain, mm.
    pub rain_mm: f64,
    /// Wind, Beaufort 0–12.
    pub wind_bft: u8,
    /// Part of a heatwave (3+ days over 27 °C).
    pub heatwave: bool,
}

/// A market event from the event calendar that changes demand on some nights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketEvent {
    /// Stable key, e.g. `"kings_day"`, `"ade"`, `"arena_concert"`.
    pub key: String,
    /// Demand multiplier E (GDD: ×1.2 … ×2.5).
    pub demand_mult: f64,
}

/// Saved calendar state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CalendarState {
    /// Today's weather.
    pub today: Weather,
    /// Forecast for the next days (index 0 = tomorrow). Deterministic: already rolled.
    pub forecast: Vec<Weather>,
    /// Consecutive hot days so far (for heatwave detection).
    pub hot_streak: u32,
    /// Market events active on known upcoming days, by day. Pre-computed per year.
    pub market: Vec<(Day, MarketEvent)>,
}

impl CalendarState {
    /// Demand multiplier E for a day: the largest active market event, or 1.0.
    pub fn event_mult(&self, day: Day) -> f64 {
        self.market
            .iter()
            .filter(|(d, _)| *d == day)
            .map(|(_, e)| e.demand_mult)
            .fold(1.0, f64::max)
    }
}

/// Events emitted by the calendar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CalendarEvent {
    /// A new day's weather was rolled.
    WeatherToday(Weather),
    /// A heatwave started.
    HeatwaveStarted,
    /// A market event is on today.
    MarketEventToday(MarketEvent),
    /// The season changed.
    SeasonChanged(Season),
}

/// One entry in the yearly market-event calendar (data).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarketEventSpec {
    /// Stable key.
    pub key: String,
    /// Month 1–12 of the first night.
    pub month: u32,
    /// Day of month of the first night.
    pub day: u32,
    /// Number of nights.
    pub nights: u32,
    /// Demand multiplier.
    pub demand_mult: f64,
}

/// Calendar tuning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarTuning {
    /// Mean daily max temperature per month (Jan..Dec), Amsterdam area, approximate.
    pub temp_mean_c: [f64; 12],
    /// Daily temperature sd per month.
    pub temp_sd_c: [f64; 12],
    /// Chance of a rainy day per month.
    pub rain_chance: [f64; 12],
    /// Temperature over which a day counts as hot.
    pub heat_threshold_c: f64,
    /// Forecast length in days.
    pub forecast_days: u32,
    /// Fixed-date market events (King's Day, ADE, Pride…). Concerts are rolled by `sim-calendar`.
    pub market_events: Vec<MarketEventSpec>,
    /// ArenA/Ziggo Dome concert nights per month (Jan..Dec), rolled from the Calendar stream.
    pub concert_nights_per_month: [f64; 12],
    /// Concert demand multiplier.
    pub concert_mult: f64,
}

impl Default for CalendarTuning {
    fn default() -> Self {
        let ev = |key: &str, month, day, nights, demand_mult| MarketEventSpec {
            key: key.into(),
            month,
            day,
            nights,
            demand_mult,
        };
        CalendarTuning {
            temp_mean_c: [
                6.0, 6.5, 10.0, 14.0, 17.5, 20.5, 22.5, 22.5, 19.5, 15.0, 10.0, 7.0,
            ],
            temp_sd_c: [3.0, 3.0, 3.0, 3.5, 3.5, 3.5, 4.0, 4.0, 3.5, 3.0, 3.0, 3.0],
            rain_chance: [
                0.55, 0.5, 0.5, 0.42, 0.42, 0.42, 0.45, 0.45, 0.5, 0.55, 0.6, 0.6,
            ],
            heat_threshold_c: 27.0,
            forecast_days: 7,
            market_events: vec![
                ev("kings_day", 4, 26, 2, 2.0),
                ev("pride", 8, 1, 7, 1.5),
                ev("ade", 10, 14, 5, 1.8),
                ev("christmas_markets", 12, 1, 23, 1.2),
                ev("new_years_eve", 12, 31, 1, 2.0),
            ],
            concert_nights_per_month: [1.0, 1.0, 2.0, 2.0, 3.0, 4.0, 4.0, 3.0, 3.0, 3.0, 2.0, 2.0],
            concert_mult: 2.5,
        }
    }
}
