//! Audio in, notes out. Owned by the audio thread: nothing here allocates or waits while processing.
use crate::{
    front::{Articulation, Calibration, Front},
    music::TUNINGS,
    neck::{matches_raw_b10, Neck, Sound},
    params::{self, PARAMS},
    take::{Note, Take, MOST},
    tracker::Tracker,
};
use std::sync::{
    atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
    Mutex,
};

const LOW: usize = 36;
const HIGH: usize = 89;
/// Bend history kept for the vibrato meter, one per tracker step (about 11.6 ms).
const WAVE: usize = 52;
/// How far behind the sound a note is noticed, in tracker samples.
const BEHIND: f64 = 2304.;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Vibrato {
    pub hz: f32,
    /// Semitones either side of the middle.
    pub depth: f32,
}
/// What one string is doing right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StringNow {
    /// -1 when silent, 0 when open.
    pub fret: i32,
    pub pitch: i32,
    pub vel: i32,
    /// Semitones away from the fretted pitch.
    pub bend: f32,
    pub level: f32,
    pub vibrato: Vibrato,
    /// Changes with every pick, so the panel knows when to flash.
    pub pick: u32,
}
impl Default for StringNow {
    fn default() -> Self {
        Self { fret: -1, pitch: 0, vel: 0, bend: 0., level: 0., vibrato: Vibrato::default(), pick: 0 }
    }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Now {
    pub strings: [StringNow; 6],
    /// Peak of the input, linear.
    pub meter: f32,
    pub gate_open: bool,
    pub beat: f64,
    pub rolling: bool,
    pub tempo: f64,
}
/// Shared between the audio thread and everybody else. The audio thread never waits for it.
pub struct Board {
    pub now: Now,
    pub take: Take,
    /// Goes up when the take was replaced or cleared, so the audio thread starts over.
    pub epoch: u32,
}
pub struct Shared {
    knobs: [AtomicU64; params::COUNT],
    /// Goes up whenever a knob moves, from anywhere.
    pub moved: AtomicU32,
    pub board: Mutex<Board>,
}
impl Default for Shared {
    fn default() -> Self {
        Self {
            knobs: std::array::from_fn(|i| AtomicU64::new(PARAMS[i].default.to_bits())),
            moved: AtomicU32::new(1),
            board: Mutex::new(Board { now: Now::default(), take: Take { notes: Vec::with_capacity(MOST), bpm: 120. }, epoch: 1 }),
        }
    }
}
impl Shared {
    pub fn get(&self, i: usize) -> f64 {
        f64::from_bits(self.knobs[i].load(Relaxed))
    }
    pub fn set(&self, i: usize, v: f64) {
        if v.is_finite() {
            self.knobs[i].store(v.clamp(0., 1.).to_bits(), Relaxed);
            self.moved.fetch_add(1, Relaxed);
        }
    }
    pub fn knobs(&self) -> [f64; params::COUNT] {
        std::array::from_fn(|i| self.get(i))
    }
    pub fn board(&self) -> std::sync::MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn clear(&self) {
        let mut b = self.board();
        b.take.notes.clear();
        b.epoch = b.epoch.wrapping_add(1);
    }
    pub fn replace(&self, knobs: [f64; params::COUNT], mut take: Take) {
        for (i, v) in knobs.into_iter().enumerate() {
            self.set(i, v);
        }
        take.notes.reserve(MOST.saturating_sub(take.notes.len()));
        let mut b = self.board();
        b.take = take;
        b.epoch = b.epoch.wrapping_add(1);
    }
}

/// Where the host is, once per block.
#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub playing: bool,
    pub tempo: f64,
    pub beat: Option<f64>,
    pub bar: f64,
}
impl Default for Transport {
    fn default() -> Self {
        Self { playing: false, tempo: 120., beat: None, bar: 4. }
    }
}
/// A note on (velocity above 0) or off for the host. `string` is the MIDI channel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Midi {
    pub string: u8,
    pub pitch: u8,
    pub vel: u8,
}

struct Gate {
    env: f32,
    hold: f32,
    gain: f32,
    open: bool,
}
#[derive(Clone, Copy)]
struct Voice {
    vel: i32,
    pick: u32,
    /// Tracker steps since the pick.
    age: u32,
    string: u8,
    wave: [f32; WAVE],
    waves: usize,
    /// The note being written, and where it sits on the board.
    note: Option<(Note, usize)>,
    /// Channel the host was told, while it holds the note.
    sent: Option<u8>,
}
const NOWHERE: usize = usize::MAX;

pub struct Engine {
    pub rate: f64,
    knobs: [f64; params::COUNT],
    pub tracker: Tracker,
    front: Front,
    calibration: [Calibration; 2],
    shape: [Articulation; 128],
    neck: Neck,
    voices: [Voice; 128],
    gate: Gate,
    meter: f32,
    picks: u32,
    now: Now,
    beat: f64,
    rolling: bool,
    transport: Transport,
    was_playing: bool,
    /// Beats since the last note rang out.
    quiet: f64,
    written: usize,
    done: Vec<(Note, usize)>,
    epoch: u32,
    silence: bool,
}
impl Engine {
    pub fn new(rate: f64) -> Box<Self> {
        let voice = Voice { vel: 0, pick: 0, age: 0, string: 255, wave: [0.; WAVE], waves: 0, note: None, sent: None };
        Box::new(Self {
            rate,
            knobs: std::array::from_fn(|i| PARAMS[i].default),
            tracker: Tracker::new(rate),
            front: Front::new(rate, false),
            calibration: [Calibration::default(); 2],
            shape: [Articulation::default(); 128],
            neck: Neck::default(),
            voices: [voice; 128],
            gate: Gate { env: 0., hold: 0., gain: 1., open: true },
            meter: 0.,
            picks: 0,
            now: Now::default(),
            beat: 0.,
            rolling: false,
            transport: Transport::default(),
            was_playing: false,
            quiet: 0.,
            written: 0,
            done: Vec::with_capacity(256),
            epoch: 0,
            silence: false,
        })
    }
    /// Forgets everything heard. Called when the rate, the input or the tuning changes.
    pub fn restart(&mut self) {
        let amp = params::step(params::INPUT, self.knobs[params::INPUT]) == 1;
        self.tracker.setup(self.rate);
        self.tracker.reset_voices();
        self.tracker.amp = amp;
        self.tracker.ring.fill(0.);
        self.tracker.pos = 0;
        self.tracker.hop = 0;
        self.tracker.count = 0;
        self.tracker.sum = 0.;
        self.tracker.peak = 0.;
        self.front = Front::new(self.rate, amp);
        self.shape.fill(Articulation::default());
        self.neck = Neck::default();
        for k in 0..128 {
            self.finish(k, 0.);
            self.voices[k].vel = 0;
        }
        self.silence = true;
    }
    pub fn set(&mut self, i: usize, v: f64) {
        let old = self.knobs[i];
        self.knobs[i] = v;
        if matches!(i, params::INPUT | params::TUNING) && params::step(i, old) != params::step(i, v) {
            self.restart();
        }
    }
    fn latency(&self, late: i32) -> f64 {
        (BEHIND + late as f64 * 256.) / self.tracker.rate * self.transport.tempo / 60.
    }
    /// Keeps the take in step with the song. Bars in the take line up with bars in FL,
    /// a loop writes on after itself, and long silences while stopped are left out.
    pub fn transport(&mut self, t: Transport, frames: usize) {
        let bar = if t.bar.is_finite() && t.bar > 0. { t.bar } else { 4. };
        let line_up = |beat: f64, song: f64| beat + (song - beat).rem_euclid(bar);
        if t.playing {
            if let Some(song) = t.beat {
                if !self.was_playing {
                    let start = if self.written == 0 && !self.sounding() { 0. } else { self.beat };
                    self.beat = line_up(start, song);
                    self.finish_all();
                } else if ((song - self.beat).rem_euclid(bar)).min((self.beat - song).rem_euclid(bar)) > 0.02 {
                    self.beat = line_up(self.beat, song);
                    self.finish_all();
                }
            }
            self.rolling = true;
            self.quiet = 0.;
        } else if self.rolling && !self.sounding() {
            self.quiet += frames as f64 / self.rate * t.tempo / 60.;
            if self.quiet > bar {
                self.rolling = false;
                self.beat = if self.written == 0 { 0. } else { (self.beat / bar).ceil() * bar };
            }
        } else {
            self.quiet = 0.;
        }
        self.was_playing = t.playing;
        self.transport = Transport { bar, ..t };
    }
    fn sounding(&self) -> bool {
        self.voices[LOW..HIGH].iter().any(|v| v.vel > 0)
    }
    fn finish(&mut self, k: usize, back: f64) {
        if let Some((mut n, at)) = self.voices[k].note.take() {
            n.len = (n.len - back).max(0.03);
            if self.done.len() < self.done.capacity() {
                self.done.push((n, at));
            }
        }
    }
    fn finish_all(&mut self) {
        for k in LOW..HIGH {
            self.finish(k, 0.);
        }
    }

    pub fn sample(&mut self, l: f32, r: f32, mut emit: impl FnMut(Midi)) -> (f32, f32) {
        let amp = params::step(params::INPUT, self.knobs[params::INPUT]) as usize;
        let clean = |x: f32| if x.is_finite() { x } else { 0. };
        let (l, r) = (clean(l), clean(r));
        let gain = self.gate(l.abs().max(r.abs()));
        let x = self.front.process(l, r, &self.calibration[amp]);
        if std::mem::take(&mut self.silence) {
            self.hush(&mut emit);
        }
        if self.tracker.feed(x) {
            self.listen(amp);
            self.write();
            self.place();
            self.tell(&mut emit);
        }
        if self.rolling && self.knobs[params::RECORD] > 0.5 {
            self.beat += self.transport.tempo / 60. / self.rate;
        }
        let out = gain * params::master_gain(self.knobs[params::MASTER]);
        (l * out, r * out)
    }
    /// A real noise gate: 6 dB between opening and closing, a short hold, and a soft close.
    fn gate(&mut self, x: f32) -> f32 {
        let g = &mut self.gate;
        let sec = 1. / self.rate as f32;
        self.meter = x.max(self.meter * (1. - 5. * sec));
        g.env = x.max(g.env * (1. - 16. * sec));
        match params::gate_db(self.knobs[params::GATE]).map(|d| 10f32.powf(d / 20.)) {
            None => g.open = true,
            Some(t) if g.env > t => {
                g.open = true;
                g.hold = 0.06;
            }
            Some(t) if g.env < t * 0.5 => {
                g.hold -= sec;
                g.open = g.hold > 0.;
            }
            _ => {}
        }
        let speed = if g.open { 900. } else { 22. };
        g.gain += (g.open as i32 as f32 - g.gain) * (speed * sec).min(1.);
        g.gain
    }
    fn listen(&mut self, amp: usize) {
        let cal = &mut self.calibration[amp];
        self.front.adapt(cal);
        let gate = if self.gate.open { 10f32.powf(params::sense_db(self.knobs[params::SENSE]) / 20.) } else { 1e6 };
        self.tracker.analyze(self.front.threshold(gate, cal));
        let open = &TUNINGS[params::step(params::TUNING, self.knobs[params::TUNING]) as usize];
        let count = self.tracker.level[LOW..HIGH].iter().filter(|&&v| v > 0.).count();
        for k in LOW..HIGH {
            let vel = self.shape[k].update(&self.tracker, k, self.front.trim, open, count);
            let v = &mut self.voices[k];
            if vel > 0 && (v.vel == 0 || self.tracker.attack[k]) {
                self.picks = self.picks.wrapping_add(1);
                v.pick = self.picks;
                v.age = 0;
                v.waves = 0;
            }
            v.vel = vel;
            v.age = v.age.saturating_add(1);
            if vel > 0 {
                v.wave.rotate_left(1);
                v.wave[WAVE - 1] = self.tracker.bend[k];
                v.waves = (v.waves + 1).min(WAVE);
            } else {
                v.string = 255;
            }
        }
    }
    /// Puts what is ringing on the take.
    fn write(&mut self) {
        let record = self.knobs[params::RECORD] > 0.5;
        let hop = 256. / self.tracker.rate * self.transport.tempo / 60.;
        for k in LOW..HIGH {
            let (vel, picked) = (self.voices[k].vel, self.tracker.attack[k]);
            if vel == 0 || picked || !record {
                // The tracker waits a few steps before it calls a note over.
                let back = if vel == 0 { (self.tracker.lost[k] - 3).max(0) as f64 * hop } else { 0. };
                self.finish(k, back);
            }
            if vel == 0 || !record {
                continue;
            }
            if self.voices[k].note.is_none() && self.written < MOST {
                let behind = self.latency(if picked { 0 } else { self.tracker.delay[k] });
                if !self.rolling {
                    // The first note after a break lands right on the bar.
                    self.rolling = true;
                    self.quiet = 0.;
                    self.beat += behind;
                }
                self.voices[k].note = Some((Note::new((self.beat - behind).max(0.), k as u8, vel as u8), NOWHERE));
                self.written += 1;
            }
            let (beat, bend) = (self.beat, self.tracker.bend[k]);
            let (tempo, rate) = (self.transport.tempo, self.tracker.rate);
            let string = self.voices[k].string;
            if let Some((n, _)) = &mut self.voices[k].note {
                // The bend is measured nearer the end of the window than the pick is.
                let sec = (beat - n.start) * 60. / tempo - 1440. / rate;
                if sec >= 0. {
                    n.push(sec, bend);
                }
                n.vel = vel as u8;
                n.string = string;
                n.len = (beat - n.start - BEHIND / rate * tempo / 60.).max(0.03);
            }
        }
    }
    /// Finds a hand position that plays what is ringing.
    fn place(&mut self) {
        let tuning = params::step(params::TUNING, self.knobs[params::TUNING]) as usize;
        let mut sounds = [Sound::default(); HIGH - LOW];
        let mut n = 0;
        let step = 256. / self.tracker.rate as f32;
        for k in LOW..HIGH {
            let v = &self.voices[k];
            if v.vel > 0 {
                let known = k == 68 && tuning == 1 && matches_raw_b10(&self.tracker, self.shape[68].frames);
                sounds[n] = Sound { pitch: k as i32, pick: v.pick, age: v.age as f32 * step, vel: v.vel, hint: self.shape[k].touch[0] as i32, peak: self.tracker.excursion[k], known };
                n += 1;
            }
        }
        let pin = params::step(params::POSITION, self.knobs[params::POSITION]);
        let frets = self.neck.update(tuning, pin, &sounds[..n], step);
        let mut strings = [StringNow::default(); 6];
        for (s, now) in strings.iter_mut().enumerate() {
            if frets[s] < 0 {
                continue;
            }
            let pitch = TUNINGS[tuning][s] + frets[s];
            let v = &mut self.voices[pitch as usize];
            v.string = s as u8;
            *now = StringNow {
                fret: frets[s],
                pitch,
                vel: v.vel,
                bend: self.tracker.bend[pitch as usize],
                level: (self.tracker.level[pitch as usize] / 0.12).sqrt().min(1.),
                vibrato: vibrato(&v.wave[WAVE - v.waves..], 256. / self.tracker.rate as f32),
                pick: v.pick,
            };
        }
        self.now.strings = strings;
    }
    fn tell(&mut self, emit: &mut impl FnMut(Midi)) {
        let live = self.knobs[params::LIVE] > 0.5;
        for k in LOW..HIGH {
            let picked = self.tracker.attack[k];
            let v = &mut self.voices[k];
            let on = live && v.vel > 0;
            if v.sent.is_some() && (!on || picked) {
                emit(Midi { string: v.sent.take().unwrap_or(0), pitch: k as u8, vel: 0 });
            }
            if on && v.sent.is_none() {
                let string = if v.string < 6 { v.string } else { 6 };
                v.sent = Some(string);
                emit(Midi { string, pitch: k as u8, vel: v.vel as u8 });
            }
        }
    }
    fn hush(&mut self, emit: &mut impl FnMut(Midi)) {
        for k in 0..128 {
            if let Some(string) = self.voices[k].sent.take() {
                emit(Midi { string, pitch: k as u8, vel: 0 });
            }
        }
    }
    /// Lets go of every note the host still holds. For when the host switches the plugin off.
    pub fn stop(&mut self) {
        self.restart();
        self.now = Now::default();
        self.meter = 0.;
    }

    /// Between blocks: picks up knob moves, hands over notes. Skips its turn if the panel is reading.
    pub fn sync(&mut self, shared: &Shared) {
        let Ok(mut b) = shared.board.try_lock() else { return };
        if b.epoch != self.epoch {
            self.epoch = b.epoch;
            for v in &mut self.voices {
                v.note = None;
            }
            self.done.clear();
            self.written = b.take.notes.len();
            self.beat = (b.take.end() / self.transport.bar).ceil() * self.transport.bar;
            self.rolling = false;
            self.was_playing = false;
        }
        for (n, at) in self.done.drain(..) {
            put(&mut b.take.notes, n, at);
        }
        for v in &mut self.voices[LOW..HIGH] {
            if let Some((n, at)) = &mut v.note {
                *at = put(&mut b.take.notes, *n, *at);
            }
        }
        if self.sounding() {
            b.take.bpm = self.transport.tempo;
        }
        b.now = Now { strings: self.now.strings, meter: self.meter, gate_open: self.gate.open, beat: self.beat, rolling: self.rolling, tempo: self.transport.tempo };
    }
}
fn put(notes: &mut Vec<Note>, n: Note, at: usize) -> usize {
    if let Some(old) = notes.get_mut(at) {
        *old = n;
        return at;
    }
    if notes.len() < MOST {
        notes.push(n);
        return notes.len() - 1;
    }
    NOWHERE
}

/// Rate and depth of a wobble in the bend, or nothing if it does not wobble like a hand does.
pub fn vibrato(wave: &[f32], step: f32) -> Vibrato {
    let n = wave.len();
    if n < 26 {
        return Vibrato::default();
    }
    // Take the slow part away, so vibrato on a held bend still counts.
    let around = (0.11 / step) as usize;
    let mut flat = [0f32; WAVE];
    for i in 0..n {
        let (a, b) = (i.saturating_sub(around), (i + around).min(n - 1));
        flat[i] = wave[i] - wave[a..=b].iter().sum::<f32>() / (b - a + 1) as f32;
    }
    let body = &flat[4..n - 4];
    let depth = body.iter().fold(0f32, |m, v| m.max(v.abs()));
    if !(0.05..1.6).contains(&depth) {
        return Vibrato::default();
    }
    let (mut side, mut first, mut last, mut turns) = (0, 0., 0., 0);
    let (mut short, mut long) = (f32::MAX, 0f32);
    for i in 1..body.len() {
        let now = if body[i] > depth * 0.22 { 1 } else if body[i] < -depth * 0.22 { -1 } else { side };
        if now != side {
            let at = i as f32;
            if side != 0 {
                if turns == 0 {
                    first = at;
                } else {
                    short = short.min(at - last);
                    long = long.max(at - last);
                }
                last = at;
                turns += 1;
            }
            side = now;
        }
    }
    if turns < 4 || long > short * 2.4 {
        return Vibrato::default();
    }
    let hz = (turns - 1) as f32 / (2. * (last - first) * step);
    if (2.8..10.).contains(&hz) {
        Vibrato { hz, depth }
    } else {
        Vibrato::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vibrato_is_told_from_a_bend() {
        let step = 256. / 22050.;
        let wave = |f: &dyn Fn(f32) -> f32| -> Vec<f32> { (0..WAVE).map(|i| f(i as f32 * step)).collect() };
        let v = vibrato(&wave(&|t| 0.3 * (std::f32::consts::TAU * 5.5 * t).sin()), step);
        assert!((v.hz - 5.5).abs() < 0.5 && (v.depth - 0.3).abs() < 0.09, "{v:?}");
        let held = vibrato(&wave(&|t| 2. + 0.2 * (std::f32::consts::TAU * 6. * t).sin()), step);
        assert!((held.hz - 6.).abs() < 0.6, "{held:?}");
        assert_eq!(vibrato(&wave(&|t| (t * 4.).min(2.)), step), Vibrato::default());
        assert_eq!(vibrato(&wave(&|_| 0.), step), Vibrato::default());
    }
    #[test]
    fn gate_and_master_shape_the_sound() {
        let mut e = Engine::new(48000.);
        let run = |e: &mut Engine, level: f32| {
            let mut peak = 0f32;
            for i in 0..48000 {
                let x = level * (i as f32 * 0.05).sin();
                let y = e.sample(x, x, |_| ());
                if i > 40000 {
                    peak = peak.max(y.0.abs());
                }
            }
            peak
        };
        assert!((run(&mut e, 0.2) - 0.2).abs() < 0.002, "unity by default");
        assert!(run(&mut e, 0.0002) < 0.00001, "hiss is shut out");
        e.set(params::GATE, 0.);
        assert!((run(&mut e, 0.0002) - 0.0002).abs() < 0.00001, "gate off lets everything by");
        e.set(params::MASTER, 0.);
        assert_eq!(run(&mut e, 0.2), 0.);
    }
    #[test]
    fn take_lines_up_with_the_song() {
        let shared = Shared::default();
        let mut e = Engine::new(48000.);
        e.sync(&shared);
        let play = |beat: f64, playing: bool| Transport { playing, tempo: 120., beat: Some(beat), bar: 4. };
        e.transport(play(9.5, true), 480);
        assert_eq!(e.beat, 1.5);
        for _ in 0..24000 {
            e.sample(0., 0., |_| ());
        }
        e.transport(play(10.5, true), 480);
        assert!((e.beat - 2.5).abs() < 1e-6);
        // The song loops back. The take goes on, still on the same beat of the bar.
        e.transport(play(8., true), 480);
        assert!((e.beat - 4.).abs() < 1e-6);
    }
}
