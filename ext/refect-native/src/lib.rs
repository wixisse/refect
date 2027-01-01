//! Refect's equalizer math and its running session, as the `refect-native` module its TSX imports.

pub mod catalog;
pub mod commands;
mod folder;
pub mod session;
mod suggest;
#[cfg(target_os = "linux")]
mod mini_window;

use nsh_core::element::blocking;
use nsh_core::prelude::*;
use refect_core::appearance::{self, Surroundings};
use refect_core::paths;
use refect_core::settings::Settings;
use refect_core::state::State;
use refect_dsp::{Band, BandKind, Preset, response};
use session::Running;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Reads frequency, gain, Q and kind index per band, and rejects a partial band or an unknown kind.
fn read_bands(values: &[f64]) -> Result<Vec<Band>, String> {
    if values.len() % 4 != 0 {
        return Err(format!("bands hold 4 values each, got {} values", values.len()));
    }
    values
        .chunks_exact(4)
        .map(|b| {
            let kind = BandKind::ALL
                .into_iter()
                .find(|kind| f64::from(kind.as_u8()) == b[3])
                .ok_or_else(|| format!("unknown band kind {}", b[3]))?;
            Ok(Band::new(b[0] as f32, b[1] as f32, b[2] as f32, kind))
        })
        .collect()
}

/// The equalizer's math.
#[module]
pub struct Equalizer;

#[module]
impl Equalizer {
    /// The response in dB at each of `freqs`, filtered at `rate` Hz; `bands` holds frequency, gain, Q and kind index per band.
    pub fn response(preamp: f64, bands: Vec<f64>, freqs: Vec<f64>, rate: f64) -> Result<Vec<f64>, String> {
        let preset = Preset { name: String::new(), preamp: preamp as f32, bands: read_bands(&bands)?, chain: None };
        let freqs: Vec<f32> = freqs.iter().map(|&f| f as f32).collect();
        Ok(response(&preset, &freqs, rate as f32).into_iter().map(f64::from).collect())
    }
}

#[cfg(target_os = "linux")]
fn system_blur_enabled() -> bool {
    let output = std::process::Command::new("hyprctl").args(["-j", "getoption", "decoration:blur:enabled"]).output().ok();
    output
        .filter(|out| out.status.success())
        .and_then(|out| serde_json::from_slice::<serde_json::Value>(&out.stdout).ok())
        .and_then(|value| value.get("bool").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

#[cfg(target_os = "macos")]
fn system_blur_enabled() -> bool {
    let out = std::process::Command::new("defaults").args(["read", "com.apple.universalaccess", "reduceTransparency"]).output().ok();
    out.filter(|out| out.status.success()).map_or(true, |out| String::from_utf8_lossy(&out.stdout).trim() != "1")
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn system_blur_enabled() -> bool {
    false
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

pub(crate) fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The equalizer behind the window: audio engine, presets, `refect-cli` and the Omarchy panel.
#[module]
pub struct Session;

#[module]
impl Session {
    /// Starts equalizing the system's audio, once; false while another Refect does.
    pub fn start(system_dark: bool, reduced_motion: bool) -> Result<bool, String> {
        let mut running = running();
        if running.is_none() {
            let around = Surroundings { system_dark, reduced_motion };
            let mirror = paths::cache_dir()?.join("status.json");
            let session = session::Session::new(State::open(paths::config_dir()?), mirror, around);
            *running = Running::start(session, true)?;
        }
        Ok(running.is_some())
    }

    /// Tells the session how the desktop looks now.
    pub fn surroundings(system_dark: bool, reduced_motion: bool) {
        if let Some(running) = &*running() {
            running.surroundings(Surroundings { system_dark, reduced_motion });
        }
    }

    /// Carries out one command, written as `refect-cli` sends it, and answers in JSON.
    pub async fn ask(command: String) -> Result<String, String> {
        let ask = running().as_ref().map(|running| running.ask(command)).ok_or("the session has not started")?;
        blocking(ask).await.map_err(|e| e.to_string())
    }

    /// Every theme's id, name and five preview colors in JSON; the first is the built-in look with this accent.
    pub fn themes(accent: String, dark: bool) -> Result<String, String> {
        let accent = serde_json::from_value(accent.into()).map_err(|e| format!("invalid accent: {e}"))?;
        Ok(appearance::previews(accent, dark).to_string())
    }

    /// The accents of the built-in look in JSON.
    pub fn accents(dark: bool) -> String {
        appearance::accents(dark).to_string()
    }

    /// The look before anything was changed, in JSON.
    pub fn default_look() -> String {
        commands::look(&Settings::default()).to_string()
    }

    /// Shows the folder that holds the settings and saved presets in the file manager.
    pub async fn open_folder() -> Result<(), String> {
        let open = || {
            let dir = paths::config_dir()?;
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            folder::show(&dir)
        };
        blocking(open).await.map_err(|e| e.to_string())?
    }

    /// How often the status changed; 0 before the first.
    pub fn version() -> f64 {
        running().as_ref().map_or(0.0, |running| running.view().status().0 as f64)
    }

    /// The last status in JSON, as `refect-cli` gets it.
    pub fn status() -> String {
        running().as_ref().map(|running| running.view().status().1.clone()).unwrap_or_default()
    }

    /// The output spectrum, one level from 0 to 1 per bar, low to high; empty without audio.
    pub fn spectrum() -> Vec<f64> {
        let levels = running().as_ref().map(|running| running.view().spectrum()).unwrap_or_default();
        levels.into_iter().map(f64::from).collect()
    }

    /// The rate the engine filters at, in Hz; 0 before it runs.
    pub fn rate() -> f64 {
        running().as_ref().map_or(0.0, |running| f64::from(running.view().rate()))
    }

    /// RMS level of the last played block, linear amplitude; 0 before the engine runs.
    pub fn rms() -> f64 {
        running().as_ref().map_or(0.0, |running| f64::from(running.view().rms()))
    }

    /// How much room is left before the output clips, in dB; 60 before it runs or while quiet.
    pub fn headroom() -> f64 {
        running().as_ref().map_or(60.0, |running| f64::from(running.view().headroom()))
    }

    /// Current dynamics compressor gain reduction in dB.
    pub fn gain_reduction() -> f64 {
        running().as_ref().map_or(0.0, |running| f64::from(running.view().gain_reduction()))
    }

    /// Smoothed stereo side energy share in 0..1.
    pub fn stereo_width() -> f64 {
        running().as_ref().map_or(0.0, |running| f64::from(running.view().stereo_width()))
    }

    /// Smoothed left-minus-right energy balance: -1 left, 0 centre, +1 right.
    pub fn pan_balance() -> f64 {
        running().as_ref().map_or(0.0, |running| f64::from(running.view().pan_balance()))
    }

    /// Current 8D or Quad orbit position as (horizontal, front) in -1..1; empty outside those modes.
    pub fn orbit() -> Vec<f64> {
        running()
            .as_ref()
            .and_then(|running| running.view().orbit())
            .map(|(x, z)| vec![f64::from(x), f64::from(z)])
            .unwrap_or_default()
    }

    /// Whether the desktop asks for backdrop blur behind translucent windows.
    pub fn system_blur() -> bool {
        system_blur_enabled()
    }

    /// Floats and restores the compact window under Hyprland; false when plain attributes should do it.
    pub fn mini_window(on: bool, width: f64, height: f64) -> bool {
        #[cfg(target_os = "linux")]
        {
            mini_window::mini(on, width, height)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (on, width, height);
            false
        }
    }

    /// Gives the system its sound back. Not `async`: a quitting app waits only 200 ms for promises.
    pub fn stop() {
        drop(running().take());
    }
}

#[native_module("refect-native")]
fn native(registry: &mut Registry) {
    registry.module::<catalog::Catalog>();
    registry.module::<Equalizer>();
    registry.module::<Session>();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_band_kind_is_read_back() {
        for kind in BandKind::ALL {
            let bands = read_bands(&[1000.0, 3.0, 0.7, f64::from(kind.as_u8())]).unwrap();
            assert_eq!(bands, vec![Band::new(1000.0, 3.0, 0.7, kind)]);
        }
    }

    #[test]
    fn a_partial_band_and_an_unknown_kind_are_rejected() {
        assert!(read_bands(&[1000.0, 3.0, 0.7]).unwrap_err().contains("got 3 values"));
        for kind in [99.0, -1.0, 1.5, f64::NAN] {
            assert!(read_bands(&[1000.0, 3.0, 0.7, kind]).unwrap_err().contains("unknown band kind"));
        }
    }
}
