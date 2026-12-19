use fontdue::{Font, FontSettings};
use image::imageops::{self, FilterType};
use image::RgbImage;

pub const DEFAULT_SIZE: usize = 720;

pub struct FpsMetadata {
    pub operating_system: String,
    pub gpu: String,
    pub total_memory_mb: Option<u64>,
}

pub type MenuRect = (usize, usize, usize, usize);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum MenuView {
    Main,
    Controls,
    Options,
}

pub struct MenuLayout {
    pub panel: MenuRect,
    pub buttons: Vec<MenuRect>,
}

const BG: [u8; 3] = [0x8f, 0xd1, 0x6a];
const INK: [u8; 3] = [0x1f, 0x4d, 0x0f];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];
const MENU_BUTTON: [u8; 3] = [0x3b, 0x72, 0x2a];
const MENU_SELECTED: [u8; 3] = [0x8f, 0xd1, 0x6a];
const MENU_CONTROLS: [&str; 9] = [
    "Space / Enter / click - smack",
    "C - add a circle",
    "Shift + C - add nine circles",
    "R - add a light",
    "Shift + R - add nine lights",
    "Drag a circle - pick up and throw",
    "F - toggle performance info",
    "P - clear circles and lights",
    "Escape - open menu / go back",
];

/// Largest UI scale. Keeps the widest UI (the 720 design-px controls bar) inside the
/// 2048px-wide overlay texture and the tallest panel inside its 1024px slot.
pub const MAX_UI_SCALE: f32 = 2.8;

/// UI scale for a scene of `side` physical pixels, relative to the 720px design size.
/// It follows the window, never the render scale.
pub fn ui_scale(side: usize) -> f32 {
    (side as f32 / DEFAULT_SIZE as f32).clamp(0.1, MAX_UI_SCALE)
}

pub const BAR_LABELS: [&str; 5] = ["Circle", "Light", "x9", "Clear", "Menu"];
const BAR_DESIGN_HEIGHT: f32 = 136.0;

/// Height in physical pixels of the on-screen controls bar under a scene of `side` px.
pub fn bar_height(side: usize) -> usize {
    px(BAR_DESIGN_HEIGHT, ui_scale(side))
}

/// Controls bar layout in window pixels: the bar sits at `y`, centred horizontally in
/// a window `window_w` wide. `panel` is the bar, `buttons` follow `BAR_LABELS`.
pub fn bar_layout(window_w: usize, y: usize, side: usize) -> MenuLayout {
    let ui = ui_scale(side);
    let height = bar_height(side);
    let width = px(DEFAULT_SIZE as f32, ui).min(window_w);
    let x0 = (window_w - width) / 2;
    let (margin, gap) = (px(12.0, ui), px(10.0, ui));
    let n = BAR_LABELS.len();
    let button_width = width.saturating_sub(2 * margin + gap * (n - 1)) / n;
    let button_height = height.saturating_sub(2 * margin);
    let buttons = (0..n)
        .map(|i| {
            (
                x0 + margin + i * (button_width + gap),
                y + margin,
                button_width,
                button_height,
            )
        })
        .collect();
    MenuLayout {
        panel: (x0, y, width, height),
        buttons,
    }
}

/// Scale a design-size (720px window) length by the menu UI scale.
fn px(value: f32, ui: f32) -> usize {
    (value * ui).round().max(0.0) as usize
}

/// Menu layout in window pixels. `ui` is the menu scale relative to the 720px design
/// size: it follows the window size and is independent of the render scale.
pub fn menu_layout(w: usize, h: usize, view: MenuView, ui: f32) -> MenuLayout {
    let panel_width = px(520.0, ui).min(w);
    let panel_height = match view {
        MenuView::Main => px(256.0, ui).min(h),
        MenuView::Controls => px(360.0, ui).min(h),
        MenuView::Options => px(320.0, ui).min(h),
    };
    let panel = (
        (w - panel_width) / 2,
        (h - panel_height) / 2,
        panel_width,
        panel_height,
    );
    let x = panel.0 + px(24.0, ui);
    let button_width = panel.2.saturating_sub(px(48.0, ui));
    let button_height = px(42.0, ui);
    let buttons = match view {
        MenuView::Main => [56.0, 108.0, 160.0]
            .iter()
            .map(|&y| (x, panel.1 + px(y, ui), button_width, button_height))
            .collect(),
        MenuView::Controls => vec![(
            x,
            panel.1 + px(60.0 + MENU_CONTROLS.len() as f32 * 24.0 + 8.0, ui),
            button_width,
            button_height,
        )],
        MenuView::Options => (0..4)
            .map(|index| {
                (
                    x,
                    panel.1 + px(64.0 + index as f32 * 48.0, ui),
                    button_width,
                    button_height,
                )
            })
            .collect(),
    };
    MenuLayout { panel, buttons }
}

const TITLE: &str = "Newphew";
const TITLE_SIZE: f32 = 0.14; // of the box side
const TITLE_BOTTOM: f32 = 0.06; // of the box side
const STROKE_RADIUS_PX: usize = 1; // a 2px stroke is centred on the outline
const SHADOW_OFFSET_PX: usize = 3;

/// Supersampling factor used while building the title's outline.
const SS: usize = 3;

static IMAGE: &[u8] = include_bytes!("../assets/newphew.png");
static FONT: &[u8] = include_bytes!("../assets/ComicRelief-Bold.ttf");

pub struct Scene {
    image: RgbImage,
    font: Font,
}

impl Scene {
    pub fn new() -> Self {
        let image = image::load_from_memory_with_format(IMAGE, image::ImageFormat::Png)
            .expect("embedded PNG must decode")
            .to_rgb8();
        let font =
            Font::from_bytes(FONT, FontSettings::default()).expect("embedded font must parse");
        Scene { image, font }
    }

    /// Render a full `w` x `h` frame (0x00RRGGBB pixels).
    pub fn render(&self, w: usize, h: usize) -> Vec<u32> {
        let mut fb = vec![pack(BG); w * h];
        if w == 0 || h == 0 {
            return fb;
        }
        let side = w.min(h);
        let x0 = (w - side) / 2;
        let y0 = (h - side) / 2;

        let scaled = imageops::resize(&self.image, side as u32, side as u32, FilterType::Lanczos3);
        for (y, row) in scaled.rows().enumerate() {
            let dst = &mut fb[(y0 + y) * w + x0..(y0 + y) * w + x0 + side];
            for (d, p) in dst.iter_mut().zip(row) {
                *d = pack(p.0);
            }
        }

        self.draw_title(&mut fb, w, h, side, y0);
        fb
    }

    pub fn draw_fps(
        &self,
        fb: &mut [u32],
        w: usize,
        h: usize,
        fps: f64,
        frame_time_ms: f64,
        circles: usize,
        lights: usize,
        movements: usize,
        output_size: (usize, usize),
        render_size: (usize, usize),
        render_scale_percent: u32,
        metadata: &FpsMetadata,
        ui: f32,
    ) -> Option<(usize, usize, usize, usize)> {
        if w == 0 || h == 0 {
            return None;
        }

        let lines = [
            format!("{fps:.1} FPS | {frame_time_ms:.1} ms"),
            format!("{circles} circles | {lights} lights | {movements} movements/sec"),
            metadata.operating_system.clone(),
            metadata.gpu.clone(),
            metadata.total_memory_mb.map_or_else(
                || "Memory unavailable".to_owned(),
                |memory| format!("Mem: {memory} MB"),
            ),
            format!(
                "Render: {} x {} @ {}%: ({} x {})",
                output_size.0, output_size.1, render_scale_percent, render_size.0, render_size.1
            ),
        ];
        let font_size = 14.0 * ui;
        let Some(line_metrics) = self.font.horizontal_line_metrics(font_size) else {
            return None;
        };
        let mut line_data = Vec::with_capacity(lines.len());
        let mut text_width = 0.0_f32;
        for line in lines {
            let chars: Vec<char> = line.chars().collect();
            let mut pens = Vec::with_capacity(chars.len());
            let mut width = 0.0;
            for (i, &character) in chars.iter().enumerate() {
                pens.push(width);
                width += self.font.metrics(character, font_size).advance_width;
                if let Some(&next) = chars.get(i + 1) {
                    width += self
                        .font
                        .horizontal_kern(character, next, font_size)
                        .unwrap_or(0.0);
                }
            }
            text_width = text_width.max(width);
            line_data.push((chars, pens));
        }

        let (left, top, padding) = (px(8.0, ui).min(w), px(8.0, ui).min(h), px(6.0, ui));
        let panel_width = (text_width.ceil() as usize + padding * 2).min(w - left);
        let line_height = line_metrics.new_line_size.ceil() as usize;
        let panel_height = (line_height * line_data.len() + padding * 2).min(h - top);
        for y in top..top + panel_height {
            for x in left..left + panel_width {
                fb[y * w + x] = pack(INK);
            }
        }

        for (line_index, (chars, pens)) in line_data.iter().enumerate() {
            let baseline = top as f32
                + padding as f32
                + line_index as f32 * line_metrics.new_line_size
                + line_metrics.ascent;
            for (&character, &pen) in chars.iter().zip(pens) {
                let (metrics, bitmap) = self.font.rasterize(character, font_size);
                if metrics.width == 0 || metrics.height == 0 {
                    continue;
                }
                let gx =
                    (left as f32 + padding as f32 + pen).round() as isize + metrics.xmin as isize;
                let gy =
                    baseline.round() as isize - metrics.ymin as isize - metrics.height as isize;
                for row in 0..metrics.height {
                    let y = gy + row as isize;
                    if y < top as isize || y >= (top + panel_height) as isize {
                        continue;
                    }
                    for col in 0..metrics.width {
                        let x = gx + col as isize;
                        if x < left as isize || x >= (left + panel_width) as isize {
                            continue;
                        }
                        let alpha = bitmap[row * metrics.width + col] as f32 / 255.0;
                        if alpha == 0.0 {
                            continue;
                        }
                        let pixel = &mut fb[y as usize * w + x as usize];
                        let mut color = unpack(*pixel);
                        blend(&mut color, WHITE, alpha);
                        *pixel = pack_f(color);
                    }
                }
            }
        }
        Some((left, top, panel_width, panel_height))
    }

    /// Draw the menu panel into `fb` (a `w` x `h` buffer holding just the panel, with
    /// the panel's top-left at (0, 0)). `window` is the size of the window the panel is
    /// centred in; the returned layout is in window coordinates.
    pub fn draw_menu(
        &self,
        fb: &mut [u32],
        w: usize,
        h: usize,
        view: MenuView,
        selected: usize,
        output_size: (usize, usize),
        active_scale_percent: u32,
        window: (usize, usize),
        ui: f32,
    ) -> MenuLayout {
        let layout = menu_layout(window.0, window.1, view, ui);
        let (ox, oy) = (layout.panel.0, layout.panel.1);
        let local = |rect: MenuRect| (rect.0 - ox, rect.1 - oy, rect.2, rect.3);
        let panel = local(layout.panel);
        let buttons: Vec<MenuRect> = layout.buttons.iter().map(|&r| local(r)).collect();

        fill_rect(fb, w, h, panel, pack(INK));
        fill_rect(
            fb,
            w,
            h,
            (panel.0, panel.1, panel.2, px(2.0, ui).max(1)),
            pack(MENU_SELECTED),
        );
        let centre_x = panel.0 as f32 + panel.2 as f32 / 2.0;
        let (title_size, text_size) = (24.0 * ui, 14.0 * ui);

        match view {
            MenuView::Main => {
                self.draw_text(
                    fb,
                    w,
                    h,
                    "Paused",
                    title_size,
                    centre_x,
                    18.0 * ui,
                    WHITE,
                    true,
                );
                for (index, label) in ["Back to newphew app", "View controls", "Options"]
                    .iter()
                    .enumerate()
                {
                    self.draw_menu_button(fb, w, h, buttons[index], label, index == selected, ui);
                }
            }
            MenuView::Controls => {
                self.draw_text(
                    fb,
                    w,
                    h,
                    "Controls",
                    title_size,
                    centre_x,
                    18.0 * ui,
                    WHITE,
                    true,
                );
                for (index, label) in MENU_CONTROLS.iter().enumerate() {
                    self.draw_text(
                        fb,
                        w,
                        h,
                        label,
                        text_size,
                        24.0 * ui,
                        (60.0 + index as f32 * 24.0) * ui,
                        WHITE,
                        false,
                    );
                }
                self.draw_menu_button(fb, w, h, buttons[0], "Back to menu", selected == 0, ui);
            }
            MenuView::Options => {
                self.draw_text(
                    fb,
                    w,
                    h,
                    "Options",
                    title_size,
                    centre_x,
                    16.0 * ui,
                    WHITE,
                    true,
                );
                self.draw_text(
                    fb,
                    w,
                    h,
                    &format!("Current render scale: {active_scale_percent}%"),
                    text_size,
                    24.0 * ui,
                    44.0 * ui,
                    WHITE,
                    false,
                );
                let labels = [50, 75, 100].map(|percent| {
                    let render_width =
                        (output_size.0 as f64 * percent as f64 / 100.0).round() as usize;
                    let render_height =
                        (output_size.1 as f64 * percent as f64 / 100.0).round() as usize;
                    format!(
                        "{} x {} @ {}%: ({} x {})",
                        output_size.0, output_size.1, percent, render_width, render_height
                    )
                });
                for (index, label) in labels.iter().enumerate() {
                    self.draw_menu_button(fb, w, h, buttons[index], label, index == selected, ui);
                }
                self.draw_menu_button(fb, w, h, buttons[3], "Back to menu", selected == 3, ui);
            }
        }
        layout
    }

    /// Draw the controls bar into `fb` (a buffer holding just the bar, `layout.panel`
    /// sized). `layout` is in window coordinates; `lit` buttons are drawn highlighted.
    pub fn draw_bar(
        &self,
        fb: &mut [u32],
        layout: &MenuLayout,
        lit: impl Fn(usize) -> bool,
        ui: f32,
    ) {
        let (ox, oy, w, h) = layout.panel;
        fill_rect(fb, w, h, (0, 0, w, h), pack(INK));
        fill_rect(fb, w, h, (0, 0, w, px(2.0, ui).max(1)), pack(MENU_SELECTED));
        let size = 20.0 * ui;
        let line_height = self
            .font
            .horizontal_line_metrics(size)
            .map_or(size, |m| m.new_line_size);
        for (index, label) in BAR_LABELS.iter().enumerate() {
            let rect = layout.buttons[index];
            let rect = (rect.0 - ox, rect.1 - oy, rect.2, rect.3);
            let selected = lit(index);
            fill_rect(
                fb,
                w,
                h,
                rect,
                pack(if selected { MENU_SELECTED } else { MENU_BUTTON }),
            );
            self.draw_text(
                fb,
                w,
                h,
                label,
                size,
                rect.0 as f32 + rect.2 as f32 / 2.0,
                rect.1 as f32 + (rect.3 as f32 - line_height) / 2.0,
                if selected { INK } else { WHITE },
                true,
            );
        }
    }

    fn draw_menu_button(
        &self,
        fb: &mut [u32],
        w: usize,
        h: usize,
        rect: MenuRect,
        label: &str,
        selected: bool,
        ui: f32,
    ) {
        let background = if selected { MENU_SELECTED } else { MENU_BUTTON };
        fill_rect(fb, w, h, rect, pack(background));
        self.draw_text(
            fb,
            w,
            h,
            label,
            18.0 * ui,
            rect.0 as f32 + rect.2 as f32 / 2.0,
            rect.1 as f32 + 9.0 * ui,
            if selected { INK } else { WHITE },
            true,
        );
    }

    fn draw_text(
        &self,
        fb: &mut [u32],
        w: usize,
        h: usize,
        text: &str,
        font_size: f32,
        x: f32,
        y: f32,
        color: [u8; 3],
        centered: bool,
    ) {
        let Some(line_metrics) = self.font.horizontal_line_metrics(font_size) else {
            return;
        };
        let chars: Vec<char> = text.chars().collect();
        let mut pens = Vec::with_capacity(chars.len());
        let mut text_width = 0.0;
        for (index, &character) in chars.iter().enumerate() {
            pens.push(text_width);
            text_width += self.font.metrics(character, font_size).advance_width;
            if let Some(&next) = chars.get(index + 1) {
                text_width += self
                    .font
                    .horizontal_kern(character, next, font_size)
                    .unwrap_or(0.0);
            }
        }
        let left = if centered { x - text_width / 2.0 } else { x };
        let baseline = y + line_metrics.ascent;
        for (&character, &pen) in chars.iter().zip(&pens) {
            let (metrics, bitmap) = self.font.rasterize(character, font_size);
            if metrics.width == 0 || metrics.height == 0 {
                continue;
            }
            let gx = (left + pen).round() as isize + metrics.xmin as isize;
            let gy = baseline.round() as isize - metrics.ymin as isize - metrics.height as isize;
            for row in 0..metrics.height {
                let py = gy + row as isize;
                if py < 0 || py >= h as isize {
                    continue;
                }
                for col in 0..metrics.width {
                    let px = gx + col as isize;
                    if px < 0 || px >= w as isize {
                        continue;
                    }
                    let alpha = bitmap[row * metrics.width + col] as f32 / 255.0;
                    if alpha == 0.0 {
                        continue;
                    }
                    let pixel = &mut fb[py as usize * w + px as usize];
                    let mut destination = unpack(*pixel);
                    blend(&mut destination, color, alpha);
                    *pixel = pack_f(destination);
                }
            }
        }
    }

    fn draw_title(&self, fb: &mut [u32], w: usize, h: usize, side: usize, y0: usize) {
        let ss = SS as f32;
        let big = side as f32 * TITLE_SIZE * ss; // font size in supersampled pixels
        let Some(lm) = self.font.horizontal_line_metrics(big) else {
            return;
        };

        // Line box ends TITLE_BOTTOM above the box bottom; the baseline sits
        // below the half-leading plus the ascent.
        let line_bottom = y0 as f32 + side as f32 * (1.0 - TITLE_BOTTOM);
        let line_h = lm.new_line_size / ss;
        let baseline = line_bottom - line_h + lm.line_gap / ss / 2.0 + lm.ascent / ss;
        let ascent = lm.ascent / ss;
        let descent = -lm.descent / ss;

        // Pen positions (supersampled px) with kerning, then centre in the window.
        let chars: Vec<char> = TITLE.chars().collect();
        let mut pens = Vec::with_capacity(chars.len());
        let mut pen = 0.0f32;
        for (i, &c) in chars.iter().enumerate() {
            pens.push(pen);
            pen += self.font.metrics(c, big).advance_width;
            if let Some(&next) = chars.get(i + 1) {
                pen += self.font.horizontal_kern(c, next, big).unwrap_or(0.0);
            }
        }
        let total = pen / ss;
        let text_left = w as f32 / 2.0 - total / 2.0;

        // Work only on the strip around the text.
        let pad = (STROKE_RADIUS_PX + SHADOW_OFFSET_PX + 2) as isize;
        let rx0 = (text_left.floor() as isize - pad).max(0);
        let rx1 = ((text_left + total).ceil() as isize + pad).min(w as isize);
        let ry0 = ((baseline - ascent).floor() as isize - pad).max(0);
        let ry1 = ((baseline + descent).ceil() as isize + pad).min(h as isize);
        if rx1 <= rx0 || ry1 <= ry0 {
            return;
        }
        let (rx0, rx1, ry0, ry1) = (rx0 as usize, rx1 as usize, ry0 as usize, ry1 as usize);
        let (mw, mh) = ((rx1 - rx0) * SS, (ry1 - ry0) * SS);

        // Coverage mask of the glyphs.
        let mut mask = vec![0u8; mw * mh];
        for (&c, &pen) in chars.iter().zip(&pens) {
            let (m, bitmap) = self.font.rasterize(c, big);
            if m.width == 0 || m.height == 0 {
                continue;
            }
            let gx = (text_left * ss + pen - (rx0 * SS) as f32).round() as isize + m.xmin as isize;
            let gy = ((baseline - ry0 as f32) * ss).round() as isize
                - m.ymin as isize
                - m.height as isize;
            for row in 0..m.height {
                let y = gy + row as isize;
                if y < 0 || y >= mh as isize {
                    continue;
                }
                for col in 0..m.width {
                    let x = gx + col as isize;
                    if x < 0 || x >= mw as isize {
                        continue;
                    }
                    let v = bitmap[row * m.width + col];
                    let dst = &mut mask[y as usize * mw + x as usize];
                    *dst = (*dst).max(v);
                }
            }
        }

        // Stroke band = dilate(mask) painted dark, then erode(mask) painted white.
        let r = STROKE_RADIUS_PX * SS;
        let dilated = morph(&mask, mw, mh, r, true);
        let eroded = morph(&mask, mw, mh, r, false);
        let off = (SHADOW_OFFSET_PX * SS) as isize;
        let norm = 255.0 * (SS * SS) as f32;

        for py in 0..(ry1 - ry0) {
            for px in 0..(rx1 - rx0) {
                let (mut d, mut e, mut s) = (0u32, 0u32, 0u32);
                for sy in 0..SS {
                    for sx in 0..SS {
                        let mx = (px * SS + sx) as isize;
                        let my = (py * SS + sy) as isize;
                        d += dilated[my as usize * mw + mx as usize] as u32;
                        e += eroded[my as usize * mw + mx as usize] as u32;
                        let (hx, hy) = (mx - off, my - off);
                        if hx >= 0 && hy >= 0 {
                            s += dilated[hy as usize * mw + hx as usize] as u32;
                        }
                    }
                }
                if d == 0 && s == 0 {
                    continue;
                }
                let dst = &mut fb[(ry0 + py) * w + rx0 + px];
                let mut c = unpack(*dst);
                blend(&mut c, INK, s as f32 / norm); // shadow
                blend(&mut c, INK, d as f32 / norm); // outline
                blend(&mut c, WHITE, e as f32 / norm); // fill
                *dst = pack_f(c);
            }
        }
    }
}

/// Grayscale dilate (`max == true`) or erode over a disc of radius `r`.
fn morph(src: &[u8], w: usize, h: usize, r: usize, max: bool) -> Vec<u8> {
    let ri = r as isize;
    let mut offsets = Vec::new();
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            if dx * dx + dy * dy <= ri * ri {
                offsets.push((dx, dy));
            }
        }
    }
    let mut out = vec![0u8; w * h];
    for y in 0..h as isize {
        for x in 0..w as isize {
            let mut acc = if max { 0u8 } else { 255u8 };
            for &(dx, dy) in &offsets {
                let (sx, sy) = (x + dx, y + dy);
                let v = if sx < 0 || sy < 0 || sx >= w as isize || sy >= h as isize {
                    0
                } else {
                    src[sy as usize * w + sx as usize]
                };
                acc = if max { acc.max(v) } else { acc.min(v) };
            }
            out[y as usize * w + x as usize] = acc;
        }
    }
    out
}

#[inline]
fn blend(dst: &mut [f32; 3], src: [u8; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    for i in 0..3 {
        dst[i] += (src[i] as f32 - dst[i]) * a;
    }
}

#[inline]
fn pack(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

#[inline]
fn pack_f(c: [f32; 3]) -> u32 {
    pack([c[0].round() as u8, c[1].round() as u8, c[2].round() as u8])
}

fn fill_rect(fb: &mut [u32], stride: usize, height: usize, rect: MenuRect, color: u32) {
    let x0 = rect.0.min(stride);
    let y0 = rect.1.min(height);
    let x1 = rect.0.saturating_add(rect.2).min(stride);
    let y1 = rect.1.saturating_add(rect.3).min(height);
    for y in y0..y1 {
        fb[y * stride + x0..y * stride + x1].fill(color);
    }
}

#[inline]
fn unpack(p: u32) -> [f32; 3] {
    [
        ((p >> 16) & 0xFF) as f32,
        ((p >> 8) & 0xFF) as f32,
        (p & 0xFF) as f32,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_has_expected_shape() {
        let scene = Scene::new();
        for (w, h) in [(720, 720), (900, 500), (400, 800), (1, 1)] {
            let fb = scene.render(w, h);
            assert_eq!(fb.len(), w * h);
            assert!(fb.iter().all(|&p| p <= 0x00FF_FFFF));
        }
        assert!(scene.render(0, 0).is_empty());
    }

    #[test]
    fn letterbox_uses_background_colour() {
        let scene = Scene::new();
        let fb = scene.render(1000, 500);
        assert_eq!(fb[0], pack(BG));
        assert_eq!(fb[499 * 1000 + 999], pack(BG));
    }

    #[test]
    fn title_is_drawn() {
        let scene = Scene::new();
        let (w, h) = (720usize, 720usize);
        let fb = scene.render(w, h);
        // Bottom strip should contain both the white fill and the dark outline.
        let strip = &fb[(h * 78 / 100) * w..(h * 96 / 100) * w];
        assert!(strip.contains(&pack(WHITE)), "no white title fill found");
        assert!(strip.contains(&pack(INK)), "no title outline found");
    }

    #[test]
    fn fps_overlay_draws_a_panel_and_text() {
        let scene = Scene::new();
        let (w, h) = (240usize, 160usize);
        let mut fb = vec![0; w * h];
        let metadata = FpsMetadata {
            operating_system: "macOS 27.3 ARM64".to_owned(),
            gpu: "Apple M4".to_owned(),
            total_memory_mb: Some(32 * 1024),
        };
        scene.draw_fps(
            &mut fb,
            w,
            h,
            29.9,
            33.4,
            12,
            2,
            24,
            (1080, 1080),
            (720, 720),
            67,
            &metadata,
            1.0,
        );
        assert_eq!(fb[8 * w + 8], pack(INK));
        assert_eq!(fb[100 * w + 8], pack(INK));
        assert!(fb.iter().any(|&pixel| pixel == pack(WHITE)));
    }

    #[test]
    fn pause_menu_is_centered_and_controls_fit() {
        let scene = Scene::new();
        let (w, h) = (720usize, 720usize);
        let mut fb = vec![0; w * h];
        let main = scene.draw_menu(
            &mut fb,
            w,
            h,
            MenuView::Main,
            0,
            (1080, 1080),
            100,
            (w, h),
            1.0,
        );
        assert_eq!(main.panel, (100, 232, 520, 256));
        assert_eq!(main.buttons.len(), 3);

        let controls = scene.draw_menu(
            &mut fb,
            w,
            h,
            MenuView::Controls,
            0,
            (1080, 1080),
            100,
            (w, h),
            1.0,
        );
        assert_eq!(controls.panel, (100, 180, 520, 360));
        assert_eq!(controls.buttons.len(), 1);

        let options = scene.draw_menu(
            &mut fb,
            w,
            h,
            MenuView::Options,
            0,
            (1080, 1080),
            50,
            (w, h),
            1.0,
        );
        assert_eq!(options.panel, (100, 200, 520, 320));
        assert_eq!(options.buttons.len(), 4);
        assert!(fb.contains(&pack(WHITE)));
    }
}
