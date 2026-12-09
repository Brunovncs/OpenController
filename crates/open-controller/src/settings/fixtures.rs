//! Every release that changed what `settings.json` holds left a file in `tests/settings`, as
//! that release wrote it, with every field set. Each must read as it is, with nothing set aside
//! or dropped, and save back what it held. `unreleased.json` holds what this version writes that
//! no release has shipped yet, and takes the version's name when it is released.

use super::{FILE_NAME, Settings};
use serde_json::Value;
use std::path::PathBuf;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/settings");
const UNRELEASED: &str = "unreleased";

/// The files by version, oldest first, `unreleased` last.
fn fixtures() -> Vec<(String, PathBuf)> {
    let mut all: Vec<(String, PathBuf)> = std::fs::read_dir(DIR)
        .expect("tests/settings")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), p))
        .collect();
    let order = |name: &str| -> Vec<u64> {
        if name == UNRELEASED { vec![u64::MAX] } else { name.split('.').map(|n| n.parse().expect("named after its version")).collect() }
    };
    all.sort_by_key(|(name, _)| order(name));
    all
}

/// Every key and value of `old` is in `new` as it was: `new` may only add.
fn kept(old: &Value, new: &Value, at: &str) -> Result<(), String> {
    match (old, new) {
        (Value::Object(a), Value::Object(b)) => a
            .iter()
            .try_for_each(|(k, v)| b.get(k).ok_or_else(|| format!("{at}/{k} was dropped")).and_then(|w| kept(v, w, &format!("{at}/{k}")))),
        (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
            a.iter().zip(b).enumerate().try_for_each(|(i, (v, w))| kept(v, w, &format!("{at}/{i}")))
        }
        _ if old == new => Ok(()),
        _ => Err(format!("{at} was {old}, is now {new}")),
    }
}

#[test]
fn every_releases_settings_carry_over() {
    let all = fixtures();
    assert!(all.iter().any(|(n, _)| n == "0.9.6"), "the files are there: {all:?}");
    for (i, (name, path)) in all.iter().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let fixture: Value = serde_json::from_slice(&bytes).unwrap();
        if let Err(e) = serde_json::from_slice::<Settings>(&bytes) {
            panic!("{name}: does not read as a whole, so it would be salvaged: {e}");
        }
        let dir = std::env::temp_dir().join(format!("oc-settings-release-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(FILE_NAME), &bytes).unwrap();
        let s = Settings::load(&dir);
        assert!(!dir.join(format!("{FILE_NAME}.bad")).exists(), "{name}: set aside as unreadable");
        assert!(s.extra.is_empty(), "{name}: fields this version no longer knows: {:?}", s.extra);
        for (store, p) in &s.controllers {
            assert!(p.extra.is_empty(), "{name}: {store}: fields this version no longer knows: {:?}", p.extra);
            for q in &p.list {
                assert!(q.extra.is_empty(), "{name}: {store}: fields this version no longer knows: {:?}", q.extra);
            }
        }
        s.save(&dir);
        let saved: Value = serde_json::from_slice(&std::fs::read(dir.join(FILE_NAME)).unwrap()).unwrap();
        if let Err(e) = kept(&fixture, &saved, "") {
            panic!("{name}: {e}");
        }
        assert_eq!(Settings::load(&dir), s, "{name}: saved and read again");
        // The newest file holds everything this version writes, or a type changed without one.
        if i == all.len() - 1 {
            assert_eq!(saved, fixture, "{name}: settings.json holds more than tests/settings has: add it to {UNRELEASED}.json");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
