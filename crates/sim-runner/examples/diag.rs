//! Scratch diagnostics for BAL-1 (not committed).
use sim_core::domain::guests::BookingStatus;
use sim_core::domain::ops::{TaskStatus, Worker};
use sim_core::domain::stay::{StayFactor, StayRecord};
use sim_core::{NewGameConfig, World};
use sim_engine::Engine;
use sim_runner::Bot;
use sim_runner::strategies::{Strategy, StrategyBot};
use std::collections::BTreeMap;

fn role(w: &World, wk: Worker) -> &'static str {
    use sim_core::domain::household::MemberRole;
    match wk {
        Worker::Member(id) => match w.household.member(id).map(|m| m.role) {
            Some(MemberRole::Host) => "host",
            Some(MemberRole::Partner) => "partner",
            Some(MemberRole::Teen) => "teen",
            _ => "child",
        },
        Worker::Staff(_) => "staff",
        Worker::Service => "service",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let strat = args.get(1).cloned().unwrap_or("balanced".into());
    let n: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(10);
    let days: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(365);
    let tuning = match std::env::var("DIAG_TUNING") { Ok(f) => sim_content::parse_tuning(&std::fs::read_to_string(f).unwrap()).unwrap(), Err(_) => sim_content::load_tuning().unwrap() };
    let mut task_min: BTreeMap<(String, &'static str), f64> = BTreeMap::new();
    let mut fac: BTreeMap<StayFactor, (f64, f64)> = BTreeMap::new();
    let mut notes: BTreeMap<String, (f64, u32)> = BTreeMap::new();
    let mut quality: BTreeMap<String, (f64, u32)> = BTreeMap::new();
    let (mut stays, mut score_sum, mut nrev) = (0u32, 0.0, 0u32);
    let (mut bookings, mut nights, mut cancelled) = (0u32, 0u32, 0u32);
    let mut statuses: BTreeMap<String, u32> = BTreeMap::new();
    let mut stress_max = 0.0f64;
    let mut stress_sum = 0.0;
    let mut stress_days = 0u32;
    let mut hours = 0.0;
    let mut summer_h = 0.0;
    let mut life = [0.0f64; 6];
    let mut cash = 0.0;
    let mut ended = 0;
    let mut insp_v = 0u32;
    let mut viol: BTreeMap<String, u32> = BTreeMap::new();
    let mut burn_summer = 0u32;
    let mut burn_any = 0u32;
    let mut rating = 0.0;
    let mut monthly_occ: BTreeMap<u32, (u32, u32)> = BTreeMap::new();
    let mut permit_day = 0u32;
    for seed in 1..=n {
        let mut bot = StrategyBot::new(Strategy::by_name(&strat).unwrap());
        let mut e = Engine::new_game(
            NewGameConfig {
                seed,
                ..NewGameConfig::default()
            },
            tuning.clone(),
        );
        let mut seen_tasks = std::collections::BTreeSet::new();
        let mut recs: BTreeMap<u32, StayRecord> = BTreeMap::new();
        let mut got_permit = false;
        let mut prev_h = 0.0;
        let mut burned = false;
        for _ in 0..days {
            for c in bot.act(e.world()) {
                e.submit(c);
            }
            let today = e.world().today();
            e.run_days(1);
            let w = e.world();
            if !got_permit && w.rules.permitted() {
                got_permit = true;
                permit_day += today.0;
            }
            for t in w.ops.tasks.values() {
                if let TaskStatus::Done { quality: q, .. } = t.status
                    && seen_tasks.insert(t.id)
                {
                    let r = t.assigned.map_or("none", |a| role(w, a));
                    *task_min.entry((format!("{:?}", t.kind), r)).or_default() +=
                        t.work_min as f64;
                    let e = quality.entry(format!("{:?}", t.kind)).or_default();
                    e.0 += q;
                    e.1 += 1;
                }
            }
            for (b, r) in &w.stay.open {
                recs.insert(b.0, r.clone());
            }
            if let Some(h) = &w.household.host {
                let d = if h.hours_year >= prev_h { h.hours_year - prev_h } else { h.hours_year };
                prev_h = h.hours_year;
                hours += d;
                if (6..=8).contains(&w.clock.date_of(today).month) { summer_h += d; }
                if h.burned_out_on(today) && !burned { burned = true; burn_any += 1; if w.clock.date_of(today).month <= 8 { burn_summer += 1; } }
                stress_max = stress_max.max(h.stress);
                stress_sum += h.stress;
                stress_days += 1;
            }
            let m = w.clock.date_of(today).month;
            let open = w.house.rooms.iter().filter(|r| r.bookable_on(today)).count() as u32;
            let sold = w
                .demand
                .bookings
                .values()
                .filter(|b| {
                    b.covers_night(today)
                        && matches!(
                            b.status,
                            BookingStatus::CheckedIn | BookingStatus::CheckedOut
                        )
                })
                .count() as u32;
            let x = monthly_occ.entry(m).or_default();
            x.0 += open;
            x.1 += sold;
        }
        let w = e.world();
        rating += w.stay.rating;
        let mut days: Vec<u32> = w.rules.violations.iter().map(|v| v.day.0).collect();
        days.dedup();
        insp_v += days.len() as u32;
        for v in &w.rules.violations { *viol.entry(format!("{:?}", v.rule)).or_default() += 1; }
        if let Some(d) = w.progress.ended.and(Some(1)) { let _ = d; }
        let l = &w.progress.life;
        for (i, v) in [l.money, l.family, l.reputation, l.community, l.compliance, l.total()].iter().enumerate() { life[i] += v; }
        cash += (w.cash().0 - w.finance.debt().0) as f64 / 100.0;
        if w.progress.ended.is_some() { ended += 1; }
        for b in w.demand.bookings.values() {
            *statuses
                .entry(format!("{:?}", b.status).chars().take(12).collect())
                .or_default() += 1;
            if matches!(
                b.status,
                BookingStatus::CheckedOut | BookingStatus::CheckedIn
            ) {
                bookings += 1;
                nights += b.nights;
            } else {
                cancelled += 1;
            }
        }
        for r in recs.values() {
            stays += 1;
            for f in StayFactor::ALL {
                if let Some(m) = r.factor_mean(f) {
                    let e = fac.entry(f).or_default();
                    e.0 += m;
                    e.1 += 1.0;
                }
            }
            for nt in &r.notes {
                let e = notes
                    .entry(format!(
                        "{:?}{}",
                        nt.tag,
                        if nt.handled { "(h)" } else { "" }
                    ))
                    .or_default();
                e.0 += nt.delta;
                e.1 += 1;
            }
        }
        for r in &w.stay.reviews {
            score_sum += r.score;
            nrev += 1;
        }
    }
    let nf = n as f64;
    println!("== {strat} x{n} seeds, {days} days; permit day {:.0}; rating end {:.2}", permit_day as f64 / nf, rating / nf);
    println!(
        "stayed/seed {:.1} nights/seed {:.1} avg stay {:.2} not-stayed/seed {:.1}",
        bookings as f64 / nf,
        nights as f64 / nf,
        nights as f64 / bookings.max(1) as f64,
        cancelled as f64 / nf
    );
    println!("statuses {:?}", statuses);
    println!(
        "host h/yr {:.0} (h/week {:.1}; summer {:.1}); burnout by Aug {}/{n} any {burn_any}; stress mean {:.1} max {:.1}",
        hours / nf,
        hours / nf / 52.14,
        summer_h / nf / 13.14,
        burn_summer,
        stress_sum / stress_days as f64,
        stress_max
    );
    println!("life end: money {:.1} family {:.1} rep {:.1} community {:.1} compliance {:.1} total {:.1}; net cash {:.0}; ended {ended}", life[0]/nf, life[1]/nf, life[2]/nf, life[3]/nf, life[4]/nf, life[5]/nf, cash/nf);
    println!("inspections with findings/seed {:.2}; violations {:?}", insp_v as f64 / nf, viol);
    println!(
        "reviews/seed {:.1} mean review score {:.2}",
        nrev as f64 / nf,
        score_sum / nrev.max(1) as f64
    );
    println!(
        "occupancy by month: {}",
        monthly_occ
            .iter()
            .map(|(m, (o, s))| format!("{m}:{:.0}%", 100.0 * *s as f64 / (*o).max(1) as f64))
            .collect::<Vec<_>>()
            .join(" ")
    );
    println!("-- stay factors ({:.1} stays/seed)", stays as f64 / nf);
    for (f, (s, c)) in &fac {
        println!(
            "  {:?}: {:.2} (sampled in {:.0}% stays)",
            f,
            s / c,
            100.0 * c / stays as f64
        );
    }
    println!("-- notes: total delta per stay, count per stay, mean delta");
    for (t, (s, c)) in &notes {
        println!(
            "  {t}: {:.3} ({:.3}/stay, avg {:.2})",
            s / stays as f64,
            *c as f64 / stays as f64,
            s / *c as f64
        );
    }
    println!("-- task base minutes per seed");
    for ((k, r), m) in &task_min {
        println!(
            "  {k:<18} {r:<8} {:.1} h/yr {:.2} h/wk",
            m / 60.0 / nf,
            m / 60.0 / nf / 52.14
        );
    }
    println!("-- task quality");
    for (k, (s, c)) in &quality {
        println!("  {k:<18} {:.2}", s / *c as f64);
    }
}

