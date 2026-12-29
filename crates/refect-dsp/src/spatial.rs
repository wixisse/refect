//! Spatial audio: stereo width, headphone crossfeed and a small early-reflection room.

use crate::{BandKind, Biquad};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SpatialMode {
    #[default]
    Crossfeed,
    Wide,
    Room,
}

impl SpatialMode {
    pub const ALL: [SpatialMode; 3] = [SpatialMode::Crossfeed, SpatialMode::Wide, SpatialMode::Room];

    pub fn key(self) -> &'static str {
        match self {
            SpatialMode::Crossfeed => "crossfeed",
            SpatialMode::Wide => "wide",
            SpatialMode::Room => "room",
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

struct DelayLine {
    buf: Vec<f32>,
    pos: usize,
}

impl DelayLine {
    fn new(frames: usize) -> DelayLine {
        let frames = frames.max(1);
        DelayLine { buf: vec![0.0; frames], pos: 0 }
    }

    fn read(&self) -> f32 {
        self.buf[self.pos]
    }

    fn push(&mut self, sample: f32) {
        self.buf[self.pos] = sample;
        self.pos += 1;
        if self.pos == self.buf.len() {
            self.pos = 0;
        }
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
    fn new(rate: f32, ms: f32, gain: f32) -> Allpass {
        let frames = ((ms * rate / 1000.0).round() as usize).max(1);
        Allpass { buf: vec![0.0; frames], pos: 0, gain }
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

const CROSSFEED_DELAY: f32 = 0.0003;
const CROSSFEED_LOWPASS: f32 = 700.0;
const ROOM_LINES: usize = 8;
const ROOM_DIFFUSE_MS: [f32; 2] = [5.1, 7.7];
const ROOM_DIFFUSE_GAIN: f32 = 0.6;

struct RoomSetup {
    delays_ms: [f32; ROOM_LINES],
    damping_hz: f32,
    feedback: f32,
}

fn room_setup(space: SpatialSpace) -> RoomSetup {
    let (delays_ms, damping_hz, feedback) = match space {
        SpatialSpace::Studio => ([11.3, 13.7, 16.1, 19.3, 22.1, 25.7, 29.3, 33.1], 6500.0, 0.56),
        SpatialSpace::SmallRoom => ([23.3, 27.7, 31.1, 35.3, 39.7, 43.1, 47.9, 53.3], 5000.0, 0.69),
        SpatialSpace::BigHall => ([47.3, 55.7, 63.1, 71.3, 79.9, 89.1, 97.7, 109.3], 4200.0, 0.79),
        SpatialSpace::Cathedral => ([83.3, 97.7, 113.9, 131.1, 149.3, 167.9, 191.3, 211.1], 3400.0, 0.85),
    };
    RoomSetup { delays_ms, damping_hz, feedback }
}

struct RoomReverb {
    lines: [DelayLine; ROOM_LINES],
    damp: [f32; ROOM_LINES],
    damping: f32,
    feedback: f32,
    diffuse_l: [Allpass; 2],
    diffuse_r: [Allpass; 2],
}

impl RoomReverb {
    fn new(rate: f32, space: SpatialSpace) -> RoomReverb {
        let setup = room_setup(space);
        let damping = 1.0 - (-2.0 * PI * setup.damping_hz / rate).exp();
        RoomReverb {
            lines: std::array::from_fn(|i| DelayLine::new((setup.delays_ms[i] * rate / 1000.0).round() as usize)),
            damp: [0.0; ROOM_LINES],
            damping,
            feedback: setup.feedback,
            diffuse_l: std::array::from_fn(|i| Allpass::new(rate, ROOM_DIFFUSE_MS[i], ROOM_DIFFUSE_GAIN)),
            diffuse_r: std::array::from_fn(|i| Allpass::new(rate, ROOM_DIFFUSE_MS[i], ROOM_DIFFUSE_GAIN)),
        }
    }

    fn clear(&mut self) {
        for line in &mut self.lines {
            line.clear();
        }
        self.damp = [0.0; ROOM_LINES];
        for filter in &mut self.diffuse_l {
            filter.clear();
        }
        for filter in &mut self.diffuse_r {
            filter.clear();
        }
    }

    fn process(&mut self, l: &mut [f32], r: &mut [f32], wet_gain: f32) {
        let dry = 1.0 - 0.22 * wet_gain;
        let alpha = self.damping;
        let feedback = self.feedback;
        let [d0, d1] = &mut self.diffuse_l;
        let [e0, e1] = &mut self.diffuse_r;
        let lines = &mut self.lines;
        let damp = &mut self.damp;
        for (left, right) in l.iter_mut().zip(r.iter_mut()) {
            let xl = *left;
            let xr = *right;
            let dl = d1.process(d0.process(xl));
            let dr = e1.process(e0.process(xr));
            let s: [f32; ROOM_LINES] = std::array::from_fn(|i| lines[i].read());
            let sum: f32 = s.iter().sum();
            let feed = [
                0.50 * dl + 0.12 * dr,
                0.50 * dr + 0.12 * dl,
                0.34 * dl - 0.14 * dr,
                0.34 * dr - 0.14 * dl,
                0.34 * dl + 0.12 * dr,
                0.34 * dr + 0.12 * dl,
                0.14 * dl - 0.34 * dr,
                0.14 * dr - 0.34 * dl,
            ];
            for i in 0..ROOM_LINES {
                // Householder mixing: orthogonal, dense and cheap for 8 lines.
                let mixed = s[i] - 0.25 * sum;
                damp[i] += alpha * (mixed - damp[i]);
                lines[i].push(feed[i] + feedback * damp[i]);
            }
            let wet_l = 0.36 * (s[0] - s[1] + s[2] - s[3] + s[4] - s[5] + s[6] - s[7]);
            let wet_r = 0.36 * (s[0] + s[1] - s[2] - s[3] + s[4] + s[5] - s[6] - s[7]);
            *left = soft_clip(dry * xl + wet_gain * wet_l);
            *right = soft_clip(dry * xr + wet_gain * wet_r);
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
    crossfeed_delay: [DelayLine; 2],
    room: RoomReverb,
}

impl SpatialProcessor {
    pub fn new(rate: f32) -> SpatialProcessor {
        let rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        let default = Spatial::default();
        let delay_frames = (CROSSFEED_DELAY * rate).round() as usize;
        let alpha = |hz: f32| 1.0 - (-2.0 * PI * hz / rate).exp();
        SpatialProcessor {
            rate,
            config: default,
            amount_smooth: 0.0,
            bass_coeff: Some(Biquad::new(BandKind::HighPass, default.bass_cutoff, 0.0, std::f32::consts::FRAC_1_SQRT_2, rate)),
            bass_z: [0.0; 2],
            crossfeed_lp: [0.0; 2],
            crossfeed_alpha: alpha(CROSSFEED_LOWPASS),
            crossfeed_delay: std::array::from_fn(|_| DelayLine::new(delay_frames)),
            room: RoomReverb::new(rate, default.space),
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
            self.bass_coeff = (config.bass_cutoff > 0.0).then(|| Biquad::new(BandKind::HighPass, config.bass_cutoff, 0.0, std::f32::consts::FRAC_1_SQRT_2, self.rate));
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
                // Linkwitz-style crossfeed: H_direct = 1 - A, H_cross = A * LP1(700 Hz).
                // A maps from 0 at Amount 0 to -8 dB at Amount 100; DC/LF centre level stays 1.
                let cross_db = -8.0 * amount;
                let a = 1.0 - 10f32.powf(cross_db / 20.0);
                let direct = 1.0 - a;
                // Keep the centre's high end close to neutral instead of dulling it by the full crossfeed depth.
                let high_boost = 0.65 * a;
                let alpha = self.crossfeed_alpha;
                let mut lp = self.crossfeed_lp;
                let [delay_l, delay_r] = &mut self.crossfeed_delay;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    lp[0] += alpha * (xl - lp[0]);
                    lp[1] += alpha * (xr - lp[1]);
                    let hp_l = xl - lp[0];
                    let hp_r = xr - lp[1];
                    let delayed_l = delay_l.read();
                    let delayed_r = delay_r.read();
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
            (0..count).map(|i| 0.2 * (2.0 * PI * hz * i as f32 / 48_000.0).sin()).collect()
        };
        let rms = |samples: &[f32]| (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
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
        let tone: Vec<f32> = (0..4096).map(|i| 0.2 * (2.0 * PI * 100.0 * i as f32 / 48_000.0).sin()).collect();
        let (mut l, mut r) = (tone.clone(), tone.clone());
        p.process(&mut l, &mut r);
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        assert!(rms(&l[2048..]) > 0.12, "centre low end keeps its level");
    }

    #[test]
    fn room_adds_a_finite_tail() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Room, 100.0, 0.0));
        let (mut l, mut r) = (vec![0.0f32; 16_384], vec![0.0f32; 16_384]);
        l[0] = 0.5;
        p.process(&mut l, &mut r);
        let (mut l2, mut r2) = (l.clone(), r.clone());
        p.process(&mut l2, &mut r2);
        let tail = l[3000..].iter().chain(&r[3000..]).fold(0.0f32, |acc, x| acc.max(x.abs()));
        assert!(tail > 1e-4 && tail < 1.0, "reverb tail should be present and bounded, got {tail}");
        assert!(l.iter().chain(&r).chain(&l2).chain(&r2).all(|x| x.is_finite() && x.abs() <= 1.0));
    }

    #[test]
    fn bigger_rooms_keep_longer_tails() {
        let energy = |space: SpatialSpace| {
            let mut p = SpatialProcessor::new(48_000.0);
            let mut cfg = config(SpatialMode::Room, 100.0, 0.0);
            cfg.space = space;
            p.configure(48_000.0, cfg);
            let (mut l, mut r) = (vec![0.0f32; 48_000], vec![0.0f32; 48_000]);
            l[0] = 0.5;
            p.process(&mut l, &mut r);
            l[8000..24000].iter().map(|x| x * x).sum::<f32>() + r[8000..24000].iter().map(|x| x * x).sum::<f32>()
        };
        assert!(energy(SpatialSpace::BigHall) > energy(SpatialSpace::Studio));
        assert!(energy(SpatialSpace::Cathedral) > energy(SpatialSpace::SmallRoom));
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