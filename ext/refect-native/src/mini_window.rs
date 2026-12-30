//! Floating and restoring the compact window under Hyprland, the Linux desktop Refect targets.
//! Other desktops (and a missing `hyprctl`) answer false and the UI uses plain window attributes.

use serde_json::Value;
use std::process::Command;
use std::sync::Mutex;

#[derive(Clone, Debug)]
struct Saved {
    class: String,
    floating: bool,
    at: [i64; 2],
    size: [i64; 2],
}

static SAVED: Mutex<Option<Saved>> = Mutex::new(None);

fn run(args: &[&str]) -> Result<String, String> {
    let out = Command::new("hyprctl").args(args).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn pair(value: Option<&Value>) -> Option<[i64; 2]> {
    let arr = value?.as_array()?;
    if arr.len() < 2 { return None; }
    let x = arr[0].as_f64()?;
    let y = arr[1].as_f64()?;
    if !x.is_finite() || !y.is_finite() { return None; }
    Some([x.round() as i64, y.round() as i64])
}

fn find_window() -> Result<Option<Value>, String> {
    let text = run(&["clients", "-j"])?;
    let list: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let pid = std::process::id() as u64;
    let channel = std::env::var("REFECT_CHANNEL").unwrap_or_default();
    let wanted = if channel == "beta" { "io.github.wixisse.refect.beta" } else { "io.github.wixisse.refect" };
    let matches = |c: &&Value| c.get("class").and_then(Value::as_str).is_some_and(|class| class.starts_with("io.github.wixisse.refect"));
    let mut windows: Vec<&Value> = list.as_array().map(|a| a.iter().filter(matches).collect()).unwrap_or_default();
    if let Some(own) = windows.iter().find(|c| c.get("pid").and_then(Value::as_u64) == Some(pid)) {
        return Ok(Some((*own).clone()));
    }
    if let Some(classed) = windows.iter().find(|c| c.get("class").and_then(Value::as_str) == Some(wanted)) {
        return Ok(Some((*classed).clone()));
    }
    windows.sort_by_key(|c| c.get("class").and_then(Value::as_str).unwrap_or(""));
    Ok(windows.first().map(|c| (*c).clone()))
}

fn clamp_to_monitor(at: [i64; 2], size: [i64; 2]) -> [i64; 2] {
    let Ok(text) = run(&["monitors", "-j"]) else { return at };
    let Ok(list) = serde_json::from_str::<Value>(&text) else { return at };
    let Some(monitors) = list.as_array() else { return at };
    let distance = |x: i64, y: i64, w: i64, h: i64| {
        let dx = if at[0] < x { x - at[0] } else if at[0] >= x + w { at[0] - (x + w - 1) } else { 0 };
        let dy = if at[1] < y { y - at[1] } else if at[1] >= y + h { at[1] - (y + h - 1) } else { 0 };
        dx.saturating_add(dy)
    };
    let mut best: Option<(i64, i64, i64, i64, i64)> = None;
    for m in monitors {
        let (Some(x), Some(y), Some(w), Some(h)) = (
            m.get("x").and_then(Value::as_i64),
            m.get("y").and_then(Value::as_i64),
            m.get("width").and_then(Value::as_i64),
            m.get("height").and_then(Value::as_i64),
        ) else { continue };
        let score = distance(x, y, w, h);
        if best.is_none_or(|(_, _, _, _, best)| score < best) {
            best = Some((x, y, w, h, score));
        }
    }
    let Some((x, y, w, h, _)) = best else { return at };
    let max_x = (x + w - size[0]).max(x);
    let max_y = (y + h - size[1]).max(y);
    [at[0].clamp(x, max_x), at[1].clamp(y, max_y)]
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

fn apply(class: &str, floating: bool, at: [i64; 2], size: [i64; 2]) -> Result<(), String> {
    let class = escape(class);
    if !floating {
        let script = format!("for _, w in ipairs(hl.get_windows()) do if w.class == \"{class}\" then hl.dispatch(hl.dsp.window.float({{ action = \"off\", window = w }})) end end");
        return run(&["eval", &script]).map(|_| ());
    }
    // Floating is a layout change: give Hyprland a moment to apply its remembered floating geometry before resizing and moving.
    let float = format!("for _, w in ipairs(hl.get_windows()) do if w.class == \"{class}\" then hl.dispatch(hl.dsp.window.float({{ action = \"on\", window = w }})) end end");
    run(&["eval", &float])?;
    std::thread::sleep(std::time::Duration::from_millis(50));
    let place = format!(
        "for _, w in ipairs(hl.get_windows()) do if w.class == \"{class}\" then hl.dispatch(hl.dsp.window.resize({{ x = {w}, y = {h}, relative = false, window = w }})) hl.dispatch(hl.dsp.window.move({{ x = {x}, y = {y}, relative = false, window = w }})) end end",
        w = size[0], h = size[1], x = at[0], y = at[1]
    );
    run(&["eval", &place]).map(|_| ())
}

/// Floats the compact window at the old position and remembers the full window to restore.
pub fn mini(on: bool, width: f64, height: f64) -> bool {
    let Ok(Some(win)) = find_window() else { return false };
    let class = win.get("class").and_then(Value::as_str).unwrap_or("io.github.wixisse.refect").to_string();
    if on {
        let Some(at) = pair(win.get("at")) else { return false };
        let Some(size) = pair(win.get("size")) else { return false };
        let floating = win.get("floating").and_then(Value::as_bool).unwrap_or(false);
        let mut saved = SAVED.lock().unwrap_or_else(|e| e.into_inner());
        if saved.is_none() {
            *saved = Some(Saved { class: class.clone(), floating, at, size });
        }
        drop(saved);
        let mini_size = [(width.round() as i64).max(1), (height.round() as i64).max(1)];
        let mini_at = clamp_to_monitor(at, mini_size);
        if apply(&class, true, mini_at, mini_size).is_ok() {
            return true;
        }
        if let Some(rect) = SAVED.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = apply(&rect.class, rect.floating, rect.at, rect.size);
        }
        false
    } else {
        let rect = SAVED.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some(rect) = rect else { return false };
        if apply(&rect.class, rect.floating, rect.at, rect.size).is_ok() {
            true
        } else {
            *SAVED.lock().unwrap_or_else(|e| e.into_inner()) = Some(rect);
            false
        }
    }
}
