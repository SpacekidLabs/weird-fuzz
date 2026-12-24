//! WOUND's engine, copied from ~/Documents/wound/src/wound.rs (cd36270); `Weigh` is made public here, and
//! `Read` is WEIRD FUZZ's own: two more ways to read a cycle than WOUND's spots.
//!
//! The sound: every cycle is wound around itself (WOUND), then ORDER, then the mix.
//! From the 2026-12-21 ear test (NAPKIN "Weird math · new kind of effect", stars WOUND, WOUND THREE,
//! BY LOUDNESS, IN STEPS, BOTH WAYS, ORDER MATTERS, ORDER TUNED, WOUND INTO ORDER).
//!
//! WOUND. The sound is cut at the upward zero crossings of its lows. Inside each cycle the place that
//! is read, v, is a Blaschke product of the place that is played, u: one factor (a spot) runs through
//! the cycle once, slowly far from the spot and fast near it. Nothing depends on the level, so on its
//! own it is not a distortion.
//!
//! ORDER. A fold after a smear, minus the same smear after the same fold. Both do the same two things,
//! so whatever is left comes only from the order.

use std::f32::consts::{PI, TAU};

/// Tightest a spot can get: a cycle is read (1 + r) / (1 - r) = 9 times faster there.
pub const MAX_R: f32 = 0.8;
const MAX_CYCLE: f32 = 0.025;
const MIN_CYCLE: f32 = 0.0025;
const JOIN: f32 = 0.001;
const OS: usize = 4;
const TAPS: usize = 32; // per phase
/// Samples the resamplers add: one down (WOUND), one up and one down (ORDER).
const FIR_WOUND: usize = TAPS / 2;
const FIR_ORDER: usize = TAPS;
/// How far `scope` runs behind `started`.
pub const SCOPE_LATE: usize = FIR_WOUND + FIR_ORDER;

/// How a cycle is read (NAPKIN "Weird fuzz · ear test", round 5's stars next to the spot).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Read {
    /// WOUND: slowly far from the spots, fast near them.
    #[default]
    Spots,
    /// This many times too fast, starting again with every cycle (hard sync). 1 = untouched.
    Restart(f32),
    /// Forwards until this place (0..1), then backwards to where it began.
    Back(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub read: Read,
    /// All 0..1.
    pub wind: f32,
    pub hits: f32,
    pub order: f32,
    pub mix: f32,
    /// 1..3
    pub spots: usize,
    /// The last spot winds backwards, twice.
    pub both: bool,
    /// Steps instead of drift.
    pub steps: bool,
    /// Beats per drift or step; 0 stands still.
    pub rate: f32,
    /// Hz of the note ORDER rings on; 0 = off.
    pub tune: f32,
    /// Where in the cycle each spot sits, and how tight it is, 0..1.
    pub place: [f32; 3],
    pub tight: [f32; 3],
}

impl Default for Controls {
    fn default() -> Self {
        Self { read: Read::Spots, wind: 0.78, hits: 0., order: 0., mix: 1., spots: 3, both: false, steps: false, rate: 0., tune: 0., place: [0.08, 0.40, 0.71], tight: [0.8; 3] }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Spot {
    pub place: f32,
    pub r: f32,
    /// Turns this spot adds: 1, or -2 backwards.
    pub way: i32,
    cos: f32,
    sin: f32,
}

/// Where every moment of a cycle is read from.
#[derive(Clone, Copy, Default, Debug)]
pub struct Winding {
    kind: Read,
    pub spots: [Spot; 3],
    pub n: usize,
    turns: f32,
    zero: f32,
}

impl Winding {
    /// `side` 0 left, 1 right; `loud` 0..1.
    pub fn new(c: &Controls, side: usize, beat: f64, loud: f32) -> Self {
        let n = c.spots.clamp(1, 3);
        let mut w = Winding { kind: c.read, n, turns: if c.both { 1. } else { 0. }, ..Default::default() };
        let hit = 1. - c.hits + c.hits * loud.clamp(0., 1.).powf(1.7);
        for h in 0..n {
            let (mut place, mut r) = (c.place[h], MAX_R * c.wind * c.tight[h] * hit);
            if c.rate > 0. {
                let t = beat / c.rate as f64;
                if c.steps {
                    let k = t.floor() as i64;
                    let accent = (k * (3 + 2 * h as i64) + side as i64).rem_euclid(4) as f32;
                    place += (((k + 3 * side as i64) as f64 * 0.618).rem_euclid(1.)) as f32;
                    r *= 0.55 + 0.25 * accent;
                } else {
                    let swing = 0.3 * (std::f64::consts::TAU * (t * (1 + h) as f64).rem_euclid(1.)).sin() as f32;
                    place += if side == 0 { swing } else { -swing };
                }
            }
            let place = place.rem_euclid(1.);
            let way = if c.both && h == n - 1 { -2 } else { 1 };
            w.turns += way as f32;
            w.spots[h] = Spot { place, r: r.clamp(0., MAX_R), way, cos: (TAU * place).cos(), sin: (TAU * place).sin() };
        }
        w.zero = w.raw(0.);
        w
    }

    /// The same spots, elsewhere: (place, r) each. For the window.
    pub fn moved(mut self, to: &[(f32, f32); 3]) -> Self {
        for (s, (place, r)) in self.spots.iter_mut().zip(to) {
            *s = Spot { place: *place, r: r.clamp(0., MAX_R), way: s.way, cos: (TAU * place).cos(), sin: (TAU * place).sin() };
        }
        self.zero = 0.;
        self.zero = self.raw(0.);
        self
    }

    /// Each factor adds twice the angle of (1 - r e^-iθ); the angles add up in one complex product.
    fn raw(&self, u: f32) -> f32 {
        let (s, c) = (TAU * u).sin_cos();
        let (mut x, mut y) = (1f32, 0f32);
        for p in &self.spots[..self.n] {
            let (a, b) = (1. - p.r * (c * p.cos + s * p.sin), p.r * (s * p.cos - c * p.sin));
            let (a, b) = if p.way < 0 { (a * a - b * b, -2. * a * b) } else { (a, b) };
            (x, y) = (x * a - y * b, x * b + y * a);
        }
        self.turns * u + y.atan2(x) / PI
    }

    /// The place read (0..1) when place `u` is played.
    #[inline]
    pub fn read(&self, u: f32) -> f32 {
        let v = match self.kind {
            Read::Spots => self.raw(u) - self.zero,
            Read::Restart(speed) => u * speed,
            // Just short of the end, which is the start again.
            Read::Back(turn) => {
                let u = u - u.floor();
                0.999 * if u < turn { u / turn } else { (1. - u) / (1. - turn) }
            }
        };
        v - v.floor()
    }

    /// How far this is from doing nothing (0..1), so that WIND at 0 is the untouched sound.
    fn amount(&self) -> f32 {
        match self.kind {
            Read::Restart(speed) => return ((speed - 1.).abs() / 0.02).min(1.),
            Read::Back(_) => return 1.,
            Read::Spots => {}
        }
        if self.n == 1 && self.spots[0].way == 1 { (self.spots[0].r / 0.05).min(1.) } else { 1. }
    }
}

// ---------------------------------------------------------------- parts

/// Follows |x|: up in `at`, down in `re` seconds.
struct Follow {
    e: f32,
    up: f32,
    down: f32,
}
impl Follow {
    fn new(sr: f32, at: f32, re: f32) -> Self {
        Self { e: 0., up: 1. - (-1. / (at * sr)).exp(), down: 1. - (-1. / (re * sr)).exp() }
    }
    fn run(&mut self, x: f32) -> f32 {
        let a = x.abs();
        self.e += (if a > self.e { self.up } else { self.down }) * (a - self.e);
        if self.e < 1e-12 {
            self.e = 0.;
        }
        self.e
    }
}

/// Second-order low-pass (state variable, so its cutoff can move).
#[derive(Clone, Copy, Default)]
struct Low {
    a: f32,
    b: f32,
}
impl Low {
    fn run(&mut self, x: f32, g: f32) -> f32 {
        let k = std::f32::consts::SQRT_2;
        let h = (x - (k + g) * self.a - self.b) / (1. + g * (g + k));
        let band = g * h + self.a;
        let low = g * band + self.b;
        self.a = tidy(g * h + band);
        self.b = tidy(g * band + low);
        low
    }
}
fn low_g(f: f32, sr: f32) -> f32 {
    (PI * (f / sr).min(0.45)).tan()
}
fn tidy(x: f32) -> f32 {
    if x.abs() < 1e-15 { 0. } else { x }
}

/// The 4x resampling filter: OS * TAPS + 1 points, linear phase.
fn kernel() -> Vec<f32> {
    let n = OS * TAPS;
    let bessel = |x: f64| (1..30).fold((1., 1.), |(s, t): (f64, f64), k| { let t = t * (x / (2. * k as f64)).powi(2); (s + t, t) }).0;
    let h: Vec<f64> = (0..=n)
        .map(|i| {
            let t = i as f64 - n as f64 / 2.;
            let x = 2. * 0.116 * t; // cutoff 22.3 kHz at 48 kHz
            let sinc = if t == 0. { 1. } else { (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x) };
            sinc * bessel(7. * (1. - (2. * t / n as f64).powi(2)).max(0.).sqrt())
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter().map(|v| (v / sum) as f32).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    // Eight sums side by side, which the compiler turns into vector code.
    let mut s = [0f32; 8];
    let (a8, b8) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest: f32 = a8.remainder().iter().zip(b8.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in a8.zip(b8) {
        for i in 0..8 {
            s[i] += x[i] * y[i];
        }
    }
    s.iter().sum::<f32>() + rest
}

/// The last inputs, newest first and in one piece (everything is written twice).
struct Past<const N: usize, const TWICE: usize> {
    x: [f32; TWICE],
    i: usize,
}
impl<const N: usize, const TWICE: usize> Past<N, TWICE> {
    fn new() -> Self {
        Self { x: [0.; TWICE], i: 0 }
    }
    fn push(&mut self, v: f32) {
        self.i = (self.i + N - 1) % N;
        self.x[self.i] = v;
        self.x[self.i + N] = v;
    }
    fn last(&self, n: usize) -> &[f32] {
        &self.x[self.i..self.i + n]
    }
}

/// The kernel, and its four phases one after the other.
struct Kernel {
    all: Vec<f32>,
    phase: [Vec<f32>; OS],
}
impl Kernel {
    fn new() -> Self {
        let all = kernel();
        let phase = std::array::from_fn(|p| all.iter().skip(p).step_by(OS).map(|v| v * OS as f32).collect());
        Self { all, phase }
    }
}

const LINE: usize = 64;
struct Up(Past<64, 128>);
impl Up {
    fn new() -> Self {
        Self(Past::new())
    }
    fn run(&mut self, k: &Kernel, x: f32) -> [f32; OS] {
        self.0.push(x);
        std::array::from_fn(|p| dot(&k.phase[p], self.0.last(k.phase[p].len())))
    }
}
struct Down(Past<256, 512>);
impl Down {
    fn new() -> Self {
        Self(Past::new())
    }
    /// One output per four inputs; it lines up with the first of them.
    fn run(&mut self, k: &Kernel, x: [f32; OS]) -> f32 {
        self.0.push(x[0]);
        let y = dot(&k.all, self.0.last(k.all.len()));
        for v in &x[1..] {
            self.0.push(*v);
        }
        y
    }
}

/// Between-samples read, four points.
#[inline]
fn cubic(a: f32, c: f32, e: f32, g: f32, f: f32) -> f32 {
    c + 0.5 * f * (e - a + f * (2. * a - 5. * c + 4. * e - g + f * (3. * (c - e) + g - a)))
}

/// A chain of all-pass filters: it moves things in time and leaves the tone colour alone.
struct Smear {
    x: Vec<Vec<f32>>,
    y: Vec<Vec<f32>>,
    d: [f32; 4],
    n: usize,
    g: f32,
    i: usize,
}
impl Smear {
    fn new(sr: f32) -> Self {
        let len = ((sr * 0.026) as usize + 8).next_power_of_two();
        Self { x: vec![vec![0.; len]; 4], y: vec![vec![0.; len]; 4], d: [100.; 4], n: 0, g: 0.6, i: 0 }
    }
    fn set(&mut self, sr: f32, side: usize, tune: f32) {
        for b in self.x.iter_mut().chain(self.y.iter_mut()) {
            b.fill(0.);
        }
        if tune > 0. {
            // The note, a fifth, an octave; on the right a fourth and an octave and a fifth.
            let r = [[1., 1.4983, 2.], [1., 1.3348, 2.9966]][side];
            self.n = 3;
            self.g = 0.85;
            for h in 0..3 {
                self.d[h] = sr / (tune * r[h]);
            }
        } else {
            self.n = 4;
            self.g = 0.6;
            let ms = [[0.0031, 0.0072, 0.0127, 0.0211], [0.0037, 0.0066, 0.0139, 0.0197]][side];
            for h in 0..4 {
                self.d[h] = ms[h] * sr;
            }
        }
    }
    fn run(&mut self, mut s: f32) -> f32 {
        self.i += 1;
        for h in 0..self.n {
            let (x, y) = (&mut self.x[h], &mut self.y[h]);
            let m = x.len() - 1;
            let whole = self.d[h].floor();
            let (f, w) = (self.d[h] - whole, whole as usize);
            let at = |b: &[f32], k: usize| b[(self.i + b.len() - k) & m];
            let old = |b: &[f32]| cubic(at(b, w - 1), at(b, w), at(b, w + 1), at(b, w + 2), f);
            let o = tidy(self.g * s + old(x) - self.g * old(y));
            x[self.i & m] = s;
            y[self.i & m] = o;
            s = o;
        }
        s
    }
}

struct Order {
    first: Smear,
    second: Smear,
    up: [Up; 2],
    down: [Down; 2],
    pre: Low,
    post: Low,
}
impl Order {
    fn new(sr: f32) -> Self {
        Self { first: Smear::new(sr), second: Smear::new(sr), up: [Up::new(), Up::new()], down: [Down::new(), Down::new()], pre: Low::default(), post: Low::default() }
    }
    /// (smear then fold, fold then smear)
    fn run(&mut self, k: &Kernel, x: f32, drive: f32, e: f32, pre: f32) -> (f32, f32) {
        let x = self.pre.run(x, pre);
        let fold = |v: [f32; OS]| v.map(|s| 2. * e * (s / e * drive).sin());
        let s = self.first.run(x);
        let ab = self.down[0].run(k, fold(self.up[0].run(k, s)));
        let folded = self.down[1].run(k, fold(self.up[1].run(k, x)));
        (ab, self.second.run(folded))
    }
}

/// How much louder (dB, K-weighted) the sound gets at ORDER 0, 12.5, 25, ... 100 %, with TUNE off and
/// on; it is turned down by as much, and `Match` does the rest. Measured on the ear test's guitar, vocal and drums, with and
/// without WIND (examples/levels.rs).
const ORDER_DB: [[f32; 9]; 2] = [
    [0., -1.1, -1.7, -0.8, 0.1, 0.9, 1.6, 2.3, 2.9],
    [0., -1.1, -1.7, -1.1, -0.4, 0.3, 0.9, 1.6, 2.2],
];
fn order_level(k: f32, tuned: bool) -> f32 {
    let t = &ORDER_DB[tuned as usize];
    let x = k.clamp(0., 1.) * 8.;
    let i = (x as usize).min(7);
    10f32.powf(-(t[i] + (t[i + 1] - t[i]) * (x - i as f32)) / 20.)
}

/// Loudness weighting (BS.1770) at any sample rate: highs up a little, the lowest lows off.
#[derive(Clone, Copy)]
pub struct Weigh {
    b: [[f64; 3]; 2],
    a: [[f64; 2]; 2],
}
impl Weigh {
    pub fn new(sr: f32) -> Self {
        let w = |f: f64| (std::f64::consts::PI * f / sr as f64).tan();
        let (g, q, top) = (w(1_681.974_45), 0.707_175_24, 10f64.powf(3.999_843_85 / 20.));
        let mid = top.powf(0.499_666_774);
        let n = 1. + g / q + g * g;
        let (h, p) = (w(38.135_470_9), 0.500_327_04);
        let m = 1. + h / p + h * h;
        Self {
            b: [[(top + mid * g / q + g * g) / n, 2. * (g * g - top) / n, (top - mid * g / q + g * g) / n], [1., -2., 1.]],
            a: [[2. * (g * g - 1.) / n, (1. - g / q + g * g) / n], [2. * (h * h - 1.) / m, (1. - h / p + h * h) / m]],
        }
    }
    pub fn run(&self, z: &mut [[f64; 2]; 2], x: f32) -> f64 {
        let mut x = x as f64;
        for ((b, a), z) in self.b.iter().zip(&self.a).zip(z.iter_mut()) {
            let y = b[0] * x + z[0];
            z[0] = b[1] * x - a[0] * y + z[1];
            z[1] = b[2] * x - a[1] * y;
            x = y;
        }
        if z[1][1].abs() < 1e-30 { 0. } else { x }
    }
}

/// Keeps the output as loud as the dry sound. It compares the two over the last seconds, so hits and
/// steps keep their shape; it waits through silence, and listens faster for a moment when a setting
/// has changed.
struct Match {
    sr: f64,
    weigh: Weigh,
    z: [[[[f64; 2]; 2]; 2]; 2],
    /// Weighted power of dry and wet, and what they have in common (that decides how loud a MIX is).
    dry: f64,
    wet: f64,
    both: f64,
    now: f64,
    seen: f64,
    heard: f64,
    fresh: f64,
    last: Controls,
    tick: u32,
    goal: [f32; 2],
    /// For the wet sound, and for the mix of both.
    gain: [f32; 2],
}
impl Match {
    const LONG: f64 = 1.5;
    const SHORT: f64 = 0.15;

    fn new(sr: f32) -> Self {
        Self { sr: sr as f64, weigh: Weigh::new(sr), z: Default::default(), dry: 0., wet: 0., both: 0., now: 0., seen: 0., heard: 0., fresh: 0., last: Controls::default(), tick: 0, goal: [1.; 2], gain: [1.; 2] }
    }
    /// `wet` is the sound before `gain`. It learns nothing while ORDER fades to another note (`wait`).
    fn run(&mut self, dry: [f32; 2], wet: [f32; 2], channels: usize, c: &Controls, wait: bool) {
        let same = Controls { mix: self.last.mix, ..*c };
        if same != self.last {
            self.last = same;
            self.fresh = 4. * Self::SHORT * self.sr;
        }
        let (mut d, mut w, mut b) = (0., 0., 0.);
        for ch in 0..channels.min(2) {
            let x = self.weigh.run(&mut self.z[ch][0], dry[ch]);
            let y = self.weigh.run(&mut self.z[ch][1], wet[ch]);
            d += x * x;
            w += y * y;
            b += x * y;
        }
        self.now += (d - self.now) / (0.05 * self.sr);
        if !wait && self.now > 1e-9 && self.now > 1e-4 * self.dry {
            self.heard += 1.;
            self.fresh = (self.fresh - 1.).max(0.);
            self.seen = (self.seen + 1.).min(if self.fresh > 0. { Self::SHORT } else { Self::LONG } * self.sr);
            self.dry += (d - self.dry) / self.seen;
            self.wet += (w - self.wet) / self.seen;
            self.both += (b - self.both) / self.seen;
        }
        self.tick = (self.tick + 1) % 16;
        if self.tick == 0 && self.dry > 0. {
            // Not sure of anything in the first tenth of a second.
            let sure = (self.heard / (0.1 * self.sr)).min(1.);
            let g = (self.dry / self.wet.max(1e-3 * self.dry)).powf(0.5 * sure).clamp(0.18, 5.6);
            let m = c.mix as f64;
            let mixed = (1. - m).powi(2) * self.dry + (m * g).powi(2) * self.wet + 2. * m * (1. - m) * g * self.both;
            // At full MIX there is only the wet sound, and it is matched already.
            let all = if m >= 1. { 1. } else { (self.dry / mixed.max(0.25 * self.dry)).powf(0.5 * sure) };
            self.goal = [g as f32, all as f32];
        }
        let a = (1. / (0.02 * self.sr)) as f32;
        for (g, to) in self.gain.iter_mut().zip(self.goal) {
            *g = if (to - *g).abs() < 1e-5 { to } else { *g + (to - *g) * a };
        }
    }
}

// ---------------------------------------------------------------- the engine

#[derive(Clone, Copy, Default)]
struct Mark {
    at: i64,
    /// Where the crossing really is, up to one sample before `at`.
    exact: f64,
    loud: f32,
    beat: f64,
}

#[derive(Clone, Copy, Default)]
struct Cycle {
    start: Mark,
    len: f64,
    w: [Winding; 2],
}

const MARKS: usize = 64;

pub struct Engine {
    sr: f32,
    k: Kernel,
    x: [Vec<f32>; 2],
    n: i64,
    // Finding the cycles.
    low: Low,
    low_g: f32,
    last_low: f32,
    low_env: Follow,
    armed: bool,
    loud: Follow,
    peak: Follow,
    marks: [Mark; MARKS],
    found: usize,
    used: usize,
    cur: Cycle,
    prev: Cycle,
    joined: i64,
    // Lengths in samples.
    longest: i64,
    shortest: i64,
    join: i64,
    delay: i64,
    down: [Down; 2],
    // ORDER.
    order: [Order; 2],
    square: f64,
    seen: f64,
    tune: f32,
    duck: f32,
    /// Fades the sound into ORDER's emptied lines, or its edge would come back as an echo.
    feed: f32,
    awake: bool,
    level: f32,
    matched: Match,
    wound: [[f32; LINE]; 2],
    k_smooth: f32,
    /// What the window shows: the two orders on the left, and a cycle's length when one starts.
    pub scope: (f32, f32),
    pub started: Option<f32>,
}

impl Engine {
    pub fn latency_for(sr: f32) -> usize {
        Self::wind_delay(sr) as usize + FIR_WOUND + FIR_ORDER
    }
    fn wind_delay(sr: f32) -> i64 {
        (MAX_CYCLE * sr) as i64 + (JOIN * sr) as i64 + 4
    }

    pub fn new(sr: f32) -> Self {
        let delay = Self::wind_delay(sr);
        let len = (delay as usize * 3).next_power_of_two();
        let mut e = Self {
            sr,
            k: Kernel::new(),
            x: [vec![0.; len], vec![0.; len]],
            n: 0,
            low: Low::default(),
            low_g: low_g(350., sr),
            last_low: 0.,
            low_env: Follow::new(sr, 0.002, 0.06),
            armed: false,
            loud: Follow::new(sr, 0.002, 0.05),
            peak: Follow::new(sr, 0.01, 4.),
            marks: [Mark::default(); MARKS],
            found: 0,
            used: 0,
            cur: Cycle::default(),
            prev: Cycle::default(),
            joined: 0,
            longest: (MAX_CYCLE * sr) as i64,
            shortest: (MIN_CYCLE * sr) as i64,
            join: (JOIN * sr) as i64,
            delay,
            down: [Down::new(), Down::new()],
            order: [Order::new(sr), Order::new(sr)],
            square: 0.,
            seen: 0.,
            tune: -1.,
            duck: 0.,
            feed: 0.,
            awake: false,
            level: 1.,
            matched: Match::new(sr),
            wound: [[0.; LINE]; 2],
            k_smooth: 0.,
            scope: (0., 0.),
            started: None,
        };
        e.marks[0] = Mark::default();
        e.found = 1;
        e
    }

    pub fn reset(&mut self) {
        let (tune, k) = (self.tune, self.k_smooth);
        // The loudness it has learnt still holds when the song starts again.
        let matched = std::mem::replace(&mut self.matched, Match::new(self.sr));
        *self = Self::new(self.sr);
        self.matched = Match { z: Default::default(), now: 0., ..matched };
        if tune >= 0. {
            self.retune(tune);
            self.k_smooth = k;
            self.awake = k > 0.;
            self.level = order_level(k, tune > 0.);
            self.duck = 1.;
            self.feed = 1.;
        }
    }

    /// Start with these controls, without fading in from others.
    pub fn settle(&mut self, c: &Controls) {
        self.matched = Match { last: *c, ..Match::new(self.sr) };
        self.retune(c.tune);
        self.k_smooth = c.order;
        self.awake = c.order > 0.;
        self.level = order_level(c.order, c.tune > 0.);
        self.duck = 1.;
        self.feed = 1.;
    }

    fn retune(&mut self, tune: f32) {
        self.tune = tune;
        for (side, o) in self.order.iter_mut().enumerate() {
            o.first.set(self.sr, side, tune);
            o.second.set(self.sr, side, tune);
            // Nothing of the old note may reach the emptied lines.
            o.up = [Up::new(), Up::new()];
            o.down = [Down::new(), Down::new()];
            o.pre = Low::default();
            o.post = Low::default();
        }
    }

    /// The dry sound, in time with the output.
    pub fn dry(&self, ch: usize) -> f32 {
        let b = &self.x[ch.min(1)];
        b[(self.n - 1 - self.delay - (FIR_WOUND + FIR_ORDER) as i64) as usize & (b.len() - 1)]
    }

    /// How the cycle being played is wound, on the left.
    pub fn winding(&self) -> &Winding {
        &self.cur.w[0]
    }

    fn at(&self, ch: usize, p: f64) -> f32 {
        let b = &self.x[ch];
        let m = b.len() - 1;
        let k = p.floor();
        let (i, f) = (k as i64, (p - k) as f32);
        let g = |j: i64| b[j as usize & m];
        cubic(g(i - 1), g(i), g(i + 1), g(i + 2), f)
    }

    fn play(&self, c: &Cycle, side: usize, t: f64) -> f32 {
        let u = ((t - c.start.exact) / c.len) as f32;
        let v = c.w[side].read(u) as f64;
        let y = self.at(side, c.start.exact + v * c.len);
        if v < 0.7 {
            return y;
        }
        // The end of the cycle turns into what came before its start, so it closes.
        let s = ((v - 0.7) / 0.3) as f32;
        let s = s * s * (3. - 2. * s);
        y + s * (self.at(side, c.start.exact + (v - 1.) * c.len) - y)
    }

    fn listen(&mut self, x: [f32; 2], beat: f64) {
        let m = self.x[0].len() - 1;
        for ch in 0..2 {
            self.x[ch][self.n as usize & m] = x[ch];
        }
        let mid = 0.5 * (x[0] + x[1]);
        let env = self.loud.run(mid);
        // The loudest of the last seconds counts as full.
        let peak = self.peak.run(env).max(1e-4);
        let l = self.low.run(mid, self.low_g);
        let e = self.low_env.run(l);
        if l < -0.12 * e {
            self.armed = true;
        }
        let last = self.marks[(self.found - 1) % MARKS];
        let since = self.n - last.at;
        let crossed = self.armed && self.last_low < 0. && l >= 0. && since > self.shortest;
        if crossed || since >= self.longest {
            let back = if self.last_low < 0. && l >= 0. { (l / (l - self.last_low)) as f64 } else { 0. };
            self.marks[self.found % MARKS] = Mark { at: self.n, exact: self.n as f64 - back, loud: env / peak, beat };
            self.found += 1;
            self.armed = false;
        }
        self.last_low = l;
        self.n += 1;
    }

    pub fn process(&mut self, x: [f32; 2], channels: usize, c: &Controls, beat: f64) -> [f32; 2] {
        self.listen(x, beat);
        let t = self.n - 1 - self.delay;
        self.started = None;
        if t < 0 {
            return [0.; 2];
        }
        // The next cycle starts: its end is already known, since the delay is longer than any cycle.
        if self.used + 1 < self.found && t >= self.marks[self.used % MARKS].at {
            let (a, b) = (self.marks[self.used % MARKS], self.marks[(self.used + 1) % MARKS]);
            self.prev = self.cur;
            self.cur = Cycle { start: a, len: b.exact - a.exact, w: [Winding::new(c, 0, a.beat, a.loud), Winding::new(c, 1, a.beat, a.loud)] };
            self.used += 1;
            self.joined = t;
            self.started = Some(self.cur.len as f32);
        }
        let fade = (t - self.joined) as f32;
        let joining = fade < self.join as f32 && self.prev.len > 0.;
        // ORDER's level reference: how loud the sound has been over about a second and a half. It waits
        // through silence, so the first note after a pause isn't treated differently.
        let mid = 0.5 * (x[0] as f64 + x[1] as f64);
        if self.loud.e > 1e-4 && (self.loud.e as f64) > 0.05 * self.square.sqrt() {
            self.seen = (self.seen + 1.).min(1.5 * self.sr as f64);
            self.square += (mid * mid - self.square) / self.seen;
        }
        let e = (self.square.sqrt() as f32).max(1e-4);
        // A new note for ORDER: fade it out, change, fade back.
        let step = 1. / (0.008 * self.sr);
        if c.tune != self.tune {
            self.duck -= step;
            if self.duck <= 0. {
                self.retune(c.tune);
                self.duck = 0.;
                self.feed = 0.;
            }
        } else {
            // Not before the resamplers have let go of the old note.
            self.duck = if self.feed > 0.3 { (self.duck + step).min(1.) } else { 0. };
        }
        self.k_smooth += (c.order - self.k_smooth) * (1. / (0.01 * self.sr)).min(1.);
        if c.order == 0. && self.k_smooth < 1e-4 {
            self.k_smooth = 0.;
        }
        let k = self.k_smooth;
        // At zero ORDER sleeps; it wakes up with empty lines, and fades in.
        let awake = k > 0.;
        if awake && !self.awake {
            self.retune(c.tune);
            self.duck = 0.;
            self.feed = 0.;
        }
        self.awake = awake;
        self.feed = (self.feed + step).min(1.);
        let feed = self.feed * self.feed * (3. - 2. * self.feed);
        // Tightly wound sound is bright: ORDER then takes less of the top, as in the starred clips.
        let tightest = self.cur.w[0].spots.iter().fold(0f32, |a, s| a.max(s.r));
        // Restarted and turned round cycles are as bright.
        let tight = if c.read == Read::Spots { (tightest / 0.45).min(1.) } else { 1. };
        let top = low_g(9_000. - 4_000. * tight, self.sr);
        let pre = low_g(20_000. - 15_000. * tight, self.sr);
        let gain = (k / 0.4).min(1.) * self.duck;
        self.level += (order_level(k, self.tune > 0.) - self.level) * (1. / (0.01 * self.sr));
        let level = self.level;
        let slot = self.n as usize % LINE;
        let (mut wet, mut dry) = ([0f32; 2], [0f32; 2]);
        for side in 0..channels.min(2) {
            dry[side] = self.dry(side);
            let mut w = [0f32; OS];
            for (j, w) in w.iter_mut().enumerate() {
                let q = t as f64 + j as f64 / OS as f64;
                let one = |c: &Cycle| {
                    let a = c.w[side].amount();
                    if a >= 1. { self.play(c, side, q) } else { let d = self.at(side, q); d + a * (self.play(c, side, q) - d) }
                };
                *w = one(&self.cur);
                if joining {
                    let f = (fade + j as f32 / OS as f32) / self.join as f32;
                    let f = f * f * (3. - 2. * f);
                    *w = one(&self.prev) * (1. - f) + *w * f;
                }
            }
            let y = self.down[side].run(&self.k, w);
            self.wound[side][slot] = y;
            let late = self.wound[side][(slot + LINE - FIR_ORDER) % LINE];
            if !awake {
                if side == 0 {
                    self.scope = (late, late);
                }
                wet[side] = late;
                continue;
            }
            let (ab, ba) = self.order[side].run(&self.k, y * feed, 0.5 + 1.1 * k, e, pre);
            let left = self.order[side].post.run(ab - ba, top);
            if side == 0 {
                self.scope = (late * (1. - k) + ab * k, late * (1. - k) + ba * k);
            }
            wet[side] = (late * (1. - k * self.duck) + left * gain) * level;
        }
        self.matched.run(dry, wet, channels, c, awake && (self.duck < 1. || self.feed < 1.));
        let [g, all] = self.matched.gain;
        let mut out: [f32; 2] = std::array::from_fn(|i| dry[i] * (1. - c.mix) * all + ceiling(wet[i] * g * all) * c.mix);
        if channels < 2 {
            out[1] = out[0];
        }
        out
    }
}

/// Straight up to 0.8, then bends so it never passes 1.
fn ceiling(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 { x } else { x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::Rng;
    const SR: f32 = 48_000.;

    fn run_at(sr: f32, c: &Controls, x: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        let mut e = Engine::new(sr);
        e.settle(c);
        (0..n).map(|i| e.process([x(i); 2], 2, c, i as f64 * 2. / sr as f64)).collect()
    }
    fn run(c: &Controls, x: impl Fn(usize) -> f32, n: usize) -> Vec<[f32; 2]> {
        run_at(SR, c, x, n)
    }
    fn saw(f: f32) -> impl Fn(usize) -> f32 {
        move |i| (1..40).map(|k| (TAU * (f * k as f32 * i as f32 / SR).fract()).sin() / k as f32).sum::<f32>() * 0.25
    }
    fn db(x: f32) -> f32 {
        20. * x.max(1e-12).log10()
    }
    fn rms(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0f64, 0), |(s, n), x| (s + (x as f64).powi(2), n + 1));
        (s / n as f64).sqrt() as f32
    }

    #[test]
    fn nothing_turned_up_is_the_dry_sound_and_the_delay_is_reported_right() {
        for sr in [44_100., 48_000., 96_000., 192_000.] {
            let c = Controls { wind: 0., spots: 1, ..Default::default() };
            let x = |i: usize| 0.4 * (TAU * (437. * i as f32 / sr).fract()).sin() + 0.2 * (TAU * (5_000. * i as f32 / sr).fract()).sin();
            let late = Engine::latency_for(sr);
            let y = run_at(sr, &c, x, 30_000);
            let off = rms((20_000..30_000).map(|i| y[i][0] - x(i - late)));
            println!("{sr}: {:.1} dB off, {late} samples ({:.1} ms) late", db(off), 1000. * late as f32 / sr);
            assert!(db(off) < -55.);
            // MIX at 0 is exact.
            let y = run_at(sr, &Controls { mix: 0., order: 1., ..Default::default() }, x, 20_000);
            assert!((10_000..20_000).all(|i| y[i][0] == x(i - late)));
        }
    }

    #[test]
    fn a_steady_note_keeps_its_pitch_however_it_is_wound() {
        for (spots, both) in [(1, false), (2, false), (3, false), (2, true), (3, true)] {
            let c = Controls { spots, both, wind: 1., ..Default::default() };
            let y: Vec<f32> = run(&c, saw(120.), 60_000).iter().map(|v| v[0]).skip(12_000).collect();
            // 400 samples a cycle: whatever does not repeat is not on the note.
            let moved = rms((400..y.len()).map(|i| y[i] - y[i - 400])) / rms(y.iter().copied());
            println!("{spots} {both}: {:.1} dB does not repeat", db(moved));
            assert!(db(moved) < -30., "{spots} {both}: {} dB", db(moved));
        }
    }

    #[test]
    fn every_spot_winds_once_and_backwards_twice() {
        for (spots, both, turns) in [(1, false, 1.), (2, false, 2.), (3, false, 3.), (1, true, -1.), (2, true, 0.), (3, true, 1.)] {
            let w = Winding::new(&Controls { spots, both, wind: 0.9, ..Default::default() }, 0, 0., 1.);
            let mut sum = 0f32;
            for i in 0..4000 {
                let d = w.read((i + 1) as f32 / 4000.) - w.read(i as f32 / 4000.);
                sum += d - d.round();
            }
            assert!((sum - turns).abs() < 1e-2, "{spots} {both}: {sum}");
        }
    }

    #[test]
    fn silence_in_silence_out_and_nothing_goes_over() {
        let mut rng = Rng::new(7);
        let noise: Vec<f32> = (0..48_000).map(|_| rng.bipolar()).collect();
        for (spots, tune) in [(1, 0.), (3, 0.), (3, 110.), (2, 41.2), (2, 440.)] {
            let c = Controls { wind: 1., hits: 1., order: 1., spots, tune, rate: 0.25, steps: true, both: spots == 2, tight: [1.; 3], ..Default::default() };
            assert!(run(&c, |_| 0., 20_000).iter().all(|y| *y == [0.; 2]));
            let y = run(&c, |i| if i < 48_000 { noise[i] * 1.5 } else { 0. }, 48_000 * 6);
            assert!(y.iter().all(|v| v.iter().all(|s| s.abs() <= 1.)));
            let tail = y[48_000 * 5..].iter().fold(0f32, |a, v| a.max(v[0].abs()));
            println!("{spots} spots, {tune} Hz: tail after 4 s {:.0} dB", db(tail));
            assert!(tail < 1e-6);
        }
    }

    #[test]
    fn it_stays_as_loud_as_the_dry_sound_and_gets_there_quickly_after_a_change() {
        let x = saw(120.);
        let all = [
            Controls { wind: 0., spots: 1, ..Default::default() },
            Controls { spots: 1, wind: 1., tight: [1.; 3], ..Default::default() },
            Controls { spots: 2, both: true, wind: 0.6, ..Default::default() },
            Controls { spots: 3, both: true, steps: true, rate: 0.25, wind: 1., ..Default::default() },
            Controls { order: 1., tune: 110., rate: 4., ..Default::default() },
            Controls { order: 1., spots: 1, wind: 0., ..Default::default() },
            Controls { mix: 0.5, order: 1., ..Default::default() },
            Controls { mix: 0.5, wind: 1., hits: 0.5, ..Default::default() },
        ];
        let weigh = Weigh::new(SR);
        std::thread::scope(|s| for a in all {
            let (x, weigh) = (&x, &weigh);
            s.spawn(move || for b in all {
                let mut e = Engine::new(SR);
                e.settle(&a);
                let (mut z, mut p) = ([[[0f64; 2]; 2]; 2], [[0f64; 2]; 2]);
                for i in 0..168_000 {
                    let y = e.process([x(i); 2], 2, if i < 96_000 { &a } else { &b }, i as f64 / 24_000.)[0];
                    let v = [weigh.run(&mut z[0], e.dry(0)), weigh.run(&mut z[1], y)];
                    // The second before the change, and the one that starts half a second after it.
                    let part = match i { 48_000..96_000 => 0, 120_000.. => 1, _ => continue };
                    p[part][0] += v[0] * v[0];
                    p[part][1] += v[1] * v[1];
                }
                for (part, p) in p.iter().enumerate() {
                    let off = 10. * (p[1] / p[0]).log10();
                    assert!(off.abs() < 1., "{off:.1} dB, part {part}: {a:?} then {b:?}");
                }
            });
        });
    }

    #[test]
    fn turning_things_while_it_plays_does_not_click() {
        // The largest second difference while knobs move, against the same sound with them still.
        // Quiet enough to stay under the ceiling, which bends peaks whether anything moves or not.
        let x = |i: usize| 0.15 * (TAU * (110. * i as f32 / SR).fract()).sin();
        let bend = |y: &[[f32; 2]]| y.windows(3).map(|w| (w[2][0] - 2. * w[1][0] + w[0][0]).abs()).fold(0f32, f32::max);
        let base = Controls { wind: 0.5, order: 0.6, spots: 1, ..Default::default() };
        let plain = Controls { order: 0., ..base };
        // A new shape under ORDER is folded together with the old one for a moment, which makes its
        // peaks (not its edges) sharper than either: that gets more room.
        for (name, base, other, room) in [
            ("tune", base, Controls { tune: 110., ..base }, 2.5),
            ("order asleep", base, Controls { order: 0., ..base }, 2.5),
            ("order", base, Controls { order: 1., ..base }, 2.5),
            ("wind", plain, Controls { wind: 0.7, ..plain }, 2.),
            ("wind under order", base, Controls { wind: 0.7, ..base }, 4.),
            ("spots", plain, Controls { spots: 2, ..plain }, 2.),
            ("both", plain, Controls { both: true, spots: 2, ..plain }, 2.),
            ("spots under order", base, Controls { spots: 2, ..base }, 4.),
            ("both under order", base, Controls { both: true, spots: 2, ..base }, 4.),
        ] {
            let still = bend(&run(&base, x, 96_000)[20_000..]);
            let worst = bend(&run(&other, x, 96_000)[20_000..]).max(still);
            let mut e = Engine::new(SR);
            e.settle(&base);
            let y: Vec<_> = (0..96_000).map(|i| e.process([x(i); 2], 2, if i % 24_000 < 12_000 { &base } else { &other }, 0.)).collect();
            let moving = bend(&y[20_000..]);
            println!("{name}: moving {moving:.5}, still {worst:.5}");
            assert!(moving < worst * room, "{name} clicks: {moving} against {worst}");
        }
    }
}
