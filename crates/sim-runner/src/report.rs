//! The balance report: every seed × the five strategies, then the GDD's "Targets for
//! playtests and bots" table with the values the bots actually reach.
//!
//! Report-only: nothing here fails a build. Rows whose inputs do not exist yet (the Life
//! score and bankruptcy before ticket PRG-1) print `n/a` and fill in by themselves once the
//! engine fills `World::progress`.

use crate::run;
use crate::strategies::{Strategy, StrategyBot};
use crate::summary::{YearSummary, summarise};
use sim_core::Tuning;
use sim_core::money::Cents;
use std::fmt::Write as _;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Play one seed with all five strategies and summarise each run.
pub fn run_seed(seed: u64, days: u32, tuning: &Tuning) -> Vec<YearSummary> {
    let mut out = Vec::new();
    for s in Strategy::all() {
        let mut bot = StrategyBot::new(s);
        let (engine, rows) = run(seed, days, &mut bot, tuning);
        out.extend(summarise(&rows, engine.world()));
    }
    out
}

/// Play `seeds` × the five strategies on `threads` threads. The result is in seed order
/// (then strategy, then year) whatever the thread scheduling.
pub fn run_seeds(seeds: &[u64], days: u32, tuning: &Tuning, threads: usize) -> Vec<YearSummary> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Vec<YearSummary>)>> = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&seed) = seeds.get(i) else { break };
                    let res = run_seed(seed, days, tuning);
                    if let Ok(mut d) = done.lock() {
                        d.push((i, res));
                    }
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_default();
    done.sort_by_key(|(i, _)| *i);
    done.into_iter().flat_map(|(_, v)| v).collect()
}

/// The fit-out the payback row prices (GDD: "Payback of a €4,000 room fit-out").
pub const FIT_OUT: Cents = Cents(400_000);

fn mean(xs: &[f64]) -> Option<f64> {
    (!xs.is_empty()).then(|| xs.iter().sum::<f64>() / xs.len() as f64)
}

/// Quantile by nearest rank on a sorted copy.
fn quantile(xs: &[f64], q: f64) -> Option<f64> {
    if xs.is_empty() {
        return None;
    }
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let i = ((v.len() - 1) as f64 * q + 0.5) as usize;
    v.get(i.min(v.len() - 1)).copied()
}

fn share(xs: &[bool]) -> Option<f64> {
    (!xs.is_empty()).then(|| xs.iter().filter(|b| **b).count() as f64 / xs.len() as f64)
}

fn share_of(n: u32, of: u32) -> Option<f64> {
    (of > 0).then(|| n as f64 / of as f64)
}

fn pct(x: Option<f64>) -> String {
    x.map_or("n/a".into(), |v| format!("{:.0}%", v * 100.0))
}

fn num(x: Option<f64>, decimals: usize) -> String {
    x.map_or("n/a".into(), |v| format!("{v:.decimals$}"))
}

fn euros(x: Option<f64>) -> String {
    x.map_or("n/a".into(), |v| {
        let e = (v / 100.0) as i64;
        let (sign, a) = if e < 0 { ("−", -e) } else { ("", e) };
        if a >= 1000 {
            format!("{sign}€{},{:03}", a / 1000, a % 1000)
        } else {
            format!("{sign}€{a}")
        }
    })
}

fn check(x: Option<f64>, lo: f64, hi: f64) -> &'static str {
    match x {
        None => "n/a",
        Some(v) if v >= lo && v <= hi => "ok",
        Some(_) => "off",
    }
}

fn both(a: &'static str, b: &'static str) -> &'static str {
    match (a, b) {
        ("ok", "ok") => "ok",
        ("n/a", "n/a") => "n/a",
        _ => "off",
    }
}

/// The summaries of one strategy and year.
fn of<'a>(all: &'a [YearSummary], bot: &str, year: u32) -> Vec<&'a YearSummary> {
    all.iter()
        .filter(|s| s.bot == bot && s.year == year)
        .collect()
}

fn vals(rows: &[&YearSummary], f: impl Fn(&YearSummary) -> Option<f64>) -> Vec<f64> {
    rows.iter().filter_map(|s| f(s)).collect()
}

fn flags(rows: &[&YearSummary], f: impl Fn(&YearSummary) -> bool) -> Vec<bool> {
    rows.iter().map(|s| f(s)).collect()
}

/// Mean with the 10th–90th percentile range, e.g. `44% (p10–p90 38–51%)`.
fn spread_pct(xs: &[f64]) -> String {
    match (mean(xs), quantile(xs, 0.1), quantile(xs, 0.9)) {
        (Some(m), Some(a), Some(b)) => format!(
            "{:.0}% (p10–p90 {:.0}–{:.0}%)",
            m * 100.0,
            a * 100.0,
            b * 100.0
        ),
        _ => "n/a".into(),
    }
}

/// Render the report as Markdown. `seeds` and `days` describe the run, for the heading.
pub fn render(all: &[YearSummary], seeds: usize, days: u32) -> String {
    let mut o = String::new();
    let years = days.div_ceil(365);
    // The Life score is still all zero until PRG-1 fills `World::progress`.
    let life_on = all.iter().any(|s| s.life_end != 0.0 || s.life_mean != 0.0);
    let _ = writeln!(o, "# SimBnB balance report\n");
    let _ = writeln!(
        o,
        "{seeds} seeds × 5 strategies × {days} days. Year-one values unless a row says \
         otherwise. Report-only: \"off\" marks a gap for the balance pass (BAL-1), not a \
         failure.\n"
    );
    if !life_on {
        let _ = writeln!(
            o,
            "The Life score and bankruptcy come from `World::progress` (ticket PRG-1), which \
             is not filled yet: those rows show n/a and fill in once it lands.\n"
        );
    }

    let bal = of(all, "balanced", 1);
    let greedy = of(all, "greedy", 1);
    let cosy = of(all, "cosy", 1);
    let rb_all: Vec<&YearSummary> = all.iter().filter(|s| s.bot == "rule_breaker").collect();
    let lazy = of(all, "lazy", 1);

    let _ = writeln!(o, "## GDD targets\n");
    let _ = writeln!(o, "| Metric | Target | Actual | Check |");
    let _ = writeln!(o, "| --- | --- | --- | --- |");
    let mut row = |m: &str, t: &str, a: String, c: &str| {
        let _ = writeln!(o, "| {m} | {t} | {a} | {c} |");
    };

    let occ = vals(&bal, YearSummary::occupancy);
    row(
        "Year-one occupancy, balanced play",
        "40–50%",
        format!("{} (Balanced)", spread_pct(&occ)),
        check(mean(&occ), 0.40, 0.50),
    );

    let bal2 = of(all, "balanced", 2);
    let (mature, how) = if bal2.iter().any(|s| s.days >= 360) {
        (vals(&bal2, YearSummary::occupancy), "Balanced, year two")
    } else {
        (
            vals(&bal, YearSummary::h2_occupancy),
            "Balanced, Jul–Dec of year one (proxy; run 730 days for year two)",
        )
    };
    row(
        "Mature occupancy, good play",
        "60–72%",
        format!("{} ({how})", spread_pct(&mature)),
        check(mean(&mature), 0.60, 0.72),
    );

    let rating = |rows: &[&YearSummary]| mean(&vals(rows, |s| Some(s.rating_end)));
    let (good, careless) = (rating(&bal), rating(&lazy));
    row(
        "Rating, good play / careless play",
        "8.6–9.2 / 7.0–7.8",
        format!(
            "{} (Balanced; Cosy {}) / {} (Lazy)",
            num(good, 2),
            num(rating(&cosy), 2),
            num(careless, 2)
        ),
        both(check(good, 8.6, 9.2), check(careless, 7.0, 7.8)),
    );

    let payback = vals(&bal, |s| s.payback_months(FIT_OUT));
    let profit = mean(&vals(&bal, |s| {
        s.season_profit_per_room_month.map(|p| p as f64)
    }));
    row(
        "Payback of a €4,000 room fit-out",
        "4–7 months in season",
        format!(
            "{} months median (Balanced: {} operating profit per room-month, May–Sep)",
            num(quantile(&payback, 0.5), 1),
            euros(profit)
        ),
        check(quantile(&payback, 0.5), 4.0, 7.0),
    );

    let burn_g = share(&flags(&greedy, |s| s.burnout_by_summer));
    row(
        "Burnout with two rooms and no help, by end of summer",
        "More than 50% of runs",
        format!("{} (Greedy: two rooms from January, no help)", pct(burn_g)),
        check(burn_g, 0.5, 1.0),
    );
    let burn_b = share(&flags(&bal, |s| s.burnout_by_summer));
    row(
        "Burnout with two rooms and a cleaner",
        "Under 10% of runs",
        format!("{} (Balanced: second room in April, cleaner)", pct(burn_b)),
        check(burn_b, 0.0, 0.0999),
    );

    // Rule-breaker vs Balanced, per seed and year.
    let mut richer = Vec::new();
    for r in &rb_all {
        if let Some(b) = all
            .iter()
            .find(|b| b.bot == "balanced" && b.seed == r.seed && b.year == r.year)
        {
            richer.push(r.net_cash() > b.net_cash());
        }
    }
    let richer = share(&richer);
    let life_gap = if life_on {
        let all_bal: Vec<&YearSummary> = all.iter().filter(|s| s.bot == "balanced").collect();
        match (
            mean(&vals(&all_bal, |s| Some(s.life_mean))),
            mean(&vals(&rb_all, |s| Some(s.life_mean))),
        ) {
            (Some(b), Some(r)) => Some(b - r),
            _ => None,
        }
    } else {
        None
    };
    let mut lost = Vec::new();
    let mut seen = std::collections::BTreeMap::new();
    for r in &rb_all {
        *seen.entry(r.seed).or_insert(false) |= r.permit_lost;
    }
    lost.extend(seen.values().copied());
    let lost = share(&lost);
    row(
        "Rule-breaker: more money in most years",
        "More cash (net of loans) than Balanced in most years",
        format!("{} of seed-years", pct(richer)),
        check(richer, 0.5001, 1.0),
    );
    row(
        "Rule-breaker: Life score at least 10 points lower",
        "Balanced − Rule-breaker ≥ 10",
        if life_on {
            format!("{} points (yearly mean Life score)", num(life_gap, 1))
        } else {
            "n/a (needs PRG-1)".into()
        },
        check(life_gap, 10.0, f64::INFINITY),
    );
    row(
        "Rule-breaker: permit lost",
        "About 25% of three-year runs",
        format!("{} of {years}-year runs", pct(lost)),
        if years >= 3 {
            check(lost, 0.15, 0.35)
        } else {
            "n/a (needs 3-year runs)"
        },
    );

    let bk = |rows: &[&YearSummary]| {
        if life_on {
            share(&flags(rows, |s| s.bankrupt))
        } else {
            None
        }
    };
    let meet = |rows: &[&YearSummary]| pct(share(&flags(rows, |s| s.bank_meeting)));
    let (bk_b, bk_g) = (bk(&bal), bk(&greedy));
    row(
        "Bankruptcy, balanced play / reckless upgrades in year one",
        "Under 2% / about 30% of runs",
        format!(
            "{} (Balanced) / {} (Greedy: €15,000 loan for en-suite and AC); bank meeting \
             called: {} / {}",
            pct(bk_b),
            pct(bk_g),
            meet(&bal),
            meet(&greedy)
        ),
        both(check(bk_b, 0.0, 0.0199), check(bk_g, 0.2, 0.4)),
    );

    let year1: Vec<&YearSummary> = all.iter().filter(|s| s.year == 1).collect();
    let cards = vals(&year1, |s| {
        (s.days > 0).then(|| s.cards as f64 * 365.25 / 12.0 / s.days as f64)
    });
    row(
        "Notable events per game month",
        "5–7",
        format!("{} (all strategies)", num(mean(&cards), 1)),
        check(mean(&cards), 5.0, 7.0),
    );
    row(
        "Real time per game year at normal speed with skips",
        "8–12 hours",
        "n/a (measured in playtests, not by bots)".into(),
        "n/a",
    );

    // Other GDD numbers the bots can check.
    let _ = writeln!(o, "\n## Other GDD numbers\n");
    let _ = writeln!(o, "| Metric | Target | Actual | Check |");
    let _ = writeln!(o, "| --- | --- | --- | --- |");
    let mut row = |m: &str, t: &str, a: String, c: &str| {
        let _ = writeln!(o, "| {m} | {t} | {a} | {c} |");
    };
    let hpw = |rows: &[&YearSummary]| mean(&vals(rows, |s| Some(s.hours_per_week())));
    let h_lazy = hpw(&lazy);
    row(
        "Host hours per week, one room",
        "About 15 (benchmark year; 15–20 when busy)",
        format!(
            "{} (Lazy, accepts every request); Cosy {}",
            num(h_lazy, 1),
            num(hpw(&cosy), 1)
        ),
        check(h_lazy, 13.0, 20.0),
    );
    let h_bal = hpw(&bal);
    row(
        "Host hours per week, two rooms",
        "About 26 (half the cleaning outsourced)",
        format!(
            "{} (Balanced); Greedy {}",
            num(h_bal, 1),
            num(hpw(&greedy), 1)
        ),
        check(h_bal, 22.0, 30.0),
    );
    let summer = mean(&vals(&greedy, YearSummary::summer_hours_per_week));
    row(
        "Two full rooms in summer, no help",
        "55–60 hours per week",
        format!(
            "{} (Greedy, June–August, at {} occupancy)",
            num(summer, 1),
            pct(mean(&vals(&greedy, YearSummary::summer_occupancy)))
        ),
        check(summer, 55.0, 60.0),
    );
    let pass = |rows: &[&YearSummary]| share(&flags(rows, |s| s.host_hours >= 1225.0));
    let (p_two, p_one) = (pass(&bal), pass(&lazy));
    row(
        "1,225-hour test",
        "Two rooms usually pass, one room rarely",
        format!("{} (Balanced) / {} (Lazy)", pct(p_two), pct(p_one)),
        both(check(p_two, 0.5, 1.0), check(p_one, 0.0, 0.25)),
    );
    let one_room = mean(&vals(&cosy, |s| Some(s.bnb_profit as f64)));
    row(
        "One room, profit before income tax",
        "About €12,000–13,000",
        format!("{} (Cosy, fit-out excluded)", euros(one_room)),
        check(one_room.map(|c| c / 100.0), 11_000.0, 14_000.0),
    );

    // "A strategy that beats all others on Life score in most seeds means the balance is
    // broken" (GDD "How to tune").
    let mut wins: std::collections::BTreeMap<&str, u32> = std::collections::BTreeMap::new();
    let mut seeds_seen = 0u32;
    let mut by_seed: std::collections::BTreeMap<u64, Vec<&YearSummary>> =
        std::collections::BTreeMap::new();
    for s in all.iter().filter(|s| s.year == 1) {
        by_seed.entry(s.seed).or_default().push(s);
    }
    for runs in by_seed.values() {
        seeds_seen += 1;
        if let Some(best) = runs
            .iter()
            .max_by(|a, b| a.life_mean.total_cmp(&b.life_mean))
        {
            *wins.entry(best.bot).or_default() += 1;
        }
    }
    let top = wins.iter().max_by_key(|(_, n)| **n);
    let top_share = top
        .and_then(|(_, n)| share_of(*n, seeds_seen))
        .filter(|_| life_on);
    row(
        "Best strategy on Life score",
        "None wins most seeds",
        match (life_on, top) {
            (true, Some((bot, _))) => format!("{bot} is best in {} of seeds", pct(top_share)),
            _ => "n/a (needs PRG-1)".into(),
        },
        check(top_share, 0.0, 0.5),
    );

    // Per-strategy overview.
    let _ = writeln!(o, "\n## Per strategy, year one (means over seeds)\n");
    let _ = writeln!(
        o,
        "| Strategy | Rooms | Occupancy | Rating | Life score | Cash − loans at year end | B&B profit | \
         Host h/week | Summer h/week | Burnout by Aug | Permit lost | Bank meeting | Fines |"
    );
    let _ = writeln!(
        o,
        "| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |"
    );
    for s in Strategy::all() {
        let r = of(all, s.name, 1);
        let m = |f: &dyn Fn(&YearSummary) -> Option<f64>| mean(&vals(&r, f));
        let _ = writeln!(
            o,
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            s.name,
            num(m(&|s| Some(s.max_rooms as f64)), 1),
            pct(m(&YearSummary::occupancy)),
            num(m(&|s| Some(s.rating_end)), 2),
            if life_on {
                num(m(&|s| Some(s.life_end)), 1)
            } else {
                "n/a".into()
            },
            euros(m(&|s| Some(s.net_cash() as f64))),
            euros(m(&|s| Some(s.bnb_profit as f64))),
            num(m(&|s| Some(s.hours_per_week())), 1),
            num(m(&YearSummary::summer_hours_per_week), 1),
            pct(share(&flags(&r, |s| s.burnout_by_summer))),
            pct(share(&flags(&r, |s| s.permit_lost))),
            pct(share(&flags(&r, |s| s.bank_meeting))),
            euros(m(&|s| Some(s.fines as f64))),
        );
    }
    o
}
