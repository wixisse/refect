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
}

impl SpatialMode {
    pub const ALL: [SpatialMode; 4] = [SpatialMode::Crossfeed, SpatialMode::Wide, SpatialMode::Room, SpatialMode::ThreeD];

    pub fn key(self) -> &'static str {
        match self {
            SpatialMode::Crossfeed => "crossfeed",
            SpatialMode::Wide => "wide",
            SpatialMode::Room => "room",
            SpatialMode::ThreeD => "3d",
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
    /// Intensity in percent: wide uses 0..100 for up to +90% width; crossfeed and room use it as depth.
    pub amount: f32,
    /// Side high-pass cutoff in Hz; 0 turns bass mono off.
    pub bass_cutoff: f32,
    /// Room size used by the Room mode.
    pub space: SpatialSpace,
}

impl Default for Spatial {
    fn default() -> Spatial {
        Spatial { enabled: false, mode: SpatialMode::Wide, amount: 60.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom }
    }
}

impl Spatial {
    pub fn sanitize(&mut self) {
        if !self.amount.is_finite() {
            self.amount = 60.0;
        }
        self.amount = self.amount.clamp(0.0, 100.0);
        if !self.bass_cutoff.is_finite() {
            self.bass_cutoff = 0.0;
        }
        self.bass_cutoff = if self.bass_cutoff <= 0.0 { 0.0 } else { self.bass_cutoff.clamp(20.0, 400.0) };
    }
}

const CROSSFEED_DELAY_S: f32 = 0.0003;
const CROSSFEED_LOWPASS_HZ: f32 = 700.0;
const ROOM_LINES: usize = 8;
const EARLY_TAPS: usize = 4;
const EARLY_CROSS: f32 = 0.45;
const INV_SQRT_8: f32 = 0.353_553_4;
const ROOM_DRY_ATTENUATION: f32 = 0.22;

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
            rt60: 0.34,
            damping_hz: 7200.0,
            low_cut_hz: 110.0,
            input_lp_hz: 7000.0,
            input_hp_hz: 120.0,
            mod_scale: 0.35,
            early_delays_ms: [4.5, 8.2, 12.5, 17.8],
            early_gain: 0.20,
            wet_scale: 2.2,
        },
        SpatialSpace::SmallRoom => RoomConfig {
            delay_scale: 0.58,
            allpass_scale: 0.70,
            diffusion: 0.62,
            rt60: 0.64,
            damping_hz: 5600.0,
            low_cut_hz: 90.0,
            input_lp_hz: 5800.0,
            input_hp_hz: 95.0,
            mod_scale: 0.55,
            early_delays_ms: [8.5, 15.0, 23.5, 35.0],
            early_gain: 0.22,
            wet_scale: 2.5,
        },
        SpatialSpace::BigHall => RoomConfig {
            delay_scale: 1.0,
            allpass_scale: 0.95,
            diffusion: 0.68,
            rt60: 1.45,
            damping_hz: 4200.0,
            low_cut_hz: 80.0,
            input_lp_hz: 4700.0,
            input_hp_hz: 80.0,
            mod_scale: 0.9,
            early_delays_ms: [19.0, 34.0, 53.0, 79.0],
            early_gain: 0.20,
            wet_scale: 2.9,
        },
        SpatialSpace::Cathedral => RoomConfig {
            delay_scale: 1.5,
            allpass_scale: 1.25,
            diffusion: 0.70,
            rt60: 2.9,
            damping_hz: 3300.0,
            low_cut_hz: 65.0,
            input_lp_hz: 3600.0,
            input_hp_hz: 70.0,
            mod_scale: 1.25,
            early_delays_ms: [37.0, 61.0, 94.0, 137.0],
            early_gain: 0.16,
            wet_scale: 3.2,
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
    lowcut_alpha: f32,
    input_lp_alpha: f32,
    input_hp_alpha: f32,
    damp_lp: [f32; ROOM_LINES],
    damp_hp: [f32; ROOM_LINES],
    input_lp: [f32; 2],
    input_hp: [f32; 2],
    mod_phase: [f32; ROOM_LINES],
    mod_inc: [f32; ROOM_LINES],
    mod_depth: [f32; ROOM_LINES],
    wet_scale: f32,
}

impl RoomReverb {
    fn new(rate: f32, space: SpatialSpace) -> RoomReverb {
        let cfg = room_config(space);
        let delays: [f32; ROOM_LINES] = std::array::from_fn(|i| (DIFFUSION_SCALE * FDN_SEEDS[i] * cfg.delay_scale * rate).round().max(2.0));
        let lines = std::array::from_fn(|i| DelayLine::new((delays[i] + 8.0) as usize));
        let feedback = std::array::from_fn(|i| {
            let seconds = delays[i] / rate;
            (10f32.powf(-3.0 * seconds / cfg.rt60)).clamp(0.0, 0.985)
        });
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
        RoomReverb {
            early_l,
            early_r,
            early_delays,
            early_cross,
            early_gain: cfg.early_gain,
            diffuse_l,
            diffuse_r,
            lines,
            delays,
            feedback,
            damping_alpha: one_pole_alpha(cfg.damping_hz, rate),
            lowcut_alpha: one_pole_alpha(cfg.low_cut_hz, rate),
            input_lp_alpha: one_pole_alpha(cfg.input_lp_hz, rate),
            input_hp_alpha: one_pole_alpha(cfg.input_hp_hz, rate),
            damp_lp: [0.0; ROOM_LINES],
            damp_hp: [0.0; ROOM_LINES],
            input_lp: [0.0; 2],
            input_hp: [0.0; 2],
            mod_phase: [0.0; ROOM_LINES],
            mod_inc,
            mod_depth,
            wet_scale: cfg.wet_scale,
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
            self.early_l.push(xl);
            self.early_r.push(xr);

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
            *left = soft_clip(dry * xl + wet_l);
            *right = soft_clip(dry * xr + wet_r);
        }
    }
}

const THREE_D_RATE_HZ: f32 = 0.11;
const THREED_VOICE_GAIN: f32 = 0.80;
const THREED_SWAY: f32 = 0.85;
const THREED_DIFFUSER_A_MS: [f32; 4] = [3.1, 5.3, 8.9, 12.7];
const THREED_DIFFUSER_B_MS: [f32; 4] = [3.7, 6.1, 9.7, 14.3];
const THREED_PRE_A_MS: f32 = 2.3;
const THREED_PRE_B_MS: f32 = 3.1;

/// 3D effect: a decorrelated diffuse side bed with slow opposite level sway between the ears,
/// while the centre stays solid. The all-pass chains keep the bed out of phase with the dry side.
struct ThreeDStage {
    pre_a: DelayLine,
    pre_b: DelayLine,
    pre_a_frames: f32,
    pre_b_frames: f32,
    diffuse_a: [Allpass; 4],
    diffuse_b: [Allpass; 4],
    phase: f32,
    orbit_inc: f32,
    amb_lp: f32,
    amb_hp: f32,
    lp_alpha: f32,
    hp_alpha: f32,
}

impl ThreeDStage {
    fn new(rate: f32) -> ThreeDStage {
        let frames = |ms: f32| ((ms * rate / 1000.0).round() as usize).max(1);
        ThreeDStage {
            pre_a: DelayLine::new(frames(THREED_PRE_A_MS) + 4),
            pre_b: DelayLine::new(frames(THREED_PRE_B_MS) + 4),
            pre_a_frames: frames(THREED_PRE_A_MS) as f32,
            pre_b_frames: frames(THREED_PRE_B_MS) as f32,
            diffuse_a: std::array::from_fn(|i| Allpass::new(frames(THREED_DIFFUSER_A_MS[i]), 0.60)),
            diffuse_b: std::array::from_fn(|i| Allpass::new(frames(THREED_DIFFUSER_B_MS[i]), 0.60)),
            phase: 0.0,
            orbit_inc: TAU * THREE_D_RATE_HZ / rate,
            amb_lp: 0.0,
            amb_hp: 0.0,
            lp_alpha: one_pole_alpha(9_000.0, rate),
            hp_alpha: one_pole_alpha(160.0, rate),
        }
    }

    fn clear(&mut self) {
        self.pre_a.clear();
        self.pre_b.clear();
        for ap in &mut self.diffuse_a {
            ap.clear();
        }
        for ap in &mut self.diffuse_b {
            ap.clear();
        }
        self.phase = 0.0;
        self.amb_lp = 0.0;
        self.amb_hp = 0.0;
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], amount: f32) {
        let mix = amount.clamp(0.0, 1.0);
        let voice_gain = THREED_VOICE_GAIN * mix;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;
            let side = (xl - xr) * 0.5;

            // Diffuse the side signal and roll off lows so bass never smears. Mono stays untouched.
            self.amb_lp += self.lp_alpha * (side - self.amb_lp);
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
            let sway = self.phase.sin();
            let amb_l = a * voice_gain * (1.0 + THREED_SWAY * sway);
            let amb_r = b * voice_gain * (1.0 - THREED_SWAY * sway);

            // Keep the dry stereo intact; the decorrelated bed adds envelopment and sway on top.
            *left = soft_clip(xl + amb_l);
            *right = soft_clip(xr + amb_r);

            self.phase += self.orbit_inc;
            if self.phase >= TAU {
                self.phase -= TAU;
            }
        }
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
    crossfeed_delay_frames: f32,
    crossfeed_delay: [DelayLine; 2],
    room: RoomReverb,
    three_d: ThreeDStage,
}

impl SpatialProcessor {
    pub fn new(rate: f32) -> SpatialProcessor {
        let rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        let default = Spatial::default();
        let delay_frames = CROSSFEED_DELAY_S * rate;
        SpatialProcessor {
            rate,
            config: default,
            amount_smooth: 0.0,
            bass_coeff: Some(Biquad::new(BandKind::HighPass, default.bass_cutoff, 0.0, FRAC_1_SQRT_2, rate)),
            bass_z: [0.0; 2],
            crossfeed_lp: [0.0; 2],
            crossfeed_alpha: one_pole_alpha(CROSSFEED_LOWPASS_HZ, rate),
            crossfeed_delay_frames: delay_frames,
            crossfeed_delay: [DelayLine::new(delay_frames.ceil() as usize + 2), DelayLine::new(delay_frames.ceil() as usize + 2)],
            room: RoomReverb::new(rate, default.space),
            three_d: ThreeDStage::new(rate),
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
        self.room.clear();
        self.three_d.clear();
    }

    pub fn configure(&mut self, rate: f32, mut config: Spatial) {
        config.sanitize();
        if (self.rate - rate).abs() > 0.5 {
            *self = SpatialProcessor::new(rate);
        }
        let restart = self.config.enabled != config.enabled
            || (config.enabled && self.config.mode != config.mode)
            || self.config.space != config.space;
        let bass_changed = (self.config.bass_cutoff - config.bass_cutoff).abs() > 1e-4;
        let space_changed = self.config.space != config.space;
        let was_enabled = self.config.enabled;
        self.config = config;
        if space_changed {
            self.room = RoomReverb::new(self.rate, config.space);
        }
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
        let target = (self.config.amount / 100.0).clamp(0.0, 1.0);
        let blend = 1.0 - (-(n as f32) / (0.02 * self.rate)).exp();
        self.amount_smooth += (target - self.amount_smooth) * blend;
        if (target - self.amount_smooth).abs() < 1e-4 {
            self.amount_smooth = target;
        }
        let amount = self.amount_smooth;
        match self.config.mode {
            SpatialMode::Wide => {
                // 0..100% maps to 1.0..1.9x side gain; the mid (mono sum) is untouched.
                let width = 1.0 + 0.9 * amount;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let mid = (*left + *right) * 0.5;
                    let side = (*left - *right) * 0.5 * width;
                    *left = soft_clip(mid + side);
                    *right = soft_clip(mid - side);
                }
            }
            SpatialMode::Crossfeed => {
                // Linkwitz-style crossfeed: H_direct = 1 - A, H_cross = A * LP1(700 Hz),
                // with a fractional interaural delay and high-end compensation.
                let cross_db = -8.0 * amount;
                let a = 1.0 - 10f32.powf(cross_db / 20.0);
                let direct = 1.0 - a;
                let high_boost = 0.65 * a;
                let alpha = self.crossfeed_alpha;
                let delay_frames = self.crossfeed_delay_frames;
                let mut lp = self.crossfeed_lp;
                let [delay_l, delay_r] = &mut self.crossfeed_delay;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    lp[0] += alpha * (xl - lp[0]);
                    lp[1] += alpha * (xr - lp[1]);
                    let hp_l = xl - lp[0];
                    let hp_r = xr - lp[1];
                    let delayed_l = delay_l.read_fractional(delay_frames);
                    let delayed_r = delay_r.read_fractional(delay_frames);
                    delay_l.push(lp[0]);
                    delay_r.push(lp[1]);
                    *left = soft_clip(direct * xl + high_boost * hp_l + a * delayed_r);
                    *right = soft_clip(direct * xr + high_boost * hp_r + a * delayed_l);
                }
                self.crossfeed_lp = lp;
            }
            SpatialMode::Room => {
                let wet_gain = 0.9 * amount;
                self.room.process(l, r, wet_gain);
            }
            SpatialMode::ThreeD => {
                self.three_d.process(l, r, amount);
            }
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
    if a <= 0.95 {
        x
    } else {
        x.signum() * (0.95 + 0.05 * ((a - 0.95) / 0.05).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(mode: SpatialMode, amount: f32, bass_cutoff: f32) -> Spatial {
        Spatial { enabled: true, mode, amount, bass_cutoff, space: SpatialSpace::SmallRoom }
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn disabled_is_bit_exact() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, Spatial { enabled: false, mode: SpatialMode::Wide, amount: 100.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom });
        let (mut l, mut r) = ([0.2f32; 64], [-0.3f32; 64]);
        p.process(&mut l, &mut r);
        assert_eq!(l, [0.2f32; 64]);
        assert_eq!(r, [-0.3f32; 64]);
    }

    #[test]
    fn wide_boosts_side_but_keeps_center() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Wide, 100.0, 0.0));
        let (mut l, mut r) = ([0.1f32; 4096], [-0.1f32; 4096]);
        p.process(&mut l, &mut r);
        assert!((l[4095] - 0.19).abs() < 2e-3 && (r[4095] + 0.19).abs() < 2e-3, "side should reach 1.9x, got {} {}", l[4095], r[4095]);
        let (mut l, mut r) = ([0.2f32; 4096], [0.2f32; 4096]);
        p.process(&mut l, &mut r);
        assert!((l[4095] - 0.2).abs() < 1e-5 && (r[4095] - 0.2).abs() < 1e-5, "mid stays put");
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
            let frames = CROSSFEED_DELAY_S * rate;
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
            p.configure(48_000.0, Spatial { enabled: true, mode, amount: 0.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom });
            let low = tone(30.0, 8192);
            let (mut l, mut r) = (low.clone(), low.iter().map(|x| -x).collect::<Vec<_>>());
            p.process(&mut l, &mut r);
            assert!(rms(&l[2048..]) < rms(&low[2048..]) * 0.2, "{mode:?}: low side should be filtered by bass mono");

            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, Spatial { enabled: true, mode, amount: 0.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom });
            let high = tone(4000.0, 8192);
            let (mut l, mut r) = (high.clone(), high.iter().map(|x| -x).collect::<Vec<_>>());
            p.process(&mut l, &mut r);
            let flipped: Vec<f32> = l[2048..].iter().map(|x| -x).collect();
            assert!(rms(&flipped) > rms(&high[2048..]) * 0.8, "{mode:?}: high side should pass bass mono");
        }
    }

    #[test]
    fn amount_controls_effect_strength_in_every_mode() {
        // Wide: side gain rises monotonically with amount.
        let mut wide = Vec::new();
        for amount in [0.0, 25.0, 50.0, 100.0] {
            let mut p = SpatialProcessor::new(48_000.0);
            p.configure(48_000.0, config(SpatialMode::Wide, amount, 0.0));
            let (mut l, mut r) = ([0.1f32; 8192], [-0.1f32; 8192]);
            p.process(&mut l, &mut r);
            wide.push(l[8000]);
        }
        assert!(wide[0] > 0.099 && wide[1] > wide[0] && wide[2] > wide[1] && wide[3] > wide[2], "wide amounts: {wide:?}");
        assert!((wide[3] - 0.19).abs() < 2e-3, "wide 100 reaches 1.9x side: {wide:?}");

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
    fn amount_changes_are_smooth_not_stepwise() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Wide, 0.0, 0.0));
        let mut amp = Vec::new();
        for _ in 0..6 {
            let (mut l, mut r) = ([0.1f32; 512], [-0.1f32; 512]);
            p.process(&mut l, &mut r);
            amp.push(l.iter().fold(0.0f32, |a, x| a.max(x.abs())));
            p.configure(48_000.0, config(SpatialMode::Wide, 100.0, 0.0));
        }
        assert!(amp[4] > amp[2], "amount ramps up over blocks: {amp:?}");
        assert!((amp[5] - 0.19).abs() < 0.02, "reaches target smoothly: {amp:?}");
    }
}