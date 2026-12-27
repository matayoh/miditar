//! Gets a take into FL Studio's piano roll: as a script FL runs in place, as an FL score, and as a MIDI file.
use crate::{
    music::{FRETS, TUNINGS},
    params,
    take::{Note, Take},
};
use std::path::{Path, PathBuf};

const PPQ: i32 = 96;
#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub grid: f64,
    /// How closely slides follow a bend, 0 to 100. 0 leaves bends out.
    pub detail: i32,
    pub tuning: usize,
}
impl Options {
    pub fn from(knobs: &[f64; params::COUNT]) -> Self {
        Self {
            grid: params::grid(knobs[params::QUANTIZE]),
            detail: (knobs[params::BEND] * 100.).round() as i32,
            tuning: params::step(params::TUNING, knobs[params::TUNING]) as usize,
        }
    }
}
/// One line of a piano roll. Pitch is in tenths of a semitone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub time: i32,
    pub len: i32,
    pub pitch: i32,
    pub vel: u8,
    pub color: u8,
    pub slide: bool,
    pub group: u16,
}
impl Row {
    pub fn key(&self) -> i32 {
        (self.pitch as f64 * 0.1).round() as i32
    }
}

/// Quantized, in order, and with one note at a time on each string.
pub fn tidy(take: &Take, o: &Options) -> Vec<Note> {
    let mut notes: Vec<Note> = take.notes.iter().copied().filter(|n| n.len > 0. && n.start >= 0.).collect();
    if o.grid > 0. {
        for n in &mut notes {
            let end = n.end();
            n.start = (n.start / o.grid).round() * o.grid;
            n.len = (end - n.start).max(o.grid * 0.5);
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    // What found no place on the neck and sits on a lower note's overtones was never played.
    let ghosts: Vec<bool> = notes.iter().map(|n| n.string > 5 && notes.iter().any(|m| m.string < 6 && matches!(n.pitch as i32 - m.pitch as i32, 12 | 19 | 24 | 28) && m.start < n.end() && n.start < m.end())).collect();
    let mut ghost = ghosts.iter();
    notes.retain(|_| !ghost.next().unwrap());
    // Give other homeless notes a string nobody is using.
    let open = &TUNINGS[o.tuning];
    for i in 0..notes.len() {
        if notes[i].string > 5 {
            let n = notes[i];
            let free = |s: usize| !notes.iter().any(|m| m.string as usize == s && m.start < n.end() && n.start < m.end());
            let found = (0..6).filter(|&s| (0..=FRETS).contains(&(n.pitch as i32 - open[s])) && free(s)).min_by_key(|&s| (n.pitch as i32 - open[s] - 5).abs());
            notes[i].string = found.unwrap_or(6) as u8;
        }
    }
    let mut last = [usize::MAX; 7];
    let mut keep = vec![true; notes.len()];
    for i in 0..notes.len() {
        let s = notes[i].string.min(6) as usize;
        let before = last[s];
        if before != usize::MAX && notes[before].end() > notes[i].start {
            let room = notes[i].start - notes[before].start;
            if room < 1e-6 {
                keep[before] = s == 6;
            } else if s < 6 {
                notes[before].len = room;
            }
        }
        last[s] = i;
    }
    let mut at = 0;
    notes.retain(|_| {
        at += 1;
        keep[at - 1]
    });
    notes
}
/// Drops the points a straight line already explains.
fn simplify(path: &[(i32, f32)], gap: i32, close: f32, keep: &mut [bool]) {
    let end = path.len() - 1;
    let (mut split, mut error) = (0, close);
    for i in 1..end {
        let along = path[i].0 - path[0].0;
        if along < gap || path[end].0 - path[i].0 < gap {
            continue;
        }
        let u = along as f32 / (path[end].0 - path[0].0) as f32;
        let off = (path[i].1 - (path[0].1 + u * (path[end].1 - path[0].1))).abs();
        if off > error {
            (split, error) = (i, off);
        }
    }
    if split != 0 {
        keep[split] = true;
        simplify(&path[..=split], gap, close, &mut keep[..=split]);
        simplify(&path[split..], gap, close, &mut keep[split..]);
    }
}
/// Bends become FL slide notes. Each string has its own colour, so a bend moves its own note and no other.
pub fn rows(take: &Take, o: &Options) -> Vec<Row> {
    let mut out = Vec::new();
    let per_sec = PPQ as f64 * take.bpm / 60.;
    let fine = o.detail.clamp(0, 100) as f32 * 0.01;
    for (i, n) in tidy(take, o).iter().enumerate() {
        let time = (n.start * PPQ as f64).round() as i32;
        let len = ((n.len * PPQ as f64).round() as i32).max(1);
        let root = n.pitch as i32 * 10;
        let row = Row { time, len, pitch: root, vel: n.vel, color: n.string.min(15), slide: false, group: i as u16 + 1 };
        let gap = ((per_sec * (0.075 - 0.05 * fine as f64)).round() as i32).max(2);
        let mut path: Vec<(i32, f32)> = Vec::new();
        for k in 0..n.count() {
            let tick = (k as f64 * n.interval() * per_sec).round() as i32;
            if tick >= len {
                break;
            }
            if path.last().is_none_or(|p| p.0 < tick) {
                path.push((tick, n.at(tick as f64 / per_sec)));
            }
        }
        let (low, high) = path.iter().fold((0f32, 0f32), |m, p| (m.0.min(p.1), m.1.max(p.1)));
        if fine == 0. || path.len() < 3 || high - low < 0.42 - 0.28 * fine || len <= gap {
            out.push(row);
            continue;
        }
        let mut keep = vec![false; path.len()];
        keep[0] = true;
        *keep.last_mut().unwrap() = true;
        simplify(&path, gap, 0.2 - 0.14 * fine, &mut keep);
        let snap = |v: f32| if v.abs() < 0.12 { root } else { root + (v * 10.).round() as i32 };
        let mut last = snap(path[0].1);
        out.push(Row { pitch: last, group: i as u16 + 1, ..row });
        let mut from = path[0].0.max(1);
        for (p, _) in path.iter().zip(&keep).skip(1).filter(|(_, k)| **k) {
            let to = snap(p.1);
            if to != last && p.0 > from {
                out.push(Row { time: time + from, len: p.0 - from, pitch: to, slide: true, ..row });
                last = to;
            }
            from = p.0.max(1);
        }
    }
    out.sort_by_key(|r| (r.time, r.slide));
    out
}

/// FL Studio score file (.fsc).
pub fn score(rows: &[Row]) -> Vec<u8> {
    let mut d = b"FLhd\x06\0\0\0\x10\0\x01\0\x60\0FLdt\0\0\0\0\xc7\x0711.5.0\0\x1c\x03\x41\0\0\xe0".to_vec();
    let mut size = rows.len() * 24;
    while size >= 128 {
        d.push(size as u8 & 127 | 128);
        size >>= 7;
    }
    d.push(size as u8);
    for r in rows {
        let key = r.key();
        let mut b = [0u8; 24];
        b[..4].copy_from_slice(&r.time.to_le_bytes());
        b[4] = if r.slide { 8 } else { 0 };
        b[5] = 0x40;
        b[8..12].copy_from_slice(&r.len.to_le_bytes());
        b[12] = key as u8;
        b[14..16].copy_from_slice(&r.group.to_le_bytes());
        b[16..].copy_from_slice(&[(120 + r.pitch - 10 * key) as u8, 0, 64, r.color, 64, r.vel, 128, 128]);
        d.extend(b);
    }
    let body = (d.len() - 22) as u32;
    d[18..22].copy_from_slice(&body.to_le_bytes());
    d
}
/// A piano roll script with the take inside. FL runs it with Tools > Scripting, or Ctrl+Alt+Y once it was used.
pub fn script(rows: &[Row]) -> String {
    use std::fmt::Write;
    let mut s = String::from(
        "# Written by Miditar's EXPORT button. It is replaced every time.\nimport flpianoroll as flp\n\nPPQ = 96\n# time, length, note, fine pitch, velocity, colour, slide, group\nNOTES = [\n",
    );
    for r in rows {
        let key = r.key();
        let _ = writeln!(s, "({},{},{},{},{},{},{},{}),", r.time, r.len, key, r.pitch - key * 10, r.vel, r.color, r.slide as i32, r.group);
    }
    s.push_str(
        "]\n
scale = flp.score.PPQ / PPQ
start = 0
picked = flp.score.getTimelineSelection()
if picked and picked[1] > 0:
    start = picked[0]
groups = {}
for time, length, number, fine, velocity, color, slide, group in NOTES:
    note = flp.Note()
    note.number = number
    note.time = int(round(start + time * scale))
    note.length = max(1, int(round(length * scale)))
    note.pitchofs = fine
    note.velocity = velocity / 127.0
    note.color = color
    note.slide = bool(slide)
    flp.score.addNote(note)
",
    );
    s = s.replace("groups = {}\n", "");
    s
}
/// Standard MIDI file, a track and a channel for each string, bends as pitch wheel over two octaves.
pub fn midi(take: &Take, o: &Options) -> Vec<u8> {
    const TICKS: f64 = 480.;
    const RANGE: f32 = 12.;
    let notes = tidy(take, o);
    let chunk = |events: &mut Vec<(u32, u8, Vec<u8>)>| {
        events.sort_by_key(|e| (e.0, e.1));
        let mut body = Vec::new();
        let mut last = 0;
        for (t, _, bytes) in events.iter() {
            let mut gap = t - last;
            last = *t;
            let mut var = vec![gap as u8 & 127];
            while gap >= 128 {
                gap >>= 7;
                var.push(gap as u8 & 127 | 128);
            }
            body.extend(var.iter().rev());
            body.extend(bytes);
        }
        body.extend([0, 0xff, 0x2f, 0]);
        let mut d = b"MTrk".to_vec();
        d.extend((body.len() as u32).to_be_bytes());
        d.extend(body);
        d
    };
    let named = |s: &str| [&[0xff, 3, s.len() as u8], s.as_bytes()].concat();
    let us = ((60e6 / take.bpm) as u32).min(0xff_ffff).to_be_bytes();
    let mut tracks = vec![chunk(&mut vec![(0, 0, named("Miditar")), (0, 0, vec![0xff, 0x51, 3, us[1], us[2], us[3]])])];
    for s in 0..7u8 {
        if !notes.iter().any(|n| n.string == s) {
            continue;
        }
        let wheel = |v: f32| {
            let x = ((v / RANGE).clamp(-1., 1.) * 8192. + 8192.).round().min(16383.) as u16;
            vec![0xe0 | s, x as u8 & 127, (x >> 7) as u8]
        };
        let title = if s < 6 { format!("String {}", 6 - s) } else { "Extra".into() };
        let mut ev = vec![(0, 0, named(&title))];
        for (c, v) in [(101, 0), (100, 0), (6, RANGE as u8), (38, 0)] {
            ev.push((0, 0, vec![0xb0 | s, c, v]));
        }
        let mut bent = false;
        for n in notes.iter().filter(|n| n.string == s) {
            let on = (n.start * TICKS).round() as u32;
            let off = ((n.end() * TICKS).round() as u32).max(on + 1);
            ev.push((off, 1, vec![0x80 | s, n.pitch, 0]));
            let curve = o.detail > 0 && n.peak().abs() > 0.12;
            if curve || bent {
                ev.push((on, 2, wheel(if curve { n.at(0.) } else { 0. })));
            }
            ev.push((on, 3, vec![0x90 | s, n.pitch, n.vel]));
            if curve {
                let mut last = n.at(0.);
                for k in 1..n.count() {
                    let sec = k as f64 * n.interval();
                    let t = on + (sec * take.bpm / 60. * TICKS).round() as u32;
                    let v = n.at(sec);
                    if t >= off {
                        break;
                    }
                    if (v - last).abs() > 0.02 {
                        ev.push((t, 2, wheel(v)));
                        last = v;
                    }
                }
            }
            bent = curve;
        }
        tracks.push(chunk(&mut ev));
    }
    let mut d = b"MThd\0\0\0\x06\0\x01".to_vec();
    d.extend((tracks.len() as u16).to_be_bytes());
    d.extend((TICKS as u16).to_be_bytes());
    d.extend(tracks.concat());
    d
}

pub const SCRIPT_NAME: &str = "Miditar - last take.pyscript";
#[derive(Clone, Debug, Default)]
pub struct Exported {
    pub midi: PathBuf,
    pub score: PathBuf,
    /// Set when FL Studio's script folder was found and written.
    pub script: Option<PathBuf>,
    pub notes: usize,
}
fn documents() -> Option<PathBuf> {
    use windows::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath, KNOWN_FOLDER_FLAG};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}
/// FL Studio's user folder. It may have been moved to another drive, so ask the registry first.
pub fn fl_folder() -> Option<PathBuf> {
    use windows::{core::w, Win32::System::Registry::*};
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    let found = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Image-Line\\Shared\\Paths"), w!("Shared data"), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) };
    let told = found.is_ok().then(|| PathBuf::from(String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)])));
    [told, documents().map(|d| d.join("Image-Line"))].into_iter().flatten().map(|p| p.join("FL Studio")).find(|p| p.join("Settings").is_dir())
}
/// Writes the take everywhere FL can pick it up from. `scripts` is FL's script folder when there is one.
pub fn write(take: &Take, o: &Options, folder: &Path, scripts: Option<&Path>, name: &str) -> std::io::Result<Exported> {
    let rows = rows(take, o);
    std::fs::create_dir_all(folder)?;
    let mut done = Exported { midi: folder.join(format!("{name}.mid")), score: folder.join(format!("{name}.fsc")), script: None, notes: rows.iter().filter(|r| !r.slide).count() };
    std::fs::write(&done.midi, midi(take, o))?;
    std::fs::write(&done.score, score(&rows))?;
    if let Some(dir) = scripts {
        let at = dir.join(SCRIPT_NAME);
        done.script = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&at, script(&rows))).ok().map(|_| at);
    }
    Ok(done)
}
/// The EXPORT button.
pub fn export(take: &Take, o: &Options) -> std::io::Result<Exported> {
    let folder = documents().ok_or(std::io::ErrorKind::NotFound)?.join("Miditar");
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name = format!("Take {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let scripts = fl_folder().map(|f| f.join("Settings").join("Piano roll scripts"));
    write(take, o, &folder, scripts.as_deref(), &name)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options() -> Options {
        Options { grid: 0., detail: 50, tuning: 0 }
    }
    fn take() -> Take {
        let mut bent = Note::new(1., 67, 100);
        bent.len = 2.;
        bent.string = 3;
        for i in 0..45 {
            bent.push(i as f64 * 0.02, (i as f32 / 15.).min(1.) * 2.);
        }
        let mut plain = Note::new(0.02, 40, 80);
        plain.len = 1.;
        plain.string = 0;
        Take { notes: vec![bent, plain], bpm: 120. }
    }
    #[test]
    fn a_bend_becomes_a_slide() {
        let r = rows(&take(), &options());
        assert_eq!((r[0].time, r[0].pitch, r[0].color, r[0].slide), (2, 400, 0, false));
        assert_eq!((r[1].time, r[1].pitch, r[1].color, r[1].slide), (96, 670, 3, false));
        let slides: Vec<_> = r.iter().filter(|r| r.slide).collect();
        assert!(!slides.is_empty() && slides.iter().all(|s| s.color == 3));
        assert_eq!(slides.last().unwrap().pitch, 690, "ends a whole step up");
        let flat = rows(&take(), &Options { detail: 0, ..options() });
        assert_eq!(flat.len(), 2);
        let f = score(&flat);
        assert_eq!((f.len(), f[50 - 24 + 24], u32::from_le_bytes(f[18..22].try_into().unwrap()) as usize), (38 + 48, 40, f.len() - 22));
    }
    #[test]
    fn quantize_and_one_note_per_string() {
        let mut t = take();
        let mut late = Note::new(1.97, 69, 90);
        late.string = 3;
        late.len = 0.5;
        t.notes.push(late);
        let n = tidy(&t, &Options { grid: 0.25, ..options() });
        assert_eq!(n.iter().map(|n| n.start).collect::<Vec<_>>(), [0., 1., 2.]);
        assert_eq!(n[1].len, 1., "cut short where the next note on that string starts");
    }
    #[test]
    fn midi_file_is_sound() {
        let d = midi(&take(), &options());
        assert_eq!(&d[..14], b"MThd\0\0\0\x06\0\x01\0\x03\x01\xe0");
        let (mut at, mut tracks, mut wheels) = (14, 0, 0);
        while at < d.len() {
            assert_eq!(&d[at..at + 4], b"MTrk");
            let len = u32::from_be_bytes(d[at + 4..at + 8].try_into().unwrap()) as usize;
            let body = &d[at + 8..at + 8 + len];
            assert!(body.ends_with(&[0xff, 0x2f, 0]));
            wheels += body.iter().filter(|&&b| b == 0xe3).count();
            at += 8 + len;
            tracks += 1;
        }
        assert_eq!((at, tracks), (d.len(), 3));
        assert!(wheels > 10);
    }
    #[test]
    fn script_holds_every_row() {
        let r = rows(&take(), &options());
        let s = script(&r);
        assert_eq!(s.lines().filter(|l| l.starts_with('(')).count(), r.len());
        assert!(s.contains("(96,192,67,0,100,3,0,2),"));
        assert!(!s.contains('\t'));
    }
}
