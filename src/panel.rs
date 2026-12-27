//! The face of the plugin: draws itself into a picture and answers the mouse. Knows nothing about windows or hosts.
use crate::{
    art::{Art, Part, TALL, WIDE},
    engine::{Now, Shared, StringNow},
    music,
    params::{self, *},
    take::{Note, Take},
};
use mike_ui::{
    canvas,
    text::{Align, TextRenderer, Weight},
};
use std::{f32::consts::PI, sync::Arc};
use tiny_skia::{BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, PathBuilder, Pixmap, Point, RadialGradient, SpreadMode, Stroke, Transform};

const NECK_Y: f32 = 480.;
const NUT: f32 = 1200.;
const LENGTH: f32 = 1551.4;
const NECK_LEFT: f32 = 50.;
const KNOB_Y: f32 = 166.;
const KNOBS: [f32; 6] = [250., 420., 590., 760., 930., 1100.];
const KNOB_PARAMS: [usize; 6] = [GATE, SENSE, BEND, QUANTIZE, TUNING, MASTER];
/// The paper you can write on.
const ROLL: [f32; 4] = [432., 668., 771., 188.];
/// One ink per string, low string first.
const INK: [u32; 6] = [0xa8281f, 0x1f5f9e, 0xb8700c, 0x2d7a45, 0x73479c, 0x14807f];
const CREAM: u32 = 0xf1e4c4;
const BROWN: u32 = 0x3a2114;

fn hex(c: u32, a: f32) -> Color {
    Color::from_rgba(((c >> 16) & 255) as f32 / 255., ((c >> 8) & 255) as f32 / 255., (c & 255) as f32 / 255., a.clamp(0., 1.)).unwrap()
}
pub fn fret_x(n: f32) -> f32 {
    NUT - LENGTH * (1. - 2f32.powf(-n / 12.))
}
fn half(x: f32) -> f32 {
    74. + (NUT - x) / 1134. * 24.
}
/// Resting height of string `k`, low string on top.
fn string_y(k: usize, x: f32) -> f32 {
    let off = -62. + 24.8 * k as f32;
    if x <= NUT + 6. {
        return NECK_Y + off * (62. + (NUT - x).max(0.) / 1134. * 22.) / 62.;
    }
    let (px, py) = post(k);
    let t = ((x - NUT - 6.) / (px - NUT - 6.)).clamp(0., 1.);
    NECK_Y + off + (py - NECK_Y - off) * t
}
fn post(k: usize) -> (f32, f32) {
    (1252. + 45. * k as f32, 419. + 12.4 * k as f32)
}
/// Where the finger goes for a fret. Open strings are marked behind the nut.
fn finger_x(fret: i32) -> f32 {
    if fret <= 0 { NUT + 24. } else { fret_x(fret as f32) + (fret_x(fret as f32 - 1.) - fret_x(fret as f32)) * 0.46 }
}
/// How far a string is pushed across the neck. Pitch goes with the square of the push, as on a guitar.
fn push(k: usize, bend: f32) -> f32 {
    let d = 17.5 * bend / (bend.abs() + 0.05).sqrt();
    if k < 3 { d } else { -d }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    None,
    Knob(usize),
    Raw,
    Amp,
    Record,
    Live,
    Fret(i32),
    Roll,
    Export,
    Clear,
    Card,
    Update,
    Lamp,
    Meter,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pointer {
    Arrow,
    Hand,
    Drag,
}
/// What the window has to do for the panel.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Begin(usize),
    Set(usize, f64),
    End(usize),
    Export,
    /// The export button is being dragged away: hand the MIDI file to whatever it is dropped on.
    Drag,
    Update,
}
#[derive(Clone, Copy, PartialEq)]
enum After {
    Nothing,
    BringBack,
}
struct Card {
    title: String,
    body: String,
    age: f32,
    life: f32,
    after: After,
}
#[derive(Clone, Copy)]
struct Moving {
    fret: i32,
    pitch: i32,
    bend: f32,
    level: f32,
    /// 1 right after a pick, then fades.
    flash: f32,
    /// How far the marker has come in.
    shown: f32,
    pick: u32,
    phase: f32,
}
struct Grab {
    spot: Spot,
    x: f32,
    y: f32,
    from: f64,
    moved: bool,
}
pub struct Panel {
    shared: Arc<Shared>,
    art: Art,
    /// The amp with everything on it that seldom changes.
    still: Pixmap,
    still_key: Vec<u32>,
    text: TextRenderer,
    pub now: Now,
    notes: Vec<Note>,
    bpm: f64,
    strings: [Moving; 6],
    lamp: f32,
    tubes: f32,
    needle: f32,
    speed: f32,
    card: Option<Card>,
    gone: Option<Take>,
    hover: Spot,
    rest: f32,
    grab: Option<Grab>,
    mouse: (f32, f32),
    left: f64,
    zoom: f64,
    follow: bool,
    low: f32,
    high: f32,
    pub update: Option<String>,
    time: f32,
}
impl Panel {
    pub fn new(shared: Arc<Shared>, w: u32) -> Panel {
        let h = height(w);
        let art = Art::new(w, h);
        let quiet = Moving { fret: -1, pitch: 0, bend: 0., level: 0., flash: 0., shown: 0., pick: 0, phase: 0. };
        Panel {
            shared,
            still: art.amp.clone(),
            still_key: Vec::new(),
            art,
            text: TextRenderer::new(),
            now: Now::default(),
            notes: Vec::new(),
            bpm: 120.,
            strings: [quiet; 6],
            lamp: 0.,
            tubes: 0.7,
            needle: 0.,
            speed: 0.,
            card: None,
            gone: None,
            hover: Spot::None,
            rest: 0.,
            grab: None,
            mouse: (-1., -1.),
            left: 0.,
            zoom: 64.,
            follow: true,
            low: 52.,
            high: 72.,
            update: None,
            time: 0.,
        }
    }
    pub fn resize(&mut self, w: u32) {
        if w != self.art.amp.width() {
            self.art = Art::new(w, height(w));
            self.still = self.art.amp.clone();
            self.still_key.clear();
            self.text.trim_cache();
        }
    }
    pub fn size(&self) -> (u32, u32) {
        (self.art.amp.width(), self.art.amp.height())
    }
    pub fn say(&mut self, title: impl Into<String>, body: impl Into<String>, life: f32) {
        self.card = Some(Card { title: title.into(), body: body.into(), age: 0., life, after: After::Nothing });
    }

    // Movement

    pub fn tick(&mut self, dt: f32) {
        self.time += dt;
        {
            let b = self.shared.board();
            self.now = b.now;
            self.bpm = b.take.bpm;
            self.notes.clear();
            self.notes.extend_from_slice(&b.take.notes);
        }
        let ease = |rate: f32| 1. - (-dt * rate).exp();
        for (m, s) in self.strings.iter_mut().zip(&self.now.strings) {
            if s.pick != m.pick && s.fret >= 0 {
                m.pick = s.pick;
                m.flash = 1.;
                m.shown = m.shown.max(0.35);
            }
            m.flash *= (-dt * 5.).exp();
            if s.fret >= 0 {
                if s.fret != m.fret {
                    m.bend = s.bend;
                }
                m.fret = s.fret;
                m.pitch = s.pitch;
                m.bend += (s.bend - m.bend) * ease(55.);
                m.shown += (1. - m.shown) * ease(38.);
                m.level += (s.level.clamp(0., 1.) - m.level) * ease(if s.level > m.level { 60. } else { 7. });
            } else {
                m.shown *= (-dt * 9.).exp();
                m.level *= (-dt * 7.).exp();
                if m.shown < 0.01 {
                    m.fret = -1;
                }
            }
            m.phase += dt * 9.;
        }
        let loud = if self.now.gate_open { (0.35 + 0.65 * (self.now.meter * 4.).sqrt()).min(1.) } else { 0. };
        self.lamp += (loud - self.lamp) * ease(if loud > self.lamp { 45. } else { 9. });
        let warm = 0.68 + 0.32 * (self.now.meter * 3.).sqrt().min(1.);
        self.tubes += (warm - self.tubes) * ease(6.);
        // The needle has weight: it swings past and settles.
        let aim = self.lead().map_or(0., |(_, s)| cents(s));
        let aim = if self.lead().is_some() { aim } else { -56. };
        let pull = (aim - self.needle) * 420. - self.speed * 30.;
        self.speed += pull * dt.min(0.03);
        self.needle = (self.needle + self.speed * dt.min(0.03)).clamp(-57., 57.);
        if let Some(c) = &mut self.card {
            c.age += dt;
            if c.age > c.life {
                self.card = None;
                self.gone = None;
            }
        }
        self.rest += dt;
        // Paper follows the playing, and makes room for low and high notes.
        let room = ROLL[2] as f64 / self.zoom;
        let end = self.notes.iter().map(Note::end).fold(0., f64::max);
        if self.follow {
            let head = if self.now.rolling { self.now.beat.max(end) } else { end };
            let to = (head - room * 0.86).max(0.);
            self.left = if (to - self.left).abs() > room { to } else { self.left + (to - self.left) * ease(14.) as f64 };
        }
        let seen = self.notes.iter().filter(|n| n.end() > self.left && n.start < self.left + room);
        let (mut lo, mut hi) = (127f32, 0f32);
        for n in seen {
            lo = lo.min(n.pitch as f32 + n.peak().min(0.));
            hi = hi.max(n.pitch as f32 + n.peak().max(0.));
        }
        if lo <= hi {
            let gap = (17. - (hi - lo)).max(6.) / 2.;
            self.low += (lo - gap - self.low) * ease(7.);
            self.high += (hi + gap - self.high) * ease(7.);
        }
    }
    /// The string the meter listens to: the loudest one, or the one being bent.
    fn lead(&self) -> Option<(usize, StringNow)> {
        self.now.strings.iter().copied().enumerate().filter(|(_, s)| s.fret >= 0).max_by(|a, b| (a.1.level + a.1.bend.abs()).total_cmp(&(b.1.level + b.1.bend.abs())))
    }

    // Mouse. Positions are pixels.

    fn spot(&self, x: f32, y: f32) -> Spot {
        let inside = |a: [f32; 4]| x >= a[0] && x < a[0] + a[2] && y >= a[1] && y < a[1] + a[3];
        if self.update.is_some() && inside(UPDATE) {
            return Spot::Update;
        }
        if self.card.as_ref().is_some_and(|c| c.age < c.life - 0.25) && inside(card_area()) {
            return Spot::Card;
        }
        if let Some(k) = KNOBS.iter().position(|kx| (x - kx).powi(2) + (y - KNOB_Y).powi(2) < 46f32.powi(2) || ((x - kx).abs() < 62. && (218. ..262.).contains(&y))) {
            return Spot::Knob(k);
        }
        if inside([72., 124., 118., 52.]) {
            return Spot::Raw;
        }
        if inside([72., 188., 118., 52.]) {
            return Spot::Amp;
        }
        if inside([1186., 112., 88., 128.]) {
            return Spot::Record;
        }
        if inside([1290., 112., 90., 128.]) {
            return Spot::Live;
        }
        if inside([1405., 112., 80., 128.]) {
            return Spot::Lamp;
        }
        if inside([1259., 788., 176., 70.]) {
            return Spot::Export;
        }
        if inside([1449., 788., 82., 70.]) {
            return Spot::Clear;
        }
        if inside(ROLL) {
            return Spot::Roll;
        }
        if inside([60., 652., 330., 218.]) {
            return Spot::Meter;
        }
        if x > NECK_LEFT && x < NUT && (y - NECK_Y).abs() < half(x) {
            return Spot::Fret((1..=music::FRETS).find(|&f| x > fret_x(f as f32)).unwrap_or(music::FRETS));
        }
        Spot::None
    }
    pub fn pointer(&self) -> Pointer {
        match self.grab.as_ref().map_or(self.hover, |g| g.spot) {
            Spot::None | Spot::Lamp | Spot::Meter => Pointer::Arrow,
            Spot::Knob(_) => Pointer::Drag,
            Spot::Roll if self.notes.is_empty() => Pointer::Arrow,
            _ => Pointer::Hand,
        }
    }
    pub fn leave(&mut self) {
        if self.grab.is_none() {
            self.hover = Spot::None;
            self.mouse = (-1., -1.);
        }
    }
    pub fn hover(&mut self, px: f32, py: f32, fine: bool) -> Vec<Act> {
        let s = self.art.scale;
        let (x, y) = (px / s, py / s);
        let (ox, oy) = self.mouse;
        self.mouse = (x, y);
        let there = self.spot(x, y);
        let Some(g) = &mut self.grab else {
            if there != self.hover {
                self.hover = there;
                self.rest = 0.;
            }
            return vec![];
        };
        if (x - g.x).abs() + (y - g.y).abs() > 4. {
            g.moved = true;
        }
        match g.spot {
            Spot::Knob(k) => {
                let i = KNOB_PARAMS[k];
                g.from = (g.from + ((oy - y) + (x - ox) * 0.6) as f64 / if fine { 1400. } else { 230. }).clamp(-0.05, 1.05);
                let v = settle(i, g.from);
                if (v - self.shared.get(i)).abs() > 1e-6 {
                    self.shared.set(i, v);
                    return vec![Act::Set(i, v)];
                }
            }
            Spot::Roll if g.moved => {
                self.left = (g.from - ((x - g.x) as f64) / self.zoom).max(0.);
                self.follow = false;
            }
            Spot::Export if g.moved && there != Spot::Export => {
                self.grab = None;
                self.hover = Spot::None;
                return vec![Act::Drag];
            }
            _ => {}
        }
        vec![]
    }
    pub fn press(&mut self, px: f32, py: f32, twice: bool) -> Vec<Act> {
        let s = self.art.scale;
        let (x, y) = (px / s, py / s);
        self.mouse = (x, y);
        let spot = self.spot(x, y);
        self.hover = spot;
        self.rest = 0.;
        let shared = self.shared.clone();
        let put = |i: usize, v: f64| {
            shared.set(i, v);
            vec![Act::Begin(i), Act::Set(i, v), Act::End(i)]
        };
        match spot {
            Spot::None | Spot::Lamp | Spot::Meter => vec![],
            Spot::Knob(k) => {
                let i = KNOB_PARAMS[k];
                if twice {
                    return put(i, PARAMS[i].default);
                }
                self.grab = Some(Grab { spot, x, y, from: self.shared.get(i), moved: false });
                vec![Act::Begin(i)]
            }
            Spot::Raw => put(INPUT, 0.),
            Spot::Amp => put(INPUT, 1.),
            Spot::Record => put(RECORD, 1. - self.shared.get(RECORD).round()),
            Spot::Live => put(LIVE, 1. - self.shared.get(LIVE).round()),
            Spot::Fret(f) => {
                let now = params::step(POSITION, self.shared.get(POSITION));
                put(POSITION, if now == f { 0. } else { f as f64 / music::FRETS as f64 })
            }
            Spot::Roll => {
                if twice {
                    self.follow = true;
                    self.zoom = 64.;
                } else {
                    self.grab = Some(Grab { spot, x, y, from: self.left, moved: false });
                }
                vec![]
            }
            Spot::Export | Spot::Clear | Spot::Card | Spot::Update => {
                self.grab = Some(Grab { spot, x, y, from: 0., moved: false });
                vec![]
            }
        }
    }
    /// `lost` means the window lost the mouse, so nothing should be set off.
    pub fn release(&mut self, lost: bool) -> Vec<Act> {
        let Some(g) = self.grab.take() else { return vec![] };
        let over = self.spot(self.mouse.0, self.mouse.1) == g.spot;
        self.hover = self.spot(self.mouse.0, self.mouse.1);
        match g.spot {
            Spot::Knob(k) => vec![Act::End(KNOB_PARAMS[k])],
            _ if lost || !over => vec![],
            Spot::Export if self.notes.is_empty() => {
                self.say("Nothing to export yet", if self.shared.get(RECORD) < 0.5 { "Flip RECORD on and play something first." } else { "Play something first. It is recorded as you play." }, 5.);
                vec![]
            }
            Spot::Export => vec![Act::Export],
            Spot::Clear if !self.notes.is_empty() => {
                let b = self.shared.board();
                let take = b.take.clone();
                drop(b);
                let n = take.notes.len();
                self.shared.clear();
                self.gone = Some(take);
                self.follow = true;
                self.card = Some(Card { title: format!("Cleared {}", count(n)), body: "Click here to bring them back.".into(), age: 0., life: 9., after: After::BringBack });
                vec![]
            }
            Spot::Card => {
                if self.card.take().is_some_and(|c| c.after == After::BringBack) {
                    if let Some(t) = self.gone.take() {
                        let knobs = self.shared.knobs();
                        self.shared.replace(knobs, t);
                    }
                }
                vec![]
            }
            Spot::Update => vec![Act::Update],
            _ => vec![],
        }
    }
    pub fn wheel(&mut self, px: f32, py: f32, turns: f32, fine: bool) -> Vec<Act> {
        let s = self.art.scale;
        let (x, y) = (px / s, py / s);
        match self.spot(x, y) {
            Spot::Knob(k) => {
                let i = KNOB_PARAMS[k];
                let v = self.shared.get(i);
                let n = PARAMS[i].steps;
                let v = if n > 0 { ((params::step(i, v) + turns.signum() as i32).clamp(0, n)) as f64 / n as f64 } else { (v + turns as f64 * if fine { 0.004 } else { 0.02 }).clamp(0., 1.) };
                self.shared.set(i, v);
                vec![Act::Begin(i), Act::Set(i, v), Act::End(i)]
            }
            Spot::Roll if fine => {
                self.left = (self.left - turns as f64 * 60. / self.zoom).max(0.);
                self.follow = false;
                vec![]
            }
            Spot::Roll => {
                let at = self.left + (x - ROLL[0]) as f64 / self.zoom;
                self.zoom = (self.zoom * 1.18f64.powf(turns as f64)).clamp(8., 420.);
                if !self.follow {
                    self.left = (at - (x - ROLL[0]) as f64 / self.zoom).max(0.);
                }
                vec![]
            }
            _ => vec![],
        }
    }

    // Drawing

    /// Knobs, switches and lettering: only painted again when one of them changes.
    fn settle_still(&mut self) {
        let knobs = self.shared.knobs();
        let held = |s: Spot| self.grab.as_ref().is_some_and(|g| g.spot == s) && self.hover_now() == s;
        let mut key: Vec<u32> = knobs.iter().map(|v| (v * 1000.) as u32).collect();
        key.extend([held(Spot::Export) as u32, held(Spot::Clear) as u32]);
        if key == self.still_key {
            return;
        }
        self.still_key = key.clone();
        self.still.data_mut().copy_from_slice(self.art.amp.data());
        let out = &mut self.still;
        for (part, on) in [(Part::Jack, knobs[INPUT]), (Part::Record, knobs[RECORD]), (Part::Live, knobs[LIVE]), (Part::Export, key[COUNT] as f64), (Part::Clear, key[COUNT + 1] as f64)] {
            if on > 0.5 {
                self.art.part(out, part, 1.);
            }
        }
        for (down, a) in [(key[COUNT], [1259., 790., 176., 66.]), (key[COUNT + 1], [1449., 790., 82., 66.])] {
            if down > 0 {
                Pen { out, s: self.art.scale, text: &mut self.text }.pill(a, 8., hex(0x1a0d05, 0.2));
            }
        }
        for (k, x) in KNOBS.into_iter().enumerate() {
            let i = KNOB_PARAMS[k];
            self.art.knob(out, x, KNOB_Y, knobs[i] as f32);
            let mut p = Pen { out, s: self.art.scale, text: &mut self.text };
            p.word(&params::text(i, knobs[i]), x, 247.5, 12.5, Weight::Regular, hex(CREAM, 0.82));
        }
    }
    fn hover_now(&self) -> Spot {
        self.spot(self.mouse.0, self.mouse.1)
    }
    pub fn draw(&mut self, out: &mut Pixmap) {
        self.settle_still();
        out.data_mut().copy_from_slice(self.still.data());
        self.art.part(out, Part::Lamp, self.lamp);
        self.art.part(out, Part::Tubes, self.tubes);
        self.neck(out);
        self.meter(out);
        self.roll(out);
        self.notices(out);
    }
    fn neck(&mut self, out: &mut Pixmap) {
        let s = self.art.scale;
        let pin = params::step(POSITION, self.shared.get(POSITION));
        let mut p = Pen { out, s, text: &mut self.text };
        // Where the hand is, or would be put.
        let lit = if let Spot::Fret(f) = self.hover { Some(f) } else { None };
        let other = lit.filter(|f| *f != pin).unwrap_or(0);
        for (f, a, said) in [(pin, if other > 0 { 0.5 } else { 1. }, other == 0), (other, 0.9, true)] {
            if f < 1 {
                continue;
            }
            let (l, r) = (fret_x((f + 3).min(music::FRETS) as f32).max(NECK_LEFT + 8.), fret_x(f as f32 - 1.));
            let y = NECK_Y + half((l + r) / 2.) + 12.;
            // A brass rail under the four frets the hand covers.
            p.line(&[(l + 6., y + 1.8), (r - 5., y + 1.8)], 5., hex(0, 0.5 * a), LineCap::Round);
            p.line(&[(l + 6., y), (r - 5., y)], 4.4, hex(0xc79a4c, a), LineCap::Round);
            p.line(&[(l + 7., y - 1.), (r - 6., y - 1.)], 1.1, hex(0xffe9b0, 0.8 * a), LineCap::Round);
            if !said {
                continue;
            }
            let mid = (l + r) / 2.;
            let label = if f == pin { format!("HAND AT FRET {f}") } else { format!("KEEP HAND AT FRET {f}") };
            let w = p.wide(&label, 12.5, Weight::Bold) + 18.;
            let mid = mid.clamp(NECK_LEFT + 10. + w / 2., NUT - w / 2.);
            p.pill([mid - w / 2., y + 7., w, 19.], 4., hex(0x17100c, 0.86 * a));
            p.word(&label, mid, y + 16.6, 12.5, Weight::Bold, hex(CREAM, a));
        }
        for (k, m) in self.strings.iter().enumerate() {
            draw_string(out, s, k, m, true);
        }
        for (k, m) in self.strings.iter().enumerate() {
            draw_string(out, s, k, m, false);
        }
        let mut p = Pen { out, s, text: &mut self.text };
        for (k, m) in self.strings.iter().enumerate() {
            if m.fret < 0 {
                continue;
            }
            let x = finger_x(m.fret);
            let y = string_y(k, x) + if m.fret > 0 { push(k, m.bend) } else { 0. };
            let a = m.shown.clamp(0., 1.);
            let r = if m.fret > 17 { 10.5 } else { 12.2 } * (0.55 + 0.45 * a) * (1. + 0.16 * m.flash);
            p.glow(x, y, r * (2.1 + 1.1 * m.flash), hex(0xffb347, a * (0.22 + 0.5 * m.flash + 0.25 * m.level)));
            // An enamel dot in a coloured ring, pressed on to the string.
            p.dot(x + 1.2, y + 3.2, r + 0.8, hex(0x120a06, 0.42 * a));
            p.dot(x, y, r, hex(INK[k], a));
            p.dot(x, y, r - 2.5, hex(0xfff3d6, a));
            p.arc(x, y, r - 1.2, 200., 300., 1., hex(0xffffff, 0.55 * a));
            p.word(music::letter(m.pitch), x, y - 0.2, if m.fret > 17 { 12. } else { 13.6 }, Weight::Bold, hex(0x2a1509, a));
            if m.bend.abs() > 0.14 && m.fret > 0 {
                // How far it is bent, and where the string was.
                let y0 = string_y(k, x);
                p.ring(x, y0, 5., 1.4, hex(0xfff3d6, 0.55 * a));
                let label = format!("{:+.1}", m.bend).replace('-', "\u{2212}");
                let w = p.wide(&label, 12., Weight::Bold) + 11.;
                let lx = if x > 1120. { x - r - w / 2. - 5. } else { x + r + w / 2. + 5. };
                p.pill([lx - w / 2., y - 8.5, w, 17.], 8.5, hex(INK[k], 0.95 * a));
                p.word(&label, lx, y - 0.2, 12., Weight::Bold, hex(0xffffff, a));
            }
        }
    }
    fn meter(&mut self, out: &mut Pixmap) {
        let s = self.art.scale;
        let sounding: Vec<(usize, StringNow)> = self.now.strings.iter().copied().enumerate().filter(|(_, s)| s.fret >= 0).collect();
        let lead = self.lead();
        let mut p = Pen { out, s, text: &mut self.text };
        let (cx, cy) = (225., 842.);
        let ink = hex(CREAM, 1.);
        let soft = hex(CREAM, 0.8);
        if let Some((_, n)) = lead {
            let pitches: Vec<i32> = sounding.iter().map(|(_, s)| (s.pitch as f32 + s.bend).round() as i32).collect();
            let chord = if sounding.len() > 1 { music::chord(&pitches) } else { None };
            let near = (n.pitch as f32 + n.bend).round() as i32;
            let title = chord.clone().unwrap_or_else(|| if sounding.len() > 2 { "\u{2013}".into() } else { music::name(near) });
            let detail = if sounding.len() > 1 {
                pitches.iter().map(|&k| music::letter(k)).collect::<Vec<_>>().join("  ")
            } else if n.vibrato.hz > 0. {
                format!("vibrato {:.1} Hz, \u{b1}{:.0} cents", n.vibrato.hz, n.vibrato.depth * 100.)
            } else if n.bend.abs() > 0.3 {
                format!("{} bent {}{:.2}", music::name(n.pitch), if n.bend < 0. { "\u{2212}" } else { "+" }, n.bend.abs())
            } else {
                let c = cents(n).round();
                if c == 0. { "in tune".into() } else { format!("{:.0} cents {}", c.abs(), if c > 0. { "sharp" } else { "flat" }) }
            };
            p.word(&title, cx, 802., if title.chars().count() > 7 { 26. } else { 37. }, Weight::Bold, ink);
            p.word(&detail, cx, 835., 14.5, Weight::Regular, soft);
        }
        // The needle and its shadow on the card. It comes out from behind the black mask.
        let a = (self.needle * 1.04).to_radians();
        let out_of = 74. / a.cos().max(0.4);
        let at = |r: f32, dx: f32, dy: f32| (cx + r * a.sin() + dx, cy - r * a.cos() + dy);
        if out_of < 140. {
            p.line(&[at(out_of, 3., 4.), at(146., 3., 5.)], 2.2, hex(0x5a3a1a, 0.22), LineCap::Butt);
            p.line(&[at(out_of, 0., 0.), at(112., 0., 0.)], 2.4, hex(0x14100e, 0.95), LineCap::Butt);
            p.line(&[at(110., 0., 0.), at(147., 0., 0.)], 1.5, hex(0x14100e, 0.95), LineCap::Round);
        }
        // Glass.

        p.shine([74., 666., 302., 190.]);
    }
    fn roll(&mut self, out: &mut Pixmap) {
        let s = self.art.scale;
        let recording = self.shared.get(RECORD) > 0.5;
        let mut p = Pen { out, s, text: &mut self.text };
        let [x0, y0, w, h] = ROLL;
        let room = w as f64 / self.zoom;
        let row = h / (self.high - self.low).max(1.);
        let at = |pitch: f32| y0 + (self.high - pitch) * row;
        let on = |beat: f64| x0 + ((beat - self.left) * self.zoom) as f32;
        // Printed staff: a faint line on every C, bars and beats. Left off while there is something to read instead.
        let blank = self.notes.is_empty();
        for k in self.low.ceil() as i32..=self.high as i32 {
            if !blank && k.rem_euclid(12) == 0 && row * 12. > 30. {
                let y = at(k as f32);
                if y > y0 + 8. && y < y0 + h - 8. {
                    p.line(&[(x0, y), (x0 + w, y)], 0.8, hex(0x8a5a2c, 0.35), LineCap::Butt);
                    p.left(&music::name(k), x0 + 4., y - 7., 11., Weight::Regular, hex(0x8a5a2c, 0.75));
                }
            }
        }
        let every = if self.zoom < 14. { 16 } else if self.zoom < 26. { 4 } else { 1 };
        let first = (self.left / every as f64).ceil() as i64 * every;
        let mut b = first;
        while !blank && (b as f64) < self.left + room {
            let x = on(b as f64);
            let bar = b % 4 == 0;
            p.line(&[(x, y0 + if bar { 0. } else { 14. }), (x, y0 + h)], if bar { 1. } else { 0.7 }, hex(0x8a5a2c, if bar { 0.42 } else { 0.2 }), LineCap::Butt);
            if bar && x < x0 + w - 24. && (self.zoom > 13. || b % 64 == 0) {
                p.left(&format!("{}", b / 4 + 1), x + 4., y0 + 7., 11., Weight::Regular, hex(0x6a4020, 0.8));
            }
            b += every;
        }
        let secs = 60. / self.bpm.max(20.);
        let mut tip = None;
        for n in self.notes.iter().filter(|n| n.end() > self.left && n.start < self.left + room) {
            let c = INK.get(n.string as usize).copied().unwrap_or(0x5a4a3c);
            let thick = (row * 0.84).clamp(5.2, 15.);
            let (a, z) = (on(n.start), on(n.end()));
            let (l, r) = ((a + thick / 2.).max(x0), (z - thick / 2.).min(x0 + w));
            let mut pts = vec![];
            let mut x = l;
            let y_at = |x: f32| at(n.pitch as f32 + n.at(((x - a) as f64 / self.zoom) * secs)).clamp(y0 + 3., y0 + h - 3.);
            while x < r {
                pts.push((x, y_at(x)));
                x += 1.6 / s.max(0.4);
            }
            pts.push((r.max(l + 0.1), y_at(r.max(l))));
            // Harder picks leave more ink.
            let strength = 0.62 + 0.38 * n.vel as f32 / 127.;
            p.line(&pts.iter().map(|q| (q.0 + 0.8, q.1 + 1.4)).collect::<Vec<_>>(), thick, hex(0x3a2010, 0.16), LineCap::Round);
            p.line(&pts, thick, hex(c, strength), LineCap::Round);
            let bent = n.peak().abs() > 0.25;
            if bent && thick > 5. {
                p.line(&pts, 1.3, hex(0xfff0cc, 0.85), LineCap::Round);
            }
            if thick > 9.5 && !bent {
                let name = music::name(n.pitch as i32);
                if p.wide(&name, 11., Weight::Bold) + 8. < z - a.max(x0) {
                    p.left(&name, a.max(x0) + 5., at(n.pitch as f32) - 0.2, 11., Weight::Bold, hex(0xfff3d6, 0.96));
                }
            }
            let (mx, my) = self.mouse;
            if self.hover == Spot::Roll && self.grab.is_none() && mx >= a - 2. && mx <= z + 2. && (my - y_at(mx.clamp(l, r.max(l)))).abs() < (thick / 2. + 3.) {
                tip = Some((*n, mx, my));
            }
        }
        if self.now.rolling {
            let x = on(self.now.beat);
            if (x0..x0 + w).contains(&x) {
                p.line(&[(x, y0), (x, y0 + h)], 1.6, hex(0xa8281f, 0.9), LineCap::Butt);
            }
        }
        if self.notes.is_empty() {
            let (cx, cy) = (x0 + w / 2., y0 + h / 2.);
            let (a, b) = if !recording {
                ("Recording is off", "Flip the RECORD switch, then play.")
            } else if self.now.meter > 0.0005 {
                ("Listening", "Notes are written here as you play them.")
            } else {
                ("Play something", "Put Miditar on the mixer track your guitar comes in on. Notes are written here.")
            };
            p.word(a, cx, cy - 12., 24., Weight::Bold, hex(BROWN, 0.85));
            p.word(b, cx, cy + 16., 14.5, Weight::Regular, hex(BROWN, 0.7));
        }
        if let Some((n, mx, my)) = tip {
            let tuning = params::step(TUNING, self.shared.get(TUNING)) as usize;
            let mut line = music::name(n.pitch as i32);
            if let Some(open) = music::TUNINGS[tuning].get(n.string as usize) {
                line += &format!("   string {}   fret {}", 6 - n.string, n.pitch as i32 - open);
            }
            if n.peak().abs() > 0.25 {
                line += &format!("   bend {}{:.2}", if n.peak() < 0. { "\u{2212}" } else { "+" }, n.peak().abs());
            }
            p.tip(&line, mx, my - 22.);
        }
    }
    fn notices(&mut self, out: &mut Pixmap) {
        let s = self.art.scale;
        let mut p = Pen { out, s, text: &mut self.text };
        if let Some(v) = &self.update {
            let [x, y, w, h] = UPDATE;
            let hot = self.hover == Spot::Update;
            p.pill([x + 1.5, y + 3., w, h], 7., hex(0x1a0d05, 0.4));
            p.pill([x, y, w, h], 7., hex(if hot { 0xa8281f } else { 0x7d1f19 }, 1.));
            p.word("UPDATE READY", x + w / 2., y + 12.5, 13.5, Weight::Bold, hex(CREAM, 1.));
            p.word(v, x + w / 2., y + 28., 11.5, Weight::Regular, hex(CREAM, 0.85));
        }
        if let Some(c) = &self.card {
            let a = (c.age / 0.16).min((c.life - c.age) / 0.25).clamp(0., 1.);
            let [x, y, w, h] = card_area();
            let y = y + (1. - a) * 10.;
            p.pill([x + 2., y + 5., w, h], 9., hex(0x1a0d05, 0.45 * a));
            p.pill([x, y, w, h], 9., hex(0x241611, 0.97 * a));
            p.frame([x + 4., y + 4., w - 8., h - 8.], 6., 1.2, hex(0xc79a4c, 0.8 * a));
            p.word(&c.title, x + w / 2., y + 26., 19., Weight::Bold, hex(CREAM, a));
            for (i, line) in c.body.lines().enumerate() {
                p.word(line, x + w / 2., y + 51. + 20. * i as f32, 14.5, Weight::Regular, hex(CREAM, 0.88 * a));
            }
            return;
        }
        if self.grab.is_none() && self.rest > 0.45 {
            let (mx, my) = self.mouse;
            let line = match self.hover {
                Spot::Knob(k) => ["Quieter than this is ignored and silenced. Take it to OFF to hear everything.", "Turn up if soft notes are missed, down if noise turns into notes.", "How closely exported slides follow a bend or vibrato.", "Snaps exported notes to the grid. The tape keeps your own timing.", "How your guitar is tuned, so notes land on the right string.", "Volume of the guitar passing through. Does not change tracking."][k],
                Spot::Raw => "For a clean guitar straight from the interface",
                Spot::Amp => "For a guitar that already has amp or drive on it",
                Spot::Record => "Writes what you play on the paper below",
                Spot::Live => "Sends notes to other plugins as you play",
                Spot::Export => "Click to send the take to FL's piano roll, or drag this on to FL",
                Spot::Clear => "Wipes the take",
                Spot::Lamp => "Lit while your guitar is louder than the noise gate",
                _ => return,
            };
            p.tip(line, mx, if my < 300. { 286. } else { my - 26. });
        }
    }
}
pub fn height(w: u32) -> u32 {
    (w as f32 * TALL / WIDE).round() as u32
}
pub fn count(n: usize) -> String {
    format!("{n} note{}", if n == 1 { "" } else { "s" })
}
const UPDATE: [f32; 4] = [1392., 24., 150., 40.];
fn card_area() -> [f32; 4] {
    [ROLL[0] + 85., ROLL[1] + 44., ROLL[2] - 170., 104.]
}
/// Away from the nearest note, in cents.
fn cents(s: StringNow) -> f32 {
    let p = s.pitch as f32 + s.bend;
    (p - p.round()) * 100.
}
fn settle(i: usize, v: f64) -> f64 {
    let v = v.clamp(0., 1.);
    if PARAMS[i].steps > 0 { params::step(i, v) as f64 / PARAMS[i].steps as f64 } else { v }
}

/// One string as a round wire: wound or plain, straight, bent or blurred by its own swing.
fn draw_string(out: &mut Pixmap, s: f32, k: usize, m: &Moving, shadow: bool) {
    const WIRE: [f32; 6] = [4.3, 3.6, 2.9, 2.0, 1.7, 1.45];
    const TURN: [f32; 6] = [2.5, 2.1, 1.8, 0., 0., 0.];
    let (w, h) = (out.width() as i32, out.height() as i32);
    let px = out.data_mut();
    let r = WIRE[k] / 2. * s;
    let end = post(k).0;
    let (fx, bent) = if m.fret > 0 { (finger_x(m.fret), push(k, m.bend) * m.shown.min(1.)) } else { (NUT, 0.) };
    let saddle = NUT - LENGTH;
    let swing = m.level.max(m.flash * 0.6) * (2.6 - 0.22 * k as f32) * (if m.fret < 0 { m.shown } else { 1. });
    for xi in (NECK_LEFT * s).ceil() as i32..((end * s) as i32).min(w) {
        let x = (xi as f32 + 0.5) / s;
        let lean = if x >= fx { (1. - (x - fx) / (NUT - fx).max(1.)).max(0.) } else { (x - saddle) / (fx - saddle) };
        let mut y = string_y(k, x) + bent * lean;
        let wide = if x < fx { swing * (PI * (fx - x) / (fx - saddle)).sin().max(0.) } else { 0. };
        let a = (wide * s).max(0.0);
        // The wire stands higher off the wood towards the body, so its shadow falls further away.
        let mut blur = 0.;
        let mut r = r;
        if shadow {
            let lift = if x < NUT { 3.2 + (NUT - x) / 1150. * 5. } else { 7. };
            // Pressed down at the finger.
            let lift = if m.fret > 0 { lift * (0.45 + 0.55 * ((x - fx).abs() / 160.).min(1.)) } else { lift };
            y += lift;
            blur = 0.5 * lift * s * 0.42;
            r *= 1.05;
        }
        let y = y * s;
        let reach = a + r + 1. + blur;
        // Out of the light under the lip of the frame.
        let dim = 0.35 + 0.65 * ((x - NECK_LEFT) / 26.).clamp(0., 1.);
        let light = 0.86 + 0.16 * (-((x - 520.) / 420.).powi(2)).exp();
        for yi in (y - reach).floor() as i32..=(y + reach).ceil() as i32 {
            if yi < 0 || yi >= h {
                continue;
            }
            let d = yi as f32 + 0.5 - y;
            let cover = if a > 0.45 {
                // Share of the time the wire spends over this pixel.
                let f = |u: f32| (u / a).clamp(-1., 1.).asin() / PI;
                f(d + r + 0.3) - f(d - r - 0.3)
            } else {
                ((r + blur + 0.5 - d.abs()) / (1. + blur * 1.6)).clamp(0., 1.)
            };
            if cover <= 0.004 {
                continue;
            }
            let at = (yi * w + xi) as usize * 4;
            if shadow {
                let keep = 1. - cover.min(1.) * 0.46;
                for c in &mut px[at..at + 3] {
                    *c = (*c as f32 * keep) as u8;
                }
                continue;
            }
            let t = (d / (r + 0.35)).clamp(-1., 1.);
            // Lit from above: bright line high on the wire, dark belly.
            let round = 0.30 + 0.52 * (1. - (t + 0.35).powi(2)).max(0.) + 0.75 * (-((t + 0.38) * 3.4).powi(2)).exp();
            let mut v = round * light * dim;
            let tint = if TURN[k] > 0. {
                let wave = (std::f32::consts::TAU * (x + d / s * 0.35) / TURN[k]).cos();
                let clear = ((TURN[k] * s - 1.5) / 1.4).clamp(0., 1.);
                v *= 0.88 + 0.24 * wave * clear;
                [0.93, 0.86, 0.75]
            } else {
                [0.90, 0.89, 0.87]
            };
            let glow = m.flash * 0.25;
            for (c, t) in px[at..at + 3].iter_mut().zip(tint) {
                let to = ((v + glow) * t * 255.).min(255.);
                *c = (*c as f32 + (to - *c as f32) * cover.min(1.)) as u8;
            }
        }
    }
}

/// Drawing in panel units.
struct Pen<'a> {
    out: &'a mut Pixmap,
    s: f32,
    text: &'a mut TextRenderer,
}
impl Pen<'_> {
    fn fit(&self) -> Transform {
        Transform::from_scale(self.s, self.s)
    }
    fn paint(c: Color) -> Paint<'static> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(c);
        p
    }
    fn dot(&mut self, x: f32, y: f32, r: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, r.max(0.1)) {
            self.out.fill_path(&path, &Self::paint(c), FillRule::Winding, self.fit(), None);
        }
    }
    fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.out.stroke_path(&path, &Self::paint(c), &Stroke { width: w, ..Default::default() }, self.fit(), None);
        }
    }
    fn arc(&mut self, x: f32, y: f32, r: f32, from: f32, to: f32, w: f32, c: Color) {
        let pts: Vec<_> = (0..=10).map(|i| (from + (to - from) * i as f32 / 10.).to_radians()).map(|a| (x + r * a.cos(), y + r * a.sin())).collect();
        self.line(&pts, w, c, LineCap::Round);
    }
    fn glow(&mut self, x: f32, y: f32, r: f32, c: Color) {
        let mut clear = c;
        clear.set_alpha(0.);
        let mut mid = c;
        mid.set_alpha(c.alpha() * 0.35);
        let Some(shader) = RadialGradient::new(Point::from_xy(x, y), Point::from_xy(x, y), r, vec![GradientStop::new(0., c), GradientStop::new(0.5, mid), GradientStop::new(1., clear)], SpreadMode::Pad, Transform::identity()) else { return };
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.out.fill_path(&path, &Paint { shader, anti_alias: true, blend_mode: BlendMode::Screen, ..Default::default() }, FillRule::Winding, self.fit(), None);
        }
    }
    fn line(&mut self, pts: &[(f32, f32)], w: f32, c: Color, cap: LineCap) {
        let mut b = PathBuilder::new();
        for (i, p) in pts.iter().enumerate() {
            if i == 0 { b.move_to(p.0, p.1) } else { b.line_to(p.0, p.1) }
        }
        if let Some(path) = b.finish() {
            self.out.stroke_path(&path, &Self::paint(c), &Stroke { width: w, line_cap: cap, line_join: LineJoin::Round, ..Default::default() }, self.fit(), None);
        }
    }
    fn pill(&mut self, a: [f32; 4], r: f32, c: Color) {
        let s = self.s;
        canvas::fill_rounded_rect(self.out, a[0] * s, a[1] * s, a[2] * s, a[3] * s, r * s, c);
    }
    fn frame(&mut self, a: [f32; 4], r: f32, w: f32, c: Color) {
        let s = self.s;
        canvas::stroke_rounded_rect(self.out, a[0] * s, a[1] * s, a[2] * s, a[3] * s, r * s, w * s, c);
    }
    /// A slanted reflection across a pane.
    fn shine(&mut self, a: [f32; 4]) {
        let [x, y, w, h] = a;
        let mut b = PathBuilder::new();
        b.move_to(x + 6., y + 1.);
        b.line_to(x + w * 0.52, y + 1.);
        b.line_to(x + w * 0.24, y + h - 1.);
        b.line_to(x + 1., y + h - 1.);
        b.line_to(x + 1., y + 6.);
        b.close();
        let Some(path) = b.finish() else { return };
        let Some(shader) = LinearGradient::new(Point::from_xy(x, y), Point::from_xy(x + w * 0.4, y + h), vec![GradientStop::new(0., hex(0xffffff, 0.20)), GradientStop::new(1., hex(0xffffff, 0.03))], SpreadMode::Pad, Transform::identity()) else { return };
        self.out.fill_path(&path, &Paint { shader, anti_alias: true, ..Default::default() }, FillRule::Winding, self.fit(), None);
    }
    /// Text is never smaller than can be read, however small the window.
    fn size(&self, size: f32) -> f32 {
        (size * self.s).max(8.5)
    }
    fn wide(&self, t: &str, size: f32, w: Weight) -> f32 {
        self.text.measure(t, self.size(size), w) / self.s
    }
    fn left(&mut self, t: &str, x: f32, middle: f32, size: f32, w: Weight, c: Color) {
        let size = self.size(size);
        let top = self.text.top_for_middle(middle * self.s, size, w);
        self.text.draw(self.out, t, x * self.s, top, size, w, c, f32::INFINITY, Align::Left);
    }
    /// Centred both ways.
    fn word(&mut self, t: &str, cx: f32, middle: f32, size: f32, w: Weight, c: Color) {
        self.left(t, cx - self.wide(t, size, w) / 2., middle, size, w, c);
    }
    fn tip(&mut self, t: &str, x: f32, y: f32) {
        let w = self.wide(t, 13.5, Weight::Regular) + 22.;
        let x = (x - w / 2.).clamp(8., (WIDE - 8. - w).max(8.));
        self.pill([x + 1., y - 11., w, 27.], 6., hex(0x1a0d05, 0.4));
        self.pill([x, y - 13.5, w, 27.], 6., hex(0x241611, 0.97));
        self.word(t, x + w / 2., y - 0.2, 13.5, Weight::Regular, hex(CREAM, 1.));
    }
}
