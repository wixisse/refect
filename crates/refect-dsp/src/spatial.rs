//! Spatial audio: stereo width, headphone crossfeed and a diffused room.
//!
//! Crossfeed follows the Linkwitz-style split with a fractional interaural delay.
//! Room builds on the Jot–Schroeder feedback-delay-network layout used by
//! craxrev/spatial-audio-engine (MIT): input all-pass diffusion, an 8-line
//! Hadamard FDN with per-line damping, early reflections and slow modulation.

use crate::{BandKind, Biquad};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_1_SQRT_2, TAU};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpatialMode {
    #[default]
    Crossfeed,
    Wide,
    Room,
    #[serde(rename = "3d")]
    ThreeD,
    Binaural,
    Upmix,
    Concert,
    #[serde(rename = "8d")]
    EightD,
    Quad,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OrbitPattern {
    #[default]
    Circle,
    #[serde(rename = "figure-8")]
    Figure8,
    Spiral,
}

impl OrbitPattern {
    pub const ALL: [OrbitPattern; 3] = [OrbitPattern::Circle, OrbitPattern::Figure8, OrbitPattern::Spiral];
    pub fn key(self) -> &'static str {
        match self { OrbitPattern::Circle => "circle", OrbitPattern::Figure8 => "figure-8", OrbitPattern::Spiral => "spiral" }
    }
    pub fn from_key(text: &str) -> Option<OrbitPattern> {
        Self::ALL.into_iter().find(|p| p.key().eq_ignore_ascii_case(text.trim()))
    }
    pub fn as_u8(self) -> u8 { match self { OrbitPattern::Circle => 0, OrbitPattern::Figure8 => 1, OrbitPattern::Spiral => 2 } }
    pub fn from_u8(v: u8) -> OrbitPattern { Self::ALL.get(v as usize).copied().unwrap_or_default() }
}

impl SpatialMode {
    pub const ALL: [SpatialMode; 9] = [
        SpatialMode::Crossfeed,
        SpatialMode::Wide,
        SpatialMode::Room,
        SpatialMode::ThreeD,
        SpatialMode::Binaural,
        SpatialMode::Upmix,
        SpatialMode::Concert,
        SpatialMode::EightD,
        SpatialMode::Quad,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SpatialMode::Crossfeed => "crossfeed",
            SpatialMode::Wide => "wide",
            SpatialMode::Room => "room",
            SpatialMode::ThreeD => "3d",
            SpatialMode::Binaural => "binaural",
            SpatialMode::Upmix => "upmix",
            SpatialMode::Concert => "concert",
            SpatialMode::EightD => "8d",
            SpatialMode::Quad => "quad",
        }
    }

    pub fn from_key(text: &str) -> Option<SpatialMode> {
        Self::ALL.into_iter().find(|mode| mode.key().eq_ignore_ascii_case(text.trim()))
    }

    pub fn as_u8(self) -> u8 {
        match self {
            SpatialMode::Crossfeed => 0,
            SpatialMode::Wide => 1,
            SpatialMode::Room => 2,
            SpatialMode::ThreeD => 3,
            SpatialMode::Binaural => 4,
            SpatialMode::Upmix => 5,
            SpatialMode::Concert => 6,
            SpatialMode::EightD => 7,
            SpatialMode::Quad => 8,
        }
    }

    pub fn from_u8(value: u8) -> SpatialMode {
        Self::ALL.get(value as usize).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpatialSpace {
    Studio,
    #[default]
    SmallRoom,
    BigHall,
    Cathedral,
}

impl SpatialSpace {
    pub const ALL: [SpatialSpace; 4] = [SpatialSpace::Studio, SpatialSpace::SmallRoom, SpatialSpace::BigHall, SpatialSpace::Cathedral];

    pub fn key(self) -> &'static str {
        match self {
            SpatialSpace::Studio => "studio",
            SpatialSpace::SmallRoom => "small-room",
            SpatialSpace::BigHall => "big-hall",
            SpatialSpace::Cathedral => "cathedral",
        }
    }

    pub fn from_key(text: &str) -> Option<SpatialSpace> {
        Self::ALL.into_iter().find(|space| space.key().eq_ignore_ascii_case(text.trim()))
    }

    pub fn as_u8(self) -> u8 {
        match self {
            SpatialSpace::Studio => 0,
            SpatialSpace::SmallRoom => 1,
            SpatialSpace::BigHall => 2,
            SpatialSpace::Cathedral => 3,
        }
    }

    pub fn from_u8(value: u8) -> SpatialSpace {
        Self::ALL.get(value as usize).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spatial {
    pub enabled: bool,
    pub mode: SpatialMode,
    /// Overall spatial depth in percent: 0 is dry, 100 full effect, up to 200 extreme.
    pub amount: f32,
    /// Side high-pass cutoff in Hz; 0 turns bass mono off (10..800).
    pub bass_cutoff: f32,
    /// Room/reflection size used by Room, 3D, Upmix and Concert.
    pub space: SpatialSpace,
    /// Crossfeed interaural delay in milliseconds (0.05..2.00).
    pub crossfeed_delay_ms: f32,
    /// Crossfeed head-shadow low-pass in Hz (200..6000).
    pub crossfeed_tone_hz: f32,
    /// Wide: side content below this frequency stays narrow (20..2000 Hz).
    pub wide_focus_hz: f32,
    /// Wide: mid/centre level in percent (0..200).
    pub wide_center: f32,
    /// Room: decay-time scale in percent (20..400).
    pub room_decay: f32,
    /// Room: high-frequency damping, 0 bright/open .. 100 dark/damped.
    pub room_damping: f32,
    /// Room: stereo width of the wet field in percent (0..200).
    pub room_width: f32,
    /// Room/Concert: all-pass diffusion amount in percent (0 smears nothing .. 200 dense).
    pub room_diffusion: f32,
    /// 3D: sway rate in Hz (0.02..1.50).
    pub three_d_rate_hz: f32,
    /// 3D: sway depth in percent (0..200).
    pub three_d_sway: f32,
    /// 3D/Binaural: ambient brightness/air in percent (0 warm .. 200 extreme airy).
    pub three_d_air: f32,
    /// 3D: height/elevation layer amount in percent (0..200).
    pub three_d_elevation: f32,
    /// 3D: reflection/ambience depth in percent (0 tight .. 200 huge).
    pub three_d_depth: f32,
    /// Binaural: virtual speaker angle in degrees (15..90).
    pub binaural_angle: f32,
    /// Binaural: front-wall reflection depth in percent (0..200).
    pub binaural_depth: f32,
    /// Upmix: side/stereo width in percent (0 mono .. 200 wide).
    pub upmix_width: f32,
    /// Upmix: height/ambience amount in percent (0..200).
    pub upmix_height: f32,
    /// Upmix: rear/lateral reflection depth in percent (0..200).
    pub upmix_depth: f32,
    /// Concert: stage/stereo width in percent (0..200).
    pub concert_width: f32,
    /// Concert: height/air ambience in percent (0..200).
    pub concert_height: f32,
    /// Concert: depth/rear reflection amount in percent (0..200).
    pub concert_depth: f32,
    /// 8D: movement pattern.
    pub orbit_pattern: OrbitPattern,
    /// 8D: orbit speed in Hz (0.02..1.5).
    pub eight_d_rate_hz: f32,
    /// 8D: orbit distance/pan depth in percent (0..200).
    pub eight_d_depth: f32,
    /// 8D: subtle room ambience amount in percent (0..100).
    pub eight_d_room: f32,
}

impl Default for Spatial {
    fn default() -> Spatial {
        Spatial {
            enabled: false,
            mode: SpatialMode::Wide,
            amount: 60.0,
            bass_cutoff: 120.0,
            space: SpatialSpace::SmallRoom,
            crossfeed_delay_ms: 0.30,
            crossfeed_tone_hz: 700.0,
            wide_focus_hz: 150.0,
            wide_center: 100.0,
            room_decay: 100.0,
            room_damping: 50.0,
            room_width: 100.0,
            room_diffusion: 100.0,
            three_d_rate_hz: 0.11,
            three_d_sway: 85.0,
            three_d_air: 50.0,
            three_d_elevation: 100.0,
            three_d_depth: 100.0,
            binaural_angle: 30.0,
            binaural_depth: 100.0,
            upmix_width: 100.0,
            upmix_height: 100.0,
            upmix_depth: 100.0,
            concert_width: 140.0,
            concert_height: 120.0,
            concert_depth: 120.0,
            orbit_pattern: OrbitPattern::Circle,
            eight_d_rate_hz: 0.125,
            eight_d_depth: 100.0,
            eight_d_room: 35.0,
        }
    }
}

impl Spatial {
    pub fn sanitize(&mut self) {
        let sane = |value: f32, fallback: f32, low: f32, high: f32| if value.is_finite() { value.clamp(low, high) } else { fallback };
        self.amount = sane(self.amount, 60.0, 0.0, 200.0);
        self.bass_cutoff = if !self.bass_cutoff.is_finite() || self.bass_cutoff <= 0.0 { 0.0 } else { self.bass_cutoff.clamp(10.0, 800.0) };
        self.crossfeed_delay_ms = sane(self.crossfeed_delay_ms, 0.30, 0.05, 2.00);
        self.crossfeed_tone_hz = sane(self.crossfeed_tone_hz, 700.0, 200.0, 6000.0);
        self.wide_focus_hz = sane(self.wide_focus_hz, 150.0, 20.0, 2000.0);
        self.wide_center = sane(self.wide_center, 100.0, 0.0, 200.0);
        self.room_decay = sane(self.room_decay, 100.0, 20.0, 400.0);
        self.room_damping = sane(self.room_damping, 50.0, 0.0, 100.0);
        self.room_width = sane(self.room_width, 100.0, 0.0, 200.0);
        self.room_diffusion = sane(self.room_diffusion, 100.0, 0.0, 200.0);
        self.three_d_rate_hz = sane(self.three_d_rate_hz, 0.11, 0.02, 1.50);
        self.three_d_sway = sane(self.three_d_sway, 85.0, 0.0, 200.0);
        self.three_d_air = sane(self.three_d_air, 50.0, 0.0, 200.0);
        self.three_d_elevation = sane(self.three_d_elevation, 100.0, 0.0, 200.0);
        self.three_d_depth = sane(self.three_d_depth, 100.0, 0.0, 200.0);
        self.binaural_angle = sane(self.binaural_angle, 30.0, 15.0, 90.0);
        self.binaural_depth = sane(self.binaural_depth, 100.0, 0.0, 200.0);
        self.upmix_width = sane(self.upmix_width, 100.0, 0.0, 200.0);
        self.upmix_height = sane(self.upmix_height, 100.0, 0.0, 200.0);
        self.upmix_depth = sane(self.upmix_depth, 100.0, 0.0, 200.0);
        self.concert_width = sane(self.concert_width, 140.0, 0.0, 200.0);
        self.concert_height = sane(self.concert_height, 120.0, 0.0, 200.0);
        self.concert_depth = sane(self.concert_depth, 120.0, 0.0, 200.0);
        self.eight_d_rate_hz = sane(self.eight_d_rate_hz, 0.125, 0.02, 1.5);
        self.eight_d_depth = sane(self.eight_d_depth, 100.0, 0.0, 200.0);
        self.eight_d_room = sane(self.eight_d_room, 35.0, 0.0, 100.0);
    }
}

const CROSSFEED_MAX_DELAY_S: f32 = 0.002;
const WIDE_MAX_BOOST: f32 = 1.2;
const ROOM_LINES: usize = 8;
const EARLY_TAPS: usize = 4;
const EARLY_CROSS: f32 = 0.45;
const INV_SQRT_8: f32 = 0.353_553_4;
const ROOM_DRY_ATTENUATION: f32 = 0.10;

/// Jot–Schroeder FDN delay seeds in seconds. The room scales these to its size.
/// Seed table and send weights follow craxrev/spatial-audio-engine (MIT).
const FDN_SEEDS: [f32; ROOM_LINES] = [0.153_129, 0.210_389, 0.127_837, 0.256_891, 0.174_713, 0.192_303, 0.125_000, 0.219_991];
const DIFFUSER_SEEDS: [f32; ROOM_LINES] = [0.020_346, 0.024_421, 0.031_604, 0.027_333, 0.022_904, 0.029_291, 0.013_458, 0.019_123];
const DIFFUSION_SCALE: f32 = 0.69;
const SEND_GAINS: [f32; ROOM_LINES] = [0.32, 0.55, 0.55, 0.41, 0.45, 0.19, 0.32, 0.63];
const MOD_RATES: [f32; ROOM_LINES] = [0.0, 0.23, 0.0, 0.37, 0.0, 0.19, 0.0, 0.31];
const MOD_DEPTHS: [f32; ROOM_LINES] = [0.0, 0.85, 0.0, 0.55, 0.0, 1.05, 0.0, 0.70];
const EARLY_WEIGHTS: [f32; EARLY_TAPS] = [0.50, 0.36, 0.27, 0.19];

struct RoomConfig {
    delay_scale: f32,
    allpass_scale: f32,
    diffusion: f32,
    rt60: f32,
    damping_hz: f32,
    low_cut_hz: f32,
    input_lp_hz: f32,
    input_hp_hz: f32,
    mod_scale: f32,
    early_delays_ms: [f32; EARLY_TAPS],
    early_gain: f32,
    wet_scale: f32,
}

fn room_config(space: SpatialSpace) -> RoomConfig {
    match space {
        SpatialSpace::Studio => RoomConfig {
            delay_scale: 0.36,
            allpass_scale: 0.48,
            diffusion: 0.58,
            rt60: 0.28,
            damping_hz: 12_000.0,
            low_cut_hz: 140.0,
            input_lp_hz: 14_000.0,
            input_hp_hz: 160.0,
            mod_scale: 0.35,
            early_delays_ms: [4.5, 8.2, 12.5, 17.8],
            early_gain: 0.10,
            wet_scale: 0.95,
        },
        SpatialSpace::SmallRoom => RoomConfig {
            delay_scale: 0.58,
            allpass_scale: 0.70,
            diffusion: 0.62,
            rt60: 0.50,
            damping_hz: 11_000.0,
            low_cut_hz: 130.0,
            input_lp_hz: 13_000.0,
            input_hp_hz: 145.0,
            mod_scale: 0.55,
            early_delays_ms: [8.5, 15.0, 23.5, 35.0],
            early_gain: 0.11,
            wet_scale: 1.0,
        },
        SpatialSpace::BigHall => RoomConfig {
            delay_scale: 1.0,
            allpass_scale: 0.95,
            diffusion: 0.68,
            rt60: 1.10,
            damping_hz: 9_500.0,
            low_cut_hz: 110.0,
            input_lp_hz: 12_000.0,
            input_hp_hz: 130.0,
            mod_scale: 0.9,
            early_delays_ms: [19.0, 34.0, 53.0, 79.0],
            early_gain: 0.09,
            wet_scale: 1.15,
        },
        SpatialSpace::Cathedral => RoomConfig {
            delay_scale: 1.5,
            allpass_scale: 1.25,
            diffusion: 0.70,
            rt60: 2.25,
            damping_hz: 8_500.0,
            low_cut_hz: 95.0,
            input_lp_hz: 11_000.0,
            input_hp_hz: 120.0,
            mod_scale: 1.25,
            early_delays_ms: [37.0, 61.0, 94.0, 137.0],
            early_gain: 0.07,
            wet_scale: 1.25,
        },
    }
}

fn one_pole_alpha(hz: f32, rate: f32) -> f32 {
    1.0 - (-TAU * hz / rate).exp()
}

/// Power-of-two delay line with integer taps and 4-point Lagrange fractional reads.
struct DelayLine {
    buf: Vec<f32>,
    pos: usize,
    mask: usize,
}

impl DelayLine {
    fn new(frames: usize) -> DelayLine {
        let len = (frames + 8).next_power_of_two().max(16);
        DelayLine { buf: vec![0.0; len], pos: 0, mask: len - 1 }
    }

    fn tap(&self, delay: usize) -> f32 {
        self.buf[(self.pos.wrapping_sub(delay)) & self.mask]
    }

    fn read_fractional(&self, delay: f32) -> f32 {
        let delay = delay.max(2.0);
        let base = delay.floor();
        let mu = delay - base;
        let d0 = base as usize;
        let y0 = self.tap(d0 - 1);
        let y1 = self.tap(d0);
        let y2 = self.tap(d0 + 1);
        let y3 = self.tap(d0 + 2);
        let c0 = -mu * (mu - 1.0) * (mu - 2.0) / 6.0;
        let c1 = (mu + 1.0) * (mu - 1.0) * (mu - 2.0) / 2.0;
        let c2 = -(mu + 1.0) * mu * (mu - 2.0) / 2.0;
        let c3 = (mu + 1.0) * mu * (mu - 1.0) / 6.0;
        c0 * y0 + c1 * y1 + c2 * y2 + c3 * y3
    }

    fn push(&mut self, sample: f32) {
        self.buf[self.pos] = sample;
        self.pos = (self.pos + 1) & self.mask;
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }
}

/// A Schroeder all-pass diffuser; keeps magnitude response flat while smearing transients.
struct Allpass {
    buf: Vec<f32>,
    pos: usize,
    gain: f32,
}

impl Allpass {
    fn new(frames: usize, gain: f32) -> Allpass {
        Allpass { buf: vec![0.0; frames.max(1)], pos: 0, gain }
    }

    fn process(&mut self, input: f32) -> f32 {
        let delayed = self.buf[self.pos];
        let output = -self.gain * input + delayed;
        self.buf[self.pos] = input + self.gain * output;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
        output
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.pos = 0;
    }
}

/// Normalized 8-point Hadamard mixing matrix via three butterfly stages.
#[inline]
fn hadamard8(d: &mut [f32; ROOM_LINES]) {
    for stride in [1usize, 2, 4] {
        let step = stride * 2;
        let mut i = 0;
        while i < ROOM_LINES {
            for k in 0..stride {
                let a = d[i + k];
                let b = d[i + k + stride];
                d[i + k] = a + b;
                d[i + k + stride] = a - b;
            }
            i += step;
        }
    }
    for value in d.iter_mut() {
        *value *= INV_SQRT_8;
    }
}

struct RoomReverb {
    rate: f32,
    base_rt60: f32,
    base_damping_hz: f32,
    base_diffusion: f32,
    width: f32,
    early_l: DelayLine,
    early_r: DelayLine,
    early_delays: [f32; EARLY_TAPS],
    early_cross: [f32; EARLY_TAPS],
    early_gain: f32,
    diffuse_l: [Allpass; ROOM_LINES],
    diffuse_r: [Allpass; ROOM_LINES],
    lines: [DelayLine; ROOM_LINES],
    delays: [f32; ROOM_LINES],
    feedback: [f32; ROOM_LINES],
    damping_alpha: f32,
    early_alpha: f32,
    lowcut_alpha: f32,
    input_lp_alpha: f32,
    input_hp_alpha: f32,
    damp_lp: [f32; ROOM_LINES],
    damp_hp: [f32; ROOM_LINES],
    input_lp: [f32; 2],
    input_hp: [f32; 2],
    early_lp: [f32; 2],
    mod_phase: [f32; ROOM_LINES],
    mod_inc: [f32; ROOM_LINES],
    mod_depth: [f32; ROOM_LINES],
    wet_scale: f32,
}

impl RoomReverb {
    fn new(rate: f32, space: SpatialSpace, decay: f32, damping: f32, width: f32, diffusion: f32) -> RoomReverb {
        let cfg = room_config(space);
        let delays: [f32; ROOM_LINES] = std::array::from_fn(|i| (DIFFUSION_SCALE * FDN_SEEDS[i] * cfg.delay_scale * rate).round().max(2.0));
        let lines = std::array::from_fn(|i| DelayLine::new((delays[i] + 8.0) as usize));
        let diffuse_l = std::array::from_fn(|i| {
            let frames = (DIFFUSION_SCALE * DIFFUSER_SEEDS[i] * cfg.allpass_scale * rate).round().max(1.0) as usize;
            Allpass::new(frames, cfg.diffusion)
        });
        let diffuse_r = std::array::from_fn(|i| {
            let frames = (DIFFUSION_SCALE * DIFFUSER_SEEDS[i] * cfg.allpass_scale * rate * 1.083).round().max(1.0) as usize;
            Allpass::new(frames, cfg.diffusion)
        });
        let early_delays: [f32; EARLY_TAPS] = std::array::from_fn(|i| (cfg.early_delays_ms[i] * rate / 1000.0).max(2.0));
        let early_cross: [f32; EARLY_TAPS] = std::array::from_fn(|i| (early_delays[i] * 0.37 + 0.0014 * rate).max(2.0));
        let max_early = early_delays.iter().zip(early_cross).map(|(&d, c)| d + c).fold(0.0f32, f32::max);
        let early_l = DelayLine::new((max_early + 4.0) as usize);
        let early_r = DelayLine::new((max_early + 4.0) as usize);
        let mod_inc = std::array::from_fn(|i| TAU * MOD_RATES[i] / rate);
        let mod_depth = std::array::from_fn(|i| MOD_DEPTHS[i] * cfg.mod_scale);
        let mut room = RoomReverb {
            rate,
            base_rt60: cfg.rt60,
            base_damping_hz: cfg.damping_hz,
            base_diffusion: cfg.diffusion,
            width: 1.0,
            early_l,
            early_r,
            early_delays,
            early_cross,
            early_gain: cfg.early_gain,
            diffuse_l,
            diffuse_r,
            lines,
            delays,
            feedback: [0.0; ROOM_LINES],
            damping_alpha: 0.0,
            early_alpha: 0.0,
            lowcut_alpha: one_pole_alpha(cfg.low_cut_hz, rate),
            input_lp_alpha: one_pole_alpha(cfg.input_lp_hz, rate),
            input_hp_alpha: one_pole_alpha(cfg.input_hp_hz, rate),
            damp_lp: [0.0; ROOM_LINES],
            damp_hp: [0.0; ROOM_LINES],
            input_lp: [0.0; 2],
            input_hp: [0.0; 2],
            early_lp: [0.0; 2],
            mod_phase: [0.0; ROOM_LINES],
            mod_inc,
            mod_depth,
            wet_scale: cfg.wet_scale,
        };
        room.set_params(decay, damping, width, diffusion);
        room
    }

    fn set_params(&mut self, decay: f32, damping: f32, width: f32, diffusion: f32) {
        let rt60 = (self.base_rt60 * decay / 100.0).max(0.05);
        for i in 0..ROOM_LINES {
            let seconds = self.delays[i] / self.rate;
            self.feedback[i] = (10f32.powf(-3.0 * seconds / rt60)).clamp(0.0, 0.985);
        }
        // 0% is open and bright (4x the room's natural cutoff), 50% is natural and
        // 100% is dark and absorbed (a quarter of it). The same cutoff shapes early
        // reflections and each pass through the tail, so damping is easy to hear.
        let factor = 4f32.powf((50.0 - damping) / 50.0);
        let damping_hz = (self.base_damping_hz * factor).clamp(500.0, 18_000.0);
        self.damping_alpha = one_pole_alpha(damping_hz, self.rate);
        self.early_alpha = one_pole_alpha((damping_hz * 1.5).min(18_000.0), self.rate);
        self.width = (width / 100.0).clamp(0.0, 2.0);
        let diffusion_gain = (self.base_diffusion * diffusion / 100.0).clamp(0.0, 0.92);
        for ap in self.diffuse_l.iter_mut().chain(self.diffuse_r.iter_mut()) {
            ap.gain = diffusion_gain;
        }
    }

    fn clear(&mut self) {
        self.early_l.clear();
        self.early_r.clear();
        for ap in &mut self.diffuse_l {
            ap.clear();
        }
        for ap in &mut self.diffuse_r {
            ap.clear();
        }
        for line in &mut self.lines {
            line.clear();
        }
        self.damp_lp = [0.0; ROOM_LINES];
        self.damp_hp = [0.0; ROOM_LINES];
        self.input_lp = [0.0; 2];
        self.input_hp = [0.0; 2];
        self.early_lp = [0.0; 2];
        self.mod_phase = [0.0; ROOM_LINES];
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], wet_gain: f32) {
        let dry = 1.0 - ROOM_DRY_ATTENUATION * wet_gain;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;

            // Band-limit the room input so low build-up stays tight and highs stay smooth.
            self.input_lp[0] += self.input_lp_alpha * (xl - self.input_lp[0]);
            self.input_lp[1] += self.input_lp_alpha * (xr - self.input_lp[1]);
            self.input_hp[0] += self.input_hp_alpha * (self.input_lp[0] - self.input_hp[0]);
            self.input_hp[1] += self.input_hp_alpha * (self.input_lp[1] - self.input_hp[1]);
            let fl = self.input_lp[0] - self.input_hp[0];
            let fr = self.input_lp[1] - self.input_hp[1];

            // Early reflections follow the damping control too, so dark rooms have soft
            // first echoes while open rooms keep their snap.
            self.early_lp[0] += self.early_alpha * (fl - self.early_lp[0]);
            self.early_lp[1] += self.early_alpha * (fr - self.early_lp[1]);

            // Early reflections: same-side tap plus a lower contralateral tap.
            let mut early_l = 0.0;
            let mut early_r = 0.0;
            for k in 0..EARLY_TAPS {
                let d = self.early_delays[k];
                let c = self.early_cross[k];
                let near_l = self.early_l.read_fractional(d);
                let far_l = self.early_l.read_fractional(d + c);
                let near_r = self.early_r.read_fractional(d);
                let far_r = self.early_r.read_fractional(d + c);
                let g = EARLY_WEIGHTS[k];
                early_l += g * (near_l + EARLY_CROSS * far_r);
                early_r += g * (near_r + EARLY_CROSS * far_l);
            }
            self.early_l.push(self.early_lp[0]);
            self.early_r.push(self.early_lp[1]);

            // Diffuse both channels through their own Schroeder all-pass chains.
            let mut dl = fl;
            for ap in &mut self.diffuse_l {
                dl = ap.process(dl);
            }
            let mut dr = fr;
            for ap in &mut self.diffuse_r {
                dr = ap.process(dr);
            }

            // Read the FDN, with slow modulation on alternating lines.
            let mut s = [0.0f32; ROOM_LINES];
            for i in 0..ROOM_LINES {
                let mut d = self.delays[i];
                if self.mod_depth[i] > 0.0 {
                    d += self.mod_depth[i] * self.mod_phase[i].sin();
                    self.mod_phase[i] += self.mod_inc[i];
                    if self.mod_phase[i] >= TAU {
                        self.mod_phase[i] -= TAU;
                    }
                }
                s[i] = self.lines[i].read_fractional(d);
            }

            // Two orthogonal sign patterns decode the lines to stereo.
            let fdn_l = (s[0] - s[1] + s[2] - s[3] + s[4] - s[5] + s[6] - s[7]) * INV_SQRT_8;
            let fdn_r = (s[0] + s[1] - s[2] - s[3] + s[4] + s[5] - s[6] - s[7]) * INV_SQRT_8;

            // Hadamard feedback, per-line damping and low cut, then input sends.
            let mut mixed = s;
            hadamard8(&mut mixed);
            for i in 0..ROOM_LINES {
                self.damp_lp[i] += self.damping_alpha * (mixed[i] - self.damp_lp[i]);
                self.damp_hp[i] += self.lowcut_alpha * (self.damp_lp[i] - self.damp_hp[i]);
                let filtered = self.damp_lp[i] - self.damp_hp[i];
                let send = if i % 2 == 0 { 0.74 * dl + 0.26 * dr } else { 0.74 * dr + 0.26 * dl };
                self.lines[i].push(SEND_GAINS[i] * send + self.feedback[i] * filtered);
            }

            let wet_l = (early_l * self.early_gain + fdn_l * self.wet_scale) * wet_gain;
            let wet_r = (early_r * self.early_gain + fdn_r * self.wet_scale) * wet_gain;
            let wet_mid = (wet_l + wet_r) * 0.5;
            let wet_side = (wet_l - wet_r) * 0.5 * self.width;
            *left = dry * xl + wet_mid + wet_side;
            *right = dry * xr + wet_mid - wet_side;
        }
    }
}

const THREED_DRY_SIDE_BOOST: f32 = 0.34;
const THREED_DIFFUSER_A_MS: [f32; 4] = [3.1, 5.3, 8.9, 12.7];
const THREED_DIFFUSER_B_MS: [f32; 4] = [3.7, 6.1, 9.7, 14.3];
/// Bounded reflection layout for each size: pre-delay A/B, early reflection A/B and bed level.
fn threed_space(space: SpatialSpace) -> (f32, f32, f32, f32, f32) {
    match space {
        SpatialSpace::Studio => (1.4, 1.9, 4.8, 7.6, 1.00),
        SpatialSpace::SmallRoom => (2.3, 3.1, 10.7, 16.1, 1.25),
        SpatialSpace::BigHall => (4.1, 5.7, 18.0, 29.0, 1.55),
        SpatialSpace::Cathedral => (6.0, 8.4, 27.0, 43.0, 1.85),
    }
}

/// 3D effect: a decorrelated diffuse side bed plus short early reflections, with slow opposite
/// level sway between the ears while the centre stays solid. The dry side is widened slightly and
/// the all-pass chains keep the bed out of phase with it, giving a larger, more enveloping image.
struct ThreeDStage {
    rate: f32,
    pre_a: DelayLine,
    pre_b: DelayLine,
    pre_a_frames: f32,
    pre_b_frames: f32,
    early_a: DelayLine,
    early_b: DelayLine,
    early_a_frames: f32,
    early_b_frames: f32,
    diffuse_a: [Allpass; 4],
    diffuse_b: [Allpass; 4],
    phase: f32,
    orbit_inc: f32,
    sway: f32,
    depth: f32,
    elevation: f32,
    voice_gain: f32,
    air_tilt: f32,
    amb_lp: f32,
    amb_hp: f32,
    air_lp: f32,
    elev_hp_a: f32,
    elev_hp_b: f32,
    lp_alpha: f32,
    hp_alpha: f32,
    air_alpha: f32,
    elev_alpha: f32,
}

impl ThreeDStage {
    fn new(rate: f32) -> ThreeDStage {
        let frames = |ms: f32| ((ms * rate / 1000.0).round() as usize).max(1);
        let default = Spatial::default();
        let biggest = SpatialSpace::Cathedral;
        let (pre_a, pre_b, early_a, early_b, _) = threed_space(biggest);
        ThreeDStage {
            rate,
            pre_a: DelayLine::new(frames(pre_a) + 4),
            pre_b: DelayLine::new(frames(pre_b) + 4),
            pre_a_frames: frames(pre_a) as f32,
            pre_b_frames: frames(pre_b) as f32,
            early_a: DelayLine::new(frames(early_a) + 4),
            early_b: DelayLine::new(frames(early_b) + 4),
            early_a_frames: frames(early_a) as f32,
            early_b_frames: frames(early_b) as f32,
            diffuse_a: std::array::from_fn(|i| Allpass::new(frames(THREED_DIFFUSER_A_MS[i]), 0.60)),
            diffuse_b: std::array::from_fn(|i| Allpass::new(frames(THREED_DIFFUSER_B_MS[i]), 0.60)),
            phase: 0.0,
            orbit_inc: TAU * default.three_d_rate_hz / rate,
            sway: default.three_d_sway / 100.0,
            depth: 1.0,
            elevation: 1.0,
            voice_gain: 1.05,
            air_tilt: 1.0,
            amb_lp: 0.0,
            amb_hp: 0.0,
            air_lp: 0.0,
            elev_hp_a: 0.0,
            elev_hp_b: 0.0,
            lp_alpha: one_pole_alpha(6_900.0, rate),
            hp_alpha: one_pole_alpha(180.0, rate),
            air_alpha: one_pole_alpha(2_500.0, rate),
            elev_alpha: one_pole_alpha(1_900.0, rate),
        }
    }

    fn configure(&mut self, config: &Spatial) {
        let frames = |ms: f32| ((ms * self.rate / 1000.0).round() as usize).max(1) as f32;
        let (pre_a, pre_b, early_a, early_b, gain) = threed_space(config.space);
        self.pre_a_frames = frames(pre_a);
        self.pre_b_frames = frames(pre_b);
        self.early_a_frames = frames(early_a);
        self.early_b_frames = frames(early_b);
        self.voice_gain = gain * 0.78;
        self.orbit_inc = TAU * config.three_d_rate_hz / self.rate;
        // Keep the pan gain positive even at 200%, so the ambience never flips phase.
        self.sway = (0.72 * (config.three_d_sway / 100.0).clamp(0.0, 2.0)).min(0.92);
        self.depth = (config.three_d_depth / 100.0).clamp(0.0, 2.0);
        self.elevation = (config.three_d_elevation / 100.0).clamp(0.0, 2.0);
        let air = (config.three_d_air / 100.0).clamp(0.0, 2.0);
        // Air opens the diffuse bed from warm/dark (0) through natural (50) to very
        // bright and airy (200), with a high shelf as well as the band-pass edges.
        let lp_hz = (5_500.0 * (19_000.0f32 / 5_500.0).powf((air * 0.5).clamp(0.0, 1.0)))
            .min(self.rate * 0.45)
            .max(100.0);
        let hp_hz = (110.0 * (1_100.0f32 / 110.0).powf((air * 0.5).clamp(0.0, 1.0))).max(30.0);
        self.air_tilt = (0.45 + 1.35 * air).clamp(0.45, 3.15);
        self.lp_alpha = one_pole_alpha(lp_hz, self.rate);
        self.hp_alpha = one_pole_alpha(hp_hz, self.rate);
    }

    fn clear(&mut self) {
        self.pre_a.clear();
        self.pre_b.clear();
        self.early_a.clear();
        self.early_b.clear();
        for ap in &mut self.diffuse_a {
            ap.clear();
        }
        for ap in &mut self.diffuse_b {
            ap.clear();
        }
        self.phase = 0.0;
        self.amb_lp = 0.0;
        self.amb_hp = 0.0;
        self.air_lp = 0.0;
        self.elev_hp_a = 0.0;
        self.elev_hp_b = 0.0;
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let mix = amount.clamp(0.0, 2.0);
        let voice_gain = self.voice_gain * mix * self.depth;
        let elev_gain = 0.60 * voice_gain * self.elevation;
        let side_boost = THREED_DRY_SIDE_BOOST * mix;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;
            let side = (xl - xr) * 0.5;

            // Diffuse the side signal and roll off lows so bass never smears. Mono stays
            // untouched. The high shelf tilts the bed from warm (low air) to airy (high air).
            self.air_lp += self.air_alpha * (side - self.air_lp);
            let shaped = self.air_lp + (side - self.air_lp) * self.air_tilt;
            self.amb_lp += self.lp_alpha * (shaped - self.amb_lp);
            self.amb_hp += self.hp_alpha * (self.amb_lp - self.amb_hp);
            let excite = self.amb_lp - self.amb_hp;

            // Short separate pre-delays keep the diffuse bed off the dry side's zero-lag phase.
            let pre_a = self.pre_a.read_fractional(self.pre_a_frames);
            self.pre_a.push(excite);
            let pre_b = self.pre_b.read_fractional(self.pre_b_frames);
            self.pre_b.push(excite);
            let mut a = pre_a;
            for ap in &mut self.diffuse_a {
                a = ap.process(a);
            }
            let mut b = pre_b;
            for ap in &mut self.diffuse_b {
                b = ap.process(b);
            }

            // Longer early reflections add front/back depth around the diffuse halo.
            let early_a = self.early_a.read_fractional(self.early_a_frames);
            self.early_a.push(excite);
            let early_b = self.early_b.read_fractional(self.early_b_frames);
            self.early_b.push(excite);
            let bed_l = 0.82 * a + 0.52 * early_a;
            let bed_r = 0.82 * b + 0.52 * early_b;

            // The elevation layer is a bright, partly shared height bed above the side image.
            // It follows the same space-scaled pre-delay, so bigger rooms lift later and wider.
            self.elev_hp_a += self.elev_alpha * (a - self.elev_hp_a);
            self.elev_hp_b += self.elev_alpha * (b - self.elev_hp_b);
            let hi_a = a - self.elev_hp_a;
            let hi_b = b - self.elev_hp_b;
            let elev_l = (0.85 * hi_a + 0.15 * hi_b) * elev_gain;
            let elev_r = (0.15 * hi_a + 0.85 * hi_b) * elev_gain;

            let sway = self.phase.sin() * self.sway;
            let amb_l = bed_l * voice_gain * (1.0 + sway) + elev_l;
            let amb_r = bed_r * voice_gain * (1.0 - sway) + elev_r;
            let dry_side = side * side_boost;

            // Keep the centre intact; widen the dry side and add the decorrelated bed.
            *left = xl + dry_side + amb_l;
            *right = xr - dry_side + amb_r;

            self.phase += self.orbit_inc;
            if self.phase >= TAU {
                self.phase -= TAU;
            }
        }
    }
}

/// Binaural headphone render: stereo passes through a compact head-related model with
/// interaural delay, head-shadow filtering on the cross path, pinna/air tilt, a forward
/// centre reflection (wall echo) and a low-frequency bypass so bass stays solid.
struct BinauralStage {
    rate: f32,
    bass_lp: [f32; 2],
    bass_alpha: f32,
    cross_lp: [f32; 2],
    cross_alpha: f32,
    delay: [DelayLine; 2],
    delay_frames: f32,
    cross_gain: f32,
    angle_width: f32,
    air_lp: [f32; 2],
    air_alpha: f32,
    air_tilt: f32,
    echo: DelayLine,
    echo_frames: f32,
    echo_gain: f32,
    echo_low: f32,
    echo_band: f32,
    echo_low_alpha: f32,
    echo_high_alpha: f32,
}

impl BinauralStage {
    fn new(rate: f32) -> BinauralStage {
        let frames = |ms: f32| ((ms * rate / 1000.0).round() as usize).max(1);
        let max_itd = (90.0 / 2.7 / 48_000.0 * rate).ceil() as usize + 8;
        let mut stage = BinauralStage {
            rate,
            bass_lp: [0.0; 2],
            bass_alpha: one_pole_alpha(120.0, rate),
            cross_lp: [0.0; 2],
            cross_alpha: one_pole_alpha(2_700.0, rate),
            delay: [DelayLine::new(max_itd), DelayLine::new(max_itd)],
            delay_frames: frames(0.23) as f32,
            cross_gain: 0.39,
            angle_width: 1.0,
            air_lp: [0.0; 2],
            air_alpha: one_pole_alpha(3_000.0, rate),
            air_tilt: 1.0,
            echo: DelayLine::new(frames(7.5) + 8),
            echo_frames: frames(7.5) as f32,
            echo_gain: 0.05,
            echo_low: 0.0,
            echo_band: 0.0,
            echo_low_alpha: one_pole_alpha(500.0, rate),
            echo_high_alpha: one_pole_alpha(5_000.0, rate),
        };
        let default = Spatial::default();
        stage.configure(&default);
        stage
    }

    fn configure(&mut self, config: &Spatial) {
        let angle = config.binaural_angle.clamp(15.0, 90.0);
        let radians = angle.to_radians();
        // Head-radius timing: larger angles place the virtual speakers farther to the sides.
        self.delay_frames = (angle / 2.7 / 48_000.0 * self.rate).max(1.0);
        // Wide angles keep more separation (less cross-feed), small angles blend the
        // virtual speakers closer together while the interaural delay grows with angle.
        self.cross_gain = 0.48 - 0.36 * radians.sin();
        self.angle_width = 0.70 + 0.75 * ((angle - 15.0) / 75.0);
        let shadow_hz = 2_100.0 - 900.0 * radians.sin();
        self.cross_alpha = one_pole_alpha(shadow_hz, self.rate);
        self.bass_alpha = one_pole_alpha(120.0, self.rate);
        let air = (config.three_d_air / 100.0).clamp(0.0, 2.0);
        self.air_tilt = (0.25 + 1.5 * air).clamp(0.25, 3.25);
        self.echo_frames = 0.0075 * self.rate;
        self.echo_gain = 0.08 * (config.binaural_depth / 100.0).clamp(0.0, 2.0);
    }

    fn clear(&mut self) {
        self.bass_lp = [0.0; 2];
        self.cross_lp = [0.0; 2];
        for line in &mut self.delay {
            line.clear();
        }
        self.air_lp = [0.0; 2];
        self.echo.clear();
        self.echo_low = 0.0;
        self.echo_band = 0.0;
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let wet = amount.clamp(0.0, 1.0);
        let extra = (amount - 1.0).clamp(0.0, 1.0);
        let cross = (self.cross_gain * (1.0 - 0.35 * extra)).max(0.03);
        let delay = self.delay_frames * (1.0 + 0.35 * extra);
        let echo_gain = self.echo_gain * wet * (1.0 + 0.4 * extra);
        let tilt = (self.air_tilt * (1.0 + 0.2 * extra)).min(3.6);
        let [bass_alpha, cross_alpha, air_alpha] = [self.bass_alpha, self.cross_alpha, self.air_alpha];
        let [mut bass_l, mut bass_r] = self.bass_lp;
        let [mut cross_l, mut cross_r] = self.cross_lp;
        let [mut air_l, mut air_r] = self.air_lp;
        let [delay_l, delay_r] = &mut self.delay;
        let [low_alpha, high_alpha] = [self.echo_low_alpha, self.echo_high_alpha];
        let [mut echo_low, mut echo_band] = [self.echo_low, self.echo_band];
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;
            bass_l += bass_alpha * (xl - bass_l);
            bass_r += bass_alpha * (xr - bass_r);
            let hi_l = xl - bass_l;
            let hi_r = xr - bass_r;

            cross_l += cross_alpha * (hi_l - cross_l);
            cross_r += cross_alpha * (hi_r - cross_r);
            let delayed_r = delay_r.read_fractional(delay);
            let delayed_l = delay_l.read_fractional(delay);
            delay_l.push(cross_l);
            delay_r.push(cross_r);

            // Subtracting the delayed own-ear shadow from the opposite-ear leak keeps a
            // centred phantom image exactly flat while hard-panned sources gain ITD/ILD.
            let wet_l = hi_l + cross * (delayed_r - delayed_l);
            let wet_r = hi_r + cross * (delayed_l - delayed_r);

            air_l += air_alpha * (wet_l - air_l);
            air_r += air_alpha * (wet_r - air_r);
            let shaped_l = air_l + (wet_l - air_l) * tilt;
            let shaped_r = air_r + (wet_r - air_r) * tilt;

            // Keep the reflection on the side field only: a delayed copy of the centre
            // would comb-filter mono content and make voices hollow.
            let echo = self.echo.read_fractional(self.echo_frames);
            self.echo.push((xl - xr) * 0.5);
            echo_low += low_alpha * (echo - echo_low);
            echo_band += high_alpha * (echo - echo_band);
            let reflection = (echo_band - echo_low) * echo_gain;

            // Angle also sets the virtual speaker spread directly, so every step
            // from 15° to 90° widens the stage while the head model does the rest.
            let width = self.angle_width * (1.0 + 0.25 * extra);
            let mid_out = (shaped_l + shaped_r) * 0.5;
            let side_out = (shaped_l - shaped_r) * 0.5 * width;
            let left_hi = (1.0 - wet) * hi_l + wet * (mid_out + side_out);
            let right_hi = (1.0 - wet) * hi_r + wet * (mid_out - side_out);
            *left = bass_l + left_hi + reflection;
            *right = bass_r + right_hi - reflection;
        }
        self.bass_lp = [bass_l, bass_r];
        self.cross_lp = [cross_l, cross_r];
        self.air_lp = [air_l, air_r];
        self.echo_low = echo_low;
        self.echo_band = echo_band;
    }
}

/// Upmix stage: a gentle stereo-to-immersive expander. It keeps the centre and bass
/// grounded, widens the side image, extracts high-frequency height ambience through
/// decorrelating all-pass chains, and adds space-scaled cross reflections behind it.
struct UpmixStage {
    rate: f32,
    bass_lp: [f32; 2],
    bass_alpha: f32,
    hf_lp1: [f32; 2],
    hf_lp2: [f32; 2],
    hf_alpha: f32,
    height_pre: DelayLine,
    height_pre_frames: f32,
    height_a: [Allpass; 3],
    height_b: [Allpass; 3],
    refl_l: DelayLine,
    refl_r: DelayLine,
    refl_delay: f32,
    refl_lp: [f32; 2],
    refl_alpha: f32,
    width: f32,
    height_gain: f32,
    depth_gain: f32,
}

fn upmix_space(space: SpatialSpace) -> (f32, f32, f32) {
    // Reflection delay (ms), height pre-delay (ms) and reflection gain for each size.
    match space {
        SpatialSpace::Studio => (5.5, 1.2, 0.75),
        SpatialSpace::SmallRoom => (11.0, 2.8, 1.00),
        SpatialSpace::BigHall => (23.0, 6.5, 1.25),
        SpatialSpace::Cathedral => (37.0, 10.0, 1.45),
    }
}

impl UpmixStage {
    fn new(rate: f32) -> UpmixStage {
        let frames = |ms: f32| ((ms * rate / 1000.0).round() as usize).max(1);
        let max_refl = frames(46.0) + 64;
        let mut stage = UpmixStage {
            rate,
            bass_lp: [0.0; 2],
            bass_alpha: one_pole_alpha(120.0, rate),
            hf_lp1: [0.0; 2],
            hf_lp2: [0.0; 2],
            hf_alpha: one_pole_alpha(800.0, rate),
            height_pre: DelayLine::new(frames(10.0) + 8),
            height_pre_frames: frames(2.8) as f32,
            height_a: [
                Allpass::new(frames(5.3), 0.62),
                Allpass::new(frames(8.9), 0.62),
                Allpass::new(frames(12.7), 0.62),
            ],
            height_b: [
                Allpass::new(frames(6.1), 0.62),
                Allpass::new(frames(9.7), 0.62),
                Allpass::new(frames(14.3), 0.62),
            ],
            refl_l: DelayLine::new(max_refl),
            refl_r: DelayLine::new(max_refl),
            refl_delay: frames(11.0) as f32,
            refl_lp: [0.0; 2],
            refl_alpha: one_pole_alpha(5_500.0, rate),
            width: 1.0,
            height_gain: 0.28,
            depth_gain: 0.28,
        };
        let default = Spatial::default();
        stage.configure(&default);
        stage
    }

    fn configure(&mut self, config: &Spatial) {
        let (delay_ms, pre_ms, space_gain) = upmix_space(config.space);
        self.refl_delay = delay_ms * self.rate / 1000.0;
        self.height_pre_frames = pre_ms * self.rate / 1000.0;
        self.width = (config.upmix_width / 100.0).clamp(0.0, 2.0);
        // Keep the added height and reflection beds subtle so the centre stays clean
        // and normal programme peaks do not run into the output limiter.
        let space_scale = 0.75 + 0.25 * space_gain;
        self.height_gain = 0.28 * (config.upmix_height / 100.0).clamp(0.0, 2.0) * space_scale;
        self.depth_gain = 0.26 * (config.upmix_depth / 100.0).clamp(0.0, 2.0) * space_scale;
        self.bass_alpha = one_pole_alpha(120.0, self.rate);
        self.hf_alpha = one_pole_alpha(800.0, self.rate);
        self.refl_alpha = one_pole_alpha(5_500.0, self.rate);
    }

    fn clear(&mut self) {
        self.bass_lp = [0.0; 2];
        self.hf_lp1 = [0.0; 2];
        self.hf_lp2 = [0.0; 2];
        self.height_pre.clear();
        for ap in &mut self.height_a {
            ap.clear();
        }
        for ap in &mut self.height_b {
            ap.clear();
        }
        self.refl_l.clear();
        self.refl_r.clear();
        self.refl_lp = [0.0; 2];
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let width = (1.0 + (self.width - 1.0) * amount).max(0.0);
        let height_gain = self.height_gain * amount;
        let depth_gain = self.depth_gain * amount;
        let reflection_delay = self.refl_delay * (1.0 + 0.2 * (amount - 1.0).clamp(0.0, 1.0));
        let [bass_alpha, hf_alpha, refl_alpha] = [self.bass_alpha, self.hf_alpha, self.refl_alpha];
        let [mut bass_l, mut bass_r] = self.bass_lp;
        let [mut lp1_l, mut lp1_r] = self.hf_lp1;
        let [mut lp2_l, mut lp2_r] = self.hf_lp2;
        let [mut refl_l_lp, mut refl_r_lp] = self.refl_lp;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;
            bass_l += bass_alpha * (xl - bass_l);
            bass_r += bass_alpha * (xr - bass_r);
            let hi_l = xl - bass_l;
            let hi_r = xr - bass_r;
            let mid = (hi_l + hi_r) * 0.5;
            let side = (hi_l - hi_r) * 0.5 * width;

            // A second-order high pass keeps mids out of the height and reflection
            // layers: bass stays grounded and the centre stays clear and uncoloured.
            lp1_l += hf_alpha * (hi_l - lp1_l);
            lp2_l += hf_alpha * (lp1_l - lp2_l);
            lp1_r += hf_alpha * (hi_r - lp1_r);
            lp2_r += hf_alpha * (lp1_r - lp2_r);
            let hf_l = hi_l - 2.0 * lp1_l + lp2_l;
            let hf_r = hi_r - 2.0 * lp1_r + lp2_r;
            let height_in = (hf_l + hf_r) * 0.5;
            let pre = self.height_pre.read_fractional(self.height_pre_frames);
            self.height_pre.push(height_in);
            let mut ha = pre;
            for ap in &mut self.height_a {
                ha = ap.process(ha);
            }
            let mut hb = pre;
            for ap in &mut self.height_b {
                hb = ap.process(hb);
            }
            // Brighter, decorrelated height content is added as opposite-polarity
            // side, so the centre stays flat while the image opens around it.
            let height = 0.6 * ha + 0.4 * hb;

            // Space-scaled rear/side reflections: the delayed high-band difference is
            // added in opposite polarities so it widens the tail without combing the centre.
            let delayed_l = self.refl_l.read_fractional(reflection_delay);
            let delayed_r = self.refl_r.read_fractional(reflection_delay);
            self.refl_l.push(hf_l);
            self.refl_r.push(hf_r);
            refl_l_lp += refl_alpha * (delayed_r - refl_l_lp);
            refl_r_lp += refl_alpha * (delayed_l - refl_r_lp);
            let reflection = depth_gain * (refl_r_lp - refl_l_lp);

            *left = bass_l + mid + side + height_gain * height + reflection;
            *right = bass_r + mid - side - height_gain * height - reflection;
        }
        self.bass_lp = [bass_l, bass_r];
        self.hf_lp1 = [lp1_l, lp1_r];
        self.hf_lp2 = [lp2_l, lp2_r];
        self.refl_lp = [refl_l_lp, refl_r_lp];
    }
}


const ORBIT_CROSSOVER_HZ: f32 = 110.0;
const ORBIT_MAX_ITD_S: f32 = 0.000_65;
const ORBIT_SHADOW_HZ: f32 = 2_600.0;

/// 8D orbit: moves a stereo image around the listener with equal-power panning,
/// a fractional interaural delay, head-shadow filtering and a light room, while
/// a Linkwitz–Riley bass split keeps the low end dry and centred.
struct EightDStage {
    rate: f32,
    pattern: OrbitPattern,
    cos_step: f32,
    sin_step: f32,
    breath_cos_step: f32,
    breath_sin_step: f32,
    cx: f32,
    sx: f32,
    bcx: f32,
    bsx: f32,
    depth: f32,
    depth_smooth: f32,
    room: f32,
    lp: [[Biquad; 2]; 2],
    hp: [[Biquad; 2]; 2],
    lp_z: [[f32; 2]; 4],
    hp_z: [[f32; 2]; 4],
    delay_l: DelayLine,
    delay_r: DelayLine,
    max_delay: f32,
    shadow_state: [f32; 2],
    shadow_alpha: f32,
    orbit_x: f32,
    orbit_z: f32,
}

impl EightDStage {
    fn new(rate: f32) -> EightDStage {
        let max_delay = ORBIT_MAX_ITD_S * 1.3 * rate;
        let delay_frames = max_delay.ceil() as usize + 12;
        let q = FRAC_1_SQRT_2;
        let mut stage = EightDStage {
            rate,
            pattern: OrbitPattern::Circle,
            cos_step: 1.0,
            sin_step: 0.0,
            breath_cos_step: 1.0,
            breath_sin_step: 0.0,
            cx: 1.0,
            sx: 0.0,
            bcx: 1.0,
            bsx: 0.0,
            depth: 1.0,
            depth_smooth: 1.0,
            room: 0.35,
            lp: [[Biquad::new(BandKind::LowPass, ORBIT_CROSSOVER_HZ, 0.0, q, rate); 2]; 2],
            hp: [[Biquad::new(BandKind::HighPass, ORBIT_CROSSOVER_HZ, 0.0, q, rate); 2]; 2],
            lp_z: [[0.0; 2]; 4],
            hp_z: [[0.0; 2]; 4],
            delay_l: DelayLine::new(delay_frames),
            delay_r: DelayLine::new(delay_frames),
            max_delay,
            shadow_state: [0.0; 2],
            shadow_alpha: one_pole_alpha(ORBIT_SHADOW_HZ, rate),
            orbit_x: 0.0,
            orbit_z: 0.0,
        };
        stage.configure(&Spatial::default());
        stage
    }

    fn configure(&mut self, config: &Spatial) {
        self.pattern = config.orbit_pattern;
        let step = TAU * config.eight_d_rate_hz / self.rate;
        self.cos_step = step.cos();
        self.sin_step = step.sin();
        let breath = step * 0.5;
        self.breath_cos_step = breath.cos();
        self.breath_sin_step = breath.sin();
        self.depth = (config.eight_d_depth / 100.0).clamp(0.0, 2.0);
        self.room = (config.eight_d_room / 100.0).clamp(0.0, 1.0);
    }

    fn clear(&mut self) {
        self.cx = 1.0;
        self.sx = 0.0;
        self.bcx = 1.0;
        self.bsx = 0.0;
        self.depth_smooth = self.depth;
        self.lp_z = [[0.0; 2]; 4];
        self.hp_z = [[0.0; 2]; 4];
        self.delay_l.clear();
        self.delay_r.clear();
        self.shadow_state = [0.0; 2];
        self.orbit_x = 0.0;
        self.orbit_z = 0.0;
    }

    fn orbit(&self) -> (f32, f32) {
        (self.orbit_x, self.orbit_z)
    }

    fn room_amount(&self) -> f32 {
        self.room
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let wet = amount.clamp(0.0, 1.0);
        let extra = (amount - 1.0).clamp(0.0, 1.0);
        let target_depth = self.depth * (1.0 + 0.25 * extra);
        let blend = 1.0 - (-(l.len() as f32) / (0.02 * self.rate)).exp();
        self.depth_smooth += (target_depth - self.depth_smooth) * blend;
        if (target_depth - self.depth_smooth).abs() < 1e-4 {
            self.depth_smooth = target_depth;
        }
        let depth = self.depth_smooth * wet;
        let max_itd = (ORBIT_MAX_ITD_S * self.rate * (1.0 + 0.3 * extra)).min(self.max_delay);

        let lp = self.lp;
        let hp = self.hp;
        let mut lp_z = self.lp_z;
        let mut hp_z = self.hp_z;
        let [mut shadow_l, mut shadow_r] = self.shadow_state;
        let shadow_alpha = self.shadow_alpha;
        let [cos_step, sin_step, breath_cos_step, breath_sin_step] = [self.cos_step, self.sin_step, self.breath_cos_step, self.breath_sin_step];
        let mut cx = self.cx;
        let mut sx = self.sx;
        let mut bcx = self.bcx;
        let mut bsx = self.bsx;
        let pattern = self.pattern;
        let delay_l = &mut self.delay_l;
        let delay_r = &mut self.delay_r;
        let mut orbit_x = self.orbit_x;
        let mut orbit_z = self.orbit_z;

        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;

            // Fourth-order Linkwitz–Riley split: bass stays dry and untouched while
            // the upper band moves around the head.
            let low_l = lp[0][1].process(lp[0][0].process(xl, &mut lp_z[0]), &mut lp_z[1]);
            let low_r = lp[1][1].process(lp[1][0].process(xr, &mut lp_z[2]), &mut lp_z[3]);
            let high_l = hp[0][1].process(hp[0][0].process(xl, &mut hp_z[0]), &mut hp_z[1]);
            let high_r = hp[1][1].process(hp[1][0].process(xr, &mut hp_z[2]), &mut hp_z[3]);

            let (x, z) = match pattern {
                OrbitPattern::Circle => (sx, cx),
                OrbitPattern::Figure8 => (sx, 2.0 * sx * cx),
                OrbitPattern::Spiral => {
                    let radius = 0.5 + 0.5 * bcx;
                    (sx * radius, cx * radius)
                }
            };
            let pan = (x * depth).clamp(-1.0, 1.0);
            let front = (z * depth).clamp(-1.0, 1.0);

            // Equal-power pan of the centre, with the side kept as a narrowing
            // stereo width around it so stereo mixes keep their image.
            let mid = (high_l + high_r) * 0.5;
            let side = (high_l - high_r) * 0.5;
            let gain_l = (1.0 - pan).sqrt();
            let gain_r = (1.0 + pan).sqrt();
            let side_gain = 1.0 - 0.28 * pan.abs();
            let base_l = mid * gain_l + side * side_gain;
            let base_r = mid * gain_r - side * side_gain;

            // Interaural delay grows on the far ear from zero at the centre, so
            // the motion stays click-free.
            let delay_l_frames = 2.0 + pan.max(0.0) * max_itd;
            let delay_r_frames = 2.0 + (-pan).max(0.0) * max_itd;
            let delayed_l = delay_l.read_fractional(delay_l_frames);
            let delayed_r = delay_r.read_fractional(delay_r_frames);
            delay_l.push(base_l);
            delay_r.push(base_r);

            // Head shadow on the far ear: a fixed gentle low-pass blended in by pan.
            shadow_l += shadow_alpha * (delayed_l - shadow_l);
            shadow_r += shadow_alpha * (delayed_r - shadow_r);
            let shade_l = pan.max(0.0) * 0.72;
            let shade_r = (-pan).max(0.0) * 0.72;
            let left_hi = delayed_l * (1.0 - shade_l) + shadow_l * shade_l;
            let right_hi = delayed_r * (1.0 - shade_r) + shadow_r * shade_r;

            // A small rear level drop gives the orbit depth without hollowing the front.
            let rear = (-front).clamp(0.0, 1.0);
            let level = (1.0 + 0.16 * pan.abs()) * (1.0 - 0.10 * rear);
            *left = low_l + left_hi * level;
            *right = low_r + right_hi * level;

            let next_cx = cx * cos_step - sx * sin_step;
            let next_sx = sx * cos_step + cx * sin_step;
            cx = next_cx;
            sx = next_sx;
            let next_bcx = bcx * breath_cos_step - bsx * breath_sin_step;
            let next_bsx = bsx * breath_cos_step + bcx * breath_sin_step;
            bcx = next_bcx;
            bsx = next_bsx;
            orbit_x = pan;
            orbit_z = front;
        }

        // Keep the phasor exactly on the unit circle over long sessions.
        let norm = (cx * cx + sx * sx).sqrt();
        if norm > 0.0 {
            cx /= norm;
            sx /= norm;
        }
        let breath_norm = (bcx * bcx + bsx * bsx).sqrt();
        if breath_norm > 0.0 {
            bcx /= breath_norm;
            bsx /= breath_norm;
        }
        self.cx = cx;
        self.sx = sx;
        self.bcx = bcx;
        self.bsx = bsx;
        self.lp_z = lp_z;
        self.hp_z = hp_z;
        self.shadow_state = [shadow_l, shadow_r];
        self.orbit_x = orbit_x;
        self.orbit_z = orbit_z;
    }
}


const QUAD_POINTS: usize = 4;
/// Calibrated so the four spread points keep programme loudness steady.
/// Each point is 0.7× the previous in amplitude, so point 0 is loudest and
/// points 1, 2 and 3 step down by about 3 dB each.
const QUAD_POINT_GAINS: [f32; QUAD_POINTS] = [0.453_167, 0.317_217, 0.222_052, 0.155_436];
const QUAD_GAIN_SUM: f32 = QUAD_POINT_GAINS[0] + QUAD_POINT_GAINS[1] + QUAD_POINT_GAINS[2] + QUAD_POINT_GAINS[3];

/// Quad orbit: four phantom points spaced 90° apart turn around the listener,
/// each quieter than the point before it. Like 8D it keeps the low end dry and
/// centred while the upper band orbits with equal-power panning, per-point
/// head shadow, a shared front/back interaural delay and a subtle room.
struct QuadStage {
    rate: f32,
    cos_step: f32,
    sin_step: f32,
    cx: f32,
    sx: f32,
    depth: f32,
    depth_smooth: f32,
    room: f32,
    lp: [[Biquad; 2]; 2],
    hp: [[Biquad; 2]; 2],
    lp_z: [[f32; 2]; 4],
    hp_z: [[f32; 2]; 4],
    max_delay: f32,
    delay_l: DelayLine,
    delay_r: DelayLine,
    shadow_state: [[f32; 2]; QUAD_POINTS],
    shadow_alpha: f32,
    orbit_x: f32,
    orbit_z: f32,
}

impl QuadStage {
    fn new(rate: f32) -> QuadStage {
        let max_delay = ORBIT_MAX_ITD_S * 1.3 * rate;
        let delay_frames = max_delay.ceil() as usize + 12;
        let q = FRAC_1_SQRT_2;
        let mut stage = QuadStage {
            rate,
            cos_step: 1.0,
            sin_step: 0.0,
            cx: 1.0,
            sx: 0.0,
            depth: 1.0,
            depth_smooth: 1.0,
            room: 0.35,
            lp: [[Biquad::new(BandKind::LowPass, ORBIT_CROSSOVER_HZ, 0.0, q, rate); 2]; 2],
            hp: [[Biquad::new(BandKind::HighPass, ORBIT_CROSSOVER_HZ, 0.0, q, rate); 2]; 2],
            lp_z: [[0.0; 2]; 4],
            hp_z: [[0.0; 2]; 4],
            max_delay,
            delay_l: DelayLine::new(delay_frames),
            delay_r: DelayLine::new(delay_frames),
            shadow_state: [[0.0; 2]; QUAD_POINTS],
            shadow_alpha: one_pole_alpha(ORBIT_SHADOW_HZ, rate),
            orbit_x: 0.0,
            orbit_z: 0.0,
        };
        stage.configure(&Spatial::default());
        stage
    }

    fn configure(&mut self, config: &Spatial) {
        let step = TAU * config.eight_d_rate_hz / self.rate;
        self.cos_step = step.cos();
        self.sin_step = step.sin();
        self.depth = (config.eight_d_depth / 100.0).clamp(0.0, 2.0);
        self.room = (config.eight_d_room / 100.0).clamp(0.0, 1.0);
    }

    fn clear(&mut self) {
        self.cx = 1.0;
        self.sx = 0.0;
        self.depth_smooth = self.depth;
        self.lp_z = [[0.0; 2]; 4];
        self.hp_z = [[0.0; 2]; 4];
        self.delay_l.clear();
        self.delay_r.clear();
        self.shadow_state = [[0.0; 2]; QUAD_POINTS];
        self.orbit_x = 0.0;
        self.orbit_z = 0.0;
    }

    fn orbit(&self) -> (f32, f32) {
        (self.orbit_x, self.orbit_z)
    }

    fn room_amount(&self) -> f32 {
        self.room
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let wet = amount.clamp(0.0, 1.0);
        let extra = (amount - 1.0).clamp(0.0, 1.0);
        let target_depth = self.depth * (1.0 + 0.25 * extra);
        let blend = 1.0 - (-(l.len() as f32) / (0.02 * self.rate)).exp();
        self.depth_smooth += (target_depth - self.depth_smooth) * blend;
        if (target_depth - self.depth_smooth).abs() < 1e-4 {
            self.depth_smooth = target_depth;
        }
        let depth = self.depth_smooth * wet;
        let max_itd = (ORBIT_MAX_ITD_S * self.rate * (1.0 + 0.3 * extra)).min(self.max_delay);
        // Four coincident copies collapse to one dry centre source at depth 0.
        let folded = 1.0 / QUAD_GAIN_SUM;
        let coherence = folded + (1.0 - folded) * depth.clamp(0.0, 1.0);

        let lp = self.lp;
        let hp = self.hp;
        let mut lp_z = self.lp_z;
        let mut hp_z = self.hp_z;
        let mut shadow_state = self.shadow_state;
        let shadow_alpha = self.shadow_alpha;
        let [cos_step, sin_step] = [self.cos_step, self.sin_step];
        let mut cx = self.cx;
        let mut sx = self.sx;
        let delay_l = &mut self.delay_l;
        let delay_r = &mut self.delay_r;
        let mut orbit_x = self.orbit_x;
        let mut orbit_z = self.orbit_z;

        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;

            // Same fourth-order Linkwitz–Riley split as 8D: bass stays dry and
            // untouched while the upper band becomes four orbiting points.
            let low_l = lp[0][1].process(lp[0][0].process(xl, &mut lp_z[0]), &mut lp_z[1]);
            let low_r = lp[1][1].process(lp[1][0].process(xr, &mut lp_z[2]), &mut lp_z[3]);
            let high_l = hp[0][1].process(hp[0][0].process(xl, &mut hp_z[0]), &mut hp_z[1]);
            let high_r = hp[1][1].process(hp[1][0].process(xr, &mut hp_z[2]), &mut hp_z[3]);
            let mid = (high_l + high_r) * 0.5;
            let side = (high_l - high_r) * 0.5;

            // Four points at 90° offsets, rotating together around the head.
            let point_x = [sx, cx, -sx, -cx];
            let point_z = [cx, -sx, -cx, sx];
            let mut sum_l = 0.0f32;
            let mut sum_r = 0.0f32;
            let mut base_pan = 0.0f32;
            let mut base_front = 0.0f32;
            for k in 0..QUAD_POINTS {
                let pan = (point_x[k] * depth).clamp(-1.0, 1.0);
                let front = (point_z[k] * depth).clamp(-1.0, 1.0);
                let gain_l = (1.0 - pan).sqrt();
                let gain_r = (1.0 + pan).sqrt();
                let side_gain = 1.0 - 0.28 * pan.abs();
                let base_l = mid * gain_l + side * side_gain;
                let base_r = mid * gain_r - side * side_gain;

                let shadow = &mut shadow_state[k];
                shadow[0] += shadow_alpha * (base_l - shadow[0]);
                shadow[1] += shadow_alpha * (base_r - shadow[1]);
                let shade_l = pan.max(0.0) * 0.72;
                let shade_r = (-pan).max(0.0) * 0.72;
                let left_hi = base_l * (1.0 - shade_l) + shadow[0] * shade_l;
                let right_hi = base_r * (1.0 - shade_r) + shadow[1] * shade_r;
                let rear = (-front).clamp(0.0, 1.0);
                let level = (1.0 + 0.16 * pan.abs()) * (1.0 - 0.10 * rear);
                let weight = QUAD_POINT_GAINS[k] * coherence * level;
                sum_l += left_hi * weight;
                sum_r += right_hi * weight;
                if k == 0 {
                    base_pan = pan;
                    base_front = front;
                }
            }

            // One shared fractional delay keeps the 8D-like far-ear timing without
            // comb-filtering the four points against each other.
            let delay_l_frames = 2.0 + base_pan.max(0.0) * max_itd;
            let delay_r_frames = 2.0 + (-base_pan).max(0.0) * max_itd;
            let delayed_l = delay_l.read_fractional(delay_l_frames);
            let delayed_r = delay_r.read_fractional(delay_r_frames);
            delay_l.push(sum_l);
            delay_r.push(sum_r);
            *left = low_l + delayed_l;
            *right = low_r + delayed_r;
            orbit_x = base_pan;
            orbit_z = base_front;

            let next_cx = cx * cos_step - sx * sin_step;
            let next_sx = sx * cos_step + cx * sin_step;
            cx = next_cx;
            sx = next_sx;
        }

        // Keep the phasor exactly on the unit circle over long sessions.
        let norm = (cx * cx + sx * sx).sqrt();
        if norm > 0.0 {
            cx /= norm;
            sx /= norm;
        }
        self.cx = cx;
        self.sx = sx;
        self.lp_z = lp_z;
        self.hp_z = hp_z;
        self.shadow_state = shadow_state;
        self.orbit_x = orbit_x;
        self.orbit_z = orbit_z;
    }
}

/// Real-time stereo spatial processor. Parameter changes are smoothed; switching modes or
/// toggling the stage clears the tails so old audio never leaks into the new setting.
pub struct SpatialProcessor {
    rate: f32,
    config: Spatial,
    amount_smooth: f32,
    bass_coeff: Option<Biquad>,
    bass_z: [f32; 2],
    crossfeed_lp: [f32; 2],
    crossfeed_alpha: f32,
    crossfeed_delay_target: f32,
    crossfeed_delay_smooth: f32,
    crossfeed_delay: [DelayLine; 2],
    wide_lp: f32,
    wide_lp2: f32,
    wide_alpha: f32,
    room: RoomReverb,
    three_d: ThreeDStage,
    binaural: BinauralStage,
    upmix: UpmixStage,
    eight_d: EightDStage,
    quad: QuadStage,
}

impl SpatialProcessor {
    pub fn new(rate: f32) -> SpatialProcessor {
        let rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        let default = Spatial::default();
        let delay_frames = default.crossfeed_delay_ms * 0.001 * rate;
        let max_frames = (CROSSFEED_MAX_DELAY_S * rate).ceil() as usize + 6;
        let mut three_d = ThreeDStage::new(rate);
        three_d.configure(&default);
        SpatialProcessor {
            rate,
            config: default,
            amount_smooth: 0.0,
            bass_coeff: Some(Biquad::new(BandKind::HighPass, default.bass_cutoff, 0.0, FRAC_1_SQRT_2, rate)),
            bass_z: [0.0; 2],
            crossfeed_lp: [0.0; 2],
            crossfeed_alpha: one_pole_alpha(default.crossfeed_tone_hz, rate),
            crossfeed_delay_target: delay_frames,
            crossfeed_delay_smooth: delay_frames,
            crossfeed_delay: [DelayLine::new(max_frames), DelayLine::new(max_frames)],
            wide_lp: 0.0,
            wide_lp2: 0.0,
            wide_alpha: one_pole_alpha(default.wide_focus_hz, rate),
            room: RoomReverb::new(rate, default.space, default.room_decay, default.room_damping, default.room_width, default.room_diffusion),
            three_d,
            binaural: BinauralStage::new(rate),
            upmix: UpmixStage::new(rate),
            eight_d: EightDStage::new(rate),
            quad: QuadStage::new(rate),
        }
    }

    pub fn config(&self) -> Spatial {
        self.config
    }

    fn reset(&mut self) {
        self.bass_z = [0.0; 2];
        self.crossfeed_lp = [0.0; 2];
        for delay in &mut self.crossfeed_delay {
            delay.clear();
        }
        self.wide_lp = 0.0;
        self.wide_lp2 = 0.0;
        self.room.clear();
        self.three_d.clear();
        self.binaural.clear();
        self.upmix.clear();
        self.eight_d.clear();
        self.quad.clear();
    }

    pub fn configure(&mut self, rate: f32, mut config: Spatial) {
        config.sanitize();
        if (self.rate - rate).abs() > 0.5 {
            *self = SpatialProcessor::new(rate);
        }
        let previous = self.config;
        let orbit_mode = matches!(config.mode, SpatialMode::EightD | SpatialMode::Quad);
        let restart = previous.enabled != config.enabled
            || (config.enabled && previous.mode != config.mode)
            || previous.space != config.space
            || (config.enabled && config.mode == SpatialMode::EightD && previous.mode == SpatialMode::EightD && previous.orbit_pattern != config.orbit_pattern);
        let bass_changed = (previous.bass_cutoff - config.bass_cutoff).abs() > 1e-4;
        let was_enabled = previous.enabled;
        self.config = config;
        self.crossfeed_alpha = one_pole_alpha(config.crossfeed_tone_hz, self.rate);
        self.wide_alpha = one_pole_alpha(config.wide_focus_hz, self.rate);
        let delay_target = config.crossfeed_delay_ms * 0.001 * self.rate;
        self.crossfeed_delay_target = delay_target;
        // Concert shares the hall engine with Room but uses its own width control,
        // and shares Upmix's height/rear stage with its own width, height and depth.
        // 8D and Quad use the studio room as a fixed, subtle ambience bed of their own.
        let room_width = if config.mode == SpatialMode::Concert { config.concert_width } else { config.room_width };
        let was_orbit = matches!(previous.mode, SpatialMode::EightD | SpatialMode::Quad);
        let rebuild_room = previous.space != config.space || was_orbit != orbit_mode;
        if orbit_mode {
            let (decay, damping, width, diffusion) = (80.0, 60.0, 135.0, 120.0);
            if rebuild_room {
                self.room = RoomReverb::new(self.rate, SpatialSpace::Studio, decay, damping, width, diffusion);
            } else {
                self.room.set_params(decay, damping, width, diffusion);
            }
        } else if rebuild_room {
            self.room = RoomReverb::new(self.rate, config.space, config.room_decay, config.room_damping, room_width, config.room_diffusion);
        } else {
            self.room.set_params(config.room_decay, config.room_damping, room_width, config.room_diffusion);
        }
        self.three_d.configure(&config);
        self.binaural.configure(&config);
        let mut upmix_config = config;
        if config.mode == SpatialMode::Concert {
            upmix_config.upmix_width = config.concert_width;
            upmix_config.upmix_height = config.concert_height;
            upmix_config.upmix_depth = config.concert_depth;
        }
        self.upmix.configure(&upmix_config);
        self.eight_d.configure(&config);
        self.quad.configure(&config);
        if bass_changed {
            self.bass_coeff = (config.bass_cutoff > 0.0).then(|| Biquad::new(BandKind::HighPass, config.bass_cutoff, 0.0, FRAC_1_SQRT_2, self.rate));
            if config.bass_cutoff == 0.0 || restart {
                self.bass_z = [0.0; 2];
            }
        }
        if !config.enabled || restart {
            self.reset();
            if !was_enabled && config.enabled {
                self.amount_smooth = 0.0;
            }
        }
        if !config.enabled || restart || !was_enabled {
            self.crossfeed_delay_smooth = delay_target;
        }
    }

    fn bass_mono(&mut self, l: &mut [f32], r: &mut [f32]) {
        let Some(coeff) = self.bass_coeff else { return };
        let mut z = self.bass_z;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let mid = (*left + *right) * 0.5;
            let side = coeff.process((*left - *right) * 0.5, &mut z);
            *left = mid + side;
            *right = mid - side;
        }
        self.bass_z = z;
    }

    /// Current orbit position as (horizontal, front) in -1..1 while 8D or Quad runs.
    pub fn orbit(&self) -> Option<(f32, f32)> {
        if !self.config.enabled {
            return None;
        }
        match self.config.mode {
            SpatialMode::EightD => Some(self.eight_d.orbit()),
            SpatialMode::Quad => Some(self.quad.orbit()),
            _ => None,
        }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        if !self.config.enabled {
            return;
        }
        let n = l.len().min(r.len());
        if n == 0 {
            return;
        }
        let (l, r) = (&mut l[..n], &mut r[..n]);
        self.bass_mono(l, r);
        let target = (self.config.amount / 100.0).clamp(0.0, 2.0);
        let blend = 1.0 - (-(n as f32) / (0.02 * self.rate)).exp();
        self.amount_smooth += (target - self.amount_smooth) * blend;
        if (target - self.amount_smooth).abs() < 1e-4 {
            self.amount_smooth = target;
        }
        let amount = self.amount_smooth;
        let delay_target = self.crossfeed_delay_target;
        self.crossfeed_delay_smooth += (delay_target - self.crossfeed_delay_smooth) * blend;
        if (delay_target - self.crossfeed_delay_smooth).abs() < 1e-3 {
            self.crossfeed_delay_smooth = delay_target;
        }
        let delay_frames = self.crossfeed_delay_smooth.max(2.0);
        match self.config.mode {
            SpatialMode::Wide => {
                // 0..100% scales the side above the focus frequency by up to +120%.
                let width = 1.0 + WIDE_MAX_BOOST * amount;
                let center = (1.0 + (self.config.wide_center / 100.0 - 1.0) * amount).max(0.0);
                let alpha = self.wide_alpha;
                let mut lp = self.wide_lp;
                let mut lp2 = self.wide_lp2;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    let mid = (xl + xr) * 0.5;
                    let side = (xl - xr) * 0.5;
                    // Two cascaded one-poles give a clearer 12 dB/oct split, so focus
                    // really keeps everything below it narrow while widening above.
                    lp += alpha * (side - lp);
                    lp2 += alpha * (lp - lp2);
                    let low = lp2;
                    let out_side = low + (side - low) * width;
                    let out_mid = mid * center;
                    *left = out_mid + out_side;
                    *right = out_mid - out_side;
                }
                self.wide_lp = lp;
                self.wide_lp2 = lp2;
            }
            SpatialMode::Crossfeed => {
                // Linkwitz-style crossfeed on the side difference: a fractional-delayed,
                // low-passed cross signal is mixed in as a difference around a full dry
                // direct path, so the centre is exactly flat at every frequency and the
                // highs are never dulled or combed.
                let cross_db = -8.0 * amount;
                let a = 1.0 - 10f32.powf(cross_db / 20.0);
                let alpha = self.crossfeed_alpha;
                let mut lp = self.crossfeed_lp;
                let [delay_l, delay_r] = &mut self.crossfeed_delay;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    lp[0] += alpha * (xl - lp[0]);
                    lp[1] += alpha * (xr - lp[1]);
                    let delayed_l = delay_l.read_fractional(delay_frames);
                    let delayed_r = delay_r.read_fractional(delay_frames);
                    delay_l.push(lp[0]);
                    delay_r.push(lp[1]);
                    let cross = a * (delayed_r - delayed_l);
                    *left = xl + cross;
                    *right = xr - cross;
                }
                self.crossfeed_lp = lp;
            }
            SpatialMode::Room => {
                let wet_gain = 0.46 * amount;
                self.room.process(l, r, wet_gain);
            }
            SpatialMode::ThreeD => {
                self.three_d.process(l, r, amount);
            }
            SpatialMode::Binaural => {
                self.binaural.process(l, r, amount);
            }
            SpatialMode::Upmix => {
                self.upmix.process(l, r, amount);
            }
            SpatialMode::Concert => {
                // A complete virtual venue: early/height/rear bloom from Upmix wrapped
                // in the hall's diffusion and late tail, kept at matched gain.
                self.room.process(l, r, 0.24 * amount);
                self.upmix.process(l, r, 0.66 * amount);
            }
            SpatialMode::EightD => {
                self.eight_d.process(l, r, amount);
                let room_gain = 0.34 * self.eight_d.room_amount() * amount.clamp(0.0, 1.0);
                if room_gain > 0.0 {
                    self.room.process(l, r, room_gain);
                }
            }
            SpatialMode::Quad => {
                self.quad.process(l, r, amount);
                let room_gain = 0.34 * self.quad.room_amount() * amount.clamp(0.0, 1.0);
                if room_gain > 0.0 {
                    self.room.process(l, r, room_gain);
                }
            }
        }
        // One clean safety ceiling for every mode instead of saturating each stage.
        for value in l.iter_mut().chain(r.iter_mut()) {
            *value = soft_clip(*value);
        }
    }
}

/// Soft safety saturation for peaks that would otherwise clip after a spatial stage.
#[inline]
fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= 0.995 {
        x
    } else {
        x.signum() * (0.995 + 0.005 * ((a - 0.995) / 0.005).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(mode: SpatialMode, amount: f32, bass_cutoff: f32) -> Spatial {
        Spatial { enabled: true, mode, amount, bass_cutoff, space: SpatialSpace::SmallRoom, ..Spatial::default() }
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    }

    fn corr(l: &[f32], r: &[f32]) -> f32 {
        let (mut dot, mut el, mut er) = (0.0f32, 0.0f32, 0.0f32);
        for (a, b) in l.iter().zip(r) {
            dot += a * b;
            el += a * a;
            er += b * b;
        }
        dot / (el * er).sqrt().max(1e-12)
    }

    #[test]
    fn disabled_is_bit_exact() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, Spatial { enabled: false, mode: SpatialMode::Wide, amount: 100.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom, ..Spatial::default() });
        let (mut l, mut r) = ([0.2f32; 64], [-0.3f32; 64]);
        p.process(&mut l, &mut r);
        assert_eq!(l, [0.2f32; 64]);
        assert_eq!(r, [-0.3f32; 64]);
    }

    #[test]
    fn wide_boosts_side_but_keeps_center() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Wide, 100.0, 0.0));
        // High-frequency side content sits above Wide's focus filter and reaches the full +120%.
        let high: [f32; 4096] = std::array::from_fn(|i| if i % 2 == 0 { 0.05 } else { -0.05 });
        let low: [f32; 4096] = high.map(|x| -x);
        let (mut l, mut r) = (high, low);
        p.process(&mut l, &mut r);
        assert!((l[4095].abs() - 0.11).abs() < 2e-3 && (r[4095].abs() - 0.11).abs() < 2e-3, "side should reach 2.2x, got {} {}", l[4095], r[4095]);
        let (mut l, mut r) = ([0.2f32; 4096], [0.2f32; 4096]);
        p.process(&mut l, &mut r);
        assert!((l[4095] - 0.2).abs() < 1e-5 && (r[4095] - 0.2).abs() < 1e-5, "mid stays put");
    }

    #[test]
    fn wide_focus_keeps_lows_narrower_than_highs() {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Wide, 100.0, 0.0);
        cfg.wide_focus_hz = 150.0;
        p.configure(48_000.0, cfg);
        // DC sits in the low band and passes at unity; Nyquist sits in the high band and gets the full +120%.
        let (mut l, mut r) = ([0.1f32; 4096], [-0.1f32; 4096]);
        p.process(&mut l, &mut r);
        assert!((l[4095] - 0.1).abs() < 2e-3, "low side should stay narrow: {}", l[4095]);
        let high: [f32; 4096] = std::array::from_fn(|i| if i % 2 == 0 { 0.1 } else { -0.1 });
        let low: [f32; 4096] = high.map(|x| -x);
        let (mut l, mut r) = (high, low);
        p.configure(48_000.0, config(SpatialMode::Wide, 0.0, 0.0));
        p.configure(48_000.0, config(SpatialMode::Wide, 100.0, 0.0));
        p.process(&mut l, &mut r);
        assert!((l[4095].abs() - 0.22).abs() < 3e-3, "high side should widen fully: {}", l[4095]);
    }

    #[test]
    fn bass_mono_removes_low_side_and_keeps_high_side() {
        let tone = |hz: f32, count: usize| -> Vec<f32> {
            (0..count).map(|i| 0.2 * (TAU * hz * i as f32 / 48_000.0).sin()).collect()
        };
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Wide, 0.0, 120.0));
        let low: Vec<f32> = tone(30.0, 4096);
        let low_r: Vec<f32> = low.iter().map(|x| -x).collect();
        let (mut l, mut r) = (low.clone(), low_r);
        p.process(&mut l, &mut r);
        assert!(rms(&l[1024..]) < rms(&low[1024..]) * 0.2, "low side is filtered out");
        let high: Vec<f32> = tone(4000.0, 4096);
        let high_r: Vec<f32> = high.iter().map(|x| -x).collect();
        let (mut l, mut r) = (high.clone(), high_r);
        p.process(&mut l, &mut r);
        let flipped: Vec<f32> = l[1024..].iter().map(|x| -x).collect();
        assert!(rms(&flipped) > rms(&high[1024..]) * 0.8, "high side passes");
    }

    #[test]
    fn crossfeed_leaks_to_the_other_channel_and_is_stable() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Crossfeed, 100.0, 0.0));
        let (mut l, mut r) = (vec![0.2f32; 4096], vec![0.0f32; 4096]);
        p.process(&mut l, &mut r);
        assert!(l[4000].abs() > 0.05 && r[4000].abs() > 0.02, "crossfeed should reach the other ear");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
        let tone: Vec<f32> = (0..4096).map(|i| 0.2 * (TAU * 100.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (tone.clone(), tone.clone());
        p.process(&mut l, &mut r);
        assert!(rms(&l[2048..]) > 0.12, "centre low end keeps its level");
    }

    #[test]
    fn fractional_delay_preserves_time_of_impulse_at_fractional_positions() {
        for rate in [44_100.0, 48_000.0, 96_000.0] {
            let frames: f32 = 0.0003 * rate;
            let mut line = DelayLine::new(frames.ceil() as usize + 2);
            let mut peak_at = 0usize;
            let mut peak = 0.0f32;
            for i in 0..512 {
                let out = line.read_fractional(frames);
                if out.abs() > peak {
                    peak = out.abs();
                    peak_at = i;
                }
                line.push(if i == 64 { 1.0 } else { 0.0 });
            }
            let expected = 64 + frames as usize;
            assert!((peak_at as i32 - expected as i32).abs() <= 1, "peak {peak_at}, expected around {expected} at {rate} Hz");
            assert!(peak > 0.55, "fractional tap keeps impulse weight (got {peak})");
        }
    }

    #[test]
    fn hadamard_is_orthogonal() {
        let mut x = [0.2f32, -0.4, 0.7, 0.1, -0.3, 0.5, 0.9, -0.6];
        let energy: f32 = x.iter().map(|v| v * v).sum();
        hadamard8(&mut x);
        let mixed: f32 = x.iter().map(|v| v * v).sum();
        assert!((energy - mixed).abs() < 1e-5, "Hadamard should preserve energy: {energy} vs {mixed}");
    }

    fn impulse_response(space: SpatialSpace, amount: f32, frames: usize) -> (Vec<f32>, Vec<f32>) {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Room, amount, 0.0);
        cfg.space = space;
        p.configure(48_000.0, cfg);
        let mut l = vec![0.0f32; frames];
        let mut r = vec![0.0f32; frames];
        l[0] = 0.5;
        p.process(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn room_adds_a_finite_tail() {
        let (l, r) = impulse_response(SpatialSpace::SmallRoom, 100.0, 16_384);
        let mut l2 = l.clone();
        let mut r2 = r.clone();
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Room, 100.0, 0.0));
        let (mut l3, mut r3) = (vec![0.0f32; 16_384], vec![0.0f32; 16_384]);
        l3[0] = 0.5;
        p.process(&mut l3, &mut r3);
        p.process(&mut l2, &mut r2);
        let tail = l[3000..].iter().chain(&r[3000..]).fold(0.0f32, |acc, x| acc.max(x.abs()));
        assert!(tail > 1e-4 && tail < 1.0, "reverb tail should be present and bounded, got {tail}");
        assert!(l.iter().chain(&r).chain(&l2).chain(&r2).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn rooms_get_longer_and_bigger_from_studio_to_cathedral() {
        let tail_energy = |space: SpatialSpace, start: usize, end: usize| {
            let (l, r) = impulse_response(space, 100.0, end);
            l[start..end].iter().map(|x| x * x).sum::<f32>() + r[start..end].iter().map(|x| x * x).sum::<f32>()
        };
        // Late energy (0.5–1.5 s) grows with room size.
        let studio = tail_energy(SpatialSpace::Studio, 24_000, 72_000);
        let small = tail_energy(SpatialSpace::SmallRoom, 24_000, 72_000);
        let hall = tail_energy(SpatialSpace::BigHall, 24_000, 72_000);
        let cathedral = tail_energy(SpatialSpace::Cathedral, 24_000, 72_000);
        assert!(small > studio, "small room should keep more late energy than studio: {small} vs {studio}");
        assert!(hall > small, "big hall should keep more late energy than small room: {hall} vs {small}");
        assert!(cathedral > hall, "cathedral should keep more late energy than big hall: {cathedral} vs {hall}");
        // Early reflection clusters also arrive later in larger spaces.
        let first_echo = |space: SpatialSpace| {
            let (l, r) = impulse_response(space, 100.0, 12_000);
            l.iter().zip(&r).position(|(a, b)| a.abs().max(b.abs()) > 1e-3 && (a.abs() > 0.0)).unwrap_or(0)
        };
        assert!(first_echo(SpatialSpace::Studio) < 4000);
    }

    #[test]
    fn room_wet_signal_widens_mono_impulse_but_stays_bounded() {
        let (l, r) = impulse_response(SpatialSpace::BigHall, 100.0, 48_000);
        let peak = l.iter().chain(&r).fold(0.0f32, |a, x| a.max(x.abs()));
        assert!(peak > 0.02 && peak < 1.0, "wet impulse peak stays in a useful range: {peak}");
        let side: f32 = l.iter().zip(&r).map(|(a, b)| (a - b) * (a - b)).sum();
        let mid: f32 = l.iter().zip(&r).map(|(a, b)| (a + b) * (a + b)).sum();
        assert!(side > 0.01 * mid, "diffused room tail should have stereo width: side {side}, mid {mid}");

        // Steady noise at 65% should stay near the input level, not swamp or vanish under it.
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Room, 65.0, 0.0);
        cfg.space = SpatialSpace::BigHall;
        p.configure(48_000.0, cfg);
        let mut seed = 0x1234_5678u32;
        let mut l = vec![0.0f32; 96_000];
        let mut r = vec![0.0f32; 96_000];
        for i in 0..l.len() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            l[i] = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.3;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            r[i] = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.3;
        }
        let input = rms(&l[48_000..]);
        p.process(&mut l, &mut r);
        let output = rms(&l[48_000..]);
        let ratio = output / input;
        assert!((0.85..1.15).contains(&ratio), "room wet level should stay balanced: {ratio}");
    }

    #[test]
    fn three_d_at_zero_amount_passes_stereo_through() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::ThreeD, 0.0, 0.0));
        let mut l: Vec<f32> = (0..4096).map(|i| 0.2 * (TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let mut r: Vec<f32> = (0..4096).map(|i| 0.18 * (TAU * 660.0 * i as f32 / 48_000.0).cos()).collect();
        let (in_l, in_r) = (l.clone(), r.clone());
        p.process(&mut l, &mut r);
        for i in 0..l.len() {
            assert!((l[i] - in_l[i]).abs() < 1e-5 && (r[i] - in_r[i]).abs() < 1e-5, "3D at amount 0 should pass through at sample {i}");
        }
    }

    #[test]
    fn three_d_widens_and_sways_a_music_like_mix() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::ThreeD, 100.0, 0.0));
        let frames = 48_000 * 8;
        let mut l = vec![0.0f32; frames];
        let mut r = vec![0.0f32; frames];
        let mut seed = 0x1357_9bdfu32;
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.28;
            let mid = 0.08 * (TAU * 220.0 * t).sin() + 0.06 * (TAU * 330.0 * t).sin();
            l[i] = mid + side;
            r[i] = mid - side;
        }
        let input_rms = rms(&l[24_000..]);
        p.process(&mut l, &mut r);

        let window = 12_000;
        let mut min_balance = 1.0f32;
        let mut max_balance = -1.0f32;
        let mut corr_sum = 0.0f32;
        let mut corr_n = 0usize;
        let mut side_energy = 0.0f32;
        let mut total_energy = 0.0f32;
        for (cl, cr) in l[24_000..].chunks_exact(window).zip(r[24_000..].chunks_exact(window)) {
            let el: f32 = cl.iter().map(|x| x * x).sum();
            let er: f32 = cr.iter().map(|x| x * x).sum();
            let dot: f32 = cl.iter().zip(cr).map(|(a, b)| a * b).sum();
            if el + er <= 0.0 {
                continue;
            }
            let balance = (el - er) / (el + er);
            min_balance = min_balance.min(balance);
            max_balance = max_balance.max(balance);
            corr_sum += dot / (el * er).sqrt();
            corr_n += 1;
            let side: f32 = cl.iter().zip(cr).map(|(a, b)| (a - b) * (a - b)).sum();
            let mid: f32 = cl.iter().zip(cr).map(|(a, b)| (a + b) * (a + b)).sum();
            side_energy += side;
            total_energy += mid + side;
        }
        let mean_corr = corr_sum / corr_n as f32;
        let side_ratio = (side_energy / total_energy).sqrt();
        let out_rms = rms(&l[24_000..]);
        // Decorrelated side bed should lower interaural correlation and keep/raise side energy.
        assert!(mean_corr < 0.25, "3D should decorrelate the ears: {mean_corr}");
        assert!(side_ratio > 0.35, "3D should widen the side image: {side_ratio}");
        assert!(min_balance < -0.05 && max_balance > 0.05, "3D ambience should sway both ways: {min_balance:.3}..{max_balance:.3}");
        assert!(out_rms > input_rms * 0.85 && out_rms < input_rms * 1.45, "3D level should stay balanced: {:.3}", out_rms / input_rms);
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn three_d_keeps_center_stable_in_mono() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::ThreeD, 100.0, 0.0));
        let mut l = vec![0.0f32; 48_000];
        let mut r = vec![0.0f32; 48_000];
        for i in 0..l.len() {
            let tone = 0.2 * (TAU * 440.0 * i as f32 / 48_000.0).sin();
            l[i] = tone;
            r[i] = tone;
        }
        let input_rms = rms(&l);
        p.process(&mut l, &mut r);
        let mid: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5).collect();
        let side: Vec<f32> = l.iter().zip(&r).map(|(a, b)| (a - b) * 0.5).collect();
        let mid_rms = rms(&mid);
        let side_rms = rms(&side);
        assert!((mid_rms - input_rms).abs() < 1e-4, "mono centre should stay intact: {mid_rms} vs {input_rms}");
        assert!(side_rms < 1e-4, "a mono signal has no side information to spatialize: {side_rms}");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn bass_mono_applies_in_every_spatial_mode() {
        let tone = |hz: f32, count: usize| -> Vec<f32> {
            (0..count).map(|i| 0.2 * (TAU * hz * i as f32 / 48_000.0).sin()).collect()
        };
        for mode in SpatialMode::ALL {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, Spatial { enabled: true, mode, amount: 0.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom, ..Spatial::default() });
            let low = tone(30.0, 8192);
            let (mut l, mut r) = (low.clone(), low.iter().map(|x| -x).collect::<Vec<_>>());
            p.process(&mut l, &mut r);
            assert!(rms(&l[2048..]) < rms(&low[2048..]) * 0.2, "{mode:?}: low side should be filtered by bass mono");

            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, Spatial { enabled: true, mode, amount: 0.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom, ..Spatial::default() });
            let high = tone(4000.0, 8192);
            let (mut l, mut r) = (high.clone(), high.iter().map(|x| -x).collect::<Vec<_>>());
            p.process(&mut l, &mut r);
            let flipped: Vec<f32> = l[2048..].iter().map(|x| -x).collect();
            assert!(rms(&flipped) > rms(&high[2048..]) * 0.8, "{mode:?}: high side should pass bass mono");
        }
    }

    #[test]
    fn amount_controls_effect_strength_in_every_mode() {
        // Wide: high-frequency side gain rises monotonically with amount.
        let mut wide = Vec::new();
        for amount in [0.0, 25.0, 50.0, 100.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, config(SpatialMode::Wide, amount, 0.0));
            let high: Vec<f32> = (0..8192).map(|i| if i % 2 == 0 { 0.1 } else { -0.1 }).collect();
            let mut l = high.clone();
            let mut r: Vec<f32> = high.iter().map(|x| -x).collect();
            p.process(&mut l, &mut r);
            wide.push(l[8000].abs());
        }
        assert!(wide[0] > 0.099 && wide[1] > wide[0] && wide[2] > wide[1] && wide[3] > wide[2], "wide amounts: {wide:?}");
        assert!((wide[3] - 0.22).abs() < 3e-3, "wide 100 reaches 2.2x side: {wide:?}");

        // Crossfeed: more amount means more leakage into the opposite ear.
        let mut leaks = Vec::new();
        for amount in [0.0, 25.0, 50.0, 100.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, config(SpatialMode::Crossfeed, amount, 0.0));
            let (mut l, mut r) = (vec![0.2f32; 8192], vec![0.0f32; 8192]);
            p.process(&mut l, &mut r);
            leaks.push(rms(&r[6000..]));
        }
        assert!(leaks[0] < 1e-6 && leaks[1] > leaks[0] && leaks[2] > leaks[1] && leaks[3] > leaks[2], "crossfeed leaks: {leaks:?}");

        // Room: wet tail scales with amount.
        let mut tails = Vec::new();
        for amount in [0.0, 25.0, 50.0, 100.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Room, amount, 0.0);
            cfg.space = SpatialSpace::BigHall;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 48_000];
            let mut r = vec![0.0f32; 48_000];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            tails.push(rms(&l[8000..48_000]) + rms(&r[8000..48_000]));
        }
        assert!(tails[0] < 1e-6 && tails[1] > tails[0] && tails[2] > tails[1] && tails[3] > tails[2], "room tails: {tails:?}");

        // 3D: side energy grows with amount (amount 0 leaves the side untouched).
        let mut side_levels = Vec::new();
        for amount in [0.0, 25.0, 50.0, 100.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, config(SpatialMode::ThreeD, amount, 0.0));
            let frames = 48_000 * 4;
            let mut l = vec![0.0f32; frames];
            let mut r = vec![0.0f32; frames];
            let mut seed = 0x55aa_1234u32;
            for i in 0..frames {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.28;
                l[i] = noise;
                r[i] = -noise;
            }
            p.process(&mut l, &mut r);
            let side: f32 = l[24_000..].iter().zip(&r[24_000..]).map(|(a, b)| (a - b) * (a - b)).sum();
            side_levels.push((side / frames as f32).sqrt());
        }
        assert!(side_levels[1] > side_levels[0] && side_levels[2] > side_levels[1] && side_levels[3] > side_levels[2], "3D amount should grow the side bed: {side_levels:?}");
    }

    #[test]
    fn crossfeed_delay_and_tone_change_the_leak() {
        let peak_at = |delay_ms: f32| -> usize {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Crossfeed, 100.0, 0.0);
            cfg.crossfeed_delay_ms = delay_ms;
            cfg.crossfeed_tone_hz = 700.0;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 4096];
            let mut r = vec![0.0f32; 4096];
            l[0] = 0.2;
            p.process(&mut l, &mut r);
            r.iter().enumerate().max_by(|a, b| a.1.abs().partial_cmp(&b.1.abs()).unwrap()).map(|(i, _)| i).unwrap_or(0)
        };
        let early = peak_at(0.10);
        let late = peak_at(0.80);
        assert!(late > early + 20, "longer delay should move the leak later: early {early}, late {late}");

        let leak_for_tone = |tone_hz: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Crossfeed, 100.0, 0.0);
            cfg.crossfeed_tone_hz = tone_hz;
            cfg.crossfeed_delay_ms = 0.3;
            p.configure(48_000.0, cfg);
            let mut l: Vec<f32> = (0..16_384).map(|i| 0.05 * (TAU * 1_000.0 * i as f32 / 48_000.0).sin()).collect();
            let mut r = vec![0.0f32; 16_384];
            p.process(&mut l, &mut r);
            rms(&r[8_192..])
        };
        let dark = leak_for_tone(300.0);
        let bright = leak_for_tone(2_000.0);
        assert!(bright > dark * 2.0, "higher crossfeed tone should pass more high-frequency leak: dark {dark}, bright {bright}");
    }

    #[test]
    fn wide_center_scales_the_mid_with_amount() {
        let mid_gain = |center: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Wide, 100.0, 0.0);
            cfg.wide_center = center;
            p.configure(48_000.0, cfg);
            let (mut l, mut r) = ([0.05f32; 8192], [0.05f32; 8192]);
            p.process(&mut l, &mut r);
            l[8191] / 0.05
        };
        let centered = mid_gain(100.0);
        let lifted = mid_gain(150.0);
        let tucked = mid_gain(50.0);
        assert!((centered - 1.0).abs() < 0.02, "center 100% should keep mid: {centered}");
        assert!((lifted - 1.5).abs() < 0.03, "center 150% should lift mid: {lifted}");
        assert!((tucked - 0.5).abs() < 0.03, "center 50% should lower mid: {tucked}");
    }

    fn room_tail(decay: f32, damping: f32, width: f32) -> (Vec<f32>, Vec<f32>) {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Room, 100.0, 0.0);
        cfg.space = SpatialSpace::BigHall;
        cfg.room_decay = decay;
        cfg.room_damping = damping;
        cfg.room_width = width;
        p.configure(48_000.0, cfg);
        let mut l = vec![0.0f32; 48_000];
        let mut r = vec![0.0f32; 48_000];
        l[0] = 0.5;
        p.process(&mut l, &mut r);
        (l, r)
    }

    #[test]
    fn room_decay_damping_and_width_sculpt_the_tail() {
        let energy = |decay: f32| {
            let (l, r) = room_tail(decay, 50.0, 100.0);
            l[12_000..48_000].iter().map(|x| x * x).sum::<f32>() + r[12_000..48_000].iter().map(|x| x * x).sum::<f32>()
        };
        let short = energy(50.0);
        let normal = energy(100.0);
        let long = energy(200.0);
        assert!(short < normal && normal < long, "decay should scale tail length: {short} {normal} {long}");

        let brightness = |damping: f32| {
            let (l, r) = room_tail(100.0, damping, 100.0);
            let high = |x: &[f32]| x.windows(2).skip(12_000).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum::<f32>();
            high(&l[..40_000]) + high(&r[..40_000])
        };
        let open = brightness(0.0);
        let damped = brightness(100.0);
        assert!(open > damped * 1.2, "lower damping should keep more highs in the tail: open {open}, damped {damped}");

        let width_energy = |width: f32| {
            let (l, r) = room_tail(100.0, 50.0, width);
            l[12_000..36_000].iter().zip(&r[12_000..36_000]).map(|(a, b)| ((a - b) * 0.5) * ((a - b) * 0.5)).sum::<f32>()
        };
        let narrow = width_energy(50.0);
        let wide = width_energy(150.0);
        assert!(wide > narrow * 2.0, "room width should expand the wet stereo image: narrow {narrow}, wide {wide}");
    }

    fn three_d_balance_range(sway: f32, rate_hz: f32) -> (f32, f32) {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::ThreeD, 100.0, 0.0);
        cfg.three_d_sway = sway;
        cfg.three_d_rate_hz = rate_hz;
        cfg.three_d_air = 50.0;
        p.configure(48_000.0, cfg);
        let frames = 48_000 * 7;
        let mut l = vec![0.0f32; frames];
        let mut r = vec![0.0f32; frames];
        let mut seed = 0x9e37_79b9u32;
        for i in 0..frames {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.28;
            l[i] = noise;
            r[i] = -noise;
        }
        p.process(&mut l, &mut r);
        let window = 12_000;
        let mut min_balance = 1.0f32;
        let mut max_balance = -1.0f32;
        for (cl, cr) in l[12_000..].chunks_exact(window).zip(r[12_000..].chunks_exact(window)) {
            let el = rms(cl);
            let er = rms(cr);
            let balance = (el - er) / (el + er + 1e-9);
            min_balance = min_balance.min(balance);
            max_balance = max_balance.max(balance);
        }
        (max_balance - min_balance, max_balance + min_balance)
    }

    #[test]
    fn three_d_sway_speed_and_air_sculpt_the_effect() {
        let (static_range, _) = three_d_balance_range(0.0, 0.25);
        let (sway_range, _) = three_d_balance_range(100.0, 0.25);
        assert!(static_range < 0.03, "sway 0 should hold the ambience steady: {static_range}");
        assert!(sway_range > static_range * 4.0, "sway depth should move the ambience: {static_range} vs {sway_range}");

        // Air opens the high band: with a high-frequency side signal, air 100 keeps much more content than air 0.
        let air_energy = |air: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::ThreeD, 100.0, 0.0);
            cfg.three_d_air = air;
            cfg.three_d_sway = 0.0;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 16_384];
            let mut r = vec![0.0f32; 16_384];
            for i in 0..l.len() {
                let x = if i % 2 == 0 { 0.08 } else { -0.08 };
                l[i] = x;
                r[i] = -x;
            }
            let input: f32 = l.iter().map(|x| x * x).sum();
            p.process(&mut l, &mut r);
            // Measure only the added ambient difference against the dry signal.
            let added: f32 = l.iter().zip(r.iter()).map(|(a, b)| ((a - b) * 0.5) * ((a - b) * 0.5)).sum::<f32>() - input;
            added
        };
        let warm = air_energy(0.0);
        let airy = air_energy(100.0);
        assert!(airy > warm * 1.5, "air should add high-frequency ambience: warm {warm}, airy {airy}");
    }

    #[test]
    fn amount_changes_are_smooth_not_stepwise() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Wide, 0.0, 0.0));
        let mut amp = Vec::new();
        for _ in 0..6 {
            let high: [f32; 512] = std::array::from_fn(|i| if i % 2 == 0 { 0.1 } else { -0.1 });
            let low: [f32; 512] = high.map(|x| -x);
            let (mut l, mut r) = (high, low);
            p.process(&mut l, &mut r);
            amp.push(l.iter().fold(0.0f32, |a, x| a.max(x.abs())));
            p.configure(48_000.0, config(SpatialMode::Wide, 100.0, 0.0));
        }
        assert!(amp[4] > amp[2], "amount ramps up over blocks: {amp:?}");
        assert!((amp[5] - 0.22).abs() < 0.02, "reaches target smoothly: {amp:?}");
    }

    #[test]
    fn extreme_spatial_settings_are_clamped_and_bounded() {
        let mut extreme = Spatial {
            enabled: true,
            mode: SpatialMode::ThreeD,
            amount: 999.0,
            bass_cutoff: 9_999.0,
            crossfeed_delay_ms: 9.0,
            crossfeed_tone_hz: 99_999.0,
            wide_focus_hz: 99_999.0,
            wide_center: 999.0,
            room_decay: 9_999.0,
            room_damping: 999.0,
            room_width: 999.0,
            room_diffusion: 999.0,
            three_d_rate_hz: 99.0,
            three_d_sway: 999.0,
            three_d_air: 999.0,
            three_d_elevation: 999.0,
            three_d_depth: 999.0,
            binaural_angle: 999.0,
            binaural_depth: 999.0,
            upmix_width: 999.0,
            upmix_height: 999.0,
            upmix_depth: 999.0,
            concert_width: 999.0,
            concert_height: 999.0,
            concert_depth: 999.0,
            ..Spatial::default()
        };
        extreme.sanitize();
        assert_eq!(extreme.amount, 200.0);
        assert_eq!(extreme.bass_cutoff, 800.0);
        assert_eq!(extreme.crossfeed_delay_ms, 2.0);
        assert_eq!(extreme.crossfeed_tone_hz, 6000.0);
        assert_eq!(extreme.wide_focus_hz, 2000.0);
        assert_eq!(extreme.wide_center, 200.0);
        assert_eq!(extreme.room_decay, 400.0);
        assert_eq!(extreme.room_damping, 100.0);
        assert_eq!(extreme.room_width, 200.0);
        assert_eq!(extreme.room_diffusion, 200.0);
        assert_eq!(extreme.three_d_rate_hz, 1.5);
        assert_eq!(extreme.three_d_sway, 200.0);
        assert_eq!(extreme.three_d_air, 200.0);
        assert_eq!(extreme.three_d_elevation, 200.0);
        assert_eq!(extreme.three_d_depth, 200.0);
        assert_eq!(extreme.binaural_angle, 90.0);
        assert_eq!(extreme.binaural_depth, 200.0);
        assert_eq!(extreme.upmix_width, 200.0);
        assert_eq!(extreme.upmix_height, 200.0);
        assert_eq!(extreme.upmix_depth, 200.0);
        assert_eq!(extreme.concert_width, 200.0);
        assert_eq!(extreme.concert_height, 200.0);
        assert_eq!(extreme.concert_depth, 200.0);

        // Every mode at its most extreme settings must stay finite and bounded.
        for mode in SpatialMode::ALL {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, Spatial {
                enabled: true,
                mode,
                amount: 200.0,
                bass_cutoff: 800.0,
                space: SpatialSpace::Cathedral,
                crossfeed_delay_ms: 2.0,
                crossfeed_tone_hz: 6000.0,
                wide_focus_hz: 20.0,
                wide_center: 200.0,
                room_decay: 400.0,
                room_damping: 0.0,
                room_width: 200.0,
                room_diffusion: 200.0,
                three_d_rate_hz: 1.5,
                three_d_sway: 200.0,
                three_d_air: 200.0,
                three_d_elevation: 200.0,
                three_d_depth: 200.0,
                binaural_angle: 90.0,
                binaural_depth: 200.0,
                upmix_width: 200.0,
                upmix_height: 200.0,
                upmix_depth: 200.0,
                concert_width: 200.0,
                concert_height: 200.0,
                concert_depth: 200.0,
                ..Spatial::default()
            });
            let frames = 48_000 * 2;
            let mut l = vec![0.0f32; frames];
            let mut r = vec![0.0f32; frames];
            let mut seed = 0x2468_ace1u32;
            for i in 0..frames {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                l[i] = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.6;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                r[i] = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.6;
            }
            p.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0), "{mode:?} extreme output escaped bounds");
        }
    }

    #[test]
    fn extreme_three_d_is_wilder_but_still_safe() {
        let side_at = |amount: f32, sway: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::ThreeD, amount, 0.0);
            cfg.three_d_sway = sway;
            cfg.three_d_rate_hz = 1.5;
            cfg.three_d_air = 200.0;
            p.configure(48_000.0, cfg);
            let frames = 48_000 * 4;
            let mut l = vec![0.0f32; frames];
            let mut r = vec![0.0f32; frames];
            let mut seed = 0x1357_9bdfu32;
            for i in 0..frames {
                let t = i as f32 / 48_000.0;
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.24;
                let mid = 0.08 * (TAU * 220.0 * t).sin() + 0.06 * (TAU * 330.0 * t).sin();
                l[i] = mid + side;
                r[i] = mid - side;
            }
            p.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            let side_energy: f32 = l[24_000..].iter().zip(&r[24_000..]).map(|(a, b)| (a - b) * (a - b)).sum();
            (side_energy / (frames as f32 - 24_000.0)).sqrt()
        };
        let normal = side_at(100.0, 100.0);
        let extreme = side_at(200.0, 200.0);
        assert!(extreme > normal * 1.1, "extreme 3D should widen further: {normal} vs {extreme}");
    }

    #[test]
    fn three_d_space_scales_early_reflections() {
        let onset = |space: SpatialSpace| -> usize {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::ThreeD, 100.0, 0.0);
            cfg.space = space;
            cfg.three_d_sway = 0.0;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 4096];
            let mut r = vec![0.0f32; 4096];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            (20..4096).find(|&i| l[i].abs().max(r[i].abs()) > 1e-4).unwrap_or(4096)
        };
        let studio = onset(SpatialSpace::Studio);
        let small = onset(SpatialSpace::SmallRoom);
        let cathedral = onset(SpatialSpace::Cathedral);
        assert!(studio < small && small < cathedral, "larger spaces should delay the ambient onset: {studio} {small} {cathedral}");
        assert!(cathedral > studio + 100, "space should change reflection timing clearly: {studio} vs {cathedral}");
    }

    #[test]
    fn binaural_keeps_mono_center_and_angle_widens() {
        // Amount 0 is truly dry.
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Binaural, 0.0, 0.0));
        let (mut l, mut r) = ([0.2f32; 1024], [-0.1f32; 1024]);
        let (in_l, in_r) = (l.clone(), r.clone());
        p.process(&mut l, &mut r);
        assert!(l.iter().zip(&in_l).all(|(a, b)| (a - b).abs() < 1e-5), "amount 0 should stay dry");
        assert!(r.iter().zip(&in_r).all(|(a, b)| (a - b).abs() < 1e-5), "amount 0 should stay dry");

        // A mono centre stays centred and keeps its level with neutral air and no wall echo.
        let mut cfg = config(SpatialMode::Binaural, 100.0, 0.0);
        cfg.binaural_depth = 0.0;
        cfg.three_d_air = 50.0;
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, cfg);
        let frames = 16_384;
        let tone: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 1_000.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (tone.clone(), tone.clone());
        p.process(&mut l, &mut r);
        assert!(l[8192..].iter().zip(&r[8192..]).all(|(a, b)| (a - b).abs() < 1e-5), "mono centre should stay identical in both ears");
        let ratio = rms(&l[8192..]) / rms(&tone[8192..]);
        assert!((ratio - 1.0).abs() < 0.02, "mono centre level should hold: {ratio}");

        // Larger virtual speaker angles widen the image monotonically.
        let corr_at = |angle: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Binaural, 100.0, 0.0);
            cfg.binaural_angle = angle;
            cfg.binaural_depth = 0.0;
            cfg.three_d_air = 50.0;
            p.configure(48_000.0, cfg);
            let frames = 48_000 * 2;
            let mut l = vec![0.0f32; frames];
            let mut r = vec![0.0f32; frames];
            let mut seed = 0x2468_ace1u32;
            for i in 0..frames {
                let t = i as f32 / 48_000.0;
                let mid = 0.08 * (TAU * 220.0 * t).sin() + 0.05 * (TAU * 440.0 * t).sin();
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.22;
                l[i] = mid + side;
                r[i] = mid - side;
            }
            p.process(&mut l, &mut r);
            corr(&l[24_000..], &r[24_000..])
        };
        let c15 = corr_at(15.0);
        let c30 = corr_at(30.0);
        let c60 = corr_at(60.0);
        let c90 = corr_at(90.0);
        assert!(c15 > c30 && c30 > c60 && c60 > c90, "angle should widen image monotonically: {c15} {c30} {c60} {c90}");
        assert!(c15 - c90 > 0.35, "angle range should be audible: {c15}..{c90}");
    }

    #[test]
    fn binaural_reflection_never_echoes_a_mono_centre() {
        let mut cfg = config(SpatialMode::Binaural, 100.0, 0.0);
        cfg.binaural_depth = 200.0;
        cfg.three_d_air = 50.0;
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, cfg);
        let frames = 24_000;
        let tone: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 1_000.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (tone.clone(), tone.clone());
        p.process(&mut l, &mut r);
        assert!(l[8192..].iter().zip(&r[8192..]).all(|(a, b)| (a - b).abs() < 1e-5), "mono centre should stay identical in both ears");
        let ratio = rms(&l[8192..]) / rms(&tone[8192..]);
        assert!((ratio - 1.0).abs() < 0.02, "mono centre should have no combing echo: {ratio}");
    }

    #[test]
    fn binaural_depth_and_air_shape_the_head_cue() {
        let echo = |depth: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Binaural, 100.0, 0.0);
            cfg.binaural_depth = depth;
            cfg.three_d_air = 50.0;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 1024];
            let mut r = vec![0.0f32; 1024];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            // The 7.5 ms wall echo lands around sample 360 at 48 kHz.
            rms(&l[300..450])
        };
        let dry = echo(0.0);
        let deep = echo(200.0);
        assert!(dry < 1e-4, "depth 0 should have no wall echo: {dry}");
        assert!(deep > 0.001, "depth should add an audible 7.5 ms reflection: {deep}");

        // Air brightens the binaural image; a high side tone grows with air.
        let air_energy = |air: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Binaural, 100.0,0.0);
            cfg.binaural_depth = 0.0;
            cfg.three_d_air = air;
            p.configure(48_000.0, cfg);
            let frames = 16_384;
            let mut l: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 6_000.0 * i as f32 / 48_000.0).sin()).collect();
            let mut r: Vec<f32> = l.iter().map(|x| -x).collect();
            p.process(&mut l, &mut r);
            rms(&l[8192..])
        };
        let warm = air_energy(0.0);
        let airy = air_energy(200.0);
        assert!(airy > warm * 1.8, "air should brighten the binaural path: warm {warm}, airy {airy}");
    }

    #[test]
    fn upmix_width_height_depth_and_space_are_effective() {
        let high_side = |width: f32, height: f32, depth: f32| -> (f32, f32, f32) {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Upmix, 100.0, 0.0);
            cfg.upmix_width = width;
            cfg.upmix_height = height;
            cfg.upmix_depth = depth;
            p.configure(48_000.0, cfg);
            let frames = 16_384;
            let mut l: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 4_000.0 * i as f32 / 48_000.0).sin()).collect();
            let mut r: Vec<f32> = l.iter().map(|x| -x).collect();
            p.process(&mut l, &mut r);
            let side: Vec<f32> = l[8192..].iter().zip(&r[8192..]).map(|(a, b)| (a - b) * 0.5).collect();
            let mid: Vec<f32> = l[8192..].iter().zip(&r[8192..]).map(|(a, b)| (a + b) * 0.5).collect();
            (rms(&side), rms(&mid), corr(&l[8192..], &r[8192..]))
        };

        // Width 0 makes a high-frequency antiphase signal mono; width 200 widens it.
        let (s0, _, _) = high_side(0.0, 0.0, 0.0);
        let (s100, _, _) = high_side(100.0, 0.0, 0.0);
        let (s200, _, _) = high_side(200.0, 0.0, 0.0);
        assert!(s0 < s100 * 0.04, "width 0 should collapse side: {s0} vs {s100}");
        assert!(s100 > 1e-4 && s200 > s100 * 1.5, "width should scale side: {s100} -> {s200}");

        // Height creates a decorrelated high-frequency bed from a mono high tone.
        let height_side = |height: f32| -> f32 {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Upmix, 100.0, 0.0);
            cfg.upmix_width = 100.0;
            cfg.upmix_height = height;
            cfg.upmix_depth = 0.0;
            p.configure(48_000.0, cfg);
            let frames = 48_000;
            let mut l: Vec<f32> = (0..frames).map(|i| 0.08 * (TAU * 4_000.0 * i as f32 / 48_000.0).sin()).collect();
            let mut r = l.clone();
            p.process(&mut l, &mut r);
            let side: Vec<f32> = l[24_000..].iter().zip(&r[24_000..]).map(|(a, b)| (a - b) * 0.5).collect();
            rms(&side)
        };
        let flat = height_side(0.0);
        let tall = height_side(200.0);
        assert!(flat < 1e-4, "height 0 should not invent ambience: {flat}");
        assert!(tall > 0.01, "height should create audible ambience from mono highs: {tall}");

        // Depth adds space-scaled reflections after the direct sound.
        let reflection = |depth: f32, space: SpatialSpace| -> (Vec<f32>, usize) {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Upmix, 100.0, 0.0);
            cfg.upmix_width = 100.0;
            cfg.upmix_height = 0.0;
            cfg.upmix_depth = depth;
            cfg.space = space;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 8192];
            let mut r = vec![0.0f32; 8192];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            let first = r.iter().position(|&x| x.abs() > 1e-4).unwrap_or(0);
            (r, first)
        };
        let (no_refl, _) = reflection(0.0, SpatialSpace::SmallRoom);
        let (small, first_small) = reflection(100.0, SpatialSpace::SmallRoom);
        let (_, first_cathedral) = reflection(100.0, SpatialSpace::Cathedral);
        assert!(rms(&no_refl[100..]) < 1e-4, "depth 0 should have no reflection tail");
        assert!(rms(&small[100..]) > 5e-4, "depth 100 should add subtle reflections");
        assert!(first_small > 100 && first_small < first_cathedral, "larger spaces should reflect later: {first_small} vs {first_cathedral}");
    }
    #[test]
    fn three_d_elevation_and_depth_shape_the_stage() {
        let render = |cfg: Spatial, left: &[f32], right: &[f32]| -> (Vec<f32>, Vec<f32>) {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, cfg);
            let (mut l, mut r) = (left.to_vec(), right.to_vec());
            p.process(&mut l, &mut r);
            (l, r)
        };
        let frames = 48_000;
        let left: Vec<f32> = (0..frames).map(|i| 0.08 * (TAU * 4_000.0 * i as f32 / 48_000.0).sin()).collect();
        let right: Vec<f32> = left.iter().map(|x| -x).collect();
        let mut base = config(SpatialMode::ThreeD, 100.0, 0.0);
        base.three_d_sway = 0.0;
        base.three_d_air = 100.0;

        let elevation_level = |elevation: f32| -> f32 {
            let mut cfg = base;
            cfg.three_d_elevation = elevation;
            let (l, r) = render(cfg, &left, &right);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            rms(&l[24_000..])
        };
        let flat = elevation_level(0.0);
        let neutral = elevation_level(100.0);
        let lifted = elevation_level(200.0);
        assert!(neutral > flat * 1.05 && lifted > neutral * 1.05, "elevation should lift the high side stage: {flat} {neutral} {lifted}");

        base.three_d_elevation = 100.0;
        let depth_level = |depth: f32| -> f32 {
            let mut cfg = base;
            cfg.three_d_depth = depth;
            let (l, r) = render(cfg, &left, &right);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            rms(&l[24_000..])
        };
        let tight = depth_level(0.0);
        let normal = depth_level(100.0);
        let deep = depth_level(200.0);
        assert!(normal > tight * 1.4 && deep > normal * 1.2, "3D depth should scale the ambience and reflections: {tight} {normal} {deep}");
    }

    #[test]
    fn room_diffusion_changes_the_tail_texture() {
        let response = |diffusion: f32| -> (Vec<f32>, Vec<f32>) {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Room, 100.0, 0.0);
            cfg.space = SpatialSpace::BigHall;
            cfg.room_diffusion = diffusion;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 48_000];
            let mut r = vec![0.0f32; 48_000];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            (l, r)
        };
        let (dry_l, dry_r) = response(0.0);
        let base: f32 = dry_l[..12_000].iter().chain(&dry_r[..12_000]).map(|x| x.abs()).sum();
        for diffusion in [100.0, 200.0] {
            let (l, r) = response(diffusion);
            let difference: f32 = l[..12_000]
                .iter()
                .zip(&dry_l[..12_000])
                .chain(r[..12_000].iter().zip(&dry_r[..12_000]))
                .map(|(a, b)| (a - b).abs())
                .sum();
            assert!(difference > base * 2.0, "diffusion {diffusion} should change the room response audibly: {difference} vs {base}");
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
        }
    }

    #[test]
    fn concert_width_height_and_depth_sculpt_an_immersive_stage() {
        let render = |cfg: Spatial, left: &[f32], right: &[f32]| -> (Vec<f32>, Vec<f32>) {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, cfg);
            let (mut l, mut r) = (left.to_vec(), right.to_vec());
            p.process(&mut l, &mut r);
            (l, r)
        };
        let frames = 48_000;

        // Width opens a music-like stereo mix from narrow to deeply wide.
        let mut music_l = vec![0.0f32; frames];
        let mut music_r = vec![0.0f32; frames];
        let mut seed = 0x55aa_1234u32;
        for i in 0..frames {
            let t = i as f32 / 48_000.0;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.26;
            let mid = 0.08 * (TAU * 220.0 * t).sin() + 0.05 * (TAU * 440.0 * t).sin();
            music_l[i] = mid + side;
            music_r[i] = mid - side;
        }
        let width_corr = |width: f32| -> f32 {
            let mut cfg = config(SpatialMode::Concert, 100.0, 0.0);
            cfg.concert_width = width;
            let (l, r) = render(cfg, &music_l, &music_r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
            corr(&l[24_000..], &r[24_000..])
        };
        let narrow = width_corr(0.0);
        let stage = width_corr(100.0);
        let wide = width_corr(200.0);
        assert!(narrow > stage && stage > wide, "Concert width should open the stage monotonically: {narrow} {stage} {wide}");
        assert!(narrow - wide > 0.6, "Concert width range should be clearly audible: {narrow}..{wide}");

        // Height lifts the highs into a decorrelated air layer on a grounded mono signal.
        let mut mono = vec![0.0f32; frames];
        let mut seed = 0x1234_5678u32;
        for sample in &mut mono {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *sample = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.16;
        }
        let height_side = |height: f32| -> f32 {
            let mut cfg = config(SpatialMode::Concert, 100.0, 0.0);
            cfg.concert_height = height;
            cfg.concert_depth = 0.0;
            cfg.room_decay = 40.0;
            let (l, r) = render(cfg, &mono, &mono);
            let side: Vec<f32> = l[24_000..].iter().zip(&r[24_000..]).map(|(a, b)| (a - b) * 0.5).collect();
            rms(&side)
        };
        let grounded = height_side(0.0);
        let lifted = height_side(120.0);
        let airy = height_side(200.0);
        assert!(lifted > grounded && airy > lifted, "Concert height should add a growing air layer: {grounded} {lifted} {airy}");

        // Depth grows the early/lateral reflection energy around an impulse.
        let depth_energy = |depth: f32| -> f32 {
            let mut cfg = config(SpatialMode::Concert, 100.0, 0.0);
            cfg.concert_height = 0.0;
            cfg.concert_depth = depth;
            let mut l = vec![0.0f32; 8_192];
            let r = vec![0.0f32; 8_192];
            l[0] = 0.5;
            let (l, r) = render(cfg, &l, &r);
            l[200..4_000].iter().chain(&r[200..4_000]).map(|x| x * x).sum()
        };
        let tight = depth_energy(0.0);
        let present = depth_energy(120.0);
        let deep = depth_energy(200.0);
        assert!(present > tight * 1.5 && deep > present * 1.5, "Concert depth should grow reflections: {tight} {present} {deep}");
    }

    #[test]
    fn concert_decay_damping_and_space_shape_the_venue() {
        let impulse = |space: SpatialSpace, decay: f32, damping: f32| -> (Vec<f32>, Vec<f32>) {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Concert, 100.0, 0.0);
            cfg.space = space;
            cfg.room_decay = decay;
            cfg.room_damping = damping;
            p.configure(48_000.0, cfg);
            let mut l = vec![0.0f32; 96_000];
            let mut r = vec![0.0f32; 96_000];
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            (l, r)
        };
        let tail_energy = |space: SpatialSpace, decay: f32, damping: f32| -> f32 {
            let (l, r) = impulse(space, decay, damping);
            l[24_000..72_000].iter().map(|x| x * x).sum::<f32>() + r[24_000..72_000].iter().map(|x| x * x).sum::<f32>()
        };
        let studio = tail_energy(SpatialSpace::Studio, 100.0, 50.0);
        let small = tail_energy(SpatialSpace::SmallRoom, 100.0, 50.0);
        let hall = tail_energy(SpatialSpace::BigHall, 100.0, 50.0);
        let cathedral = tail_energy(SpatialSpace::Cathedral, 100.0, 50.0);
        assert!(studio < small && small < hall && hall < cathedral, "Concert spaces should grow the venue: {studio} {small} {hall} {cathedral}");
        let short = tail_energy(SpatialSpace::BigHall, 40.0, 50.0);
        let long = tail_energy(SpatialSpace::BigHall, 250.0, 50.0);
        assert!(long > short * 2.0, "Concert decay should lengthen the hall: {short} vs {long}");
        let (open_l, open_r) = impulse(SpatialSpace::BigHall, 100.0, 0.0);
        let (dark_l, dark_r) = impulse(SpatialSpace::BigHall, 100.0, 100.0);
        let high = |l: &[f32], r: &[f32]| -> f32 {
            l[..40_000].windows(2).skip(12_000).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum::<f32>()
                + r[..40_000].windows(2).skip(12_000).map(|w| (w[1] - w[0]) * (w[1] - w[0])).sum::<f32>()
        };
        let open = high(&open_l, &open_r);
        let damped = high(&dark_l, &dark_r);
        assert!(open > damped * 1.15, "damping should darken the venue tail: {open} vs {damped}");
    }

    #[test]
    fn spatial_modes_keep_broadband_highs_clear() {
        let rate = 48_000.0f32;
        let n = 48_000 * 3;
        let highpass = |samples: &[f32], hz: f32| -> Vec<f32> {
            let alpha = 1.0 - (-TAU * hz / rate).exp();
            let mut lp = 0.0;
            samples
                .iter()
                .map(|&value| {
                    lp += alpha * (value - lp);
                    value - lp
                })
                .collect()
        };
        let mut left = vec![0.0f32; n];
        let mut right = vec![0.0f32; n];
        let mut seed = 0x1234_5678u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.2
        };
        for i in 0..n {
            let t = i as f32 / rate;
            let side = next();
            let mid = 0.07 * (TAU * 220.0 * t).sin() + 0.05 * (TAU * 440.0 * t).sin() + next() * 0.3;
            left[i] = mid + side;
            right[i] = mid - side;
        }
        let window = 24_000..n;
        let input_high = rms(&highpass(&left[window.clone()], 4_000.0)) + rms(&highpass(&right[window.clone()], 4_000.0));
        let input_mid: Vec<f32> = left[window.clone()].iter().zip(&right[window.clone()]).map(|(a, b)| (a + b) * 0.5).collect();
        for mode in SpatialMode::ALL.into_iter().filter(|mode| !matches!(mode, SpatialMode::EightD | SpatialMode::Quad)) {
            let mut p = SpatialProcessor::new(rate);
            let mut cfg = config(mode, 85.0, 0.0);
            cfg.space = SpatialSpace::BigHall;
            p.configure(rate, cfg);
            let (mut l, mut r) = (left.clone(), right.clone());
            p.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0), "{mode:?} left the safe range");
            let high = rms(&highpass(&l[window.clone()], 4_000.0)) + rms(&highpass(&r[window.clone()], 4_000.0));
            let high_db = 20.0 * (high / input_high).log10();
            assert!(high_db > -1.5, "{mode:?} dulled the highs by {high_db:.1} dB");
            let output_mid: Vec<f32> = l[window.clone()].iter().zip(&r[window.clone()]).map(|(a, b)| (a + b) * 0.5).collect();
            let mid_db = 20.0 * (rms(&output_mid) / rms(&input_mid)).log10();
            assert!(mid_db > -1.5, "{mode:?} hollowed the centre by {mid_db:.1} dB");
        }
    }

    #[test]
    fn crossfeed_and_upmix_keep_the_centre_flat() {
        // Crossfeed leaves a mono centre exactly flat at every frequency.
        for hz in [500.0f32, 3_000.0, 8_000.0, 12_000.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Crossfeed, 100.0, 0.0);
            cfg.space = SpatialSpace::BigHall;
            p.configure(48_000.0, cfg);
            let n = 48_000;
            let tone: Vec<f32> = (0..n).map(|i| 0.05 * (TAU * hz * i as f32 / 48_000.0).sin()).collect();
            let (mut l, mut r) = (tone.clone(), tone.clone());
            p.process(&mut l, &mut r);
            let input = rms(&tone[n / 2..]);
            assert!((rms(&l[n / 2..]) / input - 1.0).abs() < 0.01, "crossfeed centre changed at {hz} Hz");
            assert!(l[n / 2..].iter().zip(&r[n / 2..]).all(|(a, b)| (a - b).abs() < 1e-4), "crossfeed should not create side from mono at {hz} Hz");
        }

        // Upmix adds height and depth as opposite-polarity side content, leaving the mono
        // centre's full-range response flat.
        for hz in [500.0f32, 3_000.0, 8_000.0, 12_000.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Upmix, 100.0, 0.0);
            cfg.upmix_width = 100.0;
            cfg.upmix_height = 200.0;
            cfg.upmix_depth = 200.0;
            cfg.space = SpatialSpace::BigHall;
            p.configure(48_000.0, cfg);
            let n = 48_000;
            let tone: Vec<f32> = (0..n).map(|i| 0.05 * (TAU * hz * i as f32 / 48_000.0).sin()).collect();
            let (mut l, mut r) = (tone.clone(), tone.clone());
            p.process(&mut l, &mut r);
            let input = rms(&tone[n / 2..]);
            let mid: Vec<f32> = l[n / 2..].iter().zip(&r[n / 2..]).map(|(a, b)| (a + b) * 0.5).collect();
            let ratio = rms(&mid) / input;
            assert!((ratio - 1.0).abs() < 0.02, "upmix centre changed at {hz} Hz: {ratio}");
            let side = rms(&l[n / 2..].iter().zip(&r[n / 2..]).map(|(a, b)| (a - b) * 0.5).collect::<Vec<_>>());
            assert!(side > input * 0.05, "upmix should still add height/depth around the centre at {hz} Hz: {side}");
        }
    }

    #[test]
    fn eight_d_orbit_moves_the_image_and_reports_its_position() {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::EightD, 100.0, 0.0);
        cfg.eight_d_rate_hz = 1.5;
        cfg.eight_d_depth = 100.0;
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        assert!(p.orbit().is_some(), "8D should expose its orbit");
        let frames = 48_000;
        let mut l: Vec<f32> = (0..frames).map(|i| 0.12 * (TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let mut r = l.clone();
        let mut rights = 0.0f32;
        let mut lefts = 0.0f32;
        let mut checked = 0;
        for offset in (0..frames).step_by(1_024) {
            let end = (offset + 1_024).min(frames);
            let (mut bl, mut br) = (l[offset..end].to_vec(), r[offset..end].to_vec());
            p.process(&mut bl, &mut br);
            l[offset..end].copy_from_slice(&bl);
            r[offset..end].copy_from_slice(&br);
            let (x, z) = p.orbit().unwrap();
            assert!(x.is_finite() && z.is_finite() && x.abs() <= 1.0 && z.abs() <= 1.0);
            if x.abs() > 0.6 {
                let el: f32 = bl.iter().map(|v| v * v).sum();
                let er: f32 = br.iter().map(|v| v * v).sum();
                if x > 0.0 {
                    rights += er - el;
                } else {
                    lefts += el - er;
                }
                checked += 1;
            }
        }
        assert!(checked > 10, "orbit should visit both sides: {checked}");
        assert!(rights > 0.0 && lefts > 0.0, "pan should favour the side of the orbit: right {rights}, left {lefts}");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn eight_d_keeps_bass_centered_and_mono_highs_clear() {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::EightD, 100.0, 0.0);
        cfg.eight_d_rate_hz = 1.5;
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        let frames = 48_000;
        let bass: Vec<f32> = (0..frames).map(|i| 0.2 * (TAU * 40.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (bass.clone(), bass.clone());
        p.process(&mut l, &mut r);
        let side: Vec<f32> = l[8_000..].iter().zip(&r[8_000..]).map(|(a, b)| (a - b) * 0.5).collect();
        assert!(rms(&side) < rms(&bass[8_000..]) * 0.03, "8D must keep bass anchored: {}", rms(&side));
        assert!(corr(&l[8_000..], &r[8_000..]) > 0.995);

        // A mono high-frequency centre keeps its energy across the orbit; only stereo side
        // content narrows as the image swings to one side.
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::EightD, 85.0, 0.0);
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        let high: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 6_000.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (high.clone(), high.clone());
        p.process(&mut l, &mut r);
        let energy = |s: &[f32]| s.iter().map(|v| v * v).sum::<f32>();
        let ratio = (energy(&l[8_000..]) + energy(&r[8_000..])) / (2.0 * energy(&high[8_000..]));
        let db = 10.0 * ratio.log10();
        assert!(db > -0.6, "8D dulled a mono high tone by {db:.2} dB: {ratio}");
    }

    #[test]
    fn eight_d_patterns_are_bounded_and_zero_amount_stays_transparent() {
        for pattern in OrbitPattern::ALL {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::EightD, 200.0, 0.0);
            cfg.orbit_pattern = pattern;
            cfg.eight_d_rate_hz = 1.5;
            cfg.eight_d_depth = 200.0;
            cfg.eight_d_room = 100.0;
            p.configure(48_000.0, cfg);
            let frames = 24_000;
            let mut l: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 500.0 * i as f32 / 48_000.0).sin() + 0.05 * (TAU * 1_500.0 * i as f32 / 48_000.0).sin()).collect();
            let mut r: Vec<f32> = (0..frames).map(|i| 0.1 * (TAU * 700.0 * i as f32 / 48_000.0).sin()).collect();
            p.process(&mut l, &mut r);
            assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0), "{pattern:?} left the safe range");
            assert!(p.orbit().is_some());
        }

        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::EightD, 0.0, 0.0);
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        let frames = 8_192;
        let mut l: Vec<f32> = (0..frames).map(|i| 0.2 * (TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let mut r: Vec<f32> = (0..frames).map(|i| 0.17 * (TAU * 660.0 * i as f32 / 48_000.0).cos()).collect();
        let (input_l, input_r) = (rms(&l), rms(&r));
        p.process(&mut l, &mut r);
        let ratio = (rms(&l) + rms(&r)) / (input_l + input_r);
        assert!((ratio - 1.0).abs() < 0.05, "8D at amount 0 should stay transparent: {ratio}");
        let (x, z) = p.orbit().unwrap();
        assert!(x.abs() < 1e-3 && z.abs() < 1e-3, "zero amount should rest at centre: {x}, {z}");
    }

    #[test]
    fn eight_d_loudness_stays_steady_while_orbiting() {
        let rate = 48_000.0f32;
        let frames = 48_000 * 4;
        let mut music_l = vec![0.0f32; frames];
        let mut music_r = vec![0.0f32; frames];
        let mut seed = 0x2468_ace1u32;
        for i in 0..frames {
            let t = i as f32 / rate;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.22;
            let mid = 0.10 * (TAU * 220.0 * t).sin() + 0.07 * (TAU * 440.0 * t).sin() + 0.03 * (TAU * 1_760.0 * t).sin();
            music_l[i] = mid + side;
            music_r[i] = mid - side;
        }
        let input = rms(&music_l[12_000..]) + rms(&music_r[12_000..]);
        for (amount, room) in [(100.0, 0.0), (150.0, 0.55), (200.0, 1.0)] {
            let mut p = SpatialProcessor::new(rate);
            let mut cfg = config(SpatialMode::EightD, amount, 0.0);
            cfg.eight_d_rate_hz = 0.5;
            cfg.eight_d_room = room;
            p.configure(rate, cfg);
            let (mut l, mut r) = (music_l.clone(), music_r.clone());
            p.process(&mut l, &mut r);
            let out = rms(&l[12_000..]) + rms(&r[12_000..]);
            let db = 20.0 * (out / input).log10();
            println!("amount {amount} room {room}: {db:.2} dB");
            assert!(db > -1.0 && db < 1.0, "8D level moved by {db:.2} dB at amount {amount} room {room}");
        }
    }
    #[test]
    fn quad_orbit_has_four_descending_points_that_turn_around() {
        assert_eq!(SpatialMode::from_key("quad"), Some(SpatialMode::Quad));
        assert_eq!(SpatialMode::from_u8(SpatialMode::Quad.as_u8()), SpatialMode::Quad);
        for pair in QUAD_POINT_GAINS.windows(2) {
            assert!(pair[0] > pair[1] * 1.3, "each quad point should be quieter than the one before: {QUAD_POINT_GAINS:?}");
        }

        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Quad, 100.0, 0.0);
        cfg.eight_d_rate_hz = 1.5;
        cfg.eight_d_depth = 100.0;
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        assert!(p.orbit().is_some(), "Quad should expose its orbit");
        let frames = 48_000;
        let mut l: Vec<f32> = (0..frames).map(|i| 0.12 * (TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let mut r = l.clone();
        let mut rights = 0.0f32;
        let mut lefts = 0.0f32;
        let mut checked = 0;
        for offset in (0..frames).step_by(1_024) {
            let end = (offset + 1_024).min(frames);
            let (mut bl, mut br) = (l[offset..end].to_vec(), r[offset..end].to_vec());
            p.process(&mut bl, &mut br);
            l[offset..end].copy_from_slice(&bl);
            r[offset..end].copy_from_slice(&br);
            let (x, z) = p.orbit().unwrap();
            assert!(x.is_finite() && z.is_finite() && x.abs() <= 1.0 && z.abs() <= 1.0);
            if x.abs() > 0.6 {
                let el: f32 = bl.iter().map(|v| v * v).sum();
                let er: f32 = br.iter().map(|v| v * v).sum();
                if x > 0.0 {
                    rights += er - el;
                } else {
                    lefts += el - er;
                }
                checked += 1;
            }
        }
        assert!(checked > 10, "quad orbit should visit both sides: {checked}");
        assert!(rights > 0.0 && lefts > 0.0, "quad pan should favour both sides: right {rights}, left {lefts}");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn quad_is_transparent_at_zero_and_keeps_bass_center_dry() {
        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Quad, 0.0, 0.0);
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        let frames = 8_192;
        let mut l: Vec<f32> = (0..frames).map(|i| 0.2 * (TAU * 440.0 * i as f32 / 48_000.0).sin()).collect();
        let mut r: Vec<f32> = (0..frames).map(|i| 0.17 * (TAU * 660.0 * i as f32 / 48_000.0).cos()).collect();
        let (input_l, input_r) = (rms(&l), rms(&r));
        p.process(&mut l, &mut r);
        let ratio = (rms(&l) + rms(&r)) / (input_l + input_r);
        assert!((ratio - 1.0).abs() < 0.05, "Quad at amount 0 should stay transparent: {ratio}");

        let mut p = SpatialProcessor::new(48_000.0);
        let mut cfg = config(SpatialMode::Quad, 100.0, 0.0);
        cfg.eight_d_room = 0.0;
        p.configure(48_000.0, cfg);
        let bass: Vec<f32> = (0..48_000).map(|i| 0.2 * (TAU * 40.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (bass.clone(), bass.clone());
        p.process(&mut l, &mut r);
        let side: Vec<f32> = l[8_000..].iter().zip(&r[8_000..]).map(|(a, b)| (a - b) * 0.5).collect();
        assert!(rms(&side) < rms(&bass[8_000..]) * 0.03, "Quad must keep bass anchored: {}", rms(&side));
        assert!(corr(&l[8_000..], &r[8_000..]) > 0.995);
    }

    #[test]
    fn quad_loudness_stays_steady_while_turning() {
        let rate = 48_000.0f32;
        let frames = 48_000 * 4;
        let mut music_l = vec![0.0f32; frames];
        let mut music_r = vec![0.0f32; frames];
        let mut seed = 0x2468_ace1u32;
        for i in 0..frames {
            let t = i as f32 / rate;
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let side = ((seed >> 8) as f32 / 16_777_216.0 - 0.5) * 0.22;
            let mid = 0.10 * (TAU * 220.0 * t).sin() + 0.07 * (TAU * 440.0 * t).sin() + 0.03 * (TAU * 1_760.0 * t).sin();
            music_l[i] = mid + side;
            music_r[i] = mid - side;
        }
        let input = rms(&music_l[12_000..]) + rms(&music_r[12_000..]);
        for (amount, room) in [(100.0, 0.0), (150.0, 0.55), (200.0, 1.0)] {
            let mut p = SpatialProcessor::new(rate);
            let mut cfg = config(SpatialMode::Quad, amount, 0.0);
            cfg.eight_d_rate_hz = 0.5;
            cfg.eight_d_room = room;
            p.configure(rate, cfg);
            let (mut l, mut r) = (music_l.clone(), music_r.clone());
            p.process(&mut l, &mut r);
            let out = rms(&l[12_000..]) + rms(&r[12_000..]);
            let db = 20.0 * (out / input).log10();
            println!("quad amount {amount} room {room}: {db:.2} dB");
            assert!(db > -1.5 && db < 1.5, "Quad level moved by {db:.2} dB at amount {amount} room {room}");
        }
    }
}
