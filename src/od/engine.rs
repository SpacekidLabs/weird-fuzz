//! The effect around the two engines, per channel: 4x (Low) or 8x (High) up, then the diode circuit and the odd
//! harmonics side by side (Blend between them), down again, a DC block, Tone, then Mix against the
//! dry sound delayed by the same latency, and Output.

use super::diode::{harmonics, Clipper, Oversampler, Quality, Side, LATENCY, MAX_OS};
use super::dsp::{Biquad, Kind};

#[derive(Clone, Copy, Debug)]
pub struct Controls {
    pub up: Side,
    pub down: Side,
    /// Gain into the diodes.
    pub drive: f32,
    /// Volts added before the diodes (taken out again after).
    pub bias: f32,
    /// 3rd, 5th, 7th, 9th, 11th, 0..1.
    pub levels: [f32; 5],
    /// Gain into the harmonics.
    pub h_drive: f32,
    /// 0 = all diode, 1 = all harmonics.
    pub blend: f32,
    /// Hz.
    pub tone: f32,
    /// 0..1
    pub mix: f32,
    /// Gain.
    pub output: f32,
}

struct Channel {
    os: Oversampler,
    clip: Clipper,
    dc_x: f32,
    dc_y: f32,
    tone: Biquad,
    dry: [f32; LATENCY],
    pos: usize,
}

impl Channel {
    fn new() -> Self {
        Self { os: Oversampler::default(), clip: Clipper::default(), dc_x: 0., dc_y: 0., tone: Biquad::flat(), dry: [0.; LATENCY], pos: 0 }
    }

    fn reset(&mut self) {
        self.os.reset();
        self.clip.reset();
        self.dc_x = 0.;
        self.dc_y = 0.;
        self.tone.reset();
        self.dry = [0.; LATENCY];
    }
}

pub struct Engine {
    sr: f32,
    ch: [Channel; 2],
    dc_r: f32,
    tone_hz: f32,
    /// The diode output scaled to about ±0.5 (from the two knees), near a full-scale input's level.
    norm: f32,
    quality: Quality,
    /// Auto-gain: scales the fuzzed sound only (1 = as it is), before Mix. See `autogain`.
    pub trim: f32,
    /// What the window draws: the output as it would be without the auto-gain, so the wave shows
    /// how hard the diodes clip (the sound itself is trimmed). Per channel, from the last frame.
    pub shown: [f32; 2],
    trim_step: f32,
    trim_left: usize,
}

impl Engine {
    pub fn new(sample_rate: f32) -> Self {
        Self { sr: sample_rate, ch: [Channel::new(), Channel::new()], dc_r: 1. - std::f32::consts::TAU * 10. / sample_rate, tone_hz: 0., norm: 1., quality: Quality::Low, trim: 1., shown: [0.; 2], trim_step: 0., trim_left: 0 }
    }

    pub fn reset(&mut self) {
        for c in &mut self.ch {
            c.reset();
        }
    }

    /// Low (4x) or High (8x) oversampling. Both have the same latency, so only the filters change.
    pub fn set_quality(&mut self, q: Quality) {
        if q != self.quality {
            self.quality = q;
            for ch in &mut self.ch {
                ch.os = Oversampler::new(q);
            }
        }
    }

    /// Call once per block (or when the controls move): sets Tone and the level scaling.
    pub fn prepare(&mut self, c: &Controls) {
        if (c.tone - self.tone_hz).abs() > 1. {
            self.tone_hz = c.tone;
            for ch in &mut self.ch {
                ch.tone.set(Kind::Lp, self.sr, c.tone, 0.707, 0.);
            }
        }
        self.norm = 1. / (c.up.kind.knee() + c.down.kind.knee());
    }

    /// Moves the auto-gain to `gain` in a straight line over `over` frames (no steps when knobs move).
    pub fn set_trim(&mut self, gain: f32, over: usize) {
        if over == 0 {
            self.trim = gain;
            self.trim_left = 0;
        } else {
            self.trim_step = (gain - self.trim) / over as f32;
            self.trim_left = over;
        }
    }

    /// One frame. `n` channels in use (1 or 2).
    pub fn process(&mut self, x: [f32; 2], n: usize, c: &Controls) -> [f32; 2] {
        if self.trim_left > 0 {
            self.trim += self.trim_step;
            self.trim_left -= 1;
        }
        let os = self.ch[0].os.factor();
        let dt = 1. / (self.sr * os as f32);
        let chans = n.min(2);
        let mut outs = [[0f32; MAX_OS]; 2];
        if chans == 2 {
            // Both channels' solvers side by side (each exactly as alone).
            let [a, b] = &mut self.ch;
            let hi = [a.os.up(x[0]), b.os.up(x[1])];
            for j in 0..os {
                let s = [hi[0][j], hi[1][j]];
                // Volts: full scale in at 0 dB drive is ±0.5 V, below every knee but germanium's.
                let d = Clipper::process2([&mut a.clip, &mut b.clip], [s[0] * c.drive * 0.5 + c.bias, s[1] * c.drive * 0.5 + c.bias], &c.up, &c.down, dt);
                for k in 0..2 {
                    let d = d[k] * self.norm;
                    let h = 0.5 * harmonics(s[k] * c.h_drive, &c.levels);
                    outs[k][j] = d * (1. - c.blend) + h * c.blend;
                }
            }
        } else {
            let ch = &mut self.ch[0];
            let hi = ch.os.up(x[0]);
            for (o, &s) in outs[0].iter_mut().zip(hi.iter()).take(os) {
                let d = ch.clip.process(s * c.drive * 0.5 + c.bias, &c.up, &c.down, dt) * self.norm;
                let h = 0.5 * harmonics(s * c.h_drive, &c.levels);
                *o = d * (1. - c.blend) + h * c.blend;
            }
        }
        // Both channels' down filters side by side (the same sums).
        let wets = if chans == 2 {
            let [a, b] = &mut self.ch;
            Oversampler::down2(&mut a.os, &mut b.os, &outs[0], &outs[1])
        } else {
            [self.ch[0].os.down(&outs[0]), 0.]
        };
        let mut y = [0.; 2];
        for i in 0..chans {
            let ch = &mut self.ch[i];
            let wet = wets[i];
            // DC block (bias and lopsided diodes both leave some).
            let b = wet - ch.dc_x + self.dc_r * ch.dc_y;
            ch.dc_x = wet;
            ch.dc_y = if b.abs() < 1e-20 { 0. } else { b };
            let pre = ch.tone.run(b);
            let wet = pre * self.trim;
            let late = ch.dry[ch.pos];
            ch.dry[ch.pos] = x[i];
            ch.pos = (ch.pos + 1) % LATENCY;
            y[i] = (late * (1. - c.mix) + wet * c.mix) * c.output;
            self.shown[i] = (late * (1. - c.mix) + pre * c.mix) * c.output;
        }
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::od::diode::Kind as D;

    pub fn controls() -> Controls {
        Controls {
            up: Side { kind: D::Germanium, cap: 22e-9 },
            down: Side { kind: D::Led, cap: 22e-9 },
            drive: 8.,
            bias: 0.,
            levels: [0.8, 0.7, 0.6, 0.45, 0.35],
            h_drive: 4.,
            blend: 0.35,
            tone: 8_200.,
            mix: 1.,
            output: 1.,
        }
    }

    #[test]
    fn silence_in_silence_out_even_with_bias() {
        let mut e = Engine::new(48_000.);
        let mut c = controls();
        c.bias = 0.3;
        e.prepare(&c);
        let mut last = 1f32;
        for _ in 0..48_000 {
            last = e.process([0., 0.], 2, &c)[0];
        }
        assert!(last.abs() < 1e-4, "{last}");
    }

    #[test]
    fn dry_mix_is_the_input_late_by_the_latency() {
        let mut e = Engine::new(48_000.);
        let mut c = controls();
        c.mix = 0.;
        e.prepare(&c);
        let out: Vec<_> = (0..200).map(|t| e.process(if t == 10 { [0.5, -0.25] } else { [0., 0.] }, 2, &c)).collect();
        assert_eq!(out[10 + LATENCY], [0.5, -0.25]);
    }

    #[test]
    fn a_driven_tone_is_loud_finite_and_distorted() {
        let mut e = Engine::new(48_000.);
        let c = controls();
        e.prepare(&c);
        let mut out = Vec::new();
        for t in 0..48_000 {
            let s = 0.5 * (std::f32::consts::TAU * 110. * t as f32 / 48_000.).sin();
            out.push(e.process([s, s], 2, &c)[0]);
        }
        assert!(out.iter().all(|v| v.is_finite()));
        let tail = &out[24_000..];
        let peak = tail.iter().fold(0f32, |a, v| a.max(v.abs()));
        assert!(peak > 0.15 && peak < 1., "{peak}");
        // Lopsided: the top and the bottom differ.
        let hi = tail.iter().fold(0f32, |a, &v| a.max(v));
        let lo = tail.iter().fold(0f32, |a, &v| a.min(v));
        assert!((hi + lo).abs() > 0.05, "hi {hi} lo {lo}");
    }

    #[test]
    fn high_quality_sounds_the_same_and_keeps_the_latency() {
        let run = |q: Quality| {
            let mut e = Engine::new(48_000.);
            e.set_quality(q);
            let c = controls();
            e.prepare(&c);
            (0..9_600).map(|t| e.process([0.5 * (std::f32::consts::TAU * 110. * t as f32 / 48_000.).sin(); 2], 2, &c)[0]).collect::<Vec<_>>()
        };
        let (lo, hi) = (run(Quality::Low), run(Quality::High));
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let diff: Vec<f32> = lo[4_800..].iter().zip(&hi[4_800..]).map(|(a, b)| a - b).collect();
        // Same sound at a low note (in time, about the same level); only the aliasing differs.
        assert!(rms(&diff) < 0.2 * rms(&lo[4_800..]), "diff {} of {}", rms(&diff), rms(&lo[4_800..]));
    }
}
