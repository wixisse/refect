//! Outputs and app streams, as every backend reports them.

use std::thread;
use std::time::Duration;

pub(crate) const NO_OUTPUT: &str = "No audio output device available.";

/// A physical or Bluetooth output the equalized stream can play into.
#[derive(Clone, Debug, PartialEq)]
pub struct OutputDevice {
    pub name: String,
    pub label: String,
    pub detail: String,
    pub running: bool,
    /// The system's form-factor hint, lower-case (for example `headset`, `headphones`, `speaker`), or empty.
    pub form_factor: String,
    /// The system's icon hint, lower-case (for example `audio-headphones`, `video-display`), or empty.
    pub icon: String,
}

/// One application audio stream that can be muted or turned down.
#[derive(Clone, Debug, PartialEq)]
pub struct AppStream {
    pub id: u32,
    pub name: String,
    pub detail: String,
    /// Average channel volume, 1.0 = 100%.
    pub volume: f32,
    pub mute: bool,
    pub sink: String,
}

/// One consistent look at outputs, apps and where Refect's playback stream currently sits.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub outputs: Vec<OutputDevice>,
    pub apps: Vec<AppStream>,
    pub playback_sink: Option<String>,
    /// The system's default output before Refect took its place.
    pub default_sink: String,
    /// Why an app still plays around Refect.
    pub route_error: Option<String>,
}

pub(crate) fn unreadable(cause: impl std::fmt::Display) -> String {
    format!("Could not list outputs and apps: {cause}.")
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn unrouted(cause: String) -> String {
    format!("Could not route system audio through Refect: {cause}.")
}

pub(crate) fn app_failed(cause: impl std::fmt::Display) -> String {
    format!("Could not change app volume or mute: {cause}.")
}

/// Repeats a change until the system shows it, because an accepted command may still be lost.
pub(crate) fn settle<T>(tries: u32, mut change: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    let mut result = change();
    for _ in 1..tries {
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
        result = change();
    }
    result
}

/// What kind of listening a device is mainly for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceRole {
    /// Headphones, headsets, earbuds and Bluetooth headsets.
    Personal,
    /// USB audio interfaces, DACs and Bluetooth speakers or headphones with no clearer hint.
    External,
    /// Built-in or clearly speaker-only outputs.
    Internal,
    /// HDMI, DisplayPort and other video outputs.
    Display,
    Unknown,
}

/// Lower-case text from every hint an output gives, for matching without caring about case.
fn device_text(output: &OutputDevice) -> String {
    format!("{} {} {} {} {}", output.name, output.label, output.detail, output.form_factor, output.icon).to_ascii_lowercase()
}

/// Classifies an output from the system hints first, then its names. A dock's video port and a
/// speaker re-enumerating on resume must not look like a fresh pair of headphones.
pub fn device_role(output: &OutputDevice) -> DeviceRole {
    let text = device_text(output);
    let form = output.form_factor.trim().to_ascii_lowercase();
    let icon = output.icon.trim().to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|key| text.contains(key));
    if icon.contains("video-display") || form == "display" || form == "monitor" || has(&["hdmi", "displayport"]) {
        return DeviceRole::Display;
    }
    if form == "headset"
        || form == "headphones"
        || form == "hands-free"
        || form == "handset"
        || icon.contains("headset")
        || icon.contains("headphone")
        || icon.contains("hands-free")
        || has(&["headphone", "headset", "earbud", "earphone", "airpod", "buds", "in-ear", "iem", "wh-1000", "wf-1000", "quietcomfort", "freebuds"])
    {
        return DeviceRole::Personal;
    }
    let wireless = has(&["bluez", "bluetooth"]);
    let usb = has(&["usb"]);
    let speaker = form == "speaker" || icon == "audio-speakers" || has(&["speaker", "soundbar", "stereo system", "home theater"]);
    let internal = has(&["built-in", "builtin", "platform-", "pci-", "internal", "onboard", "sof-", "hda"]);
    if speaker && !usb && !wireless {
        return DeviceRole::Internal;
    }
    if usb || wireless {
        return DeviceRole::External;
    }
    if internal {
        return DeviceRole::Internal;
    }
    DeviceRole::Unknown
}

/// The output to play into: the system's choice while `follow` is on, else `current` while it exists.
pub fn next_output<'a>(snapshot: &'a Snapshot, current: &str, follow: bool) -> Option<&'a str> {
    let known = |name: &str| snapshot.outputs.iter().find(|o| o.name == name).map(|o| o.name.as_str());
    let default = known(&snapshot.default_sink);
    let playback = snapshot.playback_sink.as_deref().and_then(known);
    let current = known(current);
    let followed = if follow { default.or(playback) } else { None };
    followed.or(current).or(playback).or(default).or_else(|| {
        let running = snapshot.outputs.iter().find(|o| o.running);
        running.or(snapshot.outputs.first()).map(|o| o.name.as_str())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(default: &str, playback: Option<&str>) -> Snapshot {
        let output = |name: &str| OutputDevice { name: name.into(), label: name.into(), detail: String::new(), running: name == "hdmi", form_factor: String::new(), icon: String::new() };
        Snapshot {
            outputs: ["speaker", "hdmi", "usb"].map(output).into(),
            apps: Vec::new(),
            playback_sink: playback.map(Into::into),
            default_sink: default.into(),
            route_error: None,
        }
    }

    #[test]
    fn device_roles_recognize_heads_and_windows_hints() {
        let output = |label: &str, detail: &str, form: &str, icon: &str| OutputDevice {
            name: "endpoint".into(),
            label: label.into(),
            detail: detail.into(),
            running: false,
            form_factor: form.into(),
            icon: icon.into(),
        };
        assert_eq!(device_role(&output("Headphones (WH-1000XM5 Stereo)", "Bluetooth", "headphones", "audio-headphones")), DeviceRole::Personal);
        assert_eq!(device_role(&output("Speakers (AB13X USB Audio)", "USB", "speaker", "audio-speakers")), DeviceRole::External);
        assert_eq!(device_role(&output("Speakers (JBL Flip 6)", "Bluetooth", "speaker", "audio-speakers")), DeviceRole::External);
        assert_eq!(device_role(&output("Speakers (Realtek(R) Audio)", "", "speaker", "audio-speakers")), DeviceRole::Internal);
        assert_eq!(device_role(&output("HDMI 2", "", "display", "video-display")), DeviceRole::Display);
    }

    #[test]
    fn following_takes_the_default_then_the_moved_stream() {
        assert_eq!(next_output(&snapshot("hdmi", Some("speaker")), "speaker", true), Some("hdmi"));
        assert_eq!(next_output(&snapshot("refect", Some("usb")), "speaker", true), Some("usb"));
        assert_eq!(next_output(&snapshot("refect", None), "speaker", true), Some("speaker"));
    }

    #[test]
    fn a_chosen_output_stays_until_it_disappears() {
        assert_eq!(next_output(&snapshot("hdmi", Some("usb")), "speaker", false), Some("speaker"));
        assert_eq!(next_output(&snapshot("hdmi", Some("speaker")), "gone", false), Some("speaker"));
        assert_eq!(next_output(&snapshot("usb", None), "gone", false), Some("usb"));
        assert_eq!(next_output(&snapshot("refect", None), "gone", false), Some("hdmi"));
        let none = Snapshot { outputs: Vec::new(), ..snapshot("refect", None) };
        assert_eq!(next_output(&none, "gone", true), None);
    }
}
