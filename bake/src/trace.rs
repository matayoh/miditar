//! Path tracer for a relief: everything faces the viewer. x goes right, y goes down, z comes out at you.
//! One unit is one pixel of the 1600 by 900 panel. After the tracer in Pearled, with a grid instead of a tree.
use std::ops::{Add, Mul, Neg, Sub};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V(pub f32, pub f32, pub f32);
impl Add for V { type Output = V; fn add(self, o: V) -> V { V(self.0 + o.0, self.1 + o.1, self.2 + o.2) } }
impl Sub for V { type Output = V; fn sub(self, o: V) -> V { V(self.0 - o.0, self.1 - o.1, self.2 - o.2) } }
impl Mul<f32> for V { type Output = V; fn mul(self, k: f32) -> V { V(self.0 * k, self.1 * k, self.2 * k) } }
impl Mul<V> for V { type Output = V; fn mul(self, o: V) -> V { V(self.0 * o.0, self.1 * o.1, self.2 * o.2) } }
impl Neg for V { type Output = V; fn neg(self) -> V { V(-self.0, -self.1, -self.2) } }
impl V {
    pub fn dot(self, o: V) -> f32 { self.0 * o.0 + self.1 * o.1 + self.2 * o.2 }
    pub fn len(self) -> f32 { self.dot(self).sqrt() }
    pub fn norm(self) -> V { self * (1.0 / self.len().max(1e-9)) }
    pub fn min(self, o: V) -> V { V(self.0.min(o.0), self.1.min(o.1), self.2.min(o.2)) }
    pub fn mix(self, o: V, t: f32) -> V { self * (1.0 - t) + o * t }
    pub fn lum(self) -> f32 { self.0 * 0.3 + self.1 * 0.59 + self.2 * 0.11 }
}
/// Colour from a screen hex value.
pub fn c(hex: u32) -> V {
    let f = |s: u32| (((hex >> s) & 255) as f32 / 255.0).powf(2.2);
    V(f(16), f(8), f(0))
}
pub fn st(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn fr(x: f32) -> f32 { x - x.floor() }
pub fn hash(x: i32, y: i32, z: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841) ^ (z as u32).wrapping_mul(0xcb1ab31f);
    h ^= h >> 13; h = h.wrapping_mul(0x5bd1e995); h ^= h >> 15; h = h.wrapping_mul(0x27d4eb2d); h ^= h >> 14;
    (h & 0xffffff) as f32 / 16777216.0
}
pub fn noise(x: f32, y: f32, seed: i32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let f = |t: f32| t * t * (3.0 - 2.0 * t);
    let (u, v, i, j) = (f(x - i), f(y - j), i as i32, j as i32);
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    l(l(hash(i, j, seed), hash(i + 1, j, seed), u), l(hash(i, j + 1, seed), hash(i + 1, j + 1, seed), u), v)
}
pub fn fbm(x: f32, y: f32, seed: i32) -> f32 { noise(x, y, seed) * 0.52 + noise(x * 2.03, y * 2.03, seed + 1) * 0.27 + noise(x * 4.1, y * 4.1, seed + 2) * 0.14 + noise(x * 8.3, y * 8.3, seed + 3) * 0.07 }

/// What a point of a surface looks like.
#[derive(Clone, Copy)]
pub struct Skin { pub color: V, pub rough: f32, pub f0: f32, pub metal: bool, pub emit: V, pub n: V, pub glass: bool }
impl Skin {
    pub fn new(color: V, rough: f32, f0: f32, n: V) -> Skin { Skin { color, rough, f0, metal: false, emit: V::default(), n, glass: false } }
    pub fn metal(color: V, rough: f32, n: V) -> Skin { Skin { metal: true, f0: 1.0, ..Skin::new(color, rough, 1.0, n) } }
}
pub type Dist = Box<dyn Fn(V) -> f32 + Sync + Send>;
pub type Paint = Box<dyn Fn(V, V) -> Skin + Sync + Send>;
pub struct Obj { pub lo: V, pub hi: V, pub sd: Dist, pub paint: Paint, pub tag: u8 }

const CELL: f32 = 16.0;
const FAR: f32 = 18.0;
const TOP: f32 = 84.0;
const EDGE: f32 = 64.0;
pub struct Light { pub pos: V, pub r: f32, pub col: V, pub reach: f32 }
#[derive(Default)]
pub struct Scene { pub objs: Vec<Obj>, pub lights: Vec<Light>, pub air: V, cells: Vec<Vec<u16>>, cols: usize, w: f32, h: f32 }
impl Scene {
    pub fn new(w: f32, h: f32) -> Scene { Scene { w, h, ..Default::default() } }
    pub fn add(&mut self, lo: V, hi: V, sd: impl Fn(V) -> f32 + Sync + Send + 'static, paint: impl Fn(V, V) -> Skin + Sync + Send + 'static) {
        self.objs.push(Obj { lo, hi, sd: Box::new(sd), paint: Box::new(paint), tag: 0 });
    }
        fn build(&mut self) {
        self.cols = ((self.w + 2.0 * EDGE) / CELL).ceil() as usize;
        let rows = ((self.h + 2.0 * EDGE) / CELL).ceil() as usize;
        self.cells = vec![Vec::new(); self.cols * rows];
        for (i, o) in self.objs.iter().enumerate() {
            let at = |v: f32, most: usize| (((v + EDGE) / CELL).floor().max(0.0) as usize).min(most - 1);
            for y in at(o.lo.1 - FAR, rows)..=at(o.hi.1 + FAR, rows) { for x in at(o.lo.0 - FAR, self.cols)..=at(o.hi.0 + FAR, self.cols) { self.cells[y * self.cols + x].push(i as u16); } }
        }
    }
    fn cell(&self, p: V) -> Option<&[u16]> {
        let (x, y) = (p.0 + EDGE, p.1 + EDGE);
        if x < 0.0 || y < 0.0 || x >= self.w + 2.0 * EDGE || y >= self.h + 2.0 * EDGE { return None; }
        self.cells.get((y / CELL) as usize * self.cols + (x / CELL) as usize).map(|v| &v[..])
    }
    fn near(&self, p: V) -> Option<(f32, usize)> {
        let mut best = (FAR, usize::MAX);
        for &i in self.cell(p)? {
            let o = &self.objs[i as usize];
            let out = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
            let b = V(out(p.0, o.lo.0, o.hi.0), out(p.1, o.lo.1, o.hi.1), out(p.2, o.lo.2, o.hi.2));
            if b.dot(b) >= best.0 * best.0 && best.0 > 0.0 { continue; }
            let d = (o.sd)(p);
            if d < best.0 { best = (d, i as usize); }
        }
        Some(best)
    }
    fn hit(&self, o: V, d: V, tmax: f32) -> Option<(f32, usize)> {
        let mut t = 0.0;
        if o.2 > TOP { if d.2 >= 0.0 { return None; } t = (TOP - o.2) / d.2; }
        for _ in 0..240 {
            let p = o + d * t;
            if t > tmax || (p.2 > TOP + 0.1 && d.2 > 0.0) || p.2 < -160.0 { return None; }
            let (e, i) = self.near(p)?;
            if e < 0.03 && i != usize::MAX { return Some((t, i)); }
            t += (e * 0.95).max(0.03);
        }
        None
    }
    fn normal(&self, i: usize, p: V) -> V {
        let sd = &self.objs[i].sd;
        let h = 0.05;
        let k = [V(1.0, -1.0, -1.0), V(-1.0, -1.0, 1.0), V(-1.0, 1.0, -1.0), V(1.0, 1.0, 1.0)];
        k.iter().fold(V::default(), |a, &k| a + k * sd(p + k * h)).norm()
    }
    /// The room, as a shiny thing sees it: two long soft boxes, a warm wall and a dark floor.
    fn room(&self, d: V) -> V {
        let warm = V(0.33, 0.28, 0.24).mix(V(0.42, 0.36, 0.29), st(-0.02, -0.7, d.1)).mix(V(0.07, 0.055, 0.05), st(0.10, 0.24, d.1)).mix(V(0.24, 0.17, 0.11), st(0.35, 1.0, d.1));
        let strip = |x: f32, y: f32, w: f32, h: f32| st(w, w * 0.7, (d.0 - x).abs()) * st(h, h * 0.7, (d.1 - y).abs());
        let front = d.2.max(0.0);
        warm + V(3.4, 3.1, 2.7) * (strip(-0.38, -0.55, 0.30, 0.16) * front) + V(1.0, 1.15, 1.4) * (strip(0.62, -0.1, 0.09, 0.42) * front) + V(0.5, 0.42, 0.3) * (strip(0.1, 0.62, 0.5, 0.05) * front)
    }
    fn path(&self, mut o: V, mut d: V, mut sharp: bool, mut bounce: usize, r: &mut Rng) -> V {
        let (mut thr, mut sum) = (V(1.0, 1.0, 1.0), V::default());
        let mut passes = 0;
        while bounce < 5 {
            let Some((t, i)) = self.hit(o, d, 4000.0) else { return sum + thr * if sharp { self.room(d) } else { self.air } };
            let p = o + d * t;
            let flat = self.normal(i, p);
            let s = (self.objs[i].paint)(p, flat);
            let n = if s.n.dot(d) < -0.02 { s.n } else { flat };
            let cos = (-n.dot(d)).clamp(0.0, 1.0);
            let f = fresnel(&s, cos);
            if s.glass {
                passes += 1;
                if passes > 8 { break; }
                if r.f() < f { d = (d - n * (2.0 * d.dot(n))).norm(); o = p + n * 0.1; sharp = true; bounce += 1; } else { thr = thr * s.color; o = p + d * 1.2; }
                continue;
            }
            sum = sum + thr * s.emit;
            o = p + flat * 0.1;
            if s.metal || r.f() < f {
                d = gloss(d, n, flat, s.rough, r);
                if s.metal { thr = thr * s.color.mix(V(1.0, 1.0, 1.0), (1.0 - cos).powi(5)); }
                sharp = true;
                bounce += 1;
                continue;
            }
            thr = thr * s.color;
            sum = sum + thr * self.lit(p, o, n, flat, r);
            d = scatter(n, flat, r);
            sharp = false;
            if bounce > 0 { let q = thr.lum().clamp(0.1, 0.95); if r.f() > q { break; } thr = thr * (1.0 / q); }
            bounce += 1;
        }
        sum
    }
    fn lit(&self, p: V, o: V, n: V, flat: V, r: &mut Rng) -> V {
        self.lights.iter().fold(V::default(), |sum, l| {
            let v = l.pos + r.ball() * l.r - p;
            let q = v.len();
            if q > l.reach * 4.0 { return sum; }
            let v = v * (1.0 / q);
            let k = v.dot(n);
            if k > 0.0 && v.dot(flat) > 0.0 && self.hit(o, v, q).is_none() { sum + l.col * (k * (l.reach / q).powi(2).min(6.0)) } else { sum }
        })
    }
    /// What one pixel sample sees: colour of the first surface, the light that falls on it, and what it mirrors or gives off.
    fn look(&self, at: V, r: &mut Rng) -> Seen {
        let mut o = at;
        let d = V(0.0, 0.0, -1.0);
        let mut seen = Seen::default();
        let mut thr = V(1.0, 1.0, 1.0);
        for _ in 0..9 {
            let Some((t, i)) = self.hit(o, d, 4000.0) else { return seen };
            let p = o + d * t;
            let flat = self.normal(i, p);
            let s = (self.objs[i].paint)(p, flat);
            let n = if s.n.dot(d) < -0.02 { s.n } else { flat };
            let cos = (-n.dot(d)).clamp(0.0, 1.0);
            let f = fresnel(&s, cos);
            if s.glass {
                seen.shine = seen.shine + thr * self.path(p + n * 0.1, (d - n * (2.0 * d.dot(n))).norm(), true, 2, r).min(V(6.0, 6.0, 6.0)) * f;
                thr = thr * s.color * (1.0 - f);
                o = p + d * 1.2;
                continue;
            }
            seen.tag = (self.objs[i].tag == 1) as i32 as f32;
            seen.n = n;
            seen.z = p.2;
            seen.shine = seen.shine + thr * s.emit;
            let o = p + flat * 0.1;
            let k = if s.metal { s.color.mix(V(1.0, 1.0, 1.0), (1.0 - cos).powi(5)) } else { V(f, f, f) };
            seen.shine = seen.shine + thr * k * self.path(o, gloss(d, n, flat, s.rough, r), true, 1, r).min(V(6.0, 6.0, 6.0));
            if !s.metal {
                seen.albedo = thr * s.color * (1.0 - f);
                seen.light = (self.lit(p, o, n, flat, r) + self.path(o, scatter(n, flat, r), false, 1, r)).min(V(6.0, 6.0, 6.0));
            }
            break;
        }
        seen
    }
}
#[derive(Clone, Copy, Default)]
struct Seen { albedo: V, light: V, shine: V, n: V, z: f32, tag: f32 }
fn fresnel(s: &Skin, cos: f32) -> f32 { s.f0 + (1.0 - s.f0) * (1.0 - cos).powi(5) * (1.0 - s.rough * 0.85) }
fn gloss(d: V, n: V, flat: V, rough: f32, r: &mut Rng) -> V {
    let to = (d - n * (2.0 * d.dot(n)) + r.ball() * (rough * rough * 1.4)).norm();
    if to.dot(flat) <= 0.01 { (to + flat * (0.02 - to.dot(flat)) * 1.5).norm() } else { to }
}
fn scatter(n: V, flat: V, r: &mut Rng) -> V { let d = (n + r.sphere()).norm(); if d.dot(flat) <= 0.0 { d - flat * (2.0 * d.dot(flat)) } else { d } }
pub struct Rng
(pub u64);
impl Rng {
    pub fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; ((self.0 >> 40) as f32) / 16777216.0 }
    fn sphere(&mut self) -> V { let z = self.f() * 2.0 - 1.0; let a = self.f() * 6.2832; let r = (1.0 - z * z).max(0.0).sqrt(); V(r * a.cos(), r * a.sin(), z) }
    fn ball(&mut self) -> V { self.sphere() * self.f().cbrt() }
}

pub struct Shot { pub w: usize, pub h: usize, pub rgb: Vec<[f32; 3]>, pub mask: Vec<f32>, pub linear: Vec<V>, pub light: Vec<f32> }
/// Renders a rectangle of the panel, `scale` pixels to the unit. `mask` is how much of a pixel shows an object tagged 1.
pub fn render(scene: &mut Scene, area: [f32; 4], scale: f32, spp: usize) -> Shot {
    scene.build();
    let scene = &*scene;
    let (w, h) = ((area[2] * scale).round() as usize, (area[3] * scale).round() as usize);
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        // Two cores stay free for whatever else is going on.
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1) {
            s.spawn(|| { step_back(); loop {
                let y = next.fetch_add(1, Ordering::Relaxed);
                if y >= h { break; }
                let mut r = Rng(0x9E3779B97F4A7C15 ^ ((y as u64 + 1) * 0xABCDEF123));
                let row: Vec<Seen> = (0..w).map(|x| {
                    let mut all = Seen::default();
                    let m = 1.0 / spp as f32;
                    for k in 0..spp {
                        // Samples spread over the pixel, a little past its edge for a soft filter.
                        let (jx, jy) = ((k as f32 * 0.7548777 + r.f() * 0.2).fract(), (k as f32 * 0.5698403 + r.f() * 0.2).fract());
                        let s = scene.look(V(area[0] + (x as f32 - 0.1 + jx * 1.2) / scale, area[1] + (y as f32 - 0.1 + jy * 1.2) / scale, 400.0), &mut r);
                        all.albedo = all.albedo + s.albedo * m;
                        all.light = all.light + s.light * s.albedo * m;
                        all.shine = all.shine + s.shine * m;
                        all.n = all.n + s.n * m;
                        all.z += s.z * m;
                        all.tag += s.tag * m;
                    }
                    // Light on its own, without the pattern of the cloth or the wood, is smooth enough to filter.
                    let f = |l: f32, a: f32| if a > 1e-4 { l / a } else { 0.0 };
                    all.light = V(f(all.light.0, all.albedo.0), f(all.light.1, all.albedo.1), f(all.light.2, all.albedo.2));
                    all
                }).collect();
                rows.lock().unwrap().push((y, row));
            } });
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by_key(|r| r.0);
    let px: Vec<Seen> = rows.into_iter().flat_map(|r| r.1).collect();
    let light = calm(&px, w, h, |s| s.light, 4, 0.55, 1.0);
    let shine = calm(&px, w, h, |s| s.shine, 2, 0.25, 0.35);
        let linear: Vec<V> = (0..w * h).map(|i| px[i].albedo * light[i] + shine[i]).collect();
    let rgb = linear.iter().map(|v| { [film(v.0), film(v.1), film(v.2)] }).collect();
    Shot { w, h, rgb, mask: px.iter().map(|s| s.tag).collect(), light: light.iter().map(|l| l.lum()).collect(), linear }
}
pub fn film(x: f32) -> f32 { let y = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14); y.clamp(0.0, 1.0).powf(1.0 / 2.2) }
/// Averages a pixel with neighbours that face the same way, sit at the same depth and are about as bright.
fn calm(px: &[Seen], w: usize, h: usize, of: impl Fn(&Seen) -> V + Sync, reach: i32, tone: f32, loose: f32) -> Vec<V> {
    let of = &of;
    // Brightness is compared on a rough average, so that noise does not protect itself.
    let rough: Vec<f32> = (0..w * h).map(|i| {
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        let (mut s, mut n) = (0.0, 0.0);
        for dy in -1..=1 { for dx in -1..=1 { let (a, b) = (x + dx, y + dy); if a >= 0 && b >= 0 && a < w as i32 && b < h as i32 { s += of(&px[b as usize * w + a as usize]).lum().min(4.0); n += 1.0; } } }
        s / n
    }).collect();
    let rough = &rough;
    let mut out = vec![V::default(); w * h];
    std::thread::scope(|s| for (k, rows) in out.chunks_mut(w * (h / 10 + 1)).enumerate() {
        let from = k * (h / 10 + 1);
        s.spawn(move || for (j, v) in rows.iter_mut().enumerate() {
            let (x, y) = ((j % w) as i32, (from + j / w) as i32);
            let i = y as usize * w + x as usize;
            let (mut sum, mut all) = (V::default(), 0.0);
            for dy in -reach..=reach { for dx in -reach..=reach {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= w as i32 || b >= h as i32 { continue; }
                let q = b as usize * w + a as usize;
                let n = px[i].n - px[q].n;
                let l = (rough[i] - rough[q]) / (0.05 + rough[i].max(rough[q]));
                let k = (-(n.dot(n) * 60.0 / loose) - (px[i].z - px[q].z).powi(2) * 0.5 - l * l / (tone * tone) - (dx * dx + dy * dy) as f32 / (reach * reach) as f32).exp();
                sum = sum + of(&px[q]).min(V(4.0, 4.0, 4.0)) * k;
                all += k;
            } }
            *v = sum * (1.0 / all);
        });
    });
    out
}

/// Everything else on the machine goes first.
fn step_back() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" { fn GetCurrentThread() -> isize; fn SetThreadPriority(thread: isize, priority: i32) -> i32; }
        unsafe { SetThreadPriority(GetCurrentThread(), -1) };
    }
}
pub fn save(path: &str, w: usize, h: usize, data: &[u8], alpha: bool) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut e = png::Encoder::new(file, w as u32, h as u32);
    e.set_color(if alpha { png::ColorType::Rgba } else { png::ColorType::Rgb });
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Best);
    e.set_adaptive_filter(png::AdaptiveFilterType::Adaptive);
    e.write_header().unwrap().write_image_data(data).unwrap();
}
