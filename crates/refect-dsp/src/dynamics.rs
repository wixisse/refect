//! Dynamics stage: gentle leveling, night-mode compression and a brick-wall safety limiter.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DynamicsMode {
    #[default]
    Clean,
    Night,
    Punch,
}

impl DynamicsMode {
    pub const ALL: [DynamicsMode; 3] = [DynamicsMode::Clean, DynamicsMode::Night, DynamicsMode::Punch];

    pub fn as_u8(self) -> u8 {
        match self {
            DynamicsMode::Clean => 0,
            DynamicsMode::Night => 1,
            DynamicsMode::Punch => 2,
        }
    }

    pub fn from_u8(value: u8) -> DynamicsMode {
        Self::ALL.get(value as usize).copied().unwrap_or(DynamicsMode::Clean)
    }

    pub fn from_key(key: &str) -> Option<DynamicsMode> {
        match key {
            "clean" => Some(DynamicsMode::Clean),
            "night" => Some(DynamicsMode::Night),
            "punch" => Some(DynamicsMode::Punch),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Dynamics {
    pub enabled: bool,
    pub mode: DynamicsMode,
    /// Compression strength, 0..100%.
    pub amount: f32,
    /// Smoothly guards against peaks above full scale.
    pub limiter: bool,
}

impl Default for Dynamics {
    fn default() -> Self {
        Dynamics { enabled: false, mode: DynamicsMode::Clean, amount: 50.0, limiter: true }
    }
}

impl Dynamics {
    pub fn sanitize(&mut self) {
        if !self.amount.is_finite() {
            self.amount = 50.0;
        }
        self.amount = self.amount.clamp(0.0, 100.0);
    }
}

pub struct DynamicsProcessor {
    rate: f32,
    config: Dynamics,
    env: f32,
    gain: f32,
    reduction_db: f32,
}

impl DynamicsProcessor {
    pub fn new(rate: f32) -> Self {
        DynamicsProcessor { rate: rate.max(1.0), config: Dynamics { enabled: false, ..Dynamics::default() }, env: 0.0, gain: 1.0, reduction_db: 0.0 }
    }

    pub fn configure(&mut self, rate: f32, mut config: Dynamics) {
        config.sanitize();
        self.rate = rate.max(1.0);
        if self.config.enabled != config.enabled || self.config.mode != config.mode || !config.enabled {
            self.env = 0.0;
            self.gain = 1.0;
        }
        if !config.enabled {
            self.reduction_db = 0.0;
        }
        self.config = config;
    }

    /// Current compressor gain reduction in dB (0 when off or below threshold).
    pub fn reduction_db(&self) -> f32 {
        if self.config.enabled { self.reduction_db.max(0.0) } else { 0.0 }
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if !self.config.enabled || n == 0 {
            return;
        }
        let amount = self.config.amount / 100.0;
        let (threshold_db, ratio, makeup_db, attack_ms, release_ms) = match self.config.mode {
            DynamicsMode::Clean => (-16.0f32, 1.0 + 2.0 * amount, 1.2 * amount, 12.0f32, 160.0f32),
            DynamicsMode::Night => (-30.0f32, 1.0 + 5.0 * amount, 6.0 * amount, 18.0f32, 320.0f32),
            DynamicsMode::Punch => (-19.0f32, 1.0 + 3.5 * amount, 2.4 * amount, 6.0f32, 130.0f32),
        };
        // Amount 0 is flat: ratio 1 and no makeup gain.
        let threshold = 10f32.powf(threshold_db / 20.0);
        let makeup = 10f32.powf(makeup_db / 20.0);
        let slope = (1.0 - 1.0 / ratio).clamp(0.0, 0.95);
        let attack = (-1.0 / (self.rate * attack_ms / 1000.0)).exp();
        let release = (-1.0 / (self.rate * release_ms / 1000.0)).exp();
        let smooth = 1.0 - (-1.0 / (self.rate * 0.002)).exp();
        let compress = amount > 0.0;
        let mut max_reduction_db = 0.0f32;
        for i in 0..n {
            let (mut left, mut right) = (l[i], r[i]);
            if compress {
                let peak = left.abs().max(right.abs());
                let coeff = if peak > self.env { attack } else { release };
                self.env = coeff * self.env + (1.0 - coeff) * peak;
                let reduction = if self.env > threshold { (threshold / self.env).powf(slope) } else { 1.0 };
                if reduction < 0.9999 {
                    max_reduction_db = max_reduction_db.max(-20.0 * reduction.log10());
                }
                let target = reduction * makeup;
                self.gain += (target - self.gain) * smooth;
                left *= self.gain;
                right *= self.gain;
            }
            if self.config.limiter {
                left = soft_limit(left, 0.98);
                right = soft_limit(right, 0.98);
            }
            l[i] = left;
            r[i] = right;
        }
        if compress {
            self.reduction_db += (max_reduction_db - self.reduction_db) * 0.35;
        } else {
            self.reduction_db *= 0.7;
        }
    }
}

/// Smoothly bends peaks above the knee into the ceiling instead of clipping them.
#[inline]
fn soft_limit(x: f32, ceiling: f32) -> f32 {
    let level = x.abs();
    let knee = ceiling * 0.82;
    if level <= knee {
        return x;
    }
    let t = ((level - knee) / (ceiling - knee)).min(1.0);
    let curve = (1.0 - (-3.0 * t).exp()) / (1.0 - (-3.0f32).exp());
    x.signum() * (knee + (ceiling - knee) * curve).min(ceiling)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(values: &[f32]) -> f32 {
        (values.iter().map(|x| x * x).sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn amount_zero_and_disabled_leave_audio_alone() {
        let input: Vec<f32> = (0..1024).map(|i| (i as f32 * 0.05).sin() * 0.8).collect();
        for (enabled, amount) in [(false, 100.0), (true, 0.0)] {
            let mut p = DynamicsProcessor::new(48_000.0);
            let mut config = Dynamics { enabled, amount, limiter: false, ..Dynamics::default() };
            config.sanitize();
            p.configure(48_000.0, config);
            let (mut l, mut r) = (input.clone(), input.clone());
            p.process(&mut l, &mut r);
            assert_eq!(l, input);
            assert_eq!(r, input);
        }
    }

    #[test]
    fn night_mode_tames_loud_levels_and_limiter_caps_peaks() {
        let input: Vec<f32> = (0..4096).map(|i| (i as f32 * 0.03).sin() * 1.4).collect();
        let mut p = DynamicsProcessor::new(48_000.0);
        p.configure(48_000.0, Dynamics { enabled: true, mode: DynamicsMode::Night, amount: 80.0, limiter: true });
        let (mut l, mut r) = (input.clone(), input.clone());
        p.process(&mut l, &mut r);
        let peak = l.iter().chain(&r).map(|x| x.abs()).fold(0.0f32, f32::max);
        assert!(peak <= 0.98 + 1e-6, "{peak}");
        assert!(rms(&l) < rms(&input));
    }

    #[test]
    fn limiter_handles_extreme_peaks_smoothly() {
        let mut p = DynamicsProcessor::new(48_000.0);
        p.configure(48_000.0, Dynamics { enabled: true, amount: 0.0, limiter: true, ..Dynamics::default() });
        let input = vec![4.0f32, -4.0, 0.5, -0.5];
        let (mut l, mut r) = (input.clone(), input.clone());
        p.process(&mut l, &mut r);
        assert!(l.iter().all(|x| x.abs() <= 0.98 + 1e-6));
    }
}
