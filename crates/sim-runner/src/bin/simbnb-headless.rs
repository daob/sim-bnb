//! `simbnb-headless`: play seeds with a bot and print CSV.
//!
//! ```text
//! cargo run -p sim-runner --release -- --bot starter --days 365 --seeds 1..=20 > out.csv
//! cargo run -p sim-runner -- --hash --seed 42 --days 365   # prints the final state hash
//! ```

use sim_runner::{CSV_HEADER, bots, run, to_csv};
use std::process::ExitCode;

struct Args {
    bot: String,
    days: u32,
    seeds: std::ops::RangeInclusive<u64>,
    hash: bool,
}

fn parse() -> Result<Args, String> {
    let mut a = Args {
        bot: "starter".into(),
        days: 365,
        seeds: 1..=1,
        hash: false,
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
            "-h" | "--help" => {
                return Err(
                    "usage: simbnb-headless [--bot idle|starter] [--days N] [--seed N | --seeds A..=B] [--hash]"
                        .into(),
                );
            }
            other => return Err(format!("unknown argument {other}")),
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
    if !args.hash {
        println!("{CSV_HEADER}");
    }
    for seed in args.seeds.clone() {
        let Some(mut bot) = bots::by_name(&args.bot) else {
            eprintln!("unknown bot {}", args.bot);
            return ExitCode::from(2);
        };
        let (engine, rows) = run(seed, args.days, bot.as_mut(), &tuning);
        if args.hash {
            println!("seed={seed} hash={:016x}", engine.state_hash());
        } else {
            print!("{}", to_csv(&rows).split_once('\n').map_or("", |x| x.1));
        }
    }
    ExitCode::SUCCESS
}
