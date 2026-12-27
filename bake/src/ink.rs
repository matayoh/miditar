//! Lettering: printed words from a font, and the Miditar script, drawn by hand as pen strokes.
use ab_glyph::{Font, FontVec, PxScale, ScaleFont, VariableFont};

const FINE: f32 = 5.0;
/// Paint coverage over a rectangle of the panel.
pub struct Ink { x: f32, y: f32, w: usize, h: usize, px: Vec<f32> }
pub fn font(name: &str, weight: f32) -> FontVec {
    let mut f = FontVec::try_from_vec(std::fs::read(format!("C:/Windows/Fonts/{name}")).unwrap()).unwrap();
    if weight > 0.0 { f.set_variation(b"wght", weight); }
    f
}
impl Ink {
    pub fn new(a: [f32; 4]) -> Ink { let (w, h) = ((a[2] * FINE) as usize, (a[3] * FINE) as usize); Ink { x: a[0], y: a[1], w, h, px: vec![0.0; w * h] } }
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = ((x - self.x) * FINE - 0.5, (y - self.y) * FINE - 0.5);
        if x < 0.0 || y < 0.0 { return 0.0; }
        let (i, j) = (x as usize, y as usize);
        if i + 1 >= self.w || j + 1 >= self.h { return 0.0; }
        let (u, v) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| self.px[j * self.w + i];
        (p(i, j) * (1.0 - u) + p(i + 1, j) * u) * (1.0 - v) + (p(i, j + 1) * (1.0 - u) + p(i + 1, j + 1) * u) * v
    }
    fn put(&mut self, i: i32, j: i32, c: f32) { if i >= 0 && j >= 0 && (i as usize) < self.w && (j as usize) < self.h { let p = &mut self.px[j as usize * self.w + i as usize]; *p = p.max(c); } }
    /// Centred on `cx`, sitting on the baseline `y`. `gap` is extra room between letters.
    pub fn word(&mut self, f: &FontVec, text: &str, cx: f32, y: f32, size: f32, gap: f32) {
        let s = f.as_scaled(PxScale::from(size * FINE));
        let gap = gap * FINE;
        let wide: f32 = text.chars().map(|c| s.h_advance(f.glyph_id(c)) + gap).sum::<f32>() - gap;
        let mut x = (cx - self.x) * FINE - wide / 2.0;
        for c in text.chars() {
            let id = f.glyph_id(c);
            if let Some(o) = f.outline_glyph(id.with_scale_and_position(size * FINE, ab_glyph::point(x, (y - self.y) * FINE))) {
                let b = o.px_bounds();
                o.draw(|i, j, c| self.put(b.min.x as i32 + i as i32, b.min.y as i32 + j as i32, c));
            }
            x += s.h_advance(id) + gap;
        }
    }
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), wide: f32) {
        let r = wide / 2.0;
        let lo = ((a.0.min(b.0) - r - 1.0 - self.x) * FINE, (a.1.min(b.1) - r - 1.0 - self.y) * FINE);
        let hi = ((a.0.max(b.0) + r + 1.0 - self.x) * FINE, (a.1.max(b.1) + r + 1.0 - self.y) * FINE);
        for j in lo.1 as i32..=hi.1 as i32 { for i in lo.0 as i32..=hi.0 as i32 {
            let (x, y) = (self.x + (i as f32 + 0.5) / FINE, self.y + (j as f32 + 0.5) / FINE);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
            let d = ((x - a.0 - dx * t).powi(2) + (y - a.1 - dy * t).powi(2)).sqrt() - r;
            self.put(i, j, (0.5 - d * FINE).clamp(0.0, 1.0));
        } }
    }
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, from: f32, to: f32, wide: f32) {
        let p = |a: f32| (cx + r * a.to_radians().sin(), cy - r * a.to_radians().cos());
        let n = ((to - from).abs() / 3.0).ceil() as i32;
        for k in 0..n { self.line(p(from + (to - from) * k as f32 / n as f32), p(from + (to - from) * (k + 1) as f32 / n as f32), wide); }
    }
}

/// Pen strokes of the word, baseline at 0, letters about 35 high and the word 150 long.
pub struct Script(Vec<(f32, f32, f32)>, Vec<usize>);
impl Script {
    pub fn new() -> Script {
        let strokes: &[&[(f32, f32)]] = &[
            &[(-7., -8.), (-5., -1.), (1., -2.), (6., -14.), (11., -33.), (12.5, -33.), (14., -20.), (17., -5.), (19., -7.), (25., -24.), (30., -34.), (31., -32.), (30., -16.), (31., -2.), (35., -1.), (40., -9.), (44., -17.)],
            &[(44., -18.), (43., -8.), (44.5, -1.), (48., -1.), (53., -8.)],
            &[(66., -15.), (61., -18.), (55., -14.), (52.5, -6.), (55., -0.5), (60., -2.), (65., -11.), (68., -22.), (71., -37.)],
            &[(71., -37.), (67., -18.), (66., -5.), (68.5, -0.5), (73., -4.), (79., -17.)],
            &[(79., -18.), (78., -8.), (79.5, -1.), (83., -1.), (88., -8.), (95., -22.), (98., -32.)],
            &[(98., -32.), (94., -14.), (94., -3.), (97.5, -0.5), (102., -5.)],
            &[(86., -20.5), (95., -22.), (107., -23.5)],
            &[(115., -15.), (110., -18.), (104.5, -14.), (102., -6.), (104.5, -0.5), (109., -2.), (114., -10.), (117., -18.)],
            &[(117., -18.), (115., -8.), (116.5, -1.), (120., -1.), (125., -8.), (130., -20.)],
            &[(130., -20.), (131.5, -16.5), (136., -16.5), (138.5, -17.), (136., -8.), (137., -1.), (142., -0.5), (150., -7.), (157., -13.)],
            &[(150., 8.), (110., 5.), (60., 6.5), (20., 10.)],
        ];
        let mut out = Vec::new();
        let mut ends = Vec::new();
        for (k, s) in strokes.iter().enumerate() {
            let n = s.len();
            let g = |i: i32| s[i.clamp(0, n as i32 - 1) as usize];
            for i in 0..n as i32 - 1 {
                let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
                let steps = 7;
                for q in 0..steps + (i == n as i32 - 2) as i32 {
                    let t = q as f32 / steps as f32;
                    let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
                    let v = |a: f32, b: f32, c: f32, d: f32| 0.5 * ((c - a) + 2.0 * (2.0 * a - 5.0 * b + 4.0 * c - d) * t + 3.0 * (3.0 * b - a - 3.0 * c + d) * t * t);
                    let (x, y) = (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1));
                    let (vx, vy) = (v(a.0, b.0, c.0, d.0), v(a.1, b.1, c.1, d.1));
                    // Heavier on the way down, like a brush.
                    let down = (vy / (vx * vx + vy * vy).sqrt().max(1e-3)).clamp(-1.0, 1.0);
                    let along = (i as f32 + t) / (n as f32 - 1.0);
                    let r = if k == strokes.len() - 1 { 0.35 + 1.7 * (along * 3.1416).sin().powf(0.8) * (0.4 + along) } else { 1.05 + 1.25 * down.max(0.0).powf(1.2) };
                    out.push((x - y * 0.30, y, r));
                }
            }
            ends.push(out.len());
        }
        for x in [47.5, 82.5] { out.push((x + 9.3, -28., 2.2)); out.push((x + 10.6, -29., 2.2)); ends.push(out.len()); }
        Script(out, ends)
    }
    /// Distance to the ink, in letter units.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let mut from = 0;
        let mut best = 1e9f32;
        for &to in &self.1 {
            for w in self.0[from..to].windows(2) {
                let (a, b) = (w[0], w[1]);
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
                best = best.min(((x - a.0 - dx * t).powi(2) + (y - a.1 - dy * t).powi(2)).sqrt() - a.2 - (b.2 - a.2) * t);
            }
            from = to;
        }
        best
    }
}
