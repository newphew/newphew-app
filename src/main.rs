// No console window on Windows release builds.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

//! Newphew

mod audio;
mod render;

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Scale, ScaleMode, Window, WindowOptions};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use audio::Smacks;
use render::{Scene, DEFAULT_SIZE};

const GRAVITY: f32 = 1200.0;
const MAX_THROW_SPEED: f32 = 1600.0;
const CONTACT_FRICTION: f32 = 0.08;

struct Circle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    angular_velocity: f32,
    radius: f32,
    color: u32,
}

impl Circle {
    fn new(x: f32, y: f32, radius: f32, color: u32) -> Self {
        Self {
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            angular_velocity: 0.0,
            radius,
            color,
        }
    }
}

#[derive(Default)]
struct CollisionBroadphase {
    cells: HashMap<(i32, i32), Vec<usize>>,
    pairs: Vec<(usize, usize)>,
}

impl CollisionBroadphase {
    fn rebuild(&mut self, circles: &[Circle], cell_size: f32) -> &[(usize, usize)] {
        self.pairs.clear();
        for indices in self.cells.values_mut() {
            indices.clear();
        }

        for (i, circle) in circles.iter().enumerate() {
            let cell = (
                (circle.x / cell_size).floor() as i32,
                (circle.y / cell_size).floor() as i32,
            );
            self.cells.entry(cell).or_default().push(i);
        }

        for (i, circle) in circles.iter().enumerate() {
            let cell_x = (circle.x / cell_size).floor() as i32;
            let cell_y = (circle.y / cell_size).floor() as i32;
            for y in cell_y - 1..=cell_y + 1 {
                for x in cell_x - 1..=cell_x + 1 {
                    if let Some(neighbors) = self.cells.get(&(x, y)) {
                        self.pairs.extend(
                            neighbors
                                .iter()
                                .copied()
                                .filter_map(|j| (j > i).then_some((i, j))),
                        );
                    }
                }
            }
        }
        &self.pairs
    }
}

fn main() {
    let scene = Scene::new();
    let mut smacks = Smacks::load();

    let (mut w, mut h) = (DEFAULT_SIZE, DEFAULT_SIZE);
    let mut base_frame = scene.render(w, h);
    let mut frame = base_frame.clone();

    let mut window = Window::new(
        "Newphew",
        w,
        h,
        WindowOptions {
            resize: true,
            scale: Scale::X1,
            scale_mode: ScaleMode::Stretch,
            ..WindowOptions::default()
        },
    )
    .expect("failed to create window");
    window.set_target_fps(0);

    let mut circles = Vec::new();
    let mut broadphase = CollisionBroadphase::default();
    let mut show_fps = false;
    let mut previous_frame_start = Instant::now();
    let mut frame_time: Duration;
    let mut grabbed = None;
    let mut grab_offset = (0.0, 0.0);
    let mut previous_mouse = None;
    let mut mouse_was_down = false;
    while window.is_open() {
        let target_fps = if window.is_active() { 0 } else { 30 };
        window.set_target_fps(target_fps);
        let frame_start = Instant::now();
        frame_time = frame_start.duration_since(previous_frame_start);
        previous_frame_start = frame_start;

        // fix the scene layout whenever the window is resized
        let (nw, nh) = window.get_size();
        if nw > 0 && nh > 0 && (nw, nh) != (w, h) {
            (w, h) = (nw, nh);
            base_frame = scene.render(w, h);
            frame.resize(base_frame.len(), 0);
        }

        let mouse_pos = window.get_mouse_pos(MouseMode::Discard);
        if window.is_key_pressed(Key::F, KeyRepeat::No) {
            show_fps = !show_fps;
        }
        let key = window.is_key_pressed(Key::Space, KeyRepeat::No)
            || window.is_key_pressed(Key::Enter, KeyRepeat::No)
            || window.is_key_pressed(Key::NumPadEnter, KeyRepeat::No);
        let mouse_down = window.get_mouse_down(MouseButton::Left);
        let click = mouse_down && !mouse_was_down;
        mouse_was_down = mouse_down;
        if window.is_key_pressed(Key::P, KeyRepeat::No) {
            circles.clear();
            grabbed = None;
            previous_mouse = None;
        }
        let click_on_image =
            click && mouse_pos.is_some_and(|(mx, my)| click_should_smack(&circles, mx, my, w, h));
        if key || click_on_image {
            if let Some(s) = smacks.as_mut() {
                s.play_random();
            }
        }

        if window.is_key_pressed(Key::C, KeyRepeat::No) {
            let radius = fastrand::f32() * 14.0 + 18.0;
            let (x, y) = spawn_position(mouse_pos, &circles, w as f32, h as f32, radius);
            let color = ((fastrand::u8(64..=255) as u32) << 16)
                | ((fastrand::u8(64..=255) as u32) << 8)
                | fastrand::u8(64..=255) as u32;
            circles.push(Circle::new(x, y, radius, color));
        }

        if click {
            if let Some((mx, my)) = mouse_pos {
                grabbed = circle_at(&circles, mx, my);
                if let Some(i) = grabbed {
                    let circle = &circles[i];
                    grab_offset = (circle.x - mx, circle.y - my);
                    previous_mouse = Some((mx, my));
                }
            }
        }

        let dt = frame_time.as_secs_f32();
        if mouse_down {
            if let (Some(i), Some((mx, my))) = (grabbed, mouse_pos) {
                let target = (mx + grab_offset.0, my + grab_offset.1);
                let velocity = previous_mouse.map_or((0.0, 0.0), |(px, py)| {
                    (
                        ((mx - px) / dt.max(f32::EPSILON)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                        ((my - py) / dt.max(f32::EPSILON)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                    )
                });
                let circle = &mut circles[i];
                circle.x = target.0;
                circle.y = target.1;
                circle.vx = velocity.0;
                circle.vy = velocity.1;
                previous_mouse = Some((mx, my));
            }
        } else {
            grabbed = None;
            previous_mouse = None;
        }

        step_physics(
            &mut circles,
            grabbed,
            w as f32,
            h as f32,
            dt,
            &mut broadphase,
        );
        frame.copy_from_slice(&base_frame);
        for circle in &circles {
            draw_circle(&mut frame, w, h, circle);
        }
        if show_fps {
            let frame_time_ms = frame_time.as_secs_f64() * 1000.0;
            let fps = 1.0 / frame_time.as_secs_f64().max(0.000_001);
            scene.draw_fps(&mut frame, w, h, fps, frame_time_ms);
        }
        window
            .update_with_buffer(&frame, w, h)
            .expect("failed to present frame");
    }
}

fn circle_at(circles: &[Circle], x: f32, y: f32) -> Option<usize> {
    circles.iter().enumerate().rev().find_map(|(i, circle)| {
        let dx = x - circle.x;
        let dy = y - circle.y;
        let hit_radius = circle.radius + 0.5;
        (dx * dx + dy * dy <= hit_radius * hit_radius).then_some(i)
    })
}

fn image_contains(x: f32, y: f32, w: usize, h: usize) -> bool {
    let side = w.min(h) as f32;
    let x0 = (w as f32 - side) / 2.0;
    let y0 = (h as f32 - side) / 2.0;
    x >= x0 && x < x0 + side && y >= y0 && y < y0 + side
}

fn click_should_smack(circles: &[Circle], x: f32, y: f32, w: usize, h: usize) -> bool {
    image_contains(x, y, w, h) && circle_at(circles, x, y).is_none()
}

fn spawn_position(
    mouse_pos: Option<(f32, f32)>,
    circles: &[Circle],
    w: f32,
    h: f32,
    radius: f32,
) -> (f32, f32) {
    let (x, y) = mouse_pos.unwrap_or((w / 2.0, radius));
    let y = circle_at(circles, x, y).map_or(y, |i| {
        let circle = &circles[i];
        let spacing = circle.radius + radius;
        if circle.y < h / 2.0 {
            circle.y + spacing
        } else {
            circle.y - spacing
        }
    });
    (
        x.clamp(radius, (w - radius).max(radius)),
        y.clamp(radius, (h - radius).max(radius)),
    )
}

fn step_physics(
    circles: &mut [Circle],
    grabbed: Option<usize>,
    w: f32,
    h: f32,
    dt: f32,
    broadphase: &mut CollisionBroadphase,
) {
    if circles.is_empty() {
        return;
    }

    for (i, circle) in circles.iter_mut().enumerate() {
        if Some(i) != grabbed {
            circle.vx *= 0.99_f32.powf(dt * 30.0);
        }
    }

    let min_radius = circles
        .iter()
        .map(|circle| circle.radius)
        .fold(f32::INFINITY, f32::min);
    let max_radius = circles
        .iter()
        .map(|circle| circle.radius)
        .fold(0.0, f32::max);
    let max_speed = circles
        .iter()
        .map(|circle| circle.vx.hypot(circle.vy))
        .fold(0.0, f32::max)
        + GRAVITY * dt;
    let max_step_distance = min_radius * 0.5;
    let substeps = ((max_speed * dt / max_step_distance).ceil() as usize).max(1);
    let sub_dt = dt / substeps as f32;
    let cell_size = max_radius * 2.0;

    for _ in 0..substeps {
        for (i, circle) in circles.iter_mut().enumerate() {
            if Some(i) == grabbed {
                continue;
            }
            circle.vy += GRAVITY * sub_dt;
            circle.x += circle.vx * sub_dt;
            circle.y += circle.vy * sub_dt;
        }
        resolve_bounds(circles, w, h, sub_dt, true);

        for _ in 0..64 {
            let mut changed = false;
            for &(i, j) in broadphase.rebuild(circles, cell_size) {
                let (left, right) = circles.split_at_mut(j);
                let a = &mut left[i];
                let b = &mut right[0];
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let distance_squared = dx * dx + dy * dy;
                let min_distance = a.radius + b.radius;
                if distance_squared >= min_distance * min_distance {
                    continue;
                }

                let distance = distance_squared.sqrt();
                let (nx, ny) = if distance > f32::EPSILON {
                    (dx / distance, dy / distance)
                } else {
                    (1.0, 0.0)
                };
                let (a_move_x, a_move_y) =
                    inverse_mass_for_delta(a, -nx, -ny, grabbed == Some(i), w, h);
                let (b_move_x, b_move_y) =
                    inverse_mass_for_delta(b, nx, ny, grabbed == Some(j), w, h);
                let a_weight = a_move_x * nx * nx + a_move_y * ny * ny;
                let b_weight = b_move_x * nx * nx + b_move_y * ny * ny;
                let weight_sum = a_weight + b_weight;
                if weight_sum == 0.0 {
                    continue;
                }

                let correction = (min_distance - distance - 0.01).max(0.0);
                if correction > 0.0 {
                    a.x -= nx * correction * a_move_x / weight_sum;
                    a.y -= ny * correction * a_move_y / weight_sum;
                    b.x += nx * correction * b_move_x / weight_sum;
                    b.y += ny * correction * b_move_y / weight_sum;
                    changed = true;
                }

                let relative_speed = (b.vx - a.vx) * nx + (b.vy - a.vy) * ny;
                if relative_speed < 0.0 {
                    let restitution = if relative_speed < -80.0 { 0.35 } else { 0.0 };
                    let normal_impulse = -(1.0 + restitution) * relative_speed / weight_sum;
                    a.vx -= normal_impulse * nx * a_move_x;
                    a.vy -= normal_impulse * ny * a_move_y;
                    b.vx += normal_impulse * nx * b_move_x;
                    b.vy += normal_impulse * ny * b_move_y;

                    let tangent_x = -ny;
                    let tangent_y = nx;
                    let tangent_speed = (b.vx - a.vx) * tangent_x + (b.vy - a.vy) * tangent_y
                        - a.angular_velocity * a.radius
                        - b.angular_velocity * b.radius;
                    let impulse_sign = -tangent_speed.signum();
                    let (a_tangent_x, a_tangent_y) = inverse_mass_for_delta(
                        a,
                        -impulse_sign * tangent_x,
                        -impulse_sign * tangent_y,
                        grabbed == Some(i),
                        w,
                        h,
                    );
                    let (b_tangent_x, b_tangent_y) = inverse_mass_for_delta(
                        b,
                        impulse_sign * tangent_x,
                        impulse_sign * tangent_y,
                        grabbed == Some(j),
                        w,
                        h,
                    );
                    let tangent_weight_sum = a_tangent_x * tangent_x * tangent_x
                        + a_tangent_y * tangent_y * tangent_y
                        + b_tangent_x * tangent_x * tangent_x
                        + b_tangent_y * tangent_y * tangent_y
                        + inverse_inertia(a) * a.radius * a.radius
                        + inverse_inertia(b) * b.radius * b.radius;
                    if tangent_weight_sum > 0.0 {
                        let friction_impulse = (-tangent_speed / tangent_weight_sum).clamp(
                            -CONTACT_FRICTION * normal_impulse,
                            CONTACT_FRICTION * normal_impulse,
                        );
                        a.vx -= friction_impulse * tangent_x * a_tangent_x;
                        a.vy -= friction_impulse * tangent_y * a_tangent_y;
                        b.vx += friction_impulse * tangent_x * b_tangent_x;
                        b.vy += friction_impulse * tangent_y * b_tangent_y;
                        a.angular_velocity -= friction_impulse * a.radius * inverse_inertia(a);
                        b.angular_velocity -= friction_impulse * b.radius * inverse_inertia(b);
                    }
                    changed = true;
                }
            }
            if !resolve_bounds(circles, w, h, sub_dt, false) && !changed {
                break;
            }
        }
    }
}

fn resolve_bounds(
    circles: &mut [Circle],
    w: f32,
    h: f32,
    dt: f32,
    apply_floor_friction: bool,
) -> bool {
    let mut changed = false;
    for circle in circles {
        let radius = circle.radius;
        let mut floor_normal_impulse = 0.0;
        if circle.x < radius {
            circle.x = radius;
            changed = true;
            if circle.vx < 0.0 {
                circle.vx = -circle.vx * 0.75;
            }
        } else if circle.x > w - radius {
            circle.x = (w - radius).max(radius);
            changed = true;
            if circle.vx > 0.0 {
                circle.vx = -circle.vx * 0.75;
            }
        }
        if circle.y < radius {
            circle.y = radius;
            changed = true;
            if circle.vy < 0.0 {
                circle.vy = -circle.vy * 0.75;
            }
        } else if circle.y > h - radius {
            circle.y = (h - radius).max(radius);
            changed = true;
            if circle.vy > 0.0 {
                floor_normal_impulse = circle.vy * circle.radius * circle.radius;
                circle.vy = 0.0;
            }
        }
        if apply_floor_friction && circle.y >= h - radius - 0.01 && dt > 0.0 {
            let support_impulse = GRAVITY * dt * circle.radius * circle.radius;
            apply_floor_friction_impulse(circle, floor_normal_impulse.max(support_impulse));
        }
    }
    changed
}

fn apply_floor_friction_impulse(circle: &mut Circle, normal_impulse: f32) {
    let radius = circle.radius;
    let inverse_mass = inverse_mass(circle);
    let inverse_inertia = inverse_inertia(circle);
    let tangent_speed = circle.vx - circle.angular_velocity * radius;
    let friction_impulse = (-tangent_speed / (inverse_mass + radius * radius * inverse_inertia))
        .clamp(
            -CONTACT_FRICTION * normal_impulse,
            CONTACT_FRICTION * normal_impulse,
        );
    circle.vx += friction_impulse * inverse_mass;
    circle.angular_velocity -= friction_impulse * radius * inverse_inertia;
}

fn inverse_mass_for_delta(
    circle: &Circle,
    dx: f32,
    dy: f32,
    grabbed: bool,
    w: f32,
    h: f32,
) -> (f32, f32) {
    if grabbed {
        return (0.0, 0.0);
    }
    let radius = circle.radius;
    let blocked_x =
        (circle.x <= radius + 0.01 && dx < 0.0) || (circle.x >= w - radius - 0.01 && dx > 0.0);
    let blocked_y =
        (circle.y <= radius + 0.01 && dy < 0.0) || (circle.y >= h - radius - 0.01 && dy > 0.0);
    let inverse_mass = inverse_mass(circle);
    (
        if blocked_x { 0.0 } else { inverse_mass },
        if blocked_y { 0.0 } else { inverse_mass },
    )
}

fn inverse_mass(circle: &Circle) -> f32 {
    1.0 / (circle.radius * circle.radius)
}

fn inverse_inertia(circle: &Circle) -> f32 {
    2.0 / circle.radius.powi(4)
}

fn draw_circle(frame: &mut [u32], w: usize, h: usize, circle: &Circle) {
    if w == 0 || h == 0 {
        return;
    }
    let radius = circle.radius;
    let outer_radius = radius + 0.5;
    let inner_radius = (radius - 0.5).max(0.0);
    let y0 = ((circle.y - outer_radius - 0.5).ceil() as isize).max(0);
    let y1 = ((circle.y + outer_radius - 0.5).floor() as isize).min(h as isize - 1);
    if y0 > y1 {
        return;
    }

    for y in y0..=y1 {
        let dy = y as f32 + 0.5 - circle.y;
        if dy.abs() > outer_radius {
            continue;
        }
        let outer_half_width = (outer_radius * outer_radius - dy * dy).sqrt();
        let outer_left = ((circle.x - outer_half_width - 0.5).ceil() as isize).max(0);
        let outer_right =
            ((circle.x + outer_half_width - 0.5).floor() as isize).min(w as isize - 1);
        if outer_left > outer_right {
            continue;
        }

        let row_start = y as usize * w;
        if dy.abs() <= inner_radius {
            let inner_half_width = (inner_radius * inner_radius - dy * dy).sqrt();
            let inner_left = ((circle.x - inner_half_width - 0.5).ceil() as isize).max(outer_left);
            let inner_right =
                ((circle.x + inner_half_width - 0.5).floor() as isize).min(outer_right);
            if inner_left <= inner_right {
                frame[row_start + inner_left as usize..=row_start + inner_right as usize]
                    .fill(circle.color);
                draw_circle_edge(frame, w, circle, y, outer_left, inner_left - 1);
                draw_circle_edge(frame, w, circle, y, inner_right + 1, outer_right);
                continue;
            }
        }
        draw_circle_edge(frame, w, circle, y, outer_left, outer_right);
    }
}

fn draw_circle_edge(frame: &mut [u32], w: usize, circle: &Circle, y: isize, x0: isize, x1: isize) {
    for x in x0..=x1 {
        let dx = x as f32 + 0.5 - circle.x;
        let dy = y as f32 + 0.5 - circle.y;
        let distance = (dx * dx + dy * dy).sqrt();
        let coverage = (circle.radius + 0.5 - distance).clamp(0.0, 1.0);
        if coverage > 0.0 {
            let pixel = &mut frame[y as usize * w + x as usize];
            *pixel = blend_pixel(*pixel, circle.color, coverage);
        }
    }
}

fn blend_pixel(background: u32, foreground: u32, coverage: f32) -> u32 {
    let blend_channel = |shift| {
        let background = ((background >> shift) & 0xFFu32) as f32;
        let foreground = ((foreground >> shift) & 0xFFu32) as f32;
        (background + (foreground - background) * coverage).round() as u32
    };
    (blend_channel(16) << 16) | (blend_channel(8) << 8) | blend_channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_fall_and_stop_at_the_floor() {
        let mut circles = [Circle {
            x: 50.0,
            y: 50.0,
            vx: 0.0,
            vy: 0.0,
            angular_velocity: 0.0,
            radius: 10.0,
            color: 0,
        }];
        let mut broadphase = CollisionBroadphase::default();
        step_physics(&mut circles, None, 100.0, 100.0, 0.1, &mut broadphase);
        assert!(circles[0].y > 50.0);

        circles[0].y = 90.0;
        circles[0].vy = 500.0;
        step_physics(&mut circles, None, 100.0, 100.0, 0.01, &mut broadphase);
        assert_eq!(circles[0].y, 90.0);
        assert_eq!(circles[0].vy, 0.0);
    }

    #[test]
    fn overlapping_circles_separate_and_bounce() {
        let mut circles = [
            Circle {
                x: 45.0,
                y: 50.0,
                vx: 100.0,
                vy: 0.0,
                angular_velocity: 0.0,
                radius: 10.0,
                color: 0,
            },
            Circle {
                x: 55.0,
                y: 50.0,
                vx: -100.0,
                vy: 0.0,
                angular_velocity: 0.0,
                radius: 10.0,
                color: 0,
            },
        ];
        step_physics(
            &mut circles,
            None,
            100.0,
            100.0,
            0.0,
            &mut CollisionBroadphase::default(),
        );
        assert!(circles[1].x - circles[0].x >= 19.9);
        assert!(circles[0].vx < circles[1].vx);
    }

    #[test]
    fn floor_contact_does_not_disable_circle_collisions() {
        let mut circles = [
            Circle::new(40.0, 90.0, 10.0, 0),
            Circle::new(59.0, 90.0, 10.0, 0),
        ];
        circles[1].vx = -100.0;
        step_physics(
            &mut circles,
            None,
            100.0,
            100.0,
            0.01,
            &mut CollisionBroadphase::default(),
        );
        assert!(circles[1].x - circles[0].x >= 19.9);
        assert!(circles[0].vx < circles[1].vx);
    }

    #[test]
    fn floor_contact_allows_upward_collision_response() {
        let circle = Circle::new(50.0, 90.0, 10.0, 0);
        let (_, upward) = inverse_mass_for_delta(&circle, 0.0, -1.0, false, 100.0, 100.0);
        let (_, downward) = inverse_mass_for_delta(&circle, 0.0, 1.0, false, 100.0, 100.0);
        assert!(upward > 0.0);
        assert_eq!(downward, 0.0);
    }

    #[test]
    fn sideways_push_lifts_a_circle_at_the_window_corner_without_clipping() {
        let mut circles = [
            Circle::new(90.0, 90.0, 10.0, 0),
            Circle::new(75.858, 75.858, 10.0, 0),
        ];
        let upper_circle_start_y = circles[1].y;
        circles[0].vx = -800.0;

        let mut broadphase = CollisionBroadphase::default();
        for _ in 0..10 {
            step_physics(
                &mut circles,
                None,
                100.0,
                100.0,
                1.0 / 30.0,
                &mut broadphase,
            );
            let dx = circles[1].x - circles[0].x;
            let dy = circles[1].y - circles[0].y;
            assert!(
                dx * dx + dy * dy >= 19.8_f32.powi(2),
                "circles overlap: distance {}",
                dx.hypot(dy)
            );
        }
        assert!(
            circles[1].y < upper_circle_start_y - 0.1,
            "the pile should respond upward to the sideways push: {:?}",
            circles
                .iter()
                .map(|circle| (circle.x, circle.y, circle.vx, circle.vy))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn sideways_push_keeps_a_dense_corner_pile_separated() {
        let mut circles = Vec::new();
        for row in 0..5 {
            let count = 8 - row;
            let y = 130.0 - row as f32 * 17.320_508;
            let x_offset = 10.0 + row as f32 * 10.0;
            for col in 0..count {
                circles.push(Circle::new(x_offset + col as f32 * 20.0, y, 10.0, 0));
            }
        }
        circles[7].vx = -800.0;

        let mut broadphase = CollisionBroadphase::default();
        for _ in 0..45 {
            step_physics(
                &mut circles,
                None,
                180.0,
                140.0,
                1.0 / 30.0,
                &mut broadphase,
            );
            for i in 0..circles.len() {
                for j in i + 1..circles.len() {
                    let dx = circles[j].x - circles[i].x;
                    let dy = circles[j].y - circles[i].y;
                    assert!(
                        dx * dx + dy * dy >= 19.8_f32.powi(2),
                        "circles {i} and {j} overlap: distance {}",
                        dx.hypot(dy)
                    );
                }
            }
        }
    }

    #[test]
    fn circle_friction_generates_spin_without_locking_slip() {
        let mut a = Circle::new(45.0, 50.0, 10.0, 0);
        let mut b = Circle::new(55.0, 50.0, 10.0, 0);
        a.vx = 10.0;
        b.vx = -10.0;
        b.vy = 10.0;
        let mut circles = [a, b];
        step_physics(
            &mut circles,
            None,
            100.0,
            100.0,
            0.0,
            &mut CollisionBroadphase::default(),
        );
        assert!(circles[0].angular_velocity.abs() > 0.0);
        assert!((circles[1].vy - circles[0].vy).abs() > 0.0);
    }

    #[test]
    fn small_velocity_is_not_snapped_to_zero() {
        let mut circles = [Circle::new(50.0, 50.0, 10.0, 0)];
        circles[0].vx = 0.1;
        step_physics(
            &mut circles,
            None,
            100.0,
            100.0,
            0.0,
            &mut CollisionBroadphase::default(),
        );
        assert_eq!(circles[0].vx, 0.1);
    }

    #[test]
    fn resting_stack_stays_still_on_the_floor() {
        let mut circles = [
            Circle::new(50.0, 90.0, 10.0, 0),
            Circle::new(50.0, 70.0, 10.0, 0),
            Circle::new(50.0, 50.0, 10.0, 0),
        ];
        let dt = 1.0 / 30.0;
        let mut broadphase = CollisionBroadphase::default();
        for _ in 0..180 {
            step_physics(&mut circles, None, 100.0, 100.0, dt, &mut broadphase);
        }
        let settled_positions: Vec<_> = circles.iter().map(|circle| circle.y).collect();
        for _ in 0..30 {
            step_physics(&mut circles, None, 100.0, 100.0, dt, &mut broadphase);
        }
        for (circle, settled_y) in circles.iter().zip(settled_positions) {
            assert!((circle.y - settled_y).abs() < 0.1);
            assert!(circle.vy.abs() < 1.0);
        }
    }

    #[test]
    fn dense_circle_pile_settles_without_vibrating() {
        let mut circles = Vec::new();
        for (row, count) in [(0, 9), (1, 8), (2, 7)] {
            let y = 190.0 - row as f32 * 17.320_508;
            let x_offset = 20.0 + row as f32 * 10.0;
            for col in 0..count {
                circles.push(Circle::new(x_offset + col as f32 * 20.0, y, 10.0, 0));
            }
        }

        let dt = 1.0 / 30.0;
        let mut broadphase = CollisionBroadphase::default();
        for _ in 0..600 {
            step_physics(&mut circles, None, 200.0, 200.0, dt, &mut broadphase);
        }
        let settled_positions: Vec<_> = circles.iter().map(|circle| (circle.x, circle.y)).collect();
        for _ in 0..30 {
            step_physics(&mut circles, None, 200.0, 200.0, dt, &mut broadphase);
        }
        for (i, (circle, (settled_x, settled_y))) in
            circles.iter().zip(settled_positions).enumerate()
        {
            assert!(
                (circle.x - settled_x).abs() < 0.1,
                "circle {i} moved horizontally"
            );
            assert!(
                (circle.y - settled_y).abs() < 0.1,
                "circle {i} moved vertically"
            );
            assert!(
                circle.vx.is_finite() && circle.vy.is_finite(),
                "circle {i} velocity"
            );
        }
        for i in 0..circles.len() {
            for j in i + 1..circles.len() {
                let dx = circles[j].x - circles[i].x;
                let dy = circles[j].y - circles[i].y;
                let min_distance = circles[i].radius + circles[j].radius;
                assert!(
                    dx * dx + dy * dy >= (min_distance - 0.1).powi(2),
                    "circles {i} and {j} overlap: distance {}",
                    dx.hypot(dy)
                );
            }
        }
    }

    #[test]
    fn fast_circles_do_not_tunnel_through_each_other() {
        let mut circles = [
            Circle::new(20.0, 50.0, 10.0, 0),
            Circle::new(50.0, 50.0, 10.0, 0),
        ];
        circles[0].vx = 1200.0;
        step_physics(
            &mut circles,
            None,
            200.0,
            100.0,
            1.0 / 30.0,
            &mut CollisionBroadphase::default(),
        );
        let dx = circles[1].x - circles[0].x;
        let dy = circles[1].y - circles[0].y;
        assert!(dx * dx + dy * dy >= 19.9f32.powi(2));
    }

    #[test]
    fn broadphase_only_returns_nearby_pairs() {
        let circles = [
            Circle::new(10.0, 10.0, 10.0, 0),
            Circle::new(29.0, 10.0, 10.0, 0),
            Circle::new(100.0, 10.0, 10.0, 0),
        ];
        let mut broadphase = CollisionBroadphase::default();
        assert_eq!(broadphase.rebuild(&circles, 20.0), &[(0, 1)]);

        let moved = [
            Circle::new(10.0, 10.0, 10.0, 0),
            Circle::new(100.0, 10.0, 10.0, 0),
            Circle::new(200.0, 10.0, 10.0, 0),
        ];
        assert!(broadphase.rebuild(&moved, 20.0).is_empty());
    }

    #[test]
    fn broadphase_keeps_sparse_hundreds_local() {
        let circles: Vec<_> = (0..300)
            .map(|i| {
                Circle::new(
                    15.0 + (i % 20) as f32 * 25.0,
                    15.0 + (i / 20) as f32 * 25.0,
                    10.0,
                    0,
                )
            })
            .collect();
        let mut broadphase = CollisionBroadphase::default();
        let nearby_pairs = broadphase.rebuild(&circles, 20.0).len();
        let all_pairs = circles.len() * (circles.len() - 1) / 2;
        assert!(nearby_pairs < all_pairs / 8);
    }

    #[test]
    fn drawing_a_circle_paints_pixels() {
        let mut frame = vec![0; 25];
        let circle = Circle {
            x: 2.5,
            y: 2.5,
            vx: 0.0,
            vy: 0.0,
            angular_velocity: 0.0,
            radius: 1.0,
            color: 0x123456,
        };
        draw_circle(&mut frame, 5, 5, &circle);
        assert_eq!(frame[2 * 5 + 2], 0x123456);
        assert_eq!(frame[2 * 5 + 3], 0x091A2B);
        assert_eq!(frame[0], 0);
    }

    #[test]
    fn spawning_avoids_circles_on_the_side_toward_the_window_center() {
        let circles = [
            Circle::new(50.0, 20.0, 10.0, 0),
            Circle::new(50.0, 80.0, 10.0, 0),
        ];
        assert_eq!(
            spawn_position(Some((50.0, 20.0)), &circles, 100.0, 100.0, 5.0),
            (50.0, 35.0)
        );
        assert_eq!(
            spawn_position(Some((50.0, 80.0)), &circles, 100.0, 100.0, 5.0),
            (50.0, 65.0)
        );
    }

    #[test]
    fn smack_click_requires_uncovered_image() {
        let circles = [Circle::new(50.0, 50.0, 10.0, 0)];
        assert!(click_should_smack(&[], 50.0, 50.0, 100, 100));
        assert!(!click_should_smack(&circles, 50.0, 50.0, 100, 100));
        assert!(!click_should_smack(&circles, 60.4, 50.0, 100, 100));
        assert!(!click_should_smack(&[], 5.0, 50.0, 100, 50));
    }
}
