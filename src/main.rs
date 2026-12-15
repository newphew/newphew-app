// No console window on Windows release builds.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

//! Newphew

mod audio;
mod render;

use minifb::{Key, KeyRepeat, MouseButton, Scale, ScaleMode, Window, WindowOptions};

use audio::Smacks;
use render::{Scene, DEFAULT_SIZE};

const MAX_FPS: usize = 30;

fn main() {
    let scene = Scene::new();
    let mut smacks = Smacks::load();

    let (mut w, mut h) = (DEFAULT_SIZE, DEFAULT_SIZE);
    let mut frame = scene.render(w, h);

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
    window.set_target_fps(MAX_FPS);

    let mut mouse_was_down = false;
    while window.is_open() {
        // fix the scene layout whenever the window is resized
        let (nw, nh) = window.get_size();
        if nw > 0 && nh > 0 && (nw, nh) != (w, h) {
            (w, h) = (nw, nh);
            frame = scene.render(w, h);
        }

        let key = window.is_key_pressed(Key::Space, KeyRepeat::No)
            || window.is_key_pressed(Key::Enter, KeyRepeat::No)
            || window.is_key_pressed(Key::NumPadEnter, KeyRepeat::No);
        let mouse_down = window.get_mouse_down(MouseButton::Left);
        let click = mouse_down && !mouse_was_down;
        mouse_was_down = mouse_down;
        if key || click {
            if let Some(s) = smacks.as_mut() {
                s.play_random();
            }
        }

        window
            .update_with_buffer(&frame, w, h)
            .expect("failed to present frame");
    }
}
