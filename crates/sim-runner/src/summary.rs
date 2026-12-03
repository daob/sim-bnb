//! Yearly summary of one run: one [`YearSummary`] per calendar year played, built from the
//! daily rows and the final ledger. These are what the balance report averages over seeds.

use crate::DayRow;
use sim_core::World;
use sim_core::money::{Account, Cents};

/// Months (inclusive) that count as "in season" for the fit-out payback (May–September).
pub const SEASON_MONTHS: (u32, u32) = (5, 9);
/// Last month of "summer" for the burnout targets (end of August).
pub const SUMMER_END_MONTH: u32 = 8;
/// Months (inclusive) of the two-room summer hours check (June–August).
pub const SUMMER_MONTHS: (u32, u32) = (6, 8);
/// Days in an average month, to turn room-days into room-months.
const DAYS_PER_MONTH: f64 = 365.25 / 12.0;

/// One run's results for one calendar year.
#[derive(Debug, Clone, PartialEq)]
pub struct YearSummary {
    /// Seed.
    pub seed: u64,
    /// Bot name.
    pub bot: &'static str,
    /// Game year, 1 = the first.
    pub year: u32,
    /// Days of this year that were played.
    pub days: u32,
    /// Guest-room nights the rooms could take guests.
    pub room_nights_open: u32,
    /// Guest-room nights sold.
    pub room_nights_sold: u32,
    /// Room nights open in July–December.
    pub h2_open: u32,
    /// Room nights sold in July–December.
    pub h2_sold: u32,
    /// Most guest rooms open on one night.
    pub max_rooms: u32,
    /// Rating at year end.
    pub rating_end: f64,
    /// Life score at year end.
    pub life_end: f64,
    /// Average daily Life score over the year.
    pub life_mean: f64,
    /// Cash at the end of the year, in cents.
    pub cash_end: i64,
    /// Loans outstanding at the end of the year, in cents.
    pub debt_end: i64,
    /// B&B profit before income tax over the year (business accounts, fit-out and
    /// upgrades excluded), in cents.
    pub bnb_profit: i64,
    /// The host burned out at least once by the end of August.
    pub burnout_by_summer: bool,
    /// Days out with burnout.
    pub burnout_days: u32,
    /// The permit was withdrawn during the year.
    pub permit_lost: bool,
    /// The game ended in bankruptcy during the year.
    pub bankrupt: bool,
    /// The bank called a meeting during the year.
    pub bank_meeting: bool,
    /// Event cards drawn during the year.
    pub cards: u32,
    /// Host hours worked during the year.
    pub host_hours: f64,
    /// Host hours worked in June–August.
    pub summer_hours: f64,
    /// Days of June–August played.
    pub summer_days: u32,
    /// Room nights open in June–August.
    pub summer_open: u32,
    /// Room nights sold in June–August.
    pub summer_sold: u32,
    /// Operating profit per open guest-room month in May–September, in cents (`None` when
    /// no room was open then).
    pub season_profit_per_room_month: Option<i64>,
    /// Fines paid during the year, in cents (positive).
    pub fines: i64,
}

impl YearSummary {
    /// Cash minus loans at year end, in cents.
    pub fn net_cash(&self) -> i64 {
        self.cash_end - self.debt_end
    }
    /// Occupancy: room nights sold / room nights open.
    pub fn occupancy(&self) -> Option<f64> {
        ratio(self.room_nights_sold, self.room_nights_open)
    }
    /// Occupancy over July–December.
    pub fn h2_occupancy(&self) -> Option<f64> {
        ratio(self.h2_sold, self.h2_open)
    }
    /// Occupancy over June–August.
    pub fn summer_occupancy(&self) -> Option<f64> {
        ratio(self.summer_sold, self.summer_open)
    }
    /// Host hours per week over the year.
    pub fn hours_per_week(&self) -> f64 {
        per_week(self.host_hours, self.days)
    }
    /// Host hours per week in June–August.
    pub fn summer_hours_per_week(&self) -> Option<f64> {
        (self.summer_days > 0).then(|| per_week(self.summer_hours, self.summer_days))
    }
    /// Months a €4,000 fit-out takes to pay back from in-season operating profit.
    pub fn payback_months(&self, fit_out: Cents) -> Option<f64> {
        self.season_profit_per_room_month
            .filter(|p| *p > 0)
            .map(|p| fit_out.0 as f64 / p as f64)
    }
}

fn ratio(a: u32, b: u32) -> Option<f64> {
    (b > 0).then(|| a as f64 / b as f64)
}

fn per_week(hours: f64, days: u32) -> f64 {
    if days == 0 {
        0.0
    } else {
        hours * 7.0 / days as f64
    }
}

/// Year and month from a `YYYY-MM-DD` row date.
fn year_month(date: &str) -> (i32, u32) {
    let mut it = date.split('-');
    let y = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let m = it.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (y, m)
}

/// Running costs and income of the rooms (no capital spend, fees, fines, tax or household
/// lines): what a fit-out pays itself back from.
fn is_operating(a: Account) -> bool {
    matches!(
        a,
        Account::RoomRevenue
            | Account::Extras
            | Account::PlatformFees
            | Account::PaymentFees
            | Account::Breakfast
            | Account::Toiletries
            | Account::Utilities
            | Account::Laundry
            | Account::Staff
            | Account::Fixed
            | Account::Maintenance
            | Account::Refunds
    )
}

/// Summarise a run: one entry per calendar year in `rows` (rows of one seed and bot, in day
/// order), using the final world's ledger for money.
pub fn summarise(rows: &[DayRow], world: &World) -> Vec<YearSummary> {
    let Some(first) = rows.first() else {
        return Vec::new();
    };
    let first_year = year_month(&first.date).0;
    let mut out: Vec<YearSummary> = Vec::new();
    let mut prev_hours = 0.0;
    let mut prev_cards = 0;
    let mut prev_meetings = 0;
    let mut life_sum = 0.0;
    let mut season_room_days = 0u32;
    for r in rows {
        let (y, m) = year_month(&r.date);
        let year = (y - first_year + 1).max(1) as u32;
        if out.last().is_none_or(|s| s.year != year) {
            if let Some(s) = out.last_mut() {
                s.life_mean = life_sum / s.days.max(1) as f64;
                finish_season(s, season_room_days, world, first_year);
            }
            life_sum = 0.0;
            season_room_days = 0;
            out.push(YearSummary {
                seed: r.seed,
                bot: r.bot,
                year,
                days: 0,
                room_nights_open: 0,
                room_nights_sold: 0,
                h2_open: 0,
                h2_sold: 0,
                max_rooms: 0,
                rating_end: 0.0,
                life_end: 0.0,
                life_mean: 0.0,
                cash_end: 0,
                debt_end: 0,
                bnb_profit: 0,
                burnout_by_summer: false,
                burnout_days: 0,
                permit_lost: false,
                bankrupt: false,
                bank_meeting: false,
                cards: 0,
                host_hours: 0.0,
                summer_hours: 0.0,
                summer_days: 0,
                summer_open: 0,
                summer_sold: 0,
                season_profit_per_room_month: None,
                fines: 0,
            });
        }
        let Some(s) = out.last_mut() else { continue };
        s.days += 1;
        s.room_nights_open += r.rooms_open;
        s.room_nights_sold += r.rooms_sold;
        if m >= 7 {
            s.h2_open += r.rooms_open;
            s.h2_sold += r.rooms_sold;
        }
        if (SEASON_MONTHS.0..=SEASON_MONTHS.1).contains(&m) {
            season_room_days += r.rooms_open;
        }
        s.max_rooms = s.max_rooms.max(r.rooms_open);
        s.rating_end = r.rating;
        s.life_end = r.life_score;
        life_sum += r.life_score;
        s.cash_end = r.cash_cents;
        s.debt_end = r.debt_cents;
        if r.burned_out {
            s.burnout_days += 1;
            if m <= SUMMER_END_MONTH {
                s.burnout_by_summer = true;
            }
        }
        s.permit_lost |= r.permit == "withdrawn";
        s.bankrupt |= r.ended == "bankruptcy";
        s.bank_meeting |= r.bank_meetings > prev_meetings;
        s.cards += r.cards.saturating_sub(prev_cards);
        // `hours_year` restarts at zero each January.
        let worked = if r.host_hours_year >= prev_hours {
            r.host_hours_year - prev_hours
        } else {
            r.host_hours_year
        };
        s.host_hours += worked;
        if (SUMMER_MONTHS.0..=SUMMER_MONTHS.1).contains(&m) {
            s.summer_hours += worked;
            s.summer_days += 1;
            s.summer_open += r.rooms_open;
            s.summer_sold += r.rooms_sold;
        }
        prev_hours = r.host_hours_year;
        prev_cards = r.cards;
        prev_meetings = r.bank_meetings;
    }
    if let Some(s) = out.last_mut() {
        s.life_mean = life_sum / s.days.max(1) as f64;
        finish_season(s, season_room_days, world, first_year);
    }
    out
}

/// Money lines of the year from the ledger.
fn finish_season(s: &mut YearSummary, season_room_days: u32, world: &World, first_year: i32) {
    let year = first_year + s.year as i32 - 1;
    let (mut season, mut profit, mut fines) = (0i64, 0i64, 0i64);
    for e in world.finance.ledger.entries() {
        let date = world.clock.date_of(e.day);
        if date.year != year {
            continue;
        }
        if is_operating(e.account) && (SEASON_MONTHS.0..=SEASON_MONTHS.1).contains(&date.month) {
            season += e.amount.0;
        }
        if e.account.is_business() && e.account != Account::Upgrades {
            profit += e.amount.0;
        }
        if e.account == Account::Fines {
            fines -= e.amount.0;
        }
    }
    s.bnb_profit = profit;
    s.fines = fines;
    s.season_profit_per_room_month = (season_room_days > 0)
        .then(|| (season as f64 * DAYS_PER_MONTH / season_room_days as f64) as i64);
}

/// CSV header for [`summary_csv`].
pub const SUMMARY_HEADER: &str = "seed,bot,year,days,occupancy,h2_occupancy,max_rooms,rating_end,life_end,life_mean,cash_end_cents,debt_end_cents,bnb_profit_cents,burnout_by_summer,burnout_days,permit_lost,bankrupt,bank_meeting,cards,host_hours,hours_per_week,summer_hours_per_week,summer_occupancy,season_profit_per_room_month_cents,fines_cents";

/// Yearly summaries as CSV, with header.
pub fn summary_csv(rows: &[YearSummary]) -> String {
    let opt = |x: Option<f64>| x.map_or(String::new(), |v| format!("{v:.4}"));
    let mut s = String::from(SUMMARY_HEADER);
    s.push('\n');
    for r in rows {
        s.push_str(&format!(
            "{},{},{},{},{},{},{},{:.3},{:.2},{:.2},{},{},{},{},{},{},{},{},{},{:.1},{:.2},{},{},{},{}\n",
            r.seed,
            r.bot,
            r.year,
            r.days,
            opt(r.occupancy()),
            opt(r.h2_occupancy()),
            r.max_rooms,
            r.rating_end,
            r.life_end,
            r.life_mean,
            r.cash_end,
            r.debt_end,
            r.bnb_profit,
            u8::from(r.burnout_by_summer),
            r.burnout_days,
            u8::from(r.permit_lost),
            u8::from(r.bankrupt),
            u8::from(r.bank_meeting),
            r.cards,
            r.host_hours,
            r.hours_per_week(),
            opt(r.summer_hours_per_week()),
            opt(r.summer_occupancy()),
            r.season_profit_per_room_month
                .map_or(String::new(), |v| v.to_string()),
            r.fines
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{Day, NewGameConfig, Tuning};

    fn world() -> World {
        World::new(NewGameConfig::default(), &Tuning::default())
    }

    /// A row for day `d` of a game starting 1 January 2027.
    fn row(w: &World, d: u32) -> DayRow {
        DayRow {
            seed: 7,
            bot: "test",
            day: d,
            date: w.clock.date_of(Day(d)).to_string(),
            cash_cents: 100,
            debt_cents: 40,
            bookings: 0,
            guests_tonight: 0,
            rating: 8.0,
            harmony: 70.0,
            energy: 80.0,
            stress: 10.0,
            life_score: 0.0,
            rooms_open: 2,
            rooms_sold: 1,
            host_hours_year: 0.0,
            burned_out: false,
            permit: "granted",
            cards: 0,
            bank_meetings: 0,
            ended: "",
        }
    }

    #[test]
    fn occupancy_hours_and_cards_over_a_year() {
        let w = world();
        let mut rows: Vec<DayRow> = (0..365).map(|d| row(&w, d)).collect();
        for (i, r) in rows.iter_mut().enumerate() {
            // Three hours a day, cumulative; one card every ten days.
            r.host_hours_year = 3.0 * (i as f64 + 1.0);
            r.cards = i as u32 / 10;
        }
        let s = summarise(&rows, &w);
        assert_eq!(s.len(), 1);
        let s = &s[0];
        assert_eq!((s.year, s.days), (1, 365));
        assert_eq!(s.occupancy(), Some(0.5));
        assert_eq!(s.h2_occupancy(), Some(0.5));
        assert!((s.hours_per_week() - 21.0).abs() < 1e-9);
        assert!((s.summer_hours_per_week().unwrap_or(0.0) - 21.0).abs() < 1e-9);
        assert_eq!(s.cards, 36);
        assert_eq!(s.max_rooms, 2);
        assert_eq!(s.net_cash(), 60);
        assert!(!s.burnout_by_summer);
    }

    #[test]
    fn a_second_year_restarts_the_hour_count() {
        let w = world();
        let mut rows: Vec<DayRow> = (0..370).map(|d| row(&w, d)).collect();
        for r in rows.iter_mut() {
            r.host_hours_year = if r.day < 365 {
                r.day as f64 + 1.0
            } else {
                (r.day - 364) as f64
            };
        }
        let s = summarise(&rows, &w);
        assert_eq!(s.len(), 2);
        assert!((s[0].host_hours - 365.0).abs() < 1e-9);
        assert_eq!((s[1].year, s[1].days), (2, 5));
        assert!((s[1].host_hours - 5.0).abs() < 1e-9);
    }

    #[test]
    fn burnout_counts_by_summer_only_until_august() {
        let w = world();
        let mut rows: Vec<DayRow> = (0..365).map(|d| row(&w, d)).collect();
        // 1 September 2027 is day 243.
        rows[250].burned_out = true;
        assert!(!summarise(&rows, &w)[0].burnout_by_summer);
        rows[200].burned_out = true;
        let s = &summarise(&rows, &w)[0];
        assert!(s.burnout_by_summer);
        assert_eq!(s.burnout_days, 2);
    }

    #[test]
    fn season_profit_per_room_month_and_payback() {
        let mut w = world();
        // €1,530 of room revenue in June; the €900 fit-out is capital spend, not operating.
        w.finance
            .ledger
            .post(Day(160), Account::RoomRevenue, Cents::euros(1530), "x");
        w.finance
            .ledger
            .post(Day(160), Account::Upgrades, Cents::euros(-900), "x");
        w.finance
            .ledger
            .post(Day(20), Account::RoomRevenue, Cents::euros(100), "x");
        // One room open every day of May–September (153 days ≈ 5.03 months).
        let rows: Vec<DayRow> = (0..365)
            .map(|d| DayRow {
                rooms_open: 1,
                ..row(&w, d)
            })
            .collect();
        let s = &summarise(&rows, &w)[0];
        let per_month = s.season_profit_per_room_month.unwrap_or(0);
        assert!((per_month - 30_437).abs() <= 1, "{per_month}");
        assert_eq!(s.bnb_profit, Cents::euros(1630).0);
        let months = s.payback_months(Cents::euros(4000)).unwrap_or(0.0);
        assert!((months - 13.14).abs() < 0.01, "{months}");
    }

    #[test]
    fn csv_has_one_line_per_year_and_matching_columns() {
        let w = world();
        let rows: Vec<DayRow> = (0..365).map(|d| row(&w, d)).collect();
        let csv = summary_csv(&summarise(&rows, &w));
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 2);
        let cols = SUMMARY_HEADER.split(',').count();
        assert!(lines.iter().all(|l| l.split(',').count() == cols));
    }
}
