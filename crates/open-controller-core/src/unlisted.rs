//! Controllers taken off the window's list. Only the list changes: each stays the player it is,
//! and games go on reading it. Not to be confused with hiding a controller from games.

use crate::binding::store_key;
use crate::device::Identity;
use crate::wire::{PadView, Role};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Devices that say they are joysticks and are not: the virtual touch screens of the vmulti
/// driver, one for each of the four Wii Remotes Touchmote makes a pointer of.
const NOT_CONTROLLERS: [(u16, u16); 4] = [(0x001F, 0xBA1C), (0x002F, 0xBA2C), (0x003F, 0xBA3C), (0x004F, 0xBA4C)];

/// What the person chose for each controller, by [`key`]: off the list, or back on it for one
/// that starts off it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Unlisted(BTreeMap<String, bool>);

impl Unlisted {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn has(&self, pad: &PadView) -> bool {
        self.0.get(&key(pad)).copied().unwrap_or_else(|| starts_off(pad))
    }

    /// Takes the controllers of a key off the list, or puts them back.
    pub fn set(&mut self, key: String, off: bool) {
        if off || NOT_CONTROLLERS.iter().any(|&(v, p)| key == model_key(v, p)) {
            self.0.insert(key, off);
        } else {
            self.0.remove(&key);
        }
    }
}

/// What a controller is remembered by: where its settings are kept, or its model when it has
/// none. Without a serial, two of the same model are one.
pub fn key(pad: &PadView) -> String {
    match pad.store.as_ref().or(pad.name_store.as_ref()) {
        Some(store) => store.clone(),
        None if (pad.vendor, pad.product) == (0, 0) => format!("guid:{}", pad.guid),
        None => model_key(pad.vendor, pad.product),
    }
}

/// Whether it is off the list until the person puts it there. Never once its owner mapped it.
pub fn starts_off(pad: &PadView) -> bool {
    pad.role == Role::Unmapped && NOT_CONTROLLERS.contains(&(pad.vendor, pad.product))
}

fn model_key(vendor: u16, product: u16) -> String {
    store_key(&Identity::Path(String::new()), vendor, product)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::PadKey;

    fn pad(vendor: u16, product: u16, role: Role) -> PadView {
        PadView {
            lab_status: Default::default(),
            microphone_muted: None,
            key: PadKey::Device(1),
            name: "Pad".into(),
            brand: crate::device::Brand::Other,
            links: Vec::new(),
            power: crate::device::Power::Unknown,
            role,
            hidden: false,
            input: Default::default(),
            gyro: None,
            aim: (0, 0),
            gyro_on: false,
            can_power_off: false,
            vendor,
            product,
            family: crate::extras::Family::Other,
            art: crate::extras::Art::Offset,
            form: Default::default(),
            raw: None,
            extras: Vec::new(),
            features: Default::default(),
            hint: None,
            store: None,
            name_store: None,
            guid: String::new(),
            listed_mapping: false,
            own_mapping: false,
            rings: None,
            profiles: Default::default(),
            in_use: 0,
        }
    }

    #[test]
    fn one_taken_off_the_list_stays_off_under_a_new_key() {
        let mut u = Unlisted::default();
        let mut p = pad(0x054C, 0x0CE6, Role::Virtual { player: Some(0) });
        p.store = Some("serial:a".into());
        assert!(!u.has(&p));
        u.set(key(&p), true);
        p.key = PadKey::Slot(9);
        p.role = Role::KeptNative;
        assert!(u.has(&p), "plugged in again");
        let mut other = p.clone();
        other.store = Some("serial:b".into());
        assert!(!u.has(&other), "another of the same model, told apart by its serial");
        u.set(key(&p), false);
        assert!(!u.has(&p) && u.is_empty(), "back on the list, nothing is left to save");
    }

    #[test]
    fn a_controller_games_read_directly_and_one_with_no_layout_are_remembered_too() {
        let mut u = Unlisted::default();
        let mut xbox = pad(0x045E, 0x02FF, Role::Native { player: Some(0) });
        xbox.name_store = Some("model:045e:02ff".into());
        let stick = pad(0x044F, 0xB10A, Role::Unmapped);
        u.set(key(&xbox), true);
        assert!(u.has(&xbox) && !u.has(&stick));
        u.set(key(&stick), true);
        assert!(u.has(&stick));
        // No ids: told apart by the GUID, not all taken for the same one.
        let (mut a, mut b) = (pad(0, 0, Role::Unmapped), pad(0, 0, Role::Unmapped));
        (a.guid, b.guid) = ("a".into(), "b".into());
        u.set(key(&a), true);
        assert!(u.has(&a) && !u.has(&b));
    }

    #[test]
    fn a_virtual_touch_screen_starts_off_the_list_and_can_be_put_on_it() {
        let mut u = Unlisted::default();
        let touch = pad(0x001F, 0xBA1C, Role::Unmapped);
        assert!(u.has(&touch));
        u.set(key(&touch), false);
        assert!(!u.has(&touch), "asked for");
        let back: Unlisted = serde_json::from_str(&serde_json::to_string(&u).unwrap()).unwrap();
        assert!(!back.has(&touch), "and remembered");
        u.set(key(&touch), true);
        assert!(u.has(&touch));
        // Mapped by its owner, it is a controller to them.
        let mut mapped = pad(0x001F, 0xBA1C, Role::Virtual { player: Some(0) });
        mapped.store = Some("model:001f:ba1c".into());
        assert!(!Unlisted::default().has(&mapped));
        let mut u = Unlisted::default();
        u.set(key(&mapped), true);
        assert!(u.has(&mapped), "and can be taken off by hand");
    }
}
