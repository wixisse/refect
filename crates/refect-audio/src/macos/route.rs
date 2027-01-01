//! Process taps and the output, joined in one private device whose callback equalizes.

use super::hal::{self, HalError, check, present};
use super::system::{self, OWN_DEVICE, SYSTEM};
use crate::devices::NO_OUTPUT;
use crate::engine::{BLOCK, Processor, Shared, failed};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, Message};
use objc2_core_audio::{
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProcID, AudioDeviceStart, AudioDeviceStop,
    AudioHardwareCreateAggregateDevice, AudioHardwareDestroyAggregateDevice, AudioObjectID, CATapDescription, CATapMuteBehavior,
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceIsStackedKey, kAudioAggregateDeviceMainSubDeviceKey,
    kAudioAggregateDeviceNameKey, kAudioAggregateDeviceSubDeviceListKey, kAudioAggregateDeviceTapAutoStartKey,
    kAudioAggregateDeviceTapListKey, kAudioAggregateDeviceUIDKey, kAudioDevicePropertyDeviceIsAlive,
    kAudioDevicePropertyIOProcStreamUsage, kAudioDevicePropertyNominalSampleRate, kAudioDevicePropertyStreams,
    kAudioHardwarePropertyTranslateUIDToDevice, kAudioObjectPropertyElementMain, kAudioObjectPropertyScopeInput,
    kAudioObjectUnknown,
    kAudioSubDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
};
use objc2_core_audio_types::{AudioBuffer, AudioBufferList, AudioTimeStamp};
use objc2_core_foundation::{CFDictionary, CFString, CFRetained};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSUUID};
use std::ffi::{CStr, c_void};
use std::ptr::NonNull;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

type CreateTap = unsafe extern "C-unwind" fn(*const CATapDescription, *mut AudioObjectID) -> i32;
type DestroyTap = unsafe extern "C-unwind" fn(AudioObjectID) -> i32;

/// The tap calls, looked up at run time so that Refect still starts on a macOS without them.
#[derive(Clone, Copy)]
pub(super) struct Taps {
    create: CreateTap,
    destroy: DestroyTap,
}

impl Taps {
    pub(super) fn find() -> Option<Taps> {
        let find = |name: &CStr| NonNull::new(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) });
        let (create, destroy) = (find(c"AudioHardwareCreateProcessTap")?, find(c"AudioHardwareDestroyProcessTap")?);
        // Both have had these signatures since they first appeared.
        unsafe {
            Some(Taps {
                create: std::mem::transmute::<NonNull<c_void>, CreateTap>(create),
                destroy: std::mem::transmute::<NonNull<c_void>, DestroyTap>(destroy),
            })
        }
    }
}

/// What the audio callback owns.
struct Io {
    processor: Processor,
    /// One gain per tap, in the order of the device's last inputs.
    gains: Vec<Arc<AtomicU32>>,
    l: Vec<f32>,
    r: Vec<f32>,
    /// The output time at which the next block must start.
    next: Option<f64>,
    heard: Arc<AtomicBool>,
}

/// A running route; dropping it lets the apps play directly again.
pub(super) struct Route {
    taps: Taps,
    tap_objects: Vec<AudioObjectID>,
    device: AudioObjectID,
    callback: AudioDeviceIOProcID,
    /// Owned by the callback from its creation until it is destroyed.
    io: *mut Io,
    output: AudioObjectID,
    pub(super) uid: String,
    /// The adjusted processes, and what was captured of each.
    adjusted: Vec<(u32, Option<AudioObjectID>)>,
    rate: f64,
    /// The last system-default level and mute mirrored to the playback output; either may be
    /// missing on a device without that control.
    controls: Option<(Option<f32>, Option<bool>)>,
    /// When the playback output was last read back for outside volume changes.
    probed: Option<Instant>,
}

fn number(value: u32) -> Retained<NSNumber> {
    NSNumber::new_u32(value)
}

fn dictionary(entries: &[(&CStr, Retained<AnyObject>)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let keys: Vec<_> = entries.iter().map(|(key, _)| NSString::from_str(&key.to_string_lossy())).collect();
    let keys: Vec<&NSString> = keys.iter().map(|key| &**key).collect();
    let values: Vec<_> = entries.iter().map(|(_, value)| value.clone()).collect();
    NSDictionary::from_retained_objects(&keys, &values)
}

fn any<T: Message>(value: Retained<T>) -> Retained<AnyObject> {
    // Every Objective-C object is an `AnyObject`.
    unsafe { Retained::cast_unchecked(value) }
}

impl Route {
    /// Prepares to capture every app and play into the output `uid`; waits while macOS asks for permission.
    pub(super) fn prepare(taps: Taps, uid: &str, shared: &Arc<Shared>, heard: &Arc<AtomicBool>) -> Result<Route, String> {
        let hal = |e: HalError| failed("route", e);
        let name = CFString::from_str(uid);
        let output = hal::translate(SYSTEM, kAudioHardwarePropertyTranslateUIDToDevice, &CFRetained::as_ptr(&name)).map_err(hal)?;
        if output == kAudioObjectUnknown {
            return Err(NO_OUTPUT.into());
        }
        // Capturing Refect itself would feed its output back into its input.
        let own = system::process_object(std::process::id()).map_err(hal)?.ok_or_else(|| failed("route", "macOS does not list Refect"))?;
        let (mut apart, mut adjusted) = (Vec::new(), Vec::new());
        let mut gains = vec![Arc::new(AtomicU32::new(1f32.to_bits()))];
        for app in system::apart() {
            if let Some(object) = app.object {
                apart.push(object);
                gains.push(app.gain);
            }
            adjusted.push((app.process, app.object));
        }
        let mut route = Route {
            taps,
            tap_objects: Vec::new(),
            device: kAudioObjectUnknown,
            callback: None,
            io: std::ptr::null_mut(),
            output,
            uid: uid.to_string(),
            adjusted,
            rate: 0.0,
            controls: None,
            probed: None,
        };
        route.connect(own, &apart, gains, shared, heard).map_err(|e| failed("route", e))?;
        Ok(route)
    }

    /// Silences the apps and plays them equalized instead.
    pub(super) fn play(&self) -> Result<(), String> {
        check(u32::from_be_bytes(*b"strt"), unsafe { AudioDeviceStart(self.device, self.callback) }).map_err(|e| failed("route", e))?;
        eprintln!("refect: playing into {} at {} Hz, {} apps captured apart", self.uid, self.rate, self.tap_objects.len() - 1);
        Ok(())
    }

    fn connect(
        &mut self,
        own: AudioObjectID,
        apart: &[AudioObjectID],
        gains: Vec<Arc<AtomicU32>>,
        shared: &Arc<Shared>,
        heard: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        let excluded: Vec<_> = std::iter::once(&own).chain(apart).map(|object| number(*object)).collect();
        let excluded = NSArray::from_retained_slice(&excluded);
        let everyone = unsafe { CATapDescription::initStereoGlobalTapButExcludeProcesses(CATapDescription::alloc(), &excluded) };
        let mut tap_list = vec![self.tap(&everyone)?];
        for app in apart {
            let app = NSArray::from_retained_slice(&[number(*app)]);
            let alone = unsafe { CATapDescription::initStereoMixdownOfProcesses(CATapDescription::alloc(), &app) };
            tap_list.push(self.tap(&alone)?);
        }

        let uid = any(NSString::from_str(&self.uid));
        let description = dictionary(&[
            (kAudioAggregateDeviceNameKey, any(NSString::from_str("Refect"))),
            (kAudioAggregateDeviceUIDKey, any(NSString::from_str(&format!("{OWN_DEVICE}{}", NSUUID::new().UUIDString())))),
            (kAudioAggregateDeviceIsPrivateKey, any(number(1))),
            (kAudioAggregateDeviceIsStackedKey, any(number(0))),
            // Do not leave the aggregate idle waiting for a writer: Refect starts it so
            // silence still produces callbacks and a silent Mac cannot look like no route.
            (kAudioAggregateDeviceTapAutoStartKey, any(number(0))),
            (kAudioAggregateDeviceMainSubDeviceKey, uid.clone()),
            (kAudioAggregateDeviceSubDeviceListKey, any(NSArray::from_retained_slice(&[dictionary(&[(kAudioSubDeviceUIDKey, uid)])]))),
            (kAudioAggregateDeviceTapListKey, any(NSArray::from_retained_slice(&tap_list))),
        ]);
        // NSDictionary and CFDictionary are the same object.
        let description = unsafe { &*Retained::as_ptr(&description).cast::<CFDictionary>() };
        check(u32::from_be_bytes(*b"aggr"), unsafe { AudioHardwareCreateAggregateDevice(description, NonNull::from(&mut self.device)) })?;
        // Core Audio creates an aggregate asynchronously. Attach the IOProc only after it is
        // alive, otherwise the callback can arrive silent with no error from any call.
        if !hal::wait_alive(self.device, 60)? {
            return Err("the audio aggregate device did not become ready".into());
        }
        self.rate = hal::get(self.device, kAudioDevicePropertyNominalSampleRate)?;
        let inputs = |device| hal::list(device, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeInput).map(|streams| streams.len());
        let (expected, found) = (inputs(self.output)? + gains.len(), inputs(self.device)?);
        // The callback finds each tap by its place after the output's own inputs.
        if found != expected {
            return Err(format!("the device has {found} inputs, not {expected}"));
        }
        let side = || Vec::with_capacity(BLOCK);
        let processor = Processor::new(shared.clone(), self.rate as f32);
        self.io = Box::into_raw(Box::new(Io { processor, gains, l: side(), r: side(), next: None, heard: heard.clone() }));
        // The first call that may wait while macOS asks for permission.
        check(u32::from_be_bytes(*b"proc"), unsafe {
            AudioDeviceCreateIOProcID(self.device, Some(render), self.io.cast(), NonNull::from(&mut self.callback))
        })?;
        // Only the tap streams are needed. A duplex output (built-in mic, USB interface) also
        // contributes hardware input streams ahead of the taps; leave those disabled so Refect
        // never opens a microphone and does not pay for pulling it every cycle.
        let hardware_inputs = found.saturating_sub(self.tap_objects.len());
        if hardware_inputs > 0 {
            if let Err(e) = self.use_input_streams_only_taps(found, hardware_inputs) {
                eprintln!("refect: unused device inputs stay enabled: {e}");
            }
        }
        Ok(())
    }

    /// Marks the aggregate's tap streams as the only inputs this IOProc uses.
    fn use_input_streams_only_taps(&self, total: usize, hardware_inputs: usize) -> Result<(), HalError> {
        let Some(callback) = self.callback else { return Ok(()) };
        let callback = callback as *const () as usize;
        // AudioHardwareIOProcStreamUsage: mIOProc pointer, mNumberStreams u32, then one
        // u32 flag per stream. Store it in an 8-byte-aligned buffer because of the pointer.
        let bytes_len = 12 + 4 * total;
        let mut words = vec![0u64; bytes_len.div_ceil(8)];
        let bytes = unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast::<u8>(), words.len() * 8) };
        bytes[0..8].copy_from_slice(&(callback as u64).to_ne_bytes());
        bytes[8..12].copy_from_slice(&(total as u32).to_ne_bytes());
        for i in 0..total {
            let on: u32 = if i >= hardware_inputs { 1 } else { 0 };
            bytes[12 + i * 4..16 + i * 4].copy_from_slice(&on.to_ne_bytes());
        }
        hal::set_bytes(self.device, kAudioDevicePropertyIOProcStreamUsage, kAudioObjectPropertyScopeInput, kAudioObjectPropertyElementMain, &bytes[..bytes_len])
    }

    /// Creates a tap that silences its apps for as long as Refect reads them.
    fn tap(&mut self, description: &CATapDescription) -> Result<Retained<NSDictionary<NSString, AnyObject>>, HalError> {
        let mut object = kAudioObjectUnknown;
        unsafe {
            description.setPrivate(true);
            description.setMuteBehavior(CATapMuteBehavior::MutedWhenTapped);
            check(u32::from_be_bytes(*b"tap+"), (self.taps.create)(description, &mut object))?;
            self.tap_objects.push(object);
            Ok(dictionary(&[(kAudioSubTapUIDKey, any(description.UUID().UUIDString())), (kAudioSubTapDriftCompensationKey, any(number(1)))]))
        }
    }

    /// Mirrors the system default output's level and mute to the hardware device Refect plays
    /// into. When Refect uses a different output than the system default, the volume keys and
    /// mute key still control Refect's sound; when it uses the default itself, the hardware
    /// already handles them directly. Volume and mute are followed independently because some
    /// USB and Bluetooth outputs expose one but not the other.
    pub(super) fn follow_system_controls(&mut self) {
        let Ok(Some(default)) = system::default_output_device() else { return };
        let level = system::output_volume(default);
        let muted = system::output_mute(default);
        if level.is_none() && muted.is_none() {
            return;
        }
        let controls = (level, muted);
        if default == self.output {
            self.controls = Some(controls);
            return;
        }
        // Re-assert the default output's controls if the playback device was changed on its own.
        let unfamiliar = self.controls != Some(controls);
        let (mut level_differs, mut mute_differs) = (false, false);
        if !unfamiliar && self.probed.is_none_or(|at| at.elapsed() >= Duration::from_millis(250)) {
            self.probed = Some(Instant::now());
            let have_level = system::output_volume(self.output);
            let have_mute = system::output_mute(self.output);
            level_differs = matches!((level, have_level), (Some(want), Some(have)) if (want - have).abs() > 0.002);
            mute_differs = matches!((muted, have_mute), (Some(want), Some(have)) if want != have);
        }
        if !unfamiliar && !level_differs && !mute_differs {
            return;
        }
        if let (Some(level), true) = (level, unfamiliar || level_differs) {
            let _ = system::set_output_volume(self.output, level);
        }
        if let (Some(muted), true) = (muted, unfamiliar || mute_differs) {
            let _ = system::set_output_mute(self.output, muted);
        }
        self.controls = Some(controls);
    }

    /// False once the output is gone or its rate changed.
    pub(super) fn holds(&self) -> Result<bool, HalError> {
        let alive = present(hal::get::<u32>(self.output, kAudioDevicePropertyDeviceIsAlive))?.is_some_and(|alive| alive != 0);
        let rate = present(hal::get::<f64>(self.device, kAudioDevicePropertyNominalSampleRate))?;
        Ok(alive && rate == Some(self.rate))
    }

    /// False once another app was adjusted, or one of them plays anew.
    pub(super) fn captures_apart(&self) -> bool {
        system::apart().into_iter().map(|app| (app.process, app.object)).eq(self.adjusted.iter().copied())
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        let released = |what: &[u8; 4], status: i32| {
            let released = check(u32::from_be_bytes(*what), status);
            if let Err(e) = &released {
                eprintln!("refect: the audio route was not released: {e}");
            }
            released.is_ok()
        };
        unsafe {
            let mut ended = true;
            if self.callback.is_some() {
                released(b"stop", AudioDeviceStop(self.device, self.callback));
                ended = released(b"prc-", AudioDeviceDestroyIOProcID(self.device, self.callback));
            }
            // A callback that could not be removed may still run, so it keeps its data.
            if ended && !self.io.is_null() {
                drop(Box::from_raw(self.io));
            }
            if self.device != kAudioObjectUnknown {
                released(b"agg-", AudioHardwareDestroyAggregateDevice(self.device));
            }
            for tap in &self.tap_objects {
                released(b"tap-", (self.taps.destroy)(*tap));
            }
        }
    }
}

fn frames(buffer: &AudioBuffer) -> usize {
    buffer.mDataByteSize as usize / size_of::<f32>() / buffer.mNumberChannels.max(1) as usize
}

unsafe extern "C-unwind" fn render(
    _device: AudioObjectID,
    _now: NonNull<AudioTimeStamp>,
    input: NonNull<AudioBufferList>,
    _input_time: NonNull<AudioTimeStamp>,
    output: NonNull<AudioBufferList>,
    output_time: NonNull<AudioTimeStamp>,
    io: *mut c_void,
) -> i32 {
    unsafe {
        let io = &mut *io.cast::<Io>();
        let inputs = buffers(input);
        let outputs = buffers(output);
        let count = outputs.first().map_or(0, frames);
        let start = output_time.as_ref().mSampleTime;
        if io.next.replace(start + count as f64).is_some_and(|expected| (start - expected).abs() > 1.0) {
            io.processor.shared.underrun();
        }
        // Blocks of this size fit the memory set aside, so nothing is allocated here.
        for first in (0..count).step_by(BLOCK) {
            io.mix(inputs, first, BLOCK.min(count - first));
            io.processor.shared.capture(&io.l, &io.r);
            if !io.processor.play(io.l.len()) {
                io.processor.shared.underrun();
            }
            write(outputs, first, &io.processor.l, &io.processor.r);
        }
    }
    0
}

/// The list's buffers; Core Audio keeps them unchanged during a callback.
unsafe fn buffers<'a>(list: NonNull<AudioBufferList>) -> &'a [AudioBuffer] {
    unsafe {
        let first = (&raw const (*list.as_ptr()).mBuffers).cast::<AudioBuffer>();
        std::slice::from_raw_parts(first, (*list.as_ptr()).mNumberBuffers as usize)
    }
}

impl Io {
    /// Adds up `count` frames of the taps, which follow the output's own inputs.
    unsafe fn mix(&mut self, inputs: &[AudioBuffer], first: usize, count: usize) {
        for side in [&mut self.l, &mut self.r] {
            side.clear();
            side.resize(count, 0.0);
        }
        let taps = inputs.len().saturating_sub(self.gains.len());
        for (buffer, gain) in inputs[taps..].iter().zip(&self.gains) {
            if buffer.mData.is_null() || buffer.mNumberChannels == 0 {
                continue;
            }
            let channels = buffer.mNumberChannels as usize;
            let samples = unsafe { std::slice::from_raw_parts(buffer.mData.cast::<f32>(), frames(buffer) * channels) };
            let gain = f32::from_bits(gain.load(Relaxed));
            for (i, frame) in samples.chunks_exact(channels).skip(first).take(count).enumerate() {
                self.l[i] += frame[0] * gain;
                self.r[i] += frame[channels - 1] * gain;
            }
            if samples.iter().any(|&x| x != 0.0) {
                self.heard.store(true, Relaxed);
            }
        }
    }
}

/// Fills the first two channels from frame `start`, or one with both sides; the rest stay silent.
unsafe fn write(outputs: &[AudioBuffer], start: usize, l: &[f32], r: &[f32]) {
    let mono = outputs.iter().map(|buffer| buffer.mNumberChannels).sum::<u32>() == 1;
    let mut first = 0;
    for buffer in outputs {
        let channels = buffer.mNumberChannels as usize;
        if !buffer.mData.is_null() && channels > 0 {
            let samples = unsafe { std::slice::from_raw_parts_mut(buffer.mData.cast::<f32>(), frames(buffer) * channels) };
            for ((frame, l), r) in samples.chunks_exact_mut(channels).skip(start).zip(l).zip(r) {
                for (channel, sample) in (first..).zip(frame) {
                    *sample = match channel {
                        0 if mono => 0.5 * (l + r),
                        0 => *l,
                        1 => *r,
                        _ => 0.0,
                    };
                }
            }
        }
        first += channels;
    }
}
