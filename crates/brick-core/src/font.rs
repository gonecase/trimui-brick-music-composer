//! TrueType/OpenType text with `fontdue`, plus a glyph cache so each glyph is rasterized once
//! per size. Fonts are embedded in the binary (no files to find on the device).
//!
//! - `ui()` / `ui_bold()`: Atkinson Hyperlegible (SIL OFL), made for low-vision readability.
//! - `music()`: Bravura (SIL OFL), the SMuFL reference music font. Glyphs are at SMuFL code
//!   points (U+E000..), and 1 em = 4 staff spaces, so draw at `px = 4 * staff_space`.

use crate::canvas::{Canvas, Rgb};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

type Glyph = Arc<(fontdue::Metrics, Vec<u8>)>;

pub struct Font {
    inner: fontdue::Font,
    cache: Mutex<HashMap<(char, u32), Glyph>>,
}

impl Font {
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let inner = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).expect("font data");
        Self { inner, cache: Mutex::new(HashMap::new()) }
    }

    fn glyph(&self, ch: char, px: f32) -> Glyph {
        let key = (ch, (px * 4.0).round() as u32); // quarter-pixel size steps
        let mut cache = self.cache.lock().unwrap();
        cache.entry(key).or_insert_with(|| Arc::new(self.inner.rasterize(ch, key.1 as f32 / 4.0))).clone()
    }

    /// Distance from the top of a line to the baseline.
    pub fn ascent(&self, px: f32) -> f32 {
        self.inner.horizontal_line_metrics(px).map(|m| m.ascent).unwrap_or(px * 0.8)
    }

    pub fn has(&self, ch: char) -> bool {
        self.inner.lookup_glyph_index(ch) != 0
    }

    /// Width of `s` at `px`.
    pub fn measure(&self, px: f32, s: &str) -> f32 {
        s.chars().map(|c| self.inner.metrics(c, px).advance_width).sum()
    }

    /// Ink box of one glyph relative to its origin: (x_min, y_top, width, height), y down.
    pub fn glyph_box(&self, ch: char, px: f32) -> (f32, f32, f32, f32) {
        let m = self.inner.metrics(ch, px);
        (m.xmin as f32, -(m.ymin as f32 + m.height as f32), m.width as f32, m.height as f32)
    }
}

static UI: OnceLock<Font> = OnceLock::new();
static UI_BOLD: OnceLock<Font> = OnceLock::new();
static MUSIC: OnceLock<Font> = OnceLock::new();

pub fn ui() -> &'static Font {
    UI.get_or_init(|| Font::from_bytes(include_bytes!("../../../assets/fonts/AtkinsonHyperlegible-Regular.ttf")))
}

pub fn ui_bold() -> &'static Font {
    UI_BOLD.get_or_init(|| Font::from_bytes(include_bytes!("../../../assets/fonts/AtkinsonHyperlegible-Bold.ttf")))
}

pub fn music() -> &'static Font {
    MUSIC.get_or_init(|| Font::from_bytes(include_bytes!("../../../assets/fonts/Bravura.otf")))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

impl Canvas {
    /// Draw one glyph with its origin at (x, baseline_y).
    pub fn glyph(&mut self, font: &Font, px: f32, x: f32, baseline_y: f32, c: Rgb, ch: char) {
        let g = font.glyph(ch, px);
        let (m, bitmap) = (&g.0, &g.1);
        let left = x.round() as i32 + m.xmin;
        let top = baseline_y.round() as i32 - m.ymin - m.height as i32;
        self.blend_mask(left, top, m.width, m.height, bitmap, c);
    }

    /// Draw `s` with the top of the line at `y`. Returns the width drawn.
    pub fn draw_text(&mut self, font: &Font, px: f32, x: f32, y: f32, c: Rgb, s: &str) -> f32 {
        let baseline = y + font.ascent(px);
        let mut pen = x;
        for ch in s.chars() {
            self.glyph(font, px, pen, baseline, c, ch);
            pen += font.glyph(ch, px).0.advance_width;
        }
        pen - x
    }

    /// Aligned text: `x` is the left edge, centre or right edge.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_aligned(&mut self, font: &Font, px: f32, x: f32, y: f32, align: Align, c: Rgb, s: &str) -> f32 {
        let w = font.measure(px, s);
        let x = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        self.draw_text(font, px, x, y, c, s)
    }

    /// Blend an 8-bit coverage mask in colour `c` at (left, top).
    fn blend_mask(&mut self, left: i32, top: i32, w: usize, h: usize, mask: &[u8], c: Rgb) {
        let (cw, ch) = (self.width() as i32, self.height() as i32);
        let px = self.pixels_mut();
        for row in 0..h as i32 {
            let y = top + row;
            if y < 0 || y >= ch {
                continue;
            }
            for col in 0..w as i32 {
                let x = left + col;
                if x < 0 || x >= cw {
                    continue;
                }
                let a = mask[(row * w as i32 + col) as usize] as u32;
                if a == 0 {
                    continue;
                }
                let i = ((y * cw + x) * 4) as usize;
                let mix = |d: u8, s: u8| ((d as u32 * (255 - a) + s as u32 * a + 127) / 255) as u8;
                px[i] = mix(px[i], c.0);
                px[i + 1] = mix(px[i + 1], c.1);
                px[i + 2] = mix(px[i + 2], c.2);
                px[i + 3] = 255;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_load_and_have_glyphs() {
        assert!(ui().has('A'));
        assert!(ui_bold().has('7'));
        assert!(music().has('\u{E050}'), "Bravura G clef");
        assert!(music().has('\u{E4E5}'), "Bravura quarter rest");
        assert!(music().has('\u{E052}'), "Bravura treble clef 8vb");
        assert!(ui().measure(32.0, "Hello") > 50.0);
    }

    #[test]
    fn text_draws_pixels() {
        let mut c = Canvas::new(200, 60);
        c.clear(Rgb(0, 0, 0));
        let w = c.draw_text(ui(), 32.0, 4.0, 4.0, Rgb(255, 255, 255), "Brick");
        assert!(w > 40.0);
        assert!(c.pixels().chunks_exact(4).any(|p| p[0] > 200));
    }
}
