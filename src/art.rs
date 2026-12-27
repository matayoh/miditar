//! The painted amp, sized to the window. The pictures come out of `bake/`.
use std::{collections::HashMap, sync::OnceLock};
use tiny_skia::Pixmap;

pub const WIDE: f32 = 1600.;
pub const TALL: f32 = 900.;
/// Pixels of the pictures to one unit of the panel.
const FINE: f32 = 1.5;
pub const KNOB: f32 = 108.;
const FRAMES: usize = 101;

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Jack,
    Record,
    Live,
    Lamp,
    Tubes,
    Export,
    Clear,
}
/// Same places as in `bake/src/main.rs`.
const PARTS: [([f32; 4], &[u8]); 7] = [
    ([0., 92., 186., 200.], include_bytes!("../assets/jack.png")),
    ([1179., 112., 104., 112.], include_bytes!("../assets/record.png")),
    ([1284., 112., 104., 112.], include_bytes!("../assets/live.png")),
    ([1390., 104., 132., 116.], include_bytes!("../assets/lamp.png")),
    ([1240., 646., 310., 116.], include_bytes!("../assets/tubes.png")),
    ([1246., 776., 196., 94.], include_bytes!("../assets/export.png")),
    ([1442., 776., 102., 94.], include_bytes!("../assets/clear.png")),
];
struct Originals {
    amp: Pixmap,
    parts: Vec<Pixmap>,
    knob: Pixmap,
}
/// Unpacked once and kept: every open window shares them.
fn originals() -> &'static Originals {
    static ALL: OnceLock<Originals> = OnceLock::new();
    ALL.get_or_init(|| {
        let open = |b: &[u8]| Pixmap::decode_png(b).expect("picture is part of the program");
        Originals { amp: open(include_bytes!("../assets/amp.png")), parts: PARTS.iter().map(|p| open(p.1)).collect(), knob: open(include_bytes!("../assets/knob.png")) }
    })
}

pub struct Art {
    pub scale: f32,
    pub amp: Pixmap,
    parts: Vec<(i32, i32, Pixmap)>,
    knobs: HashMap<usize, Pixmap>,
}
impl Art {
    pub fn new(w: u32, h: u32) -> Art {
        let o = originals();
        let scale = w as f32 / WIDE;
        let step = FINE / scale;
        let amp = resize(&o.amp, (0., 0.), step, w.max(1), h.max(1));
        let parts = PARTS
            .iter()
            .zip(&o.parts)
            .map(|((a, _), p)| {
                // Laid into its surroundings first, so its edge blends the way the whole picture does.
                let (px, py) = ((a[0] * FINE).round() as i32, (a[1] * FINE).round() as i32);
                let pad = 8;
                let (x0, y0) = ((px - pad).max(0), (py - pad).max(0));
                let (x1, y1) = ((px + p.width() as i32 + pad).min(o.amp.width() as i32), (py + p.height() as i32 + pad).min(o.amp.height() as i32));
                let mut near = crop(&o.amp, x0, y0, (x1 - x0) as u32, (y1 - y0) as u32);
                paste(&mut near, p, px - x0, py - y0);
                let (l, t) = ((a[0] * scale).floor() as i32, (a[1] * scale).floor() as i32);
                let (r, b) = ((((a[0] + a[2]) * scale).ceil() as i32).min(w as i32), (((a[1] + a[3]) * scale).ceil() as i32).min(h as i32));
                (l, t, resize(&near, (l as f32 * step - x0 as f32, t as f32 * step - y0 as f32), step, (r - l).max(1) as u32, (b - t).max(1) as u32))
            })
            .collect();
        Art { scale, amp, parts, knobs: HashMap::new() }
    }
    /// Mixes a part in its "on" position over the amp.
    pub fn part(&self, out: &mut Pixmap, part: Part, amount: f32) {
        if amount <= 0.003 {
            return;
        }
        let (x, y, p) = &self.parts[part as usize];
        let k = (amount.min(1.) * 256.) as u32;
        let (ow, w) = (out.width() as usize * 4, p.width() as usize * 4);
        for row in 0..p.height() as usize {
            let at = (*y as usize + row) * ow + *x as usize * 4;
            let Some(to) = out.data_mut().get_mut(at..at + w) else { break };
            for (d, s) in to.iter_mut().zip(&p.data()[row * w..(row + 1) * w]) {
                *d = ((*d as u32 * (256 - k) + *s as u32 * k) >> 8) as u8;
            }
        }
    }
    /// A chicken head pointing at `v`, 0 to 1.
    pub fn knob(&mut self, out: &mut Pixmap, x: f32, y: f32, v: f32) {
        let f = (v.clamp(0., 1.) * (FRAMES - 1) as f32).round() as usize;
        let scale = self.scale;
        let p = self.knobs.entry(f).or_insert_with(|| {
            let all = &originals().knob;
            let side = (KNOB * FINE) as i32;
            let one = crop(all, (f % 10) as i32 * side, (f / 10) as i32 * side, side as u32, side as u32);
            let n = (KNOB * scale).round().max(1.) as u32;
            resize(&one, (0., 0.), side as f32 / n as f32, n, n)
        });
        let half = p.width() as f32 / 2.;
        mike_ui::canvas::blend_pixmap(out, p, (x * scale - half).round() as i32, (y * scale - half).round() as i32, 1.);
    }
}
fn crop(p: &Pixmap, x: i32, y: i32, w: u32, h: u32) -> Pixmap {
    let mut out = Pixmap::new(w, h).unwrap();
    let (pw, ow) = (p.width() as usize * 4, w as usize * 4);
    for (row, to) in out.data_mut().chunks_mut(ow).enumerate() {
        let at = (y as usize + row) * pw + x as usize * 4;
        to.copy_from_slice(&p.data()[at..at + ow]);
    }
    out
}
fn paste(out: &mut Pixmap, p: &Pixmap, x: i32, y: i32) {
    let (ow, w) = (out.width() as usize * 4, p.width() as usize * 4);
    for row in 0..p.height() as usize {
        let at = (y as usize + row) * ow + x as usize * 4;
        out.data_mut()[at..at + w].copy_from_slice(&p.data()[row * w..(row + 1) * w]);
    }
}
/// Good resizing both ways: a windowed curve as wide as the pixels it has to cover. `step` is source pixels per pixel.
fn resize(p: &Pixmap, from: (f32, f32), step: f32, w: u32, h: u32) -> Pixmap {
    let reach = |step: f32| step.max(1.) * 2.;
    let taps = |n: u32, from: f32, most: u32| -> Vec<(usize, Vec<f32>)> {
        (0..n)
            .map(|i| {
                let c = from + (i as f32 + 0.5) * step - 0.5;
                let r = reach(step);
                let (a, b) = ((c - r).ceil() as i32, (c + r).floor() as i32);
                let mut k = vec![0f32; (b - a + 1) as usize];
                let lo = a.clamp(0, most as i32 - 1);
                for j in a..=b {
                    let t = ((j as f32 - c) / step.max(1.)).abs();
                    // Mitchell and Netravali's cubic with b = c = 1/3.
                    let v = if t < 1. { (7. * t * t * t - 12. * t * t + 16. / 3.) / 6. } else if t < 2. { (-7. / 3. * t * t * t + 12. * t * t - 20. * t + 32. / 3.) / 6. } else { 0. };
                    k[(j.clamp(0, most as i32 - 1) - lo) as usize] += v;
                }
                let sum: f32 = k.iter().sum();
                k.iter_mut().for_each(|v| *v /= sum);
                while k.last() == Some(&0.) {
                    k.pop();
                }
                (lo as usize, k)
            })
            .collect()
    };
    let (xs, ys) = (taps(w, from.0, p.width()), taps(h, from.1, p.height()));
    let pw = p.width() as usize * 4;
    let (top, bottom) = (ys.iter().map(|y| y.0).min().unwrap(), ys.iter().map(|y| y.0 + y.1.len()).max().unwrap());
    let ow = w as usize * 4;
    let mut mid = vec![0f32; ow * (bottom - top)];
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
    let chunk = (bottom - top).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (c, rows) in mid.chunks_mut(ow * chunk).enumerate() {
            let xs = &xs;
            s.spawn(move || {
                for (j, row) in rows.chunks_mut(ow).enumerate() {
                    let src = &p.data()[(top + c * chunk + j) * pw..][..pw];
                    for (out, (a, k)) in row.chunks_exact_mut(4).zip(xs) {
                        let mut v = [0f32; 4];
                        for (px, k) in src[a * 4..].chunks_exact(4).zip(k) {
                            for i in 0..4 {
                                v[i] += px[i] as f32 * k;
                            }
                        }
                        out.copy_from_slice(&v);
                    }
                }
            });
        }
    });
    let mut out = Pixmap::new(w, h).unwrap();
    let chunk = (h as usize).div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (c, rows) in out.data_mut().chunks_mut(ow * chunk).enumerate() {
            let (ys, mid) = (&ys, &mid);
            s.spawn(move || {
                let mut v = vec![0f32; ow];
                for (j, row) in rows.chunks_mut(ow).enumerate() {
                    let (a, k) = &ys[c * chunk + j];
                    v.fill(0.);
                    for (n, k) in k.iter().enumerate() {
                        for (v, m) in v.iter_mut().zip(&mid[(a - top + n) * ow..][..ow]) {
                            *v += m * k;
                        }
                    }
                    for (px, v) in row.chunks_exact_mut(4).zip(v.chunks_exact(4)) {
                        let a = v[3].clamp(0., 255.);
                        for i in 0..3 {
                            px[i] = (v[i].clamp(0., a) + 0.5) as u8;
                        }
                        px[3] = (a + 0.5) as u8;
                    }
                }
            });
        }
    });
    out
}
