# WEIRD FUZZ

**A light crunch where every cycle of the sound is first wound tight around one spot, restarted, or played
there and back.**

A VST3 / CLAP / AU effect by SpaceKidLabs, written in Rust with nih-plug.

![WEIRD FUZZ](docs/words.png)

The window is six words. Each stage does to its own word what it does to the sound, and the words are the
faders. Shift drags finely, double-click resets. The black band at the top ends in the
sound going in, the red line at the foot is what comes out; with BYPASS on they are the same. RANDOM turns
every stage anew (MIX stays). Click the preset's name for the menu; **Init** is every stage off. Drag the corner
to resize: a new WEIRD FUZZ opens at the size you last used.

## How it works

The sound runs through four stages. The first is one of three:

- **SPOT**: WOUND's engine with one spot. The sound is cut into its own cycles and, inside each cycle,
  read slowly far from the spot and fast near it. Drag sideways to move the spot through the cycle,
  up and down for how **tight** it winds (0 = not at all).
- **RESTART**: each cycle is read too fast (1 to 4 times; 1 = untouched) and starts again with the next
  one, like hard sync.
- **BACK**: each cycle plays forwards up to a place in it, then backwards to where it began.

Then:

- **CRUNCH**: ODD DIODE's diode clipper, light (0 to 20 dB; at 0 it steps out). **Si / Ge** choose
  the diodes (silicon up and germanium down, or germanium both ways).
- **×2**: click for a second pass of spot and crunch, with the spot (or BACK's turn) 45 % further
  round the cycle.
- **1-BIT**: click to switch it on, then set its rate (1 to 16 kHz). Every sample is full up,
  full down or, when the sound is quiet, zero.
- **ORDER**: WOUND's ORDER on the first pass: a fold after a smear, minus the same smear after the fold.
- **MIX**: dry and wet, in time with each other.

The output stays as loud as the dry sound whatever is turned (K-weighted, over about the last second and
a half). One pass, two passes and 1-BIT each keep a level of their own, so switching ×2 or 1-BIT does not jump. The delay is fixed (about 55 ms, 2632 samples at 48 kHz) and reported to the host: each pass
has to wait for a cycle to end before it can wind it. ×2 and 1-BIT crossfade in 20 ms. Silence in,
silence out: 150 ms after the input stops, what is left fades out in 50 ms.

The sound comes from the ear test in NAPKIN ("Weird fuzz · ear test"); the factory presets
Tight Early to Spot Into One Bit, Restart and There And Back are its starred clips.

## Build

```sh
cargo xtask bundle weird_fuzz --release && /usr/bin/python3 scripts/bundle-au.py
cargo test --release
cargo run --release --example render -- in.wav out_dir      # every preset
```

`cargo run --release --features demo --bin weird-fuzz-demo -- --backend dummy` opens the window as an app
that plays itself (`FUZZ_PRESET=7` starts on the eighth preset).

## License

GPL-3.0-or-later. Third-party parts: see [THIRD_PARTY.md](THIRD_PARTY.md).
