//! Noise control (ANC, transparency, adaptive) for supported Bluetooth headphones.
//!
//! Only Linux talks to headsets directly. Other platforms keep the same API and simply
//! report no supported device, so the interface stays hidden there.

use std::sync::{Arc, Mutex};

/// A noise-control mode offered by a headset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoiseMode {
    Off,
    Anc,
    Transparency,
    Adaptive,
}

impl NoiseMode {
    pub fn key(self) -> &'static str {
        match self {
            NoiseMode::Off => "off",
            NoiseMode::Anc => "anc",
            NoiseMode::Transparency => "transparency",
            NoiseMode::Adaptive => "adaptive",
        }
    }

    pub fn parse(key: &str) -> Option<NoiseMode> {
        match key.trim().to_ascii_lowercase().as_str() {
            "off" => Some(NoiseMode::Off),
            "anc" | "noise-cancelling" | "noise-canceling" | "noise_cancelling" | "nc" => Some(NoiseMode::Anc),
            "transparency" | "transparent" | "ambient" => Some(NoiseMode::Transparency),
            "adaptive" => Some(NoiseMode::Adaptive),
            _ => None,
        }
    }
}

/// What the selected output headset can do right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoiseControl {
    /// Friendly headset name.
    pub device: String,
    /// Protocol family label ("AirPods", "Sony", "Bose", "Soundcore", "Galaxy Buds").
    pub family: &'static str,
    /// Modes the device supports, in display order.
    pub modes: Vec<NoiseMode>,
    /// Current mode.
    pub mode: NoiseMode,
}

#[cfg(target_os = "linux")]
mod airpods;
#[cfg(target_os = "linux")]
mod bose;
#[cfg(target_os = "linux")]
mod device;
#[cfg(target_os = "linux")]
mod galaxy;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
mod soundcore;
#[cfg(target_os = "linux")]
mod sony;

#[cfg(target_os = "linux")]
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
#[cfg(target_os = "linux")]
use std::thread::{self, JoinHandle};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

/// Handle to the background headset-control worker.
pub struct PeripheralHandle {
    #[cfg(target_os = "linux")]
    commands: Sender<Command>,
    state: Arc<Mutex<Option<NoiseControl>>>,
    #[cfg(target_os = "linux")]
    thread: Option<JoinHandle<()>>,
}

#[cfg(target_os = "linux")]
enum Command {
    Target(String),
    SetMode(NoiseMode, Sender<Result<(), String>>),
    Stop(Sender<()>),
}

impl PeripheralHandle {
    /// Starts the worker. It does nothing until the session picks an output.
    pub fn spawn() -> PeripheralHandle {
        let state = Arc::new(Mutex::new(None));
        #[cfg(target_os = "linux")]
        {
            let (commands, received) = mpsc::channel();
            let worker_state = state.clone();
            let thread = thread::Builder::new()
                .name("refect-headset".into())
                .spawn(move || worker(received, worker_state))
                .ok();
            PeripheralHandle { commands, state, thread }
        }
        #[cfg(not(target_os = "linux"))]
        {
            PeripheralHandle { state }
        }
    }

    /// Tells the worker which hardware output is playing now.
    pub fn set_target(&self, output: &str) {
        #[cfg(target_os = "linux")]
        {
            let _ = self.commands.send(Command::Target(output.to_string()));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = output;
    }

    /// The active headset's controls, or None when the output has no supported headset.
    pub fn state(&self) -> Option<NoiseControl> {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Asks the headset to switch noise mode and waits for it to be sent.
    pub fn set_mode(&self, mode: NoiseMode) -> Result<(), String> {
        #[cfg(target_os = "linux")]
        {
            let (reply, answer) = mpsc::channel();
            self.commands
                .send(Command::SetMode(mode, reply))
                .map_err(|_| "Headset control is not running.".to_string())?;
            answer
                .recv_timeout(Duration::from_secs(4))
                .map_err(|_| "The headset did not respond in time.".to_string())?
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = mode;
            Err("Headset noise control is not available on this system.".into())
        }
    }
}

impl Drop for PeripheralHandle {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        {
            let (done, waited) = mpsc::channel();
            let finished = self.commands.send(Command::Stop(done)).is_ok()
                && waited.recv_timeout(Duration::from_millis(300)).is_ok();
            if let Some(thread) = self.thread.take() {
                // A worker blocked in a Bluetooth call is detached instead of delaying quit;
                // the process or the next test can finish without waiting on a headset.
                if finished && thread.join().is_err() {
                    eprintln!("refect: the headset control thread panicked");
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
enum Active {
    AirPods {
        mac: String,
        session: airpods::Session,
        state: NoiseControl,
    },
    Rfcomm {
        mac: String,
        name: String,
        kind: RfcommKind,
        state: NoiseControl,
        failures: u8,
        next_poll: Instant,
    },
}

#[cfg(target_os = "linux")]
enum RfcommKind {
    Sony(sony::Config),
    Bose(bose::Profile),
    Soundcore(soundcore::Config),
    Galaxy(galaxy::Config),
}

#[cfg(target_os = "linux")]
const RETRY_PROBE: Duration = Duration::from_secs(10);
#[cfg(target_os = "linux")]
const RFCOMM_POLL: Duration = Duration::from_secs(12);
#[cfg(target_os = "linux")]
const TICK: Duration = Duration::from_millis(100);

#[cfg(target_os = "linux")]
fn publish(state: &Arc<Mutex<Option<NoiseControl>>>, next: Option<NoiseControl>) {
    let mut held = state.lock().unwrap_or_else(|e| e.into_inner());
    if *held != next {
        *held = next;
    }
}

#[cfg(target_os = "linux")]
fn worker(received: Receiver<Command>, shared: Arc<Mutex<Option<NoiseControl>>>) {
    let mut target = String::new();
    let mut active: Option<Active> = None;
    let mut next_probe = Instant::now();
    let mut applied_target = String::new();

    loop {
        let wait = if active.is_some() { TICK } else { Duration::from_millis(250) };
        let event = received.recv_timeout(wait);
        match event {
            Ok(Command::Stop(done)) => {
                let _ = done.send(());
                break;
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Ok(Command::Target(next)) => {
                if next != target {
                    target = next;
                    active = None;
                    publish(&shared, None);
                    next_probe = Instant::now();
                }
            }
            Ok(Command::SetMode(mode, reply)) => {
                let result = apply_mode(&mut active, mode, &shared);
                let _ = reply.send(result);
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        // Apply target changes even when they arrive while a probe is in progress.
        if target != applied_target {
            applied_target.clone_from(&target);
            if target != active_mac(&active).unwrap_or_default() {
                active = None;
                publish(&shared, None);
                next_probe = Instant::now();
            }
        }

        // Keep the active connection alive and in sync.
        let mut drop_active = false;
        if let Some(current) = active.as_mut() {
            match current {
                Active::AirPods { session, state, .. } => match session.poll() {
                    Ok(true) => {
                        *state = session.control();
                        publish(&shared, Some(state.clone()));
                    }
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("refect: headset control ended: {error}");
                        drop_active = true;
                    }
                },
                Active::Rfcomm { mac, name, kind, state, failures, next_poll } => {
                    if Instant::now() >= *next_poll {
                        let result = poll_rfcomm(kind, mac, name);
                        match result {
                            Ok(next) => {
                                *state = next;
                                *failures = 0;
                                publish(&shared, Some(state.clone()));
                            }
                            Err(_) => {
                                *failures = failures.saturating_add(1);
                                if *failures >= 2 {
                                    drop_active = true;
                                }
                            }
                        }
                        *next_poll = Instant::now() + RFCOMM_POLL;
                    }
                }
            }
        }
        if drop_active {
            active = None;
            publish(&shared, None);
            next_probe = Instant::now() + RETRY_PROBE;
        }

        // Try to pick up the current output's headset.
        if active.is_none() && !target.is_empty() && Instant::now() >= next_probe {
            match probe(&target) {
                Ok(Some(found)) => {
                    publish(&shared, Some(found.state().clone()));
                    active = Some(found);
                }
                Ok(None) => {
                    publish(&shared, None);
                    next_probe = Instant::now() + RETRY_PROBE;
                }
                Err(_) => {
                    publish(&shared, None);
                    next_probe = Instant::now() + RETRY_PROBE;
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Active {
    fn state(&self) -> &NoiseControl {
        match self {
            Active::AirPods { state, .. } | Active::Rfcomm { state, .. } => state,
        }
    }
}

#[cfg(target_os = "linux")]
fn active_mac(active: &Option<Active>) -> Option<String> {
    active.as_ref().map(|current| match current {
        Active::AirPods { mac, .. } | Active::Rfcomm { mac, .. } => mac.clone(),
    })
}

#[cfg(target_os = "linux")]
fn apply_mode(active: &mut Option<Active>, mode: NoiseMode, shared: &Arc<Mutex<Option<NoiseControl>>>) -> Result<(), String> {
    let Some(current) = active.as_mut() else {
        return Err("No supported headset is selected.".into());
    };
    let available = current.state().modes.clone();
    if !available.contains(&mode) {
        return Err("This headset does not offer that noise mode.".into());
    }
    let result = match current {
        Active::AirPods { session, state, .. } => session.set_mode(mode).map(|next| {
            *state = next;
        }),
        Active::Rfcomm { mac, name, kind, state, failures, next_poll } => {
            let result = set_rfcomm(kind, mac, name, mode);
            match result {
                Ok(next) => {
                    *state = next;
                    *failures = 0;
                    *next_poll = Instant::now() + RFCOMM_POLL;
                    Ok(())
                }
                Err(error) => Err(error),
            }
        }
    };
    result?;
    publish(shared, Some(current.state().clone()));
    Ok(())
}

#[cfg(target_os = "linux")]
fn probe(output: &str) -> Result<Option<Active>, String> {
    let Some(mac) = device::mac_from_output_name(output) else { return Ok(None) };
    let Some(info) = device::info_for(&mac) else { return Ok(None) };
    if !info.connected {
        return Ok(None);
    }
    let name = info.display_name();
    match classify(&info) {
        Some(Family::AirPods) => {
            let session = airpods::connect(&mac, &name, &info)?;
            let state = session.control();
            if state.modes.len() <= 1 {
                return Ok(None);
            }
            Ok(Some(Active::AirPods { mac, session, state }))
        }
        Some(Family::Sony) => {
            let Some(config) = sony::resolve(&mac, &info) else { return Ok(None) };
            let state = sony::query(&mac, &config, &name)?;
            Ok(Some(Active::Rfcomm {
                mac,
                name,
                kind: RfcommKind::Sony(config),
                state,
                failures: 0,
                next_poll: Instant::now() + RFCOMM_POLL,
            }))
        }
        Some(Family::Bose) => {
            let Some(profile) = bose::profile(&info) else { return Ok(None) };
            let state = bose::query(&mac, &profile, &name)?;
            Ok(Some(Active::Rfcomm {
                mac,
                name,
                kind: RfcommKind::Bose(profile),
                state,
                failures: 0,
                next_poll: Instant::now() + RFCOMM_POLL,
            }))
        }
        Some(Family::Soundcore) => {
            let Some(config) = soundcore::resolve(&mac, &info) else { return Ok(None) };
            let state = soundcore::query(&mac, &config, &name)?;
            Ok(Some(Active::Rfcomm {
                mac,
                name,
                kind: RfcommKind::Soundcore(config),
                state,
                failures: 0,
                next_poll: Instant::now() + RFCOMM_POLL,
            }))
        }
        Some(Family::Galaxy) => {
            let Some(config) = galaxy::resolve(&mac, &info) else { return Ok(None) };
            let state = galaxy::query(&mac, &config, &name)?;
            Ok(Some(Active::Rfcomm {
                mac,
                name,
                kind: RfcommKind::Galaxy(config),
                state,
                failures: 0,
                next_poll: Instant::now() + RFCOMM_POLL,
            }))
        }
        None => Ok(None),
    }
}

#[cfg(target_os = "linux")]
#[derive(Debug, PartialEq, Eq)]
enum Family {
    AirPods,
    Sony,
    Bose,
    Soundcore,
    Galaxy,
}

#[cfg(target_os = "linux")]
fn classify(info: &device::BtInfo) -> Option<Family> {
    const AIRPODS_UUID: &str = "74ec2172-0bad-4d01-8f77-997b2be0722a";
    const SONY_V2_UUID: &str = "956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
    const SONY_V1_UUID: &str = "96cc203e-5068-46ad-b32d-e316f5e069ba";
    const BOSE_UUID: &str = "00000000-deca-fade-deca-deafdecacaff";
    const SOUNDCORE_UUID: &str = "0cf12d31-fac3-4553-bd80-d6832e7b3004";
    const GALAXY_UUID: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";
    let text = info.searchable();
    if info.has_uuid(AIRPODS_UUID) || text.contains("airpods") || text.contains("beats") {
        return Some(Family::AirPods);
    }
    if info.has_uuid(BOSE_UUID)
        || ["bose", "quietcomfort", "soundlink", "qc35", "qc45", "qc ultra", "noise cancelling headphones 700"]
            .iter()
            .any(|key| text.contains(key))
    {
        if bose::profile(info).is_some() {
            return Some(Family::Bose);
        }
    }
    if info.has_uuid(SONY_V2_UUID)
        || info.has_uuid(SONY_V1_UUID)
        || ["wh-", "wf-", "1000x", "linkbuds", "ult wear", "wi-1000", "mdr-1000"].iter().any(|key| text.contains(key))
    {
        return Some(Family::Sony);
    }
    if info.has_uuid(GALAXY_UUID) || text.contains("galaxy buds") {
        return Some(Family::Galaxy);
    }
    if info.has_uuid(SOUNDCORE_UUID)
        || ["soundcore", "anker", "q20i", "q30", "q35", "q45", "life q", "liberty", "space one"]
            .iter()
            .any(|key| text.contains(key))
    {
        return Some(Family::Soundcore);
    }
    None
}

#[cfg(target_os = "linux")]
fn poll_rfcomm(kind: &RfcommKind, mac: &str, name: &str) -> Result<NoiseControl, String> {
    match kind {
        RfcommKind::Sony(config) => sony::query(mac, config, name),
        RfcommKind::Bose(profile) => bose::query(mac, profile, name),
        RfcommKind::Soundcore(config) => soundcore::query(mac, config, name),
        RfcommKind::Galaxy(config) => galaxy::query(mac, config, name),
    }
}

#[cfg(target_os = "linux")]
fn set_rfcomm(kind: &RfcommKind, mac: &str, name: &str, mode: NoiseMode) -> Result<NoiseControl, String> {
    match kind {
        RfcommKind::Sony(config) => sony::set_mode(mac, config, name, mode),
        RfcommKind::Bose(profile) => bose::set_mode(mac, profile, name, mode),
        RfcommKind::Soundcore(config) => soundcore::set_mode(mac, config, name, mode),
        RfcommKind::Galaxy(config) => galaxy::set_mode(mac, config, name, mode),
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    fn info(name: &str, product: Option<u16>) -> device::BtInfo {
        device::BtInfo { name: name.into(), product_id: product, ..device::BtInfo::default() }
    }

    #[test]
    fn recognizes_supported_headsets_and_ignores_speakers() {
        assert_eq!(classify(&info("AirPods Pro", None)), Some(Family::AirPods));
        assert_eq!(classify(&info("WH-1000XM5", None)), Some(Family::Sony));
        assert_eq!(classify(&info("Bose QC Ultra 2", Some(0x4082))), Some(Family::Bose));
        assert_eq!(classify(&info("Soundcore Q20i", None)), Some(Family::Soundcore));
        assert_eq!(classify(&info("Galaxy Buds2 Pro", None)), Some(Family::Galaxy));
        assert_eq!(classify(&info("Built-in Audio Analog Stereo", None)), None);
        assert_eq!(classify(&info("JBL Flip 6", None)), None);
        assert_eq!(classify(&info("Bose SoundLink", Some(0x400a))), None);
    }

    #[test]
    fn speaker_output_has_no_headset_controls() {
        let handle = PeripheralHandle::spawn();
        handle.set_target("alsa_output.pci-0000_00_1f.3.analog-stereo");
        assert!(handle.state().is_none());
        assert!(handle.set_mode(NoiseMode::Anc).is_err());
    }
}