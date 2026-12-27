# Miditar

Play guitar into FL Studio, see every note on the neck, and send the take to the piano roll.

A VST3 for 64-bit Windows, drawn as a tweed tube amp.

![Miditar](docs/miditar.png)

## Install

1. Get `Miditar.exe` from the [latest release](../../releases/latest) and run it. It puts the plugin and itself in `C:\Program Files\Common Files\VST3\Miditar`.
2. In FL Studio: Options > Manage plugins > Find installed plugins.
3. Put Miditar on the mixer track your guitar comes in on.

When a new build is out, a red UPDATE READY tag shows up on the plugin. Click it, then restart FL Studio. Nothing to install again.

## Playing

- **RAW / AMP**: which jack your guitar goes in. RAW for a clean signal, AMP if there is already drive on it.
- **NOISE GATE**: anything quieter is ignored and silenced.
- **SENSITIVITY**: up if soft notes are missed, down if noise turns into notes.
- **BEND**: how closely exported slides follow bends and vibrato.
- **QUANTIZE**: snaps exported notes to a grid. The recording keeps your own timing.
- **TUNING**: twelve tunings, so notes land on the right string.
- **MASTER**: volume of the guitar passing through.
- **RECORD**: writes what you play on the paper. **LIVE MIDI**: sends notes to other plugins, one channel per string.

Double-click a knob to reset it. Hold Shift to turn it slowly.

A guitar cable carries all six strings at once, and the same note can be played in several places. Miditar works out the likeliest one from how a hand moves. If it picks the wrong place, click the fret your hand is at. Click it again to let go.

## Getting it into the piano roll

Press **EXPORT**, open a piano roll, and press **Ctrl+Alt+Y**. The first time, pick Tools > Scripting > Miditar - last take instead. Notes arrive at the start of your selection, bends as slides, one colour per string.

You can also drag EXPORT on to FL Studio, which drops it as a MIDI file. Every export is kept in `Documents\Miditar`, as `.mid` and `.fsc`.

## Building

Needs Rust and the Visual Studio C++ tools.

```
git clone --recurse-submodules https://github.com/dayonesonly/miditar
./build.ps1
```

- `cargo run --profile quick --bin miditar-lab check` plays a made-up guitar and reports how well it was read.
- `miditar-lab track <wav>` reads a recording. `miditar-lab shot <png> <state>` draws the panel.
- `bake/` renders the artwork. Only needed when the look changes.

Pushing to `main` tests, builds and releases to everyone who has Miditar. The commit message is what they read in the update. For work that is not ready, push a branch and open a pull request.

## Credits

Drawn with [mike-ui](https://github.com/maybachmethod2027/mike-ui). The VST3 bindings are vst3-rs (MIT or Apache 2.0). VST is a trademark of Steinberg Media Technologies GmbH.
