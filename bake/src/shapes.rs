//! Distances. The 2d ones are extruded towards the viewer.
use crate::trace::V;

pub fn boxy(x: f32, y: f32, a: [f32; 4], r: f32) -> f32 {
    let (qx, qy) = ((x - a[0] - a[2] / 2.0).abs() - a[2] / 2.0 + r, (y - a[1] - a[3] / 2.0).abs() - a[3] / 2.0 + r);
    qx.max(qy).min(0.0) + (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() - r
}
/// A flat shape between two depths, its rim rounded by `r`.
pub fn slab(d: f32, z: f32, back: f32, front: f32, r: f32) -> f32 {
    let (a, b) = (d + r, (z - (back + front) / 2.0).abs() - (front - back) / 2.0 + r);
    a.max(b).min(0.0) + (a.max(0.0).powi(2) + b.max(0.0).powi(2)).sqrt() - r
}
pub fn disc(p: V, x: f32, y: f32, radius: f32, back: f32, front: f32, r: f32) -> f32 {
    slab(((p.0 - x).powi(2) + (p.1 - y).powi(2)).sqrt() - radius, p.2, back, front, r)
}
pub fn hex(x: f32, y: f32, r: f32) -> f32 {
    let (x, y) = (x.abs(), y.abs());
    (x * 0.866 + y * 0.5).max(y) - r
}
pub fn capsule(p: V, a: V, b: V, ra: f32, rb: f32) -> f32 {
    let (q, d) = (p - a, b - a);
    let t = (q.dot(d) / d.dot(d)).clamp(0.0, 1.0);
    (q - d * t).len() - (ra + (rb - ra) * t)
}
pub fn ellipsoid(p: V, at: V, r: V) -> f32 {
    let q = p - at;
    let a = V(q.0 / r.0, q.1 / r.1, q.2 / r.2);
    let b = V(a.0 / r.0, a.1 / r.1, a.2 / r.2);
    let (k0, k1) = (a.len(), b.len());
    if k1 < 1e-6 { -r.0.min(r.1).min(r.2) } else { k0 * (k0 - 1.0) / k1 }
}
pub fn both(a: f32, b: f32, k: f32) -> f32 { let h = (k - (a - b).abs()).max(0.0) / k; a.min(b) - h * h * k * 0.25 }
pub fn polygon(pts: &[(f32, f32)], x: f32, y: f32) -> f32 {
    let (mut d, mut sign) = (1e9f32, 1.0f32);
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        let (ex, ey, wx, wy) = (b.0 - a.0, b.1 - a.1, x - a.0, y - a.1);
        let t = ((wx * ex + wy * ey) / (ex * ex + ey * ey)).clamp(0.0, 1.0);
        d = d.min((wx - ex * t).powi(2) + (wy - ey * t).powi(2));
        let (c1, c2, c3) = (y >= a.1, y < b.1, ex * wy > ey * wx);
        if (c1 && c2 && c3) || (!c1 && !c2 && !c3) { sign = -sign; }
        j = i;
    }
    sign * d.sqrt()
}
/// A smooth closed line through the points.
pub fn smooth(pts: &[(f32, f32)], steps: usize) -> Vec<(f32, f32)> {
    let n = pts.len();
    (0..n).flat_map(|i| {
        let (a, b, c, d) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n], pts[(i + 2) % n]);
        (0..steps).map(move |k| {
            let t = k as f32 / steps as f32;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t);
            (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1))
        })
    }).collect()
}
