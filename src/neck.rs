//! Which string each note is on. One pickup cannot say for sure, so this looks for the fingering a hand
//! would use: learned positions, reach, open strings, where the hand just was, and where the player says it is.
use crate::music::{FRETS, TUNINGS};
include!("tracker/neck_prior.rs");

#[derive(Clone, Copy, Default, Debug)]
pub struct Sound {
    pub pitch: i32,
    /// Changes with every pick of this pitch.
    pub pick: u32,
    /// Seconds since it was picked.
    pub age: f32,
    pub vel: i32,
    /// Open pitch of the string the attack sounded like, plus one. 0 when it could be any.
    pub hint: i32,
    /// Bent up by this much at its furthest.
    pub peak: f32,
    /// The attack matched the player's own second string, tenth fret.
    pub known: bool,
}
/// Notes picked this close together are one strum.
const STRUM: f32 = 0.22;
const DROP: i32 = 4000;

pub struct Neck {
    tuning: usize,
    pin: i32,
    held: [Option<(i32, u32)>; 6],
    seen: [(i32, u32, i32); 6],
    many: usize,
    /// Middle of the hand and how sure that is, 0 to 1.
    hand: f32,
    sure: f32,
    /// Where the hand was before the chord being strummed right now, and time since its latest note.
    before: (f32, f32),
    since: f32,
    newest: u32,
    out: [i32; 6],
}
impl Default for Neck {
    fn default() -> Self {
        Self { tuning: usize::MAX, pin: 0, held: [None; 6], seen: [(0, 0, 0); 6], many: 0, hand: 0., sure: 0., before: (0., 0.), since: 9., newest: 0, out: [-1; 6] }
    }
}
impl Neck {
    /// `pin` is the lowest fret under the hand, 0 to work it out. `dt` is the time since the last call.
    /// Gives the fret on each string, -1 for none.
    pub fn update(&mut self, tuning: usize, pin: i32, sounds: &[Sound], dt: f32) -> [i32; 6] {
        if tuning != self.tuning || pin != self.pin {
            *self = Self { tuning, pin, ..Self::default() };
        }
        self.sure *= 1. - (dt / if sounds.is_empty() { 1.6 } else { 5. }).min(1.);
        self.since += dt;
        let open = &TUNINGS[tuning];
        // The six loudest, low to high.
        let mut s = [Sound::default(); 6];
        let mut n = 0;
        for a in sounds {
            if !(0..6).any(|k| (0..=FRETS).contains(&(a.pitch - open[k]))) {
                continue;
            }
            if n < 6 {
                s[n] = *a;
                n += 1;
            } else if let Some(q) = (0..6).min_by_key(|&i| s[i].vel).filter(|&i| s[i].vel < a.vel) {
                s[q] = *a;
            }
        }
        s[..n].sort_unstable_by_key(|a| a.pitch);
        let s = &s[..n];
        let bent = |a: &Sound| (a.hint << 1) | (a.peak > 0.75) as i32;
        if n == self.many && s.iter().zip(&self.seen).all(|(a, b)| (a.pitch, a.pick, bent(a)) == *b) {
            return self.out;
        }
        for (a, b) in s.iter().zip(&mut self.seen) {
            *b = (a.pitch, a.pick, bent(a));
        }
        self.many = n;
        if n == 0 {
            self.held = [None; 6];
            self.out = [-1; 6];
            return self.out;
        }
        let newest = s.iter().map(|a| a.pick).max().unwrap_or(0);
        if newest != self.newest {
            if self.since > 0.12 {
                self.before = (self.hand, self.sure);
            }
            self.newest = newest;
            self.since = 0.;
        }
        let (hand, sure) = self.before;
        let fresh = s.iter().filter(|a| a.age < STRUM).count();
        // A whole chord speaks for itself.
        let lean = if fresh >= 3 { sure * 0.4 } else { sure };
        let mut cost = [[DROP; 6]; 6];
        let mut drop = [DROP; 6];
        for (j, a) in s.iter().enumerate() {
            let old = a.age >= STRUM;
            // After a new chord, what still rings from the last one must not twist the fingering.
            // An overtone of a lower string can pass for a note. It only stays if the grip has room for it.
            let overtone = s[..j].iter().any(|b| matches!(a.pitch - b.pitch, 12 | 19 | 24 | 28));
            drop[j] = if !old && overtone && n >= 4 { 34 } else if !old { 150 + a.vel / 2 } else if fresh >= 3 { 24 } else { 90 };
            let was = self.held.iter().position(|h| *h == Some((a.pitch, a.pick)));
            for k in 0..6 {
                let f = a.pitch - open[k];
                if !(0..=FRETS).contains(&f) {
                    continue;
                }
                let r = (a.pitch - open[0]).clamp(0, 48) as usize;
                let mut c = if f != 0 { REGION[r][f as usize] as i32 + f / 4 } else { 3 };
                let (low, wide) = (s[0].pitch - open[0], s[n - 1].pitch - s[0].pitch);
                if n > 1 && f != 0 && (0..25).contains(&low) && wide < 25 {
                    c = c / 2 + SHAPE[(25 * low + wide) as usize][f as usize] as i32;
                }
                if f != 0 && sure > 0.05 {
                    let away = ((f as f32 - hand).abs() - 1.5).max(0.);
                    c += (lean * (away * 4.5).min(26.)) as i32;
                }
                if f == 0 && sure > 0.05 {
                    c += (lean * (hand - 4.).clamp(0., 8.) * 2.) as i32;
                }
                if pin > 0 {
                    c += if f == 0 { 26 } else { 14 * (pin - f).max(f - pin - 3).max(0) - 6 };
                }
                if a.hint != 0 && a.hint != open[k] + 1 {
                    c += 16;
                }
                // Nobody bends an open string.
                if f == 0 && a.peak > 0.75 {
                    c += 60;
                }
                if a.known && k != 4 {
                    c += 13;
                }
                if was.is_some() && was != Some(k) {
                    c += if old { 70 } else { 2 };
                }
                cost[j][k] = c;
            }
        }
        let mut search = Search { notes: s, cost, drop, now: [-1; 6], best: [-1; 6], least: i32::MAX, open };
        search.go(0, 0, 0);
        let best = search.best;
        self.held = [None; 6];
        self.out = [-1; 6];
        let (mut sum, mut count) = (0., 0.);
        for (j, a) in s.iter().enumerate() {
            if best[j] < 0 {
                continue;
            }
            let k = best[j] as usize;
            let f = a.pitch - open[k];
            self.held[k] = Some((a.pitch, a.pick));
            self.out[k] = f;
            if f > 0 && a.age < STRUM {
                sum += f as f32;
                count += 1.;
            }
        }
        if count > 0. {
            let here = sum / count;
            // One note says little about the hand, a chord says a lot.
            let trust = (0.3 + 0.2 * count as f32).min(1.);
            let jump = (here - self.hand).abs() > 4.5;
            self.hand = if self.sure < 0.05 || jump { here } else { self.hand + (here - self.hand) * trust };
            self.sure = if jump { trust } else { (self.sure + trust).min(1.) };
        }
        self.out
    }
}
struct Search<'a> {
    notes: &'a [Sound],
    cost: [[i32; 6]; 6],
    drop: [i32; 6],
    now: [i32; 6],
    best: [i32; 6],
    least: i32,
    open: &'a [i32; 6],
}
impl Search<'_> {
    fn go(&mut self, j: usize, used: u8, sum: i32) {
        if sum - 6 * (self.notes.len() - j) as i32 - 39 >= self.least {
            return;
        }
        if j == self.notes.len() {
            let all = sum + self.shape(used);
            if all < self.least {
                self.least = all;
                self.best = self.now;
            }
            return;
        }
        for k in 0..6 {
            if used & (1 << k) != 0 || self.cost[j][k] >= DROP {
                continue;
            }
            // A higher note on a lower string is rare.
            let crossed = (0..j).filter(|&i| self.now[i] > k as i32).count() as i32 * 9;
            self.now[j] = k as i32;
            self.go(j + 1, used | 1 << k, sum + self.cost[j][k] + crossed);
        }
        self.now[j] = -1;
        self.go(j + 1, used, sum + self.drop[j]);
    }
    /// How hard the whole grip is to hold.
    fn shape(&self, used: u8) -> i32 {
        let (mut low, mut high, mut opens, mut fingers) = (99, 0, 0, 0);
        for (j, a) in self.notes.iter().enumerate() {
            if self.now[j] < 0 {
                continue;
            }
            match a.pitch - self.open[self.now[j] as usize] {
                0 => opens += 1,
                f => {
                    low = low.min(f);
                    high = high.max(f);
                }
            }
        }
        if high == 0 {
            return 0;
        }
        let mut barred = false;
        for (j, a) in self.notes.iter().enumerate() {
            if self.now[j] >= 0 {
                let f = a.pitch - self.open[self.now[j] as usize];
                fingers += (f > low) as i32;
                barred |= f == low;
            }
        }
        fingers += barred as i32;
        let span = high - low;
        let reach = match span {
            0..=2 => span * 2,
            3 => 8,
            4 => 24,
            5 => 60,
            _ => 60 + 40 * (span - 5),
        };
        let gaps = if used == 0 { 0 } else { (8 - used.leading_zeros() as i32 - used.trailing_zeros() as i32) - used.count_ones() as i32 };
        // Down by the nut with open strings ringing is where most chords live.
        let home = if self.notes.len() >= 3 && high <= 4 && opens > 0 { 12 + 9 * opens.min(3) } else { 0 };
        let up = if self.notes.len() >= 4 { low * 3 } else { 0 };
        reach - home + up + gaps * 4 + (fingers - 4).max(0) * 45 + opens * (low - 4).clamp(0, 6) * 5
    }
}
/// Apply only to a live isolated Eb-standard RAW note at MIDI pitch 68.
pub fn matches_raw_b10(tr: &crate::tracker::Tracker, age: i32) -> bool {
    if tr.amp || !(1..=12).contains(&age) {
        return false;
    }
    let mut part = [0.; 7];
    let mut sum = 0.;
    for dt in 0..4 {
        let bins = &tr.past[(tr.slot + 17 - age as usize - dt) & 15];
        for (i, h) in [0, 12, 19, 24, 28, 31, 34].iter().enumerate() {
            let v = bins[68 + h];
            part[i] += v;
            sum += v;
        }
    }
    if sum < 1e-6 {
        return false;
    }
    for a in &mut part {
        *a = (*a / sum).sqrt()
    }
    const EXAMPLES: [[f32; 7]; 4] = [
        [0.7647, 0.4456, 0.2762, 0.2709, 0.1564, 0.1825, 0.0964],
        [0.7929, 0.4289, 0.2690, 0.2766, 0.1069, 0.1396, 0.0871],
        [0.6257, 0.4688, 0.3453, 0.3960, 0.2229, 0.2093, 0.1386],
        [0.6853, 0.4039, 0.4456, 0.2920, 0.2203, 0.1689, 0.0800],
    ];
    EXAMPLES.iter().any(|e| {
        e.iter()
            .zip(part)
            .map(|(a, b)| (a - b).powi(2))
            .sum::<f32>()
            < 0.193611f32.powi(2)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn strum(n: &mut Neck, pin: i32, frets: [i32; 6], pick: u32) -> [i32; 6] {
        let s: Vec<Sound> = (0..6).filter(|&k| frets[k] >= 0).map(|k| Sound { pitch: TUNINGS[0][k] + frets[k], pick: pick + k as u32, vel: 90, ..Default::default() }).collect();
        n.update(0, pin, &s, 0.01)
    }
    #[test]
    fn everyday_chords_are_played_the_everyday_way() {
        for f in [[0, 2, 2, 1, 0, 0], [-1, 0, 2, 2, 1, 0], [-1, 3, 2, 0, 1, 0], [3, 2, 0, 0, 0, 3], [-1, -1, 0, 2, 3, 2], [0, 2, 2, 0, 0, 0], [1, 3, 3, 2, 1, 1], [-1, 2, 4, 4, 3, 2], [-1, 5, 7, 7, 6, 5], [5, 7, 5, 5, 5, 5]] {
            assert_eq!(strum(&mut Neck::default(), 0, f, 1), f);
        }
    }
    #[test]
    fn a_pin_moves_the_hand() {
        for f in [[5, 7, 7, -1, -1, -1], [-1, 5, 7, 7, -1, -1], [7, 9, 9, -1, -1, -1]] {
            assert_eq!(strum(&mut Neck::default(), f.into_iter().find(|&f| f > 0).unwrap(), f, 1), f);
        }
    }
    #[test]
    fn old_notes_make_way() {
        let mut n = Neck::default();
        strum(&mut n, 0, [0, 2, 2, 1, 0, 0], 1);
        let mut s: Vec<Sound> = [40, 47, 52].iter().enumerate().map(|(i, &pitch)| Sound { pitch, pick: 1 + i as u32, age: 1.5, vel: 40, ..Default::default() }).collect();
        s.extend([(1, 0), (2, 2), (3, 2), (4, 1), (5, 0)].iter().map(|&(k, f)| Sound { pitch: TUNINGS[0][k] + f, pick: 20 + k as u32, vel: 90, ..Default::default() }).filter(|a| a.pitch != 52));
        let got = n.update(0, 0, &s, 0.01);
        assert_eq!(&got[1..], [0, 2, 2, 1, 0]);
    }
}
