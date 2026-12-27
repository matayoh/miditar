//! Everything the host can automate. Values are kept normalized, 0 to 1.
use crate::music::TUNING_NAMES;

pub const GATE: usize = 0;
pub const SENSE: usize = 1;
pub const BEND: usize = 2;
pub const QUANTIZE: usize = 3;
pub const TUNING: usize = 4;
pub const MASTER: usize = 5;
pub const RECORD: usize = 6;
pub const LIVE: usize = 7;
pub const INPUT: usize = 8;
pub const POSITION: usize = 9;
pub const COUNT: usize = 10;

pub struct Param {
    pub id: u32,
    pub name: &'static str,
    pub units: &'static str,
    pub steps: i32,
    pub default: f64,
}
const fn param(id: u32, name: &'static str, units: &'static str, steps: i32, default: f64) -> Param {
    Param { id, name, units, steps, default }
}
/// Ids are saved in FL projects. Never renumber them.
pub const PARAMS: [Param; COUNT] = [
    param(0x4d540001, "Noise Gate", "dB", 0, 0.3),
    param(0x4d540002, "Sensitivity", "%", 0, 0.5),
    param(0x4d540003, "Bend Detail", "%", 0, 0.5),
    param(0x4d540004, "Quantize", "", 4, 0.0),
    param(0x4d540005, "Tuning", "", 11, 0.0),
    param(0x4d540006, "Master", "dB", 0, 0.75),
    param(0x4d540007, "Record", "", 1, 1.0),
    param(0x4d540008, "Live MIDI", "", 1, 1.0),
    param(0x4d540009, "Input", "", 1, 0.0),
    param(0x4d54000a, "Hand Position", "", 22, 0.0),
];
pub const GRIDS: [&str; 5] = ["Off", "1/4", "1/8", "1/16", "1/32"];

pub fn index(id: u32) -> Option<usize> {
    PARAMS.iter().position(|p| p.id == id)
}
pub fn step(i: usize, v: f64) -> i32 {
    (v.clamp(0., 1.) * PARAMS[i].steps as f64).round() as i32
}
/// Noise gate threshold in dB. None when the gate is off.
pub fn gate_db(v: f64) -> Option<f32> {
    (v > 0.005).then(|| (-80. + 60. * v) as f32)
}
pub fn master_gain(v: f64) -> f32 {
    (v / 0.75).powi(2) as f32
}
/// Level the tracker needs before it believes a note.
pub fn sense_db(v: f64) -> f32 {
    (-43. + (0.5 - v) * 34.) as f32
}
/// Beats between grid lines, 0 when quantize is off.
pub fn grid(v: f64) -> f64 {
    match step(QUANTIZE, v) {
        0 => 0.,
        n => 2f64.powi(1 - n),
    }
}
pub fn text(i: usize, v: f64) -> String {
    match i {
        GATE => gate_db(v).map_or("Off".into(), |d| format!("{d:.0} dB")),
        MASTER if v < 0.004 => "-inf dB".into(),
        MASTER => format!("{:+.1} dB", 20. * master_gain(v).log10()),
        SENSE | BEND => format!("{:.0} %", v * 100.),
        QUANTIZE => GRIDS[step(i, v) as usize].into(),
        TUNING => TUNING_NAMES[step(i, v) as usize].into(),
        INPUT => ["Raw", "Amp"][step(i, v) as usize].into(),
        POSITION if step(i, v) == 0 => "Auto".into(),
        POSITION => format!("Fret {}", step(i, v)),
        _ => ["Off", "On"][step(i, v) as usize].into(),
    }
}
/// Reads back what `text` wrote, for hosts that let a value be typed.
pub fn parse(i: usize, s: &str) -> Option<f64> {
    let s = s.trim();
    let n = PARAMS[i].steps;
    if n > 0 {
        return (0..=n).map(|k| k as f64 / n as f64).find(|&v| text(i, v).eq_ignore_ascii_case(s));
    }
    if s.eq_ignore_ascii_case("off") || s.starts_with("-inf") {
        return Some(0.);
    }
    let x: f64 = s.trim_end_matches(|c: char| !c.is_ascii_digit()).trim().parse().ok()?;
    let v = match i {
        GATE => (x + 80.) / 60.,
        MASTER => 0.75 * 10f64.powf(x / 40.),
        _ => x / 100.,
    };
    v.is_finite().then(|| v.clamp(0., 1.))
}

#[test]
fn text_reads_back() {
    for i in 0..COUNT {
        for k in 0..=20 {
            let v = if PARAMS[i].steps > 0 { step(i, k as f64 / 20.) as f64 / PARAMS[i].steps as f64 } else { k as f64 / 20. };
            let back = parse(i, &text(i, v)).unwrap();
            assert!((back - v).abs() < 0.02, "{} {v} {} {back}", PARAMS[i].name, text(i, v));
        }
    }
    assert!((master_gain(PARAMS[MASTER].default) - 1.).abs() < 1e-6);
}
