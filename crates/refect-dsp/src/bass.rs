//! Bass stage: a low-end shelf and mono fold-down below a chosen crossover.

use crate::{BandKind, Biquad};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bass {
    pub enabled: bool,
    /// Low-shelf boost/cut around 90 Hz, in dB.
    pub boost_db: f32,
    /// 0 turns mono fold-down off; otherwise sums bass below this frequency to mono.
    pub mono_below_hz: f32,
}

impl Default for Bass {
    fn default() -> Self {
        Bass { enabled: false, boost_db: 0.0, mono_below_hz: 0.0 }
    }
}

impl Bass {
    pub fn sanitize(&mut self) {
        if !self.boost_db.is_finite() {
            self.boost_db = 0.0;
        }
        self.boost_db = self.boost_db.clamp(-12.0, 12.0);
        if !self.mono_below_hz.is_finite() {
            self.mono_below_hz = 0.0;
        }
        self.mono_below_hz = if self.mono_below_hz <= 0.0 { 0.0 } else { self.mono_below_hz.clamp(40.0, 400.0) };
    }
}

pub struct BassProcessor {
    rate: f32,
    config: Bass,
    boost: Biquad,
    lowpass: Biquad,
    boost_z: [[f32; 2]; 2],
    low_z: [[f32; 2]; 2],
    configured: Bass,
}

impl BassProcessor {
    pub fn new(rate: f32) -> Self {
        BassProcessor {
            rate: rate.max(1.0),
            config: Bass { enabled: false, ..Bass::default() },
            boost: Biquad::identity(),
            lowpass: Biquad::identity(),
            boost_z: [[0.0; 2]; 2],
            low_z: [[0.0; 2]; 2],
            configured: Bass { enabled: false, ..Bass::default() },
        }
    }

    pub fn configure(&mut self, rate: f32, mut config: Bass) {
        config.sanitize();
        let changed = config != self.configured || (rate - self.rate).abs() > 1e-3;
        if changed {
            self.config = config.clone();
            self.configured = config.clone();
            self.rate = rate.max(1.0);
            self.boost = if config.boost_db.abs() > 1e-4 { Biquad::new(BandKind::LowShelf, 90.0, config.boost_db, 0.707, self.rate) } else { Biquad::identity() };
            self.lowpass = if config.mono_below_hz > 0.0 { Biquad::new(BandKind::LowPass, config.mono_below_hz, 0.0, 0.707, self.rate) } else { Biquad::identity() };
            self.boost_z = [[0.0; 2]; 2];
            self.low_z = [[0.0; 2]; 2];
        }
        self.config = config;
    }

    pub fn process(&mut self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        if !self.config.enabled || n == 0 {
            return;
        }
        let boost = self.config.boost_db.abs() > 1e-4;
        let mono = self.config.mono_below_hz > 0.0;
        if !boost && !mono {
            return;
        }
        for i in 0..n {
            let (mut left, mut right) = (l[i], r[i]);
            if boost {
                left = self.boost.process(left, &mut self.boost_z[0]);
                right = self.boost.process(right, &mut self.boost_z[1]);
            }
            if mono {
                let low_l = self.lowpass.process(left, &mut self.low_z[0]);
                let low_r = self.lowpass.process(right, &mut self.low_z[1]);
                let common = 0.5 * (low_l + low_r);
                left = (left - low_l) + common;
                right = (right - low_r) + common;
            }
            l[i] = left;
            r[i] = right;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    fn tone(rate: f32, hz: f32) -> Vec<f32> {
        (0..9600).map(|i| (2.0 * PI * hz * i as f32 / rate).sin() * 0.5).collect()
    }

    fn rms(values: &[f32]) -> f32 {
        (values.iter().map(|x| x * x).sum::<f32>() / values.len() as f32).sqrt()
    }

    #[test]
    fn disabled_bass_leaves_audio_alone() {
        let input = tone(48_000.0, 80.0);
        let mut p = BassProcessor::new(48_000.0);
        p.configure(48_000.0, Bass { enabled: false, boost_db: 6.0, mono_below_hz: 120.0 });
        let (mut l, mut r) = (input.clone(), input.clone());
        p.process(&mut l, &mut r);
        assert_eq!(l, input);
        assert_eq!(r, input);
    }

    #[test]
    fn boost_raises_low_end_without_touching_highs() {
        let low = tone(48_000.0, 60.0);
        let high = tone(48_000.0, 5000.0);
        let mut p = BassProcessor::new(48_000.0);
        p.configure(48_000.0, Bass { enabled: true, boost_db: 6.0, mono_below_hz: 0.0 });
        let (mut ll, mut lr) = (low.clone(), low.clone());
        let (mut hl, mut hr) = (high.clone(), high.clone());
        p.process(&mut ll, &mut lr);
        p.process(&mut hl, &mut hr);
        assert!(rms(&ll[4800..]) > rms(&low[4800..]) * 1.25);
        assert!((rms(&hl[4800..]) / rms(&high[4800..]) - 1.0).abs() < 0.05);
    }

    #[test]
    fn mono_below_folds_low_end_to_center() {
        let low = tone(48_000.0, 60.0);
        let mut p = BassProcessor::new(48_000.0);
        p.configure(48_000.0, Bass { enabled: true, boost_db: 0.0, mono_below_hz: 140.0 });
        let (mut l, mut r) = (low.clone(), vec![0.0; low.len()]);
        p.process(&mut l, &mut r);
        let right = rms(&r[4800..]);
        assert!(right > 0.1, "a left-only low tone should fold into both channels: {right}");

        let high = tone(48_000.0, 4000.0);
        let mut p = BassProcessor::new(48_000.0);
        p.configure(48_000.0, Bass { enabled: true, boost_db: 0.0, mono_below_hz: 140.0 });
        let (mut l, mut r) = (high.clone(), vec![0.0; high.len()]);
        p.process(&mut l, &mut r);
        assert!(rms(&r[4800..]) < 0.01, "highs should stay in their own channel");
    }
}
