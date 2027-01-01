//! Outputs, app streams and routing, through PipeWire's PulseAudio commands.

use super::SINK_NAME;
use crate::devices::{AppStream, OutputDevice, Snapshot, app_failed, settle, unreadable, unrouted};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

pub const REFECT_PLAYBACK_NODE: &str = "refect-playback";

static CHANGES: OnceLock<Arc<AtomicU64>> = OnceLock::new();

/// Counts audio changes in the background, so a reader knows when to look again.
pub fn change_watcher() -> Arc<AtomicU64> {
    CHANGES
        .get_or_init(|| {
            let generation = Arc::new(AtomicU64::new(1));
            let g = generation.clone();
            let watching = thread::Builder::new().name("refect-audio-watch".into()).spawn(move || {
                let mut logged = String::new();
                loop {
                    let ended = count_changes(&g).map_or_else(|e| e.to_string(), |status| format!("pactl subscribe ended with {status}"));
                    if ended != logged {
                        eprintln!("refect: audio changes are not reported: {ended}");
                        logged = ended;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            });
            if let Err(e) = watching {
                eprintln!("refect: audio changes are not reported: {e}");
            }
            generation
        })
        .clone()
}

/// Counts changes until the subscription ends.
fn count_changes(changes: &AtomicU64) -> std::io::Result<ExitStatus> {
    let mut command = Command::new("pactl");
    command.arg("subscribe").env("LC_ALL", "C").stdout(Stdio::piped());
    // Do not leave a `pactl subscribe` orphan behind if Refect quits or is killed.
    unsafe {
        command.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::getppid() == 1 {
                libc::_exit(0);
            }
            Ok(())
        });
    }
    let mut child = command.spawn()?;
    let read = child.stdout.take().into_iter().flat_map(|stdout| BufReader::new(stdout).lines()).try_for_each(|line| {
        // Every `pactl` call is itself a client event.
        if !line?.contains(" on client ") {
            changes.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    });
    if read.is_err() {
        child.kill()?;
    }
    let status = child.wait()?;
    read.map(|()| status)
}

pub fn pactl(args: &[&str]) -> Result<String, String> {
    let out = Command::new("pactl").args(args).output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn pactl_json(args: &[&str]) -> Result<Value, String> {
    let mut full = vec!["-f", "json"];
    full.extend_from_slice(args);
    let text = pactl(&full)?;
    serde_json::from_str(&text).map_err(|e| format!("pactl json: {e}"))
}

fn read_default_sink() -> Result<String, String> {
    pactl(&["get-default-sink"]).map(|s| s.trim().to_string())
}

pub fn default_sink() -> Result<String, String> {
    read_default_sink().map_err(unreadable)
}

/// Sets the default output; WirePlumber may need a moment to register a new one.
pub fn set_default_sink(name: &str) -> Result<(), String> {
    settle(60, || {
        pactl(&["set-default-sink", name])?;
        let sink = read_default_sink()?;
        if sink == name { Ok(()) } else { Err(format!("the system keeps {sink}")) }
    })
}

fn is_hardware_output(name: &str, sink: &Value) -> bool {
    if name.is_empty() || name == SINK_NAME || name.ends_with(".monitor") {
        return false;
    }
    let props = &sink["properties"];
    let class = props["device.class"].as_str().unwrap_or("");
    let factory = props["factory.name"].as_str().unwrap_or("");
    class == "sound"
        || factory.starts_with("api.alsa")
        || factory.starts_with("api.bluez")
        || name.starts_with("bluez_output.")
}

/// False for a port the hardware reports as unplugged; an unknown one stays usable.
fn output_available(sink: &Value) -> bool {
    let active = sink["active_port"].as_str().unwrap_or("");
    let Some(ports) = sink["ports"].as_array() else {
        return true;
    };
    let relevant: Vec<&Value> = ports
        .iter()
        .filter(|p| active.is_empty() || p["name"].as_str() == Some(active))
        .collect();
    if relevant.is_empty() {
        return true;
    }
    relevant
        .iter()
        .any(|p| p["availability"].as_str() != Some("not available"))
}

fn output_label(name: &str, description: &str) -> String {
    if let Some((_, tail)) = name.split_once("HiFi__") {
        let tail = tail.trim_end_matches("__sink").trim_end_matches(" sink");
        let words: Vec<String> = tail
            .split("__")
            .filter(|w| !w.is_empty())
            .map(|w| {
                if w == "Speaker" {
                    "Built-in Speaker".to_string()
                } else if let Some(rest) = w.strip_prefix("HDMI") {
                    if rest.is_empty() { "HDMI".to_string() } else { format!("HDMI {rest}") }
                } else {
                    w.replace('_', " ")
                }
            })
            .collect();
        if !words.is_empty() {
            return words.join(" ");
        }
    }
    let d = description.trim();
    if d.is_empty() { name.to_string() } else { d.to_string() }
}

fn clean_app_name(raw: &str) -> String {
    let raw = raw.trim();
    if let Some(inner) = raw
        .strip_prefix("PipeWire ALSA [")
        .and_then(|s| s.strip_suffix(']'))
    {
        return inner.to_string();
    }
    if let Some(inner) = raw
        .strip_prefix("ALSA plug-in [")
        .and_then(|s| s.strip_suffix(']'))
    {
        return inner.to_string();
    }
    raw.to_string()
}

/// The hardware outputs, the app streams, and the output Refect plays into.
pub fn snapshot() -> Result<Snapshot, String> {
    read_snapshot().map_err(unreadable)
}

fn read_snapshot() -> Result<Snapshot, String> {
    let sinks = pactl_json(&["list", "sinks"])?;
    let inputs = pactl_json(&["list", "sink-inputs"])?;

    let mut sink_names: HashMap<u32, String> = HashMap::new();
    let mut outputs = Vec::new();
    if let Value::Array(sinks) = &sinks {
        for sink in sinks {
            let Some(name) = sink["name"].as_str() else { continue };
            if let Some(index) = sink["index"].as_u64() {
                sink_names.insert(index as u32, name.to_string());
            }
            if !is_hardware_output(name, sink) || !output_available(sink) {
                continue;
            }
            let description = sink["description"].as_str().unwrap_or("").trim();
            let state = sink["state"].as_str().unwrap_or("");
            let hint = |key: &str| sink["properties"][key].as_str().unwrap_or("").trim().to_ascii_lowercase();
            outputs.push(OutputDevice {
                name: name.to_string(),
                label: output_label(name, description),
                detail: description.to_string(),
                running: state.eq_ignore_ascii_case("RUNNING"),
                form_factor: hint("device.form_factor"),
                icon: hint("device.icon_name"),
            });
        }
    }

    let mut apps = Vec::new();
    let mut playback_sink = None;
    if let Value::Array(inputs) = &inputs {
        for item in inputs {
            let props = &item["properties"];
            let node = props["node.name"].as_str().unwrap_or("");
            if node == REFECT_PLAYBACK_NODE {
                playback_sink = item["sink"]
                    .as_u64()
                    .and_then(|v| sink_names.get(&(v as u32)).cloned());
                continue;
            }
            if node.starts_with("output.sonusdeck") {
                continue;
            }
            let raw_name = props["application.name"]
                .as_str()
                .or_else(|| props["application.process.binary"].as_str())
                .unwrap_or("");
            if raw_name.trim().is_empty() {
                continue;
            }
            let name = clean_app_name(raw_name);
            if name.is_empty() {
                continue;
            }
            let media = props["media.name"].as_str().unwrap_or("");
            let detail = if media.is_empty()
                || media.eq_ignore_ascii_case("ALSA Playback")
                || media.eq_ignore_ascii_case(&name)
            {
                String::new()
            } else {
                media.to_string()
            };
            let volume = volume_of(&item["volume"]);
            let mute = item["mute"].as_bool().unwrap_or(false);
            let Some(id) = item["index"].as_u64().map(|v| v as u32) else { continue };
            let sink = item["sink"]
                .as_u64()
                .and_then(|v| sink_names.get(&(v as u32)).cloned())
                .unwrap_or_default();
            apps.push(AppStream { id, name, detail, volume, mute, sink });
        }
    }
    apps.sort_by_key(|a| a.id);
    Ok(Snapshot { outputs, apps, playback_sink, default_sink: read_default_sink()?, route_error: None })
}

/// Reads a snapshot, then makes Refect the default output and moves stray app streams onto it.
pub fn sync_snapshot() -> Result<Snapshot, String> {
    let mut snap = snapshot()?;
    let default = if snap.default_sink == SINK_NAME { Ok(()) } else { set_default_sink(SINK_NAME) };
    let moved = settle(10, || {
        let stray: Vec<u32> = snap.apps.iter().filter(|a| a.sink != SINK_NAME).map(|a| a.id).collect();
        if stray.is_empty() {
            return Ok(());
        }
        let moves: HashMap<u32, Result<(), String>> = stray.into_iter().map(|id| (id, move_sink_input(id, SINK_NAME))).collect();
        snap.apps = read_snapshot()?.apps;
        match snap.apps.iter().find(|a| a.sink != SINK_NAME) {
            None => Ok(()),
            Some(app) => {
                let refused = moves.get(&app.id).and_then(|moved| moved.as_ref().err());
                Err(format!("{}: {}", app.name, refused.map_or("the move did not take effect", String::as_str)))
            }
        }
    });
    if let Some(playback) = snap.playback_sink.clone() {
        let _ = sync_volume(&playback);
    }
    snap.route_error = default.and(moved).err().map(unrouted);
    Ok(snap)
}

fn find_sink<'a>(sinks: &'a Value, name: &str) -> Option<&'a Value> {
    sinks.as_array()?.iter().find(|sink| sink["name"].as_str() == Some(name))
}

/// The average channel volume as a raw PulseAudio value (0..65536), if the sink reports one.
fn sink_volume_raw(sink: &Value) -> Option<f64> {
    let channels = sink["volume"].as_object()?;
    let mut sum = 0.0;
    let mut count = 0usize;
    for channel in channels.values() {
        if let Some(value) = channel["value"].as_f64() {
            sum += value;
            count += 1;
        }
    }
    (count > 0).then_some(sum / count as f64)
}

/// PulseAudio's raw scale is 65536 per 100%; PipeWire allows amplification above 100%.
/// Four times full scale is a generous safety cap while keeping the user's system-volume
/// steps intact.
const MAX_SINK_VOLUME_RAW: f64 = 65_536.0 * 4.0;

fn set_sink_volume_raw(sink: &str, raw: f64) -> Result<(), String> {
    let value = raw.round().clamp(0.0, MAX_SINK_VOLUME_RAW) as i64;
    pactl(&["set-sink-volume", sink, &value.to_string()]).map(|_| ())
}

fn set_sink_mute_state(sink: &str, mute: bool) -> Result<(), String> {
    pactl(&["set-sink-mute", sink, if mute { "1" } else { "0" }]).map(|_| ())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SinkLevel {
    volume: Option<i64>,
    mute: bool,
}

fn sink_level(sink: &Value) -> SinkLevel {
    SinkLevel {
        volume: sink_volume_raw(sink).map(|value| value.round() as i64),
        mute: sink["mute"].as_bool().unwrap_or(false),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SyncedVolume {
    target: String,
    source: SinkLevel,
    destination: SinkLevel,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SyncAction {
    None,
    SourceToTarget,
    TargetToSource,
}

/// Decides which side of the virtual/hardware pair moved since the last sync. Both
/// directions are followed, so a change made directly on the hardware (another mixer,
/// a headset dial) also updates the default sink instead of leaving them out of step.
/// When both moved at once the default sink wins. After a target clamps a level the
/// stored pair is updated with what the target actually took, so it is not retried in
/// a loop.
fn sync_action(last: Option<&SyncedVolume>, target: &str, source: SinkLevel, destination: SinkLevel) -> SyncAction {
    let Some(last) = last.filter(|last| last.target == target) else {
        return if source == destination { SyncAction::None } else { SyncAction::SourceToTarget };
    };
    if last.source == source && last.destination == destination {
        return SyncAction::None;
    }
    let source_changed = last.source != source;
    let destination_changed = last.destination != destination;
    if source_changed && !destination_changed {
        SyncAction::SourceToTarget
    } else if destination_changed && !source_changed {
        SyncAction::TargetToSource
    } else if source == destination {
        SyncAction::None
    } else {
        SyncAction::SourceToTarget
    }
}

static SYNCED: Mutex<Option<SyncedVolume>> = Mutex::new(None);

fn apply_sink_level(sink: &str, wanted: SinkLevel, current: SinkLevel) -> Result<(), String> {
    if let Some(volume) = wanted.volume {
        if current.volume != Some(volume) {
            set_sink_volume_raw(sink, volume as f64)?;
        }
    }
    if current.mute != wanted.mute {
        set_sink_mute_state(sink, wanted.mute)?;
    }
    Ok(())
}

/// Keeps the system's default volume and mute (Refect's virtual sink) and the real
/// output it plays into in step. The virtual sink is the default, so volume keys and
/// the desktop mixer change it, while app streams keep their own per-app levels.
///
/// Changes made directly on the hardware sink are brought back to the default sink,
/// and vice versa, so the two never drift apart. The levels actually read back after
/// a change are remembered so a sink that clamps its maximum cannot trigger a feedback
/// loop with the change watcher.
pub fn sync_volume(target: &str) -> Result<(), String> {
    if target.is_empty() || target == SINK_NAME {
        return Ok(());
    }
    let sinks = pactl_json(&["list", "sinks"])?;
    let (Some(source), Some(destination)) = (find_sink(&sinks, SINK_NAME), find_sink(&sinks, target)) else {
        *SYNCED.lock().unwrap_or_else(|e| e.into_inner()) = None;
        return Ok(());
    };
    let source_level = sink_level(source);
    let destination_level = sink_level(destination);
    let action = {
        let last = SYNCED.lock().unwrap_or_else(|e| e.into_inner());
        sync_action(last.as_ref(), target, source_level, destination_level)
    };
    match action {
        SyncAction::None => {
            *SYNCED.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(SyncedVolume { target: target.to_string(), source: source_level, destination: destination_level });
            return Ok(());
        }
        SyncAction::SourceToTarget => apply_sink_level(target, source_level, destination_level)?,
        SyncAction::TargetToSource => apply_sink_level(SINK_NAME, destination_level, source_level)?,
    }
    // Read back what took effect, so a clamped hardware level is remembered.
    let sinks = pactl_json(&["list", "sinks"])?;
    let source_now = find_sink(&sinks, SINK_NAME).map(sink_level).unwrap_or(source_level);
    let destination_now = find_sink(&sinks, target).map(sink_level).unwrap_or(destination_level);
    *SYNCED.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(SyncedVolume { target: target.to_string(), source: source_now, destination: destination_now });
    Ok(())
}

/// Starts the virtual sink at the volume and mute the real output already had, so taking over
/// as the default sink does not jump the system volume.
pub fn adopt_refect_volume(device: &str) -> Result<(), String> {
    let sinks = pactl_json(&["list", "sinks"])?;
    let (Some(source), Some(refect)) = (find_sink(&sinks, device), find_sink(&sinks, SINK_NAME)) else {
        return Ok(());
    };
    if let (Some(wanted), Some(current)) = (sink_volume_raw(source), sink_volume_raw(refect)) {
        if wanted.round() as i64 != current.round() as i64 {
            set_sink_volume_raw(SINK_NAME, wanted)?;
        }
    }
    let wanted_mute = source["mute"].as_bool().unwrap_or(false);
    let current_mute = refect["mute"].as_bool().unwrap_or(false);
    if wanted_mute != current_mute {
        set_sink_mute_state(SINK_NAME, wanted_mute)?;
    }
    Ok(())
}

fn volume_of(volume: &Value) -> f32 {
    let Some(channels) = volume.as_object() else { return 1.0 };
    let mut sum = 0.0;
    let mut count = 0.0;
    for ch in channels.values() {
        if let Some(v) = ch["value"].as_f64() {
            sum += v / 65536.0;
            count += 1.0;
        }
    }
    if count == 0.0 { 1.0 } else { (sum / count) as f32 }
}

pub fn set_app_volume(id: u32, volume: f32) -> Result<(), String> {
    let pct = (volume.clamp(0.0, 1.0) * 100.0).round() as i32;
    pactl(&["set-sink-input-volume", &id.to_string(), &format!("{pct}%")]).map(|_| ()).map_err(app_failed)
}

pub fn set_app_mute(id: u32, mute: bool) -> Result<(), String> {
    pactl(&["set-sink-input-mute", &id.to_string(), if mute { "1" } else { "0" }]).map(|_| ()).map_err(app_failed)
}

pub fn move_sink_input(id: u32, sink: &str) -> Result<(), String> {
    pactl(&["move-sink-input", &id.to_string(), sink]).map(|_| ())
}

/// Moves Refect's playback stream to another hardware output.
pub fn move_playback_to(sink: &str) -> Result<(), String> {
    settle(10, || {
        let inputs = pactl_json(&["list", "sink-inputs"])?;
        let playback = inputs.as_array().into_iter().flatten().find(|i| i["properties"]["node.name"] == REFECT_PLAYBACK_NODE);
        let id = playback.and_then(|i| i["index"].as_u64()).ok_or("Refect playback stream is not ready")?;
        move_sink_input(id as u32, sink)?;
        if read_snapshot()?.playback_sink.as_deref() == Some(sink) { Ok(()) } else { Err("the move did not take effect".into()) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_labels_are_short_for_ucm_devices() {
        assert_eq!(
            output_label(
                "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__Speaker__sink",
                "Cannon Point-LP High Definition Audio Controller Speaker",
            ),
            "Built-in Speaker"
        );
        assert_eq!(
            output_label(
                "alsa_output.pci-0000_00_1f.3-platform-skl_hda_dsp_generic.HiFi__HDMI2__sink",
                "HDMI 2",
            ),
            "HDMI 2"
        );
        assert_eq!(output_label("bluez_output.AA_BB.1", "WH-1000XM5"), "WH-1000XM5");
    }

    #[test]
    fn unavailable_ports_are_not_offered_as_outputs() {
        let hdmi = serde_json::json!({
            "active_port": "[Out] HDMI3",
            "ports": [{ "name": "[Out] HDMI3", "availability": "not available" }]
        });
        let speaker = serde_json::json!({
            "active_port": "[Out] Speaker",
            "ports": [{ "name": "[Out] Speaker", "availability": "availability unknown" }]
        });
        let headset = serde_json::json!({
            "active_port": "[Out] Headphones",
            "ports": [{ "name": "[Out] Headphones", "availability": "available" }]
        });
        let bluetooth = serde_json::json!({ "active_port": null, "ports": [] });
        assert!(!output_available(&hdmi));
        assert!(output_available(&speaker));
        assert!(output_available(&headset));
        assert!(output_available(&bluetooth));
    }

    #[test]
    fn alsa_app_names_are_simplified() {
        assert_eq!(clean_app_name("PipeWire ALSA [cliamp]"), "cliamp");
        assert_eq!(clean_app_name("Firefox"), "Firefox");
    }

    #[test]
    fn sink_levels_average_channels_and_keep_mute() {
        let sink = serde_json::json!({
            "name": "refect",
            "volume": {
                "front-left": { "value": 32000 },
                "front-right": { "value": 64000 }
            },
            "mute": true
        });
        assert_eq!(sink_volume_raw(&sink), Some(48000.0));
        assert_eq!(sink["mute"].as_bool(), Some(true));
        assert_eq!(sink_volume_raw(&serde_json::json!({})), None);
    }

    #[test]
    fn volume_sync_follows_both_sides_and_does_not_loop_after_clamping() {
        let level = |volume: i64, mute: bool| SinkLevel { volume: Some(volume), mute };
        let base = SyncedVolume { target: "speakers".into(), source: level(65536, false), destination: level(65536, false) };
        // An external change on the hardware sink comes back to the default sink.
        assert_eq!(sync_action(Some(&base), "speakers", level(65536, false), level(32768, false)), SyncAction::TargetToSource);
        // A volume key or desktop mixer change on the default sink goes to the hardware.
        assert_eq!(sync_action(Some(&base), "speakers", level(32768, false), level(65536, false)), SyncAction::SourceToTarget);
        // Nothing changed: no command.
        assert_eq!(sync_action(Some(&base), "speakers", level(65536, false), level(65536, false)), SyncAction::None);
        // The first look at a drifted pair trusts the system's default sink.
        assert_eq!(sync_action(None, "speakers", level(32768, false), level(65536, false)), SyncAction::SourceToTarget);
        // A hardware target that clamped a wanted level is remembered as its real level,
        // so the same state is quiet on the next look instead of retrying forever.
        let clamped = SyncedVolume { target: "speakers".into(), source: level(98304, false), destination: level(65536, false) };
        assert_eq!(sync_action(Some(&clamped), "speakers", level(98304, false), level(65536, false)), SyncAction::None);
        // Mute follows the same direction as volume.
        assert_eq!(sync_action(Some(&base), "speakers", level(65536, false), level(65536, true)), SyncAction::TargetToSource);
        // Both changed at once: the default sink is authoritative.
        assert_eq!(sync_action(Some(&base), "speakers", level(32768, false), level(49152, false)), SyncAction::SourceToTarget);
    }
}
