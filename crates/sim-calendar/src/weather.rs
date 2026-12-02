//! Seeded daily weather (GDD "Events, seasons and variation", Weather).
//!
//! Each day is rolled from the monthly normals in [`CalendarTuning`]:
//!
//! * **Temperature:** `max = mean[m] + sd[m] · z`, where the anomaly `z` follows an AR(1)
//!   process `z' = ρ·z + √(1−ρ²)·ε` with `ε ~ N(0, 1)`. The anomaly is stationary with unit
//!   variance, so the monthly mean and sd are kept, but warm spells last several days.
//! * **Rain:** a rainy day with the monthly chance; the amount is exponential with the
//!   monthly mean, capped.
//! * **Wind:** normal around the monthly mean, rounded and clamped to Beaufort 0–12.
//! * **Heatwave:** a day is part of a heatwave once it is the `heatwave_min_days`-th (or
//!   later) consecutive day over `heat_threshold_c` (GDD: 3+ days over 27 °C).
//!
//! The forecast is the next days already rolled, so forecast and actual are the same.
//! Every day uses exactly six draws from [`StreamId::Calendar`](sim_core::StreamId), so the
//! stream position does not depend on the weather itself.

use rand_core::RngCore;
use sim_core::domain::calendar::{CalendarState, CalendarTuning, Weather};
use sim_core::rng::{normal, unit};
use sim_core::time::Date;

/// Weather generator state carried from one rolled day to the next.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GenState {
    /// Temperature anomaly in standard deviations.
    pub anomaly: f64,
    /// Consecutive hot days up to the last rolled day.
    pub hot_streak: u32,
}

/// Month index 0..12 for a date.
fn month_idx(date: Date) -> usize {
    (date.month.clamp(1, 12) - 1) as usize
}

/// True if `temp_max_c` counts as a hot day.
pub fn is_hot(t: &CalendarTuning, temp_max_c: f64) -> bool {
    temp_max_c > t.heat_threshold_c
}

/// Roll one day's weather for `date`, advancing the generator state.
pub fn roll_day(
    rng: &mut impl RngCore,
    t: &CalendarTuning,
    date: Date,
    gen_state: &mut GenState,
) -> Weather {
    let m = month_idx(date);
    // Fixed draw count per day: 2 (temperature) + 2 (rain) + 2 (wind).
    let eps = normal(rng, 0.0, 1.0);
    let rain_u = unit(rng);
    let rain_amount_u = unit(rng);
    let wind = normal(rng, t.wind_mean_bft[m], t.wind_sd_bft.max(0.0));

    let rho = t.temp_autocorr.clamp(0.0, 0.99);
    let z = rho * gen_state.anomaly + (1.0 - rho * rho).sqrt() * eps;
    // Keep the anomaly finite and sane even with odd tuning.
    gen_state.anomaly = if z.is_finite() {
        z.clamp(-6.0, 6.0)
    } else {
        0.0
    };
    let temp_max_c = t.temp_mean_c[m] + t.temp_sd_c[m].max(0.0) * gen_state.anomaly;

    let rain_mm = if rain_u < t.rain_chance[m].clamp(0.0, 1.0) {
        // Exponential: −mean · ln(1 − u), with 1 − u in (0, 1].
        let mm = -t.rain_mm_mean[m].max(0.0) * sim_core::math::ln(1.0 - rain_amount_u);
        mm.clamp(0.0, t.rain_mm_max.max(0.0))
    } else {
        0.0
    };

    let wind_bft = if wind.is_finite() {
        wind.round().clamp(0.0, 12.0) as u8
    } else {
        0
    };

    gen_state.hot_streak = if is_hot(t, temp_max_c) {
        gen_state.hot_streak.saturating_add(1)
    } else {
        0
    };
    Weather {
        temp_max_c,
        rain_mm,
        wind_bft,
        heatwave: gen_state.hot_streak >= t.heatwave_min_days.max(1),
    }
}

/// Generator state stored in the calendar.
fn gen_of(cal: &CalendarState) -> GenState {
    GenState {
        anomaly: cal.gen_anomaly,
        hot_streak: cal.gen_hot_streak,
    }
}

fn store_gen(cal: &mut CalendarState, g: GenState) {
    cal.gen_anomaly = g.anomaly;
    cal.gen_hot_streak = g.hot_streak;
}

/// Roll the forecast until it holds `forecast_days` days after `today_date`.
pub fn top_up_forecast(
    rng: &mut impl RngCore,
    t: &CalendarTuning,
    cal: &mut CalendarState,
    today_date: Date,
) {
    let mut g = gen_of(cal);
    while cal.forecast.len() < t.forecast_days as usize {
        let date = today_date.add_days(cal.forecast.len() as i64 + 1);
        cal.forecast.push(roll_day(rng, t, date, &mut g));
    }
    store_gen(cal, g);
}

/// Start the weather: roll today (`date`) and the forecast after it.
pub fn start(rng: &mut impl RngCore, t: &CalendarTuning, cal: &mut CalendarState, date: Date) {
    let mut g = GenState::default();
    cal.today = roll_day(rng, t, date, &mut g);
    cal.hot_streak = g.hot_streak;
    cal.forecast.clear();
    store_gen(cal, g);
    top_up_forecast(rng, t, cal, date);
    cal.started = true;
}

/// Move one day on: tomorrow's forecast becomes today, and one more day is rolled at the end
/// of the forecast. `new_today` is the calendar date of the new today.
pub fn advance(
    rng: &mut impl RngCore,
    t: &CalendarTuning,
    cal: &mut CalendarState,
    new_today: Date,
) {
    let w = if cal.forecast.is_empty() {
        let mut g = gen_of(cal);
        let w = roll_day(rng, t, new_today, &mut g);
        store_gen(cal, g);
        w
    } else {
        cal.forecast.remove(0)
    };
    cal.hot_streak = if is_hot(t, w.temp_max_c) {
        cal.hot_streak.saturating_add(1)
    } else {
        0
    };
    cal.today = w;
    cal.weather_day = cal.weather_day.plus(1);
    top_up_forecast(rng, t, cal, new_today);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::RngStreams;
    use sim_core::StreamId;

    fn tuning() -> CalendarTuning {
        CalendarTuning::default()
    }

    #[test]
    fn heatwave_flag_from_third_hot_day() {
        let mut t = tuning();
        // Force every July day hot: mean far above the threshold, no spread.
        t.temp_mean_c[6] = 30.0;
        t.temp_sd_c[6] = 0.0;
        let mut rng = RngStreams::new(1);
        let mut g = GenState::default();
        let d = Date::new(2027, 7, 1);
        let flags: Vec<bool> = (0..4)
            .map(|i| roll_day(rng.stream(StreamId::Calendar), &t, d.add_days(i), &mut g).heatwave)
            .collect();
        assert_eq!(flags, vec![false, false, true, true]);
        assert_eq!(g.hot_streak, 4);
        // A cool day breaks the streak.
        t.temp_mean_c[6] = 20.0;
        let w = roll_day(rng.stream(StreamId::Calendar), &t, d.add_days(4), &mut g);
        assert!(!w.heatwave);
        assert_eq!(g.hot_streak, 0);
    }

    #[test]
    fn exactly_27_is_not_hot() {
        assert!(!is_hot(&tuning(), 27.0));
        assert!(is_hot(&tuning(), 27.01));
    }

    #[test]
    fn values_stay_in_range() {
        let t = tuning();
        let mut rng = RngStreams::new(3);
        let mut g = GenState::default();
        let d = Date::new(2027, 1, 1);
        for i in 0..3_000 {
            let w = roll_day(rng.stream(StreamId::Calendar), &t, d.add_days(i), &mut g);
            assert!(w.temp_max_c.is_finite());
            assert!((0.0..=t.rain_mm_max).contains(&w.rain_mm));
            assert!(w.wind_bft <= 12);
        }
    }

    #[test]
    fn rain_and_wind_follow_normals() {
        let t = tuning();
        let mut rng = RngStreams::new(11);
        let mut g = GenState::default();
        let (mut rainy, mut mm, mut wind, mut n) = (0u32, 0.0, 0.0, 0u32);
        for year in 2027..2047 {
            let d = Date::new(year, 1, 1);
            for i in 0..31 {
                let w = roll_day(rng.stream(StreamId::Calendar), &t, d.add_days(i), &mut g);
                n += 1;
                wind += w.wind_bft as f64;
                if w.rain_mm > 0.0 {
                    rainy += 1;
                    mm += w.rain_mm;
                }
            }
        }
        let p = rainy as f64 / n as f64;
        assert!((p - t.rain_chance[0]).abs() < 0.05, "rain chance {p}");
        let mean_mm = mm / rainy as f64;
        assert!(
            (mean_mm - t.rain_mm_mean[0]).abs() < 0.6,
            "rain mm {mean_mm}"
        );
        let mean_wind = wind / n as f64;
        assert!(
            (mean_wind - t.wind_mean_bft[0]).abs() < 0.3,
            "wind {mean_wind}"
        );
    }

    #[test]
    fn forecast_is_what_happens() {
        let t = tuning();
        let mut rng = RngStreams::new(5);
        let mut cal = CalendarState::default();
        let d0 = Date::new(2027, 6, 1);
        start(rng.stream(StreamId::Calendar), &t, &mut cal, d0);
        assert_eq!(cal.forecast.len(), 7);
        let predicted = cal.forecast.clone();
        for (i, p) in predicted.iter().enumerate() {
            advance(
                rng.stream(StreamId::Calendar),
                &t,
                &mut cal,
                d0.add_days(i as i64 + 1),
            );
            assert_eq!(&cal.today, p);
            assert_eq!(cal.forecast.len(), 7);
        }
    }
}
