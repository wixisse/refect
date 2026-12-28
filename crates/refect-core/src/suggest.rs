//! Local recommendations: device matching, taste curves and dismissed suggestions.

use crate::paths::write_atomic;
use refect_dsp::{Preset, SAMPLE_RATE, response};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub const CURVE_POINTS: usize = 24;
/// A saved or edited curve must move this far from flat before taste ranking runs.
pub const MIN_TASTE_RMS: f32 = 0.6;
/// Candidates farther than this many dB RMS from the listener's curve are not suggested.
pub const MAX_TASTE_DISTANCE: f32 = 4.0;

/// Words that describe a connection or device class rather than the model.
const GENERIC: &[&str] = &[
    "audio", "analog", "analogue", "digital", "device", "output", "outputs", "builtin", "built", "internal", "usb",
    "stereo", "mono", "surround", "sound", "sink", "card", "hda", "pci", "platform", "alsa", "generic", "high",
    "definition", "controller", "hifi", "headphone", "headphones", "headset", "headsets", "earbud", "earbuds",
    "earphone", "earphones", "speaker", "speakers", "line", "in", "out", "input", "jack", "front", "rear",
    "center", "subwoofer", "lfe", "side", "interface", "bluetooth",
];

fn significant(text: &str) -> (Vec<String>, String) {
    let tokens: Vec<String> = text
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty() && !GENERIC.contains(token))
        .map(str::to_string)
        .collect();
    let compact = tokens.concat();
    (tokens, compact)
}

/// The product part of a profile name, before its source details.
pub fn product_part(name: &str) -> &str {
    name.split(" · ").next().unwrap_or(name)
}

/// A normalised key for deduplicating profiles of the same product.
pub fn product_key(name: &str) -> String {
    significant(product_part(name)).1
}

/// How confidently a device label and detail match a profile's product name, from 0 to 1.
pub fn device_match_score(device_text: &str, profile_name: &str) -> f64 {
    let (device_tokens, device_compact) = significant(device_text);
    let (profile_tokens, profile_compact) = significant(product_part(profile_name));
    if device_tokens.is_empty() || profile_tokens.is_empty() {
        return 0.0;
    }
    let signal = |tokens: &[String]| tokens.len() >= 2 || tokens.iter().any(|token| token.len() >= 5);
    if !signal(&device_tokens) || !signal(&profile_tokens) {
        return 0.0;
    }
    if device_compact == profile_compact {
        return 1.0;
    }
    let all_in = |a: &[String], b: &[String]| a.iter().all(|token| b.contains(token));
    if all_in(&device_tokens, &profile_tokens) {
        let ratio = device_tokens.len() as f64 / profile_tokens.len() as f64;
        return 0.78 + 0.17 * ratio.sqrt();
    }
    if all_in(&profile_tokens, &device_tokens) {
        let ratio = profile_tokens.len() as f64 / device_tokens.len() as f64;
        return 0.74 + 0.17 * ratio.sqrt();
    }
    0.0
}

/// Log-spaced frequencies used for comparing tone shapes.
pub fn curve_freqs() -> Vec<f32> {
    (0..CURVE_POINTS)
        .map(|i| 20.0 * 1000f32.powf(i as f32 / (CURVE_POINTS - 1) as f32))
        .collect()
}

/// A preset's tone shape, independent of its overall loudness and preamp.
pub fn shape(preset: &Preset) -> Vec<f32> {
    let freqs = curve_freqs();
    let mut values = response(preset, &freqs, SAMPLE_RATE as f32);
    let mean = values.iter().sum::<f32>() / values.len().max(1) as f32;
    for value in &mut values {
        *value -= mean;
    }
    values
}

/// The weighted average of several tone shapes; `None` if they are too close to flat to say much.
pub fn taste_shape(signals: &[(&Preset, f32)]) -> Option<Vec<f32>> {
    let total: f32 = signals.iter().map(|(_, weight)| *weight).sum();
    if total <= 0.0 {
        return None;
    }
    let freqs = curve_freqs();
    let mut values = vec![0.0f32; freqs.len()];
    for (preset, weight) in signals {
        let curve = shape(preset);
        for (sum, value) in values.iter_mut().zip(curve) {
            *sum += value * *weight;
        }
    }
    for value in &mut values {
        *value /= total;
    }
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    for value in &mut values {
        *value -= mean;
    }
    let rms = (values.iter().map(|value| value * value).sum::<f32>() / values.len() as f32).sqrt();
    (rms >= MIN_TASTE_RMS).then_some(values)
}

/// RMS dB distance between a taste shape and a candidate preset's tone shape.
pub fn shape_distance(target: &[f32], preset: &Preset) -> f32 {
    let curve = shape(preset);
    let sum: f32 = target.iter().zip(curve.iter()).map(|(a, b)| (a - b).powi(2)).sum();
    (sum / target.len().max(1) as f32).sqrt()
}

/// Highest point of a preset's response, preamp included, in dB.
pub fn peak_db(preset: &Preset) -> f32 {
    response(preset, &curve_freqs(), SAMPLE_RATE as f32).into_iter().fold(-120.0f32, f32::max)
}

#[derive(Default, Serialize, Deserialize)]
struct DismissedFile {
    #[serde(default)]
    dismissed: BTreeSet<String>,
}

fn dismissed_path(dir: &Path) -> PathBuf {
    dir.join("suggestions.json")
}

fn read_dismissed(dir: &Path) -> Result<DismissedFile, String> {
    let path = dismissed_path(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(DismissedFile::default()),
        Err(e) => return Err(format!("Could not read suggestions in {}: {e}.", path.display())),
    };
    serde_json::from_str(&text).map_err(|e| format!("Invalid suggestions in {}: {e}.", path.display()))
}

fn write_dismissed(dir: &Path, file: &DismissedFile) -> Result<(), String> {
    let path = dismissed_path(dir);
    let text = serde_json::to_string(file).map_err(|e| format!("Could not save suggestions: {e}."))?;
    write_atomic(&path, &(text + "\n")).map_err(|e| format!("Could not save suggestions to {}: {e}.", path.display()))
}

/// The suggestion ids dismissed so far.
pub fn load_dismissed(dir: &Path) -> BTreeSet<String> {
    read_dismissed(dir).map(|file| file.dismissed).unwrap_or_default()
}

/// Remembers not to show `id` again.
pub fn dismiss(dir: &Path, id: &str) -> Result<(), String> {
    let mut file = read_dismissed(dir)?;
    file.dismissed.insert(id.to_string());
    write_dismissed(dir, &file)
}

/// Forgets all dismissed suggestions.
pub fn clear_dismissed(dir: &Path) -> Result<(), String> {
    write_dismissed(dir, &DismissedFile::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::flat;
    use refect_dsp::{Band, BandKind};

    #[test]
    fn device_names_match_product_names_without_guessing_models() {
        assert_eq!(device_match_score("Sony WH-1000XM5", "Sony WH-1000XM5 · AutoEQ · Measured by Rtings"), 1.0);
        assert!(device_match_score("WH-1000XM5 Bluetooth", "Sony WH-1000XM5 · AutoEQ · Measured by Rtings") > 0.85);
        assert!(device_match_score("AirPods Pro", "Apple AirPods Pro · AutoEQ · Measured by crinacle") > 0.85);
        assert!(device_match_score("Sennheiser HD 650", "Sennheiser HD 650") > 0.95);
        assert_eq!(device_match_score("Sony WH-1000XM4", "Sony WH-1000XM5 · AutoEQ · Measured by Rtings"), 0.0);
        assert_eq!(device_match_score("USB Audio Device", "Sony WH-1000XM5"), 0.0);
        assert_eq!(device_match_score("Built-in Audio Analog Stereo", "Sony WH-1000XM5"), 0.0);
        assert_eq!(device_match_score("Studio Monitors", "Sony WH-1000XM5"), 0.0);
    }

    #[test]
    fn product_keys_group_measurement_variants() {
        assert_eq!(
            product_key("Sony WH-1000XM5 · AutoEQ · Measured by Rtings"),
            product_key("Sony WH-1000XM5 · oratory1990 · Harman Target")
        );
        assert_ne!(product_key("Sony WH-1000XM5"), product_key("Sony WH-1000XM4"));
    }

    #[test]
    fn flat_saved_presets_do_not_make_taste_recommendations() {
        let flat = flat("Flat");
        assert!(taste_shape(&[(&flat, 1.0)]).is_none());
    }

    #[test]
    fn a_bass_boost_prefers_the_bassier_candidate() {
        let mut bass = flat("Bass");
        bass.bands[0] = Band::new(31.0, 6.0, 0.9, BandKind::Peaking);
        let mut treble = flat("Treble");
        treble.bands[8] = Band::new(8000.0, 5.0, 0.9, BandKind::Peaking);
        let neutral = flat("Neutral");
        let target = taste_shape(&[(&bass, 1.0)]).unwrap();
        assert!(shape_distance(&target, &bass) < shape_distance(&target, &treble));
        assert!(shape_distance(&target, &bass) < shape_distance(&target, &neutral));
        assert!(peak_db(&bass) > 0.0);
        assert_eq!(peak_db(&neutral), 0.0);
    }
}