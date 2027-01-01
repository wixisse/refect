//! Commands against a session without audio.

use refect_audio::{AppStream, OutputDevice, Snapshot};
use refect_core::appearance::Surroundings;
use refect_core::state::State;
use refect_core::settings::Settings;
use refect_native::commands::{answer, look};
use refect_native::session::Session;
use serde_json::{Value, json};
use std::path::PathBuf;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

fn session(tag: &str) -> (Folder, Session) {
    let dir = std::env::temp_dir().join(format!("refect-session-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let around = Surroundings { system_dark: true, reduced_motion: false };
    let mut session = Session::new(State::open(dir.clone()), dir.join("status.json"), around);
    let output = |name: &str| OutputDevice { name: name.into(), label: format!("{name} label"), detail: String::new(), running: false, form_factor: String::new(), icon: String::new() };
    session.snapshot = Snapshot {
        outputs: ["speaker", "hdmi", "usb"].map(output).into(),
        apps: vec![AppStream { id: 42, name: "Player".into(), detail: String::new(), volume: 1.0, mute: false, sink: "speaker".into() }],
        playback_sink: None,
        default_sink: "speaker".into(),
        route_error: None,
    };
    (Folder(dir), session)
}

fn ask(session: &mut Session, command: Value) -> Value {
    let reply = answer(session, &command);
    assert_eq!(reply["ok"], true, "{command} answered {reply}");
    reply["data"].clone()
}

fn refuse(session: &mut Session, command: Value) -> String {
    let reply = answer(session, &command);
    assert_eq!(reply["ok"], false, "{command} answered {reply}");
    reply["error"].as_str().unwrap().into()
}

fn keys(value: &Value) -> Vec<&str> {
    value.as_object().unwrap().keys().map(String::as_str).collect()
}

#[test]
fn status_keeps_every_field_the_panel_and_scripts_read() {
    let (_folder, mut s) = session("fields");
    ask(&mut s, json!({"cmd": "install", "name": "Sennheiser HD 600"}));
    let status = ask(&mut s, json!({"cmd": "select", "name": "hd 600"}));
    assert_eq!(
        keys(&status),
        [
            "ab", "appearance", "apps", "auto_output", "auto_preamp", "autoload", "bass", "bypass", "chain_lock", "creating", "dynamics", "engine", "error", "library", "linked",
            "look", "noise_control", "output", "output_label", "output_stage", "outputs", "preset", "preset_list", "spatial", "suggestions", "underruns"
        ]
    );
    assert_eq!(keys(&status["preset"]), ["bands", "current", "group", "modified", "name", "opened", "preamp"]);
    assert_eq!(keys(&status["preset"]["bands"][0]), ["freq", "gain", "index", "kind", "kind_key", "on", "q"]);
    assert_eq!(keys(&status["outputs"][0]), ["detail", "index", "label", "name", "running", "selected"]);
    assert_eq!(keys(&status["apps"][0]), ["detail", "id", "mute", "name", "routed", "sink", "volume"]);
    assert_eq!(
        keys(&status["library"][0]),
        ["active", "catalog_id", "chain", "file", "group", "group_key", "index", "modified", "name", "preamp", "revision", "subjective"]
    );
    assert_eq!(status["preset_list"], json!({"filter": "all", "sort": "library", "compact": true, "shown": [0], "counts": [1, 1, 0, 0, 1, 0]}));
    assert_eq!(status["engine"], "disabled");
    assert_eq!((&status["library"][0]["group_key"], &status["library"][0]["subjective"]), (&json!("autoeq"), &json!(false)));
}

#[test]
fn look_settings_change_together_or_not_at_all() {
    let (folder, mut s) = session("look");
    let status = ask(&mut s, json!({"cmd": "settings", "set": {"theme": "light", "theme_pack": "", "accent": "rose", "viz": "line"}}));
    assert_eq!(status["look"]["accent"], "rose");
    assert_eq!((&status["appearance"]["dark"], &status["appearance"]["theme_pack"]), (&json!(false), &json!("")));
    assert_eq!(refuse(&mut s, json!({"cmd": "settings", "set": {"theme_pack": "gone"}})), "Could not find theme gone.");
    refuse(&mut s, json!({"cmd": "settings", "set": {"viz": "bars", "accent": "plaid"}}));
    refuse(&mut s, json!({"cmd": "settings", "set": {"viz": "bars", "autoload": {}}}));
    refuse(&mut s, json!({"cmd": "settings"}));
    assert_eq!(State::open(folder.0.clone()).settings(), s.state.settings());
    assert_eq!(ask(&mut s, json!({"cmd": "status"}))["look"]["viz"], "line");
    refuse(&mut s, json!({"cmd": "settings", "set": {"user_scale": 9}}));
    let reset = ask(&mut s, json!({"cmd": "settings", "set": look(&Settings::default())}));
    let mut expected = s.state.settings().clone();
    expected.reset_look();
    assert_eq!(s.state.settings(), &expected);
    assert_eq!((&reset["look"]["viz"], &reset["look"]["theme_pack"]), (&json!("bars"), &json!("vercel")));
}

#[test]
fn the_open_preset_is_linked_to_the_output_the_window_shows() {
    let (_folder, mut s) = session("open-link");
    let link = |output: &str| json!({"cmd": "autoload", "open": true, "output": output});
    ask(&mut s, json!({"cmd": "new", "from": "flat"}));
    assert_eq!(refuse(&mut s, link("hdmi")), "Save this preset before linking it to an output.");
    ask(&mut s, json!({"cmd": "save", "name": "Desk"}));
    ask(&mut s, link("hdmi"));
    assert_eq!(ask(&mut s, link("usb"))["autoload"], json!({"hdmi": "Desk", "usb": "Desk"}));
    let left = ask(&mut s, json!({"cmd": "autoload", "off": true, "output": "hdmi"}));
    assert_eq!(left["autoload"], json!({"usb": "Desk"}));
    refuse(&mut s, json!({"cmd": "autoload", "off": true, "output": 123}));
    refuse(&mut s, json!({"cmd": "autoload", "off": true, "output": ""}));
    assert_eq!(s.state.settings().autoload.len(), 1);
}

#[test]
fn only_the_preset_a_link_opens_counts_as_linked() {
    let (folder, mut s) = session("linked");
    ask(&mut s, json!({"cmd": "output", "name": "usb"}));
    let link = json!({"cmd": "autoload", "open": true, "output": "usb"});
    assert_eq!(ask(&mut s, link.clone())["autoload"], json!({"usb": "Flat"}));
    ask(&mut s, json!({"cmd": "save", "name": "Écho"}));
    assert_eq!(ask(&mut s, link.clone())["linked"], true);
    assert_eq!(ask(&mut s, json!({"cmd": "save", "name": "écho"}))["linked"], false);
    let file = |s: &Session| s.state.entries()[s.state.current().unwrap()].file().unwrap().to_string();
    std::fs::remove_file(folder.0.join("presets").join(file(&s))).unwrap();
    assert_eq!(refuse(&mut s, link), "Preset écho is no longer available.");
    assert_eq!(ask(&mut s, json!({"cmd": "status"}))["linked"], false);
}

#[test]
fn only_the_untouched_built_in_flat_response_is_linked_as_flat() {
    let (folder, mut s) = session("flat");
    let link = json!({"cmd": "autoload", "open": true, "output": "usb"});
    ask(&mut s, json!({"cmd": "band", "index": 1, "gain": 5}));
    assert_eq!(refuse(&mut s, link.clone()), "Save this preset before linking it to an output.");
    ask(&mut s, json!({"cmd": "save", "name": "Flat"}));
    ask(&mut s, json!({"cmd": "new", "from": "copy"}));
    std::fs::remove_file(folder.0.join("presets/flat.json")).unwrap();
    ask(&mut s, json!({"cmd": "rescan"}));
    ask(&mut s, json!({"cmd": "cancel-new"}));
    assert_eq!(refuse(&mut s, link), "Preset Flat is no longer available.");
    assert!(s.state.settings().autoload.is_empty());
}

#[test]
fn a_preset_behind_another_of_its_name_is_not_linked() {
    let (folder, mut s) = session("shadowed");
    ask(&mut s, json!({"cmd": "save", "name": "Desk"}));
    let presets = folder.0.join("presets");
    std::fs::copy(presets.join("desk.json"), presets.join("z.json")).unwrap();
    ask(&mut s, json!({"cmd": "rescan"}));
    ask(&mut s, json!({"cmd": "select", "name": "Desk", "file": "z.json"}));
    let refusal = refuse(&mut s, json!({"cmd": "autoload", "open": true, "output": "usb"}));
    assert!(refusal.starts_with("Could not link Desk: another preset with this name comes first."), "{refusal}");
}

#[test]
fn presets_are_found_by_name_part_and_problems_are_told_apart() {
    let (_folder, mut s) = session("find");
    assert!(refuse(&mut s, json!({"cmd": "select", "name": "HD 600"})).contains("is not installed; run `refect-cli install"));
    assert_eq!(refuse(&mut s, json!({"cmd": "select", "name": "zzz"})), "no preset matching \"zzz\"");
    assert_eq!(refuse(&mut s, json!({"cmd": "select"})), "preset name is required");
    assert!(refuse(&mut s, json!({"cmd": "install", "name": "sennheiser"})).starts_with("ambiguous preset"));
    assert_eq!(refuse(&mut s, json!({"cmd": "dance"})), "unknown command \"dance\"");
    assert_eq!(refuse(&mut s, json!([])), "unknown command \"\"");
}

#[test]
fn edits_drafts_and_saving_go_through() {
    let (_folder, mut s) = session("edit");
    assert_eq!(refuse(&mut s, json!({"cmd": "reset"})), "no preset is selected to reset");
    assert_eq!(refuse(&mut s, json!({"cmd": "save"})), "a name is required to save a new preset");
    let status = ask(&mut s, json!({"cmd": "band", "index": 2, "freq": 105, "gain": 4, "q": 0.7, "kind": "lo-shelf"}));
    assert_eq!(status["preset"]["bands"][1]["kind_key"], "lo-shelf");
    for index in [0, 11] {
        assert_eq!(refuse(&mut s, json!({"cmd": "band", "index": index, "gain": 1})), "band index must be between 1 and 10");
    }
    let status = ask(&mut s, json!({"cmd": "save", "name": "Mine"}));
    assert_eq!((&status["preset"]["group"], &status["preset"]["modified"]), (&json!("My presets"), &json!(false)));
    assert_eq!(ask(&mut s, json!({"cmd": "preamp", "db": -6}))["preset"]["modified"], true);
    assert_eq!(ask(&mut s, json!({"cmd": "revert", "name": "mine"}))["preset"]["modified"], false);
    ask(&mut s, json!({"cmd": "band", "index": 1, "gain": 2}));
    assert_eq!(ask(&mut s, json!({"cmd": "save"}))["preset"]["bands"][0]["gain"], 2.0);
}

#[test]
fn switches_toggle_without_a_value_and_obey_one() {
    let (_folder, mut s) = session("toggle");
    for (cmd, key) in [("bypass", "bypass"), ("auto-preamp", "auto_preamp"), ("auto-output", "auto_output")] {
        let before = ask(&mut s, json!({"cmd": "status"}))[key].as_bool().unwrap();
        assert_eq!(ask(&mut s, json!({"cmd": cmd}))[key], !before);
        assert_eq!(ask(&mut s, json!({"cmd": cmd, "on": before}))[key], before);
        assert_eq!(ask(&mut s, json!({"cmd": cmd, "on": before}))[key], before);
    }
}

#[test]
fn the_preset_list_is_filtered_and_sorted_by_command() {
    let (_folder, mut s) = session("list");
    for (name, db) in [("Bravo", -1), ("Alpha", -9)] {
        ask(&mut s, json!({"cmd": "new", "from": "flat"}));
        ask(&mut s, json!({"cmd": "preamp", "db": db}));
        ask(&mut s, json!({"cmd": "save", "name": name}));
    }
    let shown = |status: &Value| -> Vec<String> {
        let named = |i: &Value| status["library"].as_array().unwrap().iter().find(|p| p["index"] == *i).unwrap()["name"].as_str().unwrap().to_owned();
        status["preset_list"]["shown"].as_array().unwrap().iter().map(named).collect()
    };
    let mine = ask(&mut s, json!({"cmd": "preset-list", "filter": "mine", "sort": "name"}));
    assert_eq!(shown(&mine), ["Alpha", "Bravo"]);
    assert_eq!(mine["preset_list"]["counts"][2], 2);
    let used = ask(&mut s, json!({"cmd": "preset-list", "filter": "in-use", "compact": false}));
    assert_eq!((shown(&used), &used["preset_list"]["compact"]), (vec!["Alpha".to_string()], &json!(false)));
    refuse(&mut s, json!({"cmd": "preset-list", "sort": "size"}));
    refuse(&mut s, json!({"cmd": "preset-list"}));
    assert_eq!(ask(&mut s, json!({"cmd": "status"}))["preset_list"], used["preset_list"]);
}

#[test]
fn a_preview_gives_the_unsaved_edits_and_changes_nothing() {
    let (_folder, mut s) = session("preview");
    for (name, gain) in [("First", 3), ("Second", -3)] {
        ask(&mut s, json!({"cmd": "new", "from": "flat"}));
        ask(&mut s, json!({"cmd": "band", "index": 1, "gain": gain}));
        ask(&mut s, json!({"cmd": "save", "name": name}));
    }
    ask(&mut s, json!({"cmd": "band", "index": 1, "gain": -9}));
    let before = ask(&mut s, json!({"cmd": "select", "name": "First"}));
    assert_eq!(ask(&mut s, json!({"cmd": "preview", "name": "Second"}))["bands"][0]["gain"], -9.0);
    refuse(&mut s, json!({"cmd": "preview", "name": "Second", "file": "gone.json"}));
    assert_eq!(ask(&mut s, json!({"cmd": "status"}))["preset"], before["preset"]);
}

#[test]
fn outputs_switch_by_name_number_and_turn_and_open_their_link() {
    let (_folder, mut s) = session("outputs");
    assert_eq!(ask(&mut s, json!({"cmd": "output", "name": "HDMI label"}))["output"], "hdmi");
    ask(&mut s, json!({"cmd": "save", "name": "Mine"}));
    assert_eq!(ask(&mut s, json!({"cmd": "autoload", "preset": "mine"}))["autoload"], json!({"hdmi": "Mine"}));
    assert_eq!(ask(&mut s, json!({"cmd": "output", "name": "3"}))["output"], "usb");
    assert_eq!(ask(&mut s, json!({"cmd": "output", "next": true}))["output"], "speaker");
    ask(&mut s, json!({"cmd": "install", "name": "Sennheiser HD 600"}));
    ask(&mut s, json!({"cmd": "select", "name": "HD 600"}));
    let status = ask(&mut s, json!({"cmd": "output", "next": true}));
    assert_eq!((&status["output_label"], &status["preset"]["name"]), (&json!("hdmi label"), &json!("Mine")));
    assert_eq!(refuse(&mut s, json!({"cmd": "output", "name": "4"})), "no output numbered 4");
    assert_eq!(refuse(&mut s, json!({"cmd": "output", "name": "tv"})), "no output matching \"tv\"");
    assert_eq!(ask(&mut s, json!({"cmd": "autoload", "clear": true}))["autoload"], json!({}));
}

#[test]
fn apps_change_by_id() {
    let (_folder, mut s) = session("apps");
    assert_eq!(ask(&mut s, json!({"cmd": "app-mute", "id": 42}))["apps"][0]["mute"], true);
    assert_eq!(ask(&mut s, json!({"cmd": "app-volume", "id": 42, "volume": 7}))["apps"][0]["volume"], 1.0);
    assert_eq!(refuse(&mut s, json!({"cmd": "app-mute", "id": 4294967338u64})), "no app stream with id 4294967338");
    assert_eq!(refuse(&mut s, json!({"cmd": "app-volume", "id": 42})), "volume must be a finite number between 0 and 1");
}

#[test]
fn an_app_is_one_row_whatever_streams_it_runs() {
    let (_folder, mut s) = session("grouped");
    let stream = |id: u32, detail: &str, volume: f32, mute: bool| AppStream {
        id,
        name: "Player".into(),
        detail: detail.into(),
        volume,
        mute,
        sink: "speaker".into(),
    };
    s.snapshot.apps = vec![stream(42, "", 0.8, false), stream(43, "video", 0.4, false), AppStream { id: 9, name: "Chat".into(), detail: String::new(), volume: 1.0, mute: true, sink: "speaker".into() }];
    let apps = ask(&mut s, json!({"cmd": "status"}))["apps"].clone();
    assert_eq!(apps.as_array().unwrap().len(), 2);
    // The app's row is its loudest stream, with the first stream's id and a detail of its own.
    assert_eq!(apps[0]["id"], 42);
    assert!((apps[0]["volume"].as_f64().unwrap() - 0.8).abs() < 1e-6);
    assert_eq!(apps[0]["detail"], "video");
    assert_eq!(apps[1]["mute"], true);
    // A change reaches every stream of the app.
    assert_eq!(ask(&mut s, json!({"cmd": "app-volume", "id": 42, "volume": 0.5}))["apps"][0]["volume"], 0.5);
    assert_eq!(s.snapshot.apps.iter().map(|a| a.volume).collect::<Vec<_>>(), [0.5, 0.5, 1.0]);
}

#[test]
fn the_error_follows_the_presets_and_links_as_they_are() {
    let (folder, mut s) = session("errors");
    let gone = "Could not find preset Gone for speaker.";
    ask(&mut s, json!({"cmd": "output", "name": "speaker"}));
    s.state.set_autoload("speaker", Some("Gone")).unwrap();
    assert_eq!(ask(&mut s, json!({"cmd": "bypass"}))["error"], gone);
    assert_eq!(ask(&mut s, json!({"cmd": "autoload", "off": true}))["error"], Value::Null);
    let presets = folder.0.join("presets");
    std::fs::create_dir_all(&presets).unwrap();
    std::fs::write(presets.join("broken.json"), "{").unwrap();
    assert!(ask(&mut s, json!({"cmd": "rescan"}))["error"].as_str().unwrap().contains("broken.json"));
    std::fs::remove_dir_all(&presets).unwrap();
    std::fs::write(&presets, "").unwrap();
    let unreadable = refuse(&mut s, json!({"cmd": "rescan"}));
    assert_eq!(ask(&mut s, json!({"cmd": "bypass"}))["error"], unreadable);
}

#[test]
fn a_new_preset_is_started_saved_exported_and_deleted_by_command() {
    let (folder, mut s) = session("new");
    ask(&mut s, json!({"cmd": "preamp", "db": -3.0}));
    let copied = ask(&mut s, json!({"cmd": "new", "from": "copy"}));
    assert_eq!((&copied["creating"], &copied["preset"]["preamp"]), (&json!(true), &json!(-3.0)));
    ask(&mut s, json!({"cmd": "new", "from": "flat"}));
    let back = ask(&mut s, json!({"cmd": "cancel-new"}));
    assert_eq!((&back["creating"], &back["preset"]["preamp"]), (&json!(false), &json!(-3.0)));
    assert!(refuse(&mut s, json!({"cmd": "new"})).contains("cannot start"));

    let text = r#"{"name": "Warm", "preamp": -1.5, "bands": [{"freq": 90, "gain": 2, "q": 1, "kind": "LowShelf"}]}"#;
    let imported = ask(&mut s, json!({"cmd": "import", "file": "warm.json", "text": text}));
    assert_eq!((&imported["creating"], &imported["preset"]["name"]), (&json!(true), &json!("Warm")));
    let saved = ask(&mut s, json!({"cmd": "save", "name": "Warm"}));
    assert_eq!((&saved["creating"], &saved["library"][0]["name"]), (&json!(false), &json!("Warm")));
    assert!(refuse(&mut s, json!({"cmd": "import", "file": "bad.json", "text": "{"})).starts_with("Could not import bad.json: "));

    let file = folder.0.join("out.json");
    ask(&mut s, json!({"cmd": "export", "path": file}));
    assert_eq!(refect_core::presets::read_import(&file).unwrap().preamp, -1.5);
    assert!(refuse(&mut s, json!({"cmd": "export", "path": folder.0})).starts_with("Could not export preset to "));

    assert!(refuse(&mut s, json!({"cmd": "delete", "name": "War"})).contains("no saved preset"));
    let deleted = ask(&mut s, json!({"cmd": "delete", "name": "Warm"}));
    assert_eq!(deleted["library"], json!([]));
}

fn community(id: &str, preamp: f64) -> Value {
    json!({"cmd": "add", "id": id, "preset": {"name": "Acme", "preamp": preamp, "bands": []}})
}

#[test]
fn community_presets_with_the_same_name_replace_the_download_and_keep_my_presets() {
    let (_folder, mut s) = session("add");
    let first = ask(&mut s, community("five", -2.0));
    let listed = |status: &Value, key: &str| status["library"].as_array().unwrap().iter().map(|e| e[key].clone()).collect::<Vec<_>>();
    assert_eq!(listed(&first, "name"), ["Acme"]);
    assert_eq!(listed(&first, "group_key"), ["community"]);
    let again = ask(&mut s, community("five", -4.0));
    assert_eq!((listed(&again, "name"), listed(&again, "preamp")), (vec![json!("Acme")], vec![json!(-2.0)]));
    let replaced = ask(&mut s, community("ten", -3.0));
    assert_eq!(listed(&replaced, "name"), ["Acme"]);
    assert_eq!(listed(&replaced, "catalog_id"), ["ten"]);
    assert_eq!(listed(&replaced, "preamp"), [-3.0]);
    let file = replaced["library"][0]["file"].as_str().unwrap();
    assert!(file.ends_with("acme.json"));
    assert!(refuse(&mut s, json!({"cmd": "save", "name": "Acme"})).contains("Community"));
    for id in [Value::Null, json!(""), json!("a\nb"), json!("x".repeat(513))] {
        let add = json!({"cmd": "add", "id": id, "preset": {"name": "Acme", "preamp": 0.0, "bands": []}});
        assert!(refuse(&mut s, add).contains("catalog id"));
    }
    assert!(refuse(&mut s, json!({"cmd": "add", "id": "x", "preset": {"name": "Broken"}})).contains("invalid preset"));
}

#[test]
fn a_community_preset_never_overwrites_a_my_preset_of_that_name() {
    let (folder, mut s) = session("unread");
    let preset = refect_core::presets::flat("Acme");
    let path = refect_core::presets::save_preset_in(&folder.0.join("presets"), &preset).unwrap();
    let refusal = refuse(&mut s, community("five", -2.0));
    assert_eq!(refusal, "A My preset is already named \"Acme\". Choose another name or remove it before installing this Community preset.");
    assert_eq!(refect_core::presets::read_import(&path).unwrap().preamp, 0.0);
    let status = ask(&mut s, json!({"cmd": "status"}));
    assert!(status["library"].as_array().unwrap().iter().all(|e| e["group_key"] == "saved"));
}

#[test]
fn community_presets_are_read_only_and_copy_to_my_presets() {
    let (folder, mut s) = session("reused");
    let presets = folder.0.join("presets");
    let status = ask(&mut s, community("five", -2.0));
    let file = presets.join(status["library"][0]["file"].as_str().unwrap());
    ask(&mut s, json!({"cmd": "select", "name": "Acme"}));
    ask(&mut s, json!({"cmd": "preamp", "db": -5.0}));
    assert_eq!(
        refuse(&mut s, json!({"cmd": "save"})),
        "Community presets are read-only; use Save copy to make one you can edit."
    );
    assert_eq!(
        refuse(&mut s, json!({"cmd": "save", "name": "Acme"})),
        "The Community preset \"Acme\" already uses that name. Choose another name."
    );
    assert_eq!(refuse(&mut s, json!({"cmd": "delete", "name": "Acme"})), "no saved preset named \"Acme\"");
    assert!(file.exists());
    ask(&mut s, json!({"cmd": "new", "from": "copy"}));
    let copied = ask(&mut s, json!({"cmd": "save", "name": "Copy"}));
    let copy = copied["library"].as_array().unwrap().iter().find(|e| e["name"] == "Copy").unwrap();
    assert_eq!((&copy["group_key"], &copy["catalog_id"], &copy["preamp"]), (&json!("saved"), &Value::Null, &json!(-5.0)));
    let original = copied["library"].as_array().unwrap().iter().find(|e| e["name"] == "Acme").unwrap();
    assert_eq!((&original["group_key"], &original["catalog_id"]), (&json!("community"), &json!("five")));

    let removed = ask(&mut s, json!({"cmd": "remove-community", "name": "Acme"}));
    assert!(!file.exists());
    assert!(removed["library"].as_array().unwrap().iter().all(|e| e["name"] != "Acme"));
    assert_eq!(removed["library"][0]["name"], "Copy");
    assert_eq!(refuse(&mut s, json!({"cmd": "remove-community", "name": "Copy"})), "no Community preset named \"Copy\"");
}

#[test]
fn a_change_meant_for_another_open_preset_is_refused() {
    let (_folder, mut s) = session("opened");
    ask(&mut s, json!({"cmd": "save", "name": "A"}));
    ask(&mut s, json!({"cmd": "preamp", "db": -3.0}));
    let a = ask(&mut s, json!({"cmd": "status"}))["preset"]["opened"].clone();
    ask(&mut s, json!({"cmd": "save"}));
    ask(&mut s, json!({"cmd": "preamp", "db": -4.0, "opened": a}));
    ask(&mut s, json!({"cmd": "revert", "opened": a}));
    ask(&mut s, json!({"cmd": "new", "from": "flat"}));
    for command in [
        json!({"cmd": "band", "index": 1, "gain": 3, "opened": a}),
        json!({"cmd": "preamp", "db": -1, "opened": a}),
        json!({"cmd": "revert", "opened": a}),
        json!({"cmd": "save", "name": "B", "opened": a}),
    ] {
        assert_eq!(refuse(&mut s, command), "Active preset changed, so this action was not applied.");
    }
    let b = ask(&mut s, json!({"cmd": "status"}))["preset"]["opened"].clone();
    ask(&mut s, json!({"cmd": "cancel-new"}));
    refuse(&mut s, json!({"cmd": "save", "name": "B", "opened": b}));
}

#[test]
fn the_window_acts_on_the_file_it_shows_or_not_at_all() {
    let (folder, mut s) = session("files");
    let presets = folder.0.join("presets");
    std::fs::create_dir_all(&presets).unwrap();
    for (file, preamp) in [("a.json", -1.0), ("b.json", -2.0)] {
        let text = json!({"name": "Twin", "preamp": preamp, "bands": [{"freq": 90, "gain": 2, "q": 1, "kind": "Peaking"}]}).to_string();
        std::fs::write(presets.join(file), text).unwrap();
    }
    ask(&mut s, json!({"cmd": "rescan"}));
    let second = json!({"name": "Twin", "file": "b.json"});
    let with = |cmd: &str| json!({"cmd": cmd, "name": second["name"], "file": second["file"]});
    assert_eq!(ask(&mut s, with("select"))["preset"]["preamp"], -2.0);
    std::fs::copy(presets.join("a.json"), presets.join("c.json")).unwrap();
    std::fs::write(presets.join("b.json"), std::fs::read_to_string(presets.join("b.json")).unwrap().replace("Twin", "Other")).unwrap();
    assert_eq!(refuse(&mut s, with("delete")), "Preset Twin is no longer available.");
    assert!(presets.join("b.json").exists());
    for cmd in ["select", "revert", "delete"] {
        assert_eq!(refuse(&mut s, with(cmd)), "Preset Twin is no longer available.");
    }
    assert!(presets.join("a.json").exists());
    let hidden = json!({"cmd": "select", "name": "Sennheiser HD 600", "file": null});
    assert_eq!(refuse(&mut s, hidden), "Preset Sennheiser HD 600 is no longer available.");
}

#[test]
fn a_file_replaced_by_the_users_own_preset_is_deleted_only_as_a_my_preset() {
    let (folder, mut s) = session("replaced");
    let preset = json!({"name": "Acme", "preamp": 0.0, "bands": []});
    assert!(refuse(&mut s, json!({"cmd": "add", "id": "a\n", "preset": preset})).starts_with("a catalog id of 1 to 512 bytes"));
    let listed = ask(&mut s, json!({"cmd": "add", "id": "a", "preset": preset}))["library"][0].clone();
    let file = folder.0.join("presets").join(listed["file"].as_str().unwrap());
    let delete = |id: Value| json!({"cmd": "delete", "name": "Acme", "file": listed["file"], "catalog_id": id});
    assert_eq!(refuse(&mut s, json!({"cmd": "delete", "name": "Acme"})), "no saved preset named \"Acme\"");
    assert_eq!(refuse(&mut s, delete(json!("a"))), "Preset Acme is no longer available.");
    assert!(file.exists());
    assert_eq!(refuse(&mut s, delete(json!(7))), "catalog_id must be a string");
    assert_eq!(refuse(&mut s, json!({"cmd": "delete", "name": "Acme", "catalog_id": 7})), "catalog_id must be a string");
    let scratch = folder.0.join("scratch");
    std::fs::create_dir_all(&scratch).unwrap();
    let own = refect_core::presets::save_preset_in(&scratch, &refect_core::presets::flat("Acme")).unwrap();
    std::fs::copy(&own, &file).unwrap();
    let replaced = ask(&mut s, json!({"cmd": "rescan"}));
    let own = replaced["library"].as_array().unwrap().iter().find(|e| e["name"] == "Acme").unwrap().clone();
    assert_eq!((&own["group_key"], &own["catalog_id"]), (&json!("saved"), &Value::Null));
    assert_eq!(refuse(&mut s, delete(json!("a"))), "Preset Acme is no longer available.");
    assert!(file.exists());
    std::fs::copy(&file, file.with_file_name("twin.json")).unwrap();
    assert_eq!(refuse(&mut s, json!({"cmd": "delete", "name": "Acme", "catalog_id": null})), "ambiguous preset \"Acme\": acme.json, twin.json");
    ask(&mut s, delete(Value::Null));
    assert!(!file.exists());
}

#[test]
fn the_revision_follows_what_is_saved_and_not_unsaved_edits() {
    let (_folder, mut s) = session("revision");
    let revision = |status: &Value| status["library"][0]["revision"].clone();
    let saved = revision(&ask(&mut s, json!({"cmd": "save", "name": "Desk"})));
    assert_eq!(revision(&ask(&mut s, json!({"cmd": "band", "index": 1, "gain": 4.0}))), saved);
    assert_ne!(revision(&ask(&mut s, json!({"cmd": "save"}))), saved);
}

#[test]
fn lost_edits_stay_reported_until_the_user_rescans() {
    let (folder, mut s) = session("lost");
    ask(&mut s, json!({"cmd": "save", "name": "A"}));
    ask(&mut s, json!({"cmd": "band", "index": 1, "gain": 4.0}));
    // `A` keeps its edits as a draft while `B` is open.
    ask(&mut s, json!({"cmd": "save", "name": "B"}));
    assert_eq!(ask(&mut s, json!({"cmd": "rescan", "notify": true}))["error"], Value::Null);
    std::fs::remove_file(folder.0.join("presets").join("a.json")).unwrap();
    for _ in 0..2 {
        let error = ask(&mut s, json!({"cmd": "rescan", "notify": true}))["error"].clone();
        assert!(error.as_str().unwrap().starts_with("Discarded unsaved edits for A because "), "{error}");
    }
    assert_eq!(ask(&mut s, json!({"cmd": "rescan"}))["error"], Value::Null);
}

#[test]
fn a_failed_rescan_shows_in_the_status_at_once() {
    let (folder, mut s) = session("rescan");
    std::fs::write(folder.0.join("presets"), "").unwrap();
    let error = refuse(&mut s, json!({"cmd": "rescan"}));
    assert_eq!(ask(&mut s, json!({"cmd": "status"}))["error"], json!(error));
}

#[test]
fn a_link_to_flat_prefers_the_users_preset_with_the_same_letter_case() {
    let (folder, mut s) = session("flat-case");
    let link = |name: &str| json!({"cmd": "autoload", "preset": name});
    ask(&mut s, json!({"cmd": "output", "name": "usb"}));
    assert_eq!(ask(&mut s, link("flat"))["autoload"]["usb"], "Flat");
    ask(&mut s, json!({"cmd": "save", "name": "Flat"}));
    let presets = folder.0.join("presets");
    let text = std::fs::read_to_string(presets.join("flat.json")).unwrap();
    std::fs::write(presets.join("lower.json"), text.replace("Flat", "flat")).unwrap();
    ask(&mut s, json!({"cmd": "rescan"}));
    ask(&mut s, link("flat"));
    assert_eq!(ask(&mut s, link("flat"))["autoload"]["usb"], "flat");
    assert_eq!(ask(&mut s, link("Flat"))["autoload"]["usb"], "Flat");
}

#[test]
fn suggestions_match_a_headphone_output_and_ignore_speakers() {
    let (_folder, mut s) = session("suggest-device");
    s.state.note_output("phones");
    let device = |label: &str, form_factor: &str, icon: &str| OutputDevice {
        name: "phones".into(),
        label: label.into(),
        detail: label.into(),
        running: true,
        form_factor: form_factor.into(),
        icon: icon.into(),
    };
    s.snapshot.outputs = vec![device("Sony WH-1000XM5", "headphones", "audio-headphones")];
    let data = ask(&mut s, json!({"cmd": "suggest"}));
    assert_eq!(data["enabled"], true);
    assert_eq!(data["output"]["category"], "headphones");
    let items = data["items"].as_array().unwrap();
    assert!(items.iter().any(|item| item["kind"] == "device" && item["name"] == "Sony WH-1000XM5"), "{data}");

    s.snapshot.outputs = vec![device("Built-in Speaker", "speaker", "audio-speakers")];
    let data = ask(&mut s, json!({"cmd": "suggest"}));
    assert_eq!(data["output"]["category"], "speaker");
    assert!(data["items"].as_array().unwrap().is_empty());
}

#[test]
fn spatial_settings_round_trip_and_validate() {
    let (_folder, mut s) = session("spatial");
    let changed = ask(&mut s, json!({"cmd": "spatial", "set": {"enabled": true, "mode": "room", "space": "big-hall", "amount": 80, "bass_cutoff": 120}}));
    assert_eq!(changed["spatial"]["enabled"], true);
    assert_eq!(changed["spatial"]["mode"], "room");
    assert_eq!(changed["spatial"]["space"], "big-hall");
    assert_eq!(changed["spatial"]["amount"], 80.0);
    assert_eq!(changed["spatial"]["bass_cutoff"], 120.0);
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::Room);
    assert_eq!(s.state.settings().spatial.space, refect_dsp::spatial::SpatialSpace::BigHall);
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"space": "arena"}})), "space must be studio, small-room, big-hall or cathedral");
    let three_d = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "3d"}}));
    assert_eq!(three_d["spatial"]["mode"], "3d");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::ThreeD);
    let binaural = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "binaural"}}));
    assert_eq!(binaural["spatial"]["mode"], "binaural");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::Binaural);
    let upmix = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "upmix"}}));
    assert_eq!(upmix["spatial"]["mode"], "upmix");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::Upmix);
    let concert = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "concert"}}));
    assert_eq!(concert["spatial"]["mode"], "concert");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::Concert);
    let eight_d = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "8d", "orbit_pattern": "figure-8", "eight_d_rate_hz": 0.2, "eight_d_depth": 130, "eight_d_room": 45}}));
    assert_eq!(eight_d["spatial"]["mode"], "8d");
    assert_eq!(eight_d["spatial"]["orbit_pattern"], "figure-8");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::EightD);
    assert_eq!(s.state.settings().spatial.orbit_pattern, refect_dsp::spatial::OrbitPattern::Figure8);
    let quad = ask(&mut s, json!({"cmd": "spatial", "set": {"mode": "quad"}}));
    assert_eq!(quad["spatial"]["mode"], "quad");
    assert_eq!(s.state.settings().spatial.mode, refect_dsp::spatial::SpatialMode::Quad);
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"orbit_pattern": "line"}})), "orbit_pattern must be circle, figure-8 or spiral");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"mode": "hall"}})), "mode must be crossfeed, wide, room, 3d, binaural, upmix, concert, 8d or quad");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"amount": 220}})), "amount must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"bass_cutoff": 5}})), "bass_cutoff must be 0 or between 10 and 800 Hz");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"bass_cutoff": 820}})), "bass_cutoff must be 0 or between 10 and 800 Hz");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"unknown": 1}})), "unknown spatial setting \"unknown\"");
    assert_eq!(s.state.settings().spatial.amount, 80.0);

    // Precise per-mode controls round-trip and reject out-of-range values atomically.
    let tuned = ask(&mut s, json!({"cmd": "spatial", "set": {
        "crossfeed_delay_ms": 0.65, "crossfeed_tone_hz": 1250,
        "wide_focus_hz": 320, "wide_center": 118,
        "room_decay": 145, "room_damping": 35, "room_width": 128, "room_diffusion": 133,
        "three_d_rate_hz": 0.24, "three_d_sway": 62, "three_d_air": 71, "three_d_elevation": 117, "three_d_depth": 88,
        "binaural_angle": 42, "binaural_depth": 136,
        "upmix_width": 144, "upmix_height": 77, "upmix_depth": 121,
        "concert_width": 157, "concert_height": 104, "concert_depth": 93,
        "eight_d_rate_hz": 0.33, "eight_d_depth": 142, "eight_d_room": 58
    }}));
    for (key, value) in [
        ("crossfeed_delay_ms", 0.65_f64), ("crossfeed_tone_hz", 1250.0),
        ("wide_focus_hz", 320.0), ("wide_center", 118.0),
        ("room_decay", 145.0), ("room_damping", 35.0), ("room_width", 128.0), ("room_diffusion", 133.0),
        ("three_d_rate_hz", 0.24), ("three_d_sway", 62.0), ("three_d_air", 71.0), ("three_d_elevation", 117.0), ("three_d_depth", 88.0),
        ("binaural_angle", 42.0), ("binaural_depth", 136.0),
        ("upmix_width", 144.0), ("upmix_height", 77.0), ("upmix_depth", 121.0),
        ("concert_width", 157.0), ("concert_height", 104.0), ("concert_depth", 93.0),
        ("eight_d_rate_hz", 0.33), ("eight_d_depth", 142.0), ("eight_d_room", 58.0),
    ] {
        let got = tuned["spatial"][key].as_f64().unwrap();
        assert!((got - value).abs() < 1e-4, "{key}: {got} vs {value}");
    }
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"crossfeed_delay_ms": 2.5}})), "crossfeed_delay_ms must be between 0.05 and 2");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"crossfeed_tone_hz": 100}})), "crossfeed_tone_hz must be between 200 and 6000");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"wide_focus_hz": 10}})), "wide_focus_hz must be between 20 and 2000");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"wide_center": 250}})), "wide_center must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"room_decay": 450}})), "room_decay must be between 20 and 400");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"room_damping": 101}})), "room_damping must be between 0 and 100");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"room_width": -1}})), "room_width must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"room_diffusion": 250}})), "room_diffusion must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"three_d_rate_hz": 2.0}})), "three_d_rate_hz must be between 0.02 and 1.5");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"three_d_sway": 250}})), "three_d_sway must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"three_d_air": 250}})), "three_d_air must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"three_d_elevation": 250}})), "three_d_elevation must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"three_d_depth": -1}})), "three_d_depth must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"binaural_angle": 10}})), "binaural_angle must be between 15 and 90");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"binaural_depth": 250}})), "binaural_depth must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"upmix_width": 250}})), "upmix_width must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"upmix_height": -1}})), "upmix_height must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"upmix_depth": 250}})), "upmix_depth must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"concert_width": 250}})), "concert_width must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"concert_height": -1}})), "concert_height must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"concert_depth": 250}})), "concert_depth must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"eight_d_rate_hz": 2.0}})), "eight_d_rate_hz must be between 0.02 and 1.5");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"eight_d_depth": 250}})), "eight_d_depth must be between 0 and 200");
    assert_eq!(refuse(&mut s, json!({"cmd": "spatial", "set": {"eight_d_room": 150}})), "eight_d_room must be between 0 and 100");
    assert_eq!(s.state.settings().spatial.room_decay, 145.0);

    // Extreme ends now work rather than being rejected.
    let extreme = ask(&mut s, json!({"cmd": "spatial", "set": {
        "amount": 200, "bass_cutoff": 800,
        "crossfeed_delay_ms": 2.0, "crossfeed_tone_hz": 6000,
        "wide_focus_hz": 2000, "wide_center": 200,
        "room_decay": 400, "room_damping": 0, "room_width": 200, "room_diffusion": 200,
        "three_d_rate_hz": 1.5, "three_d_sway": 200, "three_d_air": 200, "three_d_elevation": 200, "three_d_depth": 200,
        "binaural_angle": 90, "binaural_depth": 200,
        "upmix_width": 200, "upmix_height": 200, "upmix_depth": 200,
        "concert_width": 200, "concert_height": 200, "concert_depth": 200,
        "eight_d_rate_hz": 1.5, "eight_d_depth": 200, "eight_d_room": 100
    }}));
    for (key, value) in [
        ("amount", 200.0_f64), ("bass_cutoff", 800.0),
        ("crossfeed_delay_ms", 2.0), ("crossfeed_tone_hz", 6000.0),
        ("wide_focus_hz", 2000.0), ("wide_center", 200.0),
        ("room_decay", 400.0), ("room_damping", 0.0), ("room_width", 200.0), ("room_diffusion", 200.0),
        ("three_d_rate_hz", 1.5), ("three_d_sway", 200.0), ("three_d_air", 200.0), ("three_d_elevation", 200.0), ("three_d_depth", 200.0),
        ("binaural_angle", 90.0), ("binaural_depth", 200.0),
        ("upmix_width", 200.0), ("upmix_height", 200.0), ("upmix_depth", 200.0),
        ("concert_width", 200.0), ("concert_height", 200.0), ("concert_depth", 200.0),
        ("eight_d_rate_hz", 1.5), ("eight_d_depth", 200.0), ("eight_d_room", 100.0),
    ] {
        let got = extreme["spatial"][key].as_f64().unwrap();
        assert!((got - value).abs() < 1e-4, "extreme {key}: {got} vs {value}");
    }
    let bass_ten = ask(&mut s, json!({"cmd": "spatial", "set": {"bass_cutoff": 10}}));
    assert_eq!(bass_ten["spatial"]["bass_cutoff"], 10.0);
}

#[test]
fn dynamics_and_bass_settings_round_trip_and_validate() {
    let (_folder, mut s) = session("dynamics-bass");
    let changed = ask(&mut s, json!({"cmd": "dynamics", "set": {"enabled": true, "mode": "night", "amount": 72, "limiter": false}}));
    assert_eq!(changed["dynamics"], json!({"enabled": true, "mode": "night", "amount": 72.0, "limiter": false}));
    assert_eq!(s.state.settings().dynamics.mode, refect_dsp::dynamics::DynamicsMode::Night);
    assert_eq!(refuse(&mut s, json!({"cmd": "dynamics", "set": {"mode": "loud"}})), "mode must be clean, night or punch");
    assert_eq!(refuse(&mut s, json!({"cmd": "dynamics", "set": {"amount": 120}})), "amount must be between 0 and 100");
    assert_eq!(refuse(&mut s, json!({"cmd": "dynamics", "set": {"limiter": "yes"}})), "limiter must be true or false");
    assert_eq!(refuse(&mut s, json!({"cmd": "dynamics", "set": {"unknown": 1}})), "unknown dynamics setting \"unknown\"");
    assert_eq!(s.state.settings().dynamics.amount, 72.0);

    let bass = ask(&mut s, json!({"cmd": "bass", "set": {"enabled": true, "boost_db": 4.5, "mono_below_hz": 140}}));
    assert_eq!(bass["bass"], json!({"enabled": true, "boost_db": 4.5, "mono_below_hz": 140.0}));
    assert_eq!(refuse(&mut s, json!({"cmd": "bass", "set": {"boost_db": 20}})), "boost_db must be between -12 and 12");
    assert_eq!(refuse(&mut s, json!({"cmd": "bass", "set": {"mono_below_hz": 20}})), "mono_below_hz must be 0 or between 40 and 400 Hz");
    assert_eq!(refuse(&mut s, json!({"cmd": "bass", "set": {"unknown": 1}})), "unknown bass setting \"unknown\"");
    let off = ask(&mut s, json!({"cmd": "bass", "set": {"mono_below_hz": 0}}));
    assert_eq!(off["bass"]["mono_below_hz"], 0.0);
}

#[test]
fn a_noise_mode_needs_a_supported_headset() {
    let (_folder, mut s) = session("noise");
    let status = ask(&mut s, json!({"cmd": "status"}));
    assert!(status["noise_control"].is_null());
    let error = refuse(&mut s, json!({"cmd": "noise-mode", "mode": "anc"}));
    assert!(error.contains("No supported headset"), "{error}");
    let error = refuse(&mut s, json!({"cmd": "noise-mode", "mode": "loud"}));
    assert!(error.contains("mode must be"), "{error}");
}

#[test]
fn saved_presets_carry_processing_chain_and_chain_lock_protects_it() {
    let (_folder, mut s) = session("chain-preset");
    ask(&mut s, json!({"cmd": "spatial", "set": {"enabled": true, "mode": "room", "amount": 80}}));
    ask(&mut s, json!({"cmd": "dynamics", "set": {"enabled": true, "mode": "night", "amount": 70}}));
    ask(&mut s, json!({"cmd": "bass", "set": {"enabled": true, "boost_db": 4, "mono_below_hz": 120}}));
    ask(&mut s, json!({"cmd": "save", "name": "Venue"}));

    ask(&mut s, json!({"cmd": "spatial", "set": {"enabled": false, "mode": "crossfeed"}}));
    ask(&mut s, json!({"cmd": "dynamics", "set": {"enabled": false}}));
    ask(&mut s, json!({"cmd": "bass", "set": {"enabled": false}}));

    let reopened = ask(&mut s, json!({"cmd": "select", "name": "Venue"}));
    assert_eq!(reopened["spatial"]["enabled"], true);
    assert_eq!(reopened["spatial"]["mode"], "room");
    assert_eq!(reopened["dynamics"]["mode"], "night");
    assert_eq!(reopened["bass"]["boost_db"], 4.0);

    let locked = ask(&mut s, json!({"cmd": "chain-lock", "on": true}));
    assert_eq!(locked["chain_lock"], true);
    ask(&mut s, json!({"cmd": "spatial", "set": {"enabled": false, "mode": "crossfeed"}}));
    ask(&mut s, json!({"cmd": "dynamics", "set": {"enabled": false}}));
    let kept = ask(&mut s, json!({"cmd": "select", "name": "Venue"}));
    assert_eq!(kept["spatial"]["enabled"], false);
    assert_eq!(kept["spatial"]["mode"], "crossfeed");
    assert_eq!(kept["dynamics"]["enabled"], false);

    ask(&mut s, json!({"cmd": "chain-lock", "on": false}));
    let restored = ask(&mut s, json!({"cmd": "select", "name": "Venue"}));
    assert_eq!(restored["spatial"]["mode"], "room");
    assert_eq!(restored["dynamics"]["mode"], "night");
}

#[test]
fn catalog_lists_autoeq_and_listening_presets_with_subjective_flag() {
    let (_folder, mut s) = session("catalog-groups");
    let catalog = ask(&mut s, json!({"cmd": "catalog"}));
    let presets = catalog["presets"].as_array().unwrap();
    let autoeq = presets.iter().find(|p| p["group_key"] == "autoeq").unwrap();
    let listening = presets.iter().find(|p| p["group_key"] == "listening").unwrap();
    assert_eq!(autoeq["group"], "AutoEQ");
    assert_eq!(autoeq["subjective"], false);
    assert_eq!(listening["group"], "Listening");
    assert_eq!(listening["subjective"], true);
}
