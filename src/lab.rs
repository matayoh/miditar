//! `miditar-lab check` plays the made-up guitar and reports how well it was read.
//! `miditar-lab track <wav> [out folder]` reads a recording. `miditar-lab shot <out.png> <state> [width]` draws the panel.
use miditar::{
    engine::{Engine, Shared, Transport, Vibrato},
    export, music, params, synth,
    take::Take,
};

struct Heard {
    take: Take,
    /// Seconds, sounding frets, vibrato by string, once per block.
    seen: Vec<(f64, [i32; 6], [Vibrato; 6])>,
    realtime: f64,
}
fn listen(x: &[f32], rate: f64, knobs: &[(usize, f64)]) -> Heard {
    let shared = Shared::default();
    let mut e = Engine::new(rate);
    for &(i, v) in knobs {
        shared.set(i, v);
        e.set(i, v);
    }
    let mut seen = Vec::new();
    let started = std::time::Instant::now();
    e.sync(&shared);
    for (b, block) in x.chunks(256).enumerate() {
        // Rolling from the first sample, so take time is recording time. 120 bpm: a beat is half a second.
        let at = b as f64 * 256. / rate;
        e.transport(Transport { playing: true, tempo: 120., beat: Some(at * 2.), bar: 4. }, block.len());
        for &v in block {
            e.sample(v, v, |_| ());
        }
        e.sync(&shared);
        let now = shared.board().now;
        seen.push((at, now.strings.map(|s| s.fret), now.strings.map(|s| s.vibrato)));
    }
    let realtime = x.len() as f64 / rate / started.elapsed().as_secs_f64();
    let take = shared.board().take.clone();
    Heard { take, seen, realtime }
}
fn knobs() -> Vec<(usize, f64)> {
    std::env::var("KNOBS").unwrap_or_default().split(',').filter_map(|s| { let (i, v) = s.split_once('=')?; Some((i.parse().ok()?, v.parse().ok()?)) }).collect()
}
fn check() -> bool {
    let rate = 48000.;
    let mut fine = true;
    println!("{:<10} {:>6} {:>7} {:>7} {:>8} {:>8} {:>9}", "piece", "notes", "found", "extra", "string", "onset", "speed");
    let results: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = synth::pieces().into_iter().map(|p| s.spawn(move || { let x = synth::render(&p.plucks, 0, rate, p.seconds); let h = listen(&x, rate, &knobs()); (p, h) })).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (piece, h) in &results {
        let mut used = vec![false; h.take.notes.len()];
        let (mut found, mut right, mut off) = (0, 0, 0f64);
        let mut lines = Vec::new();
        for p in &piece.plucks {
            let near = |n: &miditar::take::Note| (n.start / 2. - p.at).abs();
            let hit = (0..used.len()).filter(|&i| !used[i] && h.take.notes[i].pitch as i32 == p.pitch(0) && near(&h.take.notes[i]) < 0.12).min_by(|&a, &b| near(&h.take.notes[a]).total_cmp(&near(&h.take.notes[b])));
            let Some(i) = hit else {
                lines.push(format!("  missed {} (string {}, fret {}) at {:.2}", music::name(p.pitch(0)), 6 - p.string, p.fret, p.at));
                continue;
            };
            used[i] = true;
            found += 1;
            let n = &h.take.notes[i];
            right += (n.string as usize == p.string) as i32;
            off += n.start / 2. - p.at;
            match p.how {
                synth::Move::Bend(to, _, b) => {
                    let end = n.at(b as f64 + 0.25);
                    let err = (0..60).map(|k| k as f32 * 0.02).filter(|t| (*t as f64) < p.len - 0.15).map(|t| (n.at(t as f64) - p.bend(t)).abs()).fold(0f32, f32::max);
                    lines.push(format!("  bend {} +{to}: read {end:+.2} at the top, worst gap {err:.2}", music::name(p.pitch(0))));
                    fine &= (end - to).abs() < 0.12;
                }
                synth::Move::Vibrato(hz, depth) => {
                    let v = h.seen.iter().filter(|s| s.0 > p.at + 1. && s.0 < p.at + p.len - 0.1).filter_map(|s| s.2.iter().find(|v| v.hz > 0.)).collect::<Vec<_>>();
                    let k = v.len().max(1) as f32;
                    let (a, b) = (v.iter().map(|v| v.hz).sum::<f32>() / k, v.iter().map(|v| v.depth).sum::<f32>() / k);
                    lines.push(format!("  vibrato {} {hz} Hz {:.0} cents: read {a:.1} Hz {:.0} cents", music::name(p.pitch(0)), depth * 100., b * 100.));
                    fine &= (a - hz).abs() < 0.8;
                }
                _ => {}
            }
        }
        let total = piece.plucks.len();
        let extra: Vec<_> = (0..used.len()).filter(|&i| !used[i]).collect();
        for &i in &extra {
            let n = &h.take.notes[i];
            lines.push(format!("  extra {} at {:.2} for {:.2}", music::name(n.pitch as i32), n.start / 2., n.len / 2.));
        }
        println!("{:<10} {total:>6} {:>6.0}% {:>7} {:>7.0}% {:>5.0} ms {:>8.0}x", piece.name, 100. * found as f64 / total as f64, extra.len(), 100. * right as f64 / found.max(1) as f64, 1000. * off / found.max(1) as f64, h.realtime);
        if piece.name == "chords" {
            for (i, (name, frets)) in synth::SHAPES.iter().enumerate() {
                let at = 0.3 + i as f64 * 1.5 + 0.7;
                let seen = h.seen.iter().find(|s| s.0 >= at).unwrap().1;
                let pitches: Vec<i32> = (0..6).filter(|&s| seen[s] >= 0).map(|s| music::TUNINGS[0][s] + seen[s]).collect();
                println!("  {name:<4} played {frets:?} shown {seen:?} {} {}", music::chord(&pitches).unwrap_or("?".into()), if seen == *frets { "" } else { "<" });
            }
        }
        for l in lines {
            println!("{l}");
        }
        fine &= found * 10 >= total * 8;
    }
    fine
}
fn read(path: &str) -> (Vec<f32>, f64) {
    let mut r = hound::WavReader::open(path).expect("a wav file");
    let spec = r.spec();
    let all: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().map(|v| v.unwrap()).collect(),
        _ => r.samples::<i32>().map(|v| v.unwrap() as f32 / 2f32.powi(spec.bits_per_sample as i32 - 1)).collect(),
    };
    (all.chunks(spec.channels as usize).map(|c| c.iter().sum::<f32>() / c.len() as f32).collect(), spec.sample_rate as f64)
}
/// Puts the panel in a made-up situation and saves what it looks like.
fn shot(path: &str, state: &str, w: u32) {
    use miditar::{engine::{Now, StringNow}, panel::*, take::Note};
    let shared = std::sync::Arc::new(Shared::default());
    let mut now = Now { tempo: 120., ..Default::default() };
    let play = |now: &mut Now, frets: [i32; 6]| {
        now.gate_open = true;
        now.meter = 0.35;
        for (i, f) in frets.into_iter().enumerate() {
            if f >= 0 {
                now.strings[i] = StringNow { fret: f, pitch: music::TUNINGS[0][i] + f, vel: 100, level: 0.5, pick: 1, ..Default::default() };
            }
        }
    };
    let mut take = Take { notes: vec![], bpm: 120. };
    if state != "idle" {
        for (i, (at, len, s, f, bend)) in [(0., 0.5, 5, 5, 0.), (0.5, 0.5, 5, 8, 0.), (1., 1.6, 4, 8, 2.), (2.75, 0.25, 4, 5, 0.), (3., 0.5, 3, 7, 0.), (3.5, 0.5, 3, 5, 1.), (4., 0.5, 2, 7, 0.), (4.5, 1.5, 2, 5, 0.3), (6., 2., 1, 0, 0.), (6., 2., 2, 2, 0.), (6., 2., 3, 2, 0.), (6., 2., 4, 1, 0.), (6., 2., 5, 0, 0.), (8., 1., 0, 3, 0.), (9., 2., 3, 7, 2.)].into_iter().enumerate() {
            let mut n = Note::new(at, (music::TUNINGS[0][s] + f) as u8, 70 + (i * 13 % 50) as u8);
            n.len = len;
            n.string = s as u8;
            for k in 0..(len * 0.5 / 0.02) as usize {
                let t = k as f64 * 0.02;
                n.push(t, if bend == 0.3 { 0.3 * (t * 36.).sin() as f32 } else { bend * ((t / 0.25).min(1.) as f32).powf(1.5) });
            }
            take.notes.push(n);
        }
        now.beat = 11.;
        now.rolling = true;
    }
    match state {
        "chord" => play(&mut now, [-1, 0, 2, 2, 1, 0]),
        "bend" => {
            play(&mut now, [-1, -1, -1, 7, -1, -1]);
            now.strings[3].bend = 1.97;
        }
        "vibrato" => {
            play(&mut now, [-1, -1, -1, -1, 13, -1]);
            now.strings[4].bend = -0.21;
            now.strings[4].vibrato = Vibrato { hz: 5.6, depth: 0.31 };
        }
        "high" => play(&mut now, [19, 20, 21, 19, 22, 17]),
        _ => {}
    }
    {
        let mut b = shared.board();
        b.now = now;
        b.take = take;
    }
    for (i, v) in knobs() { shared.set(i, v); }
    let mut p = Panel::new(shared.clone(), w);
    let mut acts = vec![];
    let s = w as f32 / 1600.;
    let steps = if state == "bend" { 5 } else { 70 };
    for _ in 0..steps { p.tick(1. / 60.); }
    let mut at = |p: &mut Panel, x: f32, y: f32| { acts.extend(p.hover(x * s, y * s, false)); for _ in 0..40 { p.tick(1. / 60.); } };
    match state {
        "export" => { at(&mut p, 1340., 820.); p.press(1340. * s, 820. * s, false); p.say("15 notes are ready", "In the piano roll press Ctrl+Alt+Y.\nFirst time: Tools > Scripting > Miditar - last take", 12.); for _ in 0..20 { p.tick(1. / 60.); } }
        "pin" => { shared.set(params::POSITION, 5. / 22.); at(&mut p, 640., 480.); }
        "tip" => { p.update = Some("Build 12".into()); at(&mut p, 420., 172.); }
        "note" => at(&mut p, 1090., 745.),
        _ => {}
    }
    let (w, h) = p.size();
    let mut out = tiny_skia::Pixmap::new(w, h).unwrap();
    p.draw(&mut out);
    let t = std::time::Instant::now();
    for _ in 0..30 { p.tick(1. / 60.); p.draw(&mut out); }
    println!("{state} {w}x{h}: {:.1} ms a frame", t.elapsed().as_secs_f64() * 1000. / 30.);
    out.save_png(path).unwrap();
}
/// Opens the real window, plays a recording through the tracker in real time, works the controls and keeps pictures.
fn window(wav: &str, from: f64, secs: f64, out: &str) {
    use miditar::{params::*, plug::Bridge, view};
    use vst3::{ComPtr, Steinberg::{IPlugView, IPlugViewTrait, ViewRect}};
    use windows::{core::w, Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*}};
    let (x, rate) = read(wav);
    let shared = std::sync::Arc::new(Shared::default());
    for (i, v) in knobs() { shared.set(i, v); }
    unsafe {
        let _ = windows::Win32::System::Ole::OleInitialize(None);
        let view: ComPtr<IPlugView> = ComPtr::from_raw(view::create(shared.clone(), std::rc::Rc::new(Bridge::default()))).unwrap();
        let mut r: ViewRect = std::mem::zeroed();
        view.getSize(&mut r);
        // Behind everything else, and it never takes the keyboard.
        let top = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("STATIC"), w!("Miditar lab"), WS_POPUP | WS_CLIPCHILDREN, 40, 40, r.right, r.bottom, None, None, None, None).unwrap();
        let _ = SetWindowPos(top, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        assert_eq!(view.attached(top.0, c"HWND".as_ptr().cast_mut().cast()), 0);
        let child = GetWindow(top, GW_CHILD).unwrap();
        let s = r.right as f32 / 1600.;
        let mouse = |msg: u32, x: f32, y: f32| { SendMessageW(child, msg, None, Some(LPARAM((((y * s) as i32) << 16 | ((x * s) as i32 & 0xffff)) as isize))); };
        let grab = |name: &str| {
            let mut q = RECT::default();
            GetClientRect(child, &mut q).unwrap();
            let dc = GetDC(Some(child));
            let mem = CreateCompatibleDC(Some(dc));
            let bmp = CreateCompatibleBitmap(dc, q.right, q.bottom);
            SelectObject(mem, bmp.into());
            SendMessageW(child, WM_PAINT, None, None);
            let _ = windows::Win32::Storage::Xps::PrintWindow(child, mem, windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(2));
            let mut info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: q.right, biHeight: -q.bottom, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            let mut px = vec![0u8; (q.right * q.bottom * 4) as usize];
            GetDIBits(mem, bmp, 0, q.bottom as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            px.chunks_exact_mut(4).for_each(|p| { p.swap(0, 2); p[3] = 255; });
            tiny_skia::Pixmap::from_vec(px, tiny_skia::IntSize::from_wh(q.right as u32, q.bottom as u32).unwrap()).unwrap().save_png(format!("{out}{name}.png")).unwrap();
            let _ = DeleteDC(mem);
            let _ = DeleteObject(bmp.into());
            ReleaseDC(Some(child), dc);
        };
        let audio = { let shared = shared.clone(); std::thread::spawn(move || {
            let mut e = Engine::new(rate);
            let start = std::time::Instant::now();
            let first = (from * rate) as usize;
            for (b, block) in x[first.min(x.len())..].chunks(512).enumerate() {
                let at = b as f64 * 512. / rate;
                if at > secs { break; }
                std::thread::sleep(std::time::Duration::from_secs_f64((at - start.elapsed().as_secs_f64()).max(0.)));
                for (i, v) in shared.knobs().into_iter().enumerate() { e.set(i, v); }
                e.transport(Transport { playing: true, tempo: 120., beat: Some(at * 2.), bar: 4. }, block.len());
                for &v in block { e.sample(v, v, |_| ()); }
                e.sync(&shared);
            }
        }) };
        let start = std::time::Instant::now();
        let mut step = 0;
        let mut msg = MSG::default();
        let (mut frames, mut busy) = (0u32, 0f64);
        while start.elapsed().as_secs_f64() < secs {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let t = std::time::Instant::now();
                DispatchMessageW(&msg);
                if msg.message == WM_TIMER { frames += 1; busy += t.elapsed().as_secs_f64(); }
            }
            let part = (start.elapsed().as_secs_f64() / secs * 8.) as i32;
            if part > step {
                step = part;
                match step {
                    1..=3 => grab(&format!("{step}")),
                    4 => {
                        // Turn the gate up a third of the way by hand.
                        let was = shared.get(GATE);
                        mouse(WM_MOUSEMOVE, 250., 166.); mouse(WM_LBUTTONDOWN, 250., 166.);
                        for k in 1..=8 { mouse(WM_MOUSEMOVE, 250., 166. - 9.6 * k as f32); }
                        mouse(WM_LBUTTONUP, 250., 90.);
                        println!("gate by drag {was:.2} -> {:.2}", shared.get(GATE));
                        assert!((shared.get(GATE) - was - 0.33).abs() < 0.05);
                        mouse(WM_LBUTTONDBLCLK, 250., 166.); mouse(WM_LBUTTONUP, 250., 166.);
                        assert_eq!(shared.get(GATE), PARAMS[GATE].default);
                    }
                    5 => {
                        for (name, i, x, y) in [("record", RECORD, 1230., 170.), ("live", LIVE, 1335., 170.), ("amp", INPUT, 118., 214.), ("hand", POSITION, 700., 480.)] {
                            let was = shared.get(i);
                            mouse(WM_LBUTTONDOWN, x, y); mouse(WM_LBUTTONUP, x, y);
                            println!("{name} {was:.2} -> {:.2}", shared.get(i));
                            assert_ne!(was, shared.get(i));
                        }
                    }
                    6 => { grab("controls"); let mut q = ViewRect { left: 0, top: 0, right: 900, bottom: 700 }; view.checkSizeConstraint(&mut q); println!("resized to {}x{}", q.right, q.bottom); let _ = SetWindowPos(top, None, 0, 0, q.right, q.bottom, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE); view.onSize(&mut q); }
                    7 => grab("small"),
                    _ => {}
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        println!("{frames} frames in {secs} s, {:.1} ms each", busy * 1000. / frames.max(1) as f64);
        assert_eq!(view.removed(), 0);
        drop(view);
        let _ = DestroyWindow(top);
        audio.join().unwrap();
    }
}
/// Runs an exported script in the Python that comes with FL Studio, with a stand-in for FL's piano roll.
fn python(script: &str) {
    use windows::{core::{s, HSTRING}, Win32::System::LibraryLoader::*};
    let home = r"C:\Program Files\Image-Line\Shared\Python";
    std::env::set_var("PYTHONHOME", home);
    std::env::set_var("PYTHONPATH", format!(r"{home}\python312.zip;{home}\Lib;{home}"));
    std::env::set_var("PYTHONDONTWRITEBYTECODE", "1");
    let stub = r#"
import sys, types
class Note:
    __slots__ = 'number time length group pan velocity release color fcut fres pitchofs slide porta muted selected'.split()
class Score:
    PPQ = 960
    notes = []
    def addNote(self, n):
        assert type(n.number) is int and 0 <= n.number <= 131 and type(n.time) is int and n.time >= 0 and type(n.length) is int
        assert type(n.pitchofs) is int and -120 <= n.pitchofs <= 120 and 0 <= n.velocity <= 1 and 0 <= n.color <= 15
        self.notes.append(n)
    def getTimelineSelection(self): return (3840, 7680)
    def getNextFreeGroupIndex(self): return 1
m = types.ModuleType('flpianoroll'); m.Note = Note; m.score = Score(); m.Utils = object()
sys.modules['flpianoroll'] = m
"#;
    let code = format!("{stub}\nexec(compile(open({script:?}, encoding='utf-8').read(), 'take', 'exec'), {{'__name__': '__main__'}})\nn = m.score.notes\nprint(sys.version.split()[0], len(n), 'notes,', sum(x.slide for x in n), 'slides, first at', min(x.time for x in n), 'last', max(x.time + x.length for x in n), flush=True)\n");
    unsafe {
        let lib = LoadLibraryExW(&HSTRING::from(format!(r"{home}\python312.dll")), None, LOAD_WITH_ALTERED_SEARCH_PATH).expect("FL Studio's Python");
        let init: extern "C" fn() = std::mem::transmute(GetProcAddress(lib, s!("Py_Initialize")).unwrap());
        let run: extern "C" fn(*const i8, *const u8) -> i32 = std::mem::transmute(GetProcAddress(lib, s!("PyRun_SimpleStringFlags")).unwrap());
        init();
        let code = std::ffi::CString::new(code).unwrap();
        assert_eq!(run(code.as_ptr(), std::ptr::null()), 0);
    }
}
fn main() {


    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("check") => {
            if !check() {
                println!("below the bar");
                std::process::exit(1);
            }
        }
        Some("python") => python(&a[1]),
        Some("window") => window(&a[1], a[2].parse().unwrap(), a[3].parse().unwrap(), &a[4]),
        Some("shot") => shot(&a[1], a.get(2).map_or("chord", |s| s), a.get(3).and_then(|w| w.parse().ok()).unwrap_or(1600)),
        Some("track") => {
            let (x, rate) = read(&a[1]);
            let from = a.get(3).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.) * rate;
            let len = a.get(4).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1e6) * rate;
            let x = &x[(from as usize).min(x.len())..((from + len) as usize).min(x.len())];
            let knobs = knobs();
            let h = listen(x, rate, &knobs);
            let bent = h.take.notes.iter().filter(|n| n.peak().abs() > 0.4).count();
            println!("{:.1} s, {} notes, {bent} bent, {:.0}x realtime", x.len() as f64 / rate, h.take.notes.len(), h.realtime);
            let placed = h.take.notes.iter().filter(|n| n.string < 6).count();
            println!("{placed} on the neck, voices at once: {:?}", (0..7).map(|k| h.seen.iter().filter(|s| s.1.iter().filter(|f| **f >= 0).count() == k).count()).collect::<Vec<_>>());
            if let Some(out) = a.get(2).filter(|s| *s != "-") {
                let mut k = std::array::from_fn(|i| params::PARAMS[i].default);
                for (i, v) in knobs { k[i] = v; }
                let done = export::write(&h.take, &export::Options::from(&k), out.as_ref(), Some(out.as_ref()), "take").unwrap();
                println!("{done:?}");
            }
        }
        _ => println!("miditar-lab check | track <wav> [folder] [from] [seconds] | shot <png> [state] [width]"),
    }
}
