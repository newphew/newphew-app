// No console window on Windows release builds.
#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

//! Newphew

mod audio;
mod gpu;
mod light;
mod physics;
#[cfg(test)]
mod reference;
mod render;

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::System;
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalSize};
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

use audio::Smacks;
use gpu::{FrameInput, Gpu, Overlay, OVERLAY_H, OVERLAY_W};
use light::{Lighting, LIGHT_RADIUS, MAX_LIGHTS};
use physics::{Circle, World};
use render::{menu_layout, FpsMetadata, MenuView, Scene, DEFAULT_SIZE};

const MAX_THROW_SPEED: f32 = 1600.0;
/// Frame time while the window is unfocused (30 FPS).
const UNFOCUSED_FRAME: Duration = Duration::from_millis(33);

/// Input collected from window events since the last frame.
#[derive(Default)]
struct Input {
    pressed: Vec<KeyCode>,
    mouse_down: bool,
    /// The left button went down since the last frame.
    click: bool,
    shift: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuState {
    Closed,
    Main { selected: usize },
    Controls,
}

struct App {
    scene: Scene,
    smacks: Option<Smacks>,
    lighting: Lighting,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    fps_metadata: Option<FpsMetadata>,
    scale_factor: f32,
    ambient: f32,
    size: (usize, usize),
    focused: bool,
    input: Input,
    mouse_pos: Option<(f32, f32)>,

    circles: Vec<Circle>,
    world: World,
    grabbed: Option<usize>,
    grab_offset: (f32, f32),
    previous_mouse: Option<(f32, f32)>,
    show_fps: bool,
    menu_state: MenuState,
    last_frame: Instant,
    overlay_pixels: Vec<u32>,
    movement_history: VecDeque<(Instant, usize)>,
    movements_last_second: usize,
}

fn main() {
    let event_loop = EventLoop::new().expect("failed to create event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        scene: Scene::new(),
        smacks: Smacks::load(),
        lighting: Lighting::new(),
        window: None,
        gpu: None,
        fps_metadata: None,
        scale_factor: 1.0,
        ambient: 1.0,
        size: (DEFAULT_SIZE, DEFAULT_SIZE),
        focused: true,
        input: Input::default(),
        mouse_pos: None,
        circles: Vec::new(),
        world: World::default(),
        grabbed: None,
        grab_offset: (0.0, 0.0),
        previous_mouse: None,
        show_fps: false,
        menu_state: MenuState::Closed,
        last_frame: Instant::now(),
        overlay_pixels: Vec::new(),
        movement_history: VecDeque::new(),
        movements_last_second: 0,
    };
    event_loop.run_app(&mut app).expect("event loop failed");
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            event_loop
                .create_window(
                    Window::default_attributes()
                        .with_title("Newphew")
                        .with_inner_size(LogicalSize::new(
                            DEFAULT_SIZE as f64,
                            DEFAULT_SIZE as f64,
                        )),
                )
                .expect("failed to create window"),
        );
        self.scale_factor = window.scale_factor() as f32;
        let size = window.inner_size();
        self.size = (size.width as usize, size.height as usize);
        let background = self.scene.render(self.size.0, self.size.1);
        let gpu = Gpu::new(
            window.clone(),
            event_loop.owned_display_handle(),
            &background,
        )
        .unwrap_or_else(|e| panic!("failed to start the GPU renderer: {e}"));
        self.fps_metadata = Some(collect_fps_metadata(gpu.adapter_name()));
        self.gpu = Some(gpu);
        self.last_frame = Instant::now();
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::Focused(focused) => self.focused = focused,
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse_pos = Some((position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => {
                // keep tracking while dragging; the button grabs the pointer
                if !self.input.mouse_down {
                    self.mouse_pos = None;
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                let down = state == ElementState::Pressed;
                if down && !self.input.mouse_down {
                    self.input.click = true;
                }
                self.input.mouse_down = down;
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.input.shift = modifiers.state().shift_key()
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed && !event.repeat {
                    if let PhysicalKey::Code(code) = event.physical_key {
                        self.input.pressed.push(code);
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = &self.window else { return };
        if self.focused {
            event_loop.set_control_flow(ControlFlow::Poll);
            window.request_redraw();
        } else {
            let now = Instant::now();
            let mut next = self.last_frame + UNFOCUSED_FRAME;
            if now >= next {
                window.request_redraw();
                next = now + UNFOCUSED_FRAME;
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(next));
        }
    }
}

impl App {
    fn redraw(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        let frame_start = Instant::now();
        let frame_time = frame_start.duration_since(self.last_frame);
        self.last_frame = frame_start;

        // fix the scene layout whenever the window is resized
        let inner = window.inner_size();
        let (nw, nh) = (inner.width as usize, inner.height as usize);
        if nw == 0 || nh == 0 {
            self.input.pressed.clear();
            self.input.click = false;
            return; // minimised
        }
        if nw != nh {
            let side = square_resize_side((nw, nh), self.size);
            let _ = window.request_inner_size(PhysicalSize::new(side as u32, side as u32));
            window.request_redraw();
            return;
        }
        if (nw, nh) != self.size {
            self.size = (nw, nh);
            let background = self.scene.render(nw, nh);
            if let Some(gpu) = self.gpu.as_mut() {
                gpu.resize(nw as u32, nh as u32, &background);
            }
        }
        self.scale_factor = window.scale_factor() as f32;
        let (w, h) = (
            (nw as f32 / self.scale_factor).round() as usize,
            (nh as f32 / self.scale_factor).round() as usize,
        );

        let mouse_pos = self
            .mouse_pos
            .map(|(x, y)| (x / self.scale_factor, y / self.scale_factor));
        let pressed = std::mem::take(&mut self.input.pressed);
        let click = std::mem::take(&mut self.input.click);
        if self.handle_menu_input(&pressed, click, mouse_pos, w, h) {
            self.draw_menu_frame(w, h);
            return;
        }
        let was_pressed = |key: KeyCode| pressed.contains(&key);
        let mouse_down = self.input.mouse_down;
        let shift = self.input.shift;

        if was_pressed(KeyCode::KeyF) {
            self.show_fps = !self.show_fps;
        }
        let key = was_pressed(KeyCode::Space)
            || was_pressed(KeyCode::Enter)
            || was_pressed(KeyCode::NumpadEnter);
        if was_pressed(KeyCode::KeyP) {
            self.circles.clear();
            self.grabbed = None;
            self.previous_mouse = None;
        }
        let click_on_image = click
            && mouse_pos.is_some_and(|(mx, my)| click_should_smack(&self.circles, mx, my, w, h));
        if key || click_on_image {
            if let Some(s) = self.smacks.as_mut() {
                s.play_random();
            }
        }

        if was_pressed(KeyCode::KeyC) {
            let count = if shift { 9 } else { 1 };
            spawn_circles(
                &mut self.circles,
                mouse_pos,
                w as f32,
                h as f32,
                count,
                false,
            );
        }
        if was_pressed(KeyCode::KeyR) {
            let alive = self.circles.iter().filter(|c| c.emissive).count();
            let count = (if shift { 9 } else { 1 }).min(MAX_LIGHTS - alive);
            if count > 0 {
                spawn_circles(
                    &mut self.circles,
                    mouse_pos,
                    w as f32,
                    h as f32,
                    count,
                    true,
                );
            }
        }

        if click {
            if let Some((mx, my)) = mouse_pos {
                self.grabbed = circle_at(&self.circles, mx, my);
                if let Some(i) = self.grabbed {
                    let circle = &self.circles[i];
                    self.grab_offset = (circle.x - mx, circle.y - my);
                    self.previous_mouse = Some((mx, my));
                }
            }
        }

        let dt = frame_time.as_secs_f32();
        let mut drag: Option<(usize, f32, f32)> = None;
        let mut throw_velocity = (0.0, 0.0);
        if mouse_down {
            if let (Some(i), Some((mx, my))) = (self.grabbed, mouse_pos) {
                let target = (mx + self.grab_offset.0, my + self.grab_offset.1);
                let velocity = self.previous_mouse.map_or((0.0, 0.0), |(px, py)| {
                    (
                        ((mx - px) / dt.max(1.0 / 240.0)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                        ((my - py) / dt.max(1.0 / 240.0)).clamp(-MAX_THROW_SPEED, MAX_THROW_SPEED),
                    )
                });
                let r = self.circles[i].radius;
                drag = Some((
                    i,
                    target.0.clamp(r, (w as f32 - r).max(r)),
                    target.1.clamp(r, (h as f32 - r).max(r)),
                ));
                throw_velocity = velocity;
                self.previous_mouse = Some((mx, my));
            }
        } else {
            self.grabbed = None;
            self.previous_mouse = None;
        }

        let previous_positions: Vec<_> = self.circles.iter().map(|c| (c.x, c.y)).collect();
        self.world
            .update(&mut self.circles, drag, w as f32, h as f32, dt);
        let moved = self
            .circles
            .iter()
            .zip(previous_positions)
            .filter(|(circle, (x, y))| circle.x != *x || circle.y != *y)
            .count();
        record_movements(
            &mut self.movement_history,
            &mut self.movements_last_second,
            frame_start,
            moved,
        );
        // the held circle carries the mouse velocity so releasing throws it
        if let Some((i, _, _)) = drag {
            self.circles[i].vx = throw_velocity.0;
            self.circles[i].vy = throw_velocity.1;
        }

        let lights = self.circles.iter().filter(|c| c.emissive).count();
        self.ambient = self.lighting.update(lights > 0, dt);

        // FPS panel: drawn on the CPU into a small scratch image, composited on the GPU
        let mut panel = None;
        if self.show_fps {
            if let Some(metadata) = self.fps_metadata.as_ref() {
                let (sw, sh) = (w.min(OVERLAY_W), h.min(OVERLAY_H));
                self.overlay_pixels.resize(sw * sh, 0);
                let frame_time_ms = frame_time.as_secs_f64() * 1000.0;
                let fps = 1.0 / frame_time.as_secs_f64().max(0.000_001);
                panel = self
                    .scene
                    .draw_fps(
                        &mut self.overlay_pixels,
                        sw,
                        sh,
                        fps,
                        frame_time_ms,
                        self.circles.len() - lights,
                        lights,
                        self.movements_last_second,
                        self.size,
                        metadata,
                    )
                    .map(|rect| (sw, rect));
            }
        }
        let overlay = panel.map(|(stride, rect)| Overlay {
            pixels: &self.overlay_pixels,
            stride,
            rect,
        });

        if let Some(gpu) = self.gpu.as_mut() {
            gpu.render(&FrameInput {
                circles: &self.circles,
                ambient: self.ambient,
                overlay,
                scale_factor: self.scale_factor,
            });
        }
    }

    fn handle_menu_input(
        &mut self,
        pressed: &[KeyCode],
        click: bool,
        mouse_pos: Option<(f32, f32)>,
        w: usize,
        h: usize,
    ) -> bool {
        let escape = pressed.contains(&KeyCode::Escape);
        let was_open = self.menu_state != MenuState::Closed;
        if !was_open && !escape {
            return false;
        }

        if escape {
            self.menu_state = match self.menu_state {
                MenuState::Closed => MenuState::Main { selected: 0 },
                MenuState::Main { .. } => MenuState::Closed,
                MenuState::Controls => MenuState::Main { selected: 1 },
            };
        }

        if let MenuState::Main { mut selected } = self.menu_state {
            let layout = menu_layout(w.min(OVERLAY_W), h.min(OVERLAY_H), MenuView::Main);
            if pressed.contains(&KeyCode::ArrowUp) {
                selected = (selected + layout.buttons.len() - 1) % layout.buttons.len();
            }
            if pressed.contains(&KeyCode::ArrowDown) {
                selected = (selected + 1) % layout.buttons.len();
            }
            if let Some((x, y)) = mouse_pos {
                if let Some(index) = layout
                    .buttons
                    .iter()
                    .position(|&rect| point_in_rect(x, y, rect))
                {
                    selected = index;
                }
            }
            let clicked = click.then(|| {
                mouse_pos.and_then(|(x, y)| {
                    layout
                        .buttons
                        .iter()
                        .position(|&rect| point_in_rect(x, y, rect))
                })
            });
            let activate = clicked.flatten().or_else(|| {
                (pressed.contains(&KeyCode::Enter) || pressed.contains(&KeyCode::NumpadEnter))
                    .then_some(selected)
            });
            self.menu_state = match activate {
                Some(0) => MenuState::Closed,
                Some(1) => MenuState::Controls,
                _ => MenuState::Main { selected },
            };
        } else if self.menu_state == MenuState::Controls {
            let layout = menu_layout(w.min(OVERLAY_W), h.min(OVERLAY_H), MenuView::Controls);
            let clicked_back =
                click && mouse_pos.is_some_and(|(x, y)| point_in_rect(x, y, layout.buttons[0]));
            if clicked_back
                || pressed.contains(&KeyCode::Enter)
                || pressed.contains(&KeyCode::NumpadEnter)
            {
                self.menu_state = MenuState::Main { selected: 1 };
            }
        }

        self.grabbed = None;
        self.previous_mouse = None;
        true
    }

    fn draw_menu_frame(&mut self, w: usize, h: usize) {
        let overlay_spec = match self.menu_state {
            MenuState::Closed => None,
            MenuState::Main { selected } => Some((MenuView::Main, selected)),
            MenuState::Controls => Some((MenuView::Controls, 0)),
        };
        let overlay = overlay_spec.map(|(view, selected)| {
            let (sw, sh) = (w.min(OVERLAY_W), h.min(OVERLAY_H));
            self.overlay_pixels.resize(sw * sh, 0);
            self.overlay_pixels.fill(0);
            let layout = self
                .scene
                .draw_menu(&mut self.overlay_pixels, sw, sh, view, selected);
            Overlay {
                pixels: &self.overlay_pixels,
                stride: sw,
                rect: layout.panel,
            }
        });
        if let Some(gpu) = self.gpu.as_mut() {
            gpu.render(&FrameInput {
                circles: &self.circles,
                ambient: self.ambient,
                overlay,
                scale_factor: self.scale_factor,
            });
        }
    }
}

fn collect_fps_metadata(gpu_name: &str) -> FpsMetadata {
    let mut system = System::new();
    system.refresh_memory();

    let os_name = normalize_os_name(
        System::name().unwrap_or_else(|| match std::env::consts::OS {
            "macos" => "macOS".to_owned(),
            "windows" => "Windows".to_owned(),
            other => other.to_owned(),
        }),
    );
    let operating_system = match System::os_version().filter(|version| !version.is_empty()) {
        Some(version) => format!("{os_name} {version}"),
        None => os_name,
    };
    let architecture = match std::env::consts::ARCH {
        "aarch64" => "ARM64",
        "x86_64" => "x86_64",
        "x86" => "x86",
        "arm" => "ARM",
        other => other,
    };
    let total_memory = system.total_memory();
    let total_memory_gb = (total_memory > 0)
        .then(|| total_memory.saturating_add(512 * 1024 * 1024) / (1024 * 1024 * 1024));

    FpsMetadata {
        operating_system: format!("{operating_system} {architecture}"),
        gpu: if gpu_name.is_empty() {
            "Unknown GPU".to_owned()
        } else {
            gpu_name.to_owned()
        },
        total_memory_gb,
    }
}

fn normalize_os_name(os_name: String) -> String {
    if os_name == "Darwin" {
        "macOS/Darwin".to_owned()
    } else {
        os_name
    }
}

fn point_in_rect(x: f32, y: f32, rect: (usize, usize, usize, usize)) -> bool {
    x >= rect.0 as f32
        && y >= rect.1 as f32
        && x < rect.0.saturating_add(rect.2) as f32
        && y < rect.1.saturating_add(rect.3) as f32
}

fn square_resize_side(current: (usize, usize), previous: (usize, usize)) -> usize {
    if current.0.abs_diff(previous.0) >= current.1.abs_diff(previous.1) {
        current.0
    } else {
        current.1
    }
}

fn record_movements(
    history: &mut VecDeque<(Instant, usize)>,
    total: &mut usize,
    now: Instant,
    count: usize,
) {
    if count > 0 {
        history.push_back((now, count));
        *total = total.saturating_add(count);
    }
    while history
        .front()
        .is_some_and(|(at, _)| now.duration_since(*at) > Duration::from_secs(1))
    {
        if let Some((_, expired_count)) = history.pop_front() {
            *total = total.saturating_sub(expired_count);
        }
    }
}

fn circle_at(circles: &[Circle], x: f32, y: f32) -> Option<usize> {
    circles.iter().enumerate().rev().find_map(|(i, circle)| {
        let dx = x - circle.x;
        let dy = y - circle.y;
        // tiny lights get a more forgiving grab area
        let hit_radius = circle.radius + 0.5 + if circle.emissive { 6.0 } else { 0.0 };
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
    lights: bool,
) {
    let anchor_y = mouse_pos
        .and_then(|(x, y)| circle_at(circles, x, y).map(|i| circles[i].y))
        .or_else(|| mouse_pos.map(|(_, y)| y))
        .unwrap_or(0.0);
    let direction = if anchor_y < h / 2.0 { 1.0 } else { -1.0 };
    let mut previous = None;

    for _ in 0..count {
        let radius = if lights {
            LIGHT_RADIUS
        } else {
            fastrand::f32() * 14.0 + 18.0
        };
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
        circles.push(if lights {
            Circle::light(x, y, light::random_light_color())
        } else {
            let color = ((fastrand::u8(64..=255) as u32) << 16)
                | ((fastrand::u8(64..=255) as u32) << 8)
                | fastrand::u8(64..=255) as u32;
            Circle::new(x, y, radius, color)
        });
        previous = Some((x, y, radius));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_app() -> App {
        App {
            scene: Scene::new(),
            smacks: None,
            lighting: Lighting::new(),
            window: None,
            gpu: None,
            fps_metadata: None,
            scale_factor: 1.0,
            ambient: 1.0,
            size: (720, 720),
            focused: true,
            input: Input::default(),
            mouse_pos: None,
            circles: Vec::new(),
            world: World::default(),
            grabbed: None,
            grab_offset: (0.0, 0.0),
            previous_mouse: None,
            show_fps: false,
            menu_state: MenuState::Closed,
            last_frame: Instant::now(),
            overlay_pixels: Vec::new(),
            movement_history: VecDeque::new(),
            movements_last_second: 0,
        }
    }

    #[test]
    fn darwin_is_labeled_as_macos() {
        assert_eq!(normalize_os_name("Darwin".to_owned()), "macOS/Darwin");
        assert_eq!(normalize_os_name("Linux".to_owned()), "Linux");
    }

    #[test]
    fn escape_menu_opens_controls_and_returns_to_the_app() {
        let mut app = test_app();
        assert!(app.handle_menu_input(&[KeyCode::Escape], false, None, 720, 720));
        assert_eq!(app.menu_state, MenuState::Main { selected: 0 });

        assert!(app.handle_menu_input(&[KeyCode::ArrowDown], false, None, 720, 720));
        assert_eq!(app.menu_state, MenuState::Main { selected: 1 });
        assert!(app.handle_menu_input(&[KeyCode::Enter], false, None, 720, 720));
        assert_eq!(app.menu_state, MenuState::Controls);

        assert!(app.handle_menu_input(&[KeyCode::Escape], false, None, 720, 720));
        assert_eq!(app.menu_state, MenuState::Main { selected: 1 });
        assert!(app.handle_menu_input(&[KeyCode::Escape], false, None, 720, 720));
        assert_eq!(app.menu_state, MenuState::Closed);
    }

    #[test]
    fn window_resize_keeps_the_axis_the_user_changed() {
        assert_eq!(square_resize_side((800, 720), (720, 720)), 800);
        assert_eq!(square_resize_side((720, 800), (720, 720)), 800);
        assert_eq!(square_resize_side((680, 720), (720, 720)), 680);
    }

    #[test]
    fn movement_count_expires_samples_older_than_one_second() {
        let now = Instant::now();
        let mut history = VecDeque::new();
        let mut count = 0;
        record_movements(&mut history, &mut count, now - Duration::from_secs(2), 3);
        record_movements(&mut history, &mut count, now, 2);
        assert_eq!(count, 2);

        record_movements(&mut history, &mut count, now + Duration::from_secs(2), 1);
        assert_eq!(count, 1);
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
        spawn_circles(&mut circles, Some((250.0, 30.0)), 500.0, 800.0, 9, false);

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
    fn spawning_lights_makes_tiny_emissive_circles() {
        let mut circles = Vec::new();
        spawn_circles(&mut circles, Some((250.0, 30.0)), 500.0, 800.0, 9, true);
        assert_eq!(circles.len(), 9);
        assert!(circles
            .iter()
            .all(|c| c.emissive && c.radius == LIGHT_RADIUS));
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
