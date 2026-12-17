// No console window on Windows release builds.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

//! Newphew

mod audio;
mod physics;
mod render;

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Scale, ScaleMode, Window, WindowOptions};
use std::time::{Duration, Instant};

use audio::Smacks;
use physics::{Circle, World};
use render::{Scene, DEFAULT_SIZE};

const MAX_THROW_SPEED: f32 = 1600.0;

/// minifb reports `is_active` inverted on macOS.
fn window_focused(window: &mut Window) -> bool {
    window.is_active() != cfg!(target_os = "macos")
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
    let mut world = World::default();
    let mut applied_fps = usize::MAX;
    let mut show_fps = false;
    let mut previous_frame_start = Instant::now();
    let mut frame_time: Duration;
    let mut grabbed = None;
    let mut grab_offset = (0.0, 0.0);
    let mut previous_mouse = None;
    let mut mouse_was_down = false;
    while window.is_open() {
        let target_fps = if window_focused(&mut window) { 0 } else { 30 };
        if target_fps != applied_fps {
            window.set_target_fps(target_fps);
            applied_fps = target_fps;
        }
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
            let count = if window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift)
            {
                9
            } else {
                1
            };
            spawn_circles(&mut circles, mouse_pos, w as f32, h as f32, count);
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
        let mut drag: Option<(usize, f32, f32)> = None;
        let mut throw_velocity = (0.0, 0.0);
        if mouse_down {
            if let (Some(i), Some((mx, my))) = (grabbed, mouse_pos) {
                let target = (mx + grab_offset.0, my + grab_offset.1);
                let velocity = previous_mouse.map_or((0.0, 0.0), |(px, py)| {
                    (
                        ((mx - px) / dt.max(1.0 / 240.0)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                        ((my - py) / dt.max(1.0 / 240.0)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                    )
                });
                let r = circles[i].radius;
                drag = Some((
                    i,
                    target.0.clamp(r, (w as f32 - r).max(r)),
                    target.1.clamp(r, (h as f32 - r).max(r)),
                ));
                throw_velocity = velocity;
                previous_mouse = Some((mx, my));
            }
        } else {
            grabbed = None;
            previous_mouse = None;
        }

        world.update(&mut circles, drag, w as f32, h as f32, dt);
        // the held circle carries the mouse velocity so releasing throws it
        if let Some((i, _, _)) = drag {
            circles[i].vx = throw_velocity.0;
            circles[i].vy = throw_velocity.1;
        }
        frame.copy_from_slice(&base_frame);
        for circle in &circles {
            draw_circle(&mut frame, w, h, circle);
        }
        if show_fps {
            let frame_time_ms = frame_time.as_secs_f64() * 1000.0;
            let fps = 1.0 / frame_time.as_secs_f64().max(0.000_001);
            scene.draw_fps(
                &mut frame,
                w,
                h,
                fps,
                frame_time_ms,
                circles.len(),
                world.events,
            );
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

fn spawn_circles(
    circles: &mut Vec<Circle>,
    mouse_pos: Option<(f32, f32)>,
    w: f32,
    h: f32,
    count: usize,
) {
    let anchor_y = mouse_pos
        .and_then(|(x, y)| circle_at(circles, x, y).map(|i| circles[i].y))
        .or_else(|| mouse_pos.map(|(_, y)| y))
        .unwrap_or(0.0);
    let direction = if anchor_y < h / 2.0 { 1.0 } else { -1.0 };
    let mut previous = None;

    for _ in 0..count {
        let radius = fastrand::f32() * 14.0 + 18.0;
        let (x, y) = previous.map_or_else(
            || spawn_position(mouse_pos, circles, w, h, radius),
            |(previous_x, previous_y, previous_radius): (f32, f32, f32)| {
                (
                    previous_x.clamp(radius, (w - radius).max(radius)),
                    (previous_y + direction * (previous_radius + radius))
                        .clamp(radius, (h - radius).max(radius)),
                )
            },
        );
        let color = ((fastrand::u8(64..=255) as u32) << 16)
            | ((fastrand::u8(64..=255) as u32) << 8)
            | fastrand::u8(64..=255) as u32;
        circles.push(Circle::new(x, y, radius, color));
        previous = Some((x, y, radius));
    }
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
    fn spawning_nine_circles_places_them_without_initial_overlap() {
        let mut circles = Vec::new();
        spawn_circles(&mut circles, Some((250.0, 30.0)), 500.0, 800.0, 9);

        assert_eq!(circles.len(), 9);
        for i in 0..circles.len() {
            for j in i + 1..circles.len() {
                let dx = circles[j].x - circles[i].x;
                let dy = circles[j].y - circles[i].y;
                let min_distance = circles[i].radius + circles[j].radius;
                assert!(
                    dx * dx + dy * dy >= (min_distance - 0.01).powi(2),
                    "circles {i} and {j} overlap"
                );
            }
        }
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
