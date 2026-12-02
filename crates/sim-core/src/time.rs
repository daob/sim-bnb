//! Game time: a fixed 10-minute tick, 144 ticks per day, on a real Gregorian calendar.
//!
//! [`Tick`] counts ticks since the start of the game. [`Day`] counts days since the start.
//! [`Date`] is a calendar date; the game starts on [`Date::GAME_START`] (1 January 2027)
//! unless a scenario says otherwise.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Game minutes per tick.
pub const MINUTES_PER_TICK: u32 = 10;
/// Ticks per game day (24 h × 6).
pub const TICKS_PER_DAY: u32 = 144;
/// Ticks per game hour.
pub const TICKS_PER_HOUR: u32 = 6;

/// Absolute tick since the start of the game.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Tick(pub u64);

impl Tick {
    /// The day this tick falls in.
    pub fn day(self) -> Day {
        Day((self.0 / TICKS_PER_DAY as u64) as u32)
    }
    /// Tick index within the day, 0..144. Tick 0 is 00:00.
    pub fn tick_of_day(self) -> u32 {
        (self.0 % TICKS_PER_DAY as u64) as u32
    }
    /// Hour of day, 0..24.
    pub fn hour(self) -> u32 {
        self.tick_of_day() / TICKS_PER_HOUR
    }
    /// Minute of the hour (0, 10, 20 … 50).
    pub fn minute(self) -> u32 {
        (self.tick_of_day() % TICKS_PER_HOUR) * MINUTES_PER_TICK
    }
    /// The day phase this tick is in.
    pub fn phase(self) -> DayPhase {
        DayPhase::at_hour(self.hour())
    }
    /// First tick of `day` at `hour:minute`.
    pub fn at(day: Day, hour: u32, minute: u32) -> Tick {
        Tick(
            day.0 as u64 * TICKS_PER_DAY as u64
                + (hour * TICKS_PER_HOUR + minute / MINUTES_PER_TICK) as u64,
        )
    }
    /// The next tick.
    pub fn next(self) -> Tick {
        Tick(self.0 + 1)
    }
}

/// Day index since the start of the game (day 0 is the first day).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Day(pub u32);

impl Day {
    /// First tick of this day.
    pub fn start(self) -> Tick {
        Tick(self.0 as u64 * TICKS_PER_DAY as u64)
    }
    /// The day `n` days later.
    pub fn plus(self, n: u32) -> Day {
        Day(self.0 + n)
    }
    /// Signed days from `self` to `other`.
    pub fn days_until(self, other: Day) -> i64 {
        other.0 as i64 - self.0 as i64
    }
}

/// The five phases of a game day (GDD, Time model).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DayPhase {
    /// 06:00–10:00.
    Breakfast,
    /// 10:00–15:00.
    Turnover,
    /// 15:00–20:00.
    Arrivals,
    /// 20:00–23:00.
    Evening,
    /// 23:00–06:00.
    Night,
}

impl DayPhase {
    /// Phase for an hour of the day.
    pub fn at_hour(hour: u32) -> DayPhase {
        match hour {
            6..=9 => DayPhase::Breakfast,
            10..=14 => DayPhase::Turnover,
            15..=19 => DayPhase::Arrivals,
            20..=22 => DayPhase::Evening,
            _ => DayPhase::Night,
        }
    }
}

/// Day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Weekday {
    /// Monday.
    Mon,
    /// Tuesday.
    Tue,
    /// Wednesday.
    Wed,
    /// Thursday.
    Thu,
    /// Friday.
    Fri,
    /// Saturday.
    Sat,
    /// Sunday.
    Sun,
}

impl Weekday {
    /// 0 = Monday … 6 = Sunday.
    pub fn index(self) -> usize {
        self as usize
    }
    fn from_index(i: i64) -> Weekday {
        use Weekday::*;
        [Mon, Tue, Wed, Thu, Fri, Sat, Sun][i.rem_euclid(7) as usize]
    }
}

/// A Gregorian calendar date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Date {
    /// Year, e.g. 2027.
    pub year: i32,
    /// Month 1–12.
    pub month: u32,
    /// Day of month 1–31.
    pub day: u32,
}

impl Date {
    /// Default campaign start: Friday 1 January 2027.
    pub const GAME_START: Date = Date {
        year: 2027,
        month: 1,
        day: 1,
    };

    /// Construct a date. Panics in debug builds on an invalid date.
    pub fn new(year: i32, month: u32, day: u32) -> Date {
        debug_assert!((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month));
        Date { year, month, day }
    }

    /// Days since 1970-01-01 (proleptic Gregorian). Howard Hinnant's algorithm.
    pub fn to_epoch_days(self) -> i64 {
        let y = self.year as i64 - if self.month <= 2 { 1 } else { 0 };
        let era = y.div_euclid(400);
        let yoe = y - era * 400;
        let m = self.month as i64;
        let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + self.day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe - 719_468
    }

    /// Inverse of [`Date::to_epoch_days`].
    pub fn from_epoch_days(z: i64) -> Date {
        let z = z + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        Date {
            year: (y + if m <= 2 { 1 } else { 0 }) as i32,
            month: m,
            day: d,
        }
    }

    /// The date `days` days after this one.
    pub fn add_days(self, days: i64) -> Date {
        Date::from_epoch_days(self.to_epoch_days() + days)
    }

    /// Day of the week.
    pub fn weekday(self) -> Weekday {
        // 1970-01-01 was a Thursday (index 3).
        Weekday::from_index(self.to_epoch_days() + 3)
    }

    /// Quarter 1–4.
    pub fn quarter(self) -> u32 {
        (self.month - 1) / 3 + 1
    }

    /// True on the last day of the month.
    pub fn is_month_end(self) -> bool {
        self.day == days_in_month(self.year, self.month)
    }

    /// True on the last day of a quarter.
    pub fn is_quarter_end(self) -> bool {
        self.is_month_end() && self.month.is_multiple_of(3)
    }

    /// True on 31 December.
    pub fn is_year_end(self) -> bool {
        self.month == 12 && self.day == 31
    }

    /// Day of year, 1-based.
    pub fn ordinal(self) -> u32 {
        (self.to_epoch_days() - Date::new(self.year, 1, 1).to_epoch_days()) as u32 + 1
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// True for Gregorian leap years.
pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Number of days in a month.
pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// The game clock: the current tick plus the calendar date of day 0.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    /// Current tick. The engine advances it after all subsystems ran for it.
    pub now: Tick,
    /// Calendar date of [`Day(0)`](Day).
    pub start: Date,
}

impl Clock {
    /// A clock at tick 0 on `start`.
    pub fn new(start: Date) -> Clock {
        Clock {
            now: Tick(0),
            start,
        }
    }
    /// Today's day index.
    pub fn today(&self) -> Day {
        self.now.day()
    }
    /// Calendar date of a day index.
    pub fn date_of(&self, day: Day) -> Date {
        self.start.add_days(day.0 as i64)
    }
    /// Today's calendar date.
    pub fn date(&self) -> Date {
        self.date_of(self.today())
    }
    /// Day index of a calendar date (None if before the start).
    pub fn day_of(&self, date: Date) -> Option<Day> {
        let d = date.to_epoch_days() - self.start.to_epoch_days();
        (d >= 0).then_some(Day(d as u32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epoch_roundtrip_and_weekday() {
        assert_eq!(Date::new(1970, 1, 1).to_epoch_days(), 0);
        assert_eq!(Date::GAME_START.weekday(), Weekday::Fri);
        assert_eq!(Date::new(2027, 4, 27).weekday(), Weekday::Tue); // King's Day 2027
        for z in -800_000..-799_000 {
            assert_eq!(Date::from_epoch_days(z).to_epoch_days(), z);
        }
        for z in 20_000..22_000 {
            assert_eq!(Date::from_epoch_days(z).to_epoch_days(), z);
        }
    }

    #[test]
    fn tick_parts() {
        let t = Tick::at(Day(3), 7, 30);
        assert_eq!(t.day(), Day(3));
        assert_eq!((t.hour(), t.minute()), (7, 30));
        assert_eq!(t.phase(), DayPhase::Breakfast);
        assert_eq!(Tick::at(Day(0), 23, 0).phase(), DayPhase::Night);
    }

    #[test]
    fn calendar_boundaries() {
        assert!(Date::new(2027, 3, 31).is_quarter_end());
        assert!(!Date::new(2027, 2, 27).is_month_end());
        assert!(Date::new(2028, 2, 29).is_month_end());
        assert!(Date::new(2027, 12, 31).is_year_end());
        assert_eq!(Date::new(2027, 12, 31).ordinal(), 365);
        let c = Clock::new(Date::GAME_START);
        assert_eq!(c.day_of(Date::new(2027, 2, 1)), Some(Day(31)));
    }
}
