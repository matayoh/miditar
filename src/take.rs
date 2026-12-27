//! The recorded take: notes with their string and their bend curve.
use crate::params;
pub const MOST: usize = 4096;
pub const POINTS: usize = 128;

#[derive(Clone, Copy, Debug)]
pub struct Note {
    /// In beats from the start of the take.
    pub start: f64,
    pub len: f64,
    pub pitch: u8,
    pub vel: u8,
    /// 0 is the low string, 255 when the note does not fit the neck.
    pub string: u8,
    count: u8,
    shift: u8,
    /// Bend in 1/32 semitone, every `interval` seconds.
    points: [i8; POINTS],
}
impl Note {
    pub fn new(start: f64, pitch: u8, vel: u8) -> Self {
        Self { start, len: 0.05, pitch, vel, string: 255, count: 0, shift: 0, points: [0; POINTS] }
    }
    pub fn end(&self) -> f64 {
        self.start + self.len
    }
    pub fn count(&self) -> usize {
        self.count as usize
    }
    pub fn interval(&self) -> f64 {
        0.02 * (1u32 << self.shift) as f64
    }
    /// Adds the bend heard `t` seconds into the note. A long note keeps every other point and carries on.
    pub fn push(&mut self, t: f64, bend: f32) {
        while t >= POINTS as f64 * self.interval() && self.shift < 20 {
            self.count /= 2;
            for i in 0..self.count as usize {
                self.points[i] = self.points[2 * i];
            }
            self.shift += 1;
        }
        let i = ((t / self.interval()).round().max(0.) as usize).min(POINTS - 1);
        let v = (bend * 32.).round().clamp(-127., 127.) as i8;
        let from = self.count as usize;
        if from <= i {
            let last = if from > 0 { self.points[from - 1] as f32 } else { v as f32 };
            for k in from..=i {
                let u = (k + 1 - from) as f32 / (i + 1 - from) as f32;
                self.points[k] = (last + (v as f32 - last) * u).round() as i8;
            }
            self.count = i as u8 + 1;
        } else {
            self.points[i] = v;
        }
    }
    pub fn at(&self, sec: f64) -> f32 {
        if self.count == 0 {
            return 0.;
        }
        let x = (sec / self.interval()).clamp(0., (self.count - 1) as f64);
        let i = x as usize;
        let (a, b) = (self.points[i] as f32, self.points[(i + 1).min(self.count as usize - 1)] as f32);
        (a + (b - a) * (x - i as f64) as f32) / 32.
    }
    pub fn peak(&self) -> f32 {
        self.points[..self.count as usize].iter().max_by_key(|x| x.unsigned_abs()).map_or(0., |&p| p as f32 / 32.)
    }
}

#[derive(Clone, Default)]
pub struct Take {
    pub notes: Vec<Note>,
    pub bpm: f64,
}
impl Take {
    pub fn end(&self) -> f64 {
        self.notes.iter().map(Note::end).fold(0., f64::max)
    }
}

const MAGIC: &[u8; 4] = b"MDTR";
const ROW: usize = 8 + 8 + 5 + POINTS;
/// What FL keeps in the project: the knobs and the take.
pub fn encode(knobs: &[f64; params::COUNT], take: &Take) -> Vec<u8> {
    let mut d = Vec::with_capacity(32 + params::COUNT * 8 + take.notes.len() * ROW);
    d.extend(MAGIC);
    d.extend(1u32.to_le_bytes());
    d.extend((params::COUNT as u32).to_le_bytes());
    for v in knobs {
        d.extend(v.to_le_bytes());
    }
    d.extend(take.bpm.to_le_bytes());
    d.extend((take.notes.len() as u32).to_le_bytes());
    for n in &take.notes {
        d.extend(n.start.to_le_bytes());
        d.extend(n.len.to_le_bytes());
        d.extend([n.pitch, n.vel, n.string, n.count, n.shift]);
        d.extend(n.points.map(|p| p as u8));
    }
    d
}
/// None for anything that is not a sound state. A project file must never bring the host down.
pub fn decode(d: &[u8]) -> Option<([f64; params::COUNT], Take)> {
    struct Read<'a>(&'a [u8]);
    impl Read<'_> {
        fn get<const N: usize>(&mut self) -> Option<[u8; N]> {
            let (a, b) = self.0.split_at_checked(N)?;
            self.0 = b;
            a.try_into().ok()
        }
        fn real(&mut self) -> Option<f64> {
            Some(f64::from_le_bytes(self.get()?)).filter(|v| v.is_finite())
        }
        fn whole(&mut self) -> Option<usize> {
            Some(u32::from_le_bytes(self.get()?) as usize)
        }
    }
    let mut r = Read(d);
    if &r.get::<4>()? != MAGIC || r.whole()? != 1 {
        return None;
    }
    let mut knobs: [f64; params::COUNT] = std::array::from_fn(|i| params::PARAMS[i].default);
    // A later version may have more knobs, an earlier one fewer.
    let many = r.whole().filter(|&n| n <= 256)?;
    for i in 0..many {
        let v = r.real()?.clamp(0., 1.);
        if let Some(k) = knobs.get_mut(i) {
            *k = v;
        }
    }
    let bpm = r.real().filter(|b| (10. ..=1000.).contains(b))?;
    let count = r.whole().filter(|&n| n <= MOST)?;
    let mut notes = Vec::with_capacity(MOST);
    for _ in 0..count {
        let (start, len) = (r.real()?, r.real()?);
        let [pitch, vel, string, count, shift] = r.get()?;
        let points = r.get::<POINTS>()?.map(|b| b as i8);
        if !(0. ..=1e6).contains(&start) || !(0. ..=1e6).contains(&len) || pitch > 127 || !(1..=127).contains(&vel) || count as usize > POINTS || shift > 20 {
            return None;
        }
        notes.push(Note { start, len, pitch, vel, string, count, shift, points });
    }
    Some((knobs, Take { notes, bpm }))
}

#[test]
fn state_round_trip() {
    let mut n = Note::new(1.5, 64, 90);
    for i in 0..400 {
        n.push(i as f64 * 0.0116, (i as f32 * 0.05).sin());
    }
    assert!(n.count() <= POINTS && n.shift == 1);
    assert!((n.at(1.16) - (100f32 * 0.05).sin()).abs() < 0.12);
    n.string = 5;
    let t = Take { notes: vec![n; 3], bpm: 97.5 };
    let mut knobs = [0.25; params::COUNT];
    knobs[3] = 1.;
    let d = encode(&knobs, &t);
    let (k, back) = decode(&d).unwrap();
    assert_eq!((k, back.notes.len(), back.bpm), (knobs, 3, 97.5));
    assert_eq!(encode(&k, &back), d);
    for cut in [0, 3, 12, 60, d.len() - 1] {
        assert!(decode(&d[..cut]).is_none());
    }
    let mut bad = d.clone();
    bad[8] = 255;
    bad[9] = 255;
    assert!(decode(&bad).is_none());
}
