use fontdue::{Font, FontSettings};
use image::imageops::{self, FilterType};
use image::RgbImage;

pub const DEFAULT_SIZE: usize = 720;

const BG: [u8; 3] = [0x8f, 0xd1, 0x6a];
const INK: [u8; 3] = [0x1f, 0x4d, 0x0f];
const WHITE: [u8; 3] = [0xff, 0xff, 0xff];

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

    pub fn draw_fps(&self, fb: &mut [u32], w: usize, h: usize, fps: f64, frame_time_ms: f64, circles: usize, events: usize) {
        if w == 0 || h == 0 {
            return;
        }

        let text = format!("{fps:.1} FPS | {frame_time_ms:.1} ms | {circles} circles | {events} events");
        let font_size = 16.0;
        let Some(line_metrics) = self.font.horizontal_line_metrics(font_size) else {
            return;
        };
        let chars: Vec<char> = text.chars().collect();
        let mut pens = Vec::with_capacity(chars.len());
        let mut text_width = 0.0;
        for (i, &character) in chars.iter().enumerate() {
            pens.push(text_width);
            text_width += self.font.metrics(character, font_size).advance_width;
            if let Some(&next) = chars.get(i + 1) {
                text_width += self
                    .font
                    .horizontal_kern(character, next, font_size)
                    .unwrap_or(0.0);
            }
        }

        let (left, top, padding) = (8usize.min(w), 8usize.min(h), 6usize);
        let panel_width = (text_width.ceil() as usize + padding * 2).min(w - left);
        let panel_height = (line_metrics.new_line_size.ceil() as usize + padding * 2).min(h - top);
        for y in top..top + panel_height {
            for x in left..left + panel_width {
                fb[y * w + x] = pack(INK);
            }
        }

        let baseline = top as f32 + padding as f32 + line_metrics.ascent;
        for (&character, &pen) in chars.iter().zip(&pens) {
            let (metrics, bitmap) = self.font.rasterize(character, font_size);
            if metrics.width == 0 || metrics.height == 0 {
                continue;
            }
            let gx = (left as f32 + padding as f32 + pen).round() as isize + metrics.xmin as isize;
            let gy = baseline.round() as isize - metrics.ymin as isize - metrics.height as isize;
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
        let (w, h) = (240usize, 80usize);
        let mut fb = vec![0; w * h];
        scene.draw_fps(&mut fb, w, h, 29.9, 33.4, 12, 3);
        assert_eq!(fb[8 * w + 8], pack(INK));
        assert!(fb.iter().any(|&pixel| pixel == pack(WHITE)));
    }
}
