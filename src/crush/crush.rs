//! The crusher, from the 2026-12-16 ear test (NAPKIN "BITCRUSH · signature", rounds 1 and 2;
//! Python in ~/Documents/bitcrush-ear-tests).
//!
//! Two types:
//! - **Codec**: an adaptive (IMA-style) ADPCM codec with 4, 3 or 2 bits a sample, encoded and
//!   decoded at its own rate and held in between. The step size follows the sound, so quiet
//!   parts keep detail and loud parts get coarse steps. Starred at 4 bit 16 kHz, 3 bit 11 kHz
//!   and 2 bit 8 kHz.
//! - **Bits**: plain mid-tread bit depth (0 stays 0) at a sample-and-hold rate. Starred at 2 bits.
//!
//! Rate is free (Hz) or synced: every 1/16 the rate steps through the round-1 SYNCED pattern,
//! scaled so that Rate = 24 kHz is the starred pattern.
//! Then Tone (a 4-pole low-pass on the crushed sound, as in the ear test), a 20 Hz DC block,
//! Mix and Output.
//!
//! Silence in, silence out: a gate on the input fades the crushed sound out when the input has
//! been silent for 60 ms, then clears the codec, so it never hums at −80 dB on its own.

use super::dsp::{Biquad, Kind};

/// The IMA ADPCM step sizes (in 16-bit units).
pub const STEPS: [f32; 89] = [
    7., 8., 9., 10., 11., 12., 13., 14., 16., 17., 19., 21., 23., 25., 28., 31., 34., 37., 41., 45., 50., 55., 60., 66., 73., 80., 88., 97., 107., 118., 130., 143., 157.,
    173., 190., 209., 230., 253., 279., 307., 337., 371., 408., 449., 494., 544., 598., 658., 724., 796., 876., 963., 1060., 1166., 1282., 1411., 1552., 1707., 1878., 2066.,
    2272., 2499., 2749., 3024., 3327., 3660., 4026., 4428., 4871., 5358., 5894., 6484., 7132., 7845., 8630., 9493., 10442., 11487., 12635., 13899., 15289., 16818.,
    18500., 20350., 22385., 24623., 27086., 29794., 32767.,
];

/// Round 1's SYNCED pattern (Hz, one per 1/16), the starred one at Rate = 24 kHz.
pub const SYNC_PATTERN: [f32; 8] = [24000., 3000., 12000., 6000., 24000., 2000., 8000., 4000.];
pub const SYNC_REF: f32 = 24000.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Codec,
    Bits,
}

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub kind: Type,
    /// Codec: 2..=4. Bits: 1..=16.
    pub bits: u32,
    /// Hold / codec rate in Hz; at or above the sample rate there is no hold.
    pub rate: f32,
    /// Synced: the rate steps per 1/16 (see `SYNC_PATTERN`).
    pub sync: bool,
    /// Input gain into the crusher (linear); taken back out after it.
    pub drive: f32,
    /// Tone low-pass in Hz; at or above `TONE_OPEN` there is no filter.
    pub tone: f32,
    /// 0..1, crushed share.
    pub mix: f32,
    /// Output gain (linear).
    pub output: f32,
}

pub const TONE_OPEN: f32 = 19_900.;

/// One channel's ADPCM codec.
#[derive(Clone, Default)]
pub struct Codec {
    pred: f32,
    idx: usize,
}

impl Codec {
    /// Encodes and decodes one sample (`x` in −1..1) with `bits` (2..=4) a sample.
    #[inline]
    pub fn run(&mut self, x: f32, bits: u32) -> f32 {
        let l = 1i32 << (bits.clamp(2, 4) - 1);
        let s = x.clamp(-1., 1.) * 32767.;
        let st = STEPS[self.idx];
        let mut d = s - self.pred;
        let neg = d < 0.;
        if neg {
            d = -d;
        }
        let q = ((d * l as f32 / (2. * st)).min((l - 1) as f32)) as i32;
        let diff = 2. * st * (q as f32 + 0.5) / l as f32;
        self.pred = (if neg { self.pred - diff } else { self.pred + diff }).clamp(-32768., 32767.);
        let a = if q < l / 2 { -1 } else { 2 * (q - l / 2 + 1) };
        self.idx = (self.idx as i32 + a).clamp(0, 88) as usize;
        self.pred / 32767.
    }

    /// The step size now, in −1..1 units (the window's band).
    pub fn step(&self) -> f32 {
        STEPS[self.idx] / 32767.
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Mid-tread bit depth: 0 stays 0.
#[inline]
pub fn bits(x: f32, b: u32) -> f32 {
    let l = (1u32 << (b.clamp(1, 16) - 1)) as f32;
    ((x * l).round() / l).clamp(-1., 1.)
}

#[derive(Clone)]
struct Channel {
    codec: Codec,
    /// Hold phase (0..1, a new sample at 1).
    ph: f32,
    held: f32,
    tone: [Biquad; 2],
    dc_x: f32,
    dc_y: f32,
}

impl Channel {
    fn new() -> Self {
        Self { codec: Codec::default(), ph: 1., held: 0., tone: [Biquad::flat(), Biquad::flat()], dc_x: 0., dc_y: 0. }
    }
    fn reset(&mut self) {
        self.codec.reset();
        self.ph = 1.;
        self.held = 0.;
        self.tone.iter_mut().for_each(Biquad::reset);
        self.dc_x = 0.;
        self.dc_y = 0.;
    }
}

/// What the window shows of the last sample.
#[derive(Clone, Copy, Default)]
pub struct Now {
    /// The codec's step size (left), 0 for Bits.
    pub step: f32,
    /// The rate running now, Hz.
    pub rate: f32,
    /// The crushed sample held now (left, before Tone and Mix), in input units.
    pub held: f32,
}

pub struct Engine {
    sr: f32,
    ch: [Channel; 2],
    tone_hz: f32,
    /// Gate: how long the input has been silent, and the crushed sound's gain.
    quiet: u32,
    gate: f32,
    /// The codec has been cleared in this silence.
    cleared: bool,
    pub now: Now,
}

/// Below this the input counts as silent (−100 dBFS).
const SILENT: f32 = 1e-5;

impl Engine {
    pub fn new(sr: f32) -> Self {
        Self { sr, ch: [Channel::new(), Channel::new()], tone_hz: 0., quiet: u32::MAX / 2, gate: 0., cleared: true, now: Now::default() }
    }

    pub fn reset(&mut self) {
        self.ch.iter_mut().for_each(Channel::reset);
        self.quiet = u32::MAX / 2;
        self.gate = 0.;
        self.cleared = true;
    }

    fn set_tone(&mut self, hz: f32) {
        if (hz - self.tone_hz).abs() < 0.5 {
            return;
        }
        self.tone_hz = hz;
        for c in &mut self.ch {
            if hz >= TONE_OPEN {
                c.tone = [Biquad::flat(), Biquad::flat()];
            } else {
                // 4-pole Butterworth, as the ear test's scipy butter(4).
                for (b, q) in c.tone.iter_mut().zip([0.541_196_1, 1.306_563]) {
                    b.set(Kind::Lp, self.sr, hz, q, 0.);
                }
            }
        }
    }

    /// The rate for this sample: free, or the sync pattern at the 1/16 `step`.
    pub fn rate_for(c: &Controls, step: usize) -> f32 {
        if c.sync {
            SYNC_PATTERN[step % SYNC_PATTERN.len()] * c.rate / SYNC_REF
        } else {
            c.rate
        }
    }

    /// One frame. `n` = channels worked out (1 copies left to right). `step` = the 1/16 now.
    pub fn process(&mut self, x: [f32; 2], n: usize, c: &Controls, step: usize) -> [f32; 2] {
        self.set_tone(c.tone);
        let rate = Self::rate_for(c, step);
        self.now.rate = rate.min(self.sr);
        let adv = rate / self.sr;

        // gate on the input: closed once every sample for 60 ms has been under −100 dBFS
        let lvl = x[0].abs().max(if n > 1 { x[1].abs() } else { 0. });
        if lvl > SILENT {
            self.quiet = 0;
        } else {
            self.quiet = self.quiet.saturating_add(1);
        }
        let open = self.quiet < (0.06 * self.sr) as u32;
        let target = if open { 1. } else { 0. };
        self.gate += (target - self.gate) * (1. - (-1. / (0.01 * self.sr)).exp());
        if !open && self.gate < 1e-4 {
            self.gate = 0.;
            if !self.cleared {
                self.ch.iter_mut().for_each(Channel::reset);
                self.cleared = true;
            }
        } else {
            self.cleared = false;
        }

        let mut y = [0f32; 2];
        for i in 0..n.min(2) {
            let ch = &mut self.ch[i];
            let v = x[i] * c.drive;
            if adv >= 1. {
                ch.ph = 1.;
                ch.held = match c.kind {
                    Type::Codec => ch.codec.run(v, c.bits),
                    Type::Bits => bits(v, c.bits),
                };
            } else {
                ch.ph += adv;
                if ch.ph >= 1. {
                    ch.ph -= ch.ph.floor();
                    ch.held = match c.kind {
                        Type::Codec => ch.codec.run(v, c.bits),
                        Type::Bits => bits(v, c.bits),
                    };
                }
            }
            let mut w = ch.held / c.drive;
            for b in &mut ch.tone {
                w = b.run(w);
            }
            // 20 Hz DC block
            let r = 1. - std::f32::consts::TAU * 20. / self.sr;
            let d = w - ch.dc_x + r * ch.dc_y;
            ch.dc_x = w;
            ch.dc_y = d;
            let wet = d * self.gate;
            y[i] = ((1. - c.mix) * x[i] + c.mix * wet) * c.output;
            if !y[i].is_finite() {
                ch.reset();
                y[i] = 0.;
            }
        }
        if n < 2 {
            y[1] = y[0];
        }
        self.now.held = self.ch[0].held / c.drive * self.gate;
        self.now.step = if c.kind == Type::Codec { self.ch[0].codec.step() / c.drive } else { 0. };
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctl(kind: Type, bits: u32, rate: f32, tone: f32) -> Controls {
        Controls { kind, bits, rate, sync: false, drive: 1., tone, mix: 1., output: 1. }
    }

    fn sine(t: u32) -> f32 {
        0.6 * (std::f32::consts::TAU * 220. * t as f32 / 48_000.).sin()
    }

    #[test]
    fn silence_in_silence_out() {
        for c in [ctl(Type::Codec, 2, 8000., 3800.), ctl(Type::Codec, 4, 16000., 7500.), ctl(Type::Bits, 2, 48000., 20000.)] {
            let mut e = Engine::new(48_000.);
            for t in 0..48_000 {
                e.process([sine(t), sine(t)], 2, &c, 0);
            }
            let mut tail = 0f32;
            for t in 0..48_000 {
                let y = e.process([0., 0.], 2, &c, 0);
                if t > 9_600 {
                    tail = tail.max(y[0].abs()).max(y[1].abs());
                }
            }
            assert_eq!(tail, 0., "{:?} {} bit hums in silence", c.kind, c.bits);
        }
    }

    #[test]
    fn codec_follows_a_sine() {
        for b in [2, 3, 4] {
            let c = ctl(Type::Codec, b, 16000., TONE_OPEN);
            let mut e = Engine::new(48_000.);
            let (mut err, mut sig) = (0f32, 0f32);
            for t in 0..48_000 {
                let y = e.process([sine(t), sine(t)], 2, &c, 0);
                if t > 4_800 {
                    // the hold delays by up to one codec sample
                    let r = sine(t.saturating_sub(2));
                    err += (y[0] - r).powi(2);
                    sig += r * r;
                }
            }
            let snr = 10. * (sig / err).log10();
            assert!(snr > [0., 0., 3., 6., 10.][b as usize], "{b} bit: SNR {snr:.1} dB");
        }
    }

    #[test]
    fn bits_are_mid_tread() {
        assert_eq!(bits(0., 2), 0.);
        assert_eq!(bits(0.2, 2), 0.);
        assert_eq!(bits(0.3, 2), 0.5);
        assert_eq!(bits(-0.9, 2), -1.);
        assert_eq!(bits(1.0, 1), 1.);
    }

    #[test]
    fn sync_steps_the_rate() {
        let mut c = ctl(Type::Bits, 8, 24000., TONE_OPEN);
        c.sync = true;
        assert_eq!(Engine::rate_for(&c, 0), 24000.);
        assert_eq!(Engine::rate_for(&c, 5), 2000.);
        c.rate = 12000.;
        assert_eq!(Engine::rate_for(&c, 1), 1500.);
    }

    #[test]
    fn mono_copies_left() {
        let c = ctl(Type::Codec, 3, 11025., 5000.);
        let mut e = Engine::new(44_100.);
        for t in 0..10_000 {
            let y = e.process([sine(t), 0.], 1, &c, 0);
            assert_eq!(y[0], y[1]);
            assert!(y[0].is_finite());
        }
    }
}
