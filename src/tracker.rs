//! Rust translation of Midicaster 1.0.5 Tracker, Period, Motion and inference.
//! Fixed-capacity scratch storage; allocate the tracker outside processing.
const H: [usize; 12] = [0, 12, 19, 24, 28, 31, 34, 36, 38, 40, 42, 43];
type Model = [f32; 2113];
static BASE: Model = include!("tracker/weights.rs");
static AMP: Model = include!("tracker/ampweights.rs");
static A_PICK: Model = include!("tracker/ampstarts.rs");
static R_PICK: Model = include!("tracker/rawstarts.rs");
fn net(m: &Model, x: &[f32; 64]) -> f32 {
    let mut h = [0.; 32];
    h.copy_from_slice(&m[2048..2080]);
    for (i, &a) in x.iter().enumerate() {
        if a != 0. {
            for j in 0..32 {
                h[j] += m[32 * i + j] * a
            }
        }
    }
    let mut y = m[2112];
    for j in 0..32 {
        y += h[j].max(0.) * m[2080 + j]
    }
    y
}
fn sigmoid(x: f32) -> f32 {
    1. / (1. + (-x).exp())
}
#[derive(Default)]
struct Period {
    pitch: f32,
    quality: f32,
    margin: f32,
    power: f32,
    purity: f32,
}
pub struct Tracker {
    pub level: [f32; 128],
    pub bend: [f32; 128],
    pub excursion: [f32; 128],
    pub onset: [f32; 128],
    pub ridge: [f32; 128],
    pub anchor: [f32; 128],
    pub history: [f32; 128],
    pub envelope: [f32; 128],
    pub smooth: [f32; 128],
    pub age: [i32; 128],
    pub lost: [i32; 128],
    pub delay: [i32; 128],
    pub cool: [i32; 128],
    pub moving: [i32; 128],
    pub rise: [i32; 128],
    pub life: [i32; 128],
    pub attack: [bool; 128],
    pub fundamental: [f32; 16],
    pub recent: [f32; 16],
    pub periodic: [f32; 16],
    pub ring: [f32; 4096],
    pub re: [f32; 4096],
    pub im: [f32; 4096],
    pub win: [f32; 3072],
    pub cs: [f32; 2048],
    pub sn: [f32; 2048],
    pub mag: [f32; 2048],
    pub past: [[f32; 160]; 16],
    pub prob: [[f32; 128]; 16],
    pub peaks: [f32; 16],
    pub pos: usize,
    pub dec: usize,
    pub count: usize,
    pub hop: usize,
    pub slot: usize,
    pub solo: usize,
    pub repick: usize,
    pub peak: f32,
    pub sum: f32,
    pub continuous: f32,
    pub prev: f32,
    pub seed: f32,
    pub scene: f32,
    pub agree: i32,
    pub gap: i32,
    pub poly_hold: i32,
    pub strike: i32,
    pub amp: bool,
    pub poly: bool,
    pub rate: f64,
}
impl Tracker {
    pub fn new(sr: f64) -> Self {
        let mut t = Self {
            level: [0.0; 128],
            bend: [0.0; 128],
            excursion: [0.0; 128],
            onset: [0.0; 128],
            ridge: [0.0; 128],
            anchor: [0.0; 128],
            history: [0.0; 128],
            envelope: [0.0; 128],
            smooth: [0.0; 128],
            age: [0; 128],
            lost: [0; 128],
            delay: [0; 128],
            cool: [0; 128],
            moving: [0; 128],
            rise: [0; 128],
            life: [0; 128],
            attack: [false; 128],
            fundamental: [0.0; 16],
            recent: [0.0; 16],
            periodic: [0.0; 16],
            ring: [0.0; 4096],
            re: [0.0; 4096],
            im: [0.0; 4096],
            win: [0.0; 3072],
            cs: [0.0; 2048],
            sn: [0.0; 2048],
            mag: [0.0; 2048],
            past: [[0.0; 160]; 16],
            prob: [[0.0; 128]; 16],
            peaks: [0.0; 16],
            pos: 0,
            dec: 0,
            count: 0,
            hop: 0,
            slot: 0,
            solo: 0,
            repick: 0,
            peak: 0.0,
            sum: 0.0,
            continuous: 0.0,
            prev: 0.0,
            seed: 0.0,
            scene: 0.0,
            agree: 0,
            gap: 0,
            poly_hold: 0,
            strike: 0,
            amp: false,
            poly: false,
            rate: 0.0,
        };
        t.setup(sr);
        t
    }
    pub fn setup(&mut self, sr: f64) {
        let sr = if sr.is_finite() {
            sr.clamp(8000., 384000.)
        } else {
            48000.
        };
        self.dec = ((sr / 22050. + 0.1) as usize).clamp(1, 32);
        self.rate = sr / self.dec as f64;
        for i in 0..3072 {
            self.win[i] = (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / 3072.).cos()) as f32;
        }
        for i in 0..2048 {
            let a = std::f64::consts::TAU * i as f64 / 4096.;
            self.cs[i] = a.cos() as f32;
            self.sn[i] = -a.sin() as f32;
        }
    }
    pub fn reset_voices(&mut self) {
        self.level.fill(0.0);
        self.bend.fill(0.0);
        self.excursion.fill(0.0);
        self.onset.fill(0.0);
        self.ridge.fill(0.0);
        self.anchor.fill(0.0);
        self.history.fill(0.0);
        self.envelope.fill(0.0);
        self.smooth.fill(0.0);
        self.age.fill(0);
        self.lost.fill(0);
        self.delay.fill(0);
        self.cool.fill(0);
        self.moving.fill(0);
        self.rise.fill(0);
        self.life.fill(0);
        self.attack.fill(false);
        self.fundamental.fill(0.0);
        self.recent.fill(0.0);
        self.periodic.fill(0.0);
        self.past.fill([0.; 160]);
        self.prob.fill([0.; 128]);
        self.peaks.fill(0.);
        self.slot = 0;
        self.solo = 0;
        self.repick = 0;
        self.continuous = 0.;
        self.prev = 0.;
        self.seed = 0.;
        self.scene = 0.;
        self.agree = 0;
        self.gap = 0;
        self.poly_hold = 0;
        self.strike = 0;
        self.poly = false;
    }
    pub fn feed(&mut self, v: f32) -> bool {
        self.sum += if v.is_finite() { v } else { 0. };
        self.count += 1;
        if self.count < self.dec {
            return false;
        }
        self.ring[self.pos] = self.sum / self.dec as f32;
        self.pos = (self.pos + 1) & 4095;
        self.count = 0;
        self.sum = 0.;
        self.hop += 1;
        if self.hop < 256 {
            return false;
        }
        self.hop = 0;
        true
    }
    pub fn analyze(&mut self, gate: f32) {
        let gate = gate.max(0.);
        for i in 0usize..4096 {
            let j = i.reverse_bits() >> (usize::BITS - 12);
            self.re[j] = if i < 3072 {
                self.ring[(self.pos + 1024 + i) & 4095] * self.win[i]
            } else {
                0.
            };
            self.im[j] = 0.;
        }
        for stage in 0..12 {
            let l = 1 << stage;
            for i in (0..4096).step_by(l * 2) {
                for j in 0..l {
                    let a = i + j;
                    let b = a + l;
                    let k = j * 2048 / l;
                    let x = self.re[b] * self.cs[k] - self.im[b] * self.sn[k];
                    let y = self.im[b] * self.cs[k] + self.re[b] * self.sn[k];
                    self.re[b] = self.re[a] - x;
                    self.im[b] = self.im[a] - y;
                    self.re[a] += x;
                    self.im[a] += y;
                }
            }
        }
        for i in 0..2048 {
            self.mag[i] = (self.re[i] * self.re[i] + self.im[i] * self.im[i]).sqrt() * 4. / 3072.;
        }
        self.peak = self.mag[9..900].iter().copied().fold(0., f32::max);
        let mut b = [0.; 160];
        let mut d = [0.; 160];
        for i in 3..2047 {
            let (l, v, r) = (self.mag[i - 1], self.mag[i], self.mag[i + 1]);
            if v < self.peak * 0.008 || v < gate * 0.025 || l >= v || r > v {
                continue;
            }
            let l = (l / v).max(1e-8).ln();
            let r = (r / v).max(1e-8).ln();
            let f = ((i as f32 + 0.5 * (l - r) / (l + r)) as f64 * self.rate / 4096.) as f32;
            let m = 69. + 12. * (f / 440.).log2();
            let p = (m + 0.5) as usize;
            if (15..=150).contains(&p) && v > b[p] {
                b[p] = v;
                d[p] = m - p as f32;
            }
        }
        self.evaluate(&b, &d, gate);
        self.articulation(&b, gate);
    }
    fn measure(&self) -> Period {
        let mut w = Period::default();
        if self.peak < 0.0005 {
            return w;
        }
        let span = (0.013 * self.rate) as usize;
        let max = (0.0068 * self.rate) as usize;
        let min = (0.00085 * self.rate) as usize;
        let mut x = [0.; 2048];
        let mut ac = [0.; 384];
        let offset = self.pos + 4096 - 1440;
        for j in 1024 - span - max..=1024 + span + max {
            x[j] = self.ring[(offset + j - 1021) & 4095] - self.ring[(offset + j - 1027) & 4095];
        }
        for i in offset - 145..offset + 145 {
            w.power += self.ring[i & 4095].powi(2)
        }
        w.power = (w.power / 290.).sqrt();
        let mut best = -1.;
        let mut lag = 0;
        for k in min..=max {
            let mut cross = 0.;
            let mut energy = 1e-12;
            for j in (1024 - span - k / 2..1024 + span - k / 2).step_by(3) {
                let (a, b) = (x[j], x[j + k]);
                cross += a * b;
                energy += a * a + b * b;
            }
            ac[k] = 2. * cross / energy;
            if k > min + 1 && ac[k - 1] > ac[k - 2] && ac[k - 1] >= ac[k] && ac[k - 1] > best {
                lag = k - 1;
                best = ac[lag];
            }
        }
        if lag == 0 || best < 0.42 {
            return w;
        }
        for k in min + 1..lag {
            if ac[k] > ac[k - 1] && ac[k] >= ac[k + 1] && ac[k] > best - 0.075 {
                lag = k;
                break;
            }
        }
        let l = ac[lag] - ac[lag - 1];
        let r = ac[lag] - ac[lag + 1];
        let period = lag as f32 + 0.5 * (l - r) / (l + r + 1e-9);
        w.pitch = 69. + 12. * ((self.rate as f32) / (440. * period)).log2();
        w.quality = ac[lag];
        let mut other = 0f32;
        for k in min + 1..max {
            let n = k as f32 / period;
            if ac[k] > ac[k - 1] && ac[k] >= ac[k + 1] && (n - n.round()).abs() > 0.085 {
                other = other.max(ac[k])
            }
        }
        w.margin = w.quality - other;
        let root = 4096. / period;
        let mut all = 1e-10;
        for k in 10..640 {
            let e = self.mag[k] * self.mag[k];
            all += e;
            let j = (k as f32 / root).round();
            if j > 0. && (k as f32 - j * root).abs() < 2.5 + 0.028 * j * root {
                w.purity += e
            }
        }
        w.purity /= all;
        w
    }

    fn evaluate(&mut self, b: &[f32; 160], d: &[f32; 160], gate: f32) {
        let mut v = [0.; 160];
        let mut score = [0.; 128];
        let mut strength = [0.; 128];
        if self.peak > gate * 0.52 {
            for i in 0..160 {
                v[i] = (b[i] / self.peak).sqrt()
            }
            for p in 36..=88 {
                let m = b[p].max(0.75 * b[p + 12].max(b[p + 19]));
                strength[p] = m;
                if m < gate * 0.45 || m < self.peak * 0.026 {
                    continue;
                }
                let mut x = [0.; 64];
                let mut k = 0;
                let mut push = |a| {
                    x[k] = a;
                    k += 1;
                };
                for h in H {
                    push(v[p + h])
                }
                for h in [0, 12, 19, 24] {
                    push(v[p + h - 1]);
                    push(v[p + h + 1])
                }
                for &h in &H[1..] {
                    for j in [0, 12, 19] {
                        push(if p >= 36 + h { v[p - h + j] } else { 0. })
                    }
                }
                for h in [0, 12, 19, 24, 28, 31] {
                    push(d[p + h].abs() * v[p + h])
                }
                for q in [p - 7, p + 7, p - 5, p + 5] {
                    push(v[q])
                }
                push((p as f32 - 58.) * 0.025);
                score[p] = sigmoid(0.88 * net(&AMP, &x) + 0.12 * net(&BASE, &x));
            }
        }
        let mut total = 1e-12;
        for p in 36..=88 {
            total += b[p] * b[p]
        }
        let mut source = 0;
        let mut most = 0.;
        for p in 36..=69 {
            if score[p] < 0.50 {
                continue;
            }
            let mut power = 0.;
            let mut parts = 0;
            for h in H {
                if p + h <= 88 {
                    power += b[p + h] * b[p + h];
                    if b[p + h] > 0.1 * self.peak {
                        parts += 1
                    }
                }
            }
            if parts >= 3 && power > most {
                source = p;
                most = power
            }
        }
        if source != 0 && most > total * 0.87 {
            for &k in &H[1..] {
                score[source + k] *= 0.12
            }
        }
        self.slot = (self.slot + 1) & 15;
        self.past[self.slot] = *b;
        self.prob[self.slot] = score;
        self.peaks[self.slot] = self.peak;
        let ago = |dt: usize| (self.slot + 16 - dt) & 15;
        let norm = self.peaks.iter().copied().fold(1e-6, f32::max);
        let mut fluxes = [0.; 4];
        for (idx, t) in [2, 5, 9, 14].iter().enumerate() {
            let mut diff = 0.;
            let mut den = 1e-6;
            for i in 36..=88 {
                diff += (b[i] - self.past[ago(*t)][i]).max(0.);
                den += b[i]
            }
            fluxes[idx] = diff / den;
        }
        for p in 36..=88 {
            self.onset[p] *= 0.81;
            if score[p] > 0.055 || b[p] > 0.065 * self.peak {
                let mut x = [0.; 64];
                let mut k = 0;
                let mut push = |a| {
                    x[k] = a;
                    k += 1;
                };
                for t in [0, 3, 6, 10, 15] {
                    let i = ago(t);
                    push(self.prob[i][p]);
                    push((self.peaks[i] / norm).sqrt());
                    for h in [0, 12, 19, 24, 28] {
                        push((self.past[i][p + h] / norm).sqrt())
                    }
                }
                for t in [0, 6] {
                    for q in [
                        p - 24,
                        p - 19,
                        p - 12,
                        p - 7,
                        p - 5,
                        p - 1,
                        p + 1,
                        p + 5,
                        p + 7,
                        p + 31,
                    ] {
                        push((self.past[ago(t)][q] / norm).sqrt())
                    }
                }
                for h in [0, 12, 19, 24] {
                    push(d[p + h].abs() * (b[p + h] / norm).sqrt())
                }
                for f in fluxes {
                    push(f)
                }
                push((p as f32 - 58.) * 0.025);
                self.onset[p] =
                    self.onset[p].max(sigmoid(net(if self.amp { &A_PICK } else { &R_PICK }, &x)));
            }
        }
        let mut paired = [false; 128];
        if self.amp {
            for p in 36..=76 {
                if b[p + 12] < 0.72 * self.peak
                    || self.peak < gate
                    || b[p + 24] > 0.21 * self.peak
                    || b[p + 31] > 0.39 * self.peak
                {
                    continue;
                }
                let support = (0..12)
                    .filter(|&j| {
                        let i = ago(j);
                        self.prob[i][p] > 0.25 && self.past[i][p] > 0.085 * self.peaks[i]
                    })
                    .count();
                if support >= 2
                    && (self.onset[p] > 0.23 || self.level[p] > 0.)
                    && b[p].max(b[p - 1].max(b[p + 1])) > 0.115 * self.peak
                {
                    paired[p] = true;
                    score[p] = score[p].max(0.95);
                    score[p + 12] *= 0.15;
                }
            }
        }
        let mut flux = 0.;
        let mut energy = 1e-8;
        let mut strongest = 0;
        let mut high = 0.;
        for p in 36..=88 {
            let a = b[p];
            flux += (a - self.history[p]).max(0.);
            energy += a;
            self.rise[p] = if a > gate * 0.8 && a > 1.55 * self.envelope[p] {
                10
            } else {
                (self.rise[p] - 1).max(0)
            };
            self.history[p] = a;
            self.envelope[p] += 0.16 * (a - self.envelope[p]);
            self.cool[p] = (self.cool[p] - 1).max(0);
            let sal = (a + 0.55 * b[p + 12] + 0.38 * b[p + 19] + 0.22 * b[p + 24])
                * score[p]
                * if self.level[p] > 0. { 1.15 } else { 1. };
            if sal > high {
                strongest = p;
                high = sal
            }
        }
        self.strike = if flux > energy * 0.17 || self.peak > self.scene * 1.27 {
            11
        } else {
            (self.strike - 1).max(0)
        };
        self.scene = self.peak.max(self.scene * 0.94);
        let mut distinct = 0;
        for p in 36usize..=88 {
            if score[p] < 0.54
                || b[p] < (gate * 0.75).max(self.peak * 0.105)
                || matches!(p.abs_diff(strongest), 1 | 12 | 19 | 24 | 28)
            {
                continue;
            }
            if self.level[p] > 0. || self.age[p] >= 2 || self.onset[p] > 0.65 {
                distinct += 1
            }
        }
        self.poly_hold = if distinct >= 2 {
            10
        } else {
            (self.poly_hold - 1).max(0)
        };
        self.poly = self.poly_hold > 0;
        let mut w = self.measure();
        let fit = if self.amp {
            [-2.2036374, 2.3069962, 1.3525129, 3.2164806]
        } else {
            [-1.567481, 3.3512756, 1.4185016, 1.5138218]
        };
        let evidence = fit[0]
            + 5. * fit[1] * (w.quality - 0.8)
            + 2. * fit[2] * (w.margin - 0.35)
            + 3. * fit[3] * (w.purity - 0.7);
        if self.solo >= 62
            && (w.pitch + 12. - self.prev).abs() < 0.5
            && b[self.solo - 12] < self.peak * 0.22
        {
            w.pitch += 12.
        }
        let tonal = w.pitch > 50.
            && w.pitch < 88.
            && self.peak > gate * if self.solo != 0 { 0.42 } else { 2.15 };
        let clear = tonal && evidence > 1.35 && w.purity > 0.78 && w.quality > 0.86;
        self.fundamental[self.slot] = if tonal && w.quality > 0.91 && w.purity > 0.35 {
            w.pitch
        } else {
            0.
        };
        if self.solo != 0
            && self.poly
            && distinct >= 2
            && self.continuous.abs() < 0.4
            && w.purity < 0.93
        {
            self.solo = 0;
            self.agree = 0;
            self.gap = 0;
        }
        if self.solo != 0 {
            let follow = tonal
                && evidence > -2.4
                && w.quality > 0.63
                && w.purity > 0.48
                && (w.pitch - self.prev).abs() < 0.54
                && (w.pitch - self.solo as f32).abs() < 3.96;
            if follow {
                if clear && self.agree < 100 {
                    self.agree += 1
                }
                self.prev = w.pitch;
                self.gap = 0;
                self.continuous += 0.78 * (w.pitch - self.solo as f32 - self.continuous);
            } else {
                self.gap += 1;
                if self.gap > 3
                    || self.peak < gate * 0.36
                    || (clear && (w.pitch - self.prev).abs() > 0.88)
                {
                    self.solo = 0;
                    self.agree = 0;
                    self.gap = 0;
                }
            }
        }
        if self.solo == 0 {
            if !clear {
                self.agree = 0
            } else {
                if self.agree == 0 || (w.pitch - self.prev).abs() > 0.42 {
                    self.seed = w.pitch;
                    self.agree = 0;
                    for j in 1..=4 {
                        let early = self.fundamental[ago(j)];
                        if (early - self.seed).abs() > 0.28 {
                            break;
                        }
                        self.seed = early;
                    }
                }
                self.prev = w.pitch;
                self.agree += 1;
                let mut p = (self.seed.round() as usize).clamp(50, 88);
                if self.level[p] == 0. {
                    if self.level[p + 1] > 0. && (self.seed - p as f32 - 1.).abs() < 0.85 {
                        p += 1
                    } else if self.level[p - 1] > 0. && (self.seed - p as f32 + 1.).abs() < 0.85 {
                        p -= 1
                    }
                }
                let competing = self.poly
                    || (36usize..=88)
                        .any(|j| self.level[j] > 0. && j.abs_diff(p) > 1 && self.lost[j] < 3);
                if !competing
                    && w.purity > 0.84
                    && self.agree >= 3
                    && (self.level[p] > 0.
                        || self.age[p] >= 1
                        || score[p] > 0.35
                        || self.agree >= 5)
                {
                    self.solo = p;
                    self.continuous = w.pitch - p as f32;
                    self.gap = 0;
                }
            }
        }
        self.repick = 0;
        self.recent[self.slot] = w.power;
        self.periodic[self.slot] = w.quality;
        if self.solo != 0
            && self.life[self.solo] > 11
            && clear
            && self.continuous.abs() < 0.35
            && self.peak > gate * 2.
        {
            let (mut dip, mut prior, mut q) = (1e6f32, 0f32, 1f32);
            for j in 1..13 {
                let i = ago(j);
                if j < 6 {
                    dip = dip.min(self.recent[i]);
                    q = q.min(self.periodic[i])
                } else {
                    prior = prior.max(self.recent[i])
                }
            }
            if dip < prior * 0.69 && w.power > prior * 0.64 && w.power > dip * 1.87 && q < 0.81 {
                self.repick = self.solo
            }
        }
        let mut owner = [0; 128];
        for p in 36..=88 {
            if self.level[p] == 0. {
                continue;
            }
            if p == self.solo {
                self.ridge[p] = self.continuous;
                self.bend[p] = if self.continuous.abs() < 0.022 {
                    0.
                } else {
                    self.continuous
                };
                if self.bend[p].abs() > self.excursion[p].abs() {
                    self.excursion[p] = self.bend[p]
                }
                self.moving[p] = if self.continuous.abs() > 0.30 {
                    10
                } else {
                    (self.moving[p] - 1).max(0)
                };
                strength[p] = self.peak.max(gate * 0.6);
                score[p] = 0.995;
                continue;
            }
            self.moving[p] = (self.moving[p] - 1).max(0);
            let last = self.ridge[p];
            let mut best = 0.34;
            let mut q = 0;
            let center = (p as i32 + last.round() as i32) as usize;
            for k in (center - 1).clamp(35, 92)..=center + 1 {
                if k != p && self.level[k] > 0. {
                    continue;
                }
                let err = (k as f32 - p as f32 + d[k] - last).abs();
                if b[k] > (gate * 0.65).max(self.peak * 0.065) && err < best {
                    q = k;
                    best = err
                }
            }
            if q == 0 {
                continue;
            }
            let mut val = q as f32 - p as f32 + d[q];
            if val.abs() > 3.95 {
                continue;
            }
            let locked = last.abs() > 0.47 && self.moving[p] != 0;
            let crossing = q != p
                && last.abs() > 0.28
                && self.life[p] > 5
                && (locked || (!self.poly && b[q] > 0.35 * self.peak && best < 0.26));
            if q != p && (!crossing || b[p] > 0.4 * b[q] || b[q] > self.anchor[p] * 2.3) {
                continue;
            }
            if q != p && b[q] < 0.24 * self.peak && score[q] < 0.36 {
                continue;
            }
            if q != p {
                owner[q] = p;
                self.moving[p] = 5
            }
            self.ridge[p] = val;
            if self.level[q + 12] == 0.
                && b[q + 12] > 0.22 * b[q]
                && (d[q + 12] - d[q]).abs() < 0.20
            {
                val += 0.36 * (d[q + 12] - d[q])
            }
            let target = if val.abs() < 0.055 { 0. } else { val };
            self.bend[p] += 0.66 * (target - self.bend[p]);
            if self.bend[p].abs() > self.excursion[p].abs() {
                self.excursion[p] = self.bend[p]
            }
            if q != p {
                strength[p] = b[q];
                score[p] = score[p].max(0.76)
            }
        }
        if self.solo != 0 && self.level[self.solo] == 0. && clear {
            strength[self.solo] = self.peak;
            score[self.solo] = 0.99;
            if self.agree >= 4 {
                self.age[self.solo] = 5;
                self.smooth[self.solo] = 0.96;
                self.onset[self.solo] = 0.88
            }
        }

        let mut voices = 0;
        let dense = (36..=88)
            .filter(|&q| score[q] > 0.7 && b[q] > 0.35 * self.peak)
            .count();
        for p in 36..=88 {
            let mut x = score[p];
            if !self.amp
                && dense >= 3
                && b[p + 31] < self.peak * 0.07
                && b[p + 28] < self.peak * 0.065
                && b[p] > 0.29 * self.peak
                && b[p + 19] > 0.07 * self.peak
                && b[p + 12] > 0.12 * self.peak
                && d[p].abs() < 0.32
                && d[p + 19].abs() < 0.27
            {
                x = x.max(0.91)
            }
            if strength[p] < gate * if self.level[p] > 0. { 0.48 } else { 1. } {
                x = 0.
            }
            self.smooth[p] = 0.58 * self.smooth[p] + 0.42 * x;
            if self.level[p] > 0. {
                let mut present = strength[p] > gate * 0.45
                    && (x > if self.amp { 0.24 } else { 0.19 }
                        || (b[p] > 0.20 * self.peak && x > 0.085));
                if !self.poly
                    && strongest.abs_diff(p) == 1
                    && b[strongest] < self.anchor[p] * 1.4
                    && score[strongest] > 0.55
                    && (strongest as f32 + d[strongest] - p as f32).abs() < 0.69
                {
                    present = true
                }
                if present {
                    self.lost[p] = 0;
                    self.level[p] = strength[p].max(self.level[p] * 0.78)
                } else {
                    self.lost[p] += 1
                }
                if self.lost[p]
                    >= if self.peak < gate * 0.5 {
                        3
                    } else if b[p] < 0.045 * self.peak {
                        4
                    } else if self.amp {
                        10
                    } else {
                        9
                    }
                {
                    self.level[p] = 0.;
                    self.age[p] = 0;
                    self.smooth[p] = 0.;
                    self.cool[p] = 10
                } else {
                    voices += 1
                }
            } else if (x > 0.52 || (x > 0.31 && self.onset[p] > 0.78)) && strength[p] > gate {
                self.age[p] = (self.age[p] + 1).min(10)
            } else {
                self.age[p] = (self.age[p] - 2).max(0)
            }
        }
        while voices < 6 {
            let mut best = 0;
            let mut merit = 0.;
            for p in 36usize..=88 {
                if self.solo != 0
                    && p != self.solo
                    && !(self.poly && p.abs_diff(self.solo) > 2 && self.continuous.abs() < 0.4)
                {
                    continue;
                }
                if self.solo != 0
                    && self.cool[p] != 0
                    && self.rise[p] == 0
                    && self.peak < self.scene * 0.86
                {
                    continue;
                }
                let close = self.level[p - 1] > 0. || self.level[p + 1] > 0.;
                if self.solo == p
                    && self.agree >= 4
                    && clear
                    && (self.cool[p] == 0 || self.rise[p] != 0)
                    && self.level[p] == 0.
                    && !close
                    && self.peak > gate * 1.3
                {
                    best = p;
                    break;
                }
                let (o, a, s) = (self.onset[p], self.age[p], self.smooth[p]);
                if owner[p] != 0
                    || self.level[p] > 0.
                    || a < 4
                    || s < if o > 0.72 { 0.47 } else { 0.65 }
                {
                    continue;
                }
                let fund = b[p];
                let rel = fund / (self.peak + 1e-8);
                let main = p == strongest;
                let musical = o > 0.52
                    && rel > 0.10
                    && d[p].abs() < 0.32
                    && ((b[p + 12] > 0.07 * self.peak && (d[p] - d[p + 12]).abs() < 0.19)
                        || (b[p + 19] > 0.05 * self.peak && (d[p] - d[p + 19]).abs() < 0.20));
                let share = (fund * fund + b[p + 12].powi(2) + b[p + 19].powi(2)) / total;
                if !musical && !paired[p] && share < 0.021 && s < 0.91 && o < 0.79 {
                    continue;
                }
                if self.amp && !main && !musical && o < 0.32 && s < 0.9 && a < 7 {
                    continue;
                }
                let candidate = s * strength[p];
                if self.amp
                    && main
                    && o > 0.83
                    && rel > 0.42
                    && a >= 4
                    && d[p].abs() < 0.26
                    && s > 0.8
                    && !close
                    && self.level[p - 12] == 0.
                    && self.peak > gate * 2.5
                {
                    if candidate > merit {
                        best = p;
                        merit = candidate
                    }
                    continue;
                }
                if !main
                    && !self.poly
                    && !musical
                    && ((voices > 0 && s < 0.93) || (s < 0.72 && o < 0.82) || a < 6)
                {
                    continue;
                }
                if self.cool[p] != 0 && o < 0.51 {
                    continue;
                }
                if !self.poly && o < 0.28 && self.rise[p] == 0 && s < 0.96 {
                    continue;
                }
                if o < 0.46 && strength[p] < gate * 1.35 {
                    continue;
                }
                if !paired[p] && !main && rel < 0.14 && b[p + 19] < self.peak * 0.085 && o < 0.75 {
                    continue;
                }
                if self.amp && !paired[p] && o < 0.44 && s < 0.94 && self.rise[p] == 0 {
                    continue;
                }
                if !self.poly && p.abs_diff(strongest) == 1 && !main {
                    continue;
                }
                let lower = p - 12;
                if !(self.poly && rel > 0.22)
                    && lower >= 36
                    && b[lower] > 0.11 * self.peak
                    && (self.level[lower] > 0. || score[lower] > 0.38 || self.age[lower] >= 2)
                {
                    let odd = b[p + 19] > 0.065 * self.peak && b[p + 19] > 0.08 * fund;
                    let separate = self.life[lower] > 13
                        && o > 0.82
                        && self.rise[p] != 0
                        && fund > 0.36 * self.peak;
                    if !odd && !separate {
                        continue;
                    }
                }
                if self.level[p + 12] > 0. && self.rise[p] == 0 && o < 0.55 {
                    continue;
                }
                if o < 0.265 && s < 0.91 && a < 8 {
                    continue;
                }
                if voices >= 2 && a < 6 && s < 0.84 && o < 0.84 {
                    continue;
                }
                if o < 0.21 && voices >= 2 && s < 0.95 {
                    continue;
                }
                if close && (a < 9 || s < 0.81) {
                    continue;
                }
                if self.rise[p] == 0 && self.strike == 0 && voices >= 2 && s < 0.91 && o < 0.6 {
                    continue;
                }
                if self.amp && !paired[p] && a < 7 && o < 0.58 && s < 0.92 {
                    continue;
                }
                if self.amp && a < 5 && s < 0.91 {
                    continue;
                }
                if self.amp && self.peak < self.scene * 0.32 && self.strike == 0 && s < 0.91 {
                    continue;
                }
                if self.amp && self.peak < gate * 2.4 && o < 0.7 {
                    continue;
                }
                if candidate > merit {
                    best = p;
                    merit = candidate
                }
            }
            if best == 0 {
                break;
            }
            if voices == 0
                && !self.poly
                && self.solo == 0
                && best > 50
                && best < 88
                && self.peak > gate * 2.
            {
                let a = self.fundamental[self.slot];
                let b0 = self.fundamental[ago(1)];
                if w.quality > 0.48
                    && w.quality < 0.8
                    && w.purity < 0.48
                    && (w.pitch - best as f32).abs() < 0.65
                    && self.age[best] < 6
                {
                    break;
                }
                let delta = (a - best as f32).abs();
                if a != 0. && delta > 0.51 && delta < 0.84 && b0 == 0. && self.age[best] < 7 {
                    break;
                }
                if (a - b0).abs() < 0.18
                    && delta > 0.51
                    && delta < 0.84
                    && a.round() == b0.round()
                    && self.cool[a.round() as usize] == 0
                {
                    best = a.round() as usize;
                    strength[best] = self.peak;
                    self.solo = best;
                    self.agree = 2;
                    self.gap = 0;
                    self.prev = a;
                    self.continuous = a - best as f32;
                }
            }
            self.delay[best] = (self.age[best] - if self.amp { 5 } else { 4 }).clamp(0, 4);
            self.anchor[best] = strength[best];
            self.level[best] = strength[best];
            self.lost[best] = 0;
            voices += 1;
        }
    }
    fn articulation(&mut self, b: &[f32; 160], gate: f32) {
        for p in 36..=88 {
            self.attack[p] = false;
            let band = |h: &[f32; 160]| {
                let around = |k: usize| h[k].max(0.88 * h[k - 1].max(h[k + 1]));
                around(p) + 0.45 * around(p + 12) + 0.25 * around(p + 19)
            };
            let x = band(b);
            if self.level[p] == 0. {
                self.life[p] = 0;
            } else {
                self.life[p] = (self.life[p] + 1).min(1000);
                let idx = (self.slot + 9) & 15;
                let old = band(&self.past[idx]);
                let (mut trough, mut crest) = (1e6f32, 0f32);
                for k in 2..=14 {
                    let e = band(&self.past[(self.slot + 16 - k) & 15]);
                    if k <= 9 {
                        trough = trough.min(e)
                    } else {
                        crest = crest.max(e)
                    }
                }
                let mut picked = self.life[p] > 14
                    && self.onset[p] > if self.poly { 0.87 } else { 0.92 }
                    && x > self.peak * 0.19
                    && x > gate * 1.3
                    && (x > old * 1.75 || self.peak > self.peaks[idx] * 1.85)
                    && x > trough * 1.9;
                let reattack = b[p] > self.past[idx][p] * 1.14
                    || (self.peak > self.peaks[idx] * 1.5 && x > old * 1.25 && self.onset[p] > 0.9)
                    || (b[p] > self.peak * 0.54
                        && x > old * 1.5
                        && b[p + 12] > self.past[idx][p + 12] * 1.25);
                if self.poly
                    && (!self.amp || reattack)
                    && self.life[p] > 14
                    && self.onset[p] > 0.82
                    && x > self.peak * 0.2
                    && x > gate * 1.3
                    && (x > old * 1.08
                        || self.peak > self.peaks[idx] * 1.2
                        || self.onset[p] > 0.965)
                {
                    picked = true
                }
                let dip = self.life[p] > 12
                    && x > gate * 2.
                    && trough < crest * 0.26
                    && x > trough * 4.5
                    && x > self.peak * 0.22
                    && self.onset[p] > 0.57;
                if self.lost[p] == 0
                    && ((self.moving[p] == 0 && (picked || dip)) || self.repick == p)
                {
                    self.life[p] = 1;
                    self.attack[p] = true;
                    self.onset[p] = 0.;
                }
            }
            if self.level[p] == 0. || self.attack[p] || self.life[p] == 1 {
                self.bend[p] = 0.;
                self.ridge[p] = 0.;
                self.excursion[p] = 0.;
                self.moving[p] = 0;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lead_and_tail() {
        for sr in [44100., 48000., 96000.] {
            let mut tr = Tracker::new(sr);
            let mut held = 0;
            for i in 0..sr as usize {
                let x = if i < sr as usize / 2 {
                    0.3 * (std::f64::consts::TAU * 440. * i as f64 / sr).sin() as f32
                } else {
                    0.
                };
                if tr.feed(x) {
                    tr.analyze(0.005);
                    if tr.level[69] > 0. {
                        held += 1;
                        assert!(tr.bend[69].abs() < 0.2);
                    }
                }
            }
            assert!(held > 30, "{sr} {held}");
            assert!(tr.level.iter().all(|&v| v == 0.));
        }
    }
}
