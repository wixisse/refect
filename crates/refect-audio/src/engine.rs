//! The equalizer behind every backend: shared parameters, the capture ring and block processing.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use refect_dsp::bass::{Bass, BassProcessor};
use refect_dsp::dynamics::{Dynamics, DynamicsMode, DynamicsProcessor};
use refect_dsp::output::{Output, OutputProcessor};
use refect_dsp::spatial::{OrbitPattern, Spatial, SpatialMode, SpatialProcessor, SpatialSpace};
use refect_dsp::{Band, BandKind, Biquad, MAX_BANDS, Preset};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::{Acquire, Relaxed, Release}};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;

pub const CHANNELS: usize = 2;
/// Bars in the output spectrum.
pub const SPECTRUM_BARS: usize = 24;
/// The most frames processed at once.
pub(crate) const BLOCK: usize = 4_096;
/// One second of headroom; the oldest audio is dropped when full.
const RING_FRAMES: usize = 48_000;
const SPECTRUM_WINDOW: usize = 2_048;
/// New frames between two updates of the bars.
const SPECTRUM_HOP: usize = 1_024;

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    /// 0 starting, 1 running, 2 error.
    pub state: u32,
    pub error: Option<String>,
    pub underruns: u64,
}

pub(crate) fn failed(what: &str, cause: impl std::fmt::Display) -> String {
    format!("Audio engine failed: {what}: {cause}.")
}

pub(crate) struct BandShared {
    kind: AtomicU8,
    freq: AtomicU32,
    gain: AtomicU32,
    q: AtomicU32,
}

impl BandShared {
    fn new() -> Self {
        BandShared {
            kind: AtomicU8::new(0),
            freq: AtomicU32::new(1000.0f32.to_bits()),
            gain: AtomicU32::new(0),
            q: AtomicU32::new(refect_dsp::DEFAULT_Q.to_bits()),
        }
    }

    fn store(&self, b: &Band) {
        self.kind.store(b.kind.as_u8(), Relaxed);
        self.freq.store(b.freq.to_bits(), Relaxed);
        self.gain.store(b.gain.to_bits(), Relaxed);
        self.q.store(b.q.to_bits(), Relaxed);
    }

    fn load(&self) -> (BandKind, f32, f32, f32) {
        (
            BandKind::from_u8(self.kind.load(Relaxed)),
            f32::from_bits(self.freq.load(Relaxed)),
            f32::from_bits(self.gain.load(Relaxed)),
            f32::from_bits(self.q.load(Relaxed)),
        )
    }
}

pub(crate) struct Ring {
    buf: Vec<f32>,
    r: usize,
    len: usize,
    cap: usize,
}

impl Ring {
    fn new(cap_frames: usize) -> Self {
        Ring { buf: vec![0.0; cap_frames * 2], r: 0, len: 0, cap: cap_frames }
    }

    pub(crate) fn push(&mut self, l: &[f32], r: &[f32]) {
        let n = l.len().min(r.len());
        for i in 0..n {
            if self.len == self.cap {
                self.r = (self.r + 1) % self.cap;
                self.len -= 1;
            }
            let w = (self.r + self.len) % self.cap;
            self.buf[w * 2] = l[i];
            self.buf[w * 2 + 1] = r[i];
            self.len += 1;
        }
    }

    /// Fills both channels, padding with silence, and returns how many frames were real.
    pub(crate) fn pop(&mut self, out_l: &mut [f32], out_r: &mut [f32]) -> usize {
        let n = out_l.len().min(out_r.len());
        let avail = n.min(self.len);
        for i in 0..avail {
            let idx = self.r;
            self.r = (self.r + 1) % self.cap;
            out_l[i] = self.buf[idx * 2];
            out_r[i] = self.buf[idx * 2 + 1];
        }
        for i in avail..n {
            out_l[i] = 0.0;
            out_r[i] = 0.0;
        }
        self.len -= avail;
        avail
    }
}

/// Parameters and meters shared with the audio threads.
pub struct Shared {
    pub(crate) version: AtomicU32,
    pub(crate) bypass: AtomicBool,
    pub(crate) spatial_enabled: AtomicBool,
    pub(crate) spatial_mode: AtomicU8,
    pub(crate) spatial_space: AtomicU8,
    pub(crate) spatial_amount: AtomicU32,
    pub(crate) spatial_bass: AtomicU32,
    pub(crate) spatial_crossfeed_delay: AtomicU32,
    pub(crate) spatial_crossfeed_tone: AtomicU32,
    pub(crate) spatial_wide_focus: AtomicU32,
    pub(crate) spatial_wide_center: AtomicU32,
    pub(crate) spatial_room_decay: AtomicU32,
    pub(crate) spatial_room_damping: AtomicU32,
    pub(crate) spatial_room_width: AtomicU32,
    pub(crate) spatial_room_diffusion: AtomicU32,
    pub(crate) spatial_three_rate: AtomicU32,
    pub(crate) spatial_three_sway: AtomicU32,
    pub(crate) spatial_three_air: AtomicU32,
    pub(crate) spatial_three_elevation: AtomicU32,
    pub(crate) spatial_three_depth: AtomicU32,
    pub(crate) spatial_binaural_angle: AtomicU32,
    pub(crate) spatial_binaural_depth: AtomicU32,
    pub(crate) spatial_upmix_width: AtomicU32,
    pub(crate) spatial_upmix_height: AtomicU32,
    pub(crate) spatial_upmix_depth: AtomicU32,
    pub(crate) spatial_concert_width: AtomicU32,
    pub(crate) spatial_concert_height: AtomicU32,
    pub(crate) spatial_concert_depth: AtomicU32,
    pub(crate) spatial_orbit_pattern: AtomicU8,
    pub(crate) spatial_eight_d_rate: AtomicU32,
    pub(crate) spatial_eight_d_depth: AtomicU32,
    pub(crate) spatial_eight_d_room: AtomicU32,
    pub(crate) dynamics_enabled: AtomicBool,
    pub(crate) dynamics_mode: AtomicU8,
    pub(crate) dynamics_amount: AtomicU32,
    pub(crate) dynamics_limiter: AtomicBool,
    pub(crate) bass_enabled: AtomicBool,
    pub(crate) bass_boost: AtomicU32,
    pub(crate) bass_mono: AtomicU32,
    pub(crate) output_enabled: AtomicBool,
    pub(crate) output_balance: AtomicU32,
    pub(crate) output_mono: AtomicBool,
    pub(crate) output_swap: AtomicBool,
    pub(crate) output_sub_cutoff: AtomicU32,
    pub(crate) output_sub_gain: AtomicU32,
    pub(crate) output_limiter: AtomicBool,
    pub(crate) preamp: AtomicU32,
    pub(crate) nbands: AtomicUsize,
    pub(crate) bands: [BandShared; MAX_BANDS],
    pub(crate) ring: Mutex<Ring>,
    pub(crate) state: AtomicU32,
    pub(crate) error: Mutex<Option<String>>,
    pub(crate) underruns: AtomicU64,
    /// Current dynamics gain reduction in dB.
    pub(crate) gain_reduction: AtomicU32,
    /// Smoothed side-to-total energy ratio of the output (0 mono .. 1 anti-phase).
    pub(crate) stereo_width: AtomicU32,
    /// Smoothed left-minus-right energy balance (-1 left .. 1 right).
    pub(crate) pan_balance: AtomicU32,
    /// Current 8D orbit position and whether the 8D mode is running.
    pub(crate) orbit_x: AtomicU32,
    pub(crate) orbit_z: AtomicU32,
    pub(crate) orbit_on: AtomicBool,
    /// End-to-end diagnostics for the UI and the smoke test.
    pub(crate) in_frames: AtomicU64,
    pub(crate) in_peak: AtomicU32,
    pub(crate) out_peak: AtomicU32,
    /// Loudest peak played since the UI last read it; lets a meter cover the whole interval between reads.
    pub(crate) out_peak_window: AtomicU32,
    /// RMS level of the last played block, linear amplitude.
    pub(crate) out_rms: AtomicU32,
    /// The rate the bands are filtered at, in Hz; 0 before the first block.
    pub(crate) rate: AtomicU32,
    /// Smoothed output spectrum, one 0..1 level per bar.
    pub(crate) spectrum: [AtomicU32; SPECTRUM_BARS],
}

impl Shared {
    pub(crate) fn new() -> Self {
        let spatial = Spatial::default();
        let dynamics = Dynamics::default();
        let bass = Bass::default();
        let output = Output::default();
        Shared {
            version: AtomicU32::new(1),
            bypass: AtomicBool::new(false),
            spatial_enabled: AtomicBool::new(false),
            spatial_mode: AtomicU8::new(spatial.mode.as_u8()),
            spatial_space: AtomicU8::new(spatial.space.as_u8()),
            spatial_amount: AtomicU32::new(spatial.amount.to_bits()),
            spatial_bass: AtomicU32::new(spatial.bass_cutoff.to_bits()),
            spatial_crossfeed_delay: AtomicU32::new(spatial.crossfeed_delay_ms.to_bits()),
            spatial_crossfeed_tone: AtomicU32::new(spatial.crossfeed_tone_hz.to_bits()),
            spatial_wide_focus: AtomicU32::new(spatial.wide_focus_hz.to_bits()),
            spatial_wide_center: AtomicU32::new(spatial.wide_center.to_bits()),
            spatial_room_decay: AtomicU32::new(spatial.room_decay.to_bits()),
            spatial_room_damping: AtomicU32::new(spatial.room_damping.to_bits()),
            spatial_room_width: AtomicU32::new(spatial.room_width.to_bits()),
            spatial_room_diffusion: AtomicU32::new(spatial.room_diffusion.to_bits()),
            spatial_three_rate: AtomicU32::new(spatial.three_d_rate_hz.to_bits()),
            spatial_three_sway: AtomicU32::new(spatial.three_d_sway.to_bits()),
            spatial_three_air: AtomicU32::new(spatial.three_d_air.to_bits()),
            spatial_three_elevation: AtomicU32::new(spatial.three_d_elevation.to_bits()),
            spatial_three_depth: AtomicU32::new(spatial.three_d_depth.to_bits()),
            spatial_binaural_angle: AtomicU32::new(spatial.binaural_angle.to_bits()),
            spatial_binaural_depth: AtomicU32::new(spatial.binaural_depth.to_bits()),
            spatial_upmix_width: AtomicU32::new(spatial.upmix_width.to_bits()),
            spatial_upmix_height: AtomicU32::new(spatial.upmix_height.to_bits()),
            spatial_upmix_depth: AtomicU32::new(spatial.upmix_depth.to_bits()),
            spatial_concert_width: AtomicU32::new(spatial.concert_width.to_bits()),
            spatial_concert_height: AtomicU32::new(spatial.concert_height.to_bits()),
            spatial_concert_depth: AtomicU32::new(spatial.concert_depth.to_bits()),
            spatial_orbit_pattern: AtomicU8::new(spatial.orbit_pattern.as_u8()),
            spatial_eight_d_rate: AtomicU32::new(spatial.eight_d_rate_hz.to_bits()),
            spatial_eight_d_depth: AtomicU32::new(spatial.eight_d_depth.to_bits()),
            spatial_eight_d_room: AtomicU32::new(spatial.eight_d_room.to_bits()),
            dynamics_enabled: AtomicBool::new(dynamics.enabled),
            dynamics_mode: AtomicU8::new(dynamics.mode.as_u8()),
            dynamics_amount: AtomicU32::new(dynamics.amount.to_bits()),
            dynamics_limiter: AtomicBool::new(dynamics.limiter),
            bass_enabled: AtomicBool::new(bass.enabled),
            bass_boost: AtomicU32::new(bass.boost_db.to_bits()),
            bass_mono: AtomicU32::new(bass.mono_below_hz.to_bits()),
            output_enabled: AtomicBool::new(output.enabled),
            output_balance: AtomicU32::new(output.balance.to_bits()),
            output_mono: AtomicBool::new(output.mono),
            output_swap: AtomicBool::new(output.swap),
            output_sub_cutoff: AtomicU32::new(output.sub_cutoff_hz.to_bits()),
            output_sub_gain: AtomicU32::new(output.sub_gain_db.to_bits()),
            output_limiter: AtomicBool::new(output.limiter),
            preamp: AtomicU32::new(0),
            nbands: AtomicUsize::new(0),
            bands: std::array::from_fn(|_| BandShared::new()),
            ring: Mutex::new(Ring::new(RING_FRAMES)),
            state: AtomicU32::new(0),
            error: Mutex::new(None),
            underruns: AtomicU64::new(0),
            gain_reduction: AtomicU32::new(0),
            stereo_width: AtomicU32::new(0),
            pan_balance: AtomicU32::new(0),
            orbit_x: AtomicU32::new(0),
            orbit_z: AtomicU32::new(0),
            orbit_on: AtomicBool::new(false),
            in_frames: AtomicU64::new(0),
            in_peak: AtomicU32::new(0),
            out_peak: AtomicU32::new(0),
            out_peak_window: AtomicU32::new(0),
            out_rms: AtomicU32::new(0),
            rate: AtomicU32::new(0),
            spectrum: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
    /// Stops reporting the engine as running and keeps the reason.
    pub(crate) fn fail(&self, error: String) {
        eprintln!("refect: {error}");
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(error);
        self.state.store(2, Release);
    }

    /// Captured frames that wait for playback.
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn queued(&self) -> usize {
        self.ring().len
    }

    /// Drops the oldest captured frames until `frames` are left.
    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn trim(&self, frames: usize) {
        let mut ring = self.ring();
        let extra = ring.len.saturating_sub(frames);
        ring.r = (ring.r + extra) % ring.cap;
        ring.len -= extra;
    }

    /// Queues a captured block for playback.
    pub(crate) fn capture(&self, l: &[f32], r: &[f32]) {
        self.in_frames.fetch_add(l.len() as u64, Relaxed);
        self.in_peak.store(peak(l, r).to_bits(), Relaxed);
        self.ring().push(l, r);
    }

    fn ring(&self) -> MutexGuard<'_, Ring> {
        self.ring.lock().unwrap_or_else(|poisoned| {
            eprintln!("refect: a thread panicked while it used the captured audio");
            self.ring.clear_poison();
            poisoned.into_inner()
        })
    }

    /// Counts one audible gap.
    pub(crate) fn underrun(&self) {
        self.underruns.fetch_add(1, Relaxed);
    }
}

/// Reports a panic of the audio thread.
pub(crate) struct Running(pub(crate) Arc<Shared>);

impl Drop for Running {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.fail(failed("thread", "it panicked"));
        }
    }
}

fn peak(l: &[f32], r: &[f32]) -> f32 {
    l.iter().chain(r).fold(0.0, |acc, x| acc.max(x.abs()))
}

impl Shared {
    pub fn set_preset(&self, p: &Preset) {
        let sh = self;
        let n = p.bands.len().min(MAX_BANDS);
        for (i, b) in p.bands.iter().take(n).enumerate() {
            sh.bands[i].store(b);
        }
        sh.nbands.store(n, Relaxed);
        sh.preamp.store(p.preamp.to_bits(), Relaxed);
        sh.version.fetch_add(1, Release);
    }

    pub fn set_band(&self, i: usize, b: &Band) {
        if let Some(slot) = self.bands.get(i) {
            slot.store(b);
            self.version.fetch_add(1, Release);
        }
    }

    pub fn set_preamp(&self, db: f32) {
        self.preamp.store(db.to_bits(), Relaxed);
        self.version.fetch_add(1, Release);
    }

    /// Sets the spatial stage; the audio thread picks it up on its next block.
    pub fn set_spatial(&self, spatial: &Spatial) {
        self.spatial_enabled.store(spatial.enabled, Relaxed);
        self.spatial_mode.store(spatial.mode.as_u8(), Relaxed);
        self.spatial_space.store(spatial.space.as_u8(), Relaxed);
        self.spatial_amount.store(spatial.amount.to_bits(), Relaxed);
        self.spatial_bass.store(spatial.bass_cutoff.to_bits(), Relaxed);
        self.spatial_crossfeed_delay.store(spatial.crossfeed_delay_ms.to_bits(), Relaxed);
        self.spatial_crossfeed_tone.store(spatial.crossfeed_tone_hz.to_bits(), Relaxed);
        self.spatial_wide_focus.store(spatial.wide_focus_hz.to_bits(), Relaxed);
        self.spatial_wide_center.store(spatial.wide_center.to_bits(), Relaxed);
        self.spatial_room_decay.store(spatial.room_decay.to_bits(), Relaxed);
        self.spatial_room_damping.store(spatial.room_damping.to_bits(), Relaxed);
        self.spatial_room_width.store(spatial.room_width.to_bits(), Relaxed);
        self.spatial_room_diffusion.store(spatial.room_diffusion.to_bits(), Relaxed);
        self.spatial_three_rate.store(spatial.three_d_rate_hz.to_bits(), Relaxed);
        self.spatial_three_sway.store(spatial.three_d_sway.to_bits(), Relaxed);
        self.spatial_three_air.store(spatial.three_d_air.to_bits(), Relaxed);
        self.spatial_three_elevation.store(spatial.three_d_elevation.to_bits(), Relaxed);
        self.spatial_three_depth.store(spatial.three_d_depth.to_bits(), Relaxed);
        self.spatial_binaural_angle.store(spatial.binaural_angle.to_bits(), Relaxed);
        self.spatial_binaural_depth.store(spatial.binaural_depth.to_bits(), Relaxed);
        self.spatial_upmix_width.store(spatial.upmix_width.to_bits(), Relaxed);
        self.spatial_upmix_height.store(spatial.upmix_height.to_bits(), Relaxed);
        self.spatial_upmix_depth.store(spatial.upmix_depth.to_bits(), Relaxed);
        self.spatial_concert_width.store(spatial.concert_width.to_bits(), Relaxed);
        self.spatial_concert_height.store(spatial.concert_height.to_bits(), Relaxed);
        self.spatial_concert_depth.store(spatial.concert_depth.to_bits(), Relaxed);
        self.spatial_orbit_pattern.store(spatial.orbit_pattern.as_u8(), Relaxed);
        self.spatial_eight_d_rate.store(spatial.eight_d_rate_hz.to_bits(), Relaxed);
        self.spatial_eight_d_depth.store(spatial.eight_d_depth.to_bits(), Relaxed);
        self.spatial_eight_d_room.store(spatial.eight_d_room.to_bits(), Relaxed);
        self.version.fetch_add(1, Release);
    }

    fn spatial_config(&self) -> Spatial {
        let mut spatial = Spatial {
            enabled: self.spatial_enabled.load(Relaxed),
            mode: SpatialMode::from_u8(self.spatial_mode.load(Relaxed)),
            space: SpatialSpace::from_u8(self.spatial_space.load(Relaxed)),
            amount: f32::from_bits(self.spatial_amount.load(Relaxed)),
            bass_cutoff: f32::from_bits(self.spatial_bass.load(Relaxed)),
            crossfeed_delay_ms: f32::from_bits(self.spatial_crossfeed_delay.load(Relaxed)),
            crossfeed_tone_hz: f32::from_bits(self.spatial_crossfeed_tone.load(Relaxed)),
            wide_focus_hz: f32::from_bits(self.spatial_wide_focus.load(Relaxed)),
            wide_center: f32::from_bits(self.spatial_wide_center.load(Relaxed)),
            room_decay: f32::from_bits(self.spatial_room_decay.load(Relaxed)),
            room_damping: f32::from_bits(self.spatial_room_damping.load(Relaxed)),
            room_width: f32::from_bits(self.spatial_room_width.load(Relaxed)),
            room_diffusion: f32::from_bits(self.spatial_room_diffusion.load(Relaxed)),
            three_d_rate_hz: f32::from_bits(self.spatial_three_rate.load(Relaxed)),
            three_d_sway: f32::from_bits(self.spatial_three_sway.load(Relaxed)),
            three_d_air: f32::from_bits(self.spatial_three_air.load(Relaxed)),
            three_d_elevation: f32::from_bits(self.spatial_three_elevation.load(Relaxed)),
            three_d_depth: f32::from_bits(self.spatial_three_depth.load(Relaxed)),
            binaural_angle: f32::from_bits(self.spatial_binaural_angle.load(Relaxed)),
            binaural_depth: f32::from_bits(self.spatial_binaural_depth.load(Relaxed)),
            upmix_width: f32::from_bits(self.spatial_upmix_width.load(Relaxed)),
            upmix_height: f32::from_bits(self.spatial_upmix_height.load(Relaxed)),
            upmix_depth: f32::from_bits(self.spatial_upmix_depth.load(Relaxed)),
            concert_width: f32::from_bits(self.spatial_concert_width.load(Relaxed)),
            concert_height: f32::from_bits(self.spatial_concert_height.load(Relaxed)),
            concert_depth: f32::from_bits(self.spatial_concert_depth.load(Relaxed)),
            orbit_pattern: OrbitPattern::from_u8(self.spatial_orbit_pattern.load(Relaxed)),
            eight_d_rate_hz: f32::from_bits(self.spatial_eight_d_rate.load(Relaxed)),
            eight_d_depth: f32::from_bits(self.spatial_eight_d_depth.load(Relaxed)),
            eight_d_room: f32::from_bits(self.spatial_eight_d_room.load(Relaxed)),
        };
        spatial.sanitize();
        spatial
    }

    /// Sets the dynamics stage; the audio thread picks it up on its next block.
    pub fn set_dynamics(&self, dynamics: &Dynamics) {
        self.dynamics_enabled.store(dynamics.enabled, Relaxed);
        self.dynamics_mode.store(dynamics.mode.as_u8(), Relaxed);
        self.dynamics_amount.store(dynamics.amount.to_bits(), Relaxed);
        self.dynamics_limiter.store(dynamics.limiter, Relaxed);
        self.version.fetch_add(1, Release);
    }

    /// Sets the bass stage; the audio thread picks it up on its next block.
    pub fn set_bass(&self, bass: &Bass) {
        self.bass_enabled.store(bass.enabled, Relaxed);
        self.bass_boost.store(bass.boost_db.to_bits(), Relaxed);
        self.bass_mono.store(bass.mono_below_hz.to_bits(), Relaxed);
        self.version.fetch_add(1, Release);
    }

    fn dynamics_config(&self) -> Dynamics {
        let mut dynamics = Dynamics {
            enabled: self.dynamics_enabled.load(Relaxed),
            mode: DynamicsMode::from_u8(self.dynamics_mode.load(Relaxed)),
            amount: f32::from_bits(self.dynamics_amount.load(Relaxed)),
            limiter: self.dynamics_limiter.load(Relaxed),
        };
        dynamics.sanitize();
        dynamics
    }

    /// Sets the final output stage; the audio thread picks it up on its next block.
    pub fn set_output_stage(&self, output: &Output) {
        self.output_enabled.store(output.enabled, Relaxed);
        self.output_balance.store(output.balance.to_bits(), Relaxed);
        self.output_mono.store(output.mono, Relaxed);
        self.output_swap.store(output.swap, Relaxed);
        self.output_sub_cutoff.store(output.sub_cutoff_hz.to_bits(), Relaxed);
        self.output_sub_gain.store(output.sub_gain_db.to_bits(), Relaxed);
        self.output_limiter.store(output.limiter, Relaxed);
        self.version.fetch_add(1, Release);
    }

    fn output_stage_config(&self) -> Output {
        let mut output = Output {
            enabled: self.output_enabled.load(Relaxed),
            balance: f32::from_bits(self.output_balance.load(Relaxed)),
            mono: self.output_mono.load(Relaxed),
            swap: self.output_swap.load(Relaxed),
            sub_cutoff_hz: f32::from_bits(self.output_sub_cutoff.load(Relaxed)),
            sub_gain_db: f32::from_bits(self.output_sub_gain.load(Relaxed)),
            limiter: self.output_limiter.load(Relaxed),
        };
        output.sanitize();
        output
    }

    fn bass_config(&self) -> Bass {
        let mut bass = Bass {
            enabled: self.bass_enabled.load(Relaxed),
            boost_db: f32::from_bits(self.bass_boost.load(Relaxed)),
            mono_below_hz: f32::from_bits(self.bass_mono.load(Relaxed)),
        };
        bass.sanitize();
        bass
    }

    pub fn set_bypass(&self, bypass: bool) {
        self.bypass.store(bypass, Relaxed);
        self.version.fetch_add(1, Release);
    }

    /// Current dynamics gain reduction in dB.
    pub fn gain_reduction(&self) -> f32 {
        f32::from_bits(self.gain_reduction.load(Relaxed)).max(0.0)
    }

    /// Smoothed stereo side energy share in 0..1.
    pub fn stereo_width(&self) -> f32 {
        f32::from_bits(self.stereo_width.load(Relaxed)).clamp(0.0, 1.0)
    }

    /// Smoothed left-minus-right energy balance: -1 left, 0 centre, +1 right.
    pub fn pan_balance(&self) -> f32 {
        f32::from_bits(self.pan_balance.load(Relaxed)).clamp(-1.0, 1.0)
    }

    /// Current 8D orbit position, or None when another spatial mode is running.
    pub fn orbit(&self) -> Option<(f32, f32)> {
        self.orbit_on.load(Relaxed).then(|| {
            (f32::from_bits(self.orbit_x.load(Relaxed)).clamp(-1.0, 1.0), f32::from_bits(self.orbit_z.load(Relaxed)).clamp(-1.0, 1.0))
        })
    }

    pub fn status(&self) -> Status {
        let sh = self;
        Status {
            state: sh.state.load(Acquire),
            error: sh.error.lock().unwrap_or_else(|e| e.into_inner()).clone(),
            underruns: sh.underruns.load(Relaxed),
        }
    }

    /// The loudest peak played since the last call, in linear amplitude.
    pub fn take_out_peak(&self) -> f32 {
        let bits = self.out_peak_window.swap(0, Relaxed);
        f32::from_bits(bits).max(0.0)
    }

    /// RMS level of the last played block, linear amplitude.
    pub fn rms(&self) -> f32 {
        f32::from_bits(self.out_rms.load(Relaxed)).max(0.0)
    }

    /// Frames captured so far, and the peak level of the last captured / played block.
    pub fn levels(&self) -> Levels {
        let sh = self;
        Levels {
            frames: sh.in_frames.load(Relaxed),
            in_peak: f32::from_bits(sh.in_peak.load(Relaxed)),
            out_peak: f32::from_bits(sh.out_peak.load(Relaxed)),
        }
    }

    /// The rate the bands are filtered at, in Hz; 0 before the engine runs.
    pub fn rate(&self) -> u32 {
        self.rate.load(Relaxed)
    }

    /// Current output spectrum levels (0..1, log frequency from low to high).
    pub fn spectrum(&self) -> [f32; SPECTRUM_BARS] {
        std::array::from_fn(|i| f32::from_bits(self.spectrum[i].load(Relaxed)))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Levels {
    pub frames: u64,
    pub in_peak: f32,
    pub out_peak: f32,
}

/// Equalizes captured audio for the playback stream.
pub(crate) struct Processor {
    pub(crate) shared: Arc<Shared>,
    rate: f32,
    seen: u32,
    bypass: bool,
    preamp: f32,
    nbands: usize,
    coeffs: [Biquad; MAX_BANDS],
    z: [[f32; 2]; MAX_BANDS * CHANNELS],
    dynamics: DynamicsProcessor,
    bass: BassProcessor,
    spatial: SpatialProcessor,
    output_stage: OutputProcessor,
    pub(crate) l: Vec<f32>,
    pub(crate) r: Vec<f32>,
    analyzer: Analyzer,
    /// Smoothed output power for the UI level meter, over roughly 300 ms.
    rms_power: f32,
    /// Smoothed stereo width indicator, over roughly 300 ms.
    width_smoothed: f32,
    balance_smoothed: f32,
}

impl Processor {
    /// `rate` is the sample rate of the audio, in Hz.
    pub(crate) fn new(shared: Arc<Shared>, rate: f32) -> Processor {
        shared.rate.store(rate as u32, Relaxed);
        Processor {
            shared,
            rate,
            seen: 0,
            bypass: false,
            preamp: 1.0,
            nbands: 0,
            coeffs: [Biquad::identity(); MAX_BANDS],
            z: [[0.0; 2]; MAX_BANDS * CHANNELS],
            dynamics: DynamicsProcessor::new(rate),
            bass: BassProcessor::new(rate),
            spatial: SpatialProcessor::new(rate),
            output_stage: OutputProcessor::new(rate),
            l: vec![0.0; BLOCK],
            r: vec![0.0; BLOCK],
            analyzer: Analyzer::new(rate),
            rms_power: 0.0,
            width_smoothed: 0.0,
            balance_smoothed: 0.0,
        }
    }

    /// Fills `l` and `r` with the next equalized block; false when captured audio ran out.
    pub(crate) fn play(&mut self, frames: usize) -> bool {
        self.l.resize(frames, 0.0);
        self.r.resize(frames, 0.0);
        let filled = self.shared.ring().pop(&mut self.l, &mut self.r);
        self.finish();
        filled == frames
    }

    /// Fills `l` and `r` with what the filters still hold, and leaves the queue alone.
    #[cfg(windows)]
    pub(crate) fn rest(&mut self, frames: usize) {
        self.l.clear();
        self.l.resize(frames, 0.0);
        self.r.clear();
        self.r.resize(frames, 0.0);
        self.finish();
    }

    fn finish(&mut self) {
        if self.shared.version.load(Acquire) != self.seen {
            self.reload();
        }
        self.process_block();
        self.analyzer.listen(&self.l, &self.r, &self.shared.spectrum);
        let reduction = if self.bypass { 0.0 } else { self.dynamics.reduction_db() };
        self.shared.gain_reduction.store(reduction.to_bits(), Relaxed);
        let played = peak(&self.l, &self.r);
        self.shared.out_peak.store(played.to_bits(), Relaxed);
        if played.is_finite() && played > 0.0 {
            self.shared.out_peak_window.fetch_max(played.to_bits(), Relaxed);
        }
        let energy: f32 = self.l.iter().chain(self.r.iter()).map(|sample| sample * sample).sum();
        let power = energy / (2.0 * self.l.len() as f32);
        let (mut mid_energy, mut side_energy, mut left_energy, mut right_energy) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for (left, right) in self.l.iter().zip(&self.r) {
            let (l, r) = (*left, *right);
            left_energy += l * l;
            right_energy += r * r;
            let mid = (l + r) * 0.5;
            let side = (l - r) * 0.5;
            mid_energy += mid * mid;
            side_energy += side * side;
        }
        let stereo = mid_energy + side_energy;
        let width = if stereo > 1e-12 { (side_energy / stereo).sqrt() } else { 0.0 };
        let total = left_energy + right_energy;
        let balance = if total > 1e-12 { (left_energy - right_energy) / total } else { 0.0 };
        // About 300 ms of output power, so the VU meter does not chase single audio blocks.
        let blend = (self.l.len() as f32 / (self.rate * 0.3)).clamp(0.01, 0.5);
        self.rms_power += (power - self.rms_power) * blend;
        self.width_smoothed += (width - self.width_smoothed) * blend;
        self.balance_smoothed += (balance - self.balance_smoothed) * blend;
        let rms = self.rms_power.max(0.0).sqrt();
        self.shared.out_rms.store(if rms.is_finite() { rms.to_bits() } else { 0 }, Relaxed);
        self.shared
            .stereo_width
            .store(if self.width_smoothed.is_finite() { self.width_smoothed.clamp(0.0, 1.0).to_bits() } else { 0 }, Relaxed);
        self.shared
            .pan_balance
            .store(if self.balance_smoothed.is_finite() { self.balance_smoothed.clamp(-1.0, 1.0).to_bits() } else { 0 }, Relaxed);
        match self.spatial.orbit() {
            Some((x, z)) => {
                self.shared.orbit_x.store(if x.is_finite() { x.clamp(-1.0, 1.0).to_bits() } else { 0 }, Relaxed);
                self.shared.orbit_z.store(if z.is_finite() { z.clamp(-1.0, 1.0).to_bits() } else { 0 }, Relaxed);
                self.shared.orbit_on.store(true, Relaxed);
            }
            None => self.shared.orbit_on.store(false, Relaxed),
        }
    }

    fn reload(&mut self) {
        let sh = &self.shared;
        self.seen = sh.version.load(Acquire);
        self.bypass = sh.bypass.load(Relaxed);
        self.preamp = 10f32.powf(f32::from_bits(sh.preamp.load(Relaxed)).clamp(-36.0, 36.0) / 20.0);
        let n = sh.nbands.load(Relaxed).min(MAX_BANDS);
        self.nbands = n;
        for (i, c) in self.coeffs.iter_mut().enumerate().take(n) {
            let (kind, freq, gain, q) = sh.bands[i].load();
            *c = Biquad::new(kind, freq, gain, q, self.rate);
        }
        // A filter that stops running must not play its old tail when it runs again.
        for (i, z) in self.z.iter_mut().enumerate() {
            let band = i % MAX_BANDS;
            if self.bypass || band >= n || self.coeffs[band].is_identity() {
                *z = [0.0; 2];
            }
        }
        let mut dynamics = sh.dynamics_config();
        let mut bass = sh.bass_config();
        let mut spatial = sh.spatial_config();
        let mut output = sh.output_stage_config();
        if self.bypass {
            dynamics.enabled = false;
            bass.enabled = false;
            spatial.enabled = false;
            output.enabled = false;
        }
        self.dynamics.configure(self.rate, dynamics);
        self.bass.configure(self.rate, bass);
        self.spatial.configure(self.rate, spatial);
        self.output_stage.configure(self.rate, output);
    }

    fn process_block(&mut self) {
        let n = self.l.len();
        if self.bypass || n == 0 {
            return;
        }
        for ch in 0..CHANNELS {
            let buf: &mut [f32] = if ch == 0 { &mut self.l[..] } else { &mut self.r[..] };
            for b in 0..self.nbands {
                let c = self.coeffs[b];
                if c.is_identity() {
                    continue;
                }
                let z = &mut self.z[ch * MAX_BANDS + b];
                for x in buf.iter_mut() {
                    *x = c.process(*x, z);
                }
            }
            if (self.preamp - 1.0).abs() > 1e-6 {
                for x in buf.iter_mut() {
                    *x *= self.preamp;
                }
            }
        }
        self.dynamics.process(&mut self.l[..n], &mut self.r[..n]);
        self.bass.process(&mut self.l[..n], &mut self.r[..n]);
        self.spatial.process(&mut self.l[..n], &mut self.r[..n]);
        self.output_stage.process(&mut self.l[..n], &mut self.r[..n]);
    }
}

/// Turns the newest output into one level per bar.
struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    /// The last `SPECTRUM_WINDOW` mono frames, written in a circle from `next`.
    history: Vec<f32>,
    /// The FFT bin range each bar reads, fixed for the rate.
    ranges: Vec<Option<(usize, usize)>>,
    next: usize,
    unread: usize,
    hann: Vec<f32>,
    input: Vec<f32>,
    bins: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Analyzer {
    fn new(rate: f32) -> Analyzer {
        let fft = RealFftPlanner::new().plan_fft_forward(SPECTRUM_WINDOW);
        let bins = SPECTRUM_WINDOW / 2;
        let bin = |edge: f32| (bar_hz(edge) * SPECTRUM_WINDOW as f32 / rate).round() as usize;
        let ranges = (0..SPECTRUM_BARS)
            .map(|bar| {
                let first = bin(bar as f32 - 0.5);
                let last = bin(bar as f32 + 0.5).min(bins);
                (first <= bins && first <= last).then_some((first, last))
            })
            .collect();
        Analyzer {
            history: vec![0.0; SPECTRUM_WINDOW],
            ranges,
            next: 0,
            unread: 0,
            hann: (0..SPECTRUM_WINDOW)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SPECTRUM_WINDOW as f32).cos())
                .collect(),
            input: fft.make_input_vec(),
            bins: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
        }
    }

    /// Adds output of any length, so that no part of it goes unseen.
    fn listen(&mut self, l: &[f32], r: &[f32], bars: &[AtomicU32; SPECTRUM_BARS]) {
        for (l, r) in l.chunks(SPECTRUM_HOP).zip(r.chunks(SPECTRUM_HOP)) {
            self.update(l, r, bars);
        }
    }

    /// Adds up to one hop and, once enough is new, updates the bars; allocates nothing.
    fn update(&mut self, l: &[f32], r: &[f32], bars: &[AtomicU32; SPECTRUM_BARS]) {
        for (l, r) in l.iter().zip(r) {
            self.history[self.next] = 0.5 * (l + r);
            self.next = (self.next + 1) % SPECTRUM_WINDOW;
        }
        self.unread += l.len();
        if self.unread < SPECTRUM_HOP {
            return;
        }
        let fall = 0.82f32.powf(self.unread as f32 / SPECTRUM_HOP as f32);
        self.unread = 0;
        for (i, x) in self.input.iter_mut().enumerate() {
            *x = self.history[(self.next + i) % SPECTRUM_WINDOW] * self.hann[i];
        }
        self.fft
            .process_with_scratch(&mut self.input, &mut self.bins, &mut self.scratch)
            .expect("the buffers were made by this FFT");
        for (bar, slot) in bars.iter().enumerate() {
            // A bar entirely above half the sample rate has no bins and stays dark.
            let loudest = match self.ranges[bar] {
                Some((first, last)) => self.bins[first..=last].iter().map(|c| c.norm()).fold(0.0, f32::max),
                None => 0.0,
            };
            let db = 20.0 * (loudest * 4.0 / SPECTRUM_WINDOW as f32).max(1e-5).log10();
            let level = ((db + 54.0) / 54.0).clamp(0.0, 1.0);
            let before = f32::from_bits(slot.load(Relaxed));
            slot.store(level.max(before * fall + level * (1.0 - fall)).to_bits(), Relaxed);
        }
    }
}

/// The centre frequency of a spectrum bar. The bars divide the chart's 20 Hz to
/// 20 kHz logarithmic axis into equal bands, so the first spans 20-27 Hz and the
/// last 15-20 kHz.
fn bar_hz(position: f32) -> f32 {
    20.0 * 1000f32.powf((position + 0.5) / SPECTRUM_BARS as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use refect_dsp::SAMPLE_RATE;

    #[test]
    fn a_panic_of_the_audio_thread_is_reported_and_leaves_the_audio_usable() {
        let shared = Arc::new(Shared::new());
        shared.state.store(1, Release);
        let engine = shared.clone();
        let ended = thread::spawn(move || {
            let _running = Running(engine.clone());
            let _ring = engine.ring();
            panic!("a test panic");
        });
        assert!(ended.join().is_err());
        let status = shared.status();
        assert!(status.state == 2 && status.error.unwrap().contains("panicked"));
        assert!(shared.ring.is_poisoned());
        shared.capture(&[1.0], &[1.0]);
        assert!(!shared.ring.is_poisoned(), "one panic is reported once");
    }

    #[test]
    fn ring_keeps_the_newest_audio_and_pads_with_silence() {
        let mut ring = Ring::new(4);
        ring.push(&[1.0, 2.0, 3.0], &[10.0, 20.0, 30.0]);
        let (mut l, mut r) = (vec![0.0; 5], vec![0.0; 5]);
        let got = ring.pop(&mut l, &mut r);
        assert_eq!(got, 3);
        assert_eq!(&l[..3], &[1.0, 2.0, 3.0]);
        assert_eq!(&l[3..], &[0.0, 0.0]);
        assert_eq!(ring.len, 0);
        // overflow drops the oldest frame
        ring.push(&[1.0, 2.0, 3.0, 4.0, 5.0], &[1.0, 2.0, 3.0, 4.0, 5.0]);
        let (mut l, mut r) = (vec![0.0; 8], vec![0.0; 8]);
        assert_eq!(ring.pop(&mut l, &mut r), 4);
        assert_eq!(l, vec![2.0, 3.0, 4.0, 5.0, 0.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    #[cfg(any(windows, target_os = "linux"))]
    fn trim_drops_the_oldest_backlog_and_keeps_the_newest_audio() {
        let shared = Shared::new();
        shared.capture(&[1.0; 8], &[10.0; 8]);
        assert_eq!(shared.queued(), 8);
        shared.trim(3);
        assert_eq!(shared.queued(), 3);
        let (mut l, mut r) = (vec![0.0; 3], vec![0.0; 3]);
        assert_eq!(shared.ring().pop(&mut l, &mut r), 3);
        assert_eq!(l, vec![1.0; 3]);
        assert_eq!(r, vec![10.0; 3]);
    }

    #[test]
    fn bypass_takes_effect_on_the_next_block() {
        let shared = Arc::new(Shared::new());
        shared.set_preset(&Preset { name: String::new(), preamp: -6.0, bands: Vec::new(), chain: None });
        let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
        let block = [0.5f32; 64];
        shared.capture(&block, &block);
        processor.play(64);
        assert!((processor.l[0] - 0.5 * 10f32.powf(-0.3)).abs() < 1e-4);
        shared.set_bypass(true);
        shared.capture(&block, &block);
        processor.play(64);
        assert_eq!(processor.l, block);
    }

    #[test]
    fn spatial_stage_follows_shared_and_processes_after_eq() {
        let shared = Arc::new(Shared::new());
        shared.set_preset(&Preset { name: String::new(), preamp: 0.0, bands: Vec::new(), chain: None });
        let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
        shared.capture(&[0.1f32; 64], &[-0.1f32; 64]);
        processor.play(64);
        assert!((processor.l[0] - 0.1).abs() < 1e-5);
        shared.set_spatial(&refect_dsp::spatial::Spatial {
            enabled: true,
            mode: refect_dsp::spatial::SpatialMode::Wide,
            amount: 100.0,
            bass_cutoff: 0.0,
            space: refect_dsp::spatial::SpatialSpace::SmallRoom,
            ..Default::default()
        });
        // A high-frequency side signal sits above Wide's focus filter and is widened by the full +120%.
        let high: [f32; 4096] = std::array::from_fn(|i| if i % 2 == 0 { 0.1 } else { -0.1 });
        let low: [f32; 4096] = high.map(|x| -x);
        shared.capture(&high, &low);
        processor.play(4096);
        assert!((processor.l[4095] + 0.22).abs() < 3e-3, "{}", processor.l[4095]);
        assert!((processor.r[4095] - 0.22).abs() < 3e-3, "{}", processor.r[4095]);
    }

    #[test]
    fn precise_spatial_fields_round_trip_through_shared() {
        let shared = Shared::new();
        let want = refect_dsp::spatial::Spatial {
            enabled: true,
            mode: refect_dsp::spatial::SpatialMode::ThreeD,
            amount: 73.0,
            bass_cutoff: 180.0,
            space: refect_dsp::spatial::SpatialSpace::Cathedral,
            crossfeed_delay_ms: 0.65,
            crossfeed_tone_hz: 1_250.0,
            wide_focus_hz: 320.0,
            wide_center: 118.0,
            room_decay: 145.0,
            room_damping: 35.0,
            room_width: 128.0,
            room_diffusion: 133.0,
            three_d_rate_hz: 0.24,
            three_d_sway: 62.0,
            three_d_air: 71.0,
            three_d_elevation: 117.0,
            three_d_depth: 88.0,
            binaural_angle: 42.0,
            binaural_depth: 136.0,
            upmix_width: 144.0,
            upmix_height: 77.0,
            upmix_depth: 121.0,
            concert_width: 157.0,
            concert_height: 104.0,
            concert_depth: 93.0,
            orbit_pattern: refect_dsp::spatial::OrbitPattern::Figure8,
            eight_d_rate_hz: 0.33,
            eight_d_depth: 142.0,
            eight_d_room: 58.0,
        };
        shared.set_spatial(&want);
        let got = shared.spatial_config();
        assert_eq!(got.enabled, want.enabled);
        assert_eq!(got.mode, want.mode);
        assert_eq!(got.space, want.space);
        assert_eq!(got.orbit_pattern, want.orbit_pattern);
        for (a, b, name) in [
            (got.amount, want.amount, "amount"),
            (got.bass_cutoff, want.bass_cutoff, "bass"),
            (got.crossfeed_delay_ms, want.crossfeed_delay_ms, "delay"),
            (got.crossfeed_tone_hz, want.crossfeed_tone_hz, "tone"),
            (got.wide_focus_hz, want.wide_focus_hz, "focus"),
            (got.wide_center, want.wide_center, "center"),
            (got.room_decay, want.room_decay, "decay"),
            (got.room_damping, want.room_damping, "damping"),
            (got.room_width, want.room_width, "width"),
            (got.room_diffusion, want.room_diffusion, "diffusion"),
            (got.three_d_rate_hz, want.three_d_rate_hz, "speed"),
            (got.three_d_sway, want.three_d_sway, "sway"),
            (got.three_d_air, want.three_d_air, "air"),
            (got.three_d_elevation, want.three_d_elevation, "elevation"),
            (got.three_d_depth, want.three_d_depth, "3d depth"),
            (got.binaural_angle, want.binaural_angle, "binaural angle"),
            (got.binaural_depth, want.binaural_depth, "binaural depth"),
            (got.upmix_width, want.upmix_width, "upmix width"),
            (got.upmix_height, want.upmix_height, "upmix height"),
            (got.upmix_depth, want.upmix_depth, "upmix depth"),
            (got.concert_width, want.concert_width, "concert width"),
            (got.concert_height, want.concert_height, "concert height"),
            (got.concert_depth, want.concert_depth, "concert depth"),
            (got.eight_d_rate_hz, want.eight_d_rate_hz, "8d rate"),
            (got.eight_d_depth, want.eight_d_depth, "8d depth"),
            (got.eight_d_room, want.eight_d_room, "8d room"),
        ] {
            assert!((a - b).abs() < 1e-4, "{name}: {a} vs {b}");
        }
    }

    #[test]
    fn every_tone_lights_its_own_bar_at_any_block_size() {
        for frames in [256, 1024, 2048] {
            for step in 0..60 {
                let hz = 20.0 * 1000f32.powf(step as f32 / 59.0);
                let shared = Arc::new(Shared::new());
                let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
                let tone: Vec<f32> = (0..2048 * 4)
                    .map(|i| 0.4 * (std::f32::consts::TAU * hz * i as f32 / SAMPLE_RATE as f32).sin())
                    .collect();
                for block in tone.chunks(frames) {
                    shared.capture(block, block);
                    processor.play(frames);
                }
                let bars = shared.spectrum();
                let brightest = (0..SPECTRUM_BARS).max_by(|&a, &b| bars[a].total_cmp(&bars[b])).unwrap();
                assert!(bars[brightest] > 0.7, "{hz} Hz in blocks of {frames}: {bars:?}");
                let position = (hz / 20.0).ln() / 1000f32.ln() * SPECTRUM_BARS as f32 - 0.5;
                assert!((brightest as f32 - position).abs() < 2.0, "{hz} Hz lit bar {brightest}, not {position}");
            }
        }
    }

    #[test]
    fn a_headset_rate_below_the_highest_bar_is_safe() {
        let shared = Arc::new(Shared::new());
        let mut processor = Processor::new(shared.clone(), 16_000.0);
        let tone: Vec<f32> = (0..2048).map(|i| 0.4 * (std::f32::consts::TAU * 7_900.0 * i as f32 / 16_000.0).sin()).collect();
        shared.capture(&tone, &tone);
        assert!(processor.play(2048));
        let above = |bar: usize| bar_hz(bar as f32 - 0.5) > 8_010.0;
        assert!((0..SPECTRUM_BARS).filter(|&bar| above(bar)).count() > 1);
        assert!((0..SPECTRUM_BARS).all(|bar| !above(bar) || shared.spectrum()[bar] == 0.0));
    }

    #[test]
    fn a_sound_early_in_a_long_block_still_shows() {
        let shared = Arc::new(Shared::new());
        let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
        let block: Vec<f32> = (0..BLOCK)
            .map(|i| if i < BLOCK / 2 { 0.4 * (std::f32::consts::TAU * 1000.0 * i as f32 / SAMPLE_RATE as f32).sin() } else { 0.0 })
            .collect();
        shared.capture(&block, &block);
        processor.play(BLOCK);
        assert!(shared.spectrum().into_iter().fold(0.0, f32::max) > 0.4);
    }

    #[test]
    fn a_filter_that_was_off_starts_without_its_old_tail() {
        let band = |kind| Preset { name: String::new(), preamp: 0.0, bands: vec![Band::new(100.0, 12.0, 5.0, kind)], chain: None };
        let turn_off: [fn(&Shared, &Preset); 2] = [|s, _| s.set_bypass(true), |s, silent| s.set_preset(silent)];
        for off in turn_off {
            let shared = Arc::new(Shared::new());
            shared.set_preset(&band(BandKind::Peaking));
            let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
            shared.capture(&[0.5; 256], &[0.5; 256]);
            processor.play(256);
            off(&shared, &band(BandKind::Off));
            processor.play(256);
            shared.set_bypass(false);
            shared.set_preset(&band(BandKind::Peaking));
            processor.play(256);
            assert!(processor.l.iter().all(|&x| x == 0.0));
        }
    }

    #[test]
    fn the_bars_fall_at_the_same_speed_at_any_block_size() {
        let after_silence = |frames: usize| {
            let shared = Arc::new(Shared::new());
            let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
            shared.spectrum[10].store(1f32.to_bits(), Relaxed);
            (0..8192 / frames).for_each(|_| _ = processor.play(frames));
            shared.spectrum()[10]
        };
        assert!((after_silence(256) - after_silence(2048)).abs() < 1e-3);
    }

    #[test]
    fn pan_balance_follows_the_louder_side_and_returns_to_centre() {
        let shared = Arc::new(Shared::new());
        shared.set_preset(&Preset { name: String::new(), preamp: 0.0, bands: Vec::new(), chain: None });
        let mut processor = Processor::new(shared.clone(), SAMPLE_RATE as f32);
        for _ in 0..16 {
            shared.capture(&[0.1; 4_096], &[0.0; 4_096]);
            processor.play(4_096);
        }
        assert!(shared.pan_balance() > 0.95, "a left-only signal should read left: {}", shared.pan_balance());
        for _ in 0..16 {
            shared.capture(&[0.1; 4_096], &[0.1; 4_096]);
            processor.play(4_096);
        }
        assert!(shared.pan_balance().abs() < 0.02, "a centred signal should read centre: {}", shared.pan_balance());
        assert!(shared.stereo_width() < 0.02, "a centred signal should read mono width: {}", shared.stereo_width());
        for _ in 0..16 {
            shared.capture(&[0.0; 4_096], &[0.1; 4_096]);
            processor.play(4_096);
        }
        assert!(shared.pan_balance() < -0.95, "a right-only signal should read right: {}", shared.pan_balance());
    }
}
