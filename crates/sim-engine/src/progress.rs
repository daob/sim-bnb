//! Campaign chapters, the Life score and fail-state warnings (ticket PRG-1).
//! Owns `World::progress` (`sim_core::domain::progress`). GDD: "Progression, goals and
//! endings".
//!
//! Runs last in every hook, so it sees the day as the other subsystems left it. It only
//! reads other features' state.
//!
//! * **Life score** ([`compute_life`]), every day end and after the month's bills.
//! * **Fail states**: each one has a *risk* signal that gives a warning and a *trigger*.
//!   A trigger only takes effect once its warning is at least
//!   `ProgressTuning::warning_days` (14) old; a trigger without an older warning gives the
//!   warning first and waits. So every fail state is preceded by a warning at least two
//!   weeks earlier, whatever the other subsystems do (GDD "No dead ends without warning").
//! * **Chapters**: goals tick off as they are reached; a chapter ends after its month end
//!   (`chapter_end_months`), and the campaign ends with an [`Ending`] after year three.
//! * **Narration**: warnings and doctor's orders request a `Letter`; year ends and the end
//!   of the campaign request an `Epilogue`.

use sim_core::domain::guests::{BookingStatus, Channel};
use sim_core::domain::progress::Chapter;
use sim_core::domain::progress::{
    Appeal, ChapterResult, Ending, FailState, Goal, GoalStatus, LifeScore, ProgressEvent,
    ProgressTuning, Warning,
};
use sim_core::domain::rules::{ComplianceItem, PermitStatus, VatRegime};
use sim_core::math::clamp_finite;
use sim_core::narration::{NarrationCard, Priority};
use sim_core::{Account, Cents, Ctx, Day, SimEventKind, Subsystem, SubsystemId, World};

/// The progression subsystem. Runs last, after every other subsystem has updated.
#[derive(Debug, Default, Clone, Copy)]
pub struct ProgressSystem;

impl Subsystem for ProgressSystem {
    fn id(&self) -> SubsystemId {
        SubsystemId::Progress
    }

    fn on_new_game(&self, world: &mut World, ctx: &mut Ctx) {
        let t = &ctx.tuning.progress;
        let p = &mut world.progress;
        p.baseline = world.finance.ledger.opening;
        p.chapter_started = world.clock.today();
        p.goals = goal_list(t, p.chapter);
        refresh_life(world, ctx);
    }

    fn on_day_end(&self, world: &mut World, ctx: &mut Ctx) {
        refresh_life(world, ctx);
        if world.progress.game_over() {
            return;
        }
        update_appeal(world, ctx);
        check_fail_states(world, ctx);
        if !world.progress.game_over() {
            check_goals(world, ctx, false);
        }
    }

    fn on_month_end(&self, world: &mut World, ctx: &mut Ctx) {
        let h = &ctx.tuning.household;
        let p = &mut world.progress;
        p.months += 1;
        p.baseline += Cents(h.partner_income_month - h.household_costs_month);
        refresh_life(world, ctx);
        if world.progress.game_over() {
            return;
        }
        let p = &world.progress;
        let end = ctx
            .tuning
            .progress
            .chapter_end_months
            .get(p.chapter.index())
            .copied();
        if end.is_some_and(|m| p.months >= m) {
            end_chapter(world, ctx);
        }
    }

    fn on_year_end(&self, world: &mut World, ctx: &mut Ctx) {
        if world.progress.game_over() {
            return;
        }
        let p = &mut world.progress;
        let life = p.life.clone();
        p.year_scores.push(life.clone());
        let year = p.year_scores.len() as u32;
        let mut highlights = vec![p.chapter.key().to_string()];
        if let Some(e) = p.ending {
            highlights.push(e.key().to_string());
        }
        ctx.emit(SimEventKind::Progress(ProgressEvent::YearScored {
            year,
            life: clamp_finite(life.total(), 0.0, 100.0, 0.0).round() as u8,
        }));
        epilogue(world, year, &life, highlights);
    }
}

// ---------------------------------------------------------------------------------------
// Life score
// ---------------------------------------------------------------------------------------

/// Read new ledger lines and guests, recompute the Life score.
fn refresh_life(world: &mut World, ctx: &Ctx) {
    scan_ledger(world);
    scan_guests(world);
    world.progress.life = compute_life(world, ctx.tuning);
}

/// Read new ledger lines: `Upgrades` lines go to the capital spent (spend is negative, a
/// sale positive). While the house has no guest room, `Maintenance` lines are house upkeep
/// the household would pay without a B&B too, so they move the baseline as well.
fn scan_ledger(world: &mut World) {
    let no_bnb = world.house.guest_rooms().next().is_none();
    let entries = world.finance.ledger.entries();
    let from = (world.progress.ledger_cursor as usize).min(entries.len());
    let (mut spent, mut upkeep) = (Cents::ZERO, Cents::ZERO);
    for e in &entries[from..] {
        match e.account {
            Account::Upgrades => spent -= e.amount,
            Account::Maintenance if no_bnb => upkeep += e.amount,
            _ => {}
        }
    }
    let p = &mut world.progress;
    p.capital_spent += spent;
    p.baseline += upkeep;
    p.ledger_cursor = entries.len() as u64;
}

/// Count new guests who came back for a repeat visit.
fn scan_guests(world: &mut World) {
    let p = &mut world.progress;
    let cursor = p.guest_cursor;
    let new = world
        .demand
        .guests
        .values()
        .rev()
        .take_while(|g| cursor.is_none_or(|c| g.id > c));
    let mut last = None;
    for g in new {
        last = last.max(Some(g.id));
        if g.repeat_of.is_some() {
            p.repeat_guests += 1;
        }
    }
    if last.is_some() {
        p.guest_cursor = last;
    }
}

/// The Life score parts for the world as it stands (GDD "Life score"). Reads the
/// progression cursors (`baseline`, `capital_spent`, `repeat_guests`), so call it after
/// they are up to date.
pub fn compute_life(world: &World, tuning: &sim_core::Tuning) -> LifeScore {
    let t = &tuning.progress;
    let today = world.today();
    let p = &world.progress;

    // Money: net worth (cash − loans + kept share of capital spend) against the household
    // that never opened a B&B. 50 = level with it.
    let net = world.cash() - world.finance.debt() + p.capital_spent.mul_bp(t.asset_share_bp);
    let gap = (net - p.baseline).as_euros_f64();
    let money = pct(50.0 + 50.0 * gap / t.money_scale.as_euros_f64().max(1.0));

    let family = if world.household.members.is_empty() {
        tuning.household.start_harmony
    } else {
        world.household.household_harmony()
    };

    // Reputation: the rating counts in proportion to the reviews behind it (full at 10),
    // plus repeat guests.
    let (lo, hi) = t.rating_range;
    let rating = pct((world.stay.rating - lo) / (hi - lo).max(1e-9) * 100.0);
    let trust = (world.stay.review_count as f64 / t.reputation_full_reviews.max(1) as f64).min(1.0);
    let (w_repeat, full_repeat) = t.repeat;
    let repeat = pct(p.repeat_guests as f64 / full_repeat.max(1) as f64 * 100.0);
    let reputation = pct((1.0 - w_repeat) * rating * trust + w_repeat * repeat);

    let (wg, wm) = t.community_weights;
    let community = pct((wg * world.rules.goodwill + wm * world.rules.municipality) / (wg + wm));

    // Compliance: each violation costs a penalty that fades over two years.
    let (serious, minor) = t.violation_penalty;
    let memory = t.violation_memory_days.max(1) as f64;
    let mut penalty: f64 = world
        .rules
        .violations
        .iter()
        .map(|v| {
            let age = v.day.days_until(today).max(0) as f64;
            let base = if v.serious { serious } else { minor };
            base * (1.0 - age / memory).max(0.0)
        })
        .sum();
    if matches!(world.rules.permit, PermitStatus::Withdrawn { .. }) {
        penalty += t.withdrawn_penalty;
    }
    let compliance = pct(100.0 - penalty);

    LifeScore {
        money,
        family: pct(family),
        reputation,
        community,
        compliance,
    }
}

fn pct(x: f64) -> f64 {
    clamp_finite(x, 0.0, 100.0, 0.0)
}

// ---------------------------------------------------------------------------------------
// Fail states
// ---------------------------------------------------------------------------------------

/// What the world says about one fail state today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Signal {
    /// Danger: give a warning.
    risk: bool,
    /// The fail state's condition holds.
    triggered: bool,
    /// The danger has passed: lift the warning.
    clear: bool,
}

impl Signal {
    fn simple(risk: bool, triggered: bool) -> Signal {
        Signal {
            risk,
            triggered,
            clear: !risk && !triggered,
        }
    }
}

fn signal(world: &World, tuning: &sim_core::Tuning, fail: FailState) -> Signal {
    let t = &tuning.progress;
    let today = world.today();
    let within = |d: Day, window: u32| d.days_until(today) < window as i64;
    match fail {
        FailState::Bankruptcy => {
            let (meetings, window) = t.bankruptcy;
            let recent = world
                .finance
                .bank_meetings
                .iter()
                .filter(|d| within(**d, window))
                .count();
            let cash = world.cash();
            let overdrawn = cash < Cents::ZERO;
            Signal::simple(
                cash < tuning.finance.overdraft_limit || (recent >= 1 && overdrawn),
                recent >= meetings && overdrawn,
            )
        }
        FailState::PermitWithdrawn => {
            let rules = &world.rules;
            let limit = tuning.rules.regulation.withdraw_after_serious as usize;
            let close_to_limit = rules.permitted() && rules.serious_violations() + 1 >= limit;
            match rules.permit {
                PermitStatus::Withdrawn { since } => {
                    let appeal = world.progress.appeal.as_ref();
                    let (risk, triggered) = match appeal {
                        // The one appeal is against an earlier withdrawal: this one stands.
                        Some(a) if a.withdrawn_since != since => (true, true),
                        Some(a) => (a.outcome != Some(true), a.outcome == Some(false)),
                        None => (true, false),
                    };
                    Signal::simple(risk, triggered)
                }
                _ => Signal::simple(close_to_limit, false),
            }
        }
        FailState::FamilyClosed => {
            let hh = &world.household;
            if hh.members.is_empty() {
                return Signal::simple(false, false);
            }
            let harmony = hh.household_harmony();
            let band = tuning.household.crisis_band as f64;
            Signal {
                risk: harmony < band || hh.crisis_days > 0,
                triggered: hh.crisis_days >= t.family_close_days,
                clear: harmony >= band + t.family_lift_margin && hh.crisis_days == 0,
            }
        }
        FailState::DoctorsOrders => {
            let (burnouts, window, _) = t.doctors_orders;
            let consumed = world.progress.burnouts_consumed_until;
            let n = world.household.host.as_ref().map_or(0, |h| {
                h.burnouts
                    .iter()
                    .filter(|d| within(**d, window) && consumed.is_none_or(|c| **d > c))
                    .count()
            });
            Signal::simple(n >= 1, n >= burnouts)
        }
    }
}

/// Open, decide or lose the one permit appeal (GDD: "One appeal, needing a clean 90
/// days"). A new violation or an unpermitted stay during the appeal loses it.
fn update_appeal(world: &mut World, ctx: &mut Ctx) {
    let PermitStatus::Withdrawn { since } = world.rules.permit else {
        return;
    };
    let today = world.today();
    let violations = world.rules.violations.len();
    let unpermitted = world.rules.unpermitted.len();
    match world.progress.appeal.as_mut() {
        None => {
            let decision = since.max(today).plus(ctx.tuning.progress.appeal_days);
            world.progress.appeal = Some(Appeal {
                withdrawn_since: since,
                decision,
                violations_at_open: violations,
                unpermitted_at_open: unpermitted,
                outcome: None,
            });
            ctx.emit(SimEventKind::Progress(ProgressEvent::AppealOpened {
                decision,
            }));
            letter(world, "municipality", "permit_appeal");
        }
        Some(a) if a.withdrawn_since == since && a.outcome.is_none() => {
            let dirty = violations > a.violations_at_open || unpermitted > a.unpermitted_at_open;
            let outcome = if dirty {
                Some(false)
            } else if today >= a.decision {
                Some(true)
            } else {
                None
            };
            if let Some(granted) = outcome {
                a.outcome = Some(granted);
                ctx.emit(SimEventKind::Progress(ProgressEvent::AppealDecided {
                    granted,
                }));
                let subject = if granted {
                    "permit_appeal_granted"
                } else {
                    "permit_appeal_lost"
                };
                letter(world, "municipality", subject);
            }
        }
        Some(_) => {}
    }
}

/// Warn, lift warnings and apply fail states whose warning is old enough.
fn check_fail_states(world: &mut World, ctx: &mut Ctx) {
    let today = world.today();
    let warning_days = ctx.tuning.progress.warning_days;
    for fail in FailState::ALL {
        let s = signal(world, ctx.tuning, fail);
        let p = &mut world.progress;
        let warned = p.warning(fail).cloned();
        match warned {
            None if s.risk || s.triggered => {
                let earliest = today.plus(warning_days);
                p.warnings.push(Warning {
                    fail,
                    since: today,
                    earliest,
                });
                p.warnings.sort_by_key(|w| w.fail);
                ctx.emit(SimEventKind::Progress(ProgressEvent::Warning {
                    fail,
                    earliest,
                }));
                letter(world, fail.sender(), &format!("{}_warning", fail.key()));
            }
            Some(w) if s.triggered && w.earliest <= today => {
                fire(world, ctx, fail);
                if world.progress.game_over() {
                    return;
                }
            }
            Some(_) if s.clear && !s.triggered => {
                p.warnings.retain(|w| w.fail != fail);
                ctx.emit(SimEventKind::Progress(ProgressEvent::WarningLifted(fail)));
            }
            _ => {}
        }
    }
}

fn fire(world: &mut World, ctx: &mut Ctx, fail: FailState) {
    let today = world.today();
    let p = &mut world.progress;
    p.warnings.retain(|w| w.fail != fail);
    ctx.emit(SimEventKind::Progress(ProgressEvent::Failed(fail)));
    if fail.ends_game() {
        p.ended = Some(fail);
        p.warnings.clear();
        let life = p.life.clone();
        let year = p.year_scores.len() as u32 + 1;
        epilogue(world, year, &life, vec![fail.key().to_string()]);
    } else {
        let until = today.plus(1 + ctx.tuning.progress.doctors_orders.2);
        p.closed_until = Some(until);
        p.burnouts_consumed_until = Some(today);
        ctx.emit(SimEventKind::Progress(ProgressEvent::DoctorsOrders {
            until,
        }));
        letter(world, fail.sender(), fail.key());
    }
}

// ---------------------------------------------------------------------------------------
// Chapters, goals and endings
// ---------------------------------------------------------------------------------------

fn goal_list(t: &ProgressTuning, chapter: Chapter) -> Vec<GoalStatus> {
    t.goals_for(chapter)
        .into_iter()
        .map(|goal| GoalStatus { goal, met: None })
        .collect()
}

/// Furnished guest rooms (a guest room with a bed).
fn furnished_rooms(world: &World) -> usize {
    world
        .house
        .guest_rooms()
        .filter(|r| r.bed_tier.is_some())
        .count()
}

/// True if `goal` holds today.
fn goal_holds(world: &World, goal: Goal) -> bool {
    let p = &world.progress;
    match goal {
        Goal::PermitGranted => world.rules.permitted(),
        Goal::RegistrationNumber => world.rules.has(ComplianceItem::RegistrationNumber),
        Goal::RoomFurnished => furnished_rooms(world) >= 1,
        Goal::Reviews(n) => world.stay.review_count >= n,
        Goal::RatingAtLeast(tenths) => {
            world.stay.review_count >= 1 && world.stay.rating * 10.0 >= tenths as f64 - 1e-9
        }
        Goal::NoBurnout => world
            .household
            .host
            .as_ref()
            .is_none_or(|h| h.burnouts.iter().all(|d| *d < p.chapter_started)),
        Goal::KorChoice => matches!(world.rules.vat, VatRegime::Kor) || furnished_rooms(world) >= 2,
        Goal::GuestRooms(n) => furnished_rooms(world) >= n as usize,
        Goal::HiredHelp => !world.ops.staff.is_empty(),
        Goal::DirectShareBp(bp) => {
            let (mut direct, mut all) = (0u64, 0u64);
            for b in world.demand.bookings.values() {
                if b.arrival < p.chapter_started
                    || matches!(
                        b.status,
                        BookingStatus::Cancelled { .. } | BookingStatus::HostCancelled
                    )
                {
                    continue;
                }
                all += 1;
                if matches!(b.channel, Channel::OwnWebsite | Channel::HostNetwork) {
                    direct += 1;
                }
            }
            all > 0 && direct * 10_000 >= bp as u64 * all
        }
        Goal::LifeAtLeast(n) => p.life.total() >= n as f64,
    }
}

/// Tick off goals that hold today. `at_end` also judges the end-of-chapter goals.
fn check_goals(world: &mut World, ctx: &mut Ctx, at_end: bool) {
    let today = world.today();
    let newly: Vec<usize> = world
        .progress
        .goals
        .iter()
        .enumerate()
        .filter(|(_, g)| g.met.is_none() && (at_end || !g.goal.judged_at_end()))
        .filter(|(_, g)| goal_holds(world, g.goal))
        .map(|(i, _)| i)
        .collect();
    for i in newly {
        let g = &mut world.progress.goals[i];
        g.met = Some(today);
        ctx.emit(SimEventKind::Progress(ProgressEvent::GoalMet(g.goal)));
    }
}

fn end_chapter(world: &mut World, ctx: &mut Ctx) {
    check_goals(world, ctx, true);
    let today = world.today();
    let t = &ctx.tuning.progress;
    let p = &mut world.progress;
    let goals = std::mem::take(&mut p.goals);
    let met = goals.iter().filter(|g| g.met.is_some()).count() as u32;
    let chapter = p.chapter;
    ctx.emit(SimEventKind::Progress(ProgressEvent::ChapterEnded {
        chapter,
        met,
        of: goals.len() as u32,
    }));
    p.history.push(ChapterResult {
        chapter,
        started: p.chapter_started,
        ended: today,
        goals,
        life: p.life.clone(),
    });
    p.chapter = chapter.next();
    p.chapter_started = today.plus(1);
    if p.chapter == Chapter::Finished {
        let ending = ending_for(world, t);
        world.progress.ending = Some(ending);
        ctx.emit(SimEventKind::Progress(ProgressEvent::CampaignEnded(ending)));
    } else {
        p.goals = goal_list(t, p.chapter);
        ctx.emit(SimEventKind::Progress(ProgressEvent::ChapterStarted(
            p.chapter,
        )));
    }
}

/// The ending named by the Life-score profile (GDD "Endings").
pub fn ending_for(world: &World, t: &ProgressTuning) -> Ending {
    let l = &world.progress.life;
    let (money_hi, family_lo, family_happy, reputation_hi) = t.ending_thresholds;
    let rooms = furnished_rooms(world);
    if rooms == 0 {
        Ending::HouseBack
    } else if l.money >= money_hi && l.family < family_lo {
        Ending::TirelessEntrepreneur
    } else if rooms >= 2 && l.family >= family_happy {
        Ending::CosyTwoRoom
    } else if l.reputation >= reputation_hi && l.money < money_hi {
        Ending::FriendsAllOverTheWorld
    } else {
        Ending::HomeThatWorks
    }
}

// ---------------------------------------------------------------------------------------
// Narration
// ---------------------------------------------------------------------------------------

fn letter(world: &mut World, from: &str, subject: &str) {
    let due = world.now();
    world.request_narration(
        NarrationCard::Letter {
            from: from.to_string(),
            subject: subject.to_string(),
            fine_euros: None,
        },
        Priority::Soon,
        due,
    );
}

fn epilogue(world: &mut World, year: u32, life: &LifeScore, highlights: Vec<String>) {
    let due = world.now();
    world.request_narration(
        NarrationCard::Epilogue {
            year,
            parts: life.parts_u8(),
            highlights,
        },
        Priority::Soon,
        due,
    );
}

#[cfg(test)]
mod tests;
