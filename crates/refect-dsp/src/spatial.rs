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
    /// Intensity in percent: wide uses 0..100 for up to +50% width; crossfeed and room use it as depth.
    pub amount: f32,
    /// Side high-pass cutoff in Hz; 0 turns bass mono off.
    pub bass_cutoff: f32,
    /// Room size used by the Room mode.
    pub space: SpatialSpace,
}

impl Default for Spatial {
    fn default() -> Spatial {
        Spatial { enabled: false, mode: SpatialMode::Crossfeed, amount: 50.0, bass_cutoff: 120.0, space: SpatialSpace::SmallRoom }
    }
}

impl Spatial {
    pub fn sanitize(&mut self) {
        if !self.amount.is_finite() {
            self.amount = 50.0;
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

const CROSSFEED_DELAY: f32 = 0.0003;
const CROSSFEED_LOWPASS: f32 = 700.0;

struct RoomSetup {
    lines: [DelayLine; 4],
    damping: f32,
    feedback: f32,
}

impl RoomSetup {
    fn new(rate: f32, space: SpatialSpace) -> RoomSetup {
        let (ms, damping_log, feedback) = match space {
            SpatialSpace::Studio => ([11.3, 15.7, 19.1, 23.3], 6000.0, 0.55),
            SpatialSpace::SmallRoom => ([29.7, 37.1, 41.1, 43.7], 4500.0, 0.72),
            SpatialSpace::BigHall => ([57.3, 67.9, 79.1, 91.7], 3800.0, 0.80),
            SpatialSpace::Cathedral => ([89.7, 107.3, 127.9, 151.1], 3000.0, 0.86),
        };
        let lines = std::array::from_fn(|i| DelayLine::new((ms[i] * rate / 1000.0).round() as usize));
        let damping = 1.0 - (-2.0 * PI * damping_log / rate).exp();
        RoomSetup { lines, damping, feedback }
    }
}

/// Real-time stereo spatial processor. Filter states persist across blocks; switching modes or
/// toggling the stage clears the tails so old audio never leaks into the new setting.
pub struct SpatialProcessor {
    rate: f32,
    config: Spatial,
    bass_coeff: Option<Biquad>,
    bass_z: [f32; 2],
    crossfeed_lp: [f32; 2],
    crossfeed_alpha: f32,
    crossfeed_delay: [DelayLine; 2],
    room_lines: [DelayLine; 4],
    room_damp: [f32; 4],
    room_alpha: f32,
    room_feedback: f32,
}

impl SpatialProcessor {
    pub fn new(rate: f32) -> SpatialProcessor {
        let rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        let delay_frames = (CROSSFEED_DELAY * rate).round() as usize;
        let alpha = |hz: f32| 1.0 - (-2.0 * PI * hz / rate).exp();
        let default = Spatial::default();
        let room = RoomSetup::new(rate, default.space);
        SpatialProcessor {
            rate,
            config: default,
            bass_coeff: Some(Biquad::new(BandKind::HighPass, default.bass_cutoff, 0.0, std::f32::consts::FRAC_1_SQRT_2, rate)),
            bass_z: [0.0; 2],
            crossfeed_lp: [0.0; 2],
            crossfeed_alpha: alpha(CROSSFEED_LOWPASS),
            crossfeed_delay: std::array::from_fn(|_| DelayLine::new(delay_frames)),
            room_lines: room.lines,
            room_damp: [0.0; 4],
            room_alpha: room.damping,
            room_feedback: room.feedback,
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
        self.room_damp = [0.0; 4];
        for line in &mut self.room_lines {
            line.clear();
        }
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
        self.config = config;
        if space_changed {
            let room = RoomSetup::new(self.rate, config.space);
            self.room_lines = room.lines;
            self.room_alpha = room.damping;
            self.room_feedback = room.feedback;
        }
        if bass_changed {
            self.bass_coeff = (config.bass_cutoff > 0.0).then(|| Biquad::new(BandKind::HighPass, config.bass_cutoff, 0.0, std::f32::consts::FRAC_1_SQRT_2, self.rate));
            if config.bass_cutoff == 0.0 || restart {
                self.bass_z = [0.0; 2];
            }
        }
        if !config.enabled || restart {
            self.reset();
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
        let amount = (self.config.amount / 100.0).clamp(0.0, 1.0);
        match self.config.mode {
            SpatialMode::Wide => {
                let width = 1.0 + 0.5 * amount;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let mid = (*left + *right) * 0.5;
                    let side = (*left - *right) * 0.5 * width;
                    *left = soft_clip(mid + side);
                    *right = soft_clip(mid - side);
                }
            }
            SpatialMode::Crossfeed => {
                let mix = 0.55 * amount;
                let scale = 1.0 / (1.0 + 0.9 * mix);
                let alpha = self.crossfeed_alpha;
                let mut lp = self.crossfeed_lp;
                let [delay_l, delay_r] = &mut self.crossfeed_delay;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    lp[0] += alpha * (xl - lp[0]);
                    lp[1] += alpha * (xr - lp[1]);
                    let delayed_l = delay_l.read();
                    let delayed_r = delay_r.read();
                    delay_l.push(lp[0]);
                    delay_r.push(lp[1]);
                    *left = soft_clip((xl + mix * delayed_r) * scale);
                    *right = soft_clip((xr + mix * delayed_l) * scale);
                }
                self.crossfeed_lp = lp;
            }
            SpatialMode::Room => {
                let wet_gain = 0.55 * amount;
                let dry_gain = 1.0 - 0.30 * wet_gain;
                let alpha = self.room_alpha;
                let feedback = self.room_feedback;
                let mut damp = self.room_damp;
                let [d0, d1, d2, d3] = &mut self.room_lines;
                for (left, right) in l.iter_mut().zip(r.iter_mut()) {
                    let xl = *left;
                    let xr = *right;
                    let s0 = d0.read();
                    let s1 = d1.read();
                    let s2 = d2.read();
                    let s3 = d3.read();
                    let mix = [(s0 + s1 + s2 + s3) * 0.5, (s0 - s1 + s2 - s3) * 0.5, (s0 + s1 - s2 - s3) * 0.5, (s0 - s1 - s2 + s3) * 0.5];
                    for (state, value) in damp.iter_mut().zip(mix) {
                        *state += alpha * (value - *state);
                    }
                    d0.push(xl + feedback * damp[0]);
                    d1.push(xr + feedback * damp[1]);
                    d2.push(0.7 * xl + 0.3 * xr + feedback * damp[2]);
                    d3.push(0.3 * xl + 0.7 * xr + feedback * damp[3]);
                    let wet_l = 0.35 * (s0 - s1 + s2 - s3);
                    let wet_r = 0.35 * (s0 + s1 - s2 + s3);
                    *left = soft_clip(dry_gain * xl + wet_gain * wet_l);
                    *right = soft_clip(dry_gain * xr + wet_gain * wet_r);
                }
                self.room_damp = damp;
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
        let (mut l, mut r) = ([0.1f32; 64], [-0.1f32; 64]);
        p.process(&mut l, &mut r);
        assert!((l[0] - 0.15).abs() < 1e-4 && (r[0] + 0.15).abs() < 1e-4, "side should be 1.5x");
        let (mut l, mut r) = ([0.2f32; 64], [0.2f32; 64]);
        p.process(&mut l, &mut r);
        assert!((l[0] - 0.2).abs() < 1e-5 && (r[0] - 0.2).abs() < 1e-5, "mid stays put");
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
        assert!(rms(&l[1024..].iter().map(|x| -x).collect::<Vec<_>>()) > rms(&high[1024..]) * 0.8, "high side passes");
    }

    #[test]
    fn crossfeed_leaks_to_the_other_channel_and_is_stable() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Crossfeed, 100.0, 0.0));
        let (mut l, mut r) = (vec![0.2f32; 512], vec![0.0f32; 512]);
        p.process(&mut l, &mut r);
        assert!(l[300].abs() > 0.05 && r[300].abs() > 0.01, "crossfeed should reach the other ear");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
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
            l[8000..16000].iter().map(|x| x * x).sum::<f32>() + r[8000..16000].iter().map(|x| x * x).sum::<f32>()
        };
        assert!(energy(SpatialSpace::BigHall) > energy(SpatialSpace::Studio));
        assert!(energy(SpatialSpace::Cathedral) > energy(SpatialSpace::SmallRoom));
    }

    #[test]
    fn room_adds_a_finite_tail() {
        let mut p = SpatialProcessor::new(48_000.0);
        p.configure(48_000.0, config(SpatialMode::Room, 100.0, 0.0));
        let (mut l, mut r) = (vec![0.0f32; 8192], vec![0.0f32; 8192]);
        l[0] = 0.5;
        p.process(&mut l, &mut r);
        let tail = l[1000..].iter().chain(&r[1000..]).fold(0.0f32, |acc, x| acc.max(x.abs()));
        assert!(tail > 1e-4 && tail < 1.0, "reverb tail should be present and bounded, got {tail}");
        assert!(l.iter().chain(&r).all(|x| x.is_finite() && x.abs() <= 1.0));
    }
}