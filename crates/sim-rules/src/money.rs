//! Money flows: nightly stay revenue, channel fees, tourist tax collection, utilities,
//! cancellation and no-show payouts, monthly household and business bills, the overdraft
//! and bank loans. GDD: "Economy" (Money flows, Default cost table, Cash and failure),
//! "Demand and booking model" (Channels, Cancellation policy), "Progression" (Opening
//! choice).

use sim_core::domain::finance::Loan;
use sim_core::domain::guests::{Booking, BookingStatus, CancellationPolicy, Channel};
use sim_core::domain::house::RoomRole;
use sim_core::domain::household::{MemberRole, OpeningChoice};
use sim_core::domain::rules::RulesEvent;
use sim_core::time::days_in_month;
use sim_core::{Account, Cents, CommandOutcome, Ctx, Day, SimEventKind, World};
use std::collections::BTreeSet;

/// `amount × num / den`, rounded half away from zero, exact in integers.
pub fn ratio(amount: Cents, num: i64, den: i64) -> Cents {
    if den == 0 {
        return Cents::ZERO;
    }
    let n = amount.0 as i128 * num as i128;
    let d = den as i128;
    let q = n / d;
    let r = n % d;
    let adj = if r.abs() * 2 >= d.abs() {
        n.signum() * d.signum()
    } else {
        0
    };
    Cents((q + adj) as i64)
}

/// Ledger account that a channel's host fee is posted to.
pub fn fee_account(channel: Channel) -> Account {
    match channel {
        Channel::PlatformA | Channel::PlatformB => Account::PlatformFees,
        Channel::OwnWebsite | Channel::HostNetwork => Account::PaymentFees,
    }
}

/// Host fee in basis points for a channel (0 if the channel is not in tuning).
fn fee_bp(ctx: &Ctx, channel: Channel) -> i64 {
    ctx.tuning
        .demand
        .channels
        .iter()
        .find(|c| c.channel == channel)
        .map_or(0, |c| c.fee_bp)
}

/// Post the channel fee on `value` paid through `channel` (nothing for a 0% channel).
fn post_fee(world: &mut World, ctx: &Ctx, channel: Channel, value: Cents, memo: &str) {
    let fee = value.mul_bp(fee_bp(ctx, channel));
    if fee != Cents::ZERO {
        world.post(fee_account(channel), -fee, memo);
    }
}

/// True if `month` falls in the wrapping (first, last) month window.
pub fn in_month_window(month: u32, (first, last): (u32, u32)) -> bool {
    if first <= last {
        (first..=last).contains(&month)
    } else {
        month >= first || month <= last
    }
}

/// Nightly stay flows for `day` (GDD "Money flows"): for each checked-in booking that covers
/// the night, room revenue at `Booking::price_on`, extras on the last night, the channel fee,
/// tourist tax collected (a liability), and utilities once per occupied room.
pub fn post_nightly(world: &mut World, ctx: &Ctx, day: Day) {
    let tonight: Vec<Booking> = world
        .demand
        .bookings
        .values()
        .filter(|b| b.status == BookingStatus::CheckedIn && b.covers_night(day))
        .cloned()
        .collect();
    let mut rooms = BTreeSet::new();
    for b in &tonight {
        let memo = format!("booking {} night", b.id.0);
        let mut value = Cents::ZERO;
        if let Some(price) = b.price_on(day) {
            world.post(Account::RoomRevenue, price, memo.as_str());
            value += price;
        }
        if day.plus(1) == b.departure() && b.extras != Cents::ZERO {
            world.post(Account::Extras, b.extras, memo.as_str());
            value += b.extras;
        }
        post_fee(world, ctx, b.channel, value, &memo);
        let tax = Cents(world.rules.tourist_tax_cents) * b.party as i64;
        if tax != Cents::ZERO {
            world.post(Account::TouristTaxCollected, tax, memo.as_str());
            world.rules.tourist_tax_due += tax;
        }
        rooms.insert(b.room);
    }
    let month = world.clock.date_of(day).month;
    let f = &ctx.tuning.finance;
    let util = if in_month_window(month, f.utilities_winter) {
        f.utilities_night.1
    } else {
        f.utilities_night.0
    };
    for room in rooms {
        world.post(Account::Utilities, -util, format!("room {} night", room.0));
    }
}

/// Share of the booking value a late cancellation pays the host, in basis points, from the
/// policy table `DemandTuning::policies` indexed by `CancellationPolicy::index` (0 if the
/// table has no row for the policy or the share is not finite).
fn late_payout_bp(ctx: &Ctx, policy: CancellationPolicy) -> i64 {
    ctx.tuning
        .demand
        .policies
        .get(policy.index())
        .map(|p| p.3)
        .filter(|s| s.is_finite())
        .map_or(0, |s| (s.clamp(0.0, 1.0) * 10_000.0).round() as i64)
}

/// Settle bookings that left by a side exit since the last call: a late cancellation pays
/// the policy's share of the room total; a no-show pays the first night when a card is on
/// file. Each booking is settled once.
pub fn settle_exits(world: &mut World, ctx: &Ctx) {
    let mut payouts = Vec::new();
    for b in world.demand.bookings.values() {
        if world.rules.exits_settled.contains(&b.id) {
            continue;
        }
        let pay = match b.status {
            BookingStatus::Cancelled { late: true } => {
                b.total().mul_bp(late_payout_bp(ctx, b.policy))
            }
            BookingStatus::Cancelled { late: false } | BookingStatus::HostCancelled => Cents::ZERO,
            BookingStatus::NoShow if world.demand.card_on_file => {
                b.prices.first().copied().unwrap_or(Cents::ZERO)
            }
            BookingStatus::NoShow => Cents::ZERO,
            BookingStatus::Confirmed | BookingStatus::CheckedIn | BookingStatus::CheckedOut => {
                continue;
            }
        };
        payouts.push((b.id, b.channel, pay));
    }
    for (id, channel, pay) in payouts {
        world.rules.exits_settled.insert(id);
        if pay != Cents::ZERO {
            let memo = format!("booking {} payout", id.0);
            world.post(Account::RoomRevenue, pay, memo.as_str());
            post_fee(world, ctx, channel, pay, &memo);
        }
    }
}

/// Month-end bills and income (GDD "Economy", "Opening choice"): partner income, household
/// costs, the host's part-time income, fixed business costs once a guest room exists, the
/// channel manager, overdraft interest and loan repayments.
pub fn post_month_end(world: &mut World, ctx: &Ctx) {
    let f = &ctx.tuning.finance;
    let h = &ctx.tuning.household;
    let opening = world.household.opening;
    if world
        .household
        .members
        .iter()
        .any(|m| m.role == MemberRole::Partner)
    {
        let mut partner = Cents(h.partner_income_month);
        if opening == Some(OpeningChoice::PartnerPartTime) {
            partner -= partner.mul_bp(f.partner_part_time_cut_bp);
        }
        world.post(Account::PartnerIncome, partner, "partner salary");
    }
    if opening == Some(OpeningChoice::PartTimeJob) {
        world.post(Account::HostIncome, f.host_part_time_month, "part-time job");
    }
    world.post(
        Account::HouseholdCosts,
        -Cents(h.household_costs_month),
        "mortgage and household",
    );
    if world.house.rooms.iter().any(|r| r.role == RoomRole::Guest) {
        world.post(
            Account::Fixed,
            -f.fixed_month,
            "insurance, software, licences",
        );
    }
    if world.demand.channel_manager {
        world.post(Account::Fixed, -f.channel_manager_month, "channel manager");
    }
    post_overdraft_interest(world, ctx);
    repay_loans(world, ctx);
}

/// Daily overdraft bookkeeping, after the day's lines: count days overdrawn, accrue the
/// interest basis, and call a bank meeting below the limit or after too many days.
pub fn track_overdraft(world: &mut World, ctx: &mut Ctx, day: Day) {
    let f = &ctx.tuning.finance;
    let cash = world.cash();
    let fin = &mut world.finance;
    if cash < Cents::ZERO {
        fin.overdrawn_days += 1;
        fin.overdraft_cent_days += -cash.0;
    } else {
        fin.overdrawn_days = 0;
    }
    let trouble = cash < f.overdraft_limit || fin.overdrawn_days >= f.bank_meeting_days;
    let cooled = fin
        .bank_meetings
        .last()
        .is_none_or(|d| d.days_until(day) >= f.bank_meeting_cooldown_days as i64);
    if trouble && cooled {
        fin.bank_meetings.push(day);
        ctx.emit(SimEventKind::Rules(RulesEvent::BankMeeting));
    }
}

/// Post this month's overdraft interest (rate per month × average overdrawn amount).
fn post_overdraft_interest(world: &mut World, ctx: &Ctx) {
    let date = world.date();
    let cent_days = std::mem::take(&mut world.finance.overdraft_cent_days);
    let days = days_in_month(date.year, date.month) as i64;
    let interest = ratio(
        Cents(cent_days),
        ctx.tuning.finance.overdraft_rate_bp_month,
        10_000 * days,
    );
    if interest != Cents::ZERO {
        world.post(Account::Interest, -interest, "overdraft interest");
    }
}

/// Monthly interest and principal on each loan taken before today; paid-off loans go.
fn repay_loans(world: &mut World, _ctx: &Ctx) {
    let today = world.today();
    let mut lines = Vec::new();
    for loan in world.finance.loans.iter_mut().filter(|l| l.since < today) {
        let interest = ratio(loan.principal, loan.rate_bp, 10_000 * 12);
        let part = loan.monthly.min(loan.principal);
        loan.principal -= part;
        lines.push((interest, part));
    }
    world.finance.loans.retain(|l| l.principal > Cents::ZERO);
    for (interest, part) in lines {
        if interest != Cents::ZERO {
            world.post(Account::Interest, -interest, "loan interest");
        }
        world.post(Account::Loan, -part, "loan repayment");
    }
}

/// `RulesCommand::TakeLoan`: borrow `amount` at the tuned rate, repaid in equal monthly
/// parts over the tuned term. Refused for a non-positive amount or above the loan limit.
pub fn take_loan(world: &mut World, ctx: &Ctx, amount: Cents) -> CommandOutcome {
    let f = &ctx.tuning.finance;
    if amount <= Cents::ZERO {
        return CommandOutcome::Rejected("loan_amount_invalid".into());
    }
    if world.finance.debt() + amount > f.loan_max {
        return CommandOutcome::Rejected("loan_limit".into());
    }
    let months = f.loan_months.max(1) as i64;
    let monthly = Cents((amount.0 + months - 1) / months);
    world.finance.loans.push(Loan {
        principal: amount,
        rate_bp: f.loan_rate_bp,
        monthly,
        since: world.today(),
    });
    world.post(Account::Loan, amount, "bank loan");
    CommandOutcome::Applied
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::Tuning;

    #[test]
    fn ratio_rounds_half_away() {
        assert_eq!(ratio(Cents(5), 1, 2), Cents(3));
        assert_eq!(ratio(Cents(-5), 1, 2), Cents(-3));
        assert_eq!(ratio(Cents(121), 21, 121), Cents(21));
        assert_eq!(ratio(Cents(7), 1, 0), Cents::ZERO);
    }

    #[test]
    fn winter_window_wraps() {
        let w = (11, 3);
        assert!(in_month_window(1, w) && in_month_window(11, w) && in_month_window(3, w));
        assert!(!in_month_window(4, w) && !in_month_window(10, w));
        assert!(in_month_window(5, (4, 9)) && !in_month_window(10, (4, 9)));
    }

    #[test]
    fn nightly_posts_per_night_price_fee_tax_and_utilities() {
        let t = Tuning::default();
        let mut w = world(&t);
        // Arrive Thursday 7 Jan 2027 (day 6), 2 nights: Thu €105, Fri €125, €10 extras.
        let id = add_booking(
            &mut w,
            Day(6),
            vec![Cents::euros(105), Cents::euros(125)],
            2,
            Channel::PlatformA,
        );
        w.demand.bookings.get_mut(&id).unwrap().extras = Cents::euros(10);
        let mut ev = Vec::new();
        let ctx = Ctx::new(&t, Day(6).start(), &mut ev);
        w.clock.now = Day(6).start();
        post_nightly(&mut w, &ctx, Day(6));
        assert_eq!(sum(&w, Account::RoomRevenue), Cents::euros(105));
        assert_eq!(sum(&w, Account::Extras), Cents::ZERO);
        assert_eq!(sum(&w, Account::PlatformFees), Cents(-1575));
        assert_eq!(sum(&w, Account::TouristTaxCollected), Cents(678));
        assert_eq!(sum(&w, Account::Utilities), Cents::euros(-6)); // January: winter
        w.clock.now = Day(7).start();
        post_nightly(&mut w, &ctx, Day(7));
        assert_eq!(sum(&w, Account::RoomRevenue), Cents::euros(230));
        assert_eq!(sum(&w, Account::Extras), Cents::euros(10));
        assert_eq!(sum(&w, Account::PlatformFees), Cents(-1575 - 2025));
        assert_eq!(w.rules.tourist_tax_due, Cents(1356));
        // Departure morning: no night left.
        post_nightly(&mut w, &ctx, Day(8));
        assert_eq!(sum(&w, Account::RoomRevenue), Cents::euros(230));
    }

    #[test]
    fn only_checked_in_bookings_pay_and_summer_utilities() {
        let t = Tuning::default();
        let mut w = world(&t);
        let d = Day(180); // 30 June 2027
        let id = add_booking(&mut w, d, vec![Cents::euros(100)], 1, Channel::OwnWebsite);
        w.demand.bookings.get_mut(&id).unwrap().status = BookingStatus::Confirmed;
        let mut ev = Vec::new();
        let ctx = Ctx::new(&t, d.start(), &mut ev);
        w.clock.now = d.start();
        post_nightly(&mut w, &ctx, d);
        assert_eq!(w.finance.ledger.entries().len(), 0);
        w.demand.bookings.get_mut(&id).unwrap().status = BookingStatus::CheckedIn;
        post_nightly(&mut w, &ctx, d);
        assert_eq!(sum(&w, Account::PaymentFees), Cents(-250));
        assert_eq!(sum(&w, Account::Utilities), Cents::euros(-4));
    }

    #[test]
    fn late_cancel_and_no_show_payouts() {
        let t = Tuning::default();
        let mut w = world(&t);
        let p = vec![Cents::euros(100), Cents::euros(100)];
        let flex = add_booking(&mut w, Day(30), p.clone(), 2, Channel::HostNetwork);
        let moderate = add_booking(&mut w, Day(30), p.clone(), 2, Channel::HostNetwork);
        let strict = add_booking(&mut w, Day(30), p.clone(), 2, Channel::HostNetwork);
        let early = add_booking(&mut w, Day(30), p.clone(), 2, Channel::HostNetwork);
        let noshow = add_booking(&mut w, Day(30), p, 2, Channel::PlatformA);
        let set = |w: &mut World, id, pol, st| {
            let b = w.demand.bookings.get_mut(&id).unwrap();
            b.policy = pol;
            b.status = st;
        };
        let late = BookingStatus::Cancelled { late: true };
        set(&mut w, flex, CancellationPolicy::Flexible, late);
        set(&mut w, moderate, CancellationPolicy::Moderate, late);
        set(&mut w, strict, CancellationPolicy::Strict, late);
        set(
            &mut w,
            early,
            CancellationPolicy::Strict,
            BookingStatus::Cancelled { late: false },
        );
        set(
            &mut w,
            noshow,
            CancellationPolicy::Moderate,
            BookingStatus::NoShow,
        );
        w.demand.card_on_file = true;
        let mut ev = Vec::new();
        let ctx = Ctx::new(&t, Day(29).start(), &mut ev);
        settle_exits(&mut w, &ctx);
        // 0% + 50% of €200 + 100% of €200 + first night €100.
        assert_eq!(sum(&w, Account::RoomRevenue), Cents::euros(400));
        assert_eq!(sum(&w, Account::PlatformFees), Cents::euros(-15));
        assert_eq!(w.rules.exits_settled.len(), 5);
        settle_exits(&mut w, &ctx);
        assert_eq!(sum(&w, Account::RoomRevenue), Cents::euros(400));
    }

    #[test]
    fn month_end_flows_follow_opening_choice() {
        let t = Tuning::default();
        let cases = [
            (None, 310_000, 0),
            (Some(OpeningChoice::QuitJob), 310_000, 0),
            (Some(OpeningChoice::PartTimeJob), 310_000, 140_000),
            (Some(OpeningChoice::PartnerPartTime), 186_000, 0),
        ];
        for (opening, partner, host) in cases {
            let mut w = world(&t);
            w.household.opening = opening;
            w.clock.now = Day(30).start();
            let mut ev = Vec::new();
            let ctx = Ctx::new(&t, w.now(), &mut ev);
            post_month_end(&mut w, &ctx);
            assert_eq!(sum(&w, Account::PartnerIncome), Cents(partner));
            assert_eq!(sum(&w, Account::HostIncome), Cents(host));
            assert_eq!(sum(&w, Account::HouseholdCosts), Cents(-265_000));
            assert_eq!(sum(&w, Account::Fixed), Cents::ZERO, "no guest room yet");
        }
    }

    #[test]
    fn fixed_costs_need_a_guest_room_and_channel_manager_costs_extra() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.house.rooms[0].role = RoomRole::Guest;
        w.demand.channel_manager = true;
        w.clock.now = Day(30).start();
        let mut ev = Vec::new();
        let ctx = Ctx::new(&t, w.now(), &mut ev);
        post_month_end(&mut w, &ctx);
        assert_eq!(sum(&w, Account::Fixed), Cents::euros(-95));
    }

    #[test]
    fn overdraft_interest_is_one_percent_of_the_average_overdraft() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.finance.ledger = sim_core::Ledger::new(Cents::euros(-1000));
        let mut ev = Vec::new();
        for d in 0..31 {
            w.clock.now = Day(d).start();
            let mut ctx = Ctx::new(&t, w.now(), &mut ev);
            track_overdraft(&mut w, &mut ctx, Day(d));
        }
        assert_eq!(w.finance.overdrawn_days, 31);
        let ctx = Ctx::new(&t, w.now(), &mut ev);
        post_overdraft_interest(&mut w, &ctx);
        assert_eq!(sum(&w, Account::Interest), Cents::euros(-10));
        assert_eq!(w.finance.overdraft_cent_days, 0);
        assert!(ev.is_empty(), "−€1,000 for 31 days is no bank meeting yet");
    }

    #[test]
    fn bank_meeting_below_limit_or_after_sixty_days() {
        let t = Tuning::default();
        let mut w = world(&t);
        w.finance.ledger = sim_core::Ledger::new(Cents::euros(-2501));
        let mut ev = Vec::new();
        for d in 0..40 {
            let mut ctx = Ctx::new(&t, Day(d).start(), &mut ev);
            track_overdraft(&mut w, &mut ctx, Day(d));
        }
        assert_eq!(w.finance.bank_meetings, vec![Day(0), Day(30)]);

        let mut w = world(&t);
        w.finance.ledger = sim_core::Ledger::new(Cents::euros(-100));
        let mut ev = Vec::new();
        for d in 0..60 {
            let mut ctx = Ctx::new(&t, Day(d).start(), &mut ev);
            track_overdraft(&mut w, &mut ctx, Day(d));
        }
        assert_eq!(w.finance.bank_meetings, vec![Day(59)]);
        assert_eq!(ev.len(), 1);
        // Back in the black resets the count.
        w.post(Account::Other, Cents::euros(200), "x");
        let mut ctx = Ctx::new(&t, Day(60).start(), &mut ev);
        track_overdraft(&mut w, &mut ctx, Day(60));
        assert_eq!(w.finance.overdrawn_days, 0);
    }

    #[test]
    fn loans_are_limited_and_repaid_monthly_with_interest() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let ctx = Ctx::new(&t, Day(0).start(), &mut ev);
        assert_eq!(
            take_loan(&mut w, &ctx, Cents::ZERO),
            CommandOutcome::Rejected("loan_amount_invalid".into())
        );
        assert_eq!(
            take_loan(&mut w, &ctx, Cents::euros(25_001)),
            CommandOutcome::Rejected("loan_limit".into())
        );
        assert_eq!(
            take_loan(&mut w, &ctx, Cents::euros(6000)),
            CommandOutcome::Applied
        );
        assert_eq!(w.cash(), Cents::euros(15_000));
        // First month end: 7%/12 of €6,000 = €35 interest, €100 principal.
        w.clock.now = Day(30).start();
        repay_loans(&mut w, &ctx);
        assert_eq!(sum(&w, Account::Interest), Cents::euros(-35));
        assert_eq!(sum(&w, Account::Loan), Cents::euros(5900));
        for m in 1..60 {
            w.clock.now = Day(30 + m).start();
            repay_loans(&mut w, &ctx);
        }
        assert!(w.finance.loans.is_empty());
        assert_eq!(sum(&w, Account::Loan), Cents::ZERO);
    }
}
