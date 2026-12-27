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
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("check") => {
            if !check() {
                println!("below the bar");
                std::process::exit(1);
            }
        }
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
