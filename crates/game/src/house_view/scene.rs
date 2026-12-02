//! Bevy side of the house view: cameras, room sprites, people, the day/night tint.

use super::layout::{self, FLOOR_H, HOUSE_W, ROOF_H, Space, SpaceKind, WALL};
use super::people::{self, Look, Who};
use super::{HouseView, daylight_now, role_rgb};
use crate::driver::GameState;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, ScalingMode, Viewport};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{EguiGlobalSettings, PrimaryEguiContext};
use std::collections::BTreeMap;

/// Render layer of everything in the house view (egui's camera renders layer 0).
const LAYER: usize = 1;
/// Walking speed in house units per real second.
const WALK_SPEED: f32 = 220.0;

/// Adds the house view.
pub struct HouseViewPlugin;

impl Plugin for HouseViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HouseView>()
            .init_resource::<Built>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (fit_camera, rebuild, sync_people, walk, tint)
                    .chain()
                    .after(crate::driver::advance),
            );
    }
}

/// The house camera.
#[derive(Component)]
struct HouseCamera;

/// The sky behind the house.
#[derive(Component)]
struct Sky;

/// Dims everything outside: garden, roof, walls.
#[derive(Component)]
struct OutsideShade;

/// Part of the house geometry, rebuilt when rooms change.
#[derive(Component)]
struct Geometry;

/// The wall outline of a space (highlighted on hover).
#[derive(Component)]
struct Outline(SpaceKind, bool);

/// Darkens a space at night unless someone is in it (the lights are on).
#[derive(Component)]
struct Shade(SpaceKind);

/// A person or the cat.
#[derive(Component)]
struct Person {
    who: Who,
    target: Vec2,
}

/// What the geometry was built from, and shared mesh/material handles.
#[derive(Resource, Default)]
struct Built {
    spaces: Vec<Space>,
    head: Handle<Mesh>,
    looks: Vec<(Look, Handle<ColorMaterial>)>,
    has_people: bool,
}

fn layer() -> RenderLayers {
    RenderLayers::layer(LAYER)
}

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::srgb_u8(r, g, b)
}

const WALL_RGB: [u8; 3] = [92, 72, 58];
const HOVER_RGB: [u8; 3] = [255, 250, 235];
const CLOSED_RGB: [u8; 3] = [190, 50, 40];
const NIGHT_RGB: [u8; 3] = [16, 20, 44];

fn look_rgb(look: Look) -> [u8; 3] {
    match look {
        Look::Host => [226, 110, 40],
        Look::Partner => [128, 84, 170],
        Look::Teen => [40, 140, 150],
        Look::Child => [235, 190, 40],
        Look::Cat => [90, 90, 96],
        Look::Guest => [200, 40, 70],
    }
}

fn setup(
    mut commands: Commands,
    mut egui_settings: ResMut<EguiGlobalSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    mut built: ResMut<Built>,
) {
    // egui gets its own full-window camera drawn last, so the house camera can use a viewport.
    egui_settings.auto_create_primary_context = false;
    commands.spawn((
        Camera2d,
        Camera {
            order: 1,
            clear_color: ClearColorConfig::None,
            ..default()
        },
        PrimaryEguiContext,
    ));
    commands.spawn((
        Camera2d,
        Camera {
            order: 0,
            is_active: false,
            ..default()
        },
        HouseCamera,
        layer(),
    ));
    commands.spawn((
        Sprite::from_color(rgb([150, 200, 235]), Vec2::splat(20_000.0)),
        Transform::from_xyz(0.0, 0.0, 0.0),
        Sky,
        layer(),
    ));
    built.head = meshes.add(Circle::new(1.0));
    built.looks = [
        Look::Host,
        Look::Partner,
        Look::Teen,
        Look::Child,
        Look::Cat,
        Look::Guest,
    ]
    .into_iter()
    .map(|l| {
        (
            l,
            materials.add(ColorMaterial::from_color(rgb(look_rgb(l)))),
        )
    })
    .collect();
}

/// Point the house camera at the free screen area and fit the house into it.
fn fit_camera(
    view: Res<HouseView>,
    game: Res<GameState>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cams: Query<(&mut Camera, &mut Projection, &mut Transform), With<HouseCamera>>,
) {
    let Ok((mut cam, mut proj, mut tf)) = cams.single_mut() else {
        return;
    };
    let Ok(window) = windows.single() else {
        return;
    };
    let win = UVec2::new(window.physical_width(), window.physical_height());
    let ppp = view.pixels_per_point.max(0.1);
    let viewport = view.screen.and_then(|s| {
        let pos = (s.min * ppp).round().max(Vec2::ZERO).as_uvec2();
        let end = (s.max * ppp).round().as_uvec2().min(win);
        (end.x > pos.x + 8 && end.y > pos.y + 8).then(|| Viewport {
            physical_position: pos,
            physical_size: end - pos,
            ..default()
        })
    });
    let active = viewport.is_some();
    if cam.is_active != active {
        cam.is_active = active;
    }
    if !active {
        return;
    }
    if cam
        .viewport
        .as_ref()
        .map(|v| (v.physical_position, v.physical_size))
        != viewport
            .as_ref()
            .map(|v| (v.physical_position, v.physical_size))
    {
        cam.viewport = viewport;
    }
    let bounds = layout::bounds(&game.engine.world().house);
    let mode = ScalingMode::AutoMin {
        min_width: bounds.width(),
        min_height: bounds.height(),
    };
    if let Projection::Orthographic(o) = &mut *proj {
        let same = matches!(o.scaling_mode, ScalingMode::AutoMin { min_width, min_height }
            if min_width == bounds.width() && min_height == bounds.height());
        if !same {
            o.scaling_mode = mode;
        }
    } else {
        *proj = Projection::Orthographic(OrthographicProjection {
            scaling_mode: mode,
            ..OrthographicProjection::default_2d()
        });
    }
    let c = bounds.center().extend(tf.translation.z);
    if tf.translation != c {
        tf.translation = c;
    }
}

fn rect_sprite(color: Color, r: Rect, z: f32) -> (Sprite, Transform, RenderLayers) {
    (
        Sprite::from_color(color, r.size()),
        Transform::from_translation(r.center().extend(z)),
        layer(),
    )
}

/// Rebuild walls, rooms and roof when the layout, a role or a closure changes.
fn rebuild(
    mut commands: Commands,
    game: Res<GameState>,
    mut built: ResMut<Built>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    old: Query<Entity, With<Geometry>>,
) {
    let w = game.engine.world();
    let spaces = layout::spaces(&w.house, w.today());
    if spaces == built.spaces {
        return;
    }
    for e in &old {
        commands.entity(e).despawn();
    }
    let floors = layout::floors(&w.house);
    let top = layout::floor_y(floors);
    let geo = |c: &mut Commands, b: (Sprite, Transform, RenderLayers)| {
        c.spawn((b, Geometry));
    };
    // Ground, garden lawn, fence, house shell.
    geo(
        &mut commands,
        rect_sprite(
            rgb([110, 84, 60]),
            Rect::new(-5000.0, -5000.0, 5000.0, 0.0),
            1.0,
        ),
    );
    geo(
        &mut commands,
        rect_sprite(
            rgb(WALL_RGB),
            Rect::new(-WALL, -WALL, HOUSE_W + WALL, top + WALL),
            1.1,
        ),
    );
    // Roof: a triangle over the top floor, with a dark ridge band.
    commands.spawn((
        Mesh2d(meshes.add(Triangle2d::new(
            Vec2::new(-WALL * 4.0, top),
            Vec2::new(HOUSE_W + WALL * 4.0, top),
            Vec2::new(HOUSE_W / 2.0, top + ROOF_H),
        ))),
        MeshMaterial2d(materials.add(ColorMaterial::from_color(rgb([150, 62, 48])))),
        Transform::from_xyz(0.0, 0.0, 1.2),
        layer(),
        Geometry,
    ));
    geo(
        &mut commands,
        rect_sprite(
            rgb([120, 50, 40]),
            Rect::new(-WALL * 4.0, top, HOUSE_W + WALL * 4.0, top + 8.0),
            1.25,
        ),
    );
    // Night shade over everything outside.
    commands.spawn((
        Sprite::from_color(rgb(NIGHT_RGB).with_alpha(0.0), Vec2::splat(20_000.0)),
        Transform::from_xyz(0.0, 0.0, 1.5),
        layer(),
        OutsideShade,
        Geometry,
    ));
    for s in &spaces {
        let fill = if s.kind == SpaceKind::Garden {
            rgb([120, 170, 90])
        } else if s.closed {
            rgb(role_rgb(s.role)).darker(0.25)
        } else if matches!(s.kind, SpaceKind::Decor(_)) {
            rgb(role_rgb(s.role)).lighter(0.08)
        } else {
            rgb(role_rgb(s.role))
        };
        let (z_fill, z_outline) = if s.kind == SpaceKind::Garden {
            (1.05, 1.04)
        } else {
            (2.0, 1.9)
        };
        let line = if s.closed { CLOSED_RGB } else { WALL_RGB };
        commands.spawn((
            rect_sprite(rgb(line), s.rect.inflate(WALL / 2.0), z_outline),
            Outline(s.kind, s.closed),
            Geometry,
        ));
        geo(&mut commands, rect_sprite(fill, s.rect, z_fill));
        // Floor boards.
        geo(
            &mut commands,
            rect_sprite(
                fill.darker(0.12),
                Rect::new(s.rect.min.x, s.rect.min.y, s.rect.max.x, s.rect.min.y + 4.0),
                2.05,
            ),
        );
        if s.kind != SpaceKind::Garden {
            commands.spawn((
                rect_sprite(rgb(NIGHT_RGB).with_alpha(0.0), s.rect, 3.5),
                Shade(s.kind),
                Geometry,
            ));
        }
    }
    // Stairs: a few steps in each stair column.
    for f in 0..floors {
        let y0 = layout::floor_y(f) + WALL;
        let x0 = HOUSE_W - layout::STAIR_W + 8.0;
        for i in 0..6 {
            let step = (FLOOR_H - WALL) / 6.0;
            geo(
                &mut commands,
                rect_sprite(
                    rgb([150, 120, 90]),
                    Rect::new(
                        x0 + i as f32 * 7.0,
                        y0 + i as f32 * step,
                        x0 + i as f32 * 7.0 + 14.0,
                        y0 + i as f32 * step + 4.0,
                    ),
                    2.1,
                ),
            );
        }
    }
    built.spaces = spaces;
}

/// Spawn, move and remove people to match [`people::place`].
fn sync_people(
    mut commands: Commands,
    game: Res<GameState>,
    mut built: ResMut<Built>,
    mut q: Query<(Entity, &mut Person)>,
) {
    let w = game.engine.world();
    let placed = people::place(w);
    // Targets: people in a space stand evenly spread along its floor.
    let mut by_space: BTreeMap<SpaceKind, Vec<&people::Placed>> = BTreeMap::new();
    for p in &placed {
        by_space.entry(p.at).or_default().push(p);
    }
    let mut targets: BTreeMap<Who, (Look, Vec2)> = BTreeMap::new();
    for (kind, group) in &by_space {
        let Some(space) = built.spaces.iter().find(|s| s.kind == *kind) else {
            continue;
        };
        let n = group.len() as f32;
        for (i, p) in group.iter().enumerate() {
            let x = space.rect.min.x + space.rect.width() * (i as f32 + 1.0) / (n + 1.0);
            targets.insert(p.who, (p.look, Vec2::new(x, space.rect.min.y + 4.0)));
        }
    }
    let mut seen = Vec::new();
    for (e, mut person) in &mut q {
        match targets.get(&person.who) {
            Some((_, t)) => {
                person.target = *t;
                seen.push(person.who);
            }
            None => commands.entity(e).despawn(),
        }
    }
    // New arrivals come in through the front door (the hall), except on the first frame.
    let door = Vec2::new(layout::stair_x(), WALL + 4.0);
    for (who, (look, target)) in targets {
        if seen.contains(&who) {
            continue;
        }
        let start = if built.has_people { door } else { target };
        spawn_person(&mut commands, &built, who, look, start, target);
    }
    built.has_people = true;
}

fn spawn_person(commands: &mut Commands, built: &Built, who: Who, look: Look, at: Vec2, to: Vec2) {
    let color = rgb(look_rgb(look));
    let mat = built
        .looks
        .iter()
        .find(|(l, _)| *l == look)
        .map(|(_, m)| m.clone())
        .unwrap_or_default();
    // Feet at the origin. The cat is long and low; the child is smaller.
    let (body, head_at, head_r) = match look {
        Look::Cat => (Vec2::new(18.0, 8.0), Vec2::new(10.0, 10.0), 5.0),
        Look::Child => (Vec2::new(10.0, 16.0), Vec2::new(0.0, 21.0), 5.0),
        _ => (Vec2::new(12.0, 24.0), Vec2::new(0.0, 30.0), 6.5),
    };
    commands
        .spawn((
            Transform::from_translation(at.extend(3.0)),
            Visibility::default(),
            Person { who, target: to },
            layer(),
        ))
        .with_children(|p| {
            p.spawn((
                Sprite::from_color(color.darker(0.1), body),
                Transform::from_xyz(0.0, body.y / 2.0, 0.0),
                layer(),
            ));
            p.spawn((
                Mesh2d(built.head.clone()),
                MeshMaterial2d(mat),
                Transform::from_translation(head_at.extend(0.01)).with_scale(Vec3::splat(head_r)),
                layer(),
            ));
        });
}

/// Floor index of a height in the house.
fn floor_of(y: f32) -> i32 {
    (y / FLOOR_H).floor() as i32
}

/// One walking step from `from` toward `to`: change floors by the stairs.
pub(super) fn step(from: Vec2, to: Vec2, max: f32) -> Vec2 {
    let stairs = layout::stair_x();
    let goal = if floor_of(from.y) != floor_of(to.y) {
        if (from.x - stairs).abs() > 0.5 {
            Vec2::new(stairs, from.y)
        } else {
            Vec2::new(stairs, to.y)
        }
    } else {
        to
    };
    let d = goal - from;
    if d.length() <= max {
        goal
    } else {
        from + d.normalize() * max
    }
}

fn walk(time: Res<Time>, mut q: Query<(&Person, &mut Transform)>) {
    let max = WALK_SPEED * time.delta_secs();
    for (p, mut tf) in &mut q {
        let at = tf.translation.truncate();
        if at != p.target {
            let next = step(at, p.target, max);
            tf.translation = next.extend(tf.translation.z);
        }
    }
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b) = (a.to_srgba(), b.to_srgba());
    Color::srgba(
        a.red + (b.red - a.red) * t,
        a.green + (b.green - a.green) * t,
        a.blue + (b.blue - a.blue) * t,
        a.alpha + (b.alpha - a.alpha) * t,
    )
}

/// Day/night tint, lit rooms, and the hover outline.
#[allow(clippy::type_complexity)]
fn tint(
    game: Res<GameState>,
    view: Res<HouseView>,
    mut sprites: ParamSet<(
        Query<&mut Sprite, With<Sky>>,
        Query<&mut Sprite, With<OutsideShade>>,
        Query<(&mut Sprite, &Shade)>,
        Query<(&mut Sprite, &Outline)>,
    )>,
) {
    let w = game.engine.world();
    let day = daylight_now(w);
    let night = 1.0 - day;
    let sky = mix(rgb([24, 30, 64]), rgb([150, 200, 235]), day);
    for mut s in &mut sprites.p0() {
        s.color = sky;
    }
    for mut s in &mut sprites.p1() {
        s.color = rgb(NIGHT_RGB).with_alpha(0.55 * night);
    }
    let occupied: Vec<SpaceKind> = people::place(w).into_iter().map(|p| p.at).collect();
    for (mut s, shade) in &mut sprites.p2() {
        let lit = occupied.contains(&shade.0);
        let a = night * if lit { 0.12 } else { 0.6 };
        s.color = rgb(NIGHT_RGB).with_alpha(a);
    }
    for (mut s, outline) in &mut sprites.p3() {
        let base = if outline.1 { CLOSED_RGB } else { WALL_RGB };
        let hovered = view.hovered == Some(outline.0) && matches!(outline.0, SpaceKind::Room(_));
        s.color = rgb(if hovered { HOVER_RGB } else { base });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walkers_take_the_stairs_between_floors() {
        let from = Vec2::new(100.0, 10.0);
        let to = Vec2::new(100.0, 2.0 * FLOOR_H + 10.0);
        let mut at = from;
        let mut xs_on_way_up = Vec::new();
        for _ in 0..1000 {
            at = step(at, to, 5.0);
            if floor_of(at.y) != floor_of(from.y) && floor_of(at.y) != floor_of(to.y) {
                xs_on_way_up.push(at.x);
            }
        }
        assert_eq!(at, to);
        // Between floors they are always in the stair column.
        assert!(!xs_on_way_up.is_empty());
        assert!(
            xs_on_way_up
                .iter()
                .all(|x| (x - layout::stair_x()).abs() < 1e-3)
        );
    }

    #[test]
    fn walkers_on_one_floor_go_straight() {
        let next = step(Vec2::new(10.0, 10.0), Vec2::new(200.0, 10.0), 5.0);
        assert_eq!(next, Vec2::new(15.0, 10.0));
    }
}
