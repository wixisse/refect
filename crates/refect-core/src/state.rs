//! The equalizer's state: the open preset, its unsaved edits, bypass, preamp guard and output links.

use crate::presets::{
    BANDS, Entry, GAIN_RANGE, Group, Library, SOURCE_COMMUNITY, autoeq_entries, check_catalog_id, clamp_band, finite, flat, free_file, library_in,
    listening_entries, normalize, parse_import, read_saved, remove_preset, save_preset_in, write_preset,
};
use crate::paths::write_atomic;
use crate::settings::{PresetFilter, PresetSort, Settings};
use refect_dsp::chain::ProcessingChain;
use refect_dsp::preset::to_easyeffects;
use refect_dsp::{Band, BandKind, Preset, SAMPLE_RATE, loudness_db, response};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// What identifies a preset; saved ones may share a name, and a file may come to hold another preset.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Bundled(String),
    Saved { path: PathBuf, name: String, catalog_id: Option<String> },
}

impl Key {
    fn of(e: &Entry) -> Key {
        match &e.path {
            Some(path) => Key::Saved { path: path.clone(), name: e.preset.name.clone(), catalog_id: e.catalog_id.clone() },
            None => Key::Bundled(e.preset.name.clone()),
        }
    }

}

/// What an output's link opens.
#[derive(PartialEq)]
enum Linked {
    Entry(usize),
    Flat,
}

/// What was open before a new preset was started.
struct Origin {
    current: Option<usize>,
    is_flat: bool,
    gone: Option<Preset>,
    preset: Preset,
    selected: usize,
    last_kind: [BandKind; BANDS],
}

impl Origin {
    fn new(current: Option<usize>, preset: Preset) -> Origin {
        Origin { current, is_flat: current.is_none(), gone: None, selected: loudest_band(&preset), last_kind: active_kinds(&preset), preset }
    }
}

/// The state of a running A/B comparison.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ab {
    /// Which slot plays: 0 is A, 1 is B.
    pub slot: usize,
    /// Whether the engine trims B to play as loud as A.
    pub match_on: bool,
    /// The trim in dB the engine adds now.
    pub trim_db: f32,
}

pub struct State {
    dir: PathBuf,
    settings: Settings,
    settings_error: Option<String>,
    entries: Vec<Entry>,
    library_errors: Vec<String>,
    /// Which presets lost their unsaved edits since the user last had the folder read.
    dropped: Vec<String>,
    current: Option<usize>,
    /// The built-in flat response is open, not a new preset or one whose file is gone.
    is_flat: bool,
    /// What the open preset's file held before it went.
    gone: Option<Preset>,
    preset: Preset,
    /// How often another preset was opened.
    opened: u64,
    drafts: BTreeMap<Key, Preset>,
    origin: Option<Origin>,
    selected: usize,
    last_kind: [BandKind; BANDS],
    bypass: bool,
    output: String,
    /// Volume-matched A/B comparison: two working copies of the open preset, one up at a time.
    ab_active: bool,
    /// Which comparison slot the engine plays: 0 is A, 1 is B.
    ab_slot: usize,
    ab_presets: [Preset; 2],
    /// Whether the engine trims B so both slots play equally loud.
    ab_match: bool,
}

impl State {
    /// Loads settings and presets from `dir`; whatever could not be read is in `errors`.
    pub fn open(dir: PathBuf) -> State {
        let (mut settings, settings_error) = match Settings::load(&dir.join("settings.json")) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let library = library_in(&dir.join("presets")).unwrap_or_else(|error| {
            let mut entries = autoeq_entries();
            entries.extend(listening_entries());
            Library { entries, errors: vec![error] }
        });
        settings.installed.retain(|name| {
            library.entries.iter().any(|e| e.group.is_installable() && e.preset.name == *name)
        });
        let preset = flat("Flat");
        let output = settings.output.clone();
        State {
            dir,
            settings,
            settings_error,
            entries: library.entries,
            library_errors: library.errors,
            dropped: Vec::new(),
            current: None,
            is_flat: true,
            gone: None,
            selected: loudest_band(&preset),
            last_kind: active_kinds(&preset),
            ab_active: false,
            ab_slot: 0,
            ab_match: true,
            ab_presets: [preset.clone(), preset.clone()],
            preset,
            opened: 0,
            drafts: BTreeMap::new(),
            origin: None,
            bypass: false,
            output,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn current(&self) -> Option<usize> {
        self.current
    }

    /// The working copy the engine plays, with its unsaved edits.
    pub fn preset(&self) -> &Preset {
        &self.preset
    }

    /// What opening this preset gives: with its unsaved edits.
    pub fn as_opened(&self, i: usize) -> &Preset {
        if self.current == Some(i) {
            return &self.preset;
        }
        self.drafts.get(&self.key(i)).unwrap_or(&self.entries[i].preset)
    }

    /// Changes whenever another preset is opened, a saved copy too, and stays while this one is edited, saved or reverted.
    pub fn opened(&self) -> u64 {
        self.opened
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn bypass(&self) -> bool {
        self.bypass
    }

    pub fn output(&self) -> &str {
        &self.output
    }

    pub fn is_creating(&self) -> bool {
        self.origin.is_some()
    }

    /// Whether an A/B comparison is on, and its state when it is.
    pub fn ab(&self) -> Option<Ab> {
        self.ab_active.then(|| Ab {
            slot: self.ab_slot,
            match_on: self.ab_match,
            trim_db: self.ab_trim_db(),
        })
    }

    /// The preamp trim the engine adds so slot B plays as loud as A.
    fn ab_trim_db(&self) -> f32 {
        if !self.ab_active || !self.ab_match || self.ab_slot != 1 {
            return 0.0;
        }
        let loud_a = loudness_db(&self.ab_presets[0], SAMPLE_RATE as f32);
        let loud_b = loudness_db(&self.preset, SAMPLE_RATE as f32);
        if loud_a.is_finite() && loud_b.is_finite() {
            (loud_a - loud_b).clamp(-24.0, 24.0)
        } else {
            0.0
        }
    }

    /// The preset the engine plays: the open one, with the A/B match trim folded into its preamp.
    pub fn engine_preset(&self) -> Preset {
        let mut preset = self.preset.clone();
        preset.preamp = (preset.preamp + self.ab_trim_db()).clamp(GAIN_RANGE.0, GAIN_RANGE.1);
        preset
    }

    /// Starts the comparison with both slots holding the open preset, edits included.
    pub fn start_ab(&mut self) {
        self.ab_presets = [self.preset.clone(), self.preset.clone()];
        self.ab_slot = 0;
        self.ab_active = true;
    }

    /// Ends the comparison; the slot on now stays open.
    pub fn stop_ab(&mut self) {
        if self.ab_active {
            self.ab_presets[self.ab_slot] = self.preset.clone();
            self.ab_active = false;
        }
    }

    /// Toggles between the two slots, starting the comparison with the other slot first if it is off.
    pub fn toggle_ab(&mut self) {
        if self.ab_active {
            self.set_ab_slot(1 - self.ab_slot);
        } else {
            self.start_ab();
        }
    }

    /// Puts `slot` up, keeping each slot's edits; starting the comparison if it is off.
    pub fn set_ab_slot(&mut self, slot: usize) {
        let slot = slot.min(1);
        if !self.ab_active {
            self.start_ab();
            if slot == self.ab_slot {
                return;
            }
        }
        if slot != self.ab_slot {
            self.ab_presets[self.ab_slot] = self.preset.clone();
            self.ab_slot = slot;
            self.swap_working(self.ab_presets[slot].clone());
        }
    }

    /// Sets whether the engine matches the loudness of the two slots.
    pub fn set_ab_match(&mut self, on: bool) {
        self.ab_match = on;
    }

    /// Replaces the open preset's values, keeping its identity, drafts and `opened` as they are.
    fn swap_working(&mut self, preset: Preset) {
        self.preset = preset;
        self.selected = loudest_band(&self.preset);
        self.last_kind = active_kinds(&self.preset);
    }

    /// Settings and preset files that could not be read, and unsaved edits that were lost.
    pub fn errors(&self) -> impl Iterator<Item = &str> {
        self.settings_error.iter().chain(&self.library_errors).chain(&self.dropped).map(String::as_str)
    }

    /// Saves changed settings, then applies them; a file that failed to load is never overwritten.
    pub fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) -> Result<(), String> {
        let mut next = self.settings.clone();
        change(&mut next);
        if next == self.settings {
            return Ok(());
        }
        if let Some(error) = &self.settings_error {
            return Err(error.clone());
        }
        next.save(&self.dir.join("settings.json"))?;
        self.settings = next;
        Ok(())
    }

    fn key(&self, i: usize) -> Key {
        Key::of(&self.entries[i])
    }

    fn position(&self, key: &Key) -> Option<usize> {
        self.entries.iter().position(|e| Key::of(e) == *key)
    }

    fn bundled(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.group.is_installable() && e.preset.name.eq_ignore_ascii_case(name.trim()))
    }

    fn open_preset(&mut self, current: Option<usize>, preset: Preset) {
        self.opened += 1;
        self.set_preset(current, preset);
    }

    fn open_flat(&mut self) {
        self.open_preset(None, flat("Flat"));
        self.is_flat = true;
    }

    /// Replaces the open preset's values.
    fn set_preset(&mut self, current: Option<usize>, preset: Preset) {
        self.current = current;
        self.is_flat = false;
        self.gone = None;
        self.preset = preset;
        self.selected = loudest_band(&self.preset);
        self.last_kind = active_kinds(&self.preset);
        self.guard_preamp();
    }

    /// While the preamp guard is on, its own trim does not count as an edit.
    fn differs(&self, saved: &Preset, working: &Preset) -> bool {
        saved.bands != working.bands
            || (!self.settings.auto_preamp && (saved.preamp - working.preamp).abs() > 0.001)
    }

    fn stash_draft(&mut self) {
        let Some(i) = self.current else { return };
        let key = self.key(i);
        if self.is_modified(i) {
            self.drafts.insert(key, self.preset.clone());
        } else {
            self.drafts.remove(&key);
        }
    }

    fn lose(&mut self, name: &str) {
        self.dropped.push(format!("Discarded unsaved edits for {name} because its preset file is missing or was replaced."));
    }

    /// Keeps the edits of what is left for another preset, or says that they go because their file is gone and `saved` lacks them.
    fn leave(&mut self, saved: Option<&Preset>) {
        let (gone, preset) = match self.origin.take() {
            // The new preset is given up; what was open before it goes too.
            Some(o) => (o.gone, o.preset),
            None => {
                self.stash_draft();
                (self.gone.take(), self.preset.clone())
            }
        };
        let edited = |from: &Preset| self.differs(from, &preset);
        if gone.as_ref().is_some_and(edited) && saved.is_none_or(edited) {
            self.lose(&preset.name);
        }
    }

    pub fn is_modified(&self, i: usize) -> bool {
        if self.current == Some(i) {
            self.differs(&self.entries[i].preset, &self.preset)
        } else {
            self.entries.get(i).is_some_and(|_| self.drafts.contains_key(&self.key(i)))
        }
    }

    /// The processing chain currently active in settings.
    pub fn chain(&self) -> ProcessingChain {
        ProcessingChain { spatial: self.settings.spatial, dynamics: self.settings.dynamics.clone(), bass: self.settings.bass.clone(), output: self.settings.output_stage.clone() }
    }

    /// Remembers the current chain for an output and restores one stored for another output.
    pub fn remember_device_chain(&mut self, output: &str) {
        if output.is_empty() {
            return;
        }
        let chain = self.chain();
        if self.settings.device_chains.get(output) == Some(&chain) {
            return;
        }
        let key = output.to_string();
        let _ = self.change_settings(move |settings| {
            settings.device_chains.insert(key, chain);
        });
    }

    pub fn restore_device_chain(&mut self, output: &str) {
        if self.settings.chain_lock || output.is_empty() {
            return;
        }
        let chain = self.settings.device_chains.get(output).cloned();
        self.adopt_chain(&chain);
    }

    /// Loads a preset's stored chain unless chain lock keeps the current global chain.
    fn adopt_chain(&mut self, chain: &Option<ProcessingChain>) {
        if self.settings.chain_lock {
            return;
        }
        let Some(chain) = chain else { return };
        let mut next = chain.clone();
        next.sanitize();
        if next.spatial == self.settings.spatial && next.dynamics == self.settings.dynamics && next.bass == self.settings.bass && next.output == self.settings.output_stage {
            return;
        }
        let _ = self.change_settings(move |settings| {
            settings.spatial = next.spatial;
            settings.dynamics = next.dynamics;
            settings.bass = next.bass;
            settings.output_stage = next.output;
        });
    }

    /// Opens a preset with its unsaved edits, keeping those of the one being left.
    pub fn select(&mut self, i: usize) {
        if i >= self.entries.len() {
            return;
        }
        self.ab_active = false;
        self.leave(None);
        let draft = self.drafts.remove(&self.key(i));
        let preset = draft.unwrap_or_else(|| self.entries[i].preset.clone());
        let chain = preset.chain.clone();
        self.open_preset(Some(i), preset);
        self.adopt_chain(&chain);
    }

    /// Drops one preset's unsaved edits.
    pub fn revert(&mut self, i: usize) {
        if i >= self.entries.len() {
            return;
        }
        self.drafts.remove(&self.key(i));
        let saved = &self.entries[i].preset;
        if let Some(o) = self.origin.as_mut().filter(|o| o.current == Some(i)) {
            *o = Origin::new(Some(i), saved.clone());
        }
        let chain = saved.chain.clone();
        if self.current == Some(i) {
            self.set_preset(Some(i), saved.clone());
            self.adopt_chain(&chain);
        }
    }

    /// Reads the preset folder again for the user, who has seen by now which edits were lost before.
    pub fn rescan(&mut self) -> Result<(), String> {
        self.dropped.clear();
        self.reread()
    }

    /// Reads the preset folder again, keeping the open preset; an unreadable folder changes nothing but `errors`.
    pub fn reread(&mut self) -> Result<(), String> {
        match library_in(&self.dir.join("presets")) {
            Ok(library) => {
                self.library_errors = library.errors;
                self.relist(library.entries);
                Ok(())
            }
            Err(error) => {
                self.library_errors = vec![error.clone()];
                Err(error)
            }
        }
    }

    /// Replaces the listed presets and notes which left with unsaved edits; the open one stays as it is.
    fn relist(&mut self, entries: Vec<Entry>) {
        let current = self.current.map(|i| self.key(i));
        let origin = self.origin.as_ref().and_then(|o| o.current).map(|i| self.key(i));
        let before = std::mem::replace(&mut self.entries, entries);
        let at = current.and_then(|key| self.position(&key));
        if let (Some(i), None) = (self.current, at) {
            self.gone = Some(before[i].preset.clone());
        }
        self.current = at;
        let at = origin.as_ref().and_then(|key| self.position(key));
        if let Some(o) = &mut self.origin {
            if let (Some(i), None) = (o.current, at) {
                o.gone = Some(before[i].preset.clone());
            }
            o.current = at;
        }
        let (kept, dropped): (BTreeMap<_, _>, BTreeMap<_, _>) =
            std::mem::take(&mut self.drafts).into_iter().partition(|(key, _)| self.position(key).is_some());
        self.drafts = kept;
        // The new preset still holds the edits of the one before it.
        dropped.iter().filter(|(key, _)| origin.as_ref() != Some(key)).for_each(|(_, preset)| self.lose(&preset.name));
    }

    pub fn is_installed(&self, e: &Entry) -> bool {
        e.group.is_saved_file() || self.settings.installed.contains(&e.preset.name)
    }

    /// Settings without a leaving preset; links stay while another listed preset has its name.
    fn settings_without(&self, i: usize) -> Settings {
        let mut settings = self.settings.clone();
        let leaving = &self.entries[i];
        let namesake = self.entries.iter().enumerate().any(|(j, e)| j != i && self.is_installed(e) && e.preset.name == leaving.preset.name);
        settings.autoload.retain(|_, linked| namesake || self.named(linked) != Some(Linked::Entry(i)));
        if leaving.group.is_installable() {
            settings.installed.remove(&leaving.preset.name);
        }
        settings
    }

    /// Closes a preset that left the library and drops its edits.
    fn close(&mut self, i: usize) {
        self.drafts.remove(&self.key(i));
        if self.current == Some(i) {
            self.open_flat();
        }
        if let Some(o) = self.origin.as_mut().filter(|o| o.current == Some(i)) {
            *o = Origin::new(None, flat("Flat"));
        }
    }

    /// Adds a bundled AutoEQ or Listening preset to the user's list, or takes it out.
    pub fn set_installed(&mut self, name: &str, on: bool) -> Result<(), String> {
        let i = self.bundled(name).ok_or_else(|| format!("no bundled preset matching \"{name}\""))?;
        let name = self.entries[i].preset.name.clone();
        if self.settings.installed.contains(&name) == on {
            return Ok(());
        }
        if on {
            return self.change_settings(|s| { s.installed.insert(name); });
        }
        let without = self.settings_without(i);
        self.change_settings(|s| *s = without)?;
        self.close(i);
        Ok(())
    }

    fn is_used(&self, i: usize) -> bool {
        self.current == Some(i) || self.settings.autoload.values().any(|linked| self.named(linked) == Some(Linked::Entry(i)))
    }

    fn passes(&self, i: usize, filter: PresetFilter) -> bool {
        let e = &self.entries[i];
        self.is_installed(e)
            && match filter {
                PresetFilter::All => true,
                PresetFilter::InUse => self.is_used(i),
                PresetFilter::Mine => e.group == Group::Saved,
                PresetFilter::Community => e.group == Group::Community,
                PresetFilter::AutoEq => e.group == Group::AutoEq,
                PresetFilter::Listening => e.group == Group::Listening,
            }
    }

    pub fn filter_count(&self, filter: PresetFilter) -> usize {
        (0..self.entries.len()).filter(|&i| self.passes(i, filter)).count()
    }

    /// Indices of one group's installed presets that match `query` and the filter, in the chosen order.
    pub fn listed(&self, group: Group, query: &str) -> Vec<usize> {
        let query = query.trim().to_lowercase();
        let name = |i: usize| self.entries[i].preset.name.to_lowercase();
        let mut hits: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].group == group && self.passes(i, self.settings.preset_filter))
            .filter(|&i| name(i).contains(&query) || group.title().to_lowercase().contains(&query))
            .collect();
        match self.settings.preset_sort {
            PresetSort::Library => {}
            PresetSort::Name => hits.sort_by_key(|&i| name(i)),
            PresetSort::Preamp => hits.sort_by(|&a, &b| {
                let preamp = |i: usize| self.entries[i].preset.preamp;
                preamp(a).total_cmp(&preamp(b)).then_with(|| name(a).cmp(&name(b)))
            }),
        }
        hits
    }

    pub fn select_band(&mut self, i: usize) {
        if i < self.preset.bands.len() {
            self.selected = i;
        }
    }

    /// Changes one band and clamps it to the supported ranges.
    pub fn edit_band(&mut self, i: usize, edit: impl FnOnce(&mut Band)) {
        let Some(band) = self.preset.bands.get_mut(i) else { return };
        edit(band);
        clamp_band(band, 1000.0);
        if band.kind != BandKind::Off {
            self.last_kind[i] = band.kind;
        }
        self.guard_preamp();
    }

    /// Turns a band off, or back on with the filter type it had.
    pub fn set_band_on(&mut self, i: usize, on: bool) {
        let Some(kind) = self.last_kind.get(i).copied() else { return };
        self.edit_band(i, |b| match (on, b.kind) {
            (true, BandKind::Off) => b.kind = kind,
            (false, _) => b.kind = BandKind::Off,
            _ => {}
        });
    }

    pub fn set_bypass(&mut self, on: bool) {
        self.bypass = on;
    }

    /// Sets the preamp by hand, which turns the guard off.
    pub fn set_preamp(&mut self, db: f32) -> Result<(), String> {
        self.change_settings(|s| s.auto_preamp = false)?;
        self.preset.preamp = finite(db, 0.0).clamp(GAIN_RANGE.0, GAIN_RANGE.1);
        Ok(())
    }

    pub fn set_auto_preamp(&mut self, on: bool) -> Result<(), String> {
        self.change_settings(|s| s.auto_preamp = on)?;
        self.guard_preamp();
        Ok(())
    }

    /// The preamp that puts the loudest point of the response at 0 dB; cuts alone need none.
    pub fn guarded_preamp(&self) -> f32 {
        let freqs: Vec<f32> = (0..=200).map(|i| 20.0 * 1000f32.powf(i as f32 / 200.0)).collect();
        let unity = Preset { preamp: 0.0, ..self.preset.clone() };
        let peak = response(&unity, &freqs, SAMPLE_RATE as f32).into_iter().fold(0.0, f32::max);
        (-peak * 10.0).round().max(GAIN_RANGE.0 * 10.0) / 10.0
    }

    fn guard_preamp(&mut self) {
        if self.settings.auto_preamp {
            self.preset.preamp = self.guarded_preamp();
        }
    }

    /// Starts a new preset from a flat response.
    pub fn start_new(&mut self) {
        if self.origin.is_none() {
            self.stash_draft();
            self.origin = Some(Origin {
                current: self.current,
                is_flat: self.is_flat,
                gone: self.gone.clone(),
                preset: self.preset.clone(),
                selected: self.selected,
                last_kind: self.last_kind,
            });
        }
        self.open_preset(None, flat("Flat"));
    }

    /// Starts a new preset from the one that was open.
    pub fn start_copy(&mut self) {
        self.start_new();
        if let Some(preset) = self.origin.as_ref().map(|o| o.preset.clone()) {
            self.open_preset(None, preset);
        }
    }

    /// Starts a new preset from the text of the file called `file`.
    pub fn start_import(&mut self, file: &str, text: &str) -> Result<(), String> {
        let preset = parse_import(Path::new(file), text).map_err(|e| format!("Could not import {file}: {e}"))?;
        let chain = preset.chain.clone();
        self.start_new();
        self.open_preset(None, preset);
        self.adopt_chain(&chain);
        Ok(())
    }

    /// Writes the open preset with its edits to `path`, as EasyEffects reads it.
    pub fn export(&self, path: &Path) -> Result<(), String> {
        write_atomic(path, &to_easyeffects(&self.preset))
            .map_err(|cause| format!("Could not export preset to {}: {cause}.", path.display()))
    }

    /// Saves the Community preset `id` in the preset folder as a Community download, without opening it.
    pub fn add_community(&mut self, id: &str, preset: &Preset) -> Result<(), String> {
        let failed = |e: String| format!("Could not save preset: {e}");
        check_catalog_id(id)?;
        self.reread()?;
        if self.entries.iter().any(|e| e.catalog_id.as_deref() == Some(id)) {
            return Ok(());
        }
        let preset = normalize(preset.clone());
        let existing = self.entries.iter().find(|e| {
            e.group.is_saved_file() && e.preset.name.eq_ignore_ascii_case(&preset.name)
        });
        let path = match existing.map(|e| (e.group, e.path.clone())) {
            Some((Group::Saved, _)) => {
                return Err(format!(
                    "A My preset is already named \"{}\". Choose another name or remove it before installing this Community preset.",
                    preset.name
                ));
            }
            Some((_, path)) => path,
            None => None,
        };
        let path = match path {
            Some(path) => path,
            None => free_file(&self.dir.join("presets"), &preset.name).map_err(failed)?,
        };
        write_preset(&path, &preset, Some(id), Some(SOURCE_COMMUNITY)).map_err(failed)?;
        self.list(Entry { group: Group::Community, preset, path: Some(path), catalog_id: Some(id.into()) });
        // `errors` keeps why the folder could not be read.
        let _ = self.reread();
        Ok(())
    }

    /// Drops the new preset and returns to what was open before it.
    pub fn cancel_new(&mut self) {
        let Some(origin) = self.origin.take() else { return };
        self.opened += 1;
        self.current = origin.current;
        if let Some(i) = self.current {
            self.drafts.remove(&self.key(i));
        }
        self.is_flat = origin.is_flat;
        self.gone = origin.gone;
        self.preset = origin.preset;
        self.selected = origin.selected;
        self.last_kind = origin.last_kind;
        self.guard_preamp();
    }

    /// Saves the working copy as `name` in My presets and opens it.
    pub fn save_as(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give your preset a name first.".into());
        }
        if let Some(taken) = self
            .entries
            .iter()
            .find(|e| e.group != Group::Saved && e.preset.name.eq_ignore_ascii_case(name))
        {
            return Err(format!(
                "The {} preset \"{}\" already uses that name. Choose another name.",
                taken.group.title(),
                taken.preset.name
            ));
        }
        let preset = normalize(Preset { name: name.into(), chain: Some(self.chain()), ..self.preset.clone() });
        let path = save_preset_in(&self.dir.join("presets"), &preset).map_err(|e| format!("Could not save preset: {e}"))?;
        self.open_saved(Entry { group: Group::Saved, preset, path: Some(path), catalog_id: None })
    }

    /// Writes the open saved preset's edits to its file.
    pub fn save_changes(&mut self) -> Result<(), String> {
        let gone = format!("Preset {} is no longer available.", self.preset.name);
        let failed = |e: String| format!("Could not save changes: {e}");
        let Some(entry) = self.current.map(|i| &self.entries[i]) else { return Err(gone) };
        if entry.group != Group::Saved {
            return Err(format!(
                "{} presets are read-only; use Save copy to make one you can edit.",
                entry.group.title()
            ));
        }
        let Some(path) = entry.path.clone() else { return Err(gone) };
        let is_there = match read_saved(&path) {
            Ok(Ok((preset, id, group))) => preset.name == entry.preset.name && id == entry.catalog_id && group == entry.group,
            // What cannot be understood is mended by saving.
            Ok(Err(_)) => true,
            Err(e) if e.kind() == ErrorKind::NotFound => false,
            Err(e) => return Err(failed(format!("read {}: {e}", path.display()))),
        };
        if !is_there {
            self.reread().map_err(failed)?;
            return Err(gone);
        }
        let preset = normalize(Preset { name: entry.preset.name.clone(), chain: Some(self.chain()), ..self.preset.clone() });
        write_preset(&path, &preset, entry.catalog_id.as_deref(), None).map_err(failed)?;
        let saved = Entry { preset, ..entry.clone() };
        self.open_saved(saved)
    }

    /// Lists a preset just written where the folder has its file, as links open the first of a name.
    fn list(&mut self, saved: Entry) {
        let mut listed = self.entries.clone();
        let order = |e: &Entry| (e.group, e.path.clone());
        let key = order(&saved);
        match listed.iter().position(|e| order(e) >= key) {
            Some(i) if listed[i].path == saved.path => listed[i] = saved,
            Some(i) => listed.insert(i, saved),
            None => listed.push(saved),
        }
        self.relist(listed);
    }

    /// Opens the preset just written to its file, which need not be readable again for that.
    fn open_saved(&mut self, saved: Entry) -> Result<(), String> {
        let path = saved.path.clone().ok_or("a saved preset has a file")?;
        let key = Key::of(&saved);
        let another = self.current.map(|i| self.key(i)).as_ref() != Some(&key);
        // Saving under a preset's name replaces it, and with it its edits.
        let replaced = |key: &Key| matches!(key, Key::Saved { path: file, name, .. } if *file == path && name.eq_ignore_ascii_case(&saved.preset.name));
        let left = self.origin.as_ref().map_or(self.current, |o| o.current);
        let overwritten = left.is_some_and(|i| replaced(&self.key(i)));
        let (replaced, kept): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(&mut self.drafts).into_iter().partition(|(key, _)| replaced(key));
        self.drafts = kept;
        // `errors` keeps why the folder could not be read.
        if self.reread().is_err() {
            self.list(saved);
        }
        let Some(i) = self.position(&key) else {
            self.drafts.extend(replaced);
            self.relist(self.entries.clone());
            return Err("Saved preset was not found after rescanning.".into());
        };
        if another {
            if overwritten {
                (self.origin, self.gone) = (None, None);
            }
            let saved = self.entries[i].preset.clone();
            self.leave(Some(&saved));
        }
        self.opened += u64::from(another);
        self.set_preset(Some(i), self.entries[i].preset.clone());
        Ok(())
    }

    /// Deletes a My preset's file; bundled and Community presets stay.
    pub fn delete(&mut self, i: usize) -> Result<(), String> {
        let Some(entry) = self.entries.get(i) else { return Ok(()) };
        if entry.group.is_installable() {
            return Ok(());
        }
        if entry.group != Group::Saved {
            return Err(format!(
                "{} preset \"{}\" is read-only; remove it from the preset library instead.",
                entry.group.title(),
                entry.preset.name
            ));
        }
        self.remove_file_entry(i, "delete")
    }

    /// Removes a Community download's file from the preset folder.
    pub fn remove_community(&mut self, i: usize) -> Result<(), String> {
        let Some(entry) = self.entries.get(i) else { return Ok(()) };
        if entry.group != Group::Community {
            return Err(format!(
                "{} preset \"{}\" is not a Community download.",
                entry.group.title(),
                entry.preset.name
            ));
        }
        self.remove_file_entry(i, "remove")
    }

    fn remove_file_entry(&mut self, i: usize, action: &str) -> Result<(), String> {
        let Some(path) = self.entries.get(i).and_then(|e| e.path.clone()) else { return Ok(()) };
        let name = self.entries[i].preset.name.clone();
        let failed = |e: String| format!("Could not {action} \"{name}\": {e}");
        let without = self.settings_without(i);
        if let Some(error) = self.settings_error.as_ref().filter(|_| without != self.settings) {
            return Err(failed(error.clone()));
        }
        remove_preset(&path).map_err(failed)?;
        let unlinked = self.change_settings(|s| *s = without);
        self.close(i);
        let mut left = self.entries.clone();
        left.remove(i);
        self.relist(left);
        // `errors` keeps why the folder could not be read.
        let _ = self.reread();
        let done = if action == "delete" { "Deleted" } else { "Removed" };
        unlinked.map_err(|cause| format!("{done} preset {name}, but could not clear output links. {cause}"))
    }

    /// Links an output to the preset it loads, or unlinks it when the name is missing or blank.
    pub fn set_autoload(&mut self, output: &str, preset: Option<&str>) -> Result<(), String> {
        if output.is_empty() {
            return Ok(());
        }
        self.change_settings(|s| match preset.map(str::trim).filter(|name| !name.is_empty()) {
            Some(name) => { s.autoload.insert(output.into(), name.into()); }
            None => { s.autoload.remove(output); }
        })
    }

    pub fn clear_autoload(&mut self) -> Result<(), String> {
        self.change_settings(|s| s.autoload.clear())
    }

    /// Records the output in use without opening its preset.
    pub fn note_output(&mut self, output: &str) {
        self.output = output.into();
    }

    /// Saves the output in use so the next launch starts on it again.
    pub fn remember_output(&mut self, output: &str) -> Result<(), String> {
        self.output = output.into();
        self.change_settings(|settings| settings.output = output.into())
    }

    /// Records the output in use and opens the preset linked to it.
    pub fn set_output(&mut self, output: &str) -> Result<(), String> {
        self.note_output(output);
        match self.linked(output)? {
            Some(Linked::Entry(i)) => self.select(i),
            Some(Linked::Flat) => {
                self.leave(None);
                self.open_flat();
            }
            None => {}
        }
        Ok(())
    }

    fn linked(&self, output: &str) -> Result<Option<Linked>, String> {
        let Some(name) = self.settings.autoload.get(output) else { return Ok(None) };
        self.named(name).map(Some).ok_or_else(|| format!("Could not find preset {name} for {output}."))
    }

    /// What a link by this name opens, preferring the same letter case.
    fn named(&self, name: &str) -> Option<Linked> {
        let find = |same: fn(&str, &str) -> bool| self.entries.iter().position(|e| self.is_installed(e) && same(&e.preset.name, name));
        let entry = find(|a, b| a == b).or_else(|| find(str::eq_ignore_ascii_case));
        entry.map(Linked::Entry).or_else(|| name.eq_ignore_ascii_case("Flat").then_some(Linked::Flat))
    }

    /// What would open the open preset again; one that was never saved, or whose file is gone, has nothing.
    fn open_target(&self) -> Option<Linked> {
        let untouched = || self.is_flat && !self.differs(&flat("Flat"), &self.preset);
        self.current.map(Linked::Entry).or_else(|| untouched().then_some(Linked::Flat))
    }

    /// Whether this output opens the preset that is open now.
    pub fn is_linked(&self, output: &str) -> bool {
        self.linked(output).is_ok_and(|linked| linked.is_some() && linked == self.open_target())
    }

    /// Links an output to the open preset.
    pub fn link_open(&mut self, output: &str) -> Result<(), String> {
        // The files may have changed since they were read.
        self.reread()?;
        let target = self.open_target().ok_or_else(|| {
            if self.is_flat || self.is_creating() {
                "Save this preset before linking it to an output.".to_string()
            } else {
                format!("Preset {} is no longer available.", self.preset.name)
            }
        })?;
        let name = match target {
            Linked::Entry(i) => self.entries[i].preset.name.clone(),
            Linked::Flat => "Flat".into(),
        };
        if self.named(&name) != Some(target) {
            return Err(format!("Could not link {name}: another preset with this name comes first. Save a copy with a new name."));
        }
        self.set_autoload(output, Some(&name))
    }

    /// Why the preset linked to this output cannot open, if it cannot.
    pub fn link_error(&self, output: &str) -> Option<String> {
        self.linked(output).err()
    }
}

/// The active band with the largest gain, or the one nearest 1 kHz when all are flat.
fn loudest_band(preset: &Preset) -> usize {
    let bands = || preset.bands.iter().enumerate();
    let loudest = bands()
        .filter(|(_, b)| b.kind != BandKind::Off && b.gain.abs() >= 0.05)
        .max_by(|(_, a), (_, b)| a.gain.abs().total_cmp(&b.gain.abs()));
    let middle = || bands().min_by(|(_, a), (_, b)| (a.freq - 1000.0).abs().total_cmp(&(b.freq - 1000.0).abs()));
    loudest.or_else(middle).map_or(0, |(i, _)| i)
}

fn active_kinds(preset: &Preset) -> [BandKind; BANDS] {
    std::array::from_fn(|i| match preset.bands.get(i).map(|b| b.kind) {
        None | Some(BandKind::Off) => BandKind::Peaking,
        Some(kind) => kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_preset_whose_file_was_replaced_at_once_can_still_be_cancelled() {
        let dir = std::env::temp_dir().join(format!("refect-state-{}-replaced", std::process::id()));
        let mut s = State::open(dir.clone());
        s.save_as("Desk").unwrap();
        s.edit_band(0, |b| b.gain = 3.0);
        s.start_new();
        let preset = Preset { name: "Mine".into(), ..s.preset.clone() };
        let path = save_preset_in(&dir.join("presets"), &Preset { name: "Other".into(), ..preset.clone() }).unwrap();
        let opened = s.opened;
        let saved = Entry { group: Group::Saved, preset, path: Some(path), catalog_id: None };
        assert_eq!(s.open_saved(saved).unwrap_err(), "Saved preset was not found after rescanning.");
        assert!(s.is_creating() && s.opened == opened);
        s.cancel_new();
        assert_eq!((s.entries[s.current.unwrap()].preset.name.as_str(), s.preset.bands[0].gain), ("Desk", 3.0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn saving_in_a_folder_that_cannot_be_listed_keeps_the_order_links_depend_on() {
        let dir = std::env::temp_dir().join(format!("refect-state-{}-order", std::process::id()));
        let folder = dir.join("presets");
        let mut s = State::open(dir.clone());
        s.save_as("Desk").unwrap();
        std::fs::copy(folder.join("desk.json"), folder.join("twin.json")).unwrap();
        s.reread().unwrap();
        s.set_autoload("speaker", Some("Desk")).unwrap();
        // A file in place of the folder cannot be listed.
        std::fs::remove_dir_all(&folder).unwrap();
        std::fs::write(&folder, "").unwrap();
        let saved = s.entries[s.current.unwrap()].clone();
        for file in ["desk.json", "early.json"] {
            let entry = Entry { path: Some(folder.join(file)), ..saved.clone() };
            s.open_saved(entry).unwrap();
            assert!(s.errors().any(|e| e.starts_with("Could not read presets folder ")));
        }
        let files: Vec<_> = s.entries.iter().filter_map(Entry::file).collect();
        assert_eq!(files, ["desk.json", "early.json", "twin.json"]);
        s.select(0);
        s.set_output("speaker").unwrap();
        assert_eq!(s.entries[s.current.unwrap()].file(), Some("desk.json"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_preset_put_back_right_after_it_was_replaced_keeps_its_edits() {
        for creating in [true, false] {
            let dir = std::env::temp_dir().join(format!("refect-state-{}-back-{creating}", std::process::id()));
            let mut s = State::open(dir.clone());
            s.save_as("Desk").unwrap();
            let path = s.entries[s.current.unwrap()].path.clone();
            s.edit_band(0, |b| b.gain = 3.0);
            if !creating { s.select(0) }
            s.start_new();
            // The file still holds `Desk`, as if someone had restored it.
            let preset = Preset { name: "desk".into(), ..s.preset.clone() };
            s.open_saved(Entry { group: Group::Saved, preset, path, catalog_id: None }).unwrap_err();
            s.cancel_new();
            let desk = s.entries.iter().position(|e| e.preset.name == "Desk").unwrap();
            assert_eq!((s.current == Some(desk), s.is_modified(desk), s.errors().count()), (creating, true, 0));
            std::fs::remove_dir_all(&dir).unwrap();
        }
    }
}
