//! A made-up guitar for the checks: every note, string, bend and wobble in it is known.
use crate::music::TUNINGS;

#[derive(Clone, Copy, Debug)]
pub enum Move {
    Still,
    /// Up by this many semitones, starting and arriving at these seconds.
    Bend(f32, f32, f32),
    /// Rate and depth, from 0.25 s on.
    Vibrato(f32, f32),
}
#[derive(Clone, Copy, Debug)]
pub struct Pluck {
    pub string: usize,
    pub fret: i32,
    pub at: f64,
    pub len: f64,
    pub level: f32,
    pub how: Move,
}
impl Pluck {
    pub fn pitch(&self, tuning: usize) -> i32 {
        TUNINGS[tuning][self.string] + self.fret
    }
    pub fn bend(&self, t: f32) -> f32 {
        match self.how {
            Move::Still => 0.,
            Move::Bend(to, a, b) => {
                let u = ((t - a) / (b - a)).clamp(0., 1.);
                to * u * u * (3. - 2. * u)
            }
            Move::Vibrato(hz, depth) => depth * ((t - 0.25) / 0.15).clamp(0., 1.) * (std::f32::consts::TAU * hz * (t - 0.25)).sin(),
        }
    }
}
pub fn render(plucks: &[Pluck], tuning: usize, rate: f64, seconds: f64) -> Vec<f32> {
    let mut out = vec![0f32; (seconds * rate) as usize];
    let mut seed = 0x1234_5678_9abc_def1u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 40) as f32 / 8388608. - 1.
    };
    for x in &mut out {
        *x = random() * 0.00012;
    }
    // Stiffness of each open string, low to high.
    let stiff = [1.1e-4, 8e-5, 5e-5, 4e-5, 2.2e-5, 1.2e-5];
    for p in plucks {
        let f0 = 440. * 2f64.powf((p.pitch(tuning) as f64 - 69.) / 12.);
        let b = stiff[p.string] * 2f64.powf(p.fret as f64 / 6.);
        let pick = 0.13 * 2f64.powf(p.fret as f64 / 12.);
        let coil = 0.18 * 2f64.powf(p.fret as f64 / 12.);
        let from = (p.at * rate) as usize;
        let frames = ((p.len + 0.06) * rate) as usize;
        let most = ((9000. / f0) as usize).clamp(4, 36);
        for n in 1..=most {
            let h = n as f64;
            let ratio = h * (1. + b * h * h).sqrt();
            let gain = (h * std::f64::consts::PI * pick).sin() * (h * std::f64::consts::PI * coil).sin() / h.powf(1.15);
            let decay = 1. / (0.35 + f0 / 330. * 0.35 + (h * f0 / 1000.).powi(2) * 0.16);
            let mut phase = h * 1.7;
            let mut hz = f0 * ratio;
            for i in 0..frames {
                let Some(x) = out.get_mut(from + i) else { break };
                let t = i as f64 / rate;
                if i % 32 == 0 {
                    hz = f0 * ratio * 2f64.powf(p.bend(t as f32) as f64 / 12.);
                }
                phase += std::f64::consts::TAU * hz / rate;
                let mut env = (-t / decay).exp() * (t / 0.0015).min(1.);
                if t > p.len {
                    env *= (-(t - p.len) / 0.012).exp();
                }
                *x += (phase.sin() * gain * env) as f32 * p.level;
            }
        }
        // The pick itself.
        for i in 0..(0.006 * rate) as usize {
            if let Some(x) = out.get_mut(from + i) {
                *x += random() * 0.05 * p.level * (1. - i as f32 / (0.006 * rate as f32));
            }
        }
    }
    out
}

pub struct Piece {
    pub name: &'static str,
    pub plucks: Vec<Pluck>,
    pub seconds: f64,
}
/// Frets low string first, -1 for a string that is not played.
pub const SHAPES: [(&str, [i32; 6]); 12] = [
    ("E", [0, 2, 2, 1, 0, 0]),
    ("Am", [-1, 0, 2, 2, 1, 0]),
    ("C", [-1, 3, 2, 0, 1, 0]),
    ("G", [3, 2, 0, 0, 0, 3]),
    ("D", [-1, -1, 0, 2, 3, 2]),
    ("Em", [0, 2, 2, 0, 0, 0]),
    ("F", [1, 3, 3, 2, 1, 1]),
    ("Bm", [-1, 2, 4, 4, 3, 2]),
    ("A5", [5, 7, 7, -1, -1, -1]),
    ("D5", [-1, 5, 7, 7, -1, -1]),
    ("Am7", [5, 7, 5, 5, 5, 5]),
    ("Dm", [-1, 5, 7, 7, 6, 5]),
];
pub fn pieces() -> Vec<Piece> {
    let one = |string, fret, at, len, how| Pluck { string, fret, at, len, level: 0.22, how };
    // A minor pentatonic at the fifth fret, up.
    let scale: Vec<Pluck> = [(0, 5), (0, 8), (1, 5), (1, 7), (2, 5), (2, 7), (3, 5), (3, 7), (4, 5), (4, 8), (5, 5), (5, 8)].iter().enumerate().map(|(i, &(s, f))| one(s, f, 0.3 + i as f64 * 0.4, 0.37, Move::Still)).collect();
    let quick: Vec<Pluck> = scale.iter().enumerate().map(|(i, p)| Pluck { at: 0.3 + i as f64 * 0.16, len: 0.15, ..*p }).collect();
    let chords: Vec<Pluck> = SHAPES
        .iter()
        .enumerate()
        .flat_map(|(i, (_, frets))| (0..6).filter(|&s| frets[s] >= 0).map(move |s| Pluck { string: s, fret: frets[s], at: 0.3 + i as f64 * 1.5 + s as f64 * 0.008, len: 1.35, level: 0.12, how: Move::Still }))
        .collect();
    let bends = vec![
        one(3, 7, 0.3, 1.5, Move::Bend(2., 0.2, 0.5)),
        one(4, 8, 2.1, 1.5, Move::Bend(2., 0.25, 0.45)),
        one(5, 8, 3.9, 1.5, Move::Bend(1., 0.2, 0.4)),
        one(3, 9, 5.7, 1.5, Move::Bend(1., 0.3, 0.6)),
    ];
    let vibrato = vec![one(3, 7, 0.3, 1.8, Move::Vibrato(5.5, 0.3)), one(4, 5, 2.4, 1.8, Move::Vibrato(5., 0.4)), one(5, 8, 4.5, 1.8, Move::Vibrato(6.2, 0.25)), one(2, 7, 6.6, 1.8, Move::Vibrato(4.8, 0.25))];
    let end = |v: &[Pluck]| v.iter().map(|p| p.at + p.len).fold(0., f64::max) + 0.6;
    [("scale", scale), ("quick run", quick), ("chords", chords), ("bends", bends), ("vibrato", vibrato)].into_iter().map(|(name, plucks)| Piece { name, seconds: end(&plucks), plucks }).collect()
}
