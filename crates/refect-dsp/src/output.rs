//! Final output stage: balance, mono, channel swap, subwoofer level and a soft peak guard.

use crate::{BandKind, Biquad};
use serde::{Deserialize, Serialize};
use std::f32::consts::FRAC_1_SQRT_2;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Output {
    pub enabled: bool,
    /// -100 full left .. 0 centre .. +100 full right.
    pub balance: f32,
    pub mono: bool,
    pub swap: bool,
    /// 0 turns the sub path off; otherwise 40..300 Hz.
    pub sub_cutoff_hz: f32,
    /// Low-band gain around the sub crossover, -12..12 dB.
    pub sub_gain_db: f32,
    /// Clean safety limiter near full scale.
    pub limiter: bool,
}

impl Default for Output {
    fn default() -> Self {
        Output { enabled: false, balance: 0.0, mono: false, swap: false, sub_cutoff_hz: 0.0, sub_gain_db: 0.0, limiter: true }
    }
}

impl Output {
    pub fn sanitize(&mut self) {
        if !self.balance.is_finite() {
            self.balance = 0.0;
        }
        self.balance = self.balance.clamp(-100.0, 100.0);
        if !self.sub_cutoff_hz.is_finite() {
            self.sub_cutoff_hz = 0.0;
        }
        self.sub_cutoff_hz = if self.sub_cutoff_hz <= 0.0 { 0.0 } else { self.sub_cutoff_hz.clamp(40.0, 300.0) };
        if !self.sub_gain_db.is_finite() {
            self.sub_gain_db = 0.0;
        }
        self.sub_gain_db = self.sub_gain_db.clamp(-12.0, 12.0);
    }
}

pub struct OutputProcessor {
    rate: f32,
    config: Output,
    cutoff: f32,
    lowpass: [Biquad; 2],
    low_z: [[f32; 2]; 2],
}

impl OutputProcessor {
    pub fn new(rate: f32) -> Self {
        let rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        OutputProcessor { rate, config: Output { enabled: false, ..Output::default() }, cutoff: 0.0, lowpass: [Biquad::identity(); 2], low_z: [[0.0; 2]; 2] }
    }

    pub fn configure(&mut self, rate: f32, mut config: Output) {
        config.sanitize();
        self.rate = if rate.is_finite() && rate > 1000.0 { rate } else { 48_000.0 };
        if (self.cutoff - config.sub_cutoff_hz).abs() > 1e-3 {
            self.cutoff = config.sub_cutoff_hz;
            let bq = if config.enabled && config.sub_cutoff_hz > 0.0 {
                Biquad::new(BandKind::LowPass, config.sub_cutoff_hz, 0.0, FRAC_1_SQRT_2, self.rate)
            } else {
                Biquad::identity()
            };
            self.lowpass = [bq; 2];
            self.low_z = [[0.0; 2]; 2];
        }
        if config.enabled != self.config.enabled || !config.enabled {
            self.low_z = [[0.0; 2]; 2];
        }
        self.config = config;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if !self.config.enabled || n == 0 {
            return;
        }
        let balance = self.config.balance / 100.0;
        let mono = self.config.mono;
        let swap = self.config.swap;
        let sub = self.config.sub_cutoff_hz > 0.0 && self.config.sub_gain_db.abs() > 1e-4;
        let sub_factor = 10f32.powf(self.config.sub_gain_db / 20.0) - 1.0;
        let limit = self.config.limiter;
        let lp = self.lowpass;
        let mut z = self.low_z;
        for i in 0..n {
            let (mut left, mut right) = if swap { (r[i], l[i]) } else { (l[i], r[i]) };
            if mono {
                let mid = (left + right) * 0.5;
                left = mid;
                right = mid;
            }
            if sub {
                let low_l = lp[0].process(left, &mut z[0]);
                let low_r = lp[1].process(right, &mut z[1]);
                left += sub_factor * low_l;
                right += sub_factor * low_r;
            }
            if balance > 0.0 {
                left *= 1.0 - balance;
            } else if balance < 0.0 {
                right *= 1.0 + balance;
            }
            if limit {
                left = guard(left);
                right = guard(right);
            }
            l[i] = left;
            r[i] = right;
        }
        self.low_z = z;
    }
}

/// Soft ceiling that stays linear until just below full scale.
#[inline]
fn guard(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    let a = x.abs();
    if a <= 0.985 {
        x
    } else {
        x.signum() * (0.985 + 0.015 * ((a - 0.985) / 0.015).tanh())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(mut cfg: Output, l: &mut [f32], r: &mut [f32]) {
        cfg.enabled = true;
        cfg.sanitize();
        let mut p = OutputProcessor::new(48_000.0);
        p.configure(48_000.0, cfg);
        p.process(l, r);
    }

    #[test]
    fn disabled_is_bit_exact() {
        let mut p = OutputProcessor::new(48_000.0);
        p.configure(48_000.0, Output { enabled: false, balance: 100.0, mono: true, swap: true, limiter: true, ..Output::default() });
        let (mut l, mut r) = ([0.2f32; 16], [-0.1f32; 16]);
        p.process(&mut l, &mut r);
        assert_eq!(l, [0.2f32; 16]);
        assert_eq!(r, [-0.1f32; 16]);
    }

    #[test]
    fn balance_mono_and_swap_work() {
        let (mut l, mut r) = ([0.8f32; 8], [0.2f32; 8]);
        run(Output { balance: 50.0, ..Output::default() }, &mut l, &mut r);
        assert!((l[0] - 0.4).abs() < 1e-6 && (r[0] - 0.2).abs() < 1e-6);
        let (mut l, mut r) = ([0.8f32; 8], [0.2f32; 8]);
        run(Output { mono: true, ..Output::default() }, &mut l, &mut r);
        assert!((l[0] - 0.5).abs() < 1e-6 && (r[0] - 0.5).abs() < 1e-6);
        let (mut l, mut r) = ([0.8f32; 8], [0.2f32; 8]);
        run(Output { swap: true, ..Output::default() }, &mut l, &mut r);
        assert!((l[0] - 0.2).abs() < 1e-6 && (r[0] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn sub_level_boosts_lows_but_not_highs() {
        let tone = |hz: f32| -> Vec<f32> { (0..9600).map(|i| 0.1 * (std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin()).collect() };
        let rms = |v: &[f32]| (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt();
        let low = tone(50.0);
        let high = tone(5000.0);
        let (mut ll, mut lr) = (low.clone(), low.clone());
        let (mut hl, mut hr) = (high.clone(), high.clone());
        let cfg = Output { sub_cutoff_hz: 120.0, sub_gain_db: 6.0, limiter: false, ..Output::default() };
        let mut p = OutputProcessor::new(48_000.0);
        p.configure(48_000.0, { let mut c = cfg.clone(); c.enabled = true; c });
        p.process(&mut ll, &mut lr);
        assert!(rms(&ll[4800..]) > rms(&low[4800..]) * 1.8);
        let mut p = OutputProcessor::new(48_000.0);
        p.configure(48_000.0, { let mut c = cfg; c.enabled = true; c });
        p.process(&mut hl, &mut hr);
        assert!((rms(&hl[4800..]) / rms(&high[4800..]) - 1.0).abs() < 0.05);
    }

    #[test]
    fn limiter_keeps_extremes_bounded() {
        let (mut l, mut r) = ([4.0f32, -4.0, 0.2], [4.0f32, -4.0, 0.2]);
        run(Output { limiter: true, ..Output::default() }, &mut l, &mut r);
        assert!(l.iter().chain(&r).all(|x| x.abs() <= 1.0 + 1e-6));
    }
}
