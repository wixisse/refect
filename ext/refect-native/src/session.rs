//! The session: one thread owns the presets, the engine and the last look at the system's audio.

use crate::commands;
use refect_audio::peripheral::{NoiseControl, NoiseMode, PeripheralHandle};
use refect_audio::{DeviceRole, Handle, OutputDevice, Shared, Snapshot, Status, device_role, next_output, system};
use refect_core::appearance::{self, Surroundings};
use refect_core::control::{Listener, Server};
use refect_core::instance::Instance;
use refect_core::omarchy::{self, Omarchy};
use refect_core::paths::{run_dir, write_atomic};
use refect_core::settings::ThemeMode;
use refect_core::state::State;
use serde_json::{Value, json};
use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

/// How often the engine's state is checked.
const TICK: Duration = Duration::from_millis(100);
const THEME_CHECK: Duration = Duration::from_millis(750);
const PUBLISH_CHECK: Duration = Duration::from_secs(1);
const REPLY_TIMEOUT: Duration = Duration::from_secs(2);
/// Linux also reports changes as they happen.
const RESCAN: Duration = Duration::from_secs(if cfg!(target_os = "linux") { 5 } else { 1 });

enum Event {
    /// What to do, when it was asked, and where the answer goes.
    Command(Value, Instant, Sender<Value>),
    /// When the look began, and what it saw.
    Look(Instant, Result<Snapshot, String>),
    LookingStopped(String),
    ControlStopped(String),
    Surroundings(Surroundings),
    Stop,
}

/// The thread that looks at outputs and apps.
struct Watch {
    /// Asks for a new look; the thread ends when it is dropped.
    rescan: Option<Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.rescan = None;
        if self.thread.take().is_some_and(|thread| thread.join().is_err()) {
            eprintln!("refect: the audio sync thread panicked");
        }
    }
}

/// Where something can be wrong, the most important first.
const PARTS: [&str; 10] = ["engine", "control", "look", "output", "route", "presets", "autoload", "theme", "omarchy", "mirror"];

struct Audio {
    /// Ends before the engine: a late look would take the default output again.
    watch: Watch,
    engine: Handle,
    peripheral: PeripheralHandle,
}

/// What the window reads without waiting for the session.
#[derive(Default)]
pub struct View {
    /// How often the status changed, and the status.
    status: Mutex<(u64, String)>,
    meters: OnceLock<Arc<Shared>>,
    /// When the UI last read the headroom, so a long gap does not replay an old peak.
    headroom_at: Mutex<Option<Instant>>,
}

impl View {
    /// How often the status changed, and the status; empty before the first.
    pub fn status(&self) -> MutexGuard<'_, (u64, String)> {
        self.status.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The output spectrum, one level from 0 to 1 per bar; empty unless the engine runs.
    pub fn spectrum(&self) -> Vec<f32> {
        let running = self.meters.get().filter(|meters| meters.status().state == 1);
        running.map(|meters| meters.spectrum().to_vec()).unwrap_or_default()
    }

    /// The rate the engine filters at, in Hz; 0 before it runs.
    pub fn rate(&self) -> u32 {
        self.meters.get().map_or(0, |meters| meters.rate())
    }

    /// RMS level of the last played block, linear amplitude; 0 while the engine is not running.
    pub fn rms(&self) -> f32 {
        self.meters.get().filter(|meters| meters.status().state == 1).map_or(0.0, |meters| meters.rms())
    }

    /// How much room is left before the output clips, in dB; 60 while the engine is quiet or not running.
    pub fn headroom(&self) -> f32 {
        let running = self.meters.get().filter(|meters| meters.status().state == 1);
        let peak = if let Some(meters) = running {
            let mut last = self.headroom_at.lock().unwrap_or_else(PoisonError::into_inner);
            let fresh = last.is_some_and(|at| at.elapsed() < Duration::from_millis(500));
            *last = Some(Instant::now());
            drop(last);
            let window = meters.take_out_peak();
            if fresh { window } else { meters.levels().out_peak }
        } else {
            0.0
        };
        let peak_db = if peak > 1e-5 { (20.0 * peak.log10()).max(-60.0) } else { -60.0 };
        (-peak_db).clamp(-120.0, 60.0)
    }

    /// Current dynamics compressor gain reduction, in dB; 0 when off or quiet.
    pub fn gain_reduction(&self) -> f32 {
        self.meters.get().filter(|meters| meters.status().state == 1).map_or(0.0, |meters| meters.gain_reduction())
    }

    /// Smoothed stereo side energy share, 0 mono .. 1 anti-phase; 0 while not running.
    pub fn stereo_width(&self) -> f32 {
        self.meters.get().filter(|meters| meters.status().state == 1).map_or(0.0, |meters| meters.stereo_width())
    }

    /// Smoothed left-minus-right energy balance, -1 left .. 0 centre .. 1 right.
    pub fn pan_balance(&self) -> f32 {
        self.meters.get().filter(|meters| meters.status().state == 1).map_or(0.0, |meters| meters.pan_balance())
    }

    /// Current 8D orbit position (horizontal, front), or None outside the 8D mode.
    pub fn orbit(&self) -> Option<(f32, f32)> {
        self.meters.get().filter(|meters| meters.status().state == 1).and_then(|meters| meters.orbit())
    }
}

/// What decides where the playback stream should go: the output to take, the system's default, whether the stream was moved, and the outputs.
type Choice = (String, String, bool, Vec<String>);

/// Has the playback stream sit on `output`; macOS taps every app into it.
fn relocate(snapshot: &mut Snapshot, output: Option<String>) {
    if cfg!(target_os = "macos") {
        snapshot.apps.iter_mut().for_each(|app| app.sink = output.clone().unwrap_or_default());
    }
    snapshot.playback_sink = output;
}

/// Lower-case text from every hint an output gives, for matching without caring about case.
fn device_text(output: &OutputDevice) -> String {
    format!("{} {} {} {} {}", output.name, output.label, output.detail, output.form_factor, output.icon).to_ascii_lowercase()
}

/// A stable category for suggestions and surfaces that should not know internal switching roles.
pub(crate) fn output_category(output: &OutputDevice) -> &'static str {
    match device_role(output) {
        DeviceRole::Personal => "headphones",
        DeviceRole::Internal => "speaker",
        DeviceRole::Display => "display",
        DeviceRole::External => "external",
        DeviceRole::Unknown => "unknown",
    }
}

fn device_score(output: &OutputDevice) -> u8 {
    let text = device_text(output);
    let form = output.form_factor.trim().to_ascii_lowercase();
    let icon = output.icon.trim().to_ascii_lowercase();
    if device_role(output) == DeviceRole::Personal {
        if form == "headset" || form == "headphones" {
            0
        } else if icon.contains("headset") || icon.contains("headphone") {
            1
        } else if ["headphone", "headset", "earbud", "earphone", "airpod", "buds", "in-ear", "iem"].iter().any(|key| text.contains(key)) {
            2
        } else {
            3
        }
    } else if text.contains("usb") {
        4
    } else {
        5
    }
}

/// A newly connected output worth moving to on its own. A fresh personal device always wins
/// when one arrives; non-personal devices only count when one arrives by itself and is external
/// (a USB DAC or generic adapter). Monitors, docks with several new ports, and built-in speakers
/// never pull audio away.
fn pick_new_output<'a>(before: &Snapshot, after: &'a Snapshot, current: &str) -> Option<&'a str> {
    let fresh: Vec<&OutputDevice> = after
        .outputs
        .iter()
        .filter(|output| output.name != current && !before.outputs.iter().any(|old| old.name == output.name))
        .collect();
    if fresh.is_empty() {
        return None;
    }
    if let Some(chosen) = fresh.iter().find(|output| after.default_sink == output.name) {
        return Some(chosen.name.as_str());
    }
    let mut personal: Vec<&OutputDevice> = fresh.iter().copied().filter(|output| device_role(output) == DeviceRole::Personal).collect();
    if !personal.is_empty() {
        personal.sort_by(|a, b| device_score(a).cmp(&device_score(b)).then_with(|| a.label.cmp(&b.label)).then_with(|| a.name.cmp(&b.name)));
        return Some(personal[0].name.as_str());
    }
    let current_personal = after.outputs.iter().find(|output| output.name == current).is_some_and(|output| device_role(output) == DeviceRole::Personal);
    if !current_personal && fresh.len() == 1 && device_role(fresh[0]) == DeviceRole::External {
        return Some(fresh[0].name.as_str());
    }
    None
}

pub struct Session {
    pub state: State,
    pub snapshot: Snapshot,
    audio: Option<Audio>,
    status: Option<Status>,
    /// The system default last followed.
    followed: String,
    /// The choice that failed; it is tried again once any part of it changes.
    failed: Option<Choice>,
    /// When the user last chose an output; earlier looks do not decide it.
    output_at: Option<Instant>,
    /// The last non-headphone output, to return to when headphones leave.
    return_to: String,
    /// When the user last changed an app; earlier looks may show it as it was.
    apps_at: Option<Instant>,
    /// The user opened or edited a preset, so the first output keeps it.
    kept: bool,
    around: Surroundings,
    omarchy: Option<Omarchy>,
    omarchy_stamp: Option<omarchy::Stamp>,
    mirror: PathBuf,
    published: String,
    view: Arc<View>,
    /// What is wrong now, by where it went wrong.
    problems: BTreeMap<&'static str, String>,
    /// The first look at the audio after startup, which restores the saved output.
    first_look: bool,
    /// Noise control reported by the selected output's headset, when supported.
    noise: Option<NoiseControl>,
    /// The output last sent to the headset worker.
    noise_target: String,
}

impl Session {
    /// A session without audio that mirrors its status to `mirror`.
    pub fn new(state: State, mirror: PathBuf, around: Surroundings) -> Session {
        let mut session = Session {
            state,
            snapshot: Snapshot { outputs: Vec::new(), apps: Vec::new(), playback_sink: None, default_sink: String::new(), route_error: None },
            audio: None,
            status: None,
            followed: String::new(),
            failed: None,
            output_at: None,
            return_to: String::new(),
            apps_at: None,
            kept: false,
            around,
            omarchy: None,
            omarchy_stamp: None,
            mirror,
            published: String::new(),
            view: Arc::default(),
            problems: BTreeMap::new(),
            first_look: true,
            noise: None,
            noise_target: String::new(),
        };
        session.check_state();
        session
    }

    /// Keeps the current problem of one part and logs it when it changes.
    fn report(&mut self, part: &'static str, problem: Option<String>) {
        if self.problems.get(part) == problem.as_ref() {
            return;
        }
        match problem {
            Some(problem) => {
                eprintln!("refect: {problem}");
                self.problems.insert(part, problem);
            }
            None => {
                self.problems.remove(part);
            }
        }
    }

    pub(crate) fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// The most important thing that is wrong now.
    pub(crate) fn problem(&self) -> Option<&str> {
        PARTS.iter().find_map(|part| self.problems.get(part)).map(String::as_str)
    }

    /// Finds what is wrong with the settings, presets and links as they are now.
    pub(crate) fn check_state(&mut self) {
        let unread = self.state.errors().collect::<Vec<_>>().join(" ");
        self.report("presets", (!unread.is_empty()).then_some(unread));
        self.report("autoload", self.state.link_error(&self.output()));
        self.report("theme", appearance::theme_error(self.state.settings()));
    }

    /// Keeps the open preset when the first output is found.
    pub(crate) fn keep_preset(&mut self) {
        self.kept = true;
    }

    pub(crate) fn output(&self) -> String {
        match &self.audio {
            Some(audio) if self.state.output().is_empty() => audio.engine.device(),
            _ => self.state.output().into(),
        }
    }

    pub(crate) fn appearance(&self) -> Value {
        appearance::data(self.state.settings(), self.omarchy.as_ref(), self.around)
    }

    /// The selected output headset's noise-control capabilities and current mode.
    pub(crate) fn noise_control(&self) -> Option<&NoiseControl> {
        self.noise.as_ref()
    }

    /// Follows the selected output and any mode change the headset reports.
    fn sync_noise(&mut self) -> bool {
        let target = self.output();
        let Some(audio) = self.audio.as_ref() else { return false };
        if target != self.noise_target {
            self.noise_target = target;
            audio.peripheral.set_target(&self.noise_target);
        }
        let next = audio.peripheral.state();
        if next != self.noise {
            self.noise = next;
            true
        } else {
            false
        }
    }

    /// Sends a noise mode change to the selected output's headset.
    pub(crate) fn set_noise_mode(&mut self, mode: &str) -> Result<(), String> {
        let mode = NoiseMode::parse(mode).ok_or("mode must be off, anc, transparency or adaptive")?;
        let result = match self.audio.as_ref() {
            Some(audio) => audio.peripheral.set_mode(mode),
            None => Err("No supported headset is selected.".into()),
        };
        result?;
        self.sync_noise();
        Ok(())
    }

    fn apply(&self) {
        if let Some(audio) = &self.audio {
            let settings = self.state.settings();
            audio.engine.set_preset(&self.state.engine_preset());
            audio.engine.set_spatial(&settings.spatial);
            audio.engine.set_dynamics(&settings.dynamics);
            audio.engine.set_bass(&settings.bass);
            audio.engine.set_output_stage(&settings.output_stage);
            audio.engine.set_bypass(self.state.bypass());
        }
    }

    pub(crate) fn rescan(&self) {
        if let Some(rescan) = self.audio.as_ref().and_then(|audio| audio.watch.rescan.as_ref()) {
            // Looking has stopped when this fails, which is reported already.
            let _ = rescan.send(());
        }
    }

    /// Whether the playback stream was last seen on another output.
    fn strayed(&self, output: &str) -> bool {
        self.snapshot.playback_sink.as_deref().is_some_and(|sink| sink != output)
    }

    fn send_to(&mut self, output: &str) -> Result<(), String> {
        if let Some(audio) = &self.audio {
            if audio.engine.device() != output || self.strayed(output) {
                audio.engine.set_device(output).map_err(|e| format!("Could not switch output: {e}"))?;
            }
        }
        relocate(&mut self.snapshot, Some(output.into()));
        Ok(())
    }

    fn play_into(&mut self, output: &str) -> Result<(), String> {
        let previous = self.output();
        if !previous.is_empty() && previous != output {
            self.state.remember_device_chain(&previous);
        }
        self.send_to(output)?;
        if self.kept && self.state.output().is_empty() {
            self.state.note_output(output);
        } else {
            // `check_state` reports a link that cannot open.
            let _ = self.state.set_output(output);
        }
        let _ = self.state.remember_output(output);
        self.state.restore_device_chain(output);
        self.apply();
        Ok(())
    }

    pub(crate) fn switch_output(&mut self, i: usize) -> Result<(), String> {
        let output = self.snapshot.outputs.get(i).ok_or("no such output device")?.name.clone();
        self.play_into(&output)?;
        if self.snapshot.outputs.iter().find(|o| o.name == output).is_some_and(|o| device_role(o) != DeviceRole::Personal) {
            self.return_to = output.clone();
        }
        self.report("output", None);
        self.followed = self.snapshot.default_sink.clone();
        self.failed = None;
        self.output_at = Some(Instant::now());
        self.rescan();
        Ok(())
    }

    /// Follows the system's default output again from the next look on.
    pub(crate) fn follow_again(&mut self) {
        self.followed.clear();
        self.failed = None;
    }

    pub(crate) fn set_app_mute(&mut self, members: &[usize], mute: bool) -> Result<(), String> {
        if self.audio.is_some() {
            for &i in members {
                system::set_app_mute(self.snapshot.apps[i].id, mute)?;
            }
            self.snapshot.apps = system::snapshot()?.apps;
        } else {
            for &i in members {
                self.snapshot.apps[i].mute = mute;
            }
        }
        self.apps_at = Some(Instant::now());
        self.rescan();
        Ok(())
    }

    pub(crate) fn set_app_volume(&mut self, members: &[usize], volume: f32) -> Result<(), String> {
        if self.audio.is_some() {
            for &i in members {
                system::set_app_volume(self.snapshot.apps[i].id, volume)?;
            }
            self.snapshot.apps = system::snapshot()?.apps;
        } else {
            for &i in members {
                self.snapshot.apps[i].volume = volume;
            }
        }
        self.apps_at = Some(Instant::now());
        self.rescan();
        Ok(())
    }

    /// The quiet output to return to when the current one disappears. Headphones leave to the
    /// speaker or interface heard before them, not to the first device in the list.
    fn return_output<'a>(&self, snapshot: &'a Snapshot, current: &str) -> Option<&'a str> {
        let find = |name: &str| snapshot.outputs.iter().find(|output| output.name == name);
        if !self.return_to.is_empty() && self.return_to != current {
            if let Some(previous) = find(&self.return_to).filter(|output| device_role(output) != DeviceRole::Personal) {
                return Some(previous.name.as_str());
            }
        }
        let rank = |role: DeviceRole| match role {
            DeviceRole::Internal => 0u8,
            DeviceRole::External => 1u8,
            DeviceRole::Unknown => 2u8,
            DeviceRole::Display => 3u8,
            DeviceRole::Personal => 4u8,
        };
        snapshot
            .outputs
            .iter()
            .filter(|output| output.name != current && device_role(output) != DeviceRole::Personal)
            .min_by(|a, b| rank(device_role(a)).cmp(&rank(device_role(b))).then_with(|| a.label.cmp(&b.label)).then_with(|| a.name.cmp(&b.name)))
            .map(|output| output.name.as_str())
    }

    /// Takes a new look at the system's audio; says whether anything changed.
    fn look(&mut self, began: Instant, look: Result<Snapshot, String>) -> bool {
        let mut snapshot = match look {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.report("look", Some(error));
                return false;
            }
        };
        self.report("look", None);
        self.report("route", snapshot.route_error.clone());
        let before = |at: Option<Instant>| at.is_some_and(|at| began < at);
        if before(self.apps_at) {
            snapshot.apps.clone_from(&self.snapshot.apps);
        }
        let outdated = before(self.output_at);
        if outdated {
            relocate(&mut snapshot, self.snapshot.playback_sink.clone());
            self.followed.clone_from(&snapshot.default_sink);
        }
        let changed = snapshot != self.snapshot;
        let initial = std::mem::take(&mut self.first_look);
        let saved = self.state.output().to_owned();
        let engine = self.audio.as_ref().map(|audio| audio.engine.device()).unwrap_or_default();
        let is_personal = |name: &str| snapshot.outputs.iter().any(|o| o.name == name && device_role(o) == DeviceRole::Personal);
        // On Windows the engine starts by keeping a headset that was the system default as
        // playback; a previously saved built-in speaker must not pull it back on first look.
        let keep_engine = initial
            && cfg!(windows)
            && self.state.settings().auto_output
            && is_personal(&engine)
            && !is_personal(&saved);
        let saved_present = !saved.is_empty() && snapshot.outputs.iter().any(|o| o.name == saved);
        let preferred = if outdated {
            None
        } else if keep_engine {
            Some(engine)
        } else if initial && saved_present {
            Some(saved)
        } else if self.state.settings().auto_output && !self.snapshot.outputs.is_empty() {
            let current = self.output();
            pick_new_output(&self.snapshot, &snapshot, &current).map(str::to_owned)
        } else {
            None
        };
        self.snapshot = snapshot;
        if !outdated && (changed || self.followed != self.snapshot.default_sink || preferred.is_some()) {
            self.follow(preferred.as_deref());
        }
        self.check_state();
        changed
    }

    /// Moves to the output the system now prefers, or away from one that disappeared.
    fn follow(&mut self, preferred: Option<&str>) {
        let current = self.state.output().to_owned();
        let strayed = self.strayed(&current);
        let prefer = preferred.filter(|name| self.snapshot.outputs.iter().any(|o| o.name == *name));
        let follow = self.state.settings().auto_output && (strayed || self.followed != self.snapshot.default_sink || prefer.is_some());
        let lost = !current.is_empty() && !self.snapshot.outputs.iter().any(|o| o.name == current);
        let fallback = if prefer.is_none() && lost { self.return_output(&self.snapshot, &current).map(str::to_owned) } else { None };
        let Some(next) = prefer.map(str::to_owned).or(fallback).or_else(|| next_output(&self.snapshot, &current, follow).map(str::to_owned)) else {
            // Nothing can be tried until an output is back; a failure stays reported.
            self.failed = None;
            return;
        };
        let outputs = self.snapshot.outputs.iter().map(|o| o.name.clone()).collect();
        let choice = (next, self.snapshot.default_sink.clone(), strayed, outputs);
        if self.failed.as_ref() == Some(&choice) {
            return;
        }
        let chosen = choice.0.clone();
        let chosen_role = self.snapshot.outputs.iter().find(|output| output.name == chosen).map_or(DeviceRole::Unknown, device_role);
        let left_role = self.snapshot.outputs.iter().find(|output| output.name == current).map_or(DeviceRole::Unknown, device_role);
        let switched = if choice.0 == current { self.send_to(&choice.0) } else { self.play_into(&choice.0) };
        if switched.is_ok() {
            if chosen_role == DeviceRole::Personal && current != chosen && left_role != DeviceRole::Personal && left_role != DeviceRole::Unknown {
                self.return_to = current.to_owned();
            } else if chosen_role != DeviceRole::Personal {
                self.return_to = chosen.clone();
            }
            if self.state.output().is_empty() {
                self.state.note_output(&chosen);
                let _ = self.state.remember_output(&chosen);
            }
        }
        self.followed(choice, switched);
    }

    /// Records how following a choice went; a failed one stays reported until another succeeds.
    fn followed(&mut self, choice: Choice, switched: Result<(), String>) {
        match switched {
            Ok(()) => {
                self.followed.clone_from(&choice.1);
                self.failed = None;
                self.report("output", None);
            }
            Err(error) => {
                self.failed = Some(choice);
                self.report("output", Some(error));
            }
        }
    }

    fn check_engine(&mut self) -> bool {
        self.note_engine(self.audio.as_ref().map(|audio| audio.engine.status()))
    }

    fn note_engine(&mut self, status: Option<Status>) -> bool {
        if status == self.status {
            return false;
        }
        self.report("engine", status.as_ref().and_then(|s| s.error.clone()));
        let health = |status: &Option<Status>| status.as_ref().map(|s| (s.state, s.error.clone()));
        if health(&status) != health(&self.status) {
            // An output that refused before may work with the engine as it is now.
            self.failed = None;
        }
        self.status = status;
        true
    }

    pub(crate) fn check_theme(&mut self) -> bool {
        if self.state.settings().theme != ThemeMode::Omarchy {
            self.report("omarchy", None);
            return self.omarchy_stamp.take().is_some();
        }
        let stamp = Some(omarchy::stamp());
        if stamp == self.omarchy_stamp {
            return false;
        }
        self.omarchy_stamp = stamp;
        let loaded = omarchy::load();
        self.report("omarchy", loaded.as_ref().err().cloned());
        self.omarchy = loaded.ok();
        true
    }

    /// Writes the status the Omarchy panel watches, when it changed.
    fn publish(&mut self) {
        let status = json!({"ok": true, "data": commands::status(self)}).to_string();
        {
            let mut shown = self.view.status();
            if shown.1 != status {
                *shown = (shown.0 + 1, status.clone());
            }
        }
        if status == self.published {
            return;
        }
        let written = write_atomic(&self.mirror, &status);
        self.report("mirror", written.as_ref().err().map(|e| format!("Could not write status file to {}: {e}.", self.mirror.display())));
        if written.is_ok() {
            self.published = status;
        }
    }

    fn looking_stopped(&mut self, cause: &str) {
        self.report("look", Some(format!("Output and app sync stopped: {cause}.")));
    }

    /// Carries out a command, unless the client has been told that it failed.
    fn carry_out(&mut self, command: &Value, asked: Instant, stopping: &AtomicBool) -> Value {
        if stopping.load(Ordering::Acquire) {
            return error("Refect is shutting down");
        }
        if asked.elapsed() >= REPLY_TIMEOUT {
            return error("Refect did not answer in time");
        }
        let answer = commands::answer(self, command);
        self.apply();
        self.sync_noise();
        self.publish();
        answer
    }

    fn run(mut self, events: &Receiver<Event>, stopping: &AtomicBool) {
        self.check_theme();
        self.apply();
        self.check_engine();
        self.sync_noise();
        self.publish();
        let (mut themed, mut published) = (Instant::now(), Instant::now());
        loop {
            let mut changed = match events.recv_timeout(TICK) {
                Ok(Event::Command(command, asked, reply)) => {
                    // The client may have gone away.
                    let _ = reply.send(self.carry_out(&command, asked, stopping));
                    true
                }
                Ok(Event::Look(began, look)) => self.look(began, look),
                Ok(Event::LookingStopped(cause)) => {
                    self.looking_stopped(&cause);
                    true
                }
                Ok(Event::ControlStopped(error)) => {
                    self.report("control", Some(error));
                    true
                }
                Ok(Event::Surroundings(around)) => {
                    self.around = around;
                    true
                }
                Err(RecvTimeoutError::Timeout) => false,
                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => return,
            };
            changed |= self.check_engine();
            changed |= self.sync_noise();
            if themed.elapsed() >= THEME_CHECK {
                themed = Instant::now();
                changed |= self.check_theme();
            }
            if changed || published.elapsed() >= PUBLISH_CHECK {
                published = Instant::now();
                self.publish();
            }
        }
    }
}

/// Counts audio changes the system reported.
#[cfg(target_os = "linux")]
fn changes() -> u64 {
    system::change_watcher().load(std::sync::atomic::Ordering::Relaxed)
}

/// These systems are only asked every `RESCAN`.
#[cfg(not(target_os = "linux"))]
fn changes() -> u64 {
    0
}

/// Looks at outputs and apps until the session ends.
fn watch(events: &Sender<Event>, rescan: &Receiver<()>) {
    while !matches!(rescan.try_recv(), Err(TryRecvError::Disconnected)) {
        let began = Instant::now();
        if events.send(Event::Look(began, system::sync_snapshot())).is_err() {
            return;
        }
        let seen = changes();
        while changes() == seen && began.elapsed() < RESCAN {
            match rescan.recv_timeout(Duration::from_millis(80)) {
                Ok(()) => break,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

fn panic_text(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().map(|s| s.to_string());
    text.or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "panic".into())
}

fn start_audio(events: Sender<Event>) -> Audio {
    let (rescan, asked) = channel();
    let engine = Handle::spawn();
    let stopped = events.clone();
    let watching = thread::Builder::new().name("refect-audio-sync".into()).spawn(move || {
        if let Err(panic) = catch_unwind(AssertUnwindSafe(|| watch(&events, &asked))) {
            // The session has ended when this fails.
            let _ = events.send(Event::LookingStopped(panic_text(&*panic)));
        }
    });
    let thread = watching.map_err(|e| stopped.send(Event::LookingStopped(e.to_string()))).ok();
    Audio { watch: Watch { rescan: Some(rescan), thread }, engine, peripheral: PeripheralHandle::spawn() }
}

fn error(message: impl Into<String>) -> Value {
    json!({"ok": false, "error": message.into()})
}

fn answer(events: &Sender<Event>, line: &str) -> String {
    let command = match serde_json::from_str(line) {
        Ok(command) => command,
        Err(e) => return error(format!("invalid request: {e}")).to_string(),
    };
    let (reply, answered) = channel();
    // Only the session decides whether a command came too late; a lost one closes `answered`.
    let _ = events.send(Event::Command(command, Instant::now(), reply));
    answered.recv().unwrap_or_else(|_| error("Refect is shutting down")).to_string()
}

/// A session on its own thread. Dropping it stops the engine and gives the system its sound back.
pub struct Running {
    server: Option<Server>,
    view: Arc<View>,
    stopping: Arc<AtomicBool>,
    events: Sender<Event>,
    thread: Option<thread::JoinHandle<()>>,
    /// Held until everything above has stopped.
    _instance: Instance,
}

impl Running {
    /// Starts answering `refect-cli`, and equalizing when `audio` is set; nothing while another Refect runs.
    pub fn start(mut session: Session, audio: bool) -> Result<Option<Running>, String> {
        let taken = run_dir().and_then(|dir| Instance::take(&dir).map_err(|e| e.to_string()));
        let unlocked = |e| format!("Could not lock the instance file, so the equalizer did not start: {e}.");
        let Some(instance) = taken.map_err(unlocked)? else { return Ok(None) };
        let unopened = |e: std::io::Error| format!("Could not open local control channel: {e}.");
        let (events, received) = channel();
        let (clients, failures) = (events.clone(), events.clone());
        let failed = move |e| {
            // The session has ended when this fails.
            let _ = failures.send(Event::ControlStopped(format!("Local control channel stopped: {e}.")));
        };
        let server = match Listener::bind().and_then(|l| Server::start(l, move |line| answer(&clients, line), failed)) {
            Ok(server) => Some(server),
            Err(e) => {
                session.report("control", Some(unopened(e)));
                None
            }
        };
        let looks = events.clone();
        let view = session.view.clone();
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let run = move || {
            session.audio = audio.then(|| start_audio(looks));
            if let Some(audio) = &session.audio {
                let _ = session.view.meters.set(audio.engine.shared());
            }
            session.run(&received, &stop);
        };
        let thread = thread::Builder::new().name("refect-session".into()).spawn(run).map_err(|e| e.to_string())?;
        Ok(Some(Running { server, view, stopping, events, thread: Some(thread), _instance: instance }))
    }

    pub fn view(&self) -> &View {
        &self.view
    }

    /// Asks as `refect-cli` does; the returned call waits for the answer.
    pub fn ask(&self, command: String) -> impl FnOnce() -> String + Send + 'static {
        let events = self.events.clone();
        move || answer(&events, &command)
    }

    pub fn surroundings(&self, around: Surroundings) {
        if self.events.send(Event::Surroundings(around)).is_err() {
            eprintln!("refect: the session has stopped");
        }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        self.server = None;
        // A session that already ended has nothing left to stop.
        let _ = self.events.send(Event::Stop);
        if self.thread.take().is_some_and(|thread| thread.join().is_err()) {
            eprintln!("refect: the session thread panicked");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use refect_audio::{AppStream, OutputDevice};

    fn session(tag: &str) -> Session {
        let dir = std::env::temp_dir().join(format!("refect-follow-{}-{tag}", std::process::id()));
        let around = Surroundings { system_dark: true, reduced_motion: false };
        Session::new(State::open(dir.clone()), dir.join("status.json"), around)
    }

    fn seen(default: &str, playback: Option<&str>) -> Result<Snapshot, String> {
        let output = |name: &str| OutputDevice { name: name.into(), label: name.into(), detail: String::new(), running: false, form_factor: String::new(), icon: String::new() };
        Ok(Snapshot {
            outputs: ["speaker", "hdmi", "usb"].map(output).into(),
            apps: Vec::new(),
            playback_sink: playback.map(Into::into),
            default_sink: default.into(),
            route_error: None,
        })
    }

    /// Names the folder that the test below made for the one it starts.
    const OMARCHY_DIR: &str = "REFECT_TEST_OMARCHY_DIR";

    #[test]
    fn the_look_follows_omarchy_while_its_theme_changes_leaves_and_returns() {
        let dir = std::env::temp_dir().join(format!("refect-omarchy-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut child = std::process::Command::new(std::env::current_exe().unwrap());
        child.args(["--exact", "session::tests::omarchy_changes_reach_the_look", "--ignored"]);
        let output = child.env(OMARCHY_DIR, &dir).env("XDG_STATE_HOME", &dir).env("HOME", &dir).output().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&output.stderr));
    }

    #[test]
    #[ignore = "needs the environment the test above gives it"]
    fn omarchy_changes_reach_the_look() {
        let Some(dir) = std::env::var_os(OMARCHY_DIR).map(PathBuf::from) else { return };
        let colors = dir.join("omarchy/current/theme/colors.toml");
        std::fs::create_dir_all(colors.parent().unwrap()).unwrap();
        let write = |color: &str| std::fs::write(&colors, format!("background = \"{color}\"")).unwrap();
        std::fs::File::create_new(&colors).expect("the folder holds a theme already");
        write("#101418");
        let mut s = session("omarchy");
        s.state.change_settings(|settings| settings.theme = ThemeMode::Omarchy).unwrap();
        let (view, stop) = (s.view.clone(), AtomicBool::new(false));
        let (events, received) = channel();
        let shows = |text: &str| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !view.status().1.contains(text) {
                assert!(Instant::now() < deadline, "never showed {text}: {}", view.status().1);
                thread::sleep(Duration::from_millis(20));
            }
        };
        thread::scope(|scope| {
            // Ends the session even when an assertion fails.
            let (events, stop) = (events, &stop);
            scope.spawn(move || s.run(&received, stop));
            shows("#ff101418");
            write("#fafafa");
            shows("#fffafafa");
            std::fs::remove_file(&colors).unwrap();
            shows("Could not read Omarchy theme");
            write("#203040");
            shows("#ff203040");
            assert!(view.status().1.contains("\"error\":null"));
            events.send(Event::Stop).unwrap();
        });
    }

    #[test]
    fn newly_connected_headphones_are_followed_until_the_user_chooses_an_output() {
        let mut s = session("hotplug");
        let with = |outputs: &[(&str, &str)], default: &str, playback: Option<&str>| -> Result<Snapshot, String> {
            Ok(Snapshot {
                outputs: outputs.iter().map(|&(name, label)| OutputDevice {
                    name: name.into(),
                    label: label.into(),
                    detail: label.into(),
                    running: false,
                    form_factor: String::new(),
                    icon: String::new(),
                }).collect(),
                apps: Vec::new(),
                playback_sink: playback.map(Into::into),
                default_sink: default.into(),
                route_error: None,
            })
        };
        let speaker = [("speaker", "Built-in Speaker")];
        let both = [("speaker", "Built-in Speaker"), ("headphones", "Headphones"), ("hdmi", "HDMI 2")];
        s.look(Instant::now(), with(&speaker, "speaker", Some("speaker")));
        assert_eq!(s.output(), "speaker");
        // Refect owns the system default; playback still targets the built-in speaker.
        s.look(Instant::now(), with(&speaker, "refect", Some("speaker")));
        assert_eq!(s.output(), "speaker");
        // Plugging in headphones makes them available; they are followed at once.
        s.look(Instant::now(), with(&both, "refect", Some("speaker")));
        assert_eq!((s.output().as_str(), s.state.settings().output.as_str()), ("headphones", "headphones"));
        // Choosing an output turns auto output off, so later devices leave it alone.
        s.state.change_settings(|settings| settings.auto_output = false).unwrap();
        s.switch_output(0).unwrap();
        assert_eq!((s.output().as_str(), s.state.settings().output.as_str()), ("speaker", "speaker"));
        s.look(Instant::now(), with(&[("speaker", "Built-in Speaker"), ("headphones", "Headphones"), ("hdmi", "HDMI 2"), ("usb", "USB DAC")], "refect", Some("speaker")));
        assert_eq!(s.output(), "speaker");
        // Turning following back on resumes it for newly connected outputs.
        s.state.change_settings(|settings| settings.auto_output = true).unwrap();
        s.look(Instant::now(), with(&[("speaker", "Built-in Speaker"), ("headphones", "Headphones"), ("hdmi", "HDMI 2"), ("usb", "USB DAC"), ("bluez", "WH-1000XM5")], "refect", Some("speaker")));
        assert_eq!(s.output(), "bluez");
    }

    fn device(name: &str, label: &str, form_factor: &str, icon: &str) -> OutputDevice {
        OutputDevice {
            name: name.into(),
            label: label.into(),
            detail: label.into(),
            running: false,
            form_factor: form_factor.into(),
            icon: icon.into(),
        }
    }

    fn snapshot_of(outputs: Vec<OutputDevice>, default_sink: &str, playback: Option<&str>) -> Result<Snapshot, String> {
        Ok(Snapshot { outputs, apps: Vec::new(), playback_sink: playback.map(Into::into), default_sink: default_sink.into(), route_error: None })
    }

    #[test]
    fn only_personal_devices_and_alone_external_devices_steal_the_output() {
        let mut s = session("smart-pick");
        let speaker = device("alsa_output.pci-platform.HiFi__Speaker__sink", "Built-in Speaker", "speaker", "audio-speakers");
        let hdmi = device("alsa_output.pci-platform.HiFi__HDMI1__sink", "HDMI / DisplayPort", "", "video-display");
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), speaker.name);
        // A display appearing never pulls audio away from the speaker.
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone(), device("hdmi2", "HDMI 2", "", "video-display")], "refect", Some("speaker")));
        assert_eq!(s.output(), speaker.name);
        // A dock that reveals video and USB audio together is not guessed to be headphones.
        let hdmi2 = device("hdmi2", "HDMI 2", "", "video-display");
        let dock = device("dock", "USB Audio Dock", "speaker", "audio-card");
        s.look(
            Instant::now(),
            snapshot_of(vec![speaker.clone(), hdmi.clone(), hdmi2.clone(), dock.clone(), device("hdmi3", "HDMI 3", "", "video-display")], "refect", Some("speaker")),
        );
        assert_eq!(s.output(), speaker.name);
        // A single new USB DAC is followed, and leaving it returns to the speaker.
        let dac = device("dac", "USB DAC", "", "audio-card");
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone(), hdmi2.clone(), dac.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), dac.name);
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone(), hdmi2.clone()], "refect", None));
        assert_eq!(s.output(), speaker.name);
        // A headset whose label says nothing headphone-like is still recognized by PipeWire's form factor.
        let opaque = device("usb_audio", "AB13X 650A USB Adapter", "headset", "audio-card");
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone(), opaque.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), opaque.name);
        // While on headphones, a dock arriving with several new ports leaves them alone.
        s.look(
            Instant::now(),
            snapshot_of(
                vec![speaker.clone(), hdmi.clone(), opaque.clone(), device("iface", "USB Audio Interface", "", "audio-card"), device("hdmi2", "HDMI 2", "", "video-display")],
                "refect",
                Some(&opaque.name),
            ),
        );
        assert_eq!(s.output(), opaque.name);
        // Another headset arriving is followed, preferring the one the system calls headphones.
        let clearer = device("sony", "WH-1000XM5", "headphones", "audio-headphones");
        s.look(Instant::now(), snapshot_of(vec![speaker, hdmi, opaque, device("iface", "USB Audio Interface", "", "audio-card"), clearer.clone()], "refect", Some("usb_audio")));
        assert_eq!(s.output(), clearer.name);
    }

    #[test]
    fn unplugging_headphones_returns_to_the_output_heard_before_them() {
        let mut s = session("return-to");
        let hdmi = device("hdmi", "HDMI / DisplayPort", "", "video-display");
        let speaker = device("speaker", "Built-in Speaker", "speaker", "audio-speakers");
        let dac = device("dac", "USB DAC", "", "audio-card");
        let headset = device("headset", "AB13X Headset Adapter", "headset", "audio-card");
        // Start on the speaker even though the HDMI output comes first in the list.
        s.look(Instant::now(), snapshot_of(vec![hdmi.clone(), speaker.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), speaker.name);
        s.look(Instant::now(), snapshot_of(vec![hdmi.clone(), speaker.clone(), headset.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), headset.name);
        // Unplugging the headphones goes back to the speaker, not the first output (HDMI).
        s.look(Instant::now(), snapshot_of(vec![hdmi.clone(), speaker.clone()], "refect", None));
        assert_eq!(s.output(), speaker.name);
        // With no remembered output, the quiet fallback still prefers the speaker over HDMI.
        s.return_to.clear();
        let mut again = session("return-to-fallback");
        again.look(Instant::now(), snapshot_of(vec![hdmi.clone(), speaker.clone(), dac.clone()], "refect", Some("speaker")));
        let second = device("headset2", "Headset", "headset", "audio-headset");
        again.look(Instant::now(), snapshot_of(vec![hdmi.clone(), speaker.clone(), dac.clone(), second.clone()], "refect", Some("speaker")));
        assert_eq!(again.output(), second.name);
        again.return_to.clear();
        again.look(Instant::now(), snapshot_of(vec![hdmi, speaker.clone(), dac], "refect", None));
        assert_eq!(again.output(), speaker.name);
    }

    #[test]
    fn a_manual_choice_holds_until_new_headphones_arrive() {
        let mut s = session("manual-auto");
        let speaker = device("speaker", "Built-in Speaker", "speaker", "audio-speakers");
        let hdmi = device("hdmi", "HDMI / DisplayPort", "", "video-display");
        let headphones = device("headphones", "Sony WH-1000XM5", "headphones", "audio-headphones");
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone()], "refect", Some("speaker")));
        assert_eq!(s.output(), speaker.name);
        // Picking HDMI by hand holds while auto-switch remains enabled.
        s.switch_output(1).unwrap();
        assert_eq!(s.output(), hdmi.name);
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone()], "refect", Some(&hdmi.name)));
        assert_eq!(s.output(), hdmi.name);
        // The next headphones still take over, and leaving them returns to the manual pick.
        s.look(Instant::now(), snapshot_of(vec![speaker.clone(), hdmi.clone(), headphones.clone()], "refect", Some(&hdmi.name)));
        assert_eq!(s.output(), headphones.name);
        assert!(s.state.settings().auto_output);
        s.look(Instant::now(), snapshot_of(vec![speaker, hdmi.clone()], "refect", None));
        assert_eq!(s.output(), hdmi.name);
    }

    #[test]
    fn a_chosen_output_stays_until_the_default_changes() {
        let mut s = session("chosen");
        s.look(Instant::now(), seen("speaker", None));
        assert_eq!(s.output(), "speaker");
        s.switch_output(2).unwrap();
        s.look(Instant::now(), seen("speaker", Some("usb")));
        assert_eq!(s.output(), "usb");
        s.look(Instant::now(), seen("hdmi", Some("usb")));
        assert_eq!(s.output(), "hdmi");
    }

    #[test]
    fn a_look_from_before_a_choice_does_not_undo_it() {
        let mut s = session("stale");
        s.look(Instant::now(), seen("speaker", Some("speaker")));
        let began = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        s.switch_output(1).unwrap();
        s.look(began, seen("usb", Some("speaker")));
        assert_eq!(s.output(), "hdmi");
        s.look(Instant::now(), seen("usb", Some("hdmi")));
        assert_eq!(s.output(), "hdmi");
        s.look(Instant::now(), seen("speaker", Some("hdmi")));
        assert_eq!(s.output(), "speaker");
    }

    #[test]
    fn a_refused_output_is_tried_again_after_the_engine_restarts_but_not_after_a_dropout() {
        let mut s = session("dropout");
        let running = |underruns| Some(Status { state: 1, error: None, underruns });
        s.note_engine(running(0));
        s.look(Instant::now(), seen("speaker", Some("speaker")));
        s.snapshot = seen("hdmi", Some("speaker")).unwrap();
        let outputs = ["speaker", "hdmi", "usb"].map(String::from).to_vec();
        s.followed(("hdmi".into(), "hdmi".into(), false, outputs), Err("Could not switch output: busy".into()));
        let mut snapshot = seen("hdmi", Some("speaker")).unwrap();
        for (status, output) in [(running(1), "speaker"), (Some(Status { state: 0, error: None, underruns: 0 }), "hdmi")] {
            s.note_engine(status);
            snapshot.outputs[2].running = !snapshot.outputs[2].running;
            s.look(Instant::now(), Ok(snapshot.clone()));
            assert_eq!(s.output(), output);
        }
    }

    #[test]
    fn a_new_default_that_refused_is_tried_again_only_when_the_choice_changes() {
        let mut s = session("refused");
        s.look(Instant::now(), seen("speaker", Some("speaker")));
        s.snapshot = seen("hdmi", Some("speaker")).unwrap();
        let outputs = ["speaker", "hdmi", "usb"].map(String::from).to_vec();
        s.followed(("hdmi".into(), "hdmi".into(), false, outputs), Err("Could not switch output: busy".into()));
        let mut unrelated = seen("hdmi", Some("speaker")).unwrap();
        unrelated.outputs[2].running = true;
        s.look(Instant::now(), Ok(unrelated.clone()));
        assert_eq!((s.output().as_str(), s.problem()), ("speaker", Some("Could not switch output: busy")));
        s.look(Instant::now(), Ok(Snapshot { outputs: Vec::new(), ..unrelated.clone() }));
        assert_eq!(s.problem(), Some("Could not switch output: busy"));
        s.look(Instant::now(), Ok(unrelated));
        assert_eq!((s.output().as_str(), s.problem()), ("hdmi", None));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apps_stay_routed_when_the_output_changes() {
        let mut s = session("routed");
        let app = AppStream { id: 1, name: "Player".into(), detail: String::new(), volume: 1.0, mute: false, sink: "speaker".into() };
        s.look(Instant::now(), seen("speaker", Some("speaker")).map(|look| Snapshot { apps: vec![app], ..look }));
        s.switch_output(1).unwrap();
        assert_eq!(commands::status(&s)["apps"][0]["routed"], true);
    }

    #[test]
    fn a_changed_app_does_not_hide_a_new_default_output() {
        let mut s = session("app");
        let with_app = |default: &str| {
            let app = AppStream { id: 1, name: "Player".into(), detail: String::new(), volume: 1.0, mute: false, sink: "speaker".into() };
            seen(default, Some("speaker")).map(|look| Snapshot { apps: vec![app], ..look })
        };
        s.look(Instant::now(), with_app("speaker"));
        let began = Instant::now();
        std::thread::sleep(Duration::from_millis(5));
        s.set_app_mute(&[0], true).unwrap();
        s.look(began, with_app("hdmi"));
        assert_eq!(s.output(), "hdmi");
        assert!(s.snapshot.apps[0].mute);
        s.look(Instant::now(), with_app("hdmi"));
        assert!(!s.snapshot.apps[0].mute);
    }

    #[test]
    fn the_first_output_opens_its_preset_unless_the_user_chose_one() {
        for (tag, asked, chosen) in [("linked", None, false), ("missing", Some("Nowhere"), false), ("kept", Some("Mine"), true)] {
            let mut s = session(tag);
            s.state.save_as("Linked").unwrap();
            s.state.save_as("Mine").unwrap();
            s.state.set_autoload("speaker", Some("Linked")).unwrap();
            if let Some(name) = asked {
                assert_eq!(commands::answer(&mut s, &json!({"cmd": "select", "name": name}))["ok"], chosen);
            }
            s.look(Instant::now(), Err("not yet".into()));
            s.look(Instant::now(), seen("speaker", None));
            assert_eq!(s.output(), "speaker");
            assert_eq!(s.state.preset().name, if chosen { "Mine" } else { "Linked" });
            std::fs::remove_dir_all(s.mirror.parent().unwrap()).unwrap();
        }
    }

    #[test]
    fn a_command_that_came_too_late_or_while_stopping_changes_nothing() {
        let mut s = session("late");
        let bypass = json!({"cmd": "bypass"});
        let late = Instant::now().checked_sub(REPLY_TIMEOUT).unwrap();
        assert_eq!(s.carry_out(&bypass, late, &AtomicBool::new(false))["error"], "Refect did not answer in time");
        assert_eq!(s.carry_out(&bypass, Instant::now(), &AtomicBool::new(true))["error"], "Refect is shutting down");
        assert!(!s.state.bypass());
        assert_eq!(s.carry_out(&bypass, Instant::now(), &AtomicBool::new(false))["ok"], true);
        assert!(s.state.bypass());
    }

    #[test]
    fn a_problem_shows_in_the_status_until_it_is_gone() {
        let mut s = session("problem");
        let error = |s: &Session| commands::status(s)["error"].clone();
        s.look(Instant::now(), Err("Could not list outputs and apps: broken.".into()));
        assert_eq!(error(&s), "Could not list outputs and apps: broken.");
        s.look(Instant::now(), seen("speaker", None));
        assert_eq!(error(&s), Value::Null);
    }
}
