//! House view (UI-3): a Bevy 2D cutaway of the house's three floors (GDD "Setting: the
//! Diemen house"). Rooms are coloured by role; family, guests and the cat are simple shapes
//! that walk between rooms by day phase; the sky and rooms follow a day/night tint. Clicking
//! a room opens it in the House panel.
//!
//! The view reads the `World` only. It has no actions of its own: a click selects a room in
//! the House panel, where every change is a `PlayerCommand`.
//!
//! Layout: the egui panels take the top, left and right of the window; [`area`] claims the
//! space they leave free, and the house camera renders into that rectangle. Text (room
//! names, the clock, the legend, tooltips) is painted by egui on top, so Bevy needs no text
//! renderer.

mod layout;
mod people;
mod scene;

use bevy::prelude::*;
use bevy_egui::egui;
use layout::{Fit, SpaceKind};
use sim_core::World;
use sim_core::domain::house::RoomRole;
use sim_core::ids::RoomId;

pub use scene::HouseViewPlugin;

/// Shared between the egui pass (which knows the free screen area and the pointer) and the
/// Bevy systems (which draw the house).
#[derive(Resource, Default)]
pub struct HouseView {
    /// Free screen area for the house, in logical points; `None` while a full-screen panel
    /// (the new-game screen) is up.
    screen: Option<Rect>,
    /// egui points to physical pixels.
    pixels_per_point: f32,
    /// Space under the pointer.
    hovered: Option<SpaceKind>,
}

impl HouseView {
    /// Hide the view (a full-screen panel is up).
    pub fn hide(&mut self) {
        self.screen = None;
        self.hovered = None;
    }
}

/// Role colours (sRGB), shared by the sprites and the egui legend.
pub fn role_rgb(role: RoomRole) -> [u8; 3] {
    match role {
        RoomRole::Guest => [232, 151, 128],
        RoomRole::Shared => [240, 200, 120],
        RoomRole::Family => [160, 196, 152],
        RoomRole::Storage => [176, 166, 152],
    }
}

fn role_word(role: RoomRole) -> &'static str {
    match role {
        RoomRole::Guest => "Guest room",
        RoomRole::Shared => "Shared",
        RoomRole::Family => "Family",
        RoomRole::Storage => "Storage",
    }
}

/// Daylight 0 (night) to 1 (day) at `hour` (fractional) in `month` 1–12. Sunrise and sunset
/// move with the season, roughly as in Amsterdam: 08:50/16:40 in winter, 05:20/22:00 at
/// midsummer, with an hour of twilight.
pub fn daylight(month: u32, hour: f32) -> f32 {
    let winter = ((month as f32 - 6.5).abs() / 5.5).clamp(0.0, 1.0);
    let sunrise = 5.3 + 3.5 * winter;
    let sunset = 22.0 - 5.3 * winter;
    let up = (hour - (sunrise - 0.5)).clamp(0.0, 1.0);
    let down = ((sunset + 0.5) - hour).clamp(0.0, 1.0);
    up.min(down)
}

/// Daylight now in the game.
pub fn daylight_now(w: &World) -> f32 {
    let now = w.now();
    daylight(
        w.date().month,
        now.hour() as f32 + now.minute() as f32 / 60.0,
    )
}

/// Claim the screen area the panels leave free for the house, paint labels over it, and
/// report a clicked room. Call it from the egui pass after all panels are laid out.
pub fn area(root: &mut egui::Ui, w: &World, view: &mut HouseView) -> Option<RoomId> {
    let r = root.available_rect_before_wrap();
    if r.width() < 40.0 || r.height() < 40.0 {
        view.hide();
        return None;
    }
    let screen = Rect::new(r.min.x, r.min.y, r.max.x, r.max.y);
    view.screen = Some(screen);
    view.pixels_per_point = root.ctx().pixels_per_point();
    let fit = Fit {
        screen,
        bounds: layout::bounds(&w.house),
    };
    let spaces = layout::spaces(&w.house, w.today());
    let placed = people::place(w);

    let response = root.interact(r, egui::Id::new("house_view"), egui::Sense::click());
    view.hovered = response
        .hover_pos()
        .and_then(|p| layout::hit(&spaces, fit.to_house(Vec2::new(p.x, p.y))))
        .map(|s| s.kind);

    // Room names on small dark chips, readable by day and by night.
    let painter = root.painter_at(r);
    let ink = egui::Color32::from_rgb(246, 242, 232);
    let chip = egui::Color32::from_black_alpha(130);
    let size = (13.0 * fit.scale()).clamp(10.5, 15.0);
    for s in &spaces {
        let top = fit.to_screen(Vec2::new(s.rect.center().x, s.rect.max.y));
        let width = s.rect.width() * fit.scale();
        let mut text = s.name.clone();
        if let SpaceKind::Room(_) = s.kind {
            text.push('\n');
            text.push_str(if s.closed {
                "Closed"
            } else {
                role_word(s.role)
            });
        }
        let galley = painter.layout(
            text,
            egui::FontId::proportional(size),
            ink,
            width.max(24.0) - 8.0,
        );
        let pos = egui::pos2(top.x - galley.size().x / 2.0, top.y + 5.0);
        painter.rect_filled(
            egui::Rect::from_min_size(pos, galley.size()).expand2(egui::vec2(3.0, 1.0)),
            3.0,
            chip,
        );
        painter.galley(pos, galley, ink);
    }

    // Clock and phase, top left; legend, bottom left.
    let now = w.now();
    let clock = format!(
        "{:02}:{:02}  {}",
        now.hour(),
        now.minute(),
        phase_word(now.phase())
    );
    let galley = painter.layout_no_wrap(
        clock,
        egui::FontId::proportional(15.0),
        egui::Color32::WHITE,
    );
    let p = r.min + egui::vec2(10.0, 10.0);
    painter.rect_filled(
        egui::Rect::from_min_size(p, galley.size() + egui::vec2(12.0, 6.0)),
        4.0,
        chip,
    );
    painter.galley(p + egui::vec2(6.0, 3.0), galley, egui::Color32::WHITE);
    let mut y = r.max.y - 10.0 - 18.0 * 4.0;
    painter.rect_filled(
        egui::Rect::from_min_size(egui::pos2(r.min.x + 4.0, y - 4.0), egui::vec2(104.0, 76.0)),
        4.0,
        chip,
    );
    for role in [
        RoomRole::Guest,
        RoomRole::Shared,
        RoomRole::Family,
        RoomRole::Storage,
    ] {
        let [cr, cg, cb] = role_rgb(role);
        let sw = egui::Rect::from_min_size(egui::pos2(r.min.x + 10.0, y), egui::vec2(14.0, 14.0));
        painter.rect_filled(sw, 2.0, egui::Color32::from_rgb(cr, cg, cb));
        painter.text(
            egui::pos2(sw.max.x + 6.0, sw.center().y),
            egui::Align2::LEFT_CENTER,
            role_word(role),
            egui::FontId::proportional(12.0),
            ink,
        );
        y += 18.0;
    }

    // Hover: who is in the space; rooms show the pointer as clickable.
    if let Some(kind) = view.hovered
        && let Some(space) = spaces.iter().find(|s| s.kind == kind)
    {
        let names: Vec<&str> = placed
            .iter()
            .filter(|p| p.at == kind)
            .map(|p| p.name.as_str())
            .collect();
        let clickable = matches!(kind, SpaceKind::Room(_));
        if clickable {
            root.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        response.clone().on_hover_ui_at_pointer(|ui| {
            ui.strong(&space.name);
            if names.is_empty() {
                ui.weak("Nobody here");
            } else {
                ui.label(names.join(", "));
            }
            if clickable {
                ui.weak("Click to open in the House panel");
            }
        });
    }

    if response.clicked()
        && let Some(SpaceKind::Room(id)) = view.hovered
    {
        return Some(id);
    }
    None
}

fn phase_word(p: sim_core::time::DayPhase) -> &'static str {
    use sim_core::time::DayPhase;
    match p {
        DayPhase::Breakfast => "Breakfast",
        DayPhase::Turnover => "Turnover",
        DayPhase::Arrivals => "Arrivals",
        DayPhase::Evening => "Evening",
        DayPhase::Night => "Night",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_is_day_and_midnight_is_night_all_year() {
        for month in 1..=12 {
            assert_eq!(daylight(month, 12.5), 1.0, "month {month}");
            assert_eq!(daylight(month, 0.5), 0.0, "month {month}");
        }
    }

    #[test]
    fn winter_evenings_are_dark_and_summer_evenings_light() {
        // 18:00: dark in January, light in June.
        assert_eq!(daylight(1, 18.0), 0.0);
        assert_eq!(daylight(6, 18.0), 1.0);
        // 07:00: dark in January, light in June.
        assert_eq!(daylight(1, 7.0), 0.0);
        assert_eq!(daylight(6, 7.0), 1.0);
        // Twilight is in between.
        let t = daylight(1, 8.8);
        assert!(t > 0.0 && t < 1.0);
    }
}
