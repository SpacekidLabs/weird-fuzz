//! Presets. Factory ones are built in; Save writes the user's own as small JSON files
//! (same scheme as WOUND and the other effects).

use crate::fuzz::Controls;
use crate::od::dsp::Rng;
use crate::{Diode, FuzzParams, Mode};
use nih_plug::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    #[serde(skip)]
    pub name: &'static str,
    /// New in 0.0.2; presets saved before it are SPOT.
    #[serde(default)]
    pub mode: Mode,
    /// Times, 1..4.
    #[serde(default = "speed")]
    pub speed: f32,
    /// Percent, 5..95.
    #[serde(default = "turn")]
    pub turn: f32,
    /// Percent.
    pub spot: f32,
    pub tight: f32,
    /// dB, 0..20.
    pub crunch: f32,
    pub diode: Diode,
    pub twice: bool,
    pub bit: bool,
    /// kHz, 1..16.
    pub bit_rate: f32,
    /// Percent.
    pub order: f32,
    pub mix: f32,
}

const fn speed() -> f32 {
    1.6
}
const fn turn() -> f32 {
    70.
}

#[allow(clippy::too_many_arguments)]
const fn q(name: &'static str, spot: f32, tight: f32, crunch: f32, twice: bool, bit: Option<f32>, order: f32) -> Preset {
    let (bit, bit_rate) = match bit {
        Some(k) => (true, k),
        None => (false, 4.),
    };
    Preset { name, mode: Mode::Spot, speed: speed(), turn: turn(), spot, tight, crunch, diode: Diode::Si, twice, bit, bit_rate, order, mix: 100. }
}

pub const FACTORY: &[Preset] = &[
    // Every stage off: the sound as it came in.
    q("Init", 50., 0., 0., false, None, 0.),
    // The ear test's stars (NAPKIN "Weird fuzz · ear test", rounds 2 and 3).
    q("Tight Early", 5., 97., 12., false, None, 0.),
    q("Tight Late", 80., 97., 12., false, None, 0.),
    q("One Tight Spot", 20., 95., 12., false, None, 0.),
    q("Order Crunch", 0., 0., 14., false, None, 100.),
    q("Twice", 15., 95., 11., true, None, 0.),
    q("One Bit Slow", 50., 75., 0., false, Some(3.), 0.),
    q("Spot Into One Bit", 20., 95., 0., false, Some(6.), 0.),
    // Then some more.
    q("Twice Into One Bit", 15., 90., 14., true, Some(6.), 0.),
    Preset { diode: Diode::Ge, ..q("Germanium Late", 70., 90., 16., false, None, 25.) },
    Preset { mix: 60., ..q("Half Wound", 35., 99., 8., true, None, 0.) },
    // Round 5's stars.
    Preset { mode: Mode::Restart, ..q("Restart", 5., 97., 12., false, None, 0.) },
    Preset { mode: Mode::Back, ..q("There And Back", 5., 97., 12., false, None, 0.) },
];

/// The one a new WEIRD FUZZ opens on.
pub fn opening() -> &'static Preset {
    &FACTORY[1]
}

/// Every stage anew, inside what the ear tests liked: a tight wind, light crunch, 1-BIT and ORDER now and then.
pub fn random(r: &mut Rng, mix: f32) -> Preset {
    let mode = [Mode::Spot, Mode::Spot, Mode::Restart, Mode::Back][r.next_u32() as usize % 4];
    Preset {
        name: "",
        mode,
        speed: r.range(1.2, 3.),
        turn: r.range(15., 85.),
        spot: r.range(0., 100.),
        tight: r.range(65., 99.),
        crunch: r.range(5., 18.),
        diode: if r.chance(0.5) { Diode::Ge } else { Diode::Si },
        twice: r.chance(0.35),
        bit: r.chance(0.25),
        bit_rate: 2. * 5f32.powf(r.uniform()),
        order: if r.chance(0.3) { r.range(20., 100.) } else { 0. },
        mix,
    }
}

/// What the controls say now, as a preset.
pub fn capture(p: &FuzzParams) -> Preset {
    Preset {
        name: "",
        mode: p.mode.value(),
        speed: p.speed.value(),
        turn: p.turn.value(),
        spot: p.spot.value(),
        tight: p.tight.value(),
        crunch: p.crunch.value(),
        diode: p.diode.value(),
        twice: p.twice.value(),
        bit: p.bit.value(),
        bit_rate: p.bit_rate.value(),
        order: p.order.value(),
        mix: p.mix.value(),
    }
}

pub fn apply(setter: &ParamSetter, p: &FuzzParams, q: &Preset) {
    fn set<P: Param>(setter: &ParamSetter, param: &P, v: P::Plain) {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, v);
        setter.end_set_parameter(param);
    }
    set(setter, &p.mode, q.mode);
    set(setter, &p.speed, q.speed);
    set(setter, &p.turn, q.turn);
    set(setter, &p.spot, q.spot);
    set(setter, &p.tight, q.tight);
    set(setter, &p.crunch, q.crunch);
    set(setter, &p.diode, q.diode);
    set(setter, &p.twice, q.twice);
    set(setter, &p.bit, q.bit);
    set(setter, &p.bit_rate, q.bit_rate);
    set(setter, &p.order, q.order);
    set(setter, &p.mix, q.mix);
}

/// The settings the engine runs for a preset.
pub fn controls(q: &Preset) -> Controls {
    Controls {
        mode: q.mode.into(),
        speed: q.speed,
        turn: q.turn / 100.,
        spot: q.spot / 100.,
        tight: q.tight / 100.,
        crunch: q.crunch,
        ge: q.diode == Diode::Ge,
        twice: q.twice,
        bit: q.bit,
        bit_rate: q.bit_rate * 1000.,
        order: q.order / 100.,
        mix: q.mix / 100.,
    }
}

/// Whether two presets differ in anything heard or seen (the name's star).
pub fn differs(a: &Preset, b: &Preset) -> bool {
    let n = |p: &Preset| [p.spot, p.tight, p.crunch * 5., p.bit_rate * 6., p.order, p.mix, p.speed * 25., p.turn];
    (a.mode, a.diode, a.twice, a.bit) != (b.mode, b.diode, b.twice, b.bit) || n(a).iter().zip(n(b)).any(|(x, y)| (x - y).abs() > 0.05)
}

const EXTENSION: &str = "weirdfuzzpreset";
const MAX_FILE: u64 = 64 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    format: String,
    version: u32,
    name: String,
    preset: Preset,
}

pub fn to_json(name: &str, p: &Preset) -> String {
    serde_json::to_string_pretty(&File { format: "weird-fuzz-preset".into(), version: 1, name: name.into(), preset: p.clone() }).unwrap_or_default()
}

pub fn from_json(text: &str) -> Option<(String, Preset)> {
    let f: File = serde_json::from_str(text).ok()?;
    let p = f.preset;
    let ok = f.format == "weird-fuzz-preset"
        && [p.spot, p.tight, p.order, p.mix].into_iter().all(|v| (0. ..=100.).contains(&v))
        && (1. ..=4.).contains(&p.speed)
        && (5. ..=95.).contains(&p.turn)
        && (0. ..=20.).contains(&p.crunch)
        && (1. ..=16.).contains(&p.bit_rate);
    ok.then_some((f.name, p))
}

pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub preset: Preset,
}

/// `~/Library/Audio/Presets/SpaceKidLabs/WEIRD FUZZ` on macOS,
/// `%APPDATA%\Audio\Presets\SpaceKidLabs\WEIRD FUZZ` on Windows,
/// `~/.local/share/SpaceKidLabs/WEIRD FUZZ/Presets` elsewhere.
fn user_folder() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Audio/Presets/SpaceKidLabs/WEIRD FUZZ"))
    } else if cfg!(target_os = "windows") {
        var("APPDATA")
            .or_else(|| var("USERPROFILE").map(|u| u.join("AppData").join("Roaming")))
            .map(|a| a.join("Audio").join("Presets").join("SpaceKidLabs").join("WEIRD FUZZ"))
    } else {
        var("XDG_DATA_HOME").or_else(|| var("HOME").map(|h| h.join(".local/share"))).map(|d| d.join("SpaceKidLabs/WEIRD FUZZ/Presets"))
    }
}

/// The user's own presets.
pub struct Library {
    dir: Option<PathBuf>,
    pub entries: Vec<Entry>,
}

impl Library {
    pub fn user() -> Self {
        Self::at_dir(user_folder())
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self::at_dir(Some(dir.into()))
    }

    fn at_dir(dir: Option<PathBuf>) -> Self {
        let mut l = Self { dir, entries: Vec::new() };
        l.refresh();
        l
    }

    pub fn refresh(&mut self) {
        self.entries.clear();
        let Some(files) = self.dir.as_ref().and_then(|d| fs::read_dir(d).ok()) else {
            return;
        };
        for path in files.flatten().map(|f| f.path()) {
            let ok = path.extension().is_some_and(|e| e == EXTENSION) && fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
            if let Some((name, preset)) = ok.then(|| fs::read_to_string(&path).ok().and_then(|t| from_json(&t))).flatten() {
                self.entries.push(Entry { name, path, preset });
            }
        }
        self.entries.sort_by_key(|e| e.name.to_lowercase());
    }

    /// Saves (replacing one of the same name); returns its index.
    pub fn save(&mut self, name: &str, p: &Preset) -> Option<usize> {
        let name: String = name.trim().trim_end_matches('*').trim().chars().filter(|c| !c.is_control()).take(40).collect();
        if name.is_empty() {
            return None;
        }
        let file: String = name.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' { c } else { '_' }).collect();
        let dir = self.dir.clone()?;
        fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{}.{EXTENSION}", file.trim()));
        fs::write(&path, to_json(&name, p)).ok()?;
        self.refresh();
        self.entries.iter().position(|e| e.path == path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fuzz::Engine;

    #[test]
    fn factory_presets_all_sound_and_differ() {
        let sounds: Vec<Vec<f32>> = FACTORY
            .iter()
            .map(|p| {
                let (mut e, c) = (Engine::new(48_000.), controls(p));
                e.settle(&c);
                (0..96_000).flat_map(|i| { let x = 0.3 * (2. * (i as f32 * 110. / 48_000.).fract() - 1.); e.process([x, x], 2, &c) }).skip(72_000).collect()
            })
            .collect();
        for (i, a) in sounds.iter().enumerate() {
            let rms = (a.iter().map(|v| v * v).sum::<f32>() / a.len() as f32).sqrt();
            println!("{} {rms:.3}", FACTORY[i].name);
            assert!(rms > 0.05 && rms < 0.7, "{} level {rms}", FACTORY[i].name);
            for (j, b) in sounds.iter().enumerate().skip(i + 1) {
                assert!(a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() > 1., "{} and {} sound the same", FACTORY[i].name, FACTORY[j].name);
                assert!(FACTORY[i].name != FACTORY[j].name && differs(&FACTORY[i], &FACTORY[j]));
            }
        }
    }

    #[test]
    fn random_ones_all_sound_and_stay_in_range() {
        let mut r = Rng::new(7);
        for i in 0..40 {
            let q = random(&mut r, 100.);
            assert!(from_json(&to_json("x", &q)).is_some(), "{q:?}");
            let (mut e, c) = (Engine::new(48_000.), controls(&q));
            e.settle(&c);
            let y: Vec<f32> = (0..96_000).map(|i| { let x = 0.3 * (2. * (i as f32 * 110. / 48_000.).fract() - 1.); e.process([x, x], 2, &c)[0] }).skip(72_000).collect();
            let rms = (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt();
            assert!(rms > 0.05 && rms < 0.7, "{i}: level {rms}, {q:?}");
        }
    }

    #[test]
    fn a_preset_survives_json_and_saving() {
        let dir = std::env::temp_dir().join(format!("weird-fuzz-presets-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut lib = Library::at(&dir);
        let p = Preset { name: "", ..FACTORY[5].clone() };
        let i = lib.save("My room*", &p).unwrap();
        assert_eq!(lib.entries[i].name, "My room");
        assert_eq!(lib.entries[i].preset, p);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn init_leaves_the_sound_alone_and_a_new_one_opens_on_tight_early() {
        assert_eq!((FACTORY[0].name, opening().name), ("Init", "Tight Early"));
        let (mut e, c) = (Engine::new(48_000.), controls(&FACTORY[0]));
        e.settle(&c);
        for i in 0..96_000 {
            let x = 0.3 * (std::f32::consts::TAU * (i as f32 * 110. / 48_000.).fract()).sin();
            let y = e.process([x, x], 2, &c)[0];
            assert!(i < 48_000 || (y - e.dry_now[0]).abs() < 0.01, "{i}: {y} for {}", e.dry_now[0]);
        }
    }

    #[test]
    fn junk_files_are_ignored() {
        assert!(from_json("{}").is_none());
        // A file edited by hand can't push the engine out of range.
        let good = to_json("x", &FACTORY[3]);
        assert!(from_json(&good).is_some() && from_json(&good.replace("\"crunch\": 12.0", "\"crunch\": 90.0")).is_none());
        // One saved by 0.0.1, before the modes, still loads as a spot.
        let old = r#"{"format":"weird-fuzz-preset","version":1,"name":"old","preset":{"spot":20.0,"tight":95.0,"crunch":12.0,"diode":"Si","twice":false,"bit":false,"bit_rate":4.0,"order":0.0,"mix":100.0}}"#;
        assert_eq!(from_json(old).unwrap().1, Preset { name: "", ..FACTORY[3].clone() });
        assert!(from_json(r#"{"format":"wound-preset","version":1,"name":"x"}"#).is_none());
    }
}
