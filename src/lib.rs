//! WEIRD FUZZ (VST3 / CLAP / AU): a light crunch where every cycle of the sound is first
//! wound tight around one spot, restarted, or played there and back (WOUND's engine), done once or twice, and then, if you like, 1-bit.
//! The sound comes from the 2026-12-22 ear test (NAPKIN "Weird fuzz · ear test"), the window from NAPKIN
//! "WEIRD FUZZ · mockups" rounds 4 (Words) and 6 (the top bar).

use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::sync::{Arc, RwLock};

pub mod crush;
#[cfg(test)]
mod dsp;
mod editor;
pub mod fuzz;
pub mod od;
mod folders;
pub mod presets;
mod settings;
mod update_check;
pub mod wound;

use fuzz::{Controls, Engine};

#[derive(Enum, Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Diode {
    /// Silicon up, germanium down (the ear test's).
    #[name = "Si"]
    Si,
    /// Germanium both ways.
    #[name = "Ge"]
    Ge,
}

/// What the first stage does to each cycle.
#[derive(Enum, Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    #[default]
    #[name = "Spot"]
    Spot,
    #[name = "Restart"]
    Restart,
    #[name = "Back"]
    Back,
}

impl From<Mode> for fuzz::Mode {
    fn from(m: Mode) -> Self {
        match m {
            Mode::Spot => fuzz::Mode::Spot,
            Mode::Restart => fuzz::Mode::Restart,
            Mode::Back => fuzz::Mode::Back,
        }
    }
}

#[derive(Params)]
pub struct FuzzParams {
    #[id = "mode"]
    pub mode: EnumParam<Mode>,
    #[id = "speed"]
    pub speed: FloatParam,
    #[id = "turn"]
    pub turn: FloatParam,
    #[id = "spot"]
    pub spot: FloatParam,
    #[id = "tight"]
    pub tight: FloatParam,
    #[id = "crunch"]
    pub crunch: FloatParam,
    #[id = "diode"]
    pub diode: EnumParam<Diode>,
    #[id = "twice"]
    pub twice: BoolParam,
    #[id = "bit"]
    pub bit: BoolParam,
    #[id = "bitrate"]
    pub bit_rate: FloatParam,
    #[id = "order"]
    pub order: FloatParam,
    #[id = "mix"]
    pub mix: FloatParam,
    #[id = "bypass"]
    pub bypass: BoolParam,
    /// The preset last loaded or saved.
    #[persist = "preset"]
    pub preset: Arc<RwLock<String>>,
    /// "-2": the window changed its shape in 0.0.3, so sizes saved before it don't fit.
    #[persist = "editor-state-2"]
    pub editor_state: Arc<EguiState>,
}

fn percent(name: impl Into<String>, default: f32) -> FloatParam {
    FloatParam::new(name, default, FloatRange::Linear { min: 0., max: 100. })
        .with_smoother(SmoothingStyle::Linear(20.))
        .with_value_to_string(formatters::v2s_f32_rounded(0))
        .with_unit("%")
}

impl Default for FuzzParams {
    fn default() -> Self {
        let q = presets::opening();
        Self {
            mode: EnumParam::new("Mode", q.mode),
            // Like the spot, these are read once a cycle, so they aren't smoothed.
            speed: FloatParam::new("Restart Speed", q.speed, FloatRange::Skewed { min: 1., max: 4., factor: FloatRange::skew_factor(-1.) })
                .with_value_to_string(formatters::v2s_f32_rounded(2))
                .with_unit("x"),
            turn: FloatParam::new("Back Turn", q.turn, FloatRange::Linear { min: 5., max: 95. }).with_value_to_string(formatters::v2s_f32_rounded(0)).with_unit("%"),
            // Where the spot sits isn't smoothed: WOUND reads it once a cycle anyway.
            spot: FloatParam::new("Spot", q.spot, FloatRange::Linear { min: 0., max: 100. }).with_value_to_string(formatters::v2s_f32_rounded(0)).with_unit("%"),
            tight: FloatParam::new("Tight", q.tight, FloatRange::Linear { min: 0., max: 100. }).with_value_to_string(formatters::v2s_f32_rounded(0)).with_unit("%"),
            crunch: FloatParam::new("Crunch", q.crunch, FloatRange::Linear { min: 0., max: 20. })
                .with_smoother(SmoothingStyle::Linear(20.))
                .with_value_to_string(Arc::new(|v| if v < 0.05 { "OFF".into() } else { format!("{v:.1}") }))
                .with_unit(" dB"),
            diode: EnumParam::new("Diode", q.diode),
            twice: BoolParam::new("Twice", q.twice),
            bit: BoolParam::new("1-Bit", q.bit),
            bit_rate: FloatParam::new("1-Bit Rate", q.bit_rate, FloatRange::Skewed { min: 1., max: 16., factor: FloatRange::skew_factor(-1.) })
                .with_smoother(SmoothingStyle::Logarithmic(20.))
                .with_value_to_string(formatters::v2s_f32_rounded(1))
                .with_unit(" kHz"),
            order: percent("Order", q.order),
            mix: percent("Mix", q.mix),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
            preset: Arc::new(RwLock::new(q.name.into())),
            editor_state: {
                let (w, h) = settings::window_size();
                EguiState::from_size(w, h)
            },
        }
    }
}

pub struct WeirdFuzz {
    params: Arc<FuzzParams>,
    engine: Engine,
    channels: usize,
    /// How far bypass has faded in (0..1), and the step per sample (20 ms).
    bypassed: f32,
    fade: f32,
    #[cfg(feature = "demo")]
    demo_t: u64,
    #[cfg(feature = "demo")]
    sample_rate: f32,
}

impl Default for WeirdFuzz {
    fn default() -> Self {
        Self {
            params: Arc::new(FuzzParams::default()),
            engine: Engine::new(48_000.),
            channels: 2,
            bypassed: 0.,
            fade: 1. / (0.02 * 48_000.),
            #[cfg(feature = "demo")]
            demo_t: 0,
            #[cfg(feature = "demo")]
            sample_rate: 48_000.,
        }
    }
}

impl WeirdFuzz {
    fn controls(&self) -> Controls {
        let p = &self.params;
        Controls {
            mode: p.mode.value().into(),
            speed: p.speed.value(),
            turn: p.turn.value() / 100.,
            spot: p.spot.value() / 100.,
            tight: p.tight.value() / 100.,
            crunch: p.crunch.smoothed.next(),
            ge: p.diode.value() == Diode::Ge,
            twice: p.twice.value(),
            bit: p.bit.value(),
            bit_rate: p.bit_rate.smoothed.next() * 1000.,
            order: p.order.smoothed.next() / 100.,
            mix: p.mix.smoothed.next() / 100.,
        }
    }
}

impl Plugin for WeirdFuzz {
    const NAME: &'static str = "WEIRD FUZZ";
    const VENDOR: &'static str = "SpaceKidLabs";
    const URL: &'static str = "https://spacekidlabs.com";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout { main_input_channels: NonZeroU32::new(2), main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
        AudioIOLayout { main_input_channels: NonZeroU32::new(1), main_output_channels: NonZeroU32::new(2), ..AudioIOLayout::const_default() },
        AudioIOLayout { main_input_channels: NonZeroU32::new(1), main_output_channels: NonZeroU32::new(1), ..AudioIOLayout::const_default() },
    ];

    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }

    fn editor(&mut self, _async_executor: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        editor::create(self.params.clone())
    }

    fn initialize(&mut self, layout: &AudioIOLayout, buffer_config: &BufferConfig, context: &mut impl InitContext<Self>) -> bool {
        self.channels = layout.main_input_channels.map(|c| c.get() as usize).unwrap_or(2).min(2);
        self.engine = Engine::new(buffer_config.sample_rate);
        self.engine.settle(&self.controls());
        context.set_latency_samples(Engine::latency_for(buffer_config.sample_rate) as u32);
        self.fade = 1. / (0.02 * buffer_config.sample_rate);
        self.bypassed = if self.params.bypass.value() { 1. } else { 0. };
        #[cfg(feature = "demo")]
        {
            self.sample_rate = buffer_config.sample_rate;
        }
        true
    }

    fn reset(&mut self) {
        self.engine.reset();
    }

    fn process(&mut self, buffer: &mut Buffer, _aux: &mut AuxiliaryBuffers, _context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let n = self.channels;
        let bypass = if self.params.bypass.value() { 1. } else { 0. };
        for mut frame in buffer.iter_samples() {
            let c = self.controls();
            let mut x = [0f32; 2];
            for (i, s) in frame.iter_mut().enumerate().take(2) {
                x[i] = *s;
            }
            if n == 1 {
                x[1] = x[0];
            }
            #[cfg(feature = "demo")]
            {
                let t = self.demo_t as f32 / self.sample_rate;
                self.demo_t += 1;
                let v: f32 = (1..9).map(|k| (std::f32::consts::TAU * (110. * k as f32 * t).fract() + 0.35 * k as f32).sin() / (k as f32).powf(1.25)).sum();
                x = [v * 0.2; 2];
            }
            let wet = self.engine.process(x, n, &c);
            // Bypass fades over 20 ms to the dry sound, in time with the wet one.
            self.bypassed += (bypass - self.bypassed).clamp(-self.fade, self.fade);
            let b = self.bypassed;
            let dry = self.engine.dry_now;
            for (i, s) in frame.iter_mut().enumerate().take(2) {
                *s = wet[i] * (1. - b) + dry[i] * b;
            }
        }
        ProcessStatus::Normal
    }
}

impl ClapPlugin for WeirdFuzz {
    const CLAP_ID: &'static str = "com.spacekidlabs.weirdfuzz";
    const CLAP_DESCRIPTION: Option<&'static str> = Some("A light crunch with every cycle wound tight, restarted, or played there and back");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[ClapFeature::AudioEffect, ClapFeature::Distortion, ClapFeature::Stereo, ClapFeature::Mono];
}

impl Vst3Plugin for WeirdFuzz {
    const VST3_CLASS_ID: [u8; 16] = *b"SpKLWeirdFuzz001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}

nih_export_clap!(WeirdFuzz);
nih_export_vst3!(WeirdFuzz);

// AU through clap-wrapper; scripts/bundle-au.py makes the .component.
#[cfg(target_os = "macos")]
clap_wrapper::export_auv2!();
