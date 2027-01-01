//! The two WASAPI streams: a muted output's loopback, and playback that follows its clock.

use super::{silenced, system};
use crate::devices::settle;
use crate::engine::{BLOCK, CHANNELS, Processor, Shared, failed};
use refect_dsp::SAMPLE_RATE;
use windows::Win32::Foundation::{HANDLE, WAIT_FAILED};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY, AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_EVENTCALLBACK,
    AUDCLNT_STREAMFLAGS_LOOPBACK, AUDCLNT_STREAMFLAGS_RATEADJUST, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, ENDPOINT_HARDWARE_SUPPORT_MUTE,
    IAudioCaptureClient, IAudioClient, IAudioClockAdjustment, IAudioRenderClient, WAVEFORMATEX,
};
use windows::Win32::Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT;
use windows::Win32::System::Com::{CLSCTX_ALL, CoTaskMemFree};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use std::time::{Duration, Instant};
use windows::core::{Error, Owned, Result as WinResult};

/// Captured audio kept queued: 30 ms, so that one late packet of 10 ms leaves no gap.
const QUEUE_MS: usize = 30;
/// The queue length at which the backlog is dropped, so that a stall adds no lasting delay.
const BACKLOG_MULTIPLIER: usize = 3;
/// The fewest frames to keep in the output's buffer: 20 ms.
const DEPTH_MS: usize = 20;
/// Output periods, 10 ms each, that audio may wait for the queue to fill.
const START_WAITS: u32 = 5;
/// The furthest playback may run from its nominal rate, as a fraction.
const MAX_PULL_RATIO: f32 = 0.005;

/// The engine runs at the capture endpoint's own mix rate so shared-mode capture does not
/// pass through Windows' sample-rate converter before Refect's own processing. Playback
/// uses the same rate; if the playback endpoint runs at another rate Windows converts once
/// there, instead of converting both sides of the engine.
fn mix_rate(id: &str) -> WinResult<u32> {
    unsafe {
        let client: IAudioClient = system::device(id)?.Activate(CLSCTX_ALL, None)?;
        let format = client.GetMixFormat()?;
        if format.is_null() {
            return Ok(SAMPLE_RATE);
        }
        let rate = (*format).nSamplesPerSec;
        CoTaskMemFree(Some(format.cast()));
        Ok(if (8_000..=96_000).contains(&rate) { rate } else { SAMPLE_RATE })
    }
}

pub(super) fn engine_rate(id: &str) -> u32 {
    mix_rate(id).unwrap_or(SAMPLE_RATE)
}

fn open(id: &str, flags: u32, rate: u32) -> WinResult<IAudioClient> {
    let block = (CHANNELS * size_of::<f32>()) as u16;
    let format = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
        nChannels: CHANNELS as u16,
        nSamplesPerSec: rate,
        nAvgBytesPerSec: rate * block as u32,
        nBlockAlign: block,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = flags | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    unsafe {
        let client: IAudioClient = system::device(id)?.Activate(CLSCTX_ALL, None)?;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 0, 0, &format, None)?;
        Ok(client)
    }
}

/// Whether a break in the capture falls within a sound; Windows also reports one where a sound begins.
fn interrupts(flowing: bool, waiting: usize) -> bool {
    flowing || waiting > 0
}

/// The default output, silenced while its audio is captured.
pub(super) struct Source {
    pub(super) id: String,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    volume: IAudioEndpointVolume,
    last_volume: f32,
    user_muted: bool,
    l: Vec<f32>,
    r: Vec<f32>,
}

impl Source {
    pub(super) fn open(id: &str, rate: u32) -> Result<Source, String> {
        // Its mute may be one that Refect left while the output was not connected.
        let left_muted = silenced::lists(id).map_err(|e| failed("capture", e))?;
        let source = || -> WinResult<Option<Source>> {
            unsafe {
                let volume: IAudioEndpointVolume = system::device(id)?.Activate(CLSCTX_ALL, None)?;
                // Only a mute in hardware leaves the captured audio intact.
                if volume.QueryHardwareSupport()? & ENDPOINT_HARDWARE_SUPPORT_MUTE == 0 {
                    return Ok(None);
                }
                let client = open(id, AUDCLNT_STREAMFLAGS_LOOPBACK, rate)?;
                let capture = client.GetService()?;
                client.Start()?;
                let user_muted = volume.GetMute()?.as_bool() && !left_muted;
                let last_volume = volume.GetMasterVolumeLevelScalar()?.clamp(0.0, 1.0);
                let buffer = || Vec::with_capacity(BLOCK);
                Ok(Some(Source { id: id.to_string(), client, capture, volume, last_volume, user_muted, l: buffer(), r: buffer() }))
            }
        };
        let Some(source) = source().map_err(|e| failed("capture", e))? else {
            let output = system::label(id).map_err(|e| failed("capture", e))?;
            return Err(format!("Refect cannot use {output} because it does not support muting."));
        };
        // Record it even when it was already muted: Refect is holding it muted now, so a crash
        // must not leave the output looking like the user muted it on the next launch.
        silenced::add(id).map_err(|e| failed("capture", e))?;
        let hold_muted = || -> WinResult<()> {
            unsafe {
                if !source.volume.GetMute()?.as_bool() {
                    source.volume.SetMute(true, std::ptr::null())?;
                }
                Ok(())
            }
        };
        settle(10, || match hold_muted().and_then(|()| unsafe { source.volume.GetMute() }) {
            Ok(muted) if muted.as_bool() => Ok(()),
            Ok(_) => Err(failed("capture", "the output stays unmuted")),
            Err(e) => Err(failed("capture", e)),
        })?;
        Ok(source)
    }

    /// The master level and mute the playback output follows.
    pub(super) fn controls(&self) -> (f32, bool) {
        (self.last_volume, self.user_muted)
    }

    /// Follows the user's system volume keys while Refect holds the default output muted for
    /// capture. Any unmute of the held output releases a logical mute, whether it came from the
    /// mute key, a volume key or Windows' own volume control. An unmute while already playing
    /// is simply re-muted: clicking unmute in Windows must not silence Refect's playback.
    pub(super) fn sync_controls(&mut self) -> WinResult<()> {
        unsafe {
            let level = self.volume.GetMasterVolumeLevelScalar()?;
            let source_unmuted = !self.volume.GetMute()?.as_bool();
            let (level, muted, remute) = observed_controls(self.last_volume, level, source_unmuted, self.user_muted);
            if remute {
                self.volume.SetMute(true, std::ptr::null())?;
            }
            self.last_volume = level;
            self.user_muted = muted;
        }
        Ok(())
    }

    /// Queues everything captured since the last call; true when Windows lost some of a sound, which may be `flowing` already. Each loss is counted at once.
    pub(super) fn capture(&mut self, shared: &Shared, flowing: bool) -> WinResult<bool> {
        let mut lost = false;
        self.l.clear();
        self.r.clear();
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0, 0);
                self.capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                let broken = flags & AUDCLNT_BUFFERFLAGS_DATA_DISCONTINUITY.0 as u32 != 0;
                if broken && interrupts(flowing, shared.queued() + self.l.len()) {
                    shared.underrun();
                    lost = true;
                }
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    self.l.resize(self.l.len() + frames as usize, 0.0);
                    self.r.resize(self.r.len() + frames as usize, 0.0);
                } else {
                    let samples = std::slice::from_raw_parts(data.cast::<[f32; CHANNELS]>(), frames as usize);
                    self.l.extend(samples.iter().map(|s| s[0]));
                    self.r.extend(samples.iter().map(|s| s[1]));
                }
                self.capture.ReleaseBuffer(frames)?;
            }
        }
        // An output that plays nothing sends no packets, so an empty block clears the meter.
        if !self.l.is_empty() || shared.queued() == 0 {
            shared.capture(&self.l, &self.r);
        }
        Ok(lost)
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        // Restore the mute the user chose while Refect was running, not the state before it.
        match unsafe { self.volume.SetMute(self.user_muted, std::ptr::null()) } {
            Err(e) => eprintln!("refect: the mute of {} was not restored: {e}", self.id),
            Ok(()) => {
                if let Err(e) = silenced::remove(&self.id) {
                    eprintln!("refect: {} is still listed as muted: {e}", self.id);
                }
            }
        }
        if let Err(e) = unsafe { self.client.Stop() } {
            eprintln!("refect: capture did not stop: {e}");
        }
    }
}

pub(super) struct Playback {
    client: IAudioClient,
    render: IAudioRenderClient,
    clock: IAudioClockAdjustment,
    ready: Owned<HANDLE>,
    /// Frames to keep in the output's buffer.
    depth: usize,
    queue: Queue,
    endpoint: Option<IAudioEndpointVolume>,
    /// The output's own level and mute, restored when Refect leaves it.
    saved: Option<(f32, bool)>,
    followed: Option<(f32, bool)>,
    /// When the playback endpoint was last read back for outside volume changes.
    probed: Option<Instant>,
}

impl Playback {
    pub(super) fn open(id: &str, rate: u32) -> WinResult<Playback> {
        unsafe {
            let client = open(id, AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_RATEADJUST, rate)?;
            let ready = Owned::new(CreateEventW(None, false, false, None)?);
            client.SetEventHandle(*ready)?;
            let mut period = 0;
            client.GetDevicePeriod(Some(&mut period), None)?;
            // Periods count 100 ns units; one period plays while the next is written.
            let two_periods = 2 * (period as usize * rate as usize).div_ceil(10_000_000);
            let min_depth = (rate as usize * DEPTH_MS).div_ceil(1000).max(64);
            let depth = min_depth.max(two_periods).min(client.GetBufferSize()? as usize);
            let (render, clock) = (client.GetService()?, client.GetService()?);
            // Some outputs (notably virtual or bit-perfect endpoints) play fine without exposing
            // Windows' endpoint volume. Playback must not fail just because following its level does.
            let endpoint: Option<IAudioEndpointVolume> = system::device(id).and_then(|device| device.Activate(CLSCTX_ALL, None)).ok();
            let playback = Playback { client, render, clock, ready, depth, queue: Queue::new(rate), endpoint, saved: None, followed: None, probed: None };
            playback.client.Start()?;
            Ok(playback)
        }
    }

    /// Remembers the output's own level and mute so they come back when Refect leaves it.
    pub(super) fn remember(&mut self) {
        let Some(endpoint) = &self.endpoint else { return };
        unsafe {
            let level = endpoint.GetMasterVolumeLevelScalar().ok().map(|level| level.clamp(0.0, 1.0));
            let muted = endpoint.GetMute().ok().map(|muted| muted.as_bool());
            if let (Some(level), Some(muted)) = (level, muted) {
                self.saved = Some((level, muted));
            }
        }
    }

    /// Applies the system default output's level and logical mute to the playback output,
    /// and re-applies them if the playback endpoint's own volume was changed elsewhere.
    pub(super) fn follow(&mut self, (level, muted): (f32, bool)) {
        let Some(endpoint) = &self.endpoint else { return };
        if self.saved.is_none() {
            return;
        }
        let level = level.clamp(0.0, 1.0);
        let changed = self.followed.map_or(true, |(before, was)| (before - level).abs() > 1e-4 || was != muted);
        let due = self.probed.is_none_or(|at| at.elapsed() >= Duration::from_millis(250));
        let drifted = if due {
            self.probed = Some(Instant::now());
            let actual = unsafe {
                (
                    endpoint.GetMasterVolumeLevelScalar().ok().map(|have| have.clamp(0.0, 1.0)),
                    endpoint.GetMute().ok().map(|have| have.as_bool()),
                )
            };
            actual.0.is_some_and(|have| (have - level).abs() > 1e-3) || actual.1.is_some_and(|have| have != muted)
        } else {
            false
        };
        if changed || drifted {
            unsafe {
                let _ = endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null());
                let _ = endpoint.SetMute(muted, std::ptr::null());
            }
            self.followed = Some((level, muted));
            self.probed = Some(Instant::now());
        }
    }

    /// Whether captured audio plays now, rather than waiting for the queue to fill.
    pub(super) fn flowing(&self) -> bool {
        self.queue.flowing()
    }

    /// Waits for room in the output's buffer and fills it; `lost` says that a gap in the captured audio has been counted.
    pub(super) fn play(&mut self, processor: &mut Processor, shared: &Shared, lost: bool) -> WinResult<()> {
        unsafe {
            // A lost output stops signalling, and the next call then reports why.
            if WaitForSingleObject(*self.ready, 200) == WAIT_FAILED {
                return Err(Error::from_thread());
            }
            let padding = self.client.GetCurrentPadding()? as usize;
            let mut gap = self.flowing() && padding == 0;
            let frames = self.depth.saturating_sub(padding);
            if frames > 0 {
                if shared.queued() > self.queue.backlog() {
                    shared.trim(self.queue.target());
                    gap = true;
                }
                gap |= self.queue.follow(shared.queued());
            }
            // A gap here may be what the loss left.
            if gap && !lost {
                shared.underrun();
            }
            if frames == 0 {
                return Ok(());
            }
            self.clock.SetSampleRate(self.queue.rate as f32 + self.queue.pull())?;
            if !self.queue.flowing() {
                processor.rest(frames);
            } else if !processor.play(frames) {
                self.queue.ran_out();
            }
            let data = self.render.GetBuffer(frames as u32)?.cast::<[f32; CHANNELS]>();
            for (i, (l, r)) in processor.l.iter().zip(&processor.r).enumerate() {
                data.add(i).write([*l, *r]);
            }
            self.render.ReleaseBuffer(frames as u32, 0)
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        if let Err(e) = unsafe { self.client.Stop() } {
            eprintln!("refect: playback did not stop: {e}");
        }
        if let (Some(endpoint), Some((level, muted))) = (&self.endpoint, self.saved) {
            let restored = unsafe {
                endpoint.SetMasterVolumeLevelScalar(level, std::ptr::null()).and_then(|()| endpoint.SetMute(muted, std::ptr::null()))
            };
            if let Err(e) = restored {
                eprintln!("refect: the playback output's volume was not restored: {e}");
            }
        }
    }
}

/// Folds one observation of the default output's volume and held mute into the user's logical
/// level and mute. Returns `(level, user_muted, remute)`; `remute` says the capture output has
/// to be held muted again. The held mute is Refect's, not the user's: an unmute can only release
/// a logical mute, never create one, because Windows shows that held mute and users click it to
/// try to unmute. A volume key that also changes the level behaves the same way.
fn observed_controls(last_level: f32, level: f32, source_unmuted: bool, user_muted: bool) -> (f32, bool, bool) {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { last_level };
    if !source_unmuted {
        return (level, user_muted, false);
    }
    (level, false, true)
}

/// Decides when captured audio starts to play, and how fast.
#[derive(Clone, Copy, Debug)]
struct Queue {
    /// The stream's sample rate in Hz.
    rate: u32,
    /// The queue length to hold while audio flows.
    target: usize,
    /// The queue length at which a stall's backlog is dropped.
    backlog: usize,
    /// The furthest playback pull from the nominal rate, in Hz.
    max_pull: f32,
    /// The smoothed length while audio flows.
    smooth: Option<f32>,
    /// Calls that found audio waiting to start.
    waits: u32,
    /// Calls since audio ran out: it was late if more follows soon, and had ended otherwise.
    out: Option<u32>,
}

impl Queue {
    fn new(rate: u32) -> Queue {
        let rate = if rate >= 8_000 { rate } else { SAMPLE_RATE };
        let target = (rate as usize * QUEUE_MS).div_ceil(1000).max(64);
        Queue { rate, target, backlog: target * BACKLOG_MULTIPLIER, max_pull: rate as f32 * MAX_PULL_RATIO, smooth: None, waits: 0, out: None }
    }

    fn target(&self) -> usize {
        self.target
    }

    fn backlog(&self) -> usize {
        self.backlog
    }

    fn flowing(&self) -> bool {
        self.smooth.is_some()
    }

    fn ran_out(&mut self) {
        self.out = Some(0);
    }

    /// Takes in the queue's length before a block; true when the audio just now came late.
    fn follow(&mut self, queued: usize) -> bool {
        if queued == 0 && self.flowing() && self.out.is_none() {
            self.ran_out();
        }
        let late = queued > 0 && self.out.is_some();
        self.out = self.out.filter(|&calls| queued == 0 && calls < START_WAITS).map(|calls| calls + 1);
        self.waits = if queued == 0 || self.flowing() { 0 } else { self.waits + 1 };
        self.smooth = match self.smooth {
            _ if queued == 0 => None,
            Some(smooth) => Some(smooth + 0.05 * (queued as f32 - smooth)),
            // A sound shorter than the queue never fills it.
            None if queued >= self.target || self.waits > START_WAITS => Some(queued as f32),
            None => None,
        };
        late
    }

    /// How far to pull the playback rate, in Hz, since the two outputs' clocks differ.
    fn pull(&self) -> f32 {
        self.smooth.map_or(0.0, |smooth| ((smooth - self.target as f32) / 2.0).clamp(-self.max_pull, self.max_pull))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_shorter_than_the_queue_still_plays() {
        let mut queue = Queue::new(SAMPLE_RATE);
        for _ in 0..START_WAITS {
            queue.follow(300);
            assert!(!queue.flowing());
        }
        queue.follow(300);
        assert!(queue.flowing());
        queue.follow(0);
        assert!(!queue.flowing());
        queue.follow(300);
        assert!(!queue.flowing(), "the next sound waits again");
    }

    #[test]
    fn playback_settles_on_a_faster_or_slower_source() {
        for (rate, source) in [(48_000u32, 47_976.0f32), (48_000, 48_024.0), (44_100, 44_070.0), (44_100, 44_130.0)] {
            let mut queue = Queue::new(rate);
            let target = queue.target() as f32;
            let mut queued = target;
            for _ in 0..6_000 {
                queue.follow(queued as usize);
                queued += (source - rate as f32 - queue.pull()) / 100.0;
                assert!(queue.flowing() && (queued - target).abs() < 100.0, "{source} Hz left {queued} queued");
            }
        }
    }

    #[test]
    fn only_audio_that_continues_soon_was_late() {
        let resumed_after = |empty_calls: u32, short_block: bool| {
            let mut queue = Queue::new(SAMPLE_RATE);
            let target = queue.target();
            assert!(!queue.follow(target), "the first sound is not late");
            if short_block {
                queue.ran_out();
            }
            assert!((0..empty_calls).all(|_| !queue.follow(0)));
            let late = queue.follow(480);
            assert!(!queue.follow(480), "one gap counts once");
            late
        };
        assert!(resumed_after(0, true));
        assert!(!resumed_after(0, false));
        for short_block in [true, false] {
            assert!(resumed_after(1, short_block));
            assert!(resumed_after(START_WAITS, short_block));
            assert!(!resumed_after(START_WAITS + 1, short_block));
        }
    }

    #[test]
    fn a_loss_counts_while_a_sound_waits_to_start() {
        assert!(interrupts(false, 480));
        assert!(interrupts(true, 0));
        assert!(!interrupts(false, 0), "a sound begins");
    }

    #[test]
    fn trimming_keeps_the_newest_audio() {
        let shared = Shared::new();
        shared.capture(&[1.0, 2.0, 3.0], &[1.0, 2.0, 3.0]);
        shared.trim(1);
        let (mut l, mut r) = ([0.0; 2], [0.0; 2]);
        assert_eq!(shared.ring.lock().unwrap().pop(&mut l, &mut r), 1);
        assert_eq!(l, [3.0, 0.0]);
    }

    #[test]
    fn unmuting_windows_never_mutes_playback() {
        // Clicking unmute in Windows while Refect already plays must only re-hold the capture
        // mute; it must not toggle Refect into a muted state the user cannot find.
        assert_eq!(observed_controls(0.50, 0.50, true, false), (0.50, false, true));
        assert_eq!(observed_controls(0.50, 0.52, true, false), (0.52, false, true));
        // A logical mute (for example inherited from an output muted before startup) is released
        // by an unmute or volume key, just as Windows unmutes on a volume change.
        assert_eq!(observed_controls(0.50, 0.50, true, true), (0.50, false, true));
        assert_eq!(observed_controls(0.50, 0.48, true, true), (0.48, false, true));
        // The output staying held muted only updates the remembered level.
        assert_eq!(observed_controls(0.50, 0.45, false, false), (0.45, false, false));
        assert_eq!(observed_controls(0.50, 0.55, false, true), (0.55, true, false));
        // A broken reading does not move anything.
        assert_eq!(observed_controls(0.50, f32::NAN, false, false), (0.50, false, false));
        assert_eq!(observed_controls(0.50, f32::NAN, false, true), (0.50, true, false));
    }
}
