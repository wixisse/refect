//! What `refect-cli` and the Omarchy panel can ask, and the JSON they get back.

use crate::session::Session;
use refect_audio::{AppStream, Snapshot};
use refect_core::presets::{BANDS, Entry, Group};
use refect_core::settings::{PresetFilter, SCALE_RANGE, Settings};
use refect_core::themes;
use refect_dsp::dynamics::DynamicsMode;
use refect_dsp::spatial::{OrbitPattern, SpatialMode, SpatialSpace};
use refect_dsp::{Band, BandKind, Preset};
use serde::Deserialize;
use serde_json::{Value, json};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// The settings that only change how the window looks.
const LOOK: [&str; 16] = [
    "theme", "theme_pack", "accent", "font", "text_size", "user_scale", "corner", "app_style", "show_grid", "show_preamp", "fill_curve", "show_spectrum",
    "viz", "sidebar_animation", "sidebar_pinned", "language",
];

pub fn look(settings: &Settings) -> Value {
    let all = json!(settings);
    LOOK.iter().map(|&key| (key.to_string(), all[key].clone())).collect()
}

/// The settings with these fields replaced.
fn revised<'a>(s: &Session, fields: impl Iterator<Item = (&'a str, &'a Value)>) -> Result<Settings, String> {
    let mut next = json!(s.state.settings());
    for (key, value) in fields {
        next[key] = value.clone();
    }
    serde_json::from_value(next).map_err(|e| format!("invalid setting: {e}"))
}

/// Changes which presets the list shows, their order and their rows.
fn change_list(s: &mut Session, command: &Value) -> Result<(), String> {
    let fields = [("filter", "preset_filter"), ("sort", "preset_sort"), ("compact", "preset_compact")];
    let given: Vec<_> = fields.iter().filter_map(|&(field, key)| Some((key, command.get(field)?))).collect();
    if given.is_empty() {
        return Err("give at least one of filter, sort or compact".into());
    }
    let next = revised(s, given.into_iter())?;
    s.state.change_settings(|settings| *settings = next)
}

/// Changes the given look settings together, or none of them.
fn change_look(s: &mut Session, set: &Value) -> Result<(), String> {
    let set = set.as_object().ok_or("settings to change are required")?;
    if let Some(key) = set.keys().find(|key| !LOOK.contains(&key.as_str())) {
        return Err(format!("unknown setting \"{key}\""));
    }
    if let Some(id) = set.get("theme_pack").and_then(Value::as_str).filter(|id| !id.is_empty() && themes::find(id).is_none()) {
        return Err(format!("Could not find theme {id}."));
    }
    let next = revised(s, set.iter().map(|(key, value)| (key.as_str(), value)))?;
    if !(SCALE_RANGE.0..=SCALE_RANGE.1).contains(&next.user_scale) {
        return Err(format!("user_scale must be between {} and {}", SCALE_RANGE.0, SCALE_RANGE.1));
    }
    s.state.change_settings(|settings| *settings = next)?;
    s.check_theme();
    Ok(())
}

/// Changes the spatial stage settings together, or none of them.
fn change_spatial(s: &mut Session, set: &Value) -> Result<(), String> {
    let set = set.as_object().ok_or("spatial changes are required")?;
    const KEYS: [&str; 30] = [
        "enabled", "mode", "amount", "bass_cutoff", "space",
        "crossfeed_delay_ms", "crossfeed_tone_hz", "wide_focus_hz", "wide_center",
        "room_decay", "room_damping", "room_width", "room_diffusion",
        "three_d_rate_hz", "three_d_sway", "three_d_air", "three_d_elevation", "three_d_depth",
        "binaural_angle", "binaural_depth",
        "upmix_width", "upmix_height", "upmix_depth",
        "concert_width", "concert_height", "concert_depth",
        "orbit_pattern", "eight_d_rate_hz", "eight_d_depth", "eight_d_room",
    ];
    for key in set.keys() {
        if !KEYS.contains(&key.as_str()) {
            return Err(format!("unknown spatial setting \"{key}\""));
        }
    }
    let mut next = s.state.settings().spatial;
    if let Some(value) = set.get("enabled") {
        next.enabled = value.as_bool().ok_or("enabled must be true or false")?;
    }
    if let Some(value) = set.get("mode") {
        let message = "mode must be crossfeed, wide, room, 3d, binaural, upmix, concert, 8d or quad";
        let key = value.as_str().ok_or(message)?;
        next.mode = SpatialMode::from_key(key).ok_or(message)?;
    }
    if let Some(value) = set.get("space") {
        let key = value.as_str().ok_or("space must be studio, small-room, big-hall or cathedral")?;
        next.space = SpatialSpace::from_key(key).ok_or("space must be studio, small-room, big-hall or cathedral")?;
    }
    if let Some(value) = set.get("orbit_pattern") {
        let message = "orbit_pattern must be circle, figure-8 or spiral";
        let key = value.as_str().ok_or(message)?;
        next.orbit_pattern = OrbitPattern::from_key(key).ok_or(message)?;
    }
    let ranged = |key: &str, low: f32, high: f32| -> Result<Option<f32>, String> {
        match set.get(key) {
            None => Ok(None),
            Some(value) => {
                let number = value.as_f64().filter(|number| number.is_finite()).ok_or_else(|| format!("{key} must be a finite number"))? as f32;
                if !(low..=high).contains(&number) {
                    return Err(format!("{key} must be between {low} and {high}"));
                }
                Ok(Some(number))
            }
        }
    };
    if let Some(value) = ranged("amount", 0.0, 200.0)? {
        next.amount = value;
    }
    if let Some(value) = set.get("bass_cutoff") {
        let cutoff = value.as_f64().filter(|number| number.is_finite()).ok_or("bass_cutoff must be a finite number")? as f32;
        if cutoff != 0.0 && !(10.0..=800.0).contains(&cutoff) {
            return Err("bass_cutoff must be 0 or between 10 and 800 Hz".into());
        }
        next.bass_cutoff = cutoff;
    }
    for (key, low, high, field) in [
        ("crossfeed_delay_ms", 0.05_f32, 2.00_f32, 0usize),
        ("crossfeed_tone_hz", 200.0, 6000.0, 1),
        ("wide_focus_hz", 20.0, 2000.0, 2),
        ("wide_center", 0.0, 200.0, 3),
        ("room_decay", 20.0, 400.0, 4),
        ("room_damping", 0.0, 100.0, 5),
        ("room_width", 0.0, 200.0, 6),
        ("three_d_rate_hz", 0.02, 1.50, 7),
        ("three_d_sway", 0.0, 200.0, 8),
        ("three_d_air", 0.0, 200.0, 9),
        ("binaural_angle", 15.0, 90.0, 10),
        ("binaural_depth", 0.0, 200.0, 11),
        ("upmix_width", 0.0, 200.0, 12),
        ("upmix_height", 0.0, 200.0, 13),
        ("upmix_depth", 0.0, 200.0, 14),
        ("room_diffusion", 0.0, 200.0, 15),
        ("three_d_elevation", 0.0, 200.0, 16),
        ("three_d_depth", 0.0, 200.0, 17),
        ("concert_width", 0.0, 200.0, 18),
        ("concert_height", 0.0, 200.0, 19),
        ("concert_depth", 0.0, 200.0, 20),
        ("eight_d_rate_hz", 0.02, 1.5, 21),
        ("eight_d_depth", 0.0, 200.0, 22),
        ("eight_d_room", 0.0, 100.0, 23),
    ] {
        if let Some(value) = ranged(key, low, high)? {
            match field {
                0 => next.crossfeed_delay_ms = value,
                1 => next.crossfeed_tone_hz = value,
                2 => next.wide_focus_hz = value,
                3 => next.wide_center = value,
                4 => next.room_decay = value,
                5 => next.room_damping = value,
                6 => next.room_width = value,
                7 => next.three_d_rate_hz = value,
                8 => next.three_d_sway = value,
                9 => next.three_d_air = value,
                10 => next.binaural_angle = value,
                11 => next.binaural_depth = value,
                12 => next.upmix_width = value,
                13 => next.upmix_height = value,
                14 => next.upmix_depth = value,
                15 => next.room_diffusion = value,
                16 => next.three_d_elevation = value,
                17 => next.three_d_depth = value,
                18 => next.concert_width = value,
                19 => next.concert_height = value,
                20 => next.concert_depth = value,
                21 => next.eight_d_rate_hz = value,
                22 => next.eight_d_depth = value,
                _ => next.eight_d_room = value,
            }
        }
    }
    next.sanitize();
    s.state.change_settings(|settings| settings.spatial = next)
}

/// Changes the dynamics stage settings together, or none of them.
fn change_dynamics(s: &mut Session, set: &Value) -> Result<(), String> {
    let set = set.as_object().ok_or("dynamics changes are required")?;
    for key in set.keys() {
        if !["enabled", "mode", "amount", "limiter"].contains(&key.as_str()) {
            return Err(format!("unknown dynamics setting \"{key}\""));
        }
    }
    let mut next = s.state.settings().dynamics.clone();
    if let Some(value) = set.get("enabled") {
        next.enabled = value.as_bool().ok_or("enabled must be true or false")?;
    }
    if let Some(value) = set.get("limiter") {
        next.limiter = value.as_bool().ok_or("limiter must be true or false")?;
    }
    if let Some(value) = set.get("mode") {
        let message = "mode must be clean, night or punch";
        next.mode = DynamicsMode::from_key(value.as_str().ok_or(message)?).ok_or(message)?;
    }
    if let Some(value) = set.get("amount") {
        let amount = value.as_f64().filter(|n| n.is_finite()).ok_or("amount must be a finite number")? as f32;
        if !(0.0..=100.0).contains(&amount) {
            return Err("amount must be between 0 and 100".into());
        }
        next.amount = amount;
    }
    next.sanitize();
    s.state.change_settings(|settings| settings.dynamics = next)
}

/// Changes the final output stage settings together, or none of them.
fn change_output_stage(s: &mut Session, set: &Value) -> Result<(), String> {
    let set = set.as_object().ok_or("output stage changes are required")?;
    for key in set.keys() {
        if !["enabled", "balance", "mono", "swap", "sub_cutoff_hz", "sub_gain_db", "limiter"].contains(&key.as_str()) {
            return Err(format!("unknown output stage setting \"{key}\""));
        }
    }
    let mut next = s.state.settings().output_stage.clone();
    if let Some(value) = set.get("enabled") {
        next.enabled = value.as_bool().ok_or("enabled must be true or false")?;
    }
    if let Some(value) = set.get("mono") {
        next.mono = value.as_bool().ok_or("mono must be true or false")?;
    }
    if let Some(value) = set.get("swap") {
        next.swap = value.as_bool().ok_or("swap must be true or false")?;
    }
    if let Some(value) = set.get("limiter") {
        next.limiter = value.as_bool().ok_or("limiter must be true or false")?;
    }
    if let Some(value) = set.get("balance") {
        let balance = value.as_f64().filter(|n| n.is_finite()).ok_or("balance must be a finite number")? as f32;
        if !(-100.0..=100.0).contains(&balance) {
            return Err("balance must be between -100 and 100".into());
        }
        next.balance = balance;
    }
    if let Some(value) = set.get("sub_cutoff_hz") {
        let cutoff = value.as_f64().filter(|n| n.is_finite()).ok_or("sub_cutoff_hz must be a finite number")? as f32;
        if cutoff != 0.0 && !(40.0..=300.0).contains(&cutoff) {
            return Err("sub_cutoff_hz must be 0 or between 40 and 300 Hz".into());
        }
        next.sub_cutoff_hz = cutoff;
    }
    if let Some(value) = set.get("sub_gain_db") {
        let gain = value.as_f64().filter(|n| n.is_finite()).ok_or("sub_gain_db must be a finite number")? as f32;
        if !(-12.0..=12.0).contains(&gain) {
            return Err("sub_gain_db must be between -12 and 12".into());
        }
        next.sub_gain_db = gain;
    }
    next.sanitize();
    s.state.change_settings(|settings| settings.output_stage = next)
}

/// Changes the bass stage settings together, or none of them.
fn change_bass(s: &mut Session, set: &Value) -> Result<(), String> {
    let set = set.as_object().ok_or("bass changes are required")?;
    for key in set.keys() {
        if !["enabled", "boost_db", "mono_below_hz"].contains(&key.as_str()) {
            return Err(format!("unknown bass setting \"{key}\""));
        }
    }
    let mut next = s.state.settings().bass.clone();
    if let Some(value) = set.get("enabled") {
        next.enabled = value.as_bool().ok_or("enabled must be true or false")?;
    }
    if let Some(value) = set.get("boost_db") {
        let boost = value.as_f64().filter(|n| n.is_finite()).ok_or("boost_db must be a finite number")? as f32;
        if !(-12.0..=12.0).contains(&boost) {
            return Err("boost_db must be between -12 and 12".into());
        }
        next.boost_db = boost;
    }
    if let Some(value) = set.get("mono_below_hz") {
        let cutoff = value.as_f64().filter(|n| n.is_finite()).ok_or("mono_below_hz must be a finite number")? as f32;
        if cutoff != 0.0 && !(40.0..=400.0).contains(&cutoff) {
            return Err("mono_below_hz must be 0 or between 40 and 400 Hz".into());
        }
        next.mono_below_hz = cutoff;
    }
    next.sanitize();
    s.state.change_settings(|settings| settings.bass = next)
}

fn kind_key(kind: BandKind) -> &'static str {
    match kind {
        BandKind::Off => "off",
        BandKind::Peaking => "bell",
        BandKind::LowShelf => "lo-shelf",
        BandKind::HighShelf => "hi-shelf",
        BandKind::LowPass => "lo-pass",
        BandKind::HighPass => "hi-pass",
        BandKind::BandPass => "bandpass",
        BandKind::Notch => "notch",
        BandKind::AllPass => "allpass",
    }
}

/// Whether Refect equalizes this app: Linux moves it into its own sink.
#[cfg(target_os = "linux")]
fn is_routed(app: &AppStream, _: &Snapshot) -> bool {
    app.sink == refect_audio::SINK_NAME
}

/// Whether Refect equalizes this app: Windows captures the default output.
#[cfg(windows)]
fn is_routed(app: &AppStream, snapshot: &Snapshot) -> bool {
    app.sink == snapshot.default_sink
}

/// Whether Refect equalizes this app: macOS taps every app while it plays.
#[cfg(target_os = "macos")]
fn is_routed(app: &AppStream, snapshot: &Snapshot) -> bool {
    snapshot.playback_sink.as_ref() == Some(&app.sink)
}

/// Streams grouped into one row per application: an app may run several audio streams at once.
/// The first index is the row's id; the rest are the app's other streams.
fn app_groups(snapshot: &Snapshot) -> Vec<(usize, Vec<usize>)> {
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, app) in snapshot.apps.iter().enumerate() {
        match groups.iter_mut().find(|(_, members)| snapshot.apps[members[0]].name == app.name) {
            Some((_, members)) => members.push(i),
            None => groups.push((i, vec![i])),
        }
    }
    groups
}

fn bands(preset: &Preset) -> Vec<Value> {
    let band = |(i, b): (usize, &Band)| {
        json!({
            "index": i + 1,
            "freq": b.freq,
            "gain": b.gain,
            "q": b.q,
            "kind": b.kind.label(),
            "kind_key": kind_key(b.kind),
            "on": b.kind != BandKind::Off,
        })
    };
    preset.bands.iter().enumerate().map(band).collect()
}

/// The bands a listed preset would open with; nothing changes.
fn preview(s: &Session, command: &Value) -> Result<Value, String> {
    let name = command["name"].as_str().unwrap_or("");
    let i = chosen(s, command, |e| s.state.is_installed(e)).unwrap_or_else(|| find_installed(s, name))?;
    Ok(json!({"bands": bands(s.state.as_opened(i))}))
}

/// Tells one saved content of a preset from another.
fn revision(preset: &Preset) -> String {
    let mut hasher = DefaultHasher::new();
    json!(preset).to_string().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

pub fn status(s: &Session) -> Value {
    let (state, snapshot) = (&s.state, &s.snapshot);
    let (settings, preset, current) = (state.settings(), state.preset(), state.current());
    let selected = s.output();
    let label = snapshot.outputs.iter().find(|o| o.name == selected).map_or(&selected, |o| &o.label);
    let engine = match s.status().map(|status| status.state) {
        Some(0) => "starting",
        Some(1) => "running",
        Some(_) => "error",
        None => "disabled",
    };
    let outputs = snapshot.outputs.iter().enumerate().map(|(i, o)| {
        json!({
            "index": i + 1,
            "name": o.name,
            "label": o.label,
            "detail": o.detail,
            "running": o.running,
            "selected": o.name == selected,
        })
    });
    let apps = app_groups(snapshot).into_iter().map(|(first, members)| {
        let a = &snapshot.apps[first];
        // The app's loudest stream is the volume the row shows; a row counts as muted only when
        // every stream of the app is, since turning the row's volume acts on all of them.
        let volume = members.iter().map(|&i| snapshot.apps[i].volume).fold(0.0f32, f32::max);
        let mute = members.iter().all(|&i| snapshot.apps[i].mute);
        let detail = members.iter().map(|&i| snapshot.apps[i].detail.as_str()).find(|d| !d.is_empty()).unwrap_or("");
        let routed = members.iter().all(|&i| is_routed(&snapshot.apps[i], snapshot));
        json!({
            "id": a.id,
            "name": a.name,
            "detail": detail,
            "volume": volume,
            "mute": mute,
            "sink": a.sink,
            "routed": routed,
        })
    });
    let library = state.entries().iter().enumerate().filter(|(_, e)| state.is_installed(e)).map(|(i, e)| {
        json!({
            "index": i,
            "name": e.preset.name,
            "group": e.group.title(),
            "group_key": e.group.key(),
            "subjective": e.group.is_subjective(),
            "file": e.file(),
            "catalog_id": e.catalog_id,
            "chain": e.preset.chain.is_some(),
            "preamp": e.preset.preamp,
            "revision": revision(&e.preset),
            "active": current == Some(i),
            "modified": state.is_modified(i),
        })
    });
    let shown: Vec<usize> = Group::ALL.iter().flat_map(|&group| state.listed(group, "")).collect();
    let counts: Vec<usize> = PresetFilter::ALL.iter().map(|&filter| state.filter_count(filter)).collect();
    let noise_control = s.noise_control().map(|noise| {
        json!({
            "device": noise.device,
            "family": noise.family,
            "mode": noise.mode.key(),
            "modes": noise.modes.iter().map(|mode| mode.key()).collect::<Vec<_>>(),
        })
    });
    json!({
        "engine": engine,
        "error": s.problem(),
        "underruns": s.status().map_or(0, |status| status.underruns),
        "bypass": state.bypass(),
        "ab": state.ab().map(|ab| json!({"slot": ab.slot, "match": ab.match_on, "trim_db": ab.trim_db})),
        "auto_preamp": settings.auto_preamp,
        "chain_lock": settings.chain_lock,
        "spatial": settings.spatial,
        "dynamics": settings.dynamics,
        "bass": settings.bass,
        "output_stage": settings.output_stage,
        "creating": state.is_creating(),
        "autoload": settings.autoload,
        "linked": state.is_linked(&selected),
        "auto_output": settings.auto_output,
        "suggestions": settings.suggestions,
        "look": look(settings),
        "preset_list": {
            "filter": settings.preset_filter,
            "sort": settings.preset_sort,
            "compact": settings.preset_compact,
            "shown": shown,
            "counts": counts,
        },
        "output": selected,
        "output_label": label,
        "noise_control": noise_control,
        "preset": {
            "name": preset.name,
            "group": current.map_or("Custom", |i| state.entries()[i].group.title()),
            "current": current,
            "opened": state.opened(),
            "modified": current.is_some_and(|i| state.is_modified(i)),
            "preamp": preset.preamp,
            "bands": bands(preset),
        },
        "outputs": outputs.collect::<Vec<_>>(),
        "apps": apps.collect::<Vec<_>>(),
        "library": library.collect::<Vec<_>>(),
        "appearance": s.appearance(),
    })
}

fn catalog(s: &Session) -> Value {
    let state = &s.state;
    let bundled = state.entries().iter().enumerate().filter(|(_, e)| e.group.is_installable());
    let presets = bundled.map(|(i, e)| {
        json!({
            "index": i,
            "name": e.preset.name,
            "group": e.group.title(),
            "group_key": e.group.key(),
            "subjective": e.group.is_subjective(),
            "installed": state.is_installed(e),
            "modified": state.is_modified(i),
        })
    });
    json!({"presets": presets.collect::<Vec<_>>()})
}

/// The one listed preset with this name, or whose name contains it.
fn find(entries: &[Entry], query: &str, listed: impl Fn(&Entry) -> bool) -> Result<Option<usize>, String> {
    if query.is_empty() {
        return Err("preset name is required".into());
    }
    let listed = || entries.iter().enumerate().filter(|(_, e)| listed(e));
    let exact = listed().find(|(_, e)| e.preset.name == query);
    if let Some((i, _)) = exact.or_else(|| listed().find(|(_, e)| e.preset.name.eq_ignore_ascii_case(query))) {
        return Ok(Some(i));
    }
    let needle = query.to_lowercase();
    let hits: Vec<_> = listed().filter(|(_, e)| e.preset.name.to_lowercase().contains(&needle)).collect();
    if hits.len() > 1 {
        let names: Vec<&str> = hits.iter().take(6).map(|(_, e)| e.preset.name.as_str()).collect();
        return Err(format!("ambiguous preset \"{query}\": {}", names.join(", ")));
    }
    Ok(hits.first().map(|(i, _)| *i))
}

fn find_installed(s: &Session, query: &str) -> Result<usize, String> {
    let entries = s.state.entries();
    if let Some(i) = find(entries, query, |e| s.state.is_installed(e))? {
        return Ok(i);
    }
    let needle = query.to_lowercase();
    Err(if entries.iter().any(|e| e.preset.name.to_lowercase().contains(&needle)) {
        format!("preset \"{query}\" is not installed; run `refect-cli install \"{query}\"` first")
    } else {
        format!("no preset matching \"{query}\"")
    })
}

/// The preset a command names by its file, its catalog id or both, `null` when it has none, as names may repeat.
fn chosen(s: &Session, command: &Value, listed: impl Fn(&Entry) -> bool) -> Option<Result<usize, String>> {
    let given = |key: &str| match command.get(key)? {
        Value::Null => Some(Ok(None)),
        Value::String(text) => Some(Ok(Some(text.as_str()))),
        _ => Some(Err(format!("{key} must be a string"))),
    };
    let (file, id) = (given("file").transpose(), given("catalog_id").transpose());
    if matches!((&file, &id), (Ok(None), Ok(None))) {
        return None;
    }
    let name = command["name"].as_str().unwrap_or("");
    let find = |file: Option<Option<&str>>, id: Option<Option<&str>>| {
        let same = |e: &Entry| e.preset.name == name && file.is_none_or(|file| e.file() == file) && id.is_none_or(|id| e.catalog_id.as_deref() == id);
        let found: Vec<usize> = s.state.entries().iter().enumerate().filter(|(_, e)| listed(e) && same(e)).map(|(i, _)| i).collect();
        match found[..] {
            [i] => Ok(i),
            [] => Err(format!("Preset {name} is no longer available.")),
            _ => {
                let files: Vec<&str> = found.iter().take(6).filter_map(|&i| s.state.entries()[i].file()).collect();
                Err(format!("ambiguous preset \"{name}\": {}", files.join(", ")))
            }
        }
    };
    Some(file.and_then(|file| find(file, id?)))
}

fn find_output(s: &Session, query: &str) -> Result<usize, String> {
    if query.is_empty() {
        return Err("output name is required".into());
    }
    let outputs = &s.snapshot.outputs;
    let named = |o: &refect_audio::OutputDevice| [&o.name, &o.label, &o.detail].iter().any(|text| text.eq_ignore_ascii_case(query));
    if let Some(i) = outputs.iter().position(named) {
        return Ok(i);
    }
    match query.parse::<usize>() {
        Ok(n) if (1..=outputs.len()).contains(&n) => Ok(n - 1),
        Ok(n) => Err(format!("no output numbered {n}")),
        Err(_) => Err(format!("no output matching \"{query}\"")),
    }
}

fn find_app(s: &Session, command: &Value) -> Result<Vec<usize>, String> {
    let id = command["id"].as_u64().ok_or("app stream id is required")?;
    app_groups(&s.snapshot)
        .into_iter()
        .find(|(first, _)| u64::from(s.snapshot.apps[*first].id) == id)
        .map(|(_, members)| members)
        .ok_or_else(|| format!("no app stream with id {id}"))
}

fn edit_band(s: &mut Session, command: &Value) -> Result<(), String> {
    let index = command["index"].as_u64().ok_or("band index (1-10) is required")?;
    if !(1..=BANDS as u64).contains(&index) {
        return Err(format!("band index must be between 1 and {BANDS}"));
    }
    let number = |key: &str| command[key].as_f64().map(|v| v as f32);
    let (freq, gain, q) = (number("freq"), number("gain"), number("q"));
    let kind = command["kind"].as_str().map(|k| BandKind::from_label(k).ok_or_else(|| format!("unknown filter type \"{k}\""))).transpose()?;
    if freq.is_none() && gain.is_none() && q.is_none() && kind.is_none() {
        return Err("give at least one of freq, gain, q or kind".into());
    }
    if [freq, gain, q].iter().flatten().any(|v| !v.is_finite()) {
        return Err("band values must be finite numbers".into());
    }
    s.state.edit_band(index as usize - 1, |b| {
        b.freq = freq.unwrap_or(b.freq);
        b.gain = gain.unwrap_or(b.gain);
        b.q = q.unwrap_or(b.q);
        b.kind = kind.unwrap_or(b.kind);
    });
    Ok(())
}

fn change(s: &mut Session, name: &str, command: &Value) -> Result<(), String> {
    // The window says which opened preset it changes; another may have been opened on the way.
    if command["opened"].as_u64().is_some_and(|opened| opened != s.state.opened()) {
        return Err("Active preset changed, so this action was not applied.".into());
    }
    let text = |key: &str| command[key].as_str().unwrap_or("").trim();
    let on = command["on"].as_bool();
    match name {
        "install" | "uninstall" | "remove" => {
            let query = text("name");
            let i = find(s.state.entries(), query, |e| e.group.is_installable())?
                .ok_or_else(|| format!("no bundled preset matching \"{query}\""))?;
            let target = s.state.entries()[i].preset.name.clone();
            s.state.set_installed(&target, name == "install")
        }
        // `refect-cli` sends this after it changed a file itself.
        "rescan" if command["notify"] == true => s.state.reread(),
        "rescan" => s.state.rescan(),
        "new" => {
            match text("from") {
                "flat" => s.state.start_new(),
                "copy" => s.state.start_copy(),
                other => return Err(format!("cannot start a preset from \"{other}\"")),
            }
            Ok(())
        }
        "import" => s.state.start_import(text("file"), text("text")),
        "cancel-new" => {
            s.state.cancel_new();
            Ok(())
        }
        "export" => s.state.export(Path::new(text("path"))),
        "add" => {
            let preset = Preset::deserialize(&command["preset"]).map_err(|e| format!("invalid preset: {e}"))?;
            s.state.add_community(command["id"].as_str().unwrap_or(""), &preset)
        }
        "delete" => {
            // The files may have changed since they were read.
            s.state.reread()?;
            let query = text("name");
            let saved = |e: &Entry| e.group == Group::Saved && e.preset.name.eq_ignore_ascii_case(query);
            let i = match chosen(s, command, |e| e.group == Group::Saved) {
                Some(i) => i?,
                None => find(s.state.entries(), query, saved)?.ok_or_else(|| format!("no saved preset named \"{query}\""))?,
            };
            s.state.delete(i)
        }
        "remove-community" => {
            s.state.reread()?;
            let query = text("name");
            let community = |e: &Entry| e.group == Group::Community;
            let i = match chosen(s, command, community) {
                Some(i) => i?,
                None => find(s.state.entries(), query, |e| community(e) && e.preset.name.eq_ignore_ascii_case(query))?
                    .ok_or_else(|| format!("no Community preset named \"{query}\""))?,
            };
            s.state.remove_community(i)
        }
        "select" => {
            let i = chosen(s, command, |e| s.state.is_installed(e)).unwrap_or_else(|| find_installed(s, text("name")))?;
            s.state.select(i);
            Ok(())
        }
        "bypass" => {
            s.state.set_bypass(on.unwrap_or(!s.state.bypass()));
            Ok(())
        }
        "settings" => change_look(s, &command["set"]),
        "spatial" => change_spatial(s, &command["set"]),
        "dynamics" => change_dynamics(s, &command["set"]),
        "bass" => change_bass(s, &command["set"]),
        "output-stage" => change_output_stage(s, &command["set"]),
        "preset-list" => change_list(s, command),
        "auto-preamp" => s.state.set_auto_preamp(on.unwrap_or(!s.state.settings().auto_preamp)),
        "chain-lock" => {
            let next = on.unwrap_or(!s.state.settings().chain_lock);
            s.state.change_settings(|settings| settings.chain_lock = next)
        }
        "autoload" if command["clear"] == true => s.state.clear_autoload(),
        "autoload" => {
            let query = text("preset");
            let output = match command.get("output") {
                None => s.output(),
                Some(name) => name.as_str().filter(|name| !name.is_empty()).ok_or("output must be the name of an output")?.to_owned(),
            };
            if command["open"] == true {
                return s.state.link_open(&output);
            }
            let linked = if command["off"] == true {
                None
            } else if query.eq_ignore_ascii_case("flat") && !s.state.entries().iter().any(|e| s.state.is_installed(e) && e.preset.name.eq_ignore_ascii_case(query)) {
                Some("Flat".to_string())
            } else {
                let i = find_installed(s, query)?;
                Some(s.state.entries()[i].preset.name.clone())
            };
            s.state.set_autoload(&output, linked.as_deref())
        }
        "reset" | "revert" => {
            let i = match (chosen(s, command, |e| s.state.is_installed(e)), text("name")) {
                (Some(i), _) => i?,
                (None, "") => s.state.current().ok_or("no preset is selected to reset")?,
                (None, query) => find_installed(s, query)?,
            };
            s.state.revert(i);
            Ok(())
        }
        "preamp" => {
            let db = command["db"].as_f64().filter(|v| v.is_finite()).ok_or("preamp db must be a finite number")?;
            s.state.set_preamp(db as f32)
        }
        "band" => edit_band(s, command),
        "save" => match text("name") {
            "" if s.state.current().is_some() => s.state.save_changes(),
            "" => Err("a name is required to save a new preset".into()),
            given => s.state.save_as(given),
        },
        "noise-mode" => s.set_noise_mode(text("mode")),
        "auto-output" => {
            let on = on.unwrap_or(!s.state.settings().auto_output);
            s.state.change_settings(|settings| settings.auto_output = on)?;
            s.follow_again();
            s.rescan();
            Ok(())
        }
        "output" if command["next"] == true => {
            let count = s.snapshot.outputs.len();
            if count < 2 {
                return Ok(());
            }
            let output = s.output();
            let current = s.snapshot.outputs.iter().position(|o| o.name == output).unwrap_or(count - 1);
            s.switch_output((current + 1) % count)
        }
        "output" => {
            let i = find_output(s, text("name"))?;
            s.switch_output(i)
        }
        "app-mute" => {
            let members = find_app(s, command)?;
            let mute = command["mute"].as_bool().unwrap_or(!s.snapshot.apps[members[0]].mute);
            s.set_app_mute(&members, mute)
        }
        "ab" => {
            // A slot, a stop, a start, a match toggle; nothing given toggles between the two slots.
            let slot = command["slot"].as_str();
            if command["stop"].as_bool().unwrap_or(false) {
                s.state.stop_ab();
            } else if let Some(on) = command["match"].as_bool() {
                s.state.set_ab_match(on);
            } else if command["active"].as_bool().unwrap_or(false) {
                s.state.start_ab();
            } else {
                match slot {
                    Some("a" | "A") => s.state.set_ab_slot(0),
                    Some("b" | "B") => s.state.set_ab_slot(1),
                    _ => s.state.toggle_ab(),
                }
            }
            Ok(())
        }
        "app-volume" => {
            let volume = command["volume"].as_f64().filter(|v| v.is_finite()).ok_or("volume must be a finite number between 0 and 1")?;
            let members = find_app(s, command)?;
            s.set_app_volume(&members, volume.clamp(0.0, 1.0) as f32)
        }
        "suggestions" => {
            let on = on.unwrap_or(!s.state.settings().suggestions);
            s.state.change_settings(|settings| settings.suggestions = on)
        }
        "suggest-dismiss" => {
            let id = text("id");
            if id.is_empty() {
                return Err("suggestion id is required".into());
            }
            let dir = refect_core::paths::config_dir()?;
            refect_core::suggest::dismiss(&dir, id)
        }
        "suggestions-reset" => {
            let dir = refect_core::paths::config_dir()?;
            refect_core::suggest::clear_dismissed(&dir)
        }
        other => Err(format!("unknown command \"{other}\"")),
    }
}

pub fn answer(s: &mut Session, command: &Value) -> Value {
    let data = match command["cmd"].as_str().unwrap_or("") {
        "ping" => Ok(json!({"pong": true, "pid": std::process::id()})),
        "appearance" => Ok(s.appearance()),
        "status" => Ok(status(s)),
        "catalog" => Ok(catalog(s)),
        "suggest" => crate::suggest::suggest(s),
        "preview" => preview(s, command),
        name => {
            let done = change(s, name, command);
            if done.is_ok() && matches!(name, "select" | "reset" | "revert" | "preamp" | "band" | "save" | "new" | "import") {
                s.keep_preset();
            }
            s.check_state();
            done.map(|()| status(s))
        }
    };
    match data {
        Ok(data) => json!({"ok": true, "data": data}),
        Err(error) => json!({"ok": false, "error": error}),
    }
}
