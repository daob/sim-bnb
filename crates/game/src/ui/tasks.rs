//! Task board: open tasks in one column per worker. Drag a task onto a worker to assign
//! (and pin) it, or right-click it for the same choice. Each column says whether that
//! person can work right now, each card says who will do it or why it waits, and "Done
//! today" shows who did what and how well. Below: who usually does each kind of task, paid
//! help, menu tiers, chat time, services and stock (GDD "Operations: tasks, time and
//! energy").

use super::bookings::{room_name, short_date};
use super::common::{BAD, GOOD, WARN};
use super::labels;
use crate::driver::GameState;
use bevy_egui::egui;
use sim_core::domain::house::Tier;
use sim_core::domain::household::MemberRole;
use sim_core::domain::ops::{HelpKind, OpsCommand, OpsTuning, Task, TaskKind, TaskStatus, Worker};
use sim_core::ids::TaskId;
use sim_core::{Cents, PlayerCommand, Tick, World};
use sim_ops::workers::{Busy, busy_reason, can_do, candidates, role_of};

/// Form state: a note about the last drop, and the chat minutes being typed.
#[derive(Debug, Default)]
pub struct Form {
    note: Option<String>,
    chat: Option<u32>,
}

/// A column on the board.
struct Column {
    worker: Option<Worker>,
    name: String,
}

fn columns(w: &World) -> Vec<Column> {
    let mut cols = vec![Column {
        worker: None,
        name: "Not assigned".into(),
    }];
    for m in &w.household.members {
        if m.role == MemberRole::Child {
            continue;
        }
        let name = if m.role == MemberRole::Host {
            "You".to_string()
        } else {
            format!("{} ({})", m.name, labels::member_role(m.role))
        };
        cols.push(Column {
            worker: Some(Worker::Member(m.id)),
            name,
        });
    }
    for s in &w.ops.staff {
        cols.push(Column {
            worker: Some(Worker::Staff(s.id)),
            name: format!("{} ({})", s.name, labels::help(s.kind).to_lowercase()),
        });
    }
    if w.ops
        .tasks
        .values()
        .any(|t| t.is_open() && t.assigned == Some(Worker::Service))
    {
        cols.push(Column {
            worker: Some(Worker::Service),
            name: "Outside service".into(),
        });
    }
    cols
}

/// True if `worker` may do `task` (the GDD "Who can do it" column, from `sim-ops`).
pub fn allowed(w: &World, worker: Worker, task: &Task) -> bool {
    role_of(w, worker).is_some_and(|r| can_do(r, task.kind))
}

fn hhmm(t: Tick) -> String {
    format!("{:02}:{:02}", t.hour(), t.minute())
}

/// The board's short name for a worker ("You", "Sam (partner)", …).
fn name_of(cols: &[Column], worker: Worker) -> String {
    cols.iter()
        .find(|c| c.worker == Some(worker))
        .map_or_else(|| "someone who left".into(), |c| c.name.clone())
}

/// Why someone cannot work now, in words.
fn busy_text(why: Busy, t: &OpsTuning) -> String {
    match why {
        Busy::OffHours => format!(
            "off duty (works {:02}:00–{:02}:00)",
            t.work_hours.0, t.work_hours.1
        ),
        Busy::HostOff => "off today (day off, burnout or hours limit)".into(),
        Busy::AtJob => format!("at their job until {:02}:00", t.partner_job_hours.1),
        Busy::Unwilling => "unhappy: will not help (see Family)".into(),
        Busy::NoDeal => "no paid deal today (see Family)".into(),
        Busy::AtSchool => format!("at school until {:02}:00", t.teen_school_hours.1),
        Busy::NoShow => "did not show up today".into(),
        Busy::Unknown => "cannot do tasks".into(),
    }
}

/// What the card says about who does it: the worker on it, why the chosen person waits,
/// or whom the board will pick.
fn who_line(w: &World, t: &OpsTuning, task: &Task, cols: &[Column]) -> (String, egui::Color32) {
    let now = w.now();
    let at = now.max(task.earliest);
    let grey = egui::Color32::GRAY;
    match (task.status, task.assigned) {
        (TaskStatus::InProgress, Some(wk)) => (format!("{} is on it", name_of(cols, wk)), GOOD),
        (_, Some(wk)) if task.pinned => match busy_reason(w, t, wk, at, true) {
            Some(why) => (
                format!("Waits: {} is {}", name_of(cols, wk), busy_text(why, t)),
                WARN,
            ),
            None => (format!("{} will do it", name_of(cols, wk)), grey),
        },
        _ => {
            let pick = candidates(w, task.kind)
                .into_iter()
                .find(|&c| busy_reason(w, t, c, at, false).is_none());
            match pick {
                Some(c) => (format!("Auto: {}", name_of(cols, c)), grey),
                None => ("Nobody free to do this".into(), BAD),
            }
        }
    }
}

/// Draw the board.
pub fn show(ui: &mut egui::Ui, game: &GameState, form: &mut Form, cmds: &mut Vec<PlayerCommand>) {
    let w = game.engine.world();
    let tuning = &game.engine.tuning().ops;
    let mut open: Vec<&Task> = w.ops.tasks.values().filter(|t| t.is_open()).collect();
    open.sort_by_key(|t| (t.earliest, t.id));
    let cols = columns(w);
    let dragged =
        egui::DragAndDrop::payload::<TaskId>(ui.ctx()).and_then(|id| w.ops.tasks.get(&id));

    ui.horizontal(|ui| {
        ui.heading("Tasks");
        ui.weak(
            "Drag a task onto a person to assign it, or right-click it. \
             Drop it on \"Not assigned\" to let the game choose again.",
        );
    });
    if let Some(n) = &form.note {
        ui.colored_label(WARN, n);
    }
    let mut drop: Option<(TaskId, Option<Worker>)> = None;
    egui::ScrollArea::horizontal().show(ui, |ui| {
        ui.horizontal_top(|ui| {
            for col in &cols {
                let frame = egui::Frame::group(ui.style()).inner_margin(6.0);
                let (_, payload) = ui.dnd_drop_zone::<TaskId, ()>(frame, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(200.0);
                        ui.set_min_height(160.0);
                        ui.strong(&col.name);
                        column_status(ui, w, tuning, col.worker);
                        if let (Some(t), Some(wk)) = (dragged, col.worker) {
                            if allowed(w, wk, t) {
                                ui.colored_label(GOOD, "can do this");
                            } else {
                                ui.colored_label(BAD, "cannot do this");
                            }
                        }
                        for t in open.iter().filter(|t| t.assigned == col.worker) {
                            task_card(ui, w, tuning, t, &cols, &mut drop);
                        }
                    });
                });
                if let Some(id) = payload {
                    drop = Some((*id, col.worker));
                }
            }
        });
    });
    if let Some((id, target)) = drop
        && let Some(task) = w.ops.tasks.get(&id)
    {
        form.note = None;
        match target {
            None if task.pinned => cmds.push(PlayerCommand::Ops(OpsCommand::Unassign(id))),
            None => {}
            Some(worker) if task.assigned == Some(worker) && task.pinned => {}
            Some(worker) if allowed(w, worker, task) => {
                cmds.push(PlayerCommand::Ops(OpsCommand::Assign { task: id, worker }));
            }
            Some(worker) => {
                form.note = Some(format!(
                    "{} cannot do {}.",
                    name_of(&cols, worker),
                    labels::task(task.kind).to_lowercase()
                ));
            }
        }
    }
    if open.is_empty() {
        ui.weak("No open tasks.");
    }

    ui.add_space(8.0);
    egui::CollapsingHeader::new("Done today")
        .default_open(true)
        .show(ui, |ui| done_today(ui, w, &cols));
    egui::CollapsingHeader::new("Who usually does what")
        .default_open(true)
        .show(ui, |ui| usual_grid(ui, w, &cols, cmds));
    egui::CollapsingHeader::new("Help, menu and supplies")
        .default_open(true)
        .show(ui, |ui| {
            help_and_supplies(ui, w, &game.engine.tuning().ops, form, cmds)
        });
}

fn task_card(
    ui: &mut egui::Ui,
    w: &World,
    tuning: &OpsTuning,
    t: &Task,
    cols: &[Column],
    drop: &mut Option<(TaskId, Option<Worker>)>,
) {
    let now = w.now();
    let resp = ui
        .dnd_drag_source(egui::Id::new(("task", t.id.0)), t.id, |ui| {
            egui::Frame::new()
                .fill(ui.visuals().extreme_bg_color)
                .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
                .corner_radius(4.0)
                .inner_margin(4.0)
                .show(ui, |ui| {
                    ui.set_width(186.0);
                    ui.horizontal(|ui| {
                        ui.strong(labels::task(t.kind));
                        if t.pinned {
                            ui.weak("pinned");
                        }
                    });
                    let mut where_ = Vec::new();
                    if let Some(r) = t.room {
                        where_.push(room_name(w, r));
                    }
                    if let Some(g) = t
                        .booking
                        .and_then(|b| w.demand.bookings.get(&b))
                        .and_then(|b| w.demand.guests.get(&b.guest))
                    {
                        where_.push(g.first_name.clone());
                    }
                    if !where_.is_empty() {
                        ui.label(where_.join(" · "));
                    }
                    let day = if t.earliest.day() == now.day() {
                        String::new()
                    } else {
                        format!("{} ", short_date(w, t.earliest.day()))
                    };
                    let late = now > t.deadline;
                    ui.horizontal(|ui| {
                        ui.weak(format!(
                            "{day}{}–{} · {} min",
                            hhmm(t.earliest),
                            hhmm(t.deadline),
                            t.work_min
                        ));
                        if late {
                            ui.colored_label(BAD, "late");
                        }
                    });
                    let (who, colour) = who_line(w, tuning, t, cols);
                    ui.colored_label(colour, who);
                    if t.status == TaskStatus::InProgress && t.work_min > 0 {
                        let f = (t.done_min / f64::from(t.work_min)).clamp(0.0, 1.0);
                        ui.add(egui::ProgressBar::new(f as f32).desired_height(6.0));
                    }
                });
        })
        .response;
    resp.interact(egui::Sense::click()).context_menu(|ui| {
        ui.label("Assign to");
        for c in cols {
            let Some(wk) = c.worker else { continue };
            if ui
                .add_enabled(allowed(w, wk, t), egui::Button::new(&c.name))
                .clicked()
            {
                *drop = Some((t.id, Some(wk)));
                ui.close();
            }
        }
        if t.pinned && ui.button("Let the game choose").clicked() {
            *drop = Some((t.id, None));
            ui.close();
        }
    });
}

/// Under a column title: hours this week for the host, and whether this person can work now.
fn column_status(ui: &mut egui::Ui, w: &World, t: &OpsTuning, worker: Option<Worker>) {
    let Some(wk) = worker else {
        ui.weak("The game picks someone");
        return;
    };
    if wk == Worker::Service {
        return;
    }
    if role_of(w, wk) == Some(sim_ops::workers::Role::Host)
        && let Some(h) = &w.household.host
    {
        ui.weak(format!("{:.1} h worked this week", h.hours_week));
    }
    match busy_reason(w, t, wk, w.now(), true) {
        Some(why) => ui.colored_label(WARN, busy_text(why, t)),
        None => ui.colored_label(GOOD, "free now"),
    };
}

/// Tasks of today that are finished or missed: who did them and how well.
fn done_today(ui: &mut egui::Ui, w: &World, cols: &[Column]) {
    let today = w.today();
    let mut done: Vec<&Task> = w
        .ops
        .tasks
        .values()
        .filter(|t| !t.is_open() && t.earliest.day() == today)
        .collect();
    done.sort_by_key(|t| (t.earliest, t.id));
    if done.is_empty() {
        ui.weak("Nothing finished yet today.");
        return;
    }
    egui::Grid::new("done_today")
        .num_columns(3)
        .spacing([16.0, 2.0])
        .striped(true)
        .show(ui, |ui| {
            for t in done {
                ui.label(labels::task(t.kind));
                ui.label(
                    t.assigned
                        .map_or_else(|| "nobody".into(), |wk| name_of(cols, wk)),
                );
                match t.status {
                    TaskStatus::Done { quality, late } => {
                        let colour = if quality >= 7.0 {
                            GOOD
                        } else if quality >= 5.0 {
                            WARN
                        } else {
                            BAD
                        };
                        let late = if late { ", late" } else { "" };
                        ui.colored_label(colour, format!("quality {quality:.1}/10{late}"));
                    }
                    _ => {
                        ui.colored_label(BAD, "missed");
                    }
                }
                ui.end_row();
            }
        });
}

/// Kinds of task that someone besides the host can do, so a standing choice makes sense.
const SHARED_KINDS: [TaskKind; 8] = [
    TaskKind::Breakfast,
    TaskKind::BreakfastChat,
    TaskKind::CheckIn,
    TaskKind::Turnover,
    TaskKind::MidStayRefresh,
    TaskKind::Laundry,
    TaskKind::Shopping,
    TaskKind::HygieneClean,
];

/// One row per kind of task: who should get it first from now on.
fn usual_grid(ui: &mut egui::Ui, w: &World, cols: &[Column], cmds: &mut Vec<PlayerCommand>) {
    ui.weak(
        "Your choice gets the task first whenever they are free. If they are away, \
         the game gives it to someone else so guests are not let down.",
    );
    egui::Grid::new("usual_workers")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            for kind in SHARED_KINDS {
                let current = w.ops.usual.get(&kind).copied();
                ui.label(labels::task(kind));
                let shown = current.map_or_else(|| "Automatic".into(), |wk| name_of(cols, wk));
                egui::ComboBox::from_id_salt(("usual", labels::task(kind)))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(current.is_none(), "Automatic")
                            .clicked()
                            && current.is_some()
                        {
                            cmds.push(PlayerCommand::Ops(OpsCommand::SetUsual {
                                kind,
                                worker: None,
                            }));
                        }
                        for c in cols {
                            let Some(wk) = c.worker else { continue };
                            if !role_of(w, wk).is_some_and(|r| can_do(r, kind)) {
                                continue;
                            }
                            if ui.selectable_label(current == Some(wk), &c.name).clicked()
                                && current != Some(wk)
                            {
                                cmds.push(PlayerCommand::Ops(OpsCommand::SetUsual {
                                    kind,
                                    worker: Some(wk),
                                }));
                            }
                        }
                    });
                ui.end_row();
            }
        });
}

const TIERS: [Tier; 3] = [Tier::Basic, Tier::Good, Tier::Premium];

fn help_and_supplies(
    ui: &mut egui::Ui,
    w: &World,
    t: &OpsTuning,
    form: &mut Form,
    cmds: &mut Vec<PlayerCommand>,
) {
    let ops = &w.ops;
    egui::Grid::new("ops_settings")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            ui.label("Help");
            ui.vertical(|ui| {
                for s in &ops.staff {
                    ui.horizontal(|ui| {
                        ui.label(format!(
                            "{} ({}, skill {}, {:.0}% reliable)",
                            s.name,
                            labels::help(s.kind).to_lowercase(),
                            s.skill,
                            s.reliability * 100.0
                        ));
                        if ui.button("Let go").clicked() {
                            cmds.push(PlayerCommand::Ops(OpsCommand::Fire(s.id)));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    for (kind, unit) in [(HelpKind::Cleaner, "h"), (HelpKind::Innsitter, "day")] {
                        let Some(c) = ops.pool.iter().find(|s| s.kind == kind) else {
                            continue;
                        };
                        let hover = format!(
                            "{}: skill {}, {:.0}% reliable, {}/{unit}. {}",
                            c.name,
                            c.skill,
                            c.reliability * 100.0,
                            Cents(c.rate_cents),
                            match kind {
                                HelpKind::Cleaner => "Turnovers, refreshes, kitchen clean.",
                                HelpKind::Innsitter =>
                                    "Breakfast and check-in; counts as resident.",
                            }
                        );
                        if ui
                            .button(format!("Hire {}", labels::help(kind).to_lowercase()))
                            .on_hover_text(hover)
                            .clicked()
                        {
                            cmds.push(PlayerCommand::Ops(OpsCommand::Hire(kind)));
                        }
                    }
                });
            });
            ui.end_row();

            for (label, current, costs, per) in [
                (
                    "Breakfast menu",
                    ops.breakfast_tier,
                    t.breakfast_cost,
                    "guest",
                ),
                (
                    "Toiletries",
                    ops.toiletries_tier,
                    t.toiletries_cost,
                    "guest-night",
                ),
            ] {
                ui.label(label);
                ui.horizontal(|ui| {
                    for (i, tier) in TIERS.into_iter().enumerate() {
                        let cost = Cents(costs[i]);
                        if ui
                            .selectable_label(current == tier, labels::tier(tier))
                            .on_hover_text(format!("{cost} per {per}"))
                            .clicked()
                            && current != tier
                        {
                            cmds.push(PlayerCommand::Ops(if label == "Toiletries" {
                                OpsCommand::SetToiletriesTier(tier)
                            } else {
                                OpsCommand::SetBreakfastTier(tier)
                            }));
                        }
                    }
                });
                ui.end_row();
            }

            ui.label("Breakfast chat");
            ui.horizontal(|ui| {
                let chat = form.chat.get_or_insert(ops.chat_minutes);
                ui.add(
                    egui::DragValue::new(chat)
                        .range(0..=t.chat_max_min)
                        .suffix(" min per guest"),
                );
                if *chat != ops.chat_minutes
                    && ui
                        .button("Set")
                        .on_hover_text("More chat: better Host score, more of your time.")
                        .clicked()
                {
                    cmds.push(PlayerCommand::Ops(OpsCommand::SetChatMinutes(*chat)));
                }
            });
            ui.end_row();

            ui.label("Services");
            ui.horizontal(|ui| {
                let mut laundry = ops.laundry_service;
                if ui
                    .checkbox(&mut laundry, "Laundry service")
                    .on_hover_text(format!(
                        "{} per turnover instead of {} and your time",
                        Cents(t.laundry_service_cost),
                        Cents(t.laundry_diy_cost)
                    ))
                    .changed()
                {
                    cmds.push(PlayerCommand::Ops(OpsCommand::SetLaundryService(laundry)));
                }
                let mut grocery = ops.grocery_delivery;
                if ui
                    .checkbox(&mut grocery, "Grocery delivery")
                    .on_hover_text(format!(
                        "{} per delivery, no shopping trips",
                        Cents(t.delivery_fee)
                    ))
                    .changed()
                {
                    cmds.push(PlayerCommand::Ops(OpsCommand::SetGroceryDelivery(grocery)));
                }
            });
            ui.end_row();

            let s = &ops.stock;
            ui.label("Stock");
            ui.label(format!(
                "Linen {} clean, {} dirty · Breakfast {} portions (bought {} d ago) · Toiletries {}",
                s.linen_clean,
                s.linen_dirty,
                s.breakfast_portions,
                s.breakfast_age_days,
                s.toiletries
            ));
            ui.end_row();
        });
    if form.chat == Some(ops.chat_minutes) {
        form.chat = None;
    }
}
