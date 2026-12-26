use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Mix `self` towards `other`; `t` = 0 gives `self`, 1 gives `other`.
    pub fn mix(self, other: Rgb, t: f32) -> Rgb {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }
}

/// RGBA drawing surface. Pixel bytes are R, G, B, A (opaque), matching SDL's ABGR8888
/// texture format on little-endian machines.
pub struct Canvas {
    pm: Pixmap,
}

fn paint(c: Rgb) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c.0, c.1, c.2, 255);
    p.anti_alias = true;
    p
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Self {
        Self { pm: Pixmap::new(w, h).expect("canvas size") }
    }

    pub fn width(&self) -> u32 {
        self.pm.width()
    }

    pub fn height(&self) -> u32 {
        self.pm.height()
    }

    pub fn pixels(&self) -> &[u8] {
        self.pm.data()
    }

    pub(crate) fn pixels_mut(&mut self) -> &mut [u8] {
        self.pm.data_mut()
    }

    pub fn clear(&mut self, c: Rgb) {
        self.pm.fill(tiny_skia::Color::from_rgba8(c.0, c.1, c.2, 255));
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb) {
        if let Some(r) = Rect::from_xywh(x, y, w, h) {
            let mut p = paint(c);
            p.anti_alias = false;
            self.pm.fill_rect(r, &p, Transform::identity(), None);
        }
    }

    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Rgb) {
        let mut pb = PathBuilder::new();
        pb.move_to(x0, y0);
        pb.line_to(x1, y1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke { width, ..Stroke::default() };
            self.pm.stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
        }
    }

    /// Curve from (x0, y0) to (x1, y1), pulled towards (cx, cy).
    #[allow(clippy::too_many_arguments)]
    pub fn curve(&mut self, x0: f32, y0: f32, cx: f32, cy: f32, x1: f32, y1: f32, width: f32, c: Rgb) {
        let mut pb = PathBuilder::new();
        pb.move_to(x0, y0);
        pb.quad_to(cx, cy, x1, y1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke { width, ..Stroke::default() };
            self.pm.stroke_path(&path, &paint(c), &stroke, Transform::identity(), None);
        }
    }

    /// Ellipse centred at (cx, cy), rotated by `deg`. `stroke` = None fills it.
    #[allow(clippy::too_many_arguments)]
    pub fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, deg: f32, c: Rgb, stroke: Option<f32>) {
        let Some(r) = Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0) else { return };
        let Some(path) = PathBuilder::from_oval(r) else { return };
        let t = Transform::from_rotate_at(deg, cx, cy);
        match stroke {
            None => self.pm.fill_path(&path, &paint(c), FillRule::Winding, t, None),
            Some(width) => {
                let s = Stroke { width, ..Stroke::default() };
                self.pm.stroke_path(&path, &paint(c), &s, t, None)
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Rgb) {
        self.ellipse(cx, cy, r, r, 0.0, c, None);
    }

    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> Result<(), String> {
        if let Some(dir) = path.as_ref().parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        self.pm.save_png(path).map_err(|e| e.to_string())
    }
}
