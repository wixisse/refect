//! Suggestions for the current output: matching device profiles and nearby local taste.

use crate::catalog;
use crate::session::{Session, output_category};
use refect_core::paths;
use refect_core::presets::{Entry, Group};
use refect_core::suggest as core_suggest;
use refect_dsp::{BandKind, Preset};
use serde_json::{Value, json};
use std::collections::HashSet;

const HEADPHONE_THRESHOLD: f64 = 0.78;
const OTHER_THRESHOLD: f64 = 0.88;
const MAX_ITEMS: usize = 4;

#[derive(Clone, Debug)]
struct Item {
    id: String,
    kind: &'static str,
    name: String,
    creator: String,
    details: String,
    group_key: String,
    installed: bool,
    file: Option<String>,
    catalog_id: Option<String>,
    setting: Option<&'static str>,
    product: String,
    score: f64,
    local: bool,
}

impl Item {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "name": self.name,
            "creator": self.creator,
            "details": self.details,
            "group_key": self.group_key,
            "installed": self.installed,
            "file": self.file,
            "catalog_id": self.catalog_id,
            "setting": self.setting,
            "score": self.score,
        })
    }
}

fn preset_id(entry: &Entry) -> String {
    let key = entry.catalog_id.clone().or_else(|| entry.file().map(str::to_string)).unwrap_or_else(|| entry.preset.name.clone());
    format!("preset:{}:{}", entry.group.key(), key)
}

fn is_flat(preset: &Preset) -> bool {
    preset.bands.iter().all(|band| band.gain.abs() < 0.01 || band.kind == BandKind::Off)
}

fn local_item(entry: &Entry, installed: bool, kind: &'static str, score: f64) -> Item {
    Item {
        id: preset_id(entry),
        kind,
        name: entry.preset.name.clone(),
        creator: String::new(),
        details: String::new(),
        group_key: entry.group.key().to_string(),
        installed,
        file: entry.file().map(str::to_string),
        catalog_id: entry.catalog_id.clone(),
        setting: None,
        product: core_suggest::product_key(&entry.preset.name),
        score,
        local: true,
    }
}

/// Builds the suggestion list for the current output and listening taste.
pub fn suggest(s: &Session) -> Result<Value, String> {
    let output = s.output();
    let device = s.snapshot.outputs.iter().find(|candidate| candidate.name == output);
    let label = device.map(|candidate| candidate.label.clone()).unwrap_or_default();
    let category = device.map(output_category).unwrap_or("unknown");
    let settings = s.state.settings();
    let response = |items: Vec<Item>| {
        json!({
            "enabled": settings.suggestions,
            "output": {"name": output, "label": label, "category": category},
            "items": items.iter().map(Item::json).collect::<Vec<_>>(),
        })
    };
    if output.is_empty() || device.is_none() || !settings.suggestions {
        return Ok(response(Vec::new()));
    }

    let dir = paths::config_dir()?;
    let dismissed = core_suggest::load_dismissed(&dir);
    let device_text = match device {
        Some(device) => format!("{} {}", device.label, device.detail),
        None => label.clone(),
    };
    let entries = s.state.entries();
    let current = s.state.current();
    let current_name = current.map(|i| entries[i].preset.name.as_str());
    let presets_allowed = category != "speaker" && category != "display";
    let mut used_products: HashSet<String> = HashSet::new();
    let mut items: Vec<Item> = Vec::new();

    if presets_allowed {
        let threshold = if category == "headphones" { HEADPHONE_THRESHOLD } else { OTHER_THRESHOLD };
        let mut device_items: Vec<Item> = Vec::new();

        for (i, entry) in entries.iter().enumerate() {
            let score = core_suggest::device_match_score(&device_text, &entry.preset.name);
            if score < threshold {
                continue;
            }
            let product = core_suggest::product_key(&entry.preset.name);
            if current == Some(i) {
                used_products.insert(product);
                continue;
            }
            device_items.push(local_item(entry, s.state.is_installed(entry), "device", score));
        }

        for profile in catalog::profiles_or_cache().iter() {
            let score = core_suggest::device_match_score(&device_text, &profile.name);
            if score < threshold {
                continue;
            }
            let product = core_suggest::product_key(&profile.name);
            if used_products.contains(&product) || current_name.is_some_and(|name| name == profile.name) {
                continue;
            }
            device_items.push(Item {
                id: format!("catalog:{}", profile.id),
                kind: "device",
                name: profile.name.clone(),
                creator: profile.creator.clone(),
                details: profile.details.clone(),
                group_key: "community".into(),
                installed: false,
                file: None,
                catalog_id: Some(profile.id.clone()),
                setting: None,
                product,
                score,
                local: false,
            });
        }

        device_items.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| b.local.cmp(&a.local))
                .then_with(|| a.name.len().cmp(&b.name.len()))
                .then_with(|| a.name.cmp(&b.name))
        });
        for item in device_items {
            if items.len() >= 2 {
                break;
            }
            if dismissed.contains(&item.id) {
                continue;
            }
            if !used_products.insert(item.product.clone()) {
                continue;
            }
            items.push(item);
        }

        if items.len() < MAX_ITEMS {
            let mut signals: Vec<(&Preset, f32)> = Vec::new();
            if s.state.is_creating() {
                let preset = s.state.preset();
                if !is_flat(preset) {
                    signals.push((preset, 1.0));
                }
            } else if let Some(i) = current {
                if s.state.is_modified(i) {
                    let preset = s.state.preset();
                    if !is_flat(preset) {
                        signals.push((preset, 1.0));
                    }
                }
            }
            for (i, entry) in entries.iter().enumerate() {
                if entry.group != Group::Saved {
                    continue;
                }
                if Some(i) == current && s.state.is_modified(i) {
                    continue;
                }
                signals.push((&entry.preset, 1.0));
            }
            if let Some(target) = core_suggest::taste_shape(&signals) {
                let mut ranked: Vec<(f32, bool, usize)> = entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, entry)| {
                        if entry.group == Group::Saved || Some(i) == current {
                            return None;
                        }
                        let distance = core_suggest::shape_distance(&target, &entry.preset);
                        if distance > core_suggest::MAX_TASTE_DISTANCE {
                            return None;
                        }
                        Some((distance, s.state.is_installed(entry), i))
                    })
                    .collect();
                ranked.sort_by(|a, b| {
                    a.0.total_cmp(&b.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| entries[a.2].preset.name.cmp(&entries[b.2].preset.name))
                });
                let mut taste_products: HashSet<String> = HashSet::new();
                let mut added = 0;
                for (distance, installed, i) in ranked {
                    if items.len() >= MAX_ITEMS || added >= 2 {
                        break;
                    }
                    let entry = &entries[i];
                    let product = core_suggest::product_key(&entry.preset.name);
                    if used_products.contains(&product) || !taste_products.insert(product.clone()) {
                        continue;
                    }
                    let score = (1.0 - distance / core_suggest::MAX_TASTE_DISTANCE) as f64;
                    let item = local_item(entry, installed, "taste", score);
                    if dismissed.contains(&item.id) {
                        continue;
                    }
                    items.push(item);
                    added += 1;
                }
            }
        }
    }

    if items.len() < MAX_ITEMS && !settings.auto_preamp {
        let preset = s.state.preset();
        if !is_flat(preset) && core_suggest::peak_db(preset) > 0.05 {
            let item = Item {
                id: "setting:auto-preamp".into(),
                kind: "setting",
                name: String::new(),
                creator: String::new(),
                details: String::new(),
                group_key: String::new(),
                installed: false,
                file: None,
                catalog_id: None,
                setting: Some("auto-preamp"),
                product: String::new(),
                score: 1.0,
                local: false,
            };
            if !dismissed.contains(&item.id) {
                items.push(item);
            }
        }
    }

    Ok(response(items))
}