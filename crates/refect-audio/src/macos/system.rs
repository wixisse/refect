//! Outputs, playing apps, and the volume Refect gives each app.

use super::hal::{self, HalError, present};
use crate::devices::{AppStream, OutputDevice, Snapshot, app_failed, unreadable};
use objc2_core_audio::{
    AudioObjectID, AudioObjectPropertySelector, kAudioDevicePropertyDeviceIsAlive, kAudioDevicePropertyDeviceIsRunningSomewhere,
    kAudioDevicePropertyDeviceUID, kAudioDevicePropertyMute, kAudioDevicePropertyStreams, kAudioDevicePropertyVolumeScalar,
    kAudioHardwarePropertyDefaultOutputDevice, kAudioHardwarePropertyDevices, kAudioHardwarePropertyProcessObjectList,
    kAudioHardwarePropertyTranslatePIDToProcessObject, kAudioObjectPropertyElementMain, kAudioObjectPropertyName,
    kAudioObjectPropertyScopeGlobal, kAudioObjectPropertyScopeOutput, kAudioObjectSystemObject, kAudioObjectUnknown,
    kAudioProcessPropertyIsRunningOutput, kAudioProcessPropertyPID,
};
use std::fmt::Display;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};

pub(super) const SYSTEM: AudioObjectID = kAudioObjectSystemObject as AudioObjectID;
/// Starts the identifier of Refect's own device, which is not an output to offer.
pub(super) const OWN_DEVICE: &str = "refect-";

/// An app whose volume or mute was changed, so that it is captured by itself.
pub(super) struct Adjusted {
    process: u32,
    /// When the process started, because its id may be used again.
    started: (u64, u64),
    volume: f32,
    mute: bool,
    /// What macOS last gave the process; missing while it does not use audio.
    object: Option<AudioObjectID>,
    /// Why its audio object could not be read, and whether the last one is still known to be right.
    unfound: Vec<String>,
    sure: bool,
    /// Why its start could not be read, which tells whether it is still the same process.
    unread: Vec<String>,
    /// What the audio thread multiplies the app by, as `f32` bits.
    gain: Arc<AtomicU32>,
}

impl Adjusted {
    /// Takes in the process's audio object; when that cannot be read, the last one stays unless it is known not to belong to the process.
    fn find<E: Display>(&mut self, found: Result<Option<AudioObjectID>, E>, belongs: impl FnOnce(AudioObjectID) -> Result<bool, E>) {
        let causes = match found {
            Ok(object) => {
                self.object = object;
                Vec::new()
            }
            Err(e) => {
                let checked = self.object.map(belongs);
                if let Some(Ok(false)) = checked {
                    self.object = None;
                }
                self.sure = matches!(checked, Some(Ok(true)));
                [Some(e), checked.and_then(Result::err)].into_iter().flatten().map(|e| e.to_string()).collect()
            }
        };
        note(&mut self.unfound, causes, self.process);
    }

    /// Why the app may play at its own volume.
    fn doubts(&self) -> impl Iterator<Item = &str> {
        self.unread.iter().chain(self.unfound.iter().filter(|_| !self.sure)).map(String::as_str)
    }
}

/// Names the shown apps that may play at their own volume, and why; each name and cause once.
fn uncertain(adjusted: &[Adjusted], apps: &[AppStream]) -> Option<String> {
    let (mut names, mut causes) = (Vec::new(), Vec::new());
    for app in adjusted {
        // An app that has ended since is in no list.
        let Some(shown) = apps.iter().find(|shown| shown.id == app.process) else { continue };
        for cause in app.doubts() {
            if !names.contains(&shown.name.as_str()) {
                names.push(&shown.name);
            }
            if !causes.contains(&cause) {
                causes.push(cause);
            }
        }
    }
    (!names.is_empty()).then(|| format!("App volume or mute may not apply to {}: {}.", names.join(", "), causes.join("; ")))
}

/// Keeps why a process cannot be read, and prints it once.
fn note(known: &mut Vec<String>, causes: Vec<String>, process: u32) {
    if !causes.is_empty() && *known != causes {
        eprintln!("refect: process {process} could not be read: {}", causes.join("; "));
    }
    *known = causes;
}

/// An adjusted app as a route captures it.
pub(super) struct Apart {
    pub(super) process: u32,
    /// Missing while the app does not use audio.
    pub(super) object: Option<AudioObjectID>,
    pub(super) gain: Arc<AtomicU32>,
}

/// What the running engine and the app list share, since macOS has no app volume of its own.
pub(super) struct Mix {
    /// The output Refect plays into while it runs.
    pub(super) playback: Option<String>,
    adjusted: Vec<Adjusted>,
    /// Apps play, yet only silence arrives.
    pub(super) silenced: bool,
}

impl Mix {
    /// Ends what only a running engine can do.
    pub(super) fn stop(&mut self) {
        *self = Mix { playback: None, adjusted: Vec::new(), silenced: false };
    }

    /// Forgets the apps that have ended; one that cannot be read keeps its volume.
    fn prune(&mut self) {
        self.adjusted.retain_mut(|app| {
            let started = started(app.process);
            let same = started.as_ref().map_or(true, |&started| started == Some(app.started));
            note(&mut app.unread, started.err().map(|e| e.to_string()).into_iter().collect(), app.process);
            same
        });
    }
}

pub(super) fn mix() -> MutexGuard<'static, Mix> {
    static MIX: Mutex<Mix> = Mutex::new(Mix { playback: None, adjusted: Vec::new(), silenced: false });
    MIX.lock().unwrap_or_else(|poisoned| {
        eprintln!("refect: a thread panicked while it changed the app volumes");
        MIX.clear_poison();
        poisoned.into_inner()
    })
}

/// The audio object of a process, or nothing when it does not use audio.
pub(super) fn process_object(process: u32) -> Result<Option<AudioObjectID>, HalError> {
    let object = hal::translate(SYSTEM, kAudioHardwarePropertyTranslatePIDToProcessObject, &(process as i32))?;
    Ok((object != kAudioObjectUnknown).then_some(object))
}

/// The adjusted apps that still run; one that fails to be found does not hold up the others.
pub(super) fn apart() -> Vec<Apart> {
    let mut mix = mix();
    mix.prune();
    let mut apart = Vec::new();
    for app in &mut mix.adjusted {
        let process = app.process;
        app.find(process_object(process), |object| Ok(present(hal::get::<i32>(object, kAudioProcessPropertyPID))? == Some(process as i32)));
        apart.push(Apart { process: app.process, object: app.object, gain: app.gain.clone() });
    }
    apart
}

/// The processes that play audio now, other than Refect.
pub(super) fn playing() -> Result<Vec<u32>, HalError> {
    let mut playing = Vec::new();
    for object in hal::list(SYSTEM, kAudioHardwarePropertyProcessObjectList, kAudioObjectPropertyScopeGlobal)? {
        let process = || -> Result<(u32, i32), HalError> {
            Ok((hal::get(object, kAudioProcessPropertyIsRunningOutput)?, hal::get(object, kAudioProcessPropertyPID)?))
        };
        match present(process()) {
            Ok(Some((1.., process))) if process as u32 != std::process::id() => playing.push(process as u32),
            Ok(_) => {}
            Err(e) => eprintln!("refect: a playing app was not listed: {e}"),
        }
    }
    Ok(playing)
}

/// The name of the outermost app bundle around a program, or of the program itself.
fn app_name(path: &str) -> String {
    let bundle = Path::new(path).iter().map(Path::new).find(|part| part.extension().is_some_and(|e| e == "app"));
    let named = bundle.unwrap_or(Path::new(path));
    named.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The program a process runs, or nothing when it has ended.
fn program(process: u32) -> io::Result<Option<String>> {
    let mut path = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let len = unsafe { libc::proc_pidpath(process as i32, path.as_mut_ptr().cast(), path.len() as u32) };
    if len > 0 {
        return Ok(Some(String::from_utf8_lossy(&path[..len as usize]).into_owned()));
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(libc::ESRCH) { Ok(None) } else { Err(e) }
}

/// When a process started, or nothing when it has ended.
fn started(process: u32) -> io::Result<Option<(u64, u64)>> {
    let mut name = [libc::CTL_KERN, libc::KERN_PROC, libc::KERN_PROC_PID, process as i32];
    // The `kinfo_proc` structure, which begins with the start time in seconds and microseconds.
    let mut info = [0u64; 81];
    let mut size = size_of_val(&info);
    let status = unsafe {
        libc::sysctl(name.as_mut_ptr(), name.len() as u32, info.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0)
    };
    if status != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok((size == size_of_val(&info)).then_some((info[0], info[1] & u64::from(u32::MAX))))
}

fn read_outputs() -> Result<Vec<OutputDevice>, HalError> {
    let mut outputs = Vec::new();
    for device in hal::list(SYSTEM, kAudioHardwarePropertyDevices, kAudioObjectPropertyScopeGlobal)? {
        let output = || -> Result<Option<OutputDevice>, HalError> {
            let Some(name) = present(hal::string(device, kAudioDevicePropertyDeviceUID))? else { return Ok(None) };
            let Some(alive) = present(hal::get::<u32>(device, kAudioDevicePropertyDeviceIsAlive))? else { return Ok(None) };
            if name.is_empty() || alive == 0 || name.starts_with(OWN_DEVICE) {
                return Ok(None);
            }
            let Some(streams) = present(hal::list(device, kAudioDevicePropertyStreams, kAudioObjectPropertyScopeOutput))? else { return Ok(None) };
            if streams.is_empty() {
                return Ok(None);
            }
            // One unusual device (a half-removed Bluetooth endpoint, a third-party aggregate)
            // must not make every output disappear from the list.
            let label = present(hal::string(device, kAudioObjectPropertyName))?.unwrap_or_else(|| name.clone());
            let running = present(hal::get::<u32>(device, kAudioDevicePropertyDeviceIsRunningSomewhere))?.is_some_and(|value| value != 0);
            Ok(Some(OutputDevice { name, label, detail: String::new(), running, form_factor: String::new(), icon: String::new() }))
        };
        match output() {
            Ok(Some(output)) => outputs.push(output),
            Ok(None) => {}
            Err(e) => eprintln!("refect: an output device was not listed: {e}"),
        }
    }
    Ok(outputs)
}

/// The outputs alone, so that no app can hold up the choice of one.
pub(super) fn outputs() -> Result<Snapshot, String> {
    let default_sink = match hal::get::<AudioObjectID>(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice) {
        Ok(default) if default != kAudioObjectUnknown => hal::string(default, kAudioDevicePropertyDeviceUID).unwrap_or_default(),
        _ => String::new(),
    };
    Ok(Snapshot { outputs: read_outputs()?, apps: Vec::new(), playback_sink: None, default_sink, route_error: None })
}

fn read_snapshot() -> Result<Snapshot, String> {
    let outputs = outputs()?;
    // The output list and controls are still useful even when process objects cannot be read
    // (for example before audio permission is granted).
    let mut processes = match playing() {
        Ok(processes) => processes,
        Err(e) => {
            eprintln!("refect: playing apps could not be listed: {e}");
            Vec::new()
        }
    };
    let mut mix = mix();
    mix.prune();
    processes.extend(mix.adjusted.iter().map(|a| a.process));
    processes.sort_unstable();
    processes.dedup();
    let mut apps = Vec::new();
    for process in processes {
        let name = match program(process) {
            Ok(Some(path)) => app_name(&path),
            Ok(None) => continue,
            Err(e) => {
                eprintln!("refect: process {process} has no readable name: {e}");
                format!("Process {process}")
            }
        };
        let (volume, mute) = mix.adjusted.iter().find(|a| a.process == process).map_or((1.0, false), |a| (a.volume, a.mute));
        apps.push(AppStream { id: process, name, detail: String::new(), volume, mute, sink: mix.playback.clone().unwrap_or_default() });
    }
    Ok(Snapshot { apps, playback_sink: mix.playback.clone(), ..outputs })
}

/// The hardware device the system volume and mute keys control right now.
pub(super) fn default_output_device() -> Result<Option<AudioObjectID>, HalError> {
    let device: AudioObjectID = hal::get(SYSTEM, kAudioHardwarePropertyDefaultOutputDevice)?;
    Ok((device != kAudioObjectUnknown).then_some(device))
}

/// The channel elements that carry a device's volume or mute property, in preference order:
/// the main element, then stereo channels 1 and 2. Some USB and Bluetooth devices advertise
/// the main property but only read or write the channel elements, so all are checked.
fn control_elements(device: AudioObjectID, selector: AudioObjectPropertySelector) -> Vec<u32> {
    [kAudioObjectPropertyElementMain, 1, 2]
        .into_iter()
        .filter(|&element| hal::has(device, selector, kAudioObjectPropertyScopeOutput, element))
        .collect()
}

/// The output device's current volume, 0..1, from its main element or stereo channels.
pub(super) fn output_volume(device: AudioObjectID) -> Option<f32> {
    let elements = control_elements(device, kAudioDevicePropertyVolumeScalar);
    if elements.is_empty() {
        return None;
    }
    if elements.contains(&kAudioObjectPropertyElementMain) {
        if let Ok(level) = hal::get_at::<f32>(device, kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain) {
            if level.is_finite() {
                return Some(level.clamp(0.0, 1.0));
            }
        }
    }
    let (mut sum, mut count) = (0.0f32, 0usize);
    for element in elements.into_iter().filter(|&element| element != kAudioObjectPropertyElementMain) {
        if let Ok(level) = hal::get_at::<f32>(device, kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, element) {
            if level.is_finite() {
                sum += level.clamp(0.0, 1.0);
                count += 1;
            }
        }
    }
    (count > 0).then_some(sum / count as f32)
}

pub(super) fn output_mute(device: AudioObjectID) -> Option<bool> {
    for element in control_elements(device, kAudioDevicePropertyMute) {
        if let Ok(mute) = hal::get_at::<u32>(device, kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput, element) {
            return Some(mute != 0);
        }
    }
    None
}

pub(super) fn set_output_volume(device: AudioObjectID, level: f32) -> Result<(), HalError> {
    let level = if level.is_finite() { level.clamp(0.0, 1.0) } else { return Ok(()) };
    let elements = control_elements(device, kAudioDevicePropertyVolumeScalar);
    if elements.is_empty() {
        return Ok(());
    }
    let main = elements.contains(&kAudioObjectPropertyElementMain);
    let first = if main {
        match hal::set_at::<f32>(device, kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain, level) {
            Ok(()) => return Ok(()),
            Err(e) => Some(e),
        }
    } else {
        None
    };
    let mut channels = elements.into_iter().filter(|&element| element != kAudioObjectPropertyElementMain).peekable();
    if channels.peek().is_none() {
        return first.map_or(Ok(()), Err);
    }
    for element in channels {
        hal::set_at::<f32>(device, kAudioDevicePropertyVolumeScalar, kAudioObjectPropertyScopeOutput, element, level)?;
    }
    Ok(())
}

pub(super) fn set_output_mute(device: AudioObjectID, muted: bool) -> Result<(), HalError> {
    let elements = control_elements(device, kAudioDevicePropertyMute);
    if elements.is_empty() {
        return Ok(());
    }
    let main = elements.contains(&kAudioObjectPropertyElementMain);
    let first = if main {
        match hal::set_at::<u32>(device, kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput, kAudioObjectPropertyElementMain, u32::from(muted)) {
            Ok(()) => return Ok(()),
            Err(e) => Some(e),
        }
    } else {
        None
    };
    let mut channels = elements.into_iter().filter(|&element| element != kAudioObjectPropertyElementMain).peekable();
    if channels.peek().is_none() {
        return first.map_or(Ok(()), Err);
    }
    for element in channels {
        hal::set_at::<u32>(device, kAudioDevicePropertyMute, kAudioObjectPropertyScopeOutput, element, u32::from(muted))?;
    }
    Ok(())
}

pub fn snapshot() -> Result<Snapshot, String> {
    read_snapshot().map_err(unreadable)
}

/// Reads a snapshot that also tells which apps may not have their volume, and that no sound arrives, which is how missing permission shows.
pub fn sync_snapshot() -> Result<Snapshot, String> {
    let mut snapshot = snapshot()?;
    let mix = mix();
    let uncertain = uncertain(&mix.adjusted, &snapshot.apps);
    let silenced = mix.silenced.then(|| "No system audio received. Check Refect's permission in System Settings under Privacy & Security.".into());
    let errors: Vec<String> = uncertain.into_iter().chain(silenced).collect();
    snapshot.route_error = (!errors.is_empty()).then(|| errors.join(" "));
    Ok(snapshot)
}

fn adjust(process: u32, change: impl FnOnce(&mut Adjusted)) -> Result<(), String> {
    // Refect must never capture itself.
    if process == std::process::id() {
        return Err(app_failed(format!("process {process} plays no audio")));
    }
    // A listed app that is paused or silent has no audio object right now; its volume and mute
    // still apply when it plays again, so an ordinary running process is enough.
    let object = process_object(process).map_err(app_failed)?;
    let started = started(process).map_err(app_failed)?;
    let started = started.ok_or_else(|| app_failed(format!("process {process} plays no audio")))?;
    let mut mix = mix();
    mix.prune();
    if mix.playback.is_none() {
        return Err(app_failed("the audio engine is not running"));
    }
    let known = mix.adjusted.iter().position(|a| a.process == process);
    let at = known.unwrap_or_else(|| {
        mix.adjusted.push(Adjusted { process, started, volume: 1.0, mute: false, object, unfound: Vec::new(), sure: object.is_some(), unread: Vec::new(), gain: Arc::new(AtomicU32::new(1f32.to_bits())) });
        mix.adjusted.len() - 1
    });
    let app = &mut mix.adjusted[at];
    (app.object, app.unfound) = (object, Vec::new());
    app.sure = object.is_some();
    change(app);
    app.gain.store(if app.mute { 0f32 } else { app.volume }.to_bits(), Relaxed);
    Ok(())
}

pub fn set_app_volume(id: u32, volume: f32) -> Result<(), String> {
    if volume.is_nan() {
        return Err(app_failed("the volume is not a number"));
    }
    adjust(id, |app| app.volume = volume.clamp(0.0, 1.0))
}

pub fn set_app_mute(id: u32, mute: bool) -> Result<(), String> {
    adjust(id, |app| app.mute = mute)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_are_named_after_their_app() {
        let helper = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(app_name(helper), "Google Chrome");
        assert_eq!(app_name("/usr/bin/afplay"), "afplay");
    }

    #[test]
    fn processes_are_told_apart_by_their_start() {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        let own = started(std::process::id()).unwrap().unwrap();
        assert!((now - 3_600..=now).contains(&own.0) && own.1 < 1_000_000, "{own:?}");
        // Process 1 belongs to another user.
        assert!(started(1).unwrap().is_some_and(|first| first.0 < own.0));
        assert_eq!(started(999_999).unwrap(), None);
    }

    fn muted(process: u32, object: AudioObjectID) -> Adjusted {
        let gain = Arc::new(AtomicU32::new(0));
        let (object, unfound, unread) = (Some(object), Vec::new(), Vec::new());
        Adjusted { process, started: (0, 0), volume: 1.0, mute: true, object, unfound, sure: false, unread, gain }
    }

    #[test]
    fn an_app_that_cannot_be_found_stays_apart_unless_its_object_is_known_to_be_wrong() {
        let mut app = muted(7, 70);
        app.find(Err("busy"), |object| Ok(object == 70));
        assert!(app.object == Some(70) && app.doubts().next().is_none(), "the mute still holds");
        app.find(Err("busy"), |_| Err("busy too"));
        assert!(app.object == Some(70) && app.doubts().eq(["busy", "busy too"]), "nobody knows whether it holds");
        app.find(Err("busy"), |_| Ok(false));
        assert!(app.object.is_none() && app.doubts().eq(["busy"]), "the app has another object now");
        app.find(Ok::<_, &str>(Some(71)), |_| Ok(false));
        assert!(app.object == Some(71) && app.doubts().next().is_none());
    }

    #[test]
    fn uncertain_apps_and_their_causes_are_each_named_once() {
        let shown = |id, name: &str| AppStream { id, name: name.into(), detail: String::new(), volume: 1.0, mute: true, sink: String::new() };
        let apps = [shown(1, "Music"), shown(2, "Web"), shown(3, "Web"), shown(4, "Quiet")];
        let mut adjusted = [muted(1, 10), muted(2, 20), muted(3, 30), muted(4, 40), muted(5, 50)];
        assert_eq!(uncertain(&adjusted, &apps), None);
        adjusted[0].unread = vec!["denied".into()];
        adjusted[0].find(Err("busy"), |_| Err("busy too"));
        adjusted[1].find(Err("busy"), |_| Err("busy"));
        adjusted[2].object = None;
        adjusted[2].find(Err("busy"), |_| Ok(false));
        adjusted[3].find(Err("sure"), |_| Ok(true));
        adjusted[4].find(Err("ended"), |_| Err("ended"));
        let told = uncertain(&adjusted, &apps).unwrap();
        assert_eq!(told, "App volume or mute may not apply to Music, Web: denied; busy; busy too.");
    }

    #[test]
    fn a_volume_that_is_not_a_number_is_refused() {
        assert!(set_app_volume(1, f32::NAN).unwrap_err().contains("not a number"));
    }
}
