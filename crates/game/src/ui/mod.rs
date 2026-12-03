//! egui panels. One module per panel; each exposes `fn show(..)`.
//!
//! Management panels (UI-1) never touch the `World`: they read a `&GameState` and push
//! [`PlayerCommand`]s into a list, which [`draw`] submits through [`GameState::submit`]
//! after the frame's widgets are laid out. The outcome of the last command is shown in a
//! status line.
//!
//! Panels that show narrated text (cards, reviews) also return the ids of texts that were on
//! screen; [`draw`] marks them seen in the narrator, so a late model text never replaces
//! words the player has already read.

mod bookings;
mod cards;
mod common;
mod explain;
mod family;
mod feed;
mod house;
mod labels;
mod messages;
mod money;
mod new_game;
mod permits;
mod pricing;
mod reviews;
mod saves;
mod tasks;
mod top_bar;

use crate::driver::GameState;
use crate::house_view::{self, HouseView};
use crate::persist::Persist;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, egui};
use sim_core::PlayerCommand;
use sim_core::ids::NarrationId;

/// Management tabs in the central panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    /// Booking requests and upcoming stays.
    #[default]
    Inbox,
    /// Guests' pre-arrival messages and replies.
    Messages,
    /// Task board and help.
    Tasks,
    /// Reviews and rating.
    Reviews,
    /// Family needs and family time.
    Family,
    /// Prices, calendar, channels, policy.
    Pricing,
    /// Rooms, furnishing, upgrades, systems.
    House,
    /// Cash, this month's lines, KOR.
    Money,
    /// Registration number, permit, compliance items, neighbours.
    Permits,
}

/// UI-only state kept between frames (form fields, selected tab). Never saved.
#[derive(Default)]
pub struct UiState {
    started: bool,
    tab: Tab,
    new_game: new_game::Form,
    bookings: bookings::Form,
    pricing: pricing::Form,
    house: house::Form,
    cards: cards::Form,
    family: family::Form,
    tasks: tasks::Form,
    status: Option<common::Status>,
}

/// Draw all panels.
pub fn draw(
    mut contexts: EguiContexts,
    mut game: ResMut<GameState>,
    mut persist: ResMut<Persist>,
    mut state: Local<UiState>,
    mut view: ResMut<HouseView>,
) -> Result {
    let ctx = contexts.ctx_mut()?;
    let mut root = egui::Ui::new(
        ctx.clone(),
        "simbnb_root".into(),
        egui::UiBuilder::new()
            .layer_id(egui::LayerId::background())
            .max_rect(ctx.viewport_rect()),
    );
    let state = &mut *state;
    if persist.take_loaded() {
        state.started = true;
    }

    if !state.started {
        view.hide();
        let mut start = None;
        egui::CentralPanel::default().show(&mut root, |ui| {
            ui.horizontal(|ui| saves::menu(ui, &mut game, &mut persist, false));
            start = new_game::show(ui, &mut state.new_game);
        });
        if let Some(setup) = start {
            new_game::start(&mut game, &setup);
            state.started = true;
        }
        return Ok(());
    }

    egui::Panel::top("top_bar").show(&mut root, |ui| {
        ui.horizontal(|ui| {
            saves::menu(ui, &mut game, &mut persist, true);
            top_bar::show(ui, &mut game);
        })
    });
    egui::Panel::right("feed")
        .default_size(280.0)
        .show(&mut root, |ui| feed::show(ui, &game));

    // A new booking request: show the inbox (the driver may also have paused).
    if std::mem::take(&mut game.new_request) && game.pause_on_request {
        state.tab = Tab::Inbox;
    }

    let mut cmds: Vec<PlayerCommand> = Vec::new();
    let mut seen: Vec<NarrationId> = Vec::new();
    // Management tabs on the left; the house view (UI-3) takes the space in the middle.
    let full = ctx.viewport_rect().width();
    let manage = egui::Panel::left("manage")
        .default_size((full * 0.42).max(420.0))
        .max_size(full * 0.55);
    manage.show(&mut root, |ui| {
        cards::banner(ui, &game, &mut state.cards);
        ui.horizontal(|ui| {
            for (label, tab) in [
                ("Inbox", Tab::Inbox),
                ("Messages", Tab::Messages),
                ("Tasks", Tab::Tasks),
                ("Reviews", Tab::Reviews),
                ("Family", Tab::Family),
                ("Prices & calendar", Tab::Pricing),
                ("House", Tab::House),
                ("Money", Tab::Money),
                ("Permits", Tab::Permits),
            ] {
                let n = tab_count(&game, tab);
                let label = if n > 0 {
                    format!("{label} ({n})")
                } else {
                    label.to_string()
                };
                ui.selectable_value(&mut state.tab, tab, label);
            }
            if let Some(s) = &state.status {
                ui.separator();
                s.show(ui);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match state.tab {
                Tab::Inbox => bookings::show(ui, &game, &mut state.bookings, &mut cmds),
                Tab::Messages => messages::show(ui, &game, &mut cmds, &mut seen),
                Tab::Tasks => tasks::show(ui, &game, &mut state.tasks, &mut cmds),
                Tab::Reviews => reviews::show(ui, &game, &mut cmds, &mut seen),
                Tab::Family => family::show(ui, &game, &mut state.family, &mut cmds),
                Tab::Pricing => pricing::show(ui, &game, &mut state.pricing, &mut cmds),
                Tab::House => house::show(ui, &game, &mut state.house, &mut cmds),
                Tab::Money => money::show(ui, &game),
                Tab::Permits => permits::show(ui, &game, &mut cmds),
            });
    });
    if let Some(room) = house_view::area(&mut root, game.engine.world(), &mut view) {
        state.tab = Tab::House;
        state.house.select(room);
    }

    cards::show(&*ctx, &game, &mut state.cards, &mut cmds, &mut seen);

    for id in seen {
        game.narrator.mark_seen(id);
    }
    for cmd in cmds {
        let outcome = game.submit(cmd.clone());
        state.status = Some(common::Status::from_outcome(&cmd, &outcome));
    }
    Ok(())
}

/// Count shown on a tab: open requests, unanswered messages, late tasks, reviews not seen yet.
fn tab_count(game: &GameState, tab: Tab) -> usize {
    let w = game.engine.world();
    match tab {
        Tab::Inbox => w.demand.requests.len(),
        Tab::Messages => messages::unanswered(w),
        Tab::Tasks => {
            let now = w.now();
            w.ops
                .tasks
                .values()
                .filter(|t| t.is_open() && now > t.deadline)
                .count()
        }
        Tab::Reviews => w
            .stay
            .published_on(w.today())
            .filter_map(|r| r.text)
            .filter(|id| game.narrator.text(*id).is_some_and(|n| !n.seen))
            .count(),
        Tab::Permits => permits::attention(w),
        _ => 0,
    }
}
