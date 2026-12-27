//! Tunings, note names and chord names.
pub const FRETS: i32 = 22;
/// Low string first.
pub const TUNINGS: [[i32; 6]; 12] = [
    [40, 45, 50, 55, 59, 64],
    [39, 44, 49, 54, 58, 63],
    [38, 43, 48, 53, 57, 62],
    [37, 42, 47, 52, 56, 61],
    [36, 41, 46, 51, 55, 60],
    [38, 45, 50, 55, 59, 64],
    [37, 44, 49, 54, 58, 63],
    [36, 43, 48, 53, 57, 62],
    [38, 45, 50, 54, 57, 62],
    [38, 43, 50, 55, 59, 62],
    [40, 47, 52, 56, 59, 64],
    [38, 45, 50, 55, 57, 62],
];
pub const TUNING_NAMES: [&str; 12] = [
    "E Standard", "Half Step Down", "D Standard", "C# Standard", "C Standard", "Drop D", "Drop C#", "Drop C", "Open D", "Open G", "Open E", "DADGAD",
];
const LETTERS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub fn letter(pitch: i32) -> &'static str {
    LETTERS[pitch.rem_euclid(12) as usize]
}
/// Middle C, MIDI 60, is C4 here. That is how guitar players and tuners count.
pub fn name(pitch: i32) -> String {
    format!("{}{}", letter(pitch), pitch.div_euclid(12) - 1)
}

/// Shape above the root, one bit per semitone, and what to call it. Earlier wins a tie.
const SHAPES: [(u16, &str); 30] = [
    (0b0000_1001_0001, ""),
    (0b0000_1000_1001, "m"),
    (0b0100_1001_0001, "7"),
    (0b0100_1000_1001, "m7"),
    (0b1000_1001_0001, "maj7"),
    (0b0000_1000_0001, "5"),
    (0b0000_1000_0101, "sus2"),
    (0b0000_1010_0001, "sus4"),
    (0b0000_0100_1001, "dim"),
    (0b0001_0001_0001, "aug"),
    (0b0010_1001_0001, "6"),
    (0b0010_1000_1001, "m6"),
    (0b0100_1010_0001, "7sus4"),
    (0b0010_0100_1001, "dim7"),
    (0b0100_0100_1001, "m7b5"),
    (0b1000_1000_1001, "m(maj7)"),
    (0b0000_1001_0101, "add9"),
    (0b0000_1000_1101, "m(add9)"),
    (0b0100_1001_0101, "9"),
    (0b0100_1000_1101, "m9"),
    (0b1000_1001_0101, "maj9"),
    (0b0100_1001_1001, "7#9"),
    (0b0100_1001_0011, "7b9"),
    (0b0110_1001_0001, "13"),
    (0b0010_1001_0101, "6/9"),
    // Shapes with the fifth left out, the way guitars often play them.
    (0b0100_0001_0001, "7"),
    (0b0100_0000_1001, "m7"),
    (0b1000_0001_0001, "maj7"),
    (0b0100_0001_0101, "9"),
    (0b0100_0001_1001, "7#9"),
];
/// Names the chord made by these pitches, or None when it is not one we know.
pub fn chord(pitches: &[i32]) -> Option<String> {
    let bass = *pitches.iter().min()?;
    let mut set = 0u16;
    for p in pitches {
        set |= 1 << p.rem_euclid(12);
    }
    if set.count_ones() < 2 {
        return None;
    }
    let mut best: Option<(i32, i32, &str)> = None;
    for up in 0..12 {
        let root = (bass + up).rem_euclid(12);
        if set & (1 << root) == 0 {
            continue;
        }
        let shape = ((set >> root) | (set << (12 - root))) & 0xfff;
        if let Some(at) = SHAPES.iter().position(|s| s.0 == shape) {
            // The bass note is most often the root.
            let cost = at as i32 + if up == 0 { 0 } else { 12 };
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, root, SHAPES[at].1));
            }
        }
    }
    let (_, root, kind) = best?;
    let slash = if root == bass.rem_euclid(12) { String::new() } else { format!("/{}", letter(bass)) };
    Some(format!("{}{kind}{slash}", letter(root)))
}

#[test]
fn chords_have_their_names() {
    let t = TUNINGS[0];
    let play = |frets: [i32; 6]| {
        let p: Vec<i32> = (0..6).filter(|&s| frets[s] >= 0).map(|s| t[s] + frets[s]).collect();
        chord(&p).unwrap_or_default()
    };
    for (frets, name) in [
        ([0, 2, 2, 1, 0, 0], "E"),
        ([0, 2, 2, 0, 0, 0], "Em"),
        ([-1, 0, 2, 2, 2, 0], "A"),
        ([-1, 0, 2, 2, 1, 0], "Am"),
        ([-1, 3, 2, 0, 1, 0], "C"),
        ([3, 2, 0, 0, 0, 3], "G"),
        ([-1, -1, 0, 2, 3, 2], "D"),
        ([1, 3, 3, 2, 1, 1], "F"),
        ([-1, 0, 2, 0, 1, 0], "Am7"),
        ([-1, 3, 2, 0, 0, 0], "Cmaj7"),
        ([-1, 2, 1, 2, 0, 2], "B7"),
        ([0, 7, 6, 7, 8, -1], "E7#9"),
        ([0, 2, 2, -1, -1, -1], "E5"),
        ([-1, -1, 0, 2, 3, 3], "Dsus4"),
        ([2, -1, 0, 2, 3, 2], "D/F#"),
    ] {
        assert_eq!(play(frets), name, "{frets:?}");
    }
    assert_eq!(chord(&[60]), None);
    assert_eq!(name(40), "E2");
}
