//! The regional policy track: hidden tourism pressure rises each year; past each card's
//! threshold the card is announced and takes effect one season later.
//! GDD: "Rules and regulation" (Regional policy track).

use sim_core::domain::rules::{PolicyCard, PolicyNotice, RulesEvent};
use sim_core::{Ctx, Day, SimEventKind, World};

/// Year end: raise tourism pressure and announce every card whose threshold it reached.
pub fn year_end(world: &mut World, ctx: &mut Ctx, today: Day) {
    let r = &ctx.tuning.rules.regulation;
    let rules = &mut world.rules;
    if r.pressure_per_year.is_finite() {
        rules.tourism_pressure += r.pressure_per_year;
    }
    for &(threshold, card) in &r.policy_cards {
        let announced = rules.policies.iter().any(|p| p.card == card);
        if !announced && rules.tourism_pressure >= threshold {
            rules.policies.push(PolicyNotice {
                card,
                announced: today,
                effective: today.plus(r.policy_notice_days),
                applied: false,
            });
            ctx.emit(SimEventKind::Rules(RulesEvent::PolicyAnnounced(
                card.key().into(),
            )));
        }
    }
    rules.paid_nights_ytd = 0;
}

/// Day end: cards that take effect today apply their one-time effect.
pub fn daily(world: &mut World, ctx: &mut Ctx, today: Day) {
    let rules = &mut world.rules;
    let mut keys = Vec::new();
    for p in rules.policies.iter_mut() {
        if p.applied || p.effective > today {
            continue;
        }
        p.applied = true;
        if let PolicyCard::TouristTaxRise(cents) = p.card {
            rules.tourist_tax_cents += cents;
        }
        keys.push(p.card.key());
    }
    for k in keys {
        ctx.emit(SimEventKind::Rules(RulesEvent::PolicyInEffect(k.into())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;
    use sim_core::Tuning;

    #[test]
    fn cards_are_announced_a_season_ahead_and_then_apply() {
        let t = Tuning::default();
        let mut w = world(&t);
        let mut ev = Vec::new();
        let mut ctx = Ctx::new(&t, w.now(), &mut ev);
        year_end(&mut w, &mut ctx, Day(364));
        assert!(w.rules.policies.is_empty(), "pressure 1 < 2");
        year_end(&mut w, &mut ctx, Day(729));
        assert_eq!(w.rules.policies.len(), 1);
        assert_eq!(w.rules.policies[0].effective, Day(820));
        daily(&mut w, &mut ctx, Day(819));
        assert_eq!(w.rules.tourist_tax_cents, 339);
        daily(&mut w, &mut ctx, Day(820));
        daily(&mut w, &mut ctx, Day(821));
        assert_eq!(w.rules.tourist_tax_cents, 389, "applied once");
        year_end(&mut w, &mut ctx, Day(1094));
        year_end(&mut w, &mut ctx, Day(1459));
        assert_eq!(w.rules.night_cap(Day(1459)), None);
        assert_eq!(w.rules.night_cap(Day(1550)), Some(60));
        let announced = ev
            .iter()
            .filter(|e| matches!(e.kind, SimEventKind::Rules(RulesEvent::PolicyAnnounced(_))))
            .count();
        assert_eq!(announced, 3);
    }
}
