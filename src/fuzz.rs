//! WEIRD FUZZ's sound, from the 2026-12-22 ear test (NAPKIN "Weird fuzz · ear test", rounds 2 and 3):
//! the stars were a light crunch after one very tight WOUND spot (early or late in the cycle), the same
//! twice with the second spot further round, ORDER alone into a crunch, and 1-bit after a spot. Round 5
//! added two more ways to read each cycle in the spot's place: RESTART and BACK.
//!
//! The chain: SPOT, RESTART or BACK (WOUND's engine, one spot, wind full, plus ORDER) → CRUNCH (ODD DIODE, 0 = off) → the same again
//! with the spot (or BACK's turn) 45 % further round (×2) → 1-BIT (BITCRUSH's Bits mode at one bit) → as loud as the dry
//! sound → MIX. Both chains always run, so ×2 and 1-BIT switch with a 20 ms crossfade and the latency
//! never changes.

use crate::crush::crush::{self, Type};
use crate::od::diode::{Kind as D, Quality, Side, LATENCY as DIODE_LATENCY};
use crate::od::engine as od;
use crate::wound::{self, Read, Weigh};

/// What the first stage does to each cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Spot,
    Restart,
    Back,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub mode: Mode,
    /// RESTART: how many times too fast each cycle is read, 1..4.
    pub speed: f32,
    /// BACK: where in the cycle it turns round, 0.05..0.95.
    pub turn: f32,
    /// Where in each cycle the spot sits, 0..1.
    pub spot: f32,
    /// How tight it winds, 0..1 (0 = not at all).
    pub tight: f32,
    /// Diode drive in dB, 0..20; below 1 dB the diode fades out of the chain.
    pub crunch: f32,
    /// Germanium on the up side too (else silicon up, germanium down, the ear test's).
    pub ge: bool,
    /// 1 or 2 passes of spot → crunch.
    pub twice: bool,
    pub bit: bool,
    /// Hz.
    pub bit_rate: f32,
    /// 0..1
    pub order: f32,
    pub mix: f32,
}

impl Default for Controls {
    fn default() -> Self {
        Self { mode: Mode::Spot, speed: 1.6, turn: 0.7, spot: 0.05, tight: 0.97, crunch: 12., ge: false, twice: false, bit: false, bit_rate: 4_000., order: 0., mix: 1. }
    }
}

/// The second spot sits this far round from the first.
pub const SECOND: f32 = 0.45;

/// Where BACK turns round, in the first pass or the second (kept away from the cycle's ends).
pub fn turn_at(turn: f32, second: bool) -> f32 {
    (if second { (turn + SECOND).fract() } else { turn }).clamp(0.05, 0.95)
}

fn wind(c: &Controls, second: bool) -> wound::Controls {
    let place = if second { (c.spot + SECOND).fract() } else { c.spot };
    wound::Controls {
        read: match c.mode {
            Mode::Spot => Read::Spots,
            Mode::Restart => Read::Restart(c.speed.clamp(1., 4.)),
            Mode::Back => Read::Back(turn_at(c.turn, second)),
        },
        wind: 1.,
        hits: 0.,
        order: if second { 0. } else { c.order },
        mix: 1.,
        spots: 1,
        both: false,
        steps: false,
        rate: 0.,
        tune: 0.,
        place: [place, 0., 0.],
        tight: [c.tight, 0., 0.],
    }
}

fn diode(c: &Controls) -> od::Controls {
    let up = if c.ge { D::Germanium } else { D::Silicon };
    od::Controls {
        up: Side { kind: up, cap: 47e-9 },
        down: Side { kind: D::Germanium, cap: 47e-9 },
        drive: 10f32.powf(c.crunch.max(0.) / 20.),
        bias: 0.,
        levels: [0.8, 0.7, 0.6, 0.45, 0.35],
        h_drive: 3.16,
        blend: 0.,
        tone: 11_000.,
        // No crunch at all: the diode steps out (its dry path is in time with its wet one).
        mix: c.crunch.clamp(0., 1.),
        output: 1.,
    }
}

fn bits(c: &Controls) -> crush::Controls {
    crush::Controls { kind: Type::Bits, bits: 1, rate: c.bit_rate, sync: false, drive: 10., tone: 2_000. + c.bit_rate / 3., mix: 1., output: 1. }
}

/// A delay line of fixed length.
struct Delay {
    buf: Vec<[f32; 2]>,
    at: usize,
}
impl Delay {
    fn new(n: usize) -> Self {
        Self { buf: vec![[0.; 2]; n.max(1)], at: 0 }
    }
    fn run(&mut self, x: [f32; 2]) -> [f32; 2] {
        let y = self.buf[self.at];
        self.buf[self.at] = x;
        self.at = (self.at + 1) % self.buf.len();
        y
    }
    fn clear(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = [0.; 2]);
    }
}

/// Keeps the wet sound as loud as the dry one (K-weighted, over the last 1.5 s of sound). It learns one
/// pass, two and 1-BIT side by side, so switching ×2 or 1-BIT is at the right level at once, and listens
/// faster for a moment when a setting has changed (as WOUND's does).
///
/// 1-BIT is different: quiet sound comes out of it as silence, and all other sound at one height. So its level
/// is learned only while it sounds and half a second on, so the gaps between notes count (0.0.6 learned the silence too, went up to 32x, and the next note came out
/// 40 dB too loud).
///
/// None of the three may peak more than `OVER` above the dry sound: after silence the dry sound is heard a cycle
/// before the wound one, and for that moment the match would turn it up.
struct Match {
    sr: f64,
    weigh: Weigh,
    z: [[[[f64; 2]; 2]; 4]; 2],
    dry: f64,
    /// One pass, two, 1-BIT.
    wet: [f64; 3],
    now: f64,
    seen: f64,
    heard: f64,
    /// 1-BIT's own: the dry level while it sounds, whether it sounds now, how long it has been learned.
    bit_dry: f64,
    bit_now: f64,
    bit_on: u32,
    bit_seen: f64,
    bit_heard: f64,
    /// The peaks of the dry sound, one pass and two (held, then let go slowly), and what is left of the holds.
    peak: [f32; 3],
    held: [u32; 3],
    fresh: f64,
    last: Controls,
    tick: u32,
    goal: [f32; 3],
    pub gain: [f32; 3],
}
impl Match {
    const LONG: f64 = 1.5;
    const SHORT: f64 = 0.15;
    /// The highest peak over the dry sound's: one pass, two, 1-BIT.
    const OVER: [f32; 3] = [2., 2., 1.4];
    fn new(sr: f32) -> Self {
        Self { sr: sr as f64, weigh: Weigh::new(sr), z: Default::default(), dry: 0., wet: [0.; 3], now: 0., seen: 0., heard: 0., bit_dry: 0., bit_now: 0., bit_on: 0, bit_seen: 0., bit_heard: 0., peak: [0.; 3], held: [0; 3], fresh: 0., last: Controls::default(), tick: 0, goal: [1.; 3], gain: [1.; 3] }
    }
    fn reset(&mut self) {
        self.z = Default::default();
        self.now = 0.;
        self.bit_now = 0.;
        self.bit_on = 0;
        self.peak = [0.; 3];
    }
    fn run(&mut self, dry: [f32; 2], wet: [[f32; 2]; 3], channels: usize, c: &Controls) {
        let same = Controls { mix: self.last.mix, ..*c };
        if same != self.last {
            self.last = same;
            self.fresh = 4. * Self::SHORT * self.sr;
        }
        let (mut d, mut w) = (0., [0.; 3]);
        for ch in 0..channels.min(2) {
            let x = self.weigh.run(&mut self.z[ch][0], dry[ch]);
            d += x * x;
            for (k, w) in w.iter_mut().enumerate() {
                let y = self.weigh.run(&mut self.z[ch][k + 1], wet[k][ch]);
                *w += y * y;
            }
        }
        self.now += (d - self.now) / (0.05 * self.sr);
        // Learns only while sound is passing; in silence it keeps what it knows.
        if self.now > 1e-9 && self.now > 1e-4 * self.dry {
            self.heard += 1.;
            self.fresh = (self.fresh - 1.).max(0.);
            self.seen = (self.seen + 1.).min(if self.fresh > 0. { Self::SHORT } else { Self::LONG } * self.sr);
            self.dry += (d - self.dry) / self.seen;
            for k in 0..2 {
                self.wet[k] += (w[k] - self.wet[k]) / self.seen;
            }
        }
        // 1-BIT sounds at about 1, or not at all.
        self.bit_now += (w[2] - self.bit_now) / (0.05 * self.sr);
        self.bit_on = if self.bit_now > 0.01 { (0.5 * self.sr) as u32 } else { self.bit_on.saturating_sub(1) };
        if self.bit_on > 0 {
            self.bit_heard += 1.;
            self.bit_seen = (self.bit_seen + 1.).min(if self.fresh > 0. { Self::SHORT } else { Self::LONG } * self.sr);
            self.bit_dry += (d - self.bit_dry) / self.bit_seen;
            self.wet[2] += (w[2] - self.wet[2]) / self.bit_seen;
        }
        for (k, x) in [dry, wet[0], wet[1]].into_iter().enumerate() {
            let top = x[0].abs().max(x[1].abs());
            if top >= self.peak[k] {
                (self.peak[k], self.held[k]) = (top, (0.25 * self.sr) as u32);
            } else if self.held[k] > 0 {
                self.held[k] -= 1;
            } else {
                self.peak[k] -= self.peak[k] * (1. / (0.3 * self.sr)) as f32;
            }
        }
        self.tick = (self.tick + 1) % 16;
        if self.tick == 0 && self.dry > 0. {
            let sure = (self.heard / (0.1 * self.sr)).min(1.);
            for k in 0..2 {
                self.goal[k] = (self.dry / self.wet[k].max(1e-4 * self.dry)).powf(0.5 * sure).clamp(0.03, 32.) as f32;
            }
            let sure = (self.bit_heard / (0.1 * self.sr)).min(1.);
            if sure > 0. {
                self.goal[2] = (self.bit_dry / self.wet[2].max(1e-9)).powf(0.5 * sure).clamp(1e-3, 32.) as f32;
            }
        }
        let a = (1. / (0.02 * self.sr)) as f32;
        for k in 0..3 {
            self.gain[k] += (self.goal[k] - self.gain[k]) * a;
        }
    }
    /// The three gains now, held under the dry sound's peaks (1-BIT peaks at 1).
    fn gains(&self) -> [f32; 3] {
        let [dry, a, b] = self.peak;
        let top = [a, b, 1.];
        std::array::from_fn(|k| self.gain[k].min(Self::OVER[k] * dry / top[k].max(1e-9)))
    }
}

pub struct Engine {
    w: [wound::Engine; 2],
    d: [od::Engine; 2],
    crush: crush::Engine,
    /// One pass, made as late as two.
    late: Delay,
    dry: Delay,
    matched: Match,
    /// Crossfades, 0..1: second pass, 1-bit.
    twice: f32,
    bit: f32,
    step: f32,
    tick: u32,
    /// The gate: samples the (in time) input has been silent, the hold, and the gate's level.
    quiet: u32,
    hold: u32,
    gate: f32,
    gate_step: f32,
    pub latency: usize,
    /// The sound before MIX and the match, for the window (left).
    pub last: f32,
    /// The dry sound, in time with the output.
    pub dry_now: [f32; 2],
}

impl Engine {
    pub fn pass_latency(sr: f32) -> usize {
        wound::Engine::latency_for(sr) + DIODE_LATENCY
    }
    pub fn latency_for(sr: f32) -> usize {
        2 * Self::pass_latency(sr)
    }

    pub fn new(sr: f32) -> Self {
        let mk = || {
            let mut e = od::Engine::new(sr);
            e.set_quality(Quality::Low);
            e
        };
        let pass = Self::pass_latency(sr);
        Self {
            w: [wound::Engine::new(sr), wound::Engine::new(sr)],
            d: [mk(), mk()],
            crush: crush::Engine::new(sr),
            late: Delay::new(pass),
            dry: Delay::new(2 * pass),
            matched: Match::new(sr),
            twice: 0.,
            bit: 0.,
            step: 1. / (0.02 * sr),
            tick: 0,
            quiet: u32::MAX / 2,
            hold: (0.15 * sr) as u32,
            gate: 0.,
            gate_step: 1. / (0.05 * sr),
            latency: 2 * pass,
            last: 0.,
            dry_now: [0.; 2],
        }
    }

    pub fn reset(&mut self) {
        self.w.iter_mut().for_each(wound::Engine::reset);
        self.d.iter_mut().for_each(od::Engine::reset);
        self.crush.reset();
        self.late.clear();
        self.dry.clear();
        self.matched.reset();
        self.quiet = u32::MAX / 2;
        self.gate = 0.;
    }

    /// Start with these controls, without fading in from others.
    pub fn settle(&mut self, c: &Controls) {
        self.w[0].settle(&wind(c, false));
        self.w[1].settle(&wind(c, true));
        for d in &mut self.d {
            d.prepare(&diode(c));
        }
        self.twice = if c.twice { 1. } else { 0. };
        self.bit = if c.bit { 1. } else { 0. };
    }

    pub fn process(&mut self, x: [f32; 2], channels: usize, c: &Controls) -> [f32; 2] {
        let (w0, w1, dc) = (wind(c, false), wind(c, true), diode(c));
        if self.tick == 0 {
            for d in &mut self.d {
                d.prepare(&dc);
            }
        }
        self.tick = (self.tick + 1) % 32;
        let a = self.d[0].process(self.w[0].process(x, channels, &w0, 0.), channels, &dc);
        let b = self.d[1].process(self.w[1].process(a, channels, &w1, 0.), channels, &dc);
        let a = self.late.run(a);
        self.twice += ((if c.twice { 1. } else { 0. }) - self.twice).clamp(-self.step, self.step);
        let t = self.twice;
        let y = [a[0] * (1. - t) + b[0] * t, a[1] * (1. - t) + b[1] * t];
        let z = self.crush.process(y, channels, &bits(c), 0);
        self.bit += ((if c.bit { 1. } else { 0. }) - self.bit).clamp(-self.step, self.step);
        // The 1-bit sound is far quieter than what goes in (its drive is taken out again): bring it up.
        let z = [z[0] * 10., z[1] * 10.];
        let k = self.bit;
        let dry = self.dry.run(x);
        self.dry_now = dry;
        self.last = y[0] * (1. - k) + z[0] * k;
        self.matched.run(dry, [a, b, z], channels, c);
        // Silence in, silence out: what ORDER rings on (and 1-bit turns into a buzz) stops 150 ms after
        // the input does, fading out over 50 ms. Opens at once when sound comes back.
        let silent = dry[0].abs().max(dry[1].abs()) < 3e-5;
        self.quiet = if silent { self.quiet.saturating_add(1) } else { 0 };
        self.gate = if self.quiet < self.hold { 1. } else { (self.gate - self.gate_step).max(0.) };
        // Each at its own level before the crossfade, so switching ×2 or 1-BIT neither jumps nor dips.
        let [ga, gb, gz] = self.matched.gains();
        let wet: [f32; 2] = std::array::from_fn(|i| (a[i] * ga * (1. - t) + b[i] * gb * t) * (1. - k) + z[i] * gz * k);
        let g = self.gate;
        let m = c.mix.clamp(0., 1.);
        [dry[0] * (1. - m) + wet[0] * g * m, dry[1] * (1. - m) + wet[1] * g * m]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guitarish(sr: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / sr;
                let note = [110., 146.8, 164.8, 110.][(t * 2.) as usize % 4];
                let env = (-(t * 2.).fract() * 3.).exp();
                (1..8).map(|k| (std::f32::consts::TAU * note * k as f32 * t).sin() / k as f32).sum::<f32>() * 0.15 * env
            })
            .collect()
    }

    #[test]
    fn silence_in_silence_out_with_everything_up() {
        let sr = 48_000.;
        for c in [
            Controls { crunch: 20., twice: true, bit: true, bit_rate: 3_000., order: 1., ge: true, ..Default::default() },
            Controls { tight: 0., order: 1., crunch: 0., ..Default::default() },
            Controls { mode: Mode::Restart, twice: true, order: 1., ..Default::default() },
            Controls { mode: Mode::Back, twice: true, bit: true, ..Default::default() },
        ] {
            let mut e = Engine::new(sr);
            e.settle(&c);
            // Sound first, then silence: after the latency and a short tail, exact zeros.
            let x = guitarish(sr, 48_000);
            for s in &x {
                e.process([*s; 2], 2, &c);
            }
            // Exact zeros once the latency, the hold and the fade are over (55 + 150 + 50 ms).
            let mut tail = 0f32;
            for i in 0..96_000 {
                let y = e.process([0.; 2], 2, &c);
                if i > (0.26 * sr) as usize {
                    tail = tail.max(y[0].abs()).max(y[1].abs());
                }
            }
            assert_eq!(tail, 0., "{c:?}");
            // And nothing at all from silence.
            let mut e = Engine::new(sr);
            e.settle(&c);
            assert!((0..20_000).all(|_| e.process([0.; 2], 2, &c) == [0.; 2]));
        }
    }

    #[test]
    fn as_loud_as_the_dry_sound() {
        let sr = 48_000.;
        let x = guitarish(sr, 4 * 48_000);
        for c in [
            Controls::default(),
            Controls { twice: true, crunch: 11., spot: 0.15, tight: 0.95, ..Default::default() },
            Controls { crunch: 0., bit: true, bit_rate: 3_000., spot: 0.5, tight: 0.75, ..Default::default() },
            Controls { tight: 0., order: 1., crunch: 14., ..Default::default() },
            Controls { mode: Mode::Restart, ..Default::default() },
            Controls { mode: Mode::Restart, speed: 4., twice: true, crunch: 20., ..Default::default() },
            Controls { mode: Mode::Back, ..Default::default() },
            Controls { mode: Mode::Back, turn: 0.05, twice: true, order: 1., ..Default::default() },
        ] {
            let mut e = Engine::new(sr);
            e.settle(&c);
            // As loud to the ear (K-weighted, what the match goes by); plain level is printed next to it.
            let weigh = Weigh::new(sr);
            let mut z = [[[0f64; 2]; 2]; 2];
            let (mut d, mut w, mut plain) = (0f64, 0f64, [0f64; 2]);
            for (i, s) in x.iter().enumerate() {
                let y = e.process([*s; 2], 2, &c)[0];
                let (kd, kw) = (weigh.run(&mut z[0], e.dry_now[0]), weigh.run(&mut z[1], y));
                if i > 2 * 48_000 {
                    d += kd * kd;
                    w += kw * kw;
                    plain[0] += (e.dry_now[0] as f64).powi(2);
                    plain[1] += (y as f64).powi(2);
                }
            }
            let db = 10. * (w / d).log10();
            println!("{:?} x2 {} 1-bit {} order {}: {db:+.1} dB weighted, {:+.1} plain", c.mode, c.twice, c.bit, c.order, 10. * (plain[1] / plain[0]).log10());
            assert!(db.abs() < 2.5, "{c:?}: {db:.1} dB");
        }
    }

    #[test]
    fn restart_at_one_is_the_untouched_sound() {
        let (sr, x) = (48_000., guitarish(48_000., 96_000));
        let run = |c: Controls| {
            let mut e = Engine::new(sr);
            e.settle(&c);
            x.iter().map(|s| (e.process([*s; 2], 2, &c)[0], e.dry_now[0])).skip(48_000).collect::<Vec<_>>()
        };
        let off = run(Controls { mode: Mode::Restart, speed: 1., crunch: 0., ..Default::default() });
        assert!(off.iter().all(|(y, d)| (y - d).abs() < 0.02), "{}", off.iter().map(|(y, d)| (y - d).abs()).fold(0., f32::max));
        let on = run(Controls { mode: Mode::Restart, crunch: 0., ..Default::default() });
        assert!(on.iter().map(|(y, d)| (y - d).abs()).sum::<f32>() / on.len() as f32 > 0.02);
    }

    /// Through the factory presets as a player would, one after the other: no part jumps in level when 1-BIT
    /// comes in or goes out (0.0.3 was up to 7 dB too loud going in, 10 dB too quiet coming out).
    #[test]
    fn one_bit_switches_at_the_right_level() {
        use crate::presets::{controls, FACTORY};
        let sr = 48_000.;
        let p = |n: &str| controls(FACTORY.iter().find(|q| q.name == n).unwrap());
        let mut worst = 0f64;
        for level in [0.3, 1., 2.] {
            let x: Vec<f32> = guitarish(sr, 12 * 48_000).iter().map(|v| v * level).collect();
            let parts = [p("There And Back"), p("Spot Into One Bit"), p("Order Crunch"), p("Twice Into One Bit"), p("Tight Early"), Controls { bit: true, ..p("Tight Early") }];
            let mut e = Engine::new(sr);
            e.settle(&parts[0]);
            let weigh = Weigh::new(sr);
            let mut z = [[[0f64; 2]; 2]; 2];
            // The first second after each switch, where the old one was wrong.
            let mut sum = [[0f64; 2]; 6];
            for (i, s) in x.iter().enumerate() {
                let k = i / 96_000;
                let y = e.process([*s; 2], 2, &parts[k])[0];
                let (d, w) = (weigh.run(&mut z[0], e.dry_now[0]), weigh.run(&mut z[1], y));
                if i % 96_000 < 48_000 {
                    sum[k][0] += d * d;
                    sum[k][1] += w * w;
                }
            }
            for (k, s) in sum.iter().enumerate().skip(1) {
                let db = 10. * (s[1] / s[0]).log10();
                println!("input x{level}, part {k}: {db:+.1} dB");
                worst = worst.max(db.abs());
            }
        }
        assert!(worst < 3., "{worst:.1} dB");
    }

    /// A note after the sound has died away, while 1-BIT is being played with (0.0.6 came in up to 47 dB over the
    /// dry sound, +30 dBFS): what comes out stays near the peaks of the dry sound's last half second.
    #[test]
    fn one_bit_does_not_click_after_a_quiet_moment() {
        let sr = 48_000.;
        let on = Controls { bit: true, crunch: 6., ..Default::default() };
        let swept = |t: f32| 1_000. * 16f32.powf(0.5 - 0.5 * (std::f32::consts::TAU * t).cos());
        let moves: [(&str, &dyn Fn(f32) -> Controls); 5] = [
            ("rate", &|t| Controls { bit_rate: swept(t), ..on }),
            ("on and off", &|t| Controls { bit: (t / 0.4) as i32 % 2 == 0, ..on }),
            ("spot", &|t| Controls { spot: (t * 0.5).fract(), ..on }),
            ("spot, no 1-BIT", &|t| Controls { spot: (t * 1.25).fract(), ..Default::default() }),
            ("order, no 1-BIT", &|t| Controls { order: 0.5 - 0.5 * (7.9 * t).cos(), ..Default::default() }),
        ];
        // Two seconds of playing, dying away over two more, then playing again.
        let x: Vec<f32> = guitarish(sr, 6 * 48_000).iter().enumerate().map(|(i, v)| if i / 96_000 == 1 { v * (-((i % 96_000) as f32) / 12_000.).exp() } else { *v }).collect();
        for level in [0.3, 1.] {
            for (name, at) in moves {
                let mut e = Engine::new(sr);
                e.settle(&at(0.));
                let mut past = [0f32; 50];
                let mut worst = 0f32;
                for (k, block) in x.chunks(480).enumerate() {
                    let (mut dry, mut out) = (0f32, 0f32);
                    for (i, s) in block.iter().enumerate() {
                        let y = e.process([s * level; 2], 2, &at((k * 480 + i) as f32 / sr))[0];
                        dry = dry.max(e.dry_now[0].abs());
                        out = out.max(y.abs());
                    }
                    past[k % 50] = dry;
                    if k > 50 {
                        worst = worst.max(out / past.iter().fold(1e-3, |m, v| v.max(m)));
                    }
                }
                let db = 20. * worst.log10();
                println!("input x{level}, {name}: {db:+.1} dB over the dry peaks");
                assert!(db < 8., "input x{level}, {name}: {db:+.1} dB over the dry peaks");
            }
        }
    }

    #[test]
    fn switching_the_mode_does_not_click() {
        let (sr, x) = (48_000., guitarish(48_000., 5 * 48_000));
        let jump = |modes: &dyn Fn(usize) -> Mode| {
            let mut e = Engine::new(sr);
            e.settle(&Controls { mode: modes(0), ..Default::default() });
            let mut last = 0f32;
            let mut most = 0f32;
            for (i, s) in x.iter().enumerate() {
                let y = e.process([*s; 2], 2, &Controls { mode: modes(i), ..Default::default() })[0];
                if i > 48_000 {
                    most = most.max((y - last).abs());
                }
                last = y;
            }
            most
        };
        let still = [Mode::Spot, Mode::Restart, Mode::Back].map(|m| jump(&|_| m)).into_iter().fold(0., f32::max);
        let switched = jump(&|i| [Mode::Spot, Mode::Restart, Mode::Back][i / 5_000 % 3]);
        println!("largest step: {still} in one mode, {switched} switching");
        assert!(switched < 1.5 * still);
    }
}
