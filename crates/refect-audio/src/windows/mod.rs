//! WASAPI backend: mutes the default output, captures what it would play, and plays it into another output.

mod silenced;
mod stream;
pub mod system;

use crate::devices::{DeviceRole, NO_OUTPUT, device_role, next_output, settle};
use crate::engine::{Processor, Running, Shared, failed};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Relaxed, Release};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use stream::{Playback, Source};
use windows::Win32::Media::Audio::AUDCLNT_E_DEVICE_INVALIDATED;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Threading::{AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW};
use windows::core::{Result as WinResult, w};

/// How often the default output and its mute are checked.
const CHECK: Duration = Duration::from_millis(200);
/// How often the system volume keys' level and mute are followed.
const CONTROLS: Duration = Duration::from_millis(25);

/// An output to switch to, and where to send the result.
type Switch = (String, Sender<Result<(), String>>);

/// The app's handle on the audio engine. Dropping it restores the default output's mute.
pub struct Handle {
    shared: Arc<Shared>,
    device: Arc<Mutex<String>>,
    /// The audio thread stops when its sender is dropped.
    thread: Option<(Sender<Switch>, thread::JoinHandle<()>)>,
}

impl Handle {
    /// Starts the engine; whatever stops it is in `status`.
    pub fn spawn() -> Handle {
        let shared = Arc::new(Shared::new());
        let device = Arc::new(Mutex::default());
        let (engine, current) = (shared.clone(), device.clone());
        let (switch, switches) = channel();
        let spawned = thread::Builder::new().name("refect-audio".into()).spawn(move || {
            let _running = Running(engine.clone());
            if let Err(error) = run(&engine, &current, switches) {
                engine.fail(error);
            }
        });
        let thread = match spawned {
            Ok(thread) => Some((switch, thread)),
            Err(e) => {
                shared.fail(failed("thread", e));
                None
            }
        };
        Handle { shared, device, thread }
    }

    /// The meters, readable from any thread.
    pub fn shared(&self) -> Arc<Shared> {
        self.shared.clone()
    }

    /// The output Refect currently plays into.
    pub fn device(&self) -> String {
        self.device.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Plays into another output without restarting the engine.
    pub fn set_device(&self, output: &str) -> Result<(), String> {
        let stopped = || failed("thread", "it has stopped");
        let (switch, _) = self.thread.as_ref().ok_or_else(stopped)?;
        let (reply, result) = channel();
        switch.send((output.to_string(), reply)).map_err(|_| stopped())?;
        result.recv().map_err(|_| stopped())?
    }
}

impl std::ops::Deref for Handle {
    type Target = Shared;

    fn deref(&self) -> &Shared {
        &self.shared
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if let Some((switch, thread)) = self.thread.take() {
            drop(switch);
            if thread.join().is_err() {
                eprintln!("refect: the audio thread panicked");
            }
        }
    }
}

/// The audio thread's raised priority, until dropped.
struct Priority(HANDLE);

impl Priority {
    fn raise() -> WinResult<Priority> {
        unsafe { AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut 0) }.map(Priority)
    }
}

impl Drop for Priority {
    fn drop(&mut self) {
        if let Err(e) = unsafe { AvRevertMmThreadCharacteristics(self.0) } {
            eprintln!("refect: the thread priority was not restored: {e}");
        }
    }
}

struct Route {
    source: Source,
    playback: Playback,
    rate: u32,
}

/// Rank of a capture candidate when Refect has to swap endpoints.
fn capture_rank(role: DeviceRole) -> u8 {
    match role {
        DeviceRole::Internal => 0,
        DeviceRole::External => 1,
        DeviceRole::Unknown => 2,
        DeviceRole::Display => 3,
        DeviceRole::Personal => 4,
    }
}

/// Windows mutes the system default output to capture it and plays into another output. If the
/// default is a headset, USB DAC, Bluetooth speaker or display, it belongs on the playback side:
/// make a built-in or other non-personal output the default and capture that instead, so the
/// headset stays visible as Refect's output. A default that cannot mute in hardware is moved to
/// playback as well when another output can capture.
fn arrange_default(device: &Mutex<String>, restore: &mut Option<String>) -> Result<(), String> {
    let default = system::default_output().map_err(|e| format!("Could not read the Windows default output: {e}."))?;
    if default.is_empty() {
        return Ok(());
    }
    let endpoints = system::endpoints()?;
    if endpoints.len() < 2 {
        return Ok(());
    }
    let Some(current) = endpoints.iter().find(|endpoint| endpoint.id == default) else { return Ok(()) };
    let current_role = device_role(&current.output);
    let has_internal = endpoints.iter().any(|endpoint| {
        endpoint.id != default && endpoint.can_capture && device_role(&endpoint.output) == DeviceRole::Internal
    });
    let should_swap = match current_role {
        DeviceRole::Personal => true,
        DeviceRole::Internal => false,
        DeviceRole::External | DeviceRole::Display | DeviceRole::Unknown => has_internal,
    } || !current.can_capture;
    if !should_swap {
        return Ok(());
    }
    let mut candidates: Vec<&system::Endpoint> = endpoints
        .iter()
        .filter(|endpoint| endpoint.id != default && endpoint.can_capture && device_role(&endpoint.output) != DeviceRole::Personal)
        .collect();
    candidates.sort_by_key(|endpoint| capture_rank(device_role(&endpoint.output)));
    let Some(capture) = candidates.first() else {
        // Do not mute the user's headset and play into a speaker when no endpoint can capture it.
        if current_role == DeviceRole::Personal || !current.can_capture {
            return Err(format!(
                "Could not find a second Windows output that supports hardware muting to capture while playing into {}. Connect or enable another output.",
                current.output.label
            ));
        }
        return Ok(());
    };
    let mut swap_error: Option<String> = None;
    let mut swapped = false;
    for attempt in 0..5 {
        match system::set_default_output(&capture.id) {
            Ok(()) => match system::default_output() {
                Ok(id) if id == capture.id => {
                    swapped = true;
                    break;
                }
                Ok(_) => swap_error = Some("Windows kept another output as default".into()),
                Err(e) => swap_error = Some(e.to_string()),
            },
            Err(e) => swap_error = Some(e.to_string()),
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(40));
        }
    }
    if !swapped {
        let reason = swap_error.unwrap_or_else(|| "Windows did not apply the change".into());
        if current_role == DeviceRole::Personal || !current.can_capture {
            return Err(format!(
                "Could not make {} the Windows default output for capture ({reason}); left {} alone.",
                capture.output.label, current.output.label
            ));
        }
        static WARNED: AtomicBool = AtomicBool::new(false);
        if !WARNED.swap(true, Relaxed) {
            eprintln!("refect: could not change the Windows default output automatically: {reason}");
        }
        return Ok(());
    }
    if restore.is_none() {
        *restore = Some(default.clone());
        if let Err(e) = system::remember_original_default(&default) {
            eprintln!("refect: could not remember the original Windows output: {e}");
        }
    }
    // Carry the user's level and mute from the old default to its replacement, so the
    // swap itself does not make the sound jump.
    system::copy_controls(&default, &capture.id);
    let mut preferred = device.lock().unwrap_or_else(|e| e.into_inner());
    if current_role == DeviceRole::Personal || preferred.is_empty() || *preferred == capture.id || *preferred == default {
        // A headset that was the Windows default stays the playback endpoint, even when an
        // older saved output points at a built-in speaker.
        *preferred = default.clone();
    }
    eprintln!("refect: using {} to capture and {} to play", capture.output.label, current.output.label);
    Ok(())
}

/// Captures the default output and plays into the preferred output, or another output when it cannot be used.
fn connect(device: &Mutex<String>, restore: &mut Option<String>) -> Result<Route, String> {
    if let Err(e) = silenced::recover() {
        eprintln!("refect: {e}");
    }
    arrange_default(device, restore)?;
    let snapshot = system::snapshot()?;
    if snapshot.default_sink.is_empty() {
        return Err(NO_OUTPUT.into());
    }
    let current = device.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let output = next_output(&snapshot, &current, false).ok_or("Connect a second audio output device to use Refect.")?;
    let rate = stream::engine_rate(&snapshot.default_sink);
    let mut playback = open_playback(output, rate)?;
    let source = Source::open(&snapshot.default_sink, rate)?;
    playback.follow(source.controls());
    eprintln!("refect: capturing {}, playing into {output} at {rate} Hz", snapshot.default_sink);
    *device.lock().unwrap_or_else(|e| e.into_inner()) = output.to_string();
    Ok(Route { source, playback, rate })
}

fn open_chosen(output: &str, source: &Source, rate: u32) -> Result<Playback, String> {
    if output == source.id {
        let output = system::label(output).map_err(|e| failed("playback", e))?;
        return Err(format!("Cannot use system default {output} as the Refect output."));
    }
    let mut playback = open_playback(output, rate)?;
    playback.follow(source.controls());
    Ok(playback)
}

/// Plays into an output, which Refect may have left muted.
fn open_playback(output: &str, rate: u32) -> Result<Playback, String> {
    // An open output is connected, so its mute can be seen and undone.
    let mut playback = Playback::open(output, rate).map_err(|e| failed("playback", e))?;
    silenced::release(output).map_err(|e| failed("playback", e))?;
    playback.remember();
    Ok(playback)
}

fn run(shared: &Arc<Shared>, device: &Mutex<String>, switches: Receiver<Switch>) -> Result<(), String> {
    let mut restore = system::saved_original_default();
    let result = run_route(shared, device, switches, &mut restore);
    if let Some(original) = restore {
        if system::is_active_output(&original) {
            match system::set_default_output(&original) {
                Ok(()) => system::forget_original_default(),
                Err(e) => eprintln!("refect: the original Windows default output was not restored: {e}"),
            }
        } else {
            system::forget_original_default();
        }
    }
    result
}

fn run_route(shared: &Arc<Shared>, device: &Mutex<String>, switches: Receiver<Switch>, restore: &mut Option<String>) -> Result<(), String> {
    let _com = system::Com::enter().map_err(|e| failed("thread", e))?;
    let _priority = Priority::raise().map_err(|e| failed("priority", e))?;
    let mut route = connect(device, restore)?;
    let mut processor = Processor::new(shared.clone(), route.rate as f32);
    let mut checked = Instant::now();
    let mut controls_at = Instant::now();
    let mut controls_warned = false;
    shared.state.store(1, Release);
    loop {
        match switches.try_recv() {
            Ok((output, reply)) => {
                // The choice is checked against the default output of this moment.
                let synced = match system::default_output() {
                    Ok(id) if id == route.source.id => Ok(route),
                    Ok(_) => reconnect(route, device, &mut processor, shared, restore),
                    Err(e) => Err(failed("stream", e)),
                };
                route = match synced {
                    Ok(route) => route,
                    Err(error) => {
                        let _ = reply.send(Err(error.clone()));
                        return Err(error);
                    }
                };
                let switched = open_chosen(&output, &route.source, route.rate).map(|playback| {
                    route.playback = playback;
                    *device.lock().unwrap_or_else(|e| e.into_inner()) = output;
                });
                // The caller waits for the reply, so it is still there.
                let _ = reply.send(switched);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return Ok(()),
        }
        if controls_at.elapsed() >= CONTROLS {
            controls_at = Instant::now();
            let synced = match route.source.sync_controls() {
                Ok(()) => {
                    route.playback.follow(route.source.controls());
                    Ok(())
                }
                Err(e) => Err(e),
            };
            match synced {
                Ok(()) => controls_warned = false,
                Err(e) if !controls_warned => {
                    controls_warned = true;
                    eprintln!("refect: the system volume controls could not be followed: {e}");
                }
                Err(_) => {}
            }
        }
        let played = route.source.capture(shared, route.playback.flowing()).and_then(|lost| route.playback.play(&mut processor, shared, lost));
        let current = played.and_then(|()| {
            if checked.elapsed() < CHECK {
                return Ok(true);
            }
            checked = Instant::now();
            Ok(system::default_output()? == route.source.id)
        });
        match current {
            Ok(true) => {}
            Ok(false) => route = reconnect(route, device, &mut processor, shared, restore)?,
            Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED => route = reconnect(route, device, &mut processor, shared, restore)?,
            Err(e) => return Err(failed("stream", e)),
        }
    }
}

/// Restores the old source before the new one reads its mute; a changed device may need a moment.
fn reconnect(
    old: Route,
    device: &Mutex<String>,
    processor: &mut Processor,
    shared: &Arc<Shared>,
    restore: &mut Option<String>,
) -> Result<Route, String> {
    drop(old);
    // Nothing of the old source may play from the new route.
    shared.trim(0);
    let route = settle(40, || connect(device, restore))?;
    *processor = Processor::new(shared.clone(), route.rate as f32);
    Ok(route)
}
