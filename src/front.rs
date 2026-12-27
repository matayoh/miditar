//! Adaptive analysis-only RAW and AMP conditioning and note attack estimates.
use crate::tracker::Tracker;
#[derive(Clone, Copy, Debug)]
pub struct Calibration {
    pub noise: f32,
    pub playing: f32,
    pub brightness: f32,
}
impl Default for Calibration {
    fn default() -> Self {
        Self {
            noise: 0.00035,
            playing: 0.065,
            brightness: 0.3,
        }
    }
}
impl Calibration {
    pub fn valid(&self) -> bool {
        (0.0..=0.02).contains(&self.noise)
            && (0.001..=2.).contains(&self.playing)
            && (0.0..=1.).contains(&self.brightness)
    }
}
#[derive(Default)]
pub struct Front {
    hp: f32,
    lp: f32,
    low: f32,
    env: f32,
    pub trim: f32,
    energy: f32,
    bright: f32,
    hp_k: f32,
    lp_k: f32,
    low_k: f32,
    atk: f32,
    rel: f32,
    slew: f32,
    residual: f32,
    mid_power: f32,
    stereo_power: f32,
    side_mix: f32,
    side_target: f32,
    short_power: f32,
    rest: f32,
    samples: u32,
    pub amp: bool,
}
impl Front {
    pub fn new(rate: f64, amp: bool) -> Self {
        let sr = rate.max(8000.);
        let k = |hz: f64| (1. - (-std::f64::consts::TAU * hz / sr).exp()) as f32;
        let t = |sec: f64| (1. - (-1. / (sec * sr)).exp()) as f32;
        Self {
            amp,
            trim: 1.,
            residual: 1.,
            hp_k: k(if amp { 52. } else { 39. }),
            lp_k: k(if amp { 3700. } else { 6300. }),
            low_k: k(if amp { 740. } else { 315. }),
            atk: t(if amp { 0.012 } else { 0.005 }),
            rel: t(if amp { 0.18 } else { 0.094 }),
            slew: t(0.007),
            ..Self::default()
        }
    }
    pub fn process(&mut self, l: f32, r: f32, cal: &Calibration) -> f32 {
        if !l.is_finite() || !r.is_finite() {
            return 0.;
        }
        let l = l.clamp(-8., 8.);
        let r = r.clamp(-8., 8.);
        let mid = 0.5 * (l + r);
        let side = 0.5 * (l - r);
        self.mid_power += mid * mid;
        self.stereo_power += side * side;
        self.side_mix += self.slew * (self.side_target - self.side_mix);
        let x = mid + self.side_mix * side;
        self.hp += self.hp_k * (x - self.hp);
        self.lp += self.lp_k * (x - self.hp - self.lp);
        self.low += self.low_k * (self.lp - self.low);
        let high = self.lp - self.low;
        let y = self.low
            + high
                * if self.amp {
                    0.84 - 0.30 * cal.brightness
                } else {
                    1.26 - 0.22 * cal.brightness
                };
        self.energy += self.lp * self.lp;
        self.bright += high * high;
        self.samples = self.samples.saturating_add(1);
        let power = y * y;
        self.env += (if power > self.env { self.atk } else { self.rel }) * (power - self.env);
        self.trim += self.slew * (self.residual - self.trim);
        y * self.trim
    }
    pub fn adapt(&mut self, cal: &mut Calibration) {
        if self.samples == 0 {
            return;
        }
        let rms = (self.energy / self.samples as f32).sqrt();
        if self.mid_power < self.stereo_power * 0.06 {
            self.side_target = 1.
        } else if self.mid_power > self.stereo_power * 0.4 {
            self.side_target = 0.
        }
        if rms < cal.playing * 0.10 && rms < 0.008 {
            let target = rms.clamp(0.000035, 0.005);
            cal.noise += (if target < cal.noise { 0.055 } else { 0.006 }) * (target - cal.noise);
        }
        if rms > 0.003f32.max(cal.noise * 5.) {
            cal.playing += (if rms > cal.playing { 0.021 } else { 0.006 })
                * (rms.clamp(0.003, 1.9) - cal.playing);
            cal.brightness +=
                0.012 * ((self.bright / (self.energy + 1e-8)).clamp(0., 1.) - cal.brightness)
        }
        self.short_power += 0.35 * (rms - self.short_power);
        if self.amp {
            let target = ((0.28 - self.short_power / cal.playing) * 6.2).clamp(0., 1.);
            self.rest += (if target > self.rest { 0.26 } else { 0.58 }) * (target - self.rest);
        }
        let reference = if self.amp { 0.095 } else { 0.115 };
        let base = self.env.sqrt().max(0.035 * cal.playing + cal.noise);
        let gain = (reference / base).powf(if self.amp { 0.38 } else { 0.60 })
            * (0.08 / cal.playing).powf(if self.amp { 0.28 } else { 0.16 });
        self.residual = gain.clamp(0.22, if self.amp { 3.2 } else { 5. });
        self.energy = 0.;
        self.bright = 0.;
        self.mid_power = 0.;
        self.stereo_power = 0.;
        self.samples = 0;
    }
    pub fn threshold(&self, gate: f32, cal: &Calibration) -> f32 {
        let mut scaled = gate
            * (cal.playing * if self.amp { 12. } else { 9. })
                .clamp(0.68, if self.amp { 1.55 } else { 1.4 });
        if self.amp {
            scaled *= 1. + self.rest * 8.
        }
        scaled.max(cal.noise * self.trim.max(1.) * if self.amp { 3.7 } else { 2.9 })
    }
}
#[derive(Default, Clone, Copy)]
pub struct Articulation {
    peak: f32,
    body: f32,
    bright: f32,
    base: f32,
    pub frames: i32,
    top: i32,
    pub touch: [u8; 4],
}
impl Articulation {
    pub fn update(
        &mut self,
        tr: &Tracker,
        p: usize,
        trim: f32,
        open: &[i32; 6],
        voices: usize,
    ) -> i32 {
        if tr.level[p] == 0. {
            *self = Self::default();
            return 0;
        }
        if tr.attack[p] {
            *self = Self::default()
        }
        let energy = |slot: usize| {
            let b = &tr.past[slot];
            let q = (p as i32 + tr.ridge[p].round() as i32) as usize;
            (if p == tr.solo { tr.peaks[slot] } else { b[q] })
                .max((b[q + 12] * 0.75).max(b[q + 19] * 0.6))
                / trim.max(0.22)
        };
        let ms = 256000. / tr.rate;
        if self.frames == 0 {
            for j in (1..=4).rev() {
                let a = energy((tr.slot + 16 - j) & 15);
                if a > self.peak {
                    self.peak = a;
                    self.top = -(j as i32)
                }
            }
        }
        let a = energy(tr.slot);
        if self.frames as f64 * ms < 85. && a > self.peak {
            self.peak = a;
            self.top = self.frames
        }
        if self.frames == 0 {
            self.body = self.peak
        }
        if tr.lost[p] == 0 && self.frames as f64 * ms < 750. {
            self.body += 0.24 * (a - self.body);
            self.touch[1] = (((self.top + 4) as f64 * ms + 4.) as u8).clamp(4, 120);
            self.touch[2] = (((self.frames - self.top) as f64 * ms / 4.) as u8).clamp(1, 250);
            self.touch[3] = ((127. * self.body / self.peak.max(0.00001)) as u8).clamp(10, 127);
        }
        if voices == 1 && self.frames as f64 * ms < 210. && tr.lost[p] == 0 {
            let b = &tr.past[tr.slot];
            if b[p] > 0.34 * tr.peak {
                self.base += b[p];
                self.bright += b[p + 19];
                for i in 1..6 {
                    if open[i] == p as i32 && self.frames >= 2 {
                        let ratio =
                            self.bright / self.base.max(1e-7) * if tr.amp { 1.18 } else { 1. };
                        if ratio > 0.275 {
                            self.touch[0] = p as u8 + 1
                        } else if ratio < 0.245 {
                            self.touch[0] = (open[i - 1] + 1) as u8
                        }
                    }
                }
            }
        }
        self.frames = (self.frames + 1).min(10000);
        ((105. + 49. * (self.peak.max(0.0001) / 0.30).log10() + 0.5) as i32).clamp(8, 127)
    }
}
