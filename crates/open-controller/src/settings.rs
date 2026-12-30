//! Preferences, kept in `settings.json` in the app data folder.

use open_controller_core::i18n::{Lang, locale};
use open_controller_core::ipc::Prefs;
use open_controller_core::profile::{Edit, Profiles, readable_fields};
use open_controller_core::rings::Themes;
use open_controller_core::unlisted::Unlisted;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const FILE_NAME: &str = "settings.json";

/// Set when `settings.json` could be neither read nor moved aside: it still holds the user's
/// assignments, so no save may replace it.
static UNREAD: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The options picked in the settings, at the top of the file as they always were.
    #[serde(flatten)]
    pub prefs: Prefs,
    /// Each controller's profiles, by where its settings are kept.
    pub controllers: BTreeMap<String, Profiles>,
    /// Gamepad mappings made in the window for joysticks SDL has no layout for, by GUID.
    pub mappings: BTreeMap<String, String>,
    /// The controllers taken off the window's list. Left out of the file while there are none,
    /// so a version without the field writes the same file.
    #[serde(skip_serializing_if = "Unlisted::is_empty")]
    pub unlisted: Unlisted,
    /// The themes kept for an Ultimate 2 Wireless's stick lights, left out in the same way.
    #[serde(skip_serializing_if = "Themes::is_empty")]
    pub light_themes: Themes,
    /// Fields a newer version wrote, kept as they were so saving here does not take them away.
    /// After `prefs`, which takes its own fields first.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Settings {
    pub fn load(dir: &Path) -> Settings {
        Settings::load_seeded(dir, locale::system)
    }

    /// [`Settings::load`], with `system` for the language when the settings have none yet: on
    /// the first start, or from a version before the language could be picked. A language once
    /// saved, English included, is kept.
    fn load_seeded(dir: &Path, system: impl FnOnce() -> Lang) -> Settings {
        let path = dir.join(FILE_NAME);
        let Some(bytes) = read(&path) else {
            return Settings { prefs: Prefs { language: system(), ..Prefs::default() }, ..Settings::default() };
        };
        let mut s = serde_json::from_slice::<Settings>(&bytes).unwrap_or_else(|e| {
            // A value this version does not know (written by a newer one, or edited by hand)
            // must not take every assignment with it on the next save: the file is kept as it
            // was, and whatever can be read of it is.
            open_controller_core::oc_log!("the settings did not read as a whole, so a copy is kept: {e}");
            keep_bad(dir, &bytes);
            Settings::salvage(&bytes)
        });
        if !matches!(serde_json::from_slice::<Value>(&bytes), Ok(Value::Object(m)) if m.contains_key("language")) {
            s.prefs.language = system();
        }
        s.controllers = std::mem::take(&mut s.controllers).into_iter().map(|(k, v)| (k, v.sanitised())).collect();
        s
    }

    /// Each field on its own, and each controller's profiles on their own.
    fn salvage(bytes: &[u8]) -> Settings {
        let Ok(Value::Object(mut map)) = serde_json::from_slice::<Value>(bytes) else { return Settings::default() };
        let controllers = map.remove("controllers");
        let mut s: Settings = readable_fields(&map);
        if let Some(Value::Object(c)) = controllers {
            s.controllers = c.iter().filter_map(|(k, v)| Some((k.clone(), Profiles::salvage(v)?))).collect();
        }
        s
    }

    /// Written to a temporary file first and flushed to the disk before it replaces the old
    /// one, so neither a crash nor a power cut mid-write can lose the assignments.
    /// Applies the window's `edit` to the controller kept under `store` and returns its profiles.
    /// One left as a controller is before anything changes is not kept.
    pub fn edit(&mut self, store: &str, edit: Edit) -> Profiles {
        let p = self.controllers.entry(store.to_string()).or_default();
        p.apply(edit);
        let out = p.clone();
        if out.is_default() {
            self.controllers.remove(store);
        }
        out
    }

    pub fn save(&self, dir: &Path) {
        let path = dir.join(FILE_NAME);
        if UNREAD.load(Ordering::Relaxed) {
            if let Err(e) = std::fs::rename(&path, path.with_extension("json.unread")) {
                open_controller_core::oc_log!("not saving the settings over a file that could not be read: {e}");
                return;
            }
            UNREAD.store(false, Ordering::Relaxed);
        }
        let Ok(text) = serde_json::to_vec_pretty(self) else { return };
        let tmp = dir.join(format!("{FILE_NAME}.tmp"));
        let written = std::fs::File::create(&tmp).and_then(|mut f| {
            f.write_all(&text)?;
            f.sync_all()
        });
        match written.and_then(|()| std::fs::rename(&tmp, &path)) {
            // The rename itself lives in the folder: on Linux and macOS it reaches the disk only
            // once the folder is flushed too.
            #[cfg(unix)]
            Ok(()) => {
                if let Err(e) = std::fs::File::open(dir).and_then(|d| d.sync_all()) {
                    open_controller_core::oc_log!("could not flush the settings folder: {e}");
                }
            }
            #[cfg(not(unix))]
            Ok(()) => {}
            Err(e) => open_controller_core::oc_log!("could not save the settings: {e}"),
        }
    }
}

/// How many copies of files that did not read as a whole are kept.
const MAX_BAD: usize = 3;

/// A copy of a file that did not read as a whole, before a save replaces it with what could be
/// read of it. Copies are never overwritten: the first is the one closest to what the user had,
/// and a version that cannot read a newer one's file would otherwise replace it on every start.
fn keep_bad(dir: &Path, bytes: &[u8]) {
    for n in 1..=MAX_BAD {
        let path = dir.join(if n == 1 { format!("{FILE_NAME}.bad") } else { format!("{FILE_NAME}.bad.{n}") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
                    open_controller_core::oc_log!("could not keep a copy of the settings: {e}");
                }
                return;
            }
            Err(_) if std::fs::read(&path).is_ok_and(|kept| kept == bytes) => return,
            Err(_) => {}
        }
    }
}

/// The file's bytes, `None` when there is none. A file another program holds for a moment (an
/// antivirus or a backup at sign-in) is waited for: read as missing, the first save would
/// replace every assignment with the defaults.
fn read(path: &Path) -> Option<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Ok(bytes) => return Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
            Err(e) if tries == 20 => {
                // Moved aside, so the defaults the app starts with never overwrite it. When even
                // that fails, `save` tries again and leaves the file alone until it can.
                open_controller_core::oc_log!("could not read the settings: {e}");
                if std::fs::rename(path, path.with_extension("json.unread")).is_err() {
                    UNREAD.store(true, Ordering::Relaxed);
                }
                return None;
            }
            Err(_) => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
}

#[cfg(test)]
mod fixtures;

#[cfg(test)]
mod tests {
    use super::*;
    use open_controller_core::platform::VirtualDriver;

    #[test]
    fn the_first_start_takes_the_systems_language() {
        let dir = std::env::temp_dir().join(format!("oc-settings-lang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(Settings::load_seeded(&dir, || Lang::Pt).prefs.language, Lang::Pt, "no file yet");
        // A file from before the language could be picked.
        std::fs::write(dir.join(FILE_NAME), r#"{"hide_originals": false, "controllers": {}}"#).unwrap();
        let s = Settings::load_seeded(&dir, || Lang::ZhCn);
        assert_eq!(s.prefs.language, Lang::ZhCn);
        assert!(!s.prefs.hide_originals);
        // Once saved, it stays, whatever the system says later.
        s.save(&dir);
        assert_eq!(Settings::load_seeded(&dir, || Lang::Pt).prefs.language, Lang::ZhCn);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_saved_language_is_kept_whatever_the_system_says() {
        let dir = std::env::temp_dir().join(format!("oc-settings-lang-kept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE_NAME), r#"{"language": "en", "controllers": {}}"#).unwrap();
        let s = Settings::load_seeded(&dir, || panic!("the system is not asked"));
        assert_eq!(s.prefs.language, Lang::En);
        // Even when the file needs salvaging.
        std::fs::write(dir.join(FILE_NAME), r#"{"language": "en", "hide_originals": 3}"#).unwrap();
        assert_eq!(Settings::load_seeded(&dir, || Lang::Pt).prefs.language, Lang::En);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_and_unknown_fields_are_tolerated() {
        let s: Settings = serde_json::from_str(r#"{"from_a_later_version": 1}"#).unwrap();
        assert_eq!(s, Settings { extra: Map::from_iter([("from_a_later_version".into(), 1.into())]), ..Settings::default() });
        let s: Settings = serde_json::from_str(r#"{"hide_originals": false}"#).unwrap();
        assert!(!s.prefs.hide_originals);
        assert!(s.mappings.is_empty(), "a file from before mappings has none");
        let s: Settings = serde_json::from_str(
            r#"{"mappings": {"0300be79790000000600000000000000": "0300be79790000000600000000000000,Pad,a:b2,platform:Windows,"}}"#,
        )
        .unwrap();
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap().mappings, s.mappings);
        assert_eq!(s.mappings.len(), 1);
    }

    #[test]
    fn the_preferences_read_and_save_as_they_always_were() {
        let text = r#"{"hide_originals": false, "check_updates": false, "language": "zh-cn", "virtual_driver": "Viiper",
            "split_joycons": true, "controllers": {}, "mappings": {}}"#;
        let s: Settings = serde_json::from_str(text).unwrap();
        let prefs = Prefs {
            hide_originals: false,
            check_updates: false,
            language: Lang::ZhCn,
            virtual_driver: VirtualDriver::Viiper,
            split_joycons: true,
            turn_off_idle: 0,
            reinstalls: Default::default(),
        };
        assert_eq!(s.prefs, prefs);
        assert!(s.extra.is_empty(), "{:?}", s.extra);
        assert_eq!(serde_json::to_value(&s).unwrap(), serde_json::from_str::<Value>(text).unwrap());
        assert_eq!(
            serde_json::to_value(Settings::default()).unwrap(),
            serde_json::json!({"hide_originals": true, "check_updates": true, "language": "en", "virtual_driver": "ViGEmBus",
                "split_joycons": false, "controllers": {}, "mappings": {}})
        );
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap(), Settings::default());
    }

    #[test]
    fn the_data_folder_is_where_the_settings_always_were() {
        assert_eq!(open_controller_core::paths::data_dir(), dirs::data_dir().unwrap().join(open_controller_core::APP_ID));
    }

    #[test]
    fn a_file_this_version_cannot_read_keeps_what_it_can() {
        let dir = std::env::temp_dir().join(format!("oc-settings-bad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"hide_originals": false, "language": "Klingon", "later": [1],
            "controllers": {"serial:a": {"list": [{"name": "Racing"}], "active": 0}, "serial:b": {"list": "broken", "native": true},
                "serial:c": 7}}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert!(!s.prefs.hide_originals);
        assert_eq!(s.prefs.language, Lang::En);
        assert_eq!(s.extra["later"], serde_json::json!([1]), "what a newer version wrote is kept");
        assert!(s.controllers.contains_key("serial:a"), "{:?}", s.controllers.keys());
        assert!(s.controllers["serial:b"].native, "the rest of a controller's settings is kept");
        assert_eq!(s.controllers["serial:b"].list.len(), 1);
        assert!(!s.controllers.contains_key("serial:c"));
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.bad")).unwrap(), text, "the original is kept");

        // Saved and broken again, by hand or by another version: the first copy stays, and the
        // same file is not copied twice.
        s.save(&dir);
        let again = r#"{"hide_originals": 3}"#;
        for _ in 0..2 {
            std::fs::write(dir.join(FILE_NAME), again).unwrap();
            Settings::load(&dir);
        }
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.bad")).unwrap(), text);
        assert_eq!(std::fs::read_to_string(dir.join("settings.json.bad.2")).unwrap(), again);
        assert!(!dir.join("settings.json.bad.3").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_broken_profile_costs_only_itself() {
        use open_controller_core::binding::{Action, XboxButton};
        let dir = std::env::temp_dir().join(format!("oc-settings-profile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"controllers": {"serial:a": {"list": [
            "not a profile",
            {"name": "Racing", "bindings": {"16": {"Xbox": "A"}}, "brightness": 60},
            {"name": "Shooter", "brightness": 900, "programs": ["game.exe"]}
          ], "active": 2, "output": "DualShock4"}}}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert!(dir.join("settings.json.bad").exists());
        let p = &s.controllers["serial:a"];
        assert_eq!(p.list.len(), 2);
        assert_eq!((p.list[0].name.as_str(), p.list[0].brightness), ("Racing", 60));
        assert_eq!(p.list[0].bindings[&16], Action::Xbox(XboxButton::A));
        assert_eq!(p.list[1].name, "Shooter", "a profile with one unreadable value keeps the others");
        assert_eq!((p.list[1].brightness, p.list[1].programs.as_slice()), (100, ["game.exe".to_string()].as_slice()));
        assert_eq!(p.active().name, "Shooter", "the same profile stays in use");
        assert_eq!(p.output, open_controller_core::profile::Output::DualShock4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_controller_only_renamed_keeps_its_name() {
        let dir = std::env::temp_dir().join(format!("oc-settings-renamed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        let p = s.edit("serial:a", Edit::Name(Some("Couch pad".into())));
        assert_eq!(p.name.as_deref(), Some("Couch pad"));
        s.save(&dir);
        let back = Settings::load(&dir);
        assert_eq!(back.controllers.get("serial:a").and_then(|p| p.name.as_deref()), Some("Couch pad"));
        // Clearing the name leaves nothing to keep.
        let mut s = back;
        assert!(s.edit("serial:a", Edit::Name(None)).is_default());
        assert!(!s.controllers.contains_key("serial:a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_newer_versions_fields_survive_a_save() {
        let dir = std::env::temp_dir().join(format!("oc-settings-newer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"hide_originals": false, "theme": {"accent": "teal"},
            "controllers": {"serial:a": {"list": [{"name": "Racing", "rumble": 40}], "active": 0, "player_led": 3},
                "serial:b": {"list": [{"name": ""}], "player_led": 1}}}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert!(!dir.join("settings.json.bad").exists(), "read as it is, nothing salvaged");
        assert!(!s.controllers["serial:b"].is_default(), "a controller with a newer version's settings is kept");
        s.save(&dir);
        let saved: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert_eq!(saved["theme"], serde_json::json!({"accent": "teal"}));
        assert_eq!(saved["controllers"]["serial:a"]["player_led"], 3);
        assert_eq!(saved["controllers"]["serial:a"]["list"][0]["rumble"], 40);
        assert_eq!(saved["controllers"]["serial:b"]["player_led"], 1);
        assert_eq!(Settings::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_0_8_0_loads_the_same() {
        use open_controller_core::profile::{Gyro, GyroMode};
        let dir = std::env::temp_dir().join(format!("oc-settings-080-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{"hide_originals": true, "check_updates": false, "controllers": {
            "serial:a": {"list": [{"name": "", "gyro": {"mode": {"Holding": 9}, "sensitivity": 150, "invert_y": true}}], "active": 0},
            "serial:b": {"list": [{"name": "Racing", "gyro": {"mode": "Off", "sensitivity": 100, "invert_y": false}}], "active": 0}}}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert!(!dir.join("settings.json.bad").exists(), "read as it is, nothing salvaged");
        assert_eq!(
            s.controllers["serial:a"].active().gyro,
            Gyro { mode: GyroMode::Holding(9), sensitivity: 150, invert_y: true, ..Gyro::default() }
        );
        assert_eq!(s.controllers["serial:b"].active().gyro, Gyro::default());
        s.save(&dir);
        assert_eq!(Settings::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_virtual_driver_never_costs_the_rest() {
        let dir = std::env::temp_dir().join(format!("oc-settings-driver-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // From a newer version that knows a driver this one does not.
        let text = r#"{"hide_originals": false, "virtual_driver": "SomethingNewer",
            "controllers": {"serial:a": {"list": [{"name": "Racing"}], "active": 0}}}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert_eq!(s.prefs.virtual_driver, VirtualDriver::ViGEmBus);
        assert!(!s.prefs.hide_originals);
        assert!(s.controllers.contains_key("serial:a"));
        assert!(!dir.join("settings.json.bad").exists(), "nothing to salvage");
        // Chosen here, kept across a save.
        let chosen = Settings { prefs: Prefs { virtual_driver: VirtualDriver::Viiper, ..s.prefs }, ..s };
        chosen.save(&dir);
        assert_eq!(Settings::load(&dir), chosen);
        // 0.8.0 reads the same file: the field it does not know is skipped, the rest kept.
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Before {
            hide_originals: bool,
            controllers: BTreeMap<String, Profiles>,
        }
        let old: Before = serde_json::from_slice(&std::fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
        assert!(!old.hide_originals);
        assert!(old.controllers.contains_key("serial:a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn profiles_survive_a_save() {
        use open_controller_core::binding::{Action, Chord, Step, XboxButton};
        use open_controller_core::profile::{Edit, Light};
        let dir = std::env::temp_dir().join(format!("oc-settings-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        let p = s.controllers.entry("serial:e417d8bc366c".into()).or_default();
        p.apply(Edit::Bind { button: 17, action: Some(Action::Xbox(XboxButton::A)) });
        p.apply(Edit::Add("Racing".into()));
        p.apply(Edit::Bind { button: 19, action: Some(Action::Macro(vec![Step::Keys(Chord { mods: 1, key: 0x43 }), Step::Wait(40)])) });
        p.apply(Edit::Light(Light::Color([255, 80, 0])));
        s.save(&dir);
        assert_eq!(Settings::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_from_0_8_5_loads_the_same() {
        use open_controller_core::binding::{self, Action, XboxButton};
        use open_controller_core::profile::Output;
        let dir = std::env::temp_dir().join(format!("oc-settings-085-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let text = r#"{
  "hide_originals": true,
  "check_updates": true,
  "language": "pt",
  "controllers": {
    "serial:e417d8bc366c": {
      "list": [
        {"name": "", "bindings": {"16": {"Xbox": "A"}, "19": {"Macro": [{"Keys": {"mods": 1, "key": 67}}, {"Wait": 40}]}},
         "light": {"Color": [255, 80, 0]}, "brightness": 60, "low_battery_flash": true,
         "gyro": {"mode": "Off", "sensitivity": 100, "invert_y": false, "aim_sensitivity": null, "y_scale": 100, "toggle": false,
                  "off_button": null, "acceleration": null, "tightening": 0, "anti_deadzone": 12, "tilt": true},
         "sticks": {"deadzone": 8, "anti_deadzone": 0, "dpad": "Off"},
         "pressure": {"left_trigger": null, "right_trigger": null, "keep_buttons": false},
         "programs": ["forzahorizon5.exe"]}
      ],
      "active": 0, "native": false, "model": null, "output": "DualShock4"
    }
  },
  "virtual_driver": "ViGEmBus"
}"#;
        std::fs::write(dir.join(FILE_NAME), text).unwrap();
        let s = Settings::load(&dir);
        assert!(!dir.join("settings.json.bad").exists(), "read as it is, nothing salvaged");
        let p = &s.controllers["serial:e417d8bc366c"];
        assert_eq!(p.output, Output::DualShock4);
        assert_eq!(p.active().bindings[&16], Action::Xbox(XboxButton::A));
        assert!(!binding::remaps_normal(&p.active().bindings), "every normal button is itself");
        s.save(&dir);
        assert_eq!(Settings::load(&dir), s);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn remapped_buttons_survive_a_save() {
        use open_controller_core::binding::{self, Action, Chord};
        use open_controller_core::profile::Edit;
        let dir = std::env::temp_dir().join(format!("oc-settings-remap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        let p = s.controllers.entry("serial:98b6e9a1c2d3".into()).or_default();
        p.apply(Edit::Letters(true));
        p.apply(Edit::Bind { button: 6, action: Some(Action::Keys(Chord { mods: 0, key: 0x1B })) });
        s.save(&dir);
        let back = Settings::load(&dir);
        assert_eq!(back, s);
        assert!(binding::uses_letters(&back.controllers["serial:98b6e9a1c2d3"].active().bindings));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_native_controller_survives_a_save() {
        use open_controller_core::profile::Edit;
        let dir = std::env::temp_dir().join(format!("oc-settings-native-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut s = Settings::default();
        s.controllers.entry("model:054c:0ce6".into()).or_default().apply(Edit::Native(true));
        s.save(&dir);
        let back = Settings::load(&dir);
        assert!(back.controllers["model:054c:0ce6"].native);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
