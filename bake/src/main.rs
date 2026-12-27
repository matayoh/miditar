//! Draws the amp. Run it when the look changes: `cargo run --release` from this folder writes ../assets.
//! `miditar-bake look out.png <scale> <samples> <state> [x y w h]` renders a quick view.
mod ink;
mod shapes;
mod skins;
mod trace;
use ink::*;
use shapes::*;
use skins::*;
use std::sync::Arc;
use trace::*;

pub const W: f32 = 1600.0;
pub const H: f32 = 900.0;
const SCALE: f32 = 1.5;
const PANEL: [f32; 4] = [70.0, 92.0, 1460.0, 176.0];
const GRILLE: [f32; 4] = [50.0, 334.0, 1500.0, 292.0];
const PAPER: [f32; 4] = [420.0, 660.0, 795.0, 204.0];
const TUBES: [f32; 4] = [1250.0, 656.0, 290.0, 96.0];
const METER: [f32; 4] = [60.0, 652.0, 330.0, 218.0];
const KNOBS: [f32; 6] = [250.0, 420.0, 590.0, 760.0, 930.0, 1100.0];
const KNOB_Y: f32 = 166.0;
const PLATE: f32 = -8.0;
/// Which parts are switched on. Bits: 1 cable in AMP, 2 record up, 4 live up, 8 lamp lit, 16 tubes lit, 32 export down, 64 clear down.
type State = u32;

fn fret(n: f32) -> f32 { 1200.0 - 1551.4 * (1.0 - 2f32.powf(-n / 12.0)) }
fn half(x: f32) -> f32 { 74.0 + (1200.0 - x) / 1134.0 * 24.0 }
const NECK_Y: f32 = 480.0;
const BOARD: f32 = -8.0;

fn lights(s: &mut Scene, state: State) {
    s.air = V(0.30, 0.27, 0.25);
    s.lights.push(Light { pos: V(300.0, -620.0, 1150.0), r: 230.0, col: V(1.62, 1.44, 1.20), reach: 1500.0 });
    s.lights.push(Light { pos: V(1750.0, 150.0, 800.0), r: 260.0, col: V(0.26, 0.29, 0.36), reach: 1100.0 });
    if state & 16 != 0 { for x in TUBE_X { s.lights.push(Light { pos: V(x, 704.0, 6.0), r: 6.0, col: V(1.5, 0.55, 0.12), reach: 26.0 }); } }
    if state & 8 != 0 { s.lights.push(Light { pos: V(1445.0, KNOB_Y, 34.0), r: 6.0, col: V(0.42, 0.22, 1.5), reach: 24.0 }); }
}

fn cabinet(s: &mut Scene) {
    let holes = [(GRILLE, 16.0), (PANEL, 12.0), (PAPER, 8.0), (TUBES, 48.0)];
    s.add(V(-20.0, -20.0, -60.0), V(W + 20.0, H + 20.0, 0.0), move |p| {
        let mut d = boxy(p.0, p.1, [2.0, 2.0, W - 4.0, H - 4.0], 26.0);
        for (a, r) in holes { d = d.max(-boxy(p.0, p.1, a, r)); }
        slab(d, p.2, -60.0, 0.0, 9.0)
    }, tweed);
    s.add(V(0.0, 0.0, -90.0), V(W, H, -56.0), |p| slab(boxy(p.0, p.1, [6.0, 6.0, W - 12.0, H - 12.0], 20.0), p.2, -90.0, -56.0, 1.0), |_, n| Skin::new(V(0.012, 0.010, 0.009), 0.8, 0.02, n));
    // Grille cloth, pulled tight over the board: it dips a little towards the frame.
    s.add(V(GRILLE[0] - 6.0, GRILLE[1] - 6.0, -52.0), V(GRILLE[0] + GRILLE[2] + 6.0, GRILLE[1] + GRILLE[3] + 6.0, -36.0), |p| {
        let inside = -boxy(p.0, p.1, GRILLE, 16.0);
        p.2 + 38.0 + 7.0 * (-inside.max(0.0) / 14.0).exp()
    }, grille);
    // Black screws that hold the back board.
    for (x, y) in [(28.0, 318.0), (28.0, 640.0), (1572.0, 318.0), (1572.0, 640.0), (800.0, 638.0)] { screw(s, x, y, 7.5, 0.0, x + y, true); }
}
fn screw(s: &mut Scene, x: f32, y: f32, r: f32, z: f32, turn: f32, black: bool) {
    let (sn, cs) = turn.sin_cos();
    s.add(V(x - r, y - r, z - 3.0), V(x + r, y + r, z + 4.0), move |p| {
        let (u, v) = (p.0 - x, p.1 - y);
        let dome = ellipsoid(p, V(x, y, z - 2.0), V(r, r, 5.6)).max((u * u + v * v).sqrt() - r);
        let (a, b) = (u * cs + v * sn, v * cs - u * sn);
        let cross = (a.abs() - r * 0.58).max(b.abs() - r * 0.12).min((b.abs() - r * 0.58).max(a.abs() - r * 0.12));
        dome.max(-cross.max(z + 1.4 - p.2)) * 0.8
    }, move |p, n| if black { Skin::new(V(0.02, 0.018, 0.018), 0.34, 0.06, n) } else { nickel(p, n) });
}

fn handle(s: &mut Scene) {
    let (x0, x1, y) = (560.0, 1040.0, 38.0);
    let rise = move |x: f32| 9.0 + 17.0 * (1.0 - ((x - 800.0) / 240.0).powi(2)).max(0.0).powf(0.7);
    s.add(V(x0, y - 20.0, 0.0), V(x1, y + 20.0, 40.0), move |p| {
        let wide = 16.0 + 2.0 * (1.0 - ((p.0 - 800.0) / 240.0).powi(2));
        let d = boxy(p.0, p.1, [x0 + 8.0, y - wide, x1 - x0 - 16.0, wide * 2.0], 6.0);
        let puff = 3.4 * (1.0 - ((p.1 - y) / wide).powi(2)).max(0.0);
        let groove = 0.9 * (1.0 - ((p.1 - y).abs() - wide + 5.0).abs() / 1.8).max(0.0);
        slab(d, p.2 - rise(p.0) - puff + groove, -9.0, 0.0, 3.6) * 0.75
    }, move |p, n| {
        let wide = 16.0 + 2.0 * (1.0 - ((p.0 - 800.0) / 240.0).powi(2));
        let row = (p.1 - y).abs() - wide + 5.0;
        let t = fr(p.0 / 8.4);
        if row.abs() < 1.05 && t < 0.68 && (p.0 - 800.0).abs() < 212.0 && n.2 > 0.5 {
            let bend = V(0.0, row * 0.55 * (p.1 - y).signum(), 0.0) + V((t - 0.34) * 0.9, 0.0, 0.0);
            return Skin::new(c(0xefe4c8) * (0.75 + 0.25 * (t / 0.68 * 3.14).sin()), 0.55, 0.03, (n + bend).norm());
        }
        leather(p, n)
    });
    for (x, dir) in [(x0, 1.0f32), (x1, -1.0)] {
        s.add(V(x - 26.0, y - 24.0, 0.0), V(x + 26.0, y + 24.0, 26.0), move |p| {
            let u = (p.0 - x) * dir;
            let d = boxy(u, p.1 - y, [-24.0, -21.0, 44.0, 42.0], 12.0);
            slab(d, p.2 - 5.0 * (1.0 - ((p.1 - y) / 21.0).powi(2)).max(0.0), -4.0, 13.0, 4.5) * 0.85
        }, chrome);
        screw(s, x - 7.0 * dir, y, 6.5, 19.0, x, false);
    }
}

fn panel(s: &mut Scene) {
    let sans = font("bahnschrift.ttf", 600.0);
    let mut ink = Ink::new(PANEL);
    let text = ["NOISE GATE", "SENSITIVITY", "BEND", "QUANTIZE", "TUNING", "MASTER"];
    for (k, &x) in KNOBS.iter().enumerate() {
        ink.word(&sans, text[k], x, 233.0, 15.5, 1.5);
        let n = match k { 3 => 5, 4 => 12, _ => 11 };
        for i in 0..n {
            let a = -135.0 + 270.0 * i as f32 / (n - 1) as f32;
            let (sn, cs) = a.to_radians().sin_cos();
            let (r0, r1) = (44.5, if n == 11 && i % 5 != 0 { 48.5 } else { 50.5 });
            ink.line((x + r0 * sn, KNOB_Y - r0 * cs), (x + r1 * sn, KNOB_Y - r1 * cs), 1.7);
            let r = 57.5;
            let label = match k { 3 => ["OFF", "1/4", "1/8", "1/16", "1/32"][i].to_string(), 4 => String::new(), 0 if i == 0 => "OFF".into(), _ => i.to_string() };
            let out = if label.len() > 2 { 8.0 } else { 0.0 };
            ink.word(&sans, &label, x + (r + out) * sn, KNOB_Y - r * cs + 4.2, 12.0, 0.4);
        }
    }
    ink.word(&sans, "INPUT", 128.0, 116.0, 13.0, 1.5);
    ink.word(&sans, "RAW", 164.0, 154.5, 12.5, 1.0);
    ink.word(&sans, "AMP", 164.0, 218.5, 12.5, 1.0);
    for (x, a, b) in [(1230.0, "RECORD", "OFF"), (1335.0, "LIVE MIDI", "OFF")] {
        ink.word(&sans, a, x, 233.0, 15.5, 1.5);
        ink.word(&sans, "ON", x, KNOB_Y - 38.0, 12.0, 0.8);
        ink.word(&sans, b, x, KNOB_Y + 47.0, 12.0, 0.8);
    }
    ink.word(&sans, "SIGNAL", 1445.0, 233.0, 15.5, 1.5);
    let [x, y, w, h] = PANEL;
    // A cream line just inside the edge.
    for (a, b) in [((x + 20.0, y + 6.0), (x + w - 20.0, y + 6.0)), ((x + 20.0, y + h - 6.0), (x + w - 20.0, y + h - 6.0)), ((x + 6.0, y + 20.0), (x + 6.0, y + h - 20.0)), ((x + w - 6.0, y + 20.0), (x + w - 6.0, y + h - 20.0))] { ink.line(a, b, 1.1); }
    for (cx, cy, a) in [(x + 20.0, y + 20.0, 270.0), (x + w - 20.0, y + 20.0, 0.0), (x + w - 20.0, y + h - 20.0, 90.0), (x + 20.0, y + h - 20.0, 180.0)] { ink.arc(cx, cy, 14.0, a, a + 90.0, 1.1); }
    s.add(V(x - 4.0, y - 4.0, -16.0), V(x + w + 4.0, y + h + 4.0, PLATE), |p| slab(boxy(p.0, p.1, [PANEL[0] - 4.0, PANEL[1] - 4.0, PANEL[2] + 8.0, PANEL[3] + 8.0], 12.0), p.2, -16.0, PLATE, 0.5), move |p, n| {
        let r = dust(p);
        let k = ink.at(p.0, p.1);
        plate(p, n, if k > 0.98 { 1.0 } else if k < 0.02 { 0.0 } else { (k + r - 0.5).clamp(0.0, 1.0) })
    });
    ring(s, PANEL, 12.0, 5.0, PLATE, 2.5, chrome);
    for (a, b) in [(x + 19.0, y + 19.0), (x + w - 19.0, y + 19.0), (x + 19.0, y + h - 19.0), (x + w - 19.0, y + h - 19.0)] { screw(s, a, b, 5.6, PLATE, a * 0.7 + b, false); }
}
/// A moulding that runs round an opening.
fn ring(s: &mut Scene, a: [f32; 4], r: f32, wide: f32, back: f32, front: f32, paint: impl Fn(V, V) -> Skin + Sync + Send + 'static) {
    s.add(V(a[0] - wide, a[1] - wide, back), V(a[0] + a[2] + wide, a[1] + a[3] + wide, front), move |p| {
        let d = boxy(p.0, p.1, a, r).abs() - wide / 2.0;
        slab(d, p.2, back - 2.0, front, wide * 0.48)
    }, paint);
}

fn nut(s: &mut Scene, x: f32, y: f32, r: f32, z: f32, turn: f32) {
    s.add(V(x - r * 1.3, y - r * 1.3, z), V(x + r * 1.3, y + r * 1.3, z + 2.0), move |p| disc(p, x, y, r * 1.28, z - 1.0, z + 1.6, 0.6), nickel);
    let (sn, cs) = turn.sin_cos();
    s.add(V(x - r * 1.2, y - r * 1.2, z), V(x + r * 1.2, y + r * 1.2, z + 8.0), move |p| {
        let (u, v) = (p.0 - x, p.1 - y);
        let q = (u * u + v * v).sqrt();
        slab(hex(u * cs + v * sn, v * cs - u * sn, r), p.2, z, z + 7.0, 0.7).max((q - r * 1.08 + (p.2 - z - 5.0).max(0.0) * 1.4) * 0.7).max(r * 0.6 - q)
    }, chrome);
}
fn jacks(s: &mut Scene, state: State) {
    let ys = [150.0, 214.0];
    for (k, y) in ys.into_iter().enumerate() {
        let x = 118.0;
        nut(s, x, y, 15.0, PLATE, 0.3 + k as f32);
        s.add(V(x - 11.0, y - 11.0, PLATE), V(x + 11.0, y + 11.0, 4.0), move |p| disc(p, x, y, 10.0, PLATE, 3.0, 1.0).max(6.2 - ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt()), chrome);
        s.add(V(x - 7.0, y - 7.0, PLATE), V(x + 7.0, y + 7.0, PLATE + 1.0), move |p| disc(p, x, y, 7.0, PLATE - 2.0, PLATE + 0.6, 0.2), |_, n| Skin::new(V(0.004, 0.004, 0.004), 0.7, 0.02, n));
    }
    let (x, y) = (118.0, ys[(state & 1) as usize]);
    // Right-angle plug, then a cloth cable off the left side.
    s.add(V(x - 15.0, y - 15.0, 0.0), V(x + 15.0, y + 15.0, 24.0), move |p| disc(p, x, y, 14.0, 5.0, 21.0, 3.0), chrome);
    s.add(V(x - 60.0, y - 11.0, 0.0), V(x, y + 11.0, 24.0), move |p| {
        let q = ((p.1 - y).powi(2) + (p.2 - 13.0).powi(2)).sqrt();
        let u = x - p.0;
        let r = if u > 47.0 { 7.0 } else { 8.6 - 0.7 * ((u * 1.1).sin() > 0.5 && u > 22.0 && u < 42.0) as i32 as f32 };
        slab(q - r, -u, -56.0, -8.0, 1.2) * 0.9
    }, |p, n| if p.0 < 73.0 { bakelite(V(0.02, 0.02, 0.02))(p, n) } else { chrome(p, n) });
    let end = 262.0;
    let path: Arc<Vec<V>> = Arc::new((0..=22).map(|i| {
        let t = i as f32 / 22.0;
        let e = t * t * (3.0 - 2.0 * t);
        V(x - 52.0 - 92.0 * t, y + (end - y) * e, 13.0 - 6.5 * (t * 3.0).min(1.0))
    }).collect());
    let q = path.clone();
    s.add(V(-30.0, y - 8.0, 0.0), V(x - 48.0, end + 8.0, 20.0), move |p| path.windows(2).map(|w| capsule(p, w[0], w[1], 5.4, 5.4)).fold(1e9, f32::min), move |p, n| {
        // Braid: two sets of threads crossing round the cable.
        let mut along = 0.0;
        let mut best = (1e9f32, 0.0, V::default());
        for w in q.windows(2) {
            let d = w[1] - w[0];
            let t = ((p - w[0]).dot(d) / d.dot(d)).clamp(0.0, 1.0);
            let e = (p - w[0] - d * t).len();
            if e < best.0 { best = (e, along + t * d.len(), d.norm()); }
            along += d.len();
        }
        let side = V(best.2 .1, -best.2 .0, 0.0);
        let turn = n.dot(side).atan2(n.2) * 5.4;
        let (a, b) = ((best.1 + turn) / 3.4, (best.1 - turn) / 3.4);
        let over = (a.floor() as i32 + b.floor() as i32) & 1 == 0;
        let t = if over { fr(a) } else { fr(b) };
        let dark = (b.floor() as i32).rem_euclid(4) == 0 && !over;
        let k = if dark { c(0x5a2a16) } else { c(0xd9b567) };
        Skin::new(k * (0.45 + 0.55 * (t * 3.1416).sin()), 0.6, 0.03, (n + best.2 * ((t - 0.5) * 0.7)).norm())
    });
}
fn toggles(s: &mut Scene, state: State) {
    for (x, bit) in [(1230.0, 2), (1335.0, 4)] {
        let y = KNOB_Y + 3.0;
        nut(s, x, y, 13.0, PLATE, 0.5);
        let up = if state & bit != 0 { -1.0 } else { 1.0 };
        let (a, b) = (V(x, y, 1.0), V(x, y + up * 20.0, 30.0));
        s.add(V(x - 9.0, y - 30.0, -4.0), V(x + 9.0, y + 30.0, 40.0), move |p| both((p - a).len() - 7.4, both(capsule(p, a, b, 3.4, 5.4), ellipsoid(p, b, V(6.6, 7.4, 7.4)), 3.0), 1.5), |p, n| Skin { rough: 0.10, ..chrome(p, n) });
    }
}
fn jewel(s: &mut Scene, state: State) {
    let (x, y, lit) = (1445.0, KNOB_Y, state & 8 != 0);
    nut(s, x, y, 24.0, PLATE, 0.1);
    s.add(V(x - 24.0, y - 24.0, PLATE), V(x + 24.0, y + 24.0, 8.0), move |p| { let q = ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt(); (((q - 20.5).powi(2) + (p.2 - 1.0).powi(2)).sqrt() - 3.6).min(disc(p, x, y, 20.0, PLATE, 0.0, 0.5)) }, |p, n| Skin { rough: 0.12, ..chrome(p, n) });
    s.add(V(x - 19.0, y - 19.0, 0.0), V(x + 19.0, y + 19.0, 22.0), move |p| {
        let q = V(p.0 - x, p.1 - y, p.2);
        let mut d = q.2 - 17.0;
        for (tilt, off, reach) in [(0.42f32, 0.0f32, 19.2f32), (0.85, 0.393, 19.4), (1.25, 0.0, 19.0)] {
            let a = ((q.1.atan2(q.0) - off) / 0.7854).round() * 0.7854 + off;
            let n = V(a.cos() * tilt.sin(), a.sin() * tilt.sin(), tilt.cos());
            d = d.max(q.dot(n) - reach + 1.0);
        }
        d.max((q.0 * q.0 + q.1 * q.1).sqrt() - 18.0) * 0.9
    }, move |p, n| {
        // Light bounces about inside cut glass, so every facet shows its own shade.
        let (u, v) = ((p.0 - x) / 18.0, (p.1 - y) / 18.0);
        let q = (u * u + v * v).sqrt();
        let facet = hash((n.0 * 9.0).round() as i32, (n.1 * 9.0).round() as i32, 4);
        let inner = fr(facet * 3.0 + (u * n.1 - v * n.0) * 2.2 + q * 1.3);
        let k = V(0.10, 0.045, 0.42).mix(V(0.40, 0.30, 1.0), inner);
        let mut s = Skin::new(k * 0.35, 0.05, 0.07, n);
        s.emit = if lit { V(0.42, 0.20, 1.9) * (0.35 + 1.0 * inner) + V(1.6, 1.3, 2.6) * (1.0 - q).max(0.0).powi(2) } else { k * (0.05 + 0.12 * inner) };
        s
    });
}

fn chicken(s: &mut Scene, x: f32, y: f32, z: f32, angle: f32) {
    let (sn, cs) = angle.to_radians().sin_cos();
    // Seen from above: a round tail, a waist, and a beak that points at the number. Up is the way it points.
    let side = [(0.0, -41.0), (3.0, -37.0), (6.3, -25.0), (9.6, -12.0), (12.0, 2.0), (12.6, 14.0), (10.5, 23.5), (5.5, 28.5)];
    let mut pts: Vec<(f32, f32)> = side.to_vec();
    pts.push((0.0, 29.6));
    pts.extend(side[1..].iter().rev().map(|&(x, y)| (-x, y)));
    let outline = smooth(&pts, 4);
    let cream = |p: V, n: V| {
        let k = c(0xdcc592).mix(c(0xc0a064), st(0.35, 0.85, fbm(p.0 * 0.05, p.1 * 0.05, 200)) * 0.6);
        Skin::new(k, 0.22, 0.05, n)
    };
    s.add(V(x - 32.0, y - 32.0, z), V(x + 32.0, y + 32.0, z + 15.0), move |p| {
        let q = ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt();
        // A skirt that slopes up to the grip.
        let top = z + 5.0 + 8.0 * st(31.0, 13.0, q);
        slab(q - 30.0, p.2 - (top - z - 13.0), z - 9.0, z + 13.0, 2.4) * 0.8
    }, cream);
    s.add(V(x - 44.0, y - 44.0, z), V(x + 44.0, y + 44.0, z + 38.0), move |p| {
        let (u, v) = (p.0 - x, p.1 - y);
        let (u, v) = (u * cs + v * sn, v * cs - u * sn);
        let d = polygon(&outline, u, v);
        // The sides lean in towards the top and the beak drops down to the panel.
        let h = p.2 - z;
        let crest = 31.0 - 13.0 * st(-4.0, -41.0, v) - 4.0 * st(14.0, 30.0, v);
        let lean = 0.17 * (h - 4.0).max(0.0);
        slab(d + lean, h, 1.5, crest, 3.2) * 0.8
    }, move |p, n| {
        let (u, v) = (p.0 - x, p.1 - y);
        let (u, v) = (u * cs + v * sn, v * cs - u * sn);
        if u.abs() < 1.0 && v < -13.0 && n.2 > 0.35 { return Skin::new(V(0.03, 0.02, 0.015), 0.4, 0.04, (n + V(u * 0.5 * cs, u * 0.5 * sn, 0.0)).norm()); }
        cream(p, n)
    });
}

fn neck(s: &mut Scene) {
    let head = Arc::new(smooth(&[(1150.0, 406.0), (1206.0, 405.0), (1222.0, 398.0), (1240.0, 386.0), (1262.0, 383.0), (1330.0, 401.0), (1400.0, 421.0), (1470.0, 442.0), (1512.0, 456.0), (1530.0, 474.0), (1521.0, 496.0), (1496.0, 504.0), (1474.0, 518.0), (1450.0, 541.0), (1416.0, 556.0), (1370.0, 560.0), (1320.0, 557.0), (1270.0, 562.0), (1238.0, 560.0), (1216.0, 555.0), (1204.0, 554.0), (1150.0, 554.0)], 5));
    s.add(V(1196.0, 380.0, -40.0), V(1534.0, 566.0, BOARD - 8.0), move |p| {
        let d = polygon(&head, p.0, p.1).max(1204.0 - p.0);
        slab(d, p.2, -34.0, BOARD - 9.0, 3.6)
    }, |p, n| {
        let mut k = maple(p, n, 0.98);
        let logo = LOGO.get_or_init(Script::new);
        // Below the strings, and running the way they do.
        let (u, v) = ((p.0 - 1326.0) / 0.72, (p.1 - 545.0 + (p.0 - 1326.0) * 0.12) / 0.72);
        if u > -20.0 && u < 190.0 && v.abs() < 60.0 && n.2 > 0.9 { let d = logo.at(u, v); if d < 0.0 { k = Skin::new(V(0.018, 0.012, 0.010), 0.25, 0.05, n); } else if d < 0.75 { k = Skin::new(c(0xd8aa4c), 0.3, 0.05, n); } }
        k
    });
    s.add(V(20.0, 376.0, -40.0), V(1202.0, 584.0, BOARD), |p| {
        let w = half(p.0);
        let d = ((p.1 - NECK_Y).abs() - w).max(p.0 - 1201.0);
        let round = 5.0 * ((p.1 - NECK_Y) / w).powi(2);
        slab(d, p.2 + round, -40.0, BOARD, 3.0) * 0.95
    }, |p, n| {
        for f in [3, 5, 7, 9, 12, 15, 17, 19, 21] {
            let x = (fret(f as f32) + fret(f as f32 - 1.0)) / 2.0;
            let ys: &[f32] = if f == 12 { &[-42.0, 42.0] } else { &[0.0] };
            for y in ys {
                let q = ((p.0 - x).powi(2) + (p.1 - NECK_Y - y).powi(2)).sqrt();
                if q < 7.4 { return Skin::new(V(0.016, 0.013, 0.012) * (0.8 + 0.6 * noise(p.0, p.1, 300)), 0.3, 0.05, n); }
                if q < 8.1 { return Skin::new(V(0.10, 0.045, 0.018), 0.3, 0.05, n); }
            }
        }
        // Wear: fingers have rubbed the lacquer darker between the low frets, and grime sits against the wire.
        let mut near = 1e9f32;
        for f in 0..=22 { near = near.min((p.0 - fret(f as f32)).abs()); }
        let worn = st(0.45, 0.8, fbm(p.0 * 0.012, p.1 * 0.02, 310)) * st(200.0, 900.0, p.0);
        maple(p, n, (0.78 + 0.22 * st(1.5, 7.0, near)) * (1.0 - 0.16 * worn))
    });
    for f in 1..=22 {
        let x = fret(f as f32);
        let w = half(x) - 1.2;
        s.add(V(x - 3.2, NECK_Y - w, BOARD - 6.0), V(x + 3.2, NECK_Y + w, BOARD + 4.0), move |p| {
            let v = p.1 - NECK_Y;
            let z = p.2 - BOARD + 5.0 * (v / half(x)).powi(2);
            let q = (((p.0 - x) / 2.7).powi(2) + (z / 3.3).powi(2)).sqrt();
            ((q - 1.0) * 2.4).max(v.abs() - w + (z - 0.5).max(0.0) * 0.6) * 0.85
        }, |p, n| { let g = 1.0 - 0.25 * st(0.3, 0.9, noise(p.0 * 2.0, p.1 * 0.3, 320)); Skin::metal(V(0.80, 0.77, 0.72) * g, 0.20, n) });
    }
    // Bone nut, with a slot for every string.
    s.add(V(1199.0, NECK_Y - 74.0, BOARD - 14.0), V(1211.0, NECK_Y + 74.0, BOARD + 6.0), |p| {
        let v = p.1 - NECK_Y;
        let d = boxy(p.0, p.1, [1199.5, NECK_Y - 73.5, 10.5, 147.0], 2.0);
        let mut d = slab(d, p.2 + 4.0 * (v / 74.0).powi(2), BOARD - 14.0, BOARD + 5.5, 1.8);
        for k in 0..6 { let y = -62.0 + 24.8 * k as f32; let r = 2.4 - 0.25 * k as f32; d = d.max(r - ((v - y).powi(2) + (p.2 - BOARD - 5.6).powi(2)).sqrt()); }
        d * 0.9
    }, |p, n| Skin::new(c(0xeee3c6) * (0.9 + 0.1 * noise(p.0 * 0.6, p.1 * 0.2, 330)), 0.25, 0.05, n));
    for k in 0..6 {
        let (x, y) = post(k);
        // The knob sticks out past the top edge.
        let (ex, ey) = (x + 11.0, y - 47.0);
        s.add(V(x - 5.0, ey - 2.0, -30.0), V(ex + 5.0, y, -14.0), move |p| capsule(p, V(x, y, -26.0), V(ex, ey, -26.0), 3.6, 3.0), chrome);
        s.add(V(ex - 16.0, ey - 24.0, -38.0), V(ex + 20.0, ey + 6.0, -10.0), move |p| {
            let (u, v) = (p.0 - ex, p.1 - ey);
            let (u, v) = (u * 0.974 + v * 0.228, v * 0.974 - u * 0.228);
            let q = V(u, v, p.2 + 26.0);
            both(ellipsoid(q, V(0.0, -11.0, 0.0), V(14.0, 10.0, 6.8)), capsule(q, V(0.0, 1.0, 0.0), V(0.0, -6.0, 0.0), 4.6, 5.0), 3.0) * 0.85
        }, |p, n| Skin { rough: 0.10, ..chrome(p, n) });
        let z = BOARD - 9.0;
        s.add(V(x - 12.0, y - 12.0, z), V(x + 12.0, y + 12.0, z + 3.0), move |p| disc(p, x, y, 11.0, z - 1.0, z + 2.4, 1.2), chrome);
        s.add(V(x - 7.0, y - 7.0, z), V(x + 7.0, y + 7.0, z + 22.0), move |p| {
            let q = ((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt();
            let waist = 1.3 * (1.0 - ((p.2 - z - 9.0) / 5.0).powi(2)).max(0.0);
            slab(q - 6.4 + waist, p.2, z, z + 18.0, 1.0).max(1.2 - (p.1 - y - (p.0 - x) * 0.2).abs().max(z + 13.0 - p.2)) * 0.8
        }, chrome);
    }
}
static LOGO: std::sync::OnceLock<Script> = std::sync::OnceLock::new();
/// Where string `k`, low string first, winds on to its tuner.
fn post(k: usize) -> (f32, f32) { (1252.0 + 45.0 * k as f32, 419.0 + 12.4 * k as f32) }

fn badge(s: &mut Scene) {
    let a = [688.0, 279.0, 224.0, 46.0];
    s.add(V(a[0], a[1], 0.0), V(a[0] + a[2], a[1] + a[3], 8.0), move |p| slab(boxy(p.0, p.1, a, 9.0), p.2, -2.0, 6.0, 2.4), move |p, n| {
        let d = boxy(p.0, p.1, a, 9.0);
        if d > -5.4 && d < -3.4 { return brass(p, n); }
        let (u, v) = ((p.0 - 744.0) / 0.70, (p.1 - 311.0) / 0.70);
        let q = LOGO.get_or_init(Script::new).at(u, v);
        if q < 0.0 { let e = 0.3; let g = |x: f32, y: f32| LOGO.get().unwrap().at(x, y); let t = V(g(u + e, v) - q, g(u, v + e) - q, 0.0) * (0.55 / e * st(-1.6, 0.0, q)); return Skin::metal(V(0.93, 0.70, 0.32), 0.24, (n + t).norm()); }
        Skin::new(V(0.012, 0.010, 0.010), 0.16, 0.05, n)
    });
    for x in [a[0] + 14.0, a[0] + a[2] - 14.0] { screw(s, x, a[1] + 23.0, 4.2, 6.0, x, false); }
}

fn meter(s: &mut Scene) {
    let a = METER;
    let (cx, cy) = (a[0] + a[2] / 2.0, a[1] + 190.0);
    let mut ink = Ink::new(a);
    let mut red = Ink::new(a);
    let sans = font("bahnschrift.ttf", 500.0);
    let serif = font("georgiai.ttf", 0.0);
    let r = 138.0;
    ink.arc(cx, cy, r, -52.0, 52.0, 1.6);
    for i in -50..=50i32 { if i % 5 == 0 {
        let t = (i as f32 * 1.04).to_radians();
        let long = if i % 25 == 0 { 15.0 } else if i % 10 == 0 { 10.0 } else { 6.0 };
        ink.line((cx + r * t.sin(), cy - r * t.cos()), (cx + (r + long) * t.sin(), cy - (r + long) * t.cos()), if i % 25 == 0 { 2.2 } else { 1.3 });
        if i % 25 == 0 { ink.word(&sans, &i.abs().to_string(), cx + (r + 24.0) * t.sin(), cy - (r + 22.0) * t.cos() + 4.0, 14.0, 0.0); }
    } }
    red.arc(cx, cy, r - 5.0, -5.2, 5.2, 5.0);
    ink.word(&serif, "flat", cx - 58.0, cy - 88.0, 16.0, 0.4);
    ink.word(&serif, "sharp", cx + 58.0, cy - 88.0, 16.0, 0.4);
    ink.word(&sans, "CENTS", cx, cy - 104.0, 10.5, 2.0);
    let face = [a[0] + 14.0, a[1] + 14.0, a[2] - 28.0, a[3] - 28.0];
    s.add(V(a[0], a[1], -4.0), V(a[0] + a[2], a[1] + a[3], 20.0), move |p| {
        let d = boxy(p.0, p.1, a, 20.0).max(-boxy(p.0, p.1, face, 11.0) + 0.25 * (p.2 - 4.0).max(0.0));
        slab(d, p.2, -4.0, 17.0, 5.0) * 0.9
    }, bakelite(V(0.016, 0.014, 0.014)));
    s.add(V(face[0] - 4.0, face[1] - 4.0, 0.0), V(face[0] + face[2] + 4.0, face[1] + face[3] + 4.0, 3.0), move |p| slab(boxy(p.0, p.1, face, 6.0) - 3.0, p.2, 0.0, 2.0, 0.3), move |p, n| {
        let mut s = paper(p, n);
        s.color = s.color.mix(c(0xf7e6b4), 0.5);
        s.rough = 0.6;
        let t = dust(p);
        if red.at(p.0, p.1) > t.clamp(0.02, 0.98) { s.color = c(0xb03224); }
        if ink.at(p.0, p.1) > t.clamp(0.02, 0.98) { s.color = V(0.02, 0.015, 0.012); }
        // A lamp behind the card, low in the middle.
        let glow = (-((p.0 - cx) / 150.0).powi(2) - ((p.1 - cy) / 120.0).powi(2)).exp();
        s.emit = s.color * V(0.50, 0.32, 0.13) * (0.12 + 0.75 * glow);
        s
    });
    // A black mask over the lower part of the card, where the needle comes from. The note is written on it.
    s.add(V(face[0] - 4.0, cy - 74.0, 2.0), V(face[0] + face[2] + 4.0, face[1] + face[3] + 6.0, 9.0), move |p| {
        let top = cy - 66.0 - 5.0 * (1.0 - ((p.0 - cx) / 150.0).powi(2));
        slab((top - p.1).max((p.0 - cx).abs() - 154.0), p.2, 2.0, 8.0, 1.6) * 0.9
    }, |_, n| Skin::new(V(0.013, 0.011, 0.011), 0.5, 0.045, n));
}


fn roll(s: &mut Scene) {
    let a = PAPER;
    ring(s, a, 8.0, 8.0, -20.0, 5.0, brass);
    // Paper comes off one roller and goes on to the other.
    s.add(V(a[0] - 4.0, a[1] - 4.0, -50.0), V(a[0] + a[2] + 4.0, a[1] + a[3] + 4.0, -14.0), move |p| {
        let u = (p.0 - a[0]).min(a[0] + a[2] - p.0);
        let r = 26.0;
        let top = if u < r { -16.0 - r + (r * r - (r - u).min(r - 0.6).powi(2)).max(0.0).sqrt() } else { -16.0 };
        (p.2 - top) * 0.6
    }, paper);
    for (x, y) in [(a[0] - 13.0, a[1] - 13.0), (a[0] + a[2] + 13.0, a[1] - 13.0), (a[0] - 13.0, a[1] + a[3] + 13.0), (a[0] + a[2] + 13.0, a[1] + a[3] + 13.0)] { let _ = (x, y); }
}

const TUBE_X: [f32; 3] = [1318.0, 1395.0, 1472.0];
fn tubes(s: &mut Scene, state: State) {
    let lit = state & 16 != 0;
    ring(s, TUBES, 48.0, 6.0, -14.0, 3.0, chrome);
    for x in TUBE_X {
        let y0 = TUBES[1] - 28.0;
        // Plates with their ribs, the heater glowing in the gap, mica on top.
        for side in [-1.0f32, 1.0] {
            s.add(V(x + side * 9.0 - 9.0, y0 + 34.0, -46.0), V(x + side * 9.0 + 9.0, y0 + 118.0, -22.0), move |p| {
                let u = (p.0 - x) * side;
                let rib = 2.0 * (1.0 - ((u - 10.0) / 2.0).powi(2)).max(0.0);
                slab(boxy(u, p.1, [2.6, y0 + 38.0, 14.0, 72.0], 2.0), p.2 - rib, -44.0, -28.0, 1.2) * 0.8
            }, move |p, n| { let warm = (-((p.0 - x) / 7.0).powi(2)).exp() * (-((p.1 - 704.0) / 34.0).powi(2)).exp(); let mut s = Skin::new(V(0.055, 0.053, 0.055), 0.45, 0.10, n); if lit { s.emit = V(1.1, 0.26, 0.04) * (0.55 * warm); } s });
        }
        s.add(V(x - 3.0, y0 + 30.0, -40.0), V(x + 3.0, y0 + 122.0, -28.0), move |p| capsule(p, V(x, y0 + 36.0, -35.0), V(x, y0 + 116.0, -35.0), 1.1, 1.1), move |p, n| { let mut s = Skin::new(V(0.2, 0.17, 0.15), 0.5, 0.05, n); if lit { s.emit = V(7.0, 2.3, 0.5) * (0.55 + 0.45 * (-((p.1 - 704.0) / 26.0).powi(2)).exp()); } s });
        for y in [y0 + 50.0, y0 + 98.0] { s.add(V(x - 21.0, y - 2.0, -52.0), V(x + 21.0, y + 2.0, -20.0), move |p| { let q = ((p.0 - x).powi(2) + (p.2 + 36.0).powi(2)).sqrt(); (q - 20.0).max((p.1 - y).abs() - 1.0) }, |_, n| Skin::new(V(0.55, 0.52, 0.46), 0.5, 0.04, n)); }
        s.add(V(x - 28.0, y0 + 2.0, -66.0), V(x + 28.0, y0 + 150.0, -8.0), move |p| ((((p.0 - x).powi(2) + (p.2 + 36.0).powi(2)).sqrt() - 26.0).abs() - 0.3).max(y0 + 2.0 - p.1), |_, n| Skin { glass: true, ..Skin::new(V(0.93, 0.95, 0.95), 0.0, 0.045, n) });
    }
}

fn buttons(s: &mut Scene, state: State) {
    let sans = font("bahnschrift.ttf", 650.0);
    let a = [1245.0, 776.0, 300.0, 94.0];
    s.add(V(a[0], a[1], 0.0), V(a[0] + a[2], a[1] + a[3], 5.0), move |p| slab(boxy(p.0, p.1, a, 12.0), p.2, -2.0, 4.0, 1.6), |p, n| plate(p, n, 0.0));
    ring(s, [a[0] + 1.0, a[1] + 1.0, a[2] - 2.0, a[3] - 2.0], 12.0, 4.0, 0.0, 6.0, chrome);
    for (b, text, size, bit, color, dark) in [([1259.0, 790.0, 176.0, 66.0], "EXPORT", 24.0, 32, c(0xe6d2a2), true), ([1449.0, 790.0, 82.0, 66.0], "CLEAR", 17.0, 64, c(0x6e1f1a), false)] {
        let mut ink = Ink::new(b);
        ink.word(&sans, text, b[0] + b[2] / 2.0, b[1] + 33.0 + size * 0.36, size, size * 0.11);
        let z = if state & bit != 0 { 9.0 } else { 19.0 };
        s.add(V(b[0] - 3.0, b[1] - 3.0, 3.0), V(b[0] + b[2] + 3.0, b[1] + b[3] + 3.0, 5.0), move |p| slab(boxy(p.0, p.1, b, 9.0) - 2.6, p.2, 0.0, 4.4, 0.2), |_, n| Skin::new(V(0.006, 0.005, 0.005), 0.7, 0.02, n));
        s.add(V(b[0], b[1], 0.0), V(b[0] + b[2], b[1] + b[3], z), move |p| {
            // Thumbs have hollowed the top a little.
            let (u, v) = ((p.0 - b[0] - b[2] / 2.0) / b[2] * 2.0, (p.1 - b[1] - b[3] / 2.0) / b[3] * 2.0);
            let dish = 2.6 * (1.0 - u * u).max(0.0) * (1.0 - v * v).max(0.0);
            slab(boxy(p.0, p.1, b, 8.0) + 0.10 * (p.2 - 4.0).max(0.0), p.2 + dish, 0.0, z, 3.6) * 0.85
        }, move |p, n| {
            let k = ink.at(p.0, p.1);
            if k > dust(p).clamp(0.02, 0.98) { return Skin::new(if dark { V(0.05, 0.022, 0.014) } else { c(0xeedfba) }, 0.45, 0.04, n); }
            bakelite(color)(p, n)
        });
    }
}

fn amp(state: State) -> Scene {
    let mut s = Scene::new(W, H);
    lights(&mut s, state);
    cabinet(&mut s);
    handle(&mut s);
    panel(&mut s);
    jacks(&mut s, state);
    toggles(&mut s, state);
    jewel(&mut s, state);
    neck(&mut s);
    badge(&mut s);
    meter(&mut s);
    roll(&mut s);
    tubes(&mut s, state);
    buttons(&mut s, state);
    s
}
fn bytes(s: &Shot) -> Vec<u8> { s.rgb.iter().flat_map(|c| c.map(|v| (v * 255.0 + 0.5) as u8)).collect() }

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize, d: f32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let t = std::time::Instant::now();
    if a.first().map(|s| s.as_str()) == Some("look") {
        let mut scene = amp(n(4, 30.0) as u32);
        for (k, x) in KNOBS.into_iter().enumerate() { chicken(&mut scene, x, KNOB_Y, PLATE, -135.0 + 270.0 * [0.3, 0.5, 0.5, 0.0, 0.0, 0.75][k]); }
        let shot = render(&mut scene, [n(5, 0.0), n(6, 0.0), n(7, W), n(8, H)], n(2, 0.5), n(3, 16.0) as usize);
        save(&a[1], shot.w, shot.h, &bytes(&shot), false);
        println!("{}x{} in {:.1?}", shot.w, shot.h, t.elapsed());
        return;
    }
    std::fs::create_dir_all("../assets").unwrap();
    let only = a.first().cloned().unwrap_or_default();
    if only.is_empty() || only == "base" {
        let s = render(&mut amp(0), [0.0, 0.0, W, H], SCALE, 48);
        save("../assets/amp.png", s.w, s.h, &bytes(&s), false);
        println!("amp {:.0?}", t.elapsed());
    }
    if only.is_empty() || only == "parts" {
        for (name, bit, area) in PARTS {
            let s = render(&mut amp(bit), area, SCALE, 48);
            save(&format!("../assets/{name}.png"), s.w, s.h, &bytes(&s), false);
        }
        println!("parts {:.0?}", t.elapsed());
    }
    if only == "icon" {
        // One knob on the brown panel, cut to a rounded square.
        let mut s = Scene::new(W, H);
        lights(&mut s, 0);
        let (x, y, r) = (675.0, 166.0, 46.0);
        s.add(V(x - 90.0, y - 90.0, PLATE - 9.0), V(x + 90.0, y + 90.0, PLATE), |p| p.2 - PLATE, |p, n| plate(p, n, 0.0));
        chicken(&mut s, x, y + 3.0, PLATE, 38.0);
        let edge = [x - r + 1.0, y - r + 1.0, 2.0 * r - 2.0, 2.0 * r - 2.0];
        ring(&mut s, edge, 17.0, 4.0, PLATE, 4.0, brass);
        let n = 256usize;
        let shot = render(&mut s, [x - r - 2.0, y - r - 2.0, 2.0 * r + 4.0, 2.0 * r + 4.0], n as f32 / (2.0 * r + 4.0), 200);
        let big: Vec<[f32; 4]> = (0..n * n).map(|i| {
            let u = 1.0 / (n as f32 / (2.0 * r + 4.0));
            let d = boxy(x - r - 2.0 + (i % n) as f32 * u, y - r - 2.0 + (i / n) as f32 * u, edge, 17.0) - 1.6;
            let a = (0.5 - d / u).clamp(0.0, 1.0);
            let c = shot.rgb[i];
            [c[0] * a, c[1] * a, c[2] * a, a]
        }).collect();
        std::fs::create_dir_all("../icon").unwrap();
        let mut files = vec![];
        for m in [256usize, 128, 64, 48, 32, 16] {
            let k = n as f32 / m as f32;
            let mut out = vec![];
            for j in 0..m { for i in 0..m {
                let mut v = [0.0f32; 4];
                let mut all = 0.0;
                for q in (j as f32 * k) as usize..((j + 1) as f32 * k).ceil() as usize { for p in (i as f32 * k) as usize..((i + 1) as f32 * k).ceil() as usize { let b = big[q.min(n - 1) * n + p.min(n - 1)]; for c in 0..4 { v[c] += b[c]; } all += 1.0; } }
                let a = v[3] / all;
                for c in 0..3 { out.push((v[c] / all / a.max(1e-3) * 255.0 + 0.5).min(255.0) as u8); }
                out.push((a * 255.0 + 0.5) as u8);
            } }
            let at = format!("../icon/{m}.png");
            save(&at, m, m, &out, true);
            files.push((m, std::fs::read(&at).unwrap()));
            if m == 256 { std::fs::rename(&at, "../icon/icon.png").unwrap(); } else { std::fs::remove_file(&at).unwrap(); }
        }
        let mut ico = vec![0, 0, 1, 0, files.len() as u8, 0];
        let mut from = 6 + 16 * files.len();
        for (m, f) in &files { ico.extend([*m as u8, *m as u8, 0, 0, 1, 0, 32, 0]); ico.extend((f.len() as u32).to_le_bytes()); ico.extend((from as u32).to_le_bytes()); from += f.len(); }
        for (_, f) in &files { ico.extend(f); }
        std::fs::write("../icon/icon.ico", ico).unwrap();
    }
    if only.is_empty() || only == "knob" {

        let side = (KNOB * SCALE) as usize;
        let (across, down) = (10, 11);
        let mut out = vec![0u8; side * across * side * down * 4];
        for f in 0..=100 {
            let mut s = Scene::new(W, H);
            lights(&mut s, 0);
            let (x, y) = (675.0, KNOB_Y);
            chicken(&mut s, x, y, PLATE, -135.0 + 2.7 * f as f32);
            for o in &mut s.objs { o.tag = 1; }
            s.add(V(x - 90.0, y - 90.0, PLATE - 9.0), V(x + 90.0, y + 90.0, PLATE), |p| p.2 - PLATE, |_, n| Skin::new(V(0.001, 0.001, 0.001), 1.0, 0.0, n));
            let shot = render(&mut s, [x - KNOB / 2.0, y - KNOB / 2.0, KNOB, KNOB], SCALE, 32);
            let open = shot.light[0].max(shot.light[side - 1]);
            for i in 0..side * side {
                let m = shot.mask[i];
                let shade = if m < 0.5 { (1.0 - shot.light[i] / open).clamp(0.0, 1.0) } else { 0.6 };
                // The edge of the tile must be clear.
                let (px, py) = ((i % side) as f32, (i / side) as f32);
                let rim = px.min(py).min(side as f32 - 1.0 - px).min(side as f32 - 1.0 - py);
                // The panel gamma makes a linear shadow look heavier.
                let shade = (1.0 - (1.0 - shade).powf(0.5)) * st(0.0, 10.0, rim) * (1.0 - m);
                let alpha = m + shade;
                let v = shot.linear[i] * (1.0 / m.max(0.02));
                let at = ((f / across * side + i / side) * side * across + f % across * side + i % side) * 4;
                for (c, v) in [v.0, v.1, v.2].into_iter().enumerate() { out[at + c] = (film(v) * m / alpha.max(1e-3) * 255.0 + 0.5) as u8; }
                out[at + 3] = (alpha * 255.0 + 0.5) as u8;
            }
        }
        save("../assets/knob.png", side * across, side * down, &out, true);
        println!("knob {:.0?}", t.elapsed());
    }
}
/// One knob picture, in panel units.
const KNOB: f32 = 108.0;
/// Pieces of the amp in their other position. The plugin lays them over the picture of the whole.
const PARTS: [(&str, State, [f32; 4]); 7] = [
    ("jack", 1, [0.0, 92.0, 186.0, 200.0]),
    ("record", 2, [1179.0, 112.0, 104.0, 112.0]),
    ("live", 4, [1284.0, 112.0, 104.0, 112.0]),
    ("lamp", 8, [1390.0, 104.0, 132.0, 116.0]),
    ("tubes", 16, [1240.0, 646.0, 310.0, 116.0]),
    ("export", 32, [1246.0, 776.0, 196.0, 94.0]),
    ("clear", 64, [1442.0, 776.0, 102.0, 94.0]),
];

