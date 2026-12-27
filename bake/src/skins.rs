//! What things are made of.
use crate::trace::*;

/// Turns a height field into a tilted normal. `f` takes surface coordinates and gives height.
fn bump(n: V, u: f32, v: f32, f: impl Fn(f32, f32) -> f32) -> V {
    let e = 0.12;
    let h = f(u, v);
    let (dx, dy) = ((f(u + e, v) - h) / e, (f(u, v + e) - h) / e);
    // Works for faces and for rims: tilt in the plane of the surface.
    let t = if n.0.abs() < 0.9 { V(1.0 - n.0 * n.0, -n.0 * n.1, -n.0 * n.2).norm() } else { V(0.0, 0.0, -n.0.signum()) };
    let b = V(n.1 * t.2 - n.2 * t.1, n.2 * t.0 - n.0 * t.2, n.0 * t.1 - n.1 * t.0);
    let b = if b.1 < 0.0 { -b } else { b };
    (n - t * dx - b * dy).norm()
}
/// Unrolls a rounded edge so that cloth runs over it without stretching.
fn unroll(p: V, n: V) -> (f32, f32) { (p.0 - p.2 * n.0 * 1.2, p.1 - p.2 * n.1 * 1.2) }

fn twill(u: f32, v: f32) -> (f32, f32, f32, i32, i32) {
    let wob = (noise(u * 0.02, v * 0.02, 5) - 0.5) * 5.0;
    let a = (u * 0.80 + v * 0.60 + wob) / 5.0;
    let row = a.floor();
    let along = (u * -0.60 + v * 0.80) / 4.6 + row * 0.38;
    (fr(a), fr(along), a, row as i32, along.floor() as i32)
}
pub fn tweed(p: V, n: V) -> Skin {
    let (u, v) = unroll(p, n);
    let height = |u: f32, v: f32| {
        let (s, t, ..) = twill(u, v);
        let cord = if s < 0.62 { (s / 0.62 * 3.1416).sin() } else { ((s - 0.62) / 0.38 * 3.1416).sin() * 0.55 };
        cord * 1.0 + (t * 3.1416).sin() * 0.42 + noise(u * 1.9, v * 1.9, 3) * 0.3
    };
    let (s, t, _, row, bit) = twill(u, v);
    let light = s < 0.62;
    let tone = hash(row, bit, 1) * 0.5 + noise(u * 0.5, v * 0.5, 9) * 0.3 + noise(u * 2.6, v * 2.6, 19) * 0.2;
    let gold = c(0xb5874a).mix(c(0xd9b678), tone);
    let brown = c(0x553318).mix(c(0x7c4e26), tone);
    let mut k = if light { gold } else { brown };
    // Between the cords it is dark, and years of smoke sit in the cloth.
    let deep = if light { (s / 0.62 * 3.1416).sin() } else { ((s - 0.62) / 0.38 * 3.1416).sin() };
    k = k * (0.45 + 0.55 * deep.max(0.0).powf(0.55)) * (0.74 + 0.26 * (t * 3.1416).sin().powf(0.6));
    let age = fbm(u * 0.006, v * 0.006, 40);
    k = k.mix(k * V(0.72, 0.60, 0.48), st(0.40, 0.74, age) * 0.75);
    Skin::new(k, 0.46, 0.045, bump(n, u, v, height))
}
pub fn grille(p: V, n: V) -> Skin {
    let (u, v) = (p.0, p.1 + (noise(p.0 * 0.01, p.1 * 0.01, 3) - 0.5) * 3.0);
    let (pu, pv) = (4.4, 10.4);
    let wire = |v: f32| fr(v / pv);
    let height = |u: f32, v: f32| {
        let row = (v / 2.6).floor() as i32;
        let x = fr(u / pu + if row & 1 == 0 { 0.5 } else { 0.0 });
        (x * 3.1416).sin() * 0.8 + (fr(v / 2.6) * 3.1416).sin() * 0.6 + if wire(v) < 0.2 { 0.7 * (wire(v) / 0.2 * 3.1416).sin() } else { 0.0 }
    };
    let row = (v / 2.6).floor() as i32;
    let x = fr(u / pu + if row & 1 == 0 { 0.5 } else { 0.0 });
    let deep = (x * 3.1416).sin().max(0.0).powf(0.5) * (fr(v / 2.6) * 3.1416).sin().max(0.0).powf(0.4);
    let ox = c(0x54201f).mix(c(0x7a3530), hash((u / pu) as i32, row, 2) * 0.7 + 0.3 * noise(u * 0.8, v * 0.8, 4)) * (0.35 + 0.65 * deep);
    let on = wire(v) < 0.2 && fr(u / 13.2 + 0.5 * ((v / pv).floor() as i32 & 1) as f32) < 0.8;
    let k = if on { c(0xc9a04a).mix(c(0xe8cf86), noise(u * 0.7, v, 6)) * (0.55 + 0.45 * (wire(v) / 0.2 * 3.1416).sin()) } else { ox };
    Skin::new(k, if on { 0.35 } else { 0.6 }, 0.04, bump(n, u, v, height))
}
/// Roasted maple. The grain runs along the neck.
pub fn maple(p: V, n: V, dark: f32) -> Skin {
    let (u, v) = (p.0, p.1 + p.2 * 0.6);
    let warp = (fbm(u * 0.0035, v * 0.02, 60) - 0.5) * 46.0;
    let ring = fbm(u * 0.0016, (v + warp) * 0.085, 61);
    let line = noise(u * 0.012, (v + warp * 0.5) * 0.9, 63);
    let pore = noise(u * 0.09, v * 2.4, 64);
    let flame = (noise(u * 0.07 + warp * 0.03, v * 0.008, 65) - 0.5) * 0.24;
    let fleck = st(0.74, 0.86, noise(u * 0.05, v * 1.1, 66)) * 0.3;
    let mut k = c(0xa8703c).mix(c(0x7a4824), st(0.25, 0.8, ring)).mix(c(0x55301a), st(0.55, 0.95, line) * 0.45);
    k = k * (1.0 + flame) * (0.88 + 0.2 * pore) * (1.0 - fleck) * dark;
    let m = bump(n, u, v, |u, v| noise(u * 0.09, v * 2.4, 64) * 0.10);
    Skin::new(k, 0.26, 0.045, m)
}
/// Even randomness for lettering edges and speckle.
pub fn dust(p: V) -> f32 { hash(p.0.to_bits() as i32, p.1.to_bits() as i32, 9) }
pub fn chrome(p: V, n: V) -> Skin { Skin::metal(V(0.80, 0.80, 0.81), 0.16 + 0.10 * fbm(p.0 * 0.12, p.1 * 0.12, 70), n) }
pub fn nickel(p: V, n: V) -> Skin { Skin::metal(V(0.74, 0.70, 0.64), 0.30 + 0.12 * noise(p.0 * 0.5, p.1 * 0.5, 71), n) }
pub fn brass(p: V, n: V) -> Skin { Skin::metal(V(0.83, 0.62, 0.30) * (0.8 + 0.3 * fbm(p.0 * 0.05, p.1 * 0.05, 72)), 0.32, bump(n, p.0, p.1, |u, v| noise(u * 0.1, v * 2.0, 73) * 0.06)) }
/// The control panel: brown bronze, brushed sideways, clear lacquer. `ink` is how much lettering is here.
pub fn plate(p: V, n: V, ink: f32) -> Skin {
    let brush = |u: f32, v: f32| noise(u * 0.025, v * 2.6, 80) * 0.10 + noise(u * 0.11, v * 5.0, 81) * 0.05;
    if ink > 0.5 { return Skin::new(c(0xf1e4c4) * (0.9 + 0.1 * noise(p.0 * 0.8, p.1 * 0.8, 82)), 0.5, 0.03, n); }
    let b = brush(p.0, p.1);
    // Bronze paint under lacquer: mostly colour, with a wide soft shine.
    let k = V(0.074, 0.036, 0.0185) * (0.70 + 2.6 * b) * (0.86 + 0.28 * fbm(p.0 * 0.01, p.1 * 0.01, 83));
    Skin::new(k, 0.46, 0.10, bump(n, p.0, p.1, brush))
}
pub fn bakelite(color: V) -> impl Fn(V, V) -> Skin + Sync + Send { move |p, n| Skin::new(color * (0.92 + 0.12 * fbm(p.0 * 0.07, p.1 * 0.07, 90)), 0.20, 0.05, n) }
pub fn leather(p: V, n: V) -> Skin {
    let grain = |u: f32, v: f32| (noise(u * 0.55, v * 0.55, 95) + noise(u * 1.3, v * 1.3, 96) * 0.5) * 0.6;
    let worn = fbm(p.0 * 0.02, p.1 * 0.06, 97);
    Skin::new(c(0x2e180f).mix(c(0x563320), st(0.35, 0.8, worn)), 0.42, 0.045, bump(n, p.0, p.1, grain))
}
pub fn paper(p: V, n: V) -> Skin {
    let f = noise(p.0 * 0.9, p.1 * 0.9, 100) * 0.5 + noise(p.0 * 0.12, p.1 * 2.0, 101) * 0.5;
    Skin::new(c(0xe9dcb8).mix(c(0xd8c698), st(0.45, 1.0, fbm(p.0 * 0.008, p.1 * 0.012, 102))) * (0.95 + 0.07 * f), 0.75, 0.02, bump(n, p.0, p.1, |u, v| noise(u * 0.9, v * 0.9, 100) * 0.12))
}
