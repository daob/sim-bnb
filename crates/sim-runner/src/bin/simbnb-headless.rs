//! `simbnb-headless`: play seeds with a bot and print CSV, or run the balance report.
//!
//! ```text
//! cargo run -p sim-runner --release -- --bot starter --days 365 --seeds 1..=20 > out.csv
//! cargo run -p sim-runner --release -- --bot balanced --summary --seeds 1..=20 > years.csv
//! cargo run -p sim-runner -- --hash --seed 42 --days 365   # prints the final state hash
//! cargo run -p sim-runner --release -- --report --seeds 1..=1000 --out years.csv > report.md
//! ```
//!
//! `--report` plays every seed with the five GDD strategies (in parallel over seeds,
//! `--threads N`, default: all cores), prints the GDD targets table as Markdown, and with
//! `--out FILE` writes the yearly summaries as CSV. Results do not depend on the thread count.

use sim_runner::report::{render, run_seeds};
use sim_runner::summary::{summarise, summary_csv};
use sim_runner::{CSV_HEADER, bots, run, to_csv};
use std::process::ExitCode;

const USAGE: &str = "usage: simbnb-headless [--bot NAME] [--days N] [--seed N | --seeds A..=B] \
[--hash | --summary | --report [--threads N] [--out FILE]]
bots: idle, starter, balanced, greedy, cosy, rule_breaker, lazy";

struct Args {
    bot: String,
    days: u32,
    seeds: std::ops::RangeInclusive<u64>,
    hash: bool,
    summary: bool,
    report: bool,
    threads: usize,
    out: Option<String>,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        bot: "starter".into(),
        days: 365,
        seeds: 1..=1,
        hash: false,
        summary: false,
        report: false,
        threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
        out: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--bot" => a.bot = val()?,
            "--days" => a.days = val()?.parse().map_err(|e| format!("--days: {e}"))?,
            "--seed" => {
                let s: u64 = val()?.parse().map_err(|e| format!("--seed: {e}"))?;
                a.seeds = s..=s;
            }
            "--seeds" => {
                let v = val()?;
                let (lo, hi) = v
                    .split_once("..=")
                    .ok_or("--seeds takes A..=B".to_string())?;
                a.seeds = lo.parse().map_err(|e| format!("--seeds: {e}"))?
                    ..=hi.parse().map_err(|e| format!("--seeds: {e}"))?;
            }
            "--hash" => a.hash = true,
            "--summary" => a.summary = true,
            "--report" => a.report = true,
            "--threads" => a.threads = val()?.parse().map_err(|e| format!("--threads: {e}"))?,
            "--out" => a.out = Some(val()?),
            "-h" | "--help" => return Err(USAGE.into()),
            other => return Err(format!("unknown argument {other}\n{USAGE}")),
        }
    }
    Ok(a)
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let tuning = match sim_content::load_tuning() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if args.report {
        let seeds: Vec<u64> = args.seeds.clone().collect();
        let years = run_seeds(&seeds, args.days, &tuning, args.threads);
        eprintln!(
            "played {} seeds × 5 strategies × {} days on {} threads",
            seeds.len(),
            args.days,
            args.threads
        );
        if let Some(path) = &args.out
            && let Err(e) = std::fs::write(path, summary_csv(&years))
        {
            eprintln!("{path}: {e}");
            return ExitCode::FAILURE;
        }
        print!("{}", render(&years, seeds.len(), args.days));
        return ExitCode::SUCCESS;
    }
    if bots::by_name(&args.bot).is_none() {
        eprintln!("unknown bot {}\n{USAGE}", args.bot);
        return ExitCode::from(2);
    }
    let mut years = Vec::new();
    if !args.hash && !args.summary {
        println!("{CSV_HEADER}");
    }
    for seed in args.seeds.clone() {
        let Some(mut bot) = bots::by_name(&args.bot) else {
            return ExitCode::from(2);
        };
        let (engine, rows) = run(seed, args.days, bot.as_mut(), &tuning);
        if args.hash {
            println!("seed={seed} hash={:016x}", engine.state_hash());
        } else if args.summary {
            years.extend(summarise(&rows, engine.world()));
        } else {
            print!("{}", to_csv(&rows).split_once('\n').map_or("", |x| x.1));
        }
    }
    if args.summary {
        print!("{}", summary_csv(&years));
    }
    ExitCode::SUCCESS
}
