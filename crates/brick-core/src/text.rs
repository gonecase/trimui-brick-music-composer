//! 8x8 bitmap text (public-domain font8x8). Placeholder until we ship a TTF; it is crisp at
//! integer scales and needs no font files on the device.

use crate::canvas::{Canvas, Rgb};
use font8x8::{UnicodeFonts, BASIC_FONTS};

pub const GLYPH: u32 = 8;

/// Width in pixels of `s` at `scale`.
pub fn text_width(s: &str, scale: u32) -> u32 {
    s.chars().count() as u32 * GLYPH * scale
}

impl Canvas {
    /// Draw `s` with its top-left corner at (x, y). Returns the width drawn.
    pub fn text(&mut self, x: i32, y: i32, scale: u32, c: Rgb, s: &str) -> u32 {
        let (w, h) = (self.width() as i32, self.height() as i32);
        let scale = scale.max(1) as i32;
        let px = self.pixels_mut();
        let mut cx = x;
        for ch in s.chars() {
            let glyph = BASIC_FONTS.get(ch).or_else(|| BASIC_FONTS.get('?')).unwrap_or([0; 8]);
            for (row, bits) in glyph.iter().enumerate() {
                for col in 0..8 {
                    if bits & (1 << col) == 0 {
                        continue;
                    }
                    for dy in 0..scale {
                        let py = y + row as i32 * scale + dy;
                        if py < 0 || py >= h {
                            continue;
                        }
                        for dx in 0..scale {
                            let pxx = cx + col * scale + dx;
                            if pxx < 0 || pxx >= w {
                                continue;
                            }
                            let i = ((py * w + pxx) * 4) as usize;
                            px[i] = c.0;
                            px[i + 1] = c.1;
                            px[i + 2] = c.2;
                            px[i + 3] = 255;
                        }
                    }
                }
            }
            cx += 8 * scale;
        }
        (cx - x) as u32
    }
}
