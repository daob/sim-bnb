//! Family panel: household harmony, each member's needs, the host's energy, stress, hours
//! and skills, and family-time actions (GDD "Family and household", "Operations": Energy and
//! stress, Skills).

use super::bookings::short_date;
use super::common::{BAD, GOOD, WARN, buy_button, condition_color, meter};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::household::{
    FamilyTime, HostState, HouseholdCommand, HouseholdTuning, Member, MemberRole, Need, Skill,
};
use sim_core::time::Day;
use sim_core::{PlayerCommand, World};

/// Days ahead the family-time planner offers.
const PLAN_DAYS: u32 = 14;

/// Form state: the day being planned, quiet hours and the teen's pay being typed.
#[derive(Debug)]
pub struct Form {
    day_offset: u32,
    quiet: (u32, u32),
    teen_euros: u32,
}

impl Default for Form {
    fn default() -> Self {
        Form {
            day_offset: 0,
            quiet: (22, 8),
            teen_euros: 8,
        }
    }
}

/// What a kind of family time does, for the button's hover.
pub fn family_time_effect(t: &HouseholdTuning, kind: FamilyTime) -> String {
    let i = match kind {
        FamilyTime::Dinner => 0,
        FamilyTime::Day => 1,
        FamilyTime::Trip => 2,
        FamilyTime::Hobby => {
            return format!("Your stress −{:.0}.", t.stress_hobby);
        }
    };
    let (hours, attention) = t.family_time[i];
    let mut s = format!(
        "{hours:.0} h of your time. Attention +{attention:.0} for everyone, your stress −{:.0}.",
        t.stress_per_family_hour * hours
    );
    if kind == FamilyTime::Trip {
        s.push_str(" Needs a resident at home if guests stay.");
    }
    s
}

/// Draw the panel.
pub fn show(ui: &mut egui::Ui, game: &GameState, form: &mut Form, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let t = game.engine.tuning();
    let hh = &w.household;
    let harmony = hh.household_harmony();
    ui.horizontal(|ui| {
        ui.heading("Family");
        meter(
            ui,
            harmony / 100.0,
            format!("Household harmony {harmony:.0}"),
            condition_color(harmony),
        );
        if hh.crisis_days > 0 {
            ui.colored_label(
                BAD,
                format!(
                    "Crisis for {} days: the family closes the B&B at 14",
                    hh.crisis_days
                ),
            );
        }
    });
    ui.add_space(6.0);

    ui.columns(2, |cols| {
        if let Some(host) = &hh.host {
            host_section(&mut cols[0], game, host, cmds);
        }
        members(
            &mut cols[1],
            hh.members.iter().filter(|m| m.role != MemberRole::Host),
        );
    });

    ui.separator();
    planner(ui, w, &t.household, form, cmds);
    ui.separator();
    house_rules(ui, w, &t.household, form, cmds);
}

fn host_section(
    ui: &mut egui::Ui,
    game: &GameState,
    host: &HostState,
    cmds: &mut Vec<PlayerCommand>,
) {
    let w = game.engine.world();
    let t = game.engine.tuning();
    ui.strong("You");
    meter(
        ui,
        host.energy / 100.0,
        format!("Energy {:.0}", host.energy),
        condition_color(host.energy),
    );
    let stress_color = if host.stress >= 75.0 {
        BAD
    } else if host.stress >= 50.0 {
        WARN
    } else {
        GOOD
    };
    meter(
        ui,
        host.stress / 100.0,
        format!("Stress {:.0}", host.stress),
        stress_color,
    );
    let free = w
        .household
        .host_hours_free_week
        .map_or_else(|| "all your time".into(), |h| format!("{h:.0} h free"));
    ui.label(format!(
        "This week {:.1} h worked ({free}); this year {:.0} h",
        host.hours_week, host.hours_year
    ));
    if host.burned_out_on(w.today()) {
        if let Some(until) = host.burnout_until {
            ui.colored_label(BAD, format!("Burnout: out until {}", short_date(w, until)));
        }
    } else if host.high_stress_days > 0 {
        ui.colored_label(
            WARN,
            format!(
                "{} days of very high stress (burnout after {})",
                host.high_stress_days, t.household.burnout_threshold.1
            ),
        );
    }
    ui.add_space(4.0);
    let (cost, hours) = t.household.course;
    let limit = t.finance.overdraft_limit;
    egui::Grid::new("skills").num_columns(2).show(ui, |ui| {
        for s in [
            Skill::Cooking,
            Skill::Cleaning,
            Skill::Hospitality,
            Skill::Admin,
            Skill::Diy,
        ] {
            let lvl = host.skill(s);
            ui.label(format!("{} {}", labels::skill(s), "★".repeat(lvl as usize)));
            if lvl < 5 {
                let note = format!(
                    "Short course: level {} → {}, {hours:.0} hours",
                    lvl,
                    lvl + 1
                );
                if buy_button(ui, w, limit, "Course", cost, &note) {
                    cmds.push(PlayerCommand::Household(HouseholdCommand::TakeCourse(s)));
                }
            } else {
                ui.weak("max");
            }
            ui.end_row();
        }
    });
}

fn members<'a>(ui: &mut egui::Ui, members: impl Iterator<Item = &'a Member>) {
    for m in members {
        ui.horizontal(|ui| {
            ui.strong(&m.name);
            ui.weak(format!("{}, {}", labels::member_role(m.role), m.age));
            for tr in &m.traits {
                let (name, what) = labels::member_trait(*tr);
                ui.label(name).on_hover_text(what);
            }
        });
        meter(
            ui,
            m.harmony / 100.0,
            format!("Harmony {:.0}", m.harmony),
            condition_color(m.harmony),
        );
        egui::Grid::new(("needs", m.id.0))
            .num_columns(2)
            .show(ui, |ui| {
                for n in Need::ALL {
                    let v = m.needs.get(&n).copied().unwrap_or(70.0);
                    ui.label(labels::need(n));
                    ui.add(
                        egui::ProgressBar::new((v / 100.0).clamp(0.0, 1.0) as f32)
                            .desired_width(160.0)
                            .fill(condition_color(v))
                            .text(format!("{v:.0}")),
                    );
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
    }
}

fn day_label(w: &World, offset: u32, day: Day) -> String {
    match offset {
        0 => format!("Today ({})", short_date(w, day)),
        1 => format!("Tomorrow ({})", short_date(w, day)),
        _ => short_date(w, day),
    }
}

fn planner(
    ui: &mut egui::Ui,
    w: &World,
    t: &HouseholdTuning,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
) {
    let today = w.today();
    let day = today.plus(form.day_offset);
    ui.strong("Family time");
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("plan_day")
            .selected_text(day_label(w, form.day_offset, day))
            .show_ui(ui, |ui| {
                for o in 0..PLAN_DAYS {
                    let label = day_label(w, o, today.plus(o));
                    ui.selectable_value(&mut form.day_offset, o, label);
                }
            });
        let guests = w.demand.guests_on(day);
        for kind in [
            FamilyTime::Dinner,
            FamilyTime::Day,
            FamilyTime::Trip,
            FamilyTime::Hobby,
        ] {
            let effect = family_time_effect(t, kind);
            let blocked = kind == FamilyTime::Trip && guests > 0;
            let resp = ui
                .add_enabled(!blocked, egui::Button::new(labels::family_time(kind)))
                .on_hover_text(&effect)
                .on_disabled_hover_text(format!(
                    "{guests} guests stay that night: someone has to be home. {effect}"
                ));
            if resp.clicked() {
                cmds.push(PlayerCommand::Household(HouseholdCommand::PlanFamilyTime {
                    kind,
                    day,
                }));
            }
        }
        if ui
            .button("Day off")
            .on_hover_text(format!(
                "No B&B tasks for you that day. Stress −{:.0}.",
                t.stress_day_off
            ))
            .clicked()
        {
            cmds.push(PlayerCommand::Household(HouseholdCommand::TakeDayOff(day)));
        }
    });
    let mut planned: Vec<String> = w
        .household
        .planned
        .iter()
        .filter(|(d, _)| *d >= today)
        .map(|(d, k)| format!("{} {}", labels::family_time(*k), short_date(w, *d)))
        .collect();
    planned.extend(
        w.household
            .days_off
            .range(today..)
            .map(|d| format!("Day off {}", short_date(w, *d))),
    );
    if planned.is_empty() {
        ui.weak("Nothing planned.");
    } else {
        ui.label(format!("Planned: {}", planned.join(" · ")));
    }
}

fn house_rules(
    ui: &mut egui::Ui,
    w: &World,
    t: &HouseholdTuning,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
) {
    let hh = &w.household;
    ui.horizontal(|ui| {
        ui.strong("Quiet hours");
        match hh.quiet_hours {
            Some((a, b)) => {
                ui.label(format!("{a:02}:00–{b:02}:00"));
                if ui.button("Clear").clicked() {
                    cmds.push(PlayerCommand::Household(HouseholdCommand::SetQuietHours(
                        None,
                    )));
                }
            }
            None => {
                ui.weak("none");
            }
        }
        ui.add(
            egui::DragValue::new(&mut form.quiet.0)
                .range(0..=23)
                .suffix(":00"),
        );
        ui.label("to");
        ui.add(
            egui::DragValue::new(&mut form.quiet.1)
                .range(0..=23)
                .suffix(":00"),
        );
        if ui
            .button("Set")
            .on_hover_text("Less Privacy lost to guests; some guests mind the rule.")
            .clicked()
        {
            cmds.push(PlayerCommand::Household(HouseholdCommand::SetQuietHours(
                Some(form.quiet),
            )));
        }
    });
    if hh.members.iter().any(|m| m.role == MemberRole::Teen) {
        ui.horizontal(|ui| {
            ui.strong("Teen deal");
            match hh.teen_deal_cents {
                Some(c) => ui.label(format!("{} per turnover", sim_core::Cents(c))),
                None => ui.weak("none"),
            };
            ui.add(
                egui::DragValue::new(&mut form.teen_euros)
                    .range(1..=50)
                    .prefix("€")
                    .suffix(" per turnover"),
            );
            let fair = t.teen_fair_pay;
            if ui
                .button("Agree")
                .on_hover_text(format!(
                    "The teen does turnovers and laundry for pay. {fair} or more feels fair \
                     (Pride up)."
                ))
                .clicked()
            {
                cmds.push(PlayerCommand::Household(HouseholdCommand::SetTeenDeal(
                    Some(i64::from(form.teen_euros) * 100),
                )));
            }
            if hh.teen_deal_cents.is_some() && ui.button("End deal").clicked() {
                cmds.push(PlayerCommand::Household(HouseholdCommand::SetTeenDeal(
                    None,
                )));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_time_hover_uses_gdd_numbers() {
        let t = HouseholdTuning::default();
        assert!(family_time_effect(&t, FamilyTime::Day).contains("Attention +10"));
        assert!(family_time_effect(&t, FamilyTime::Hobby).contains("stress −8"));
        assert!(family_time_effect(&t, FamilyTime::Trip).contains("resident"));
    }
}
