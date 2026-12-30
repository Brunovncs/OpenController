//! What users' reports showed of their controllers, one entry each in `reports.json`, and what
//! OpenController must make of it now: the name, the kind, the connection and the layout. A change
//! that breaks a controller somebody already uses fails here, with nobody plugging it in.
//!
//! Three tests go through the entries: the ones below, `engine::replay` (the whole engine meets
//! each controller) and `sdl` (the layout SDL finds for it, on the system it was reported from).

use crate::device::Link;
use crate::extras::Family;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reported {
    pub what: String,
    /// `windows`, `linux` or `macos`.
    pub os: String,
    /// `vvvv:pppp`.
    pub id: String,
    pub guid: String,
    /// What SDL called it.
    pub name: String,
    /// Its device path, with no address or serial in it.
    pub path: String,
    /// What SDL says of the connection: `wired`, `wireless` or `unknown`.
    pub connection: String,
    pub axes: u8,
    pub buttons: u8,
    pub hats: u8,
    pub expect: Expect,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expect {
    pub name: String,
    pub family: Family,
    pub link: Link,
    /// Left to games as it is, with no virtual controller.
    pub native: bool,
    /// SDL's fields in alphabetical order, or `none` when its list has no line for it: then Linux may
    /// still get one from the kernel, and elsewhere its owner maps it.
    pub layout: String,
    /// Fields of `layout` that name a part this controller does not have, with nothing better known.
    #[serde(default)]
    pub known_wrong: Vec<String>,
}

impl Reported {
    pub fn ids(&self) -> (u16, u16) {
        let (v, p) = self.id.split_once(':').expect("vvvv:pppp");
        (u16::from_str_radix(v, 16).unwrap(), u16::from_str_radix(p, 16).unwrap())
    }

    /// It was reported from the system this was built for.
    pub fn is_here(&self) -> bool {
        self.os == std::env::consts::OS
    }
}

pub fn reports() -> Vec<Reported> {
    serde_json::from_str(include_str!("reports.json")).expect("reports.json")
}

/// A mapping's parts and what they read, in alphabetical order, without what says whose it is.
pub fn fields(mapping: &str) -> String {
    let about = ["platform:", "crc:", "type:", "face:", "hint:", "sdk"];
    let mut f: Vec<&str> = mapping.split(',').skip(2).filter(|p| !p.is_empty() && !about.iter().any(|a| p.starts_with(a))).collect();
    f.sort_unstable();
    f.join(",")
}

/// Fields of a layout that read an axis, button or hat the controller does not have.
pub fn out_of_reach(r: &Reported, layout: &str) -> Vec<String> {
    let has = |input: &str| {
        let input = input.trim_start_matches(['+', '-']);
        let count = match input.as_bytes().first() {
            Some(b'a') => r.axes,
            Some(b'b') => r.buttons,
            Some(b'h') => r.hats,
            _ => return false,
        };
        let digits = input[1..].split(['.', '~']).next().unwrap_or_default();
        digits.parse::<u8>().is_ok_and(|n| n < count)
    };
    layout.split(',').filter(|f| f.split_once(':').is_none_or(|(_, input)| !has(input))).map(str::to_string).collect()
}

/// Every reported controller of this system whose layout is not the one expected, with `mapping`
/// giving SDL's for a GUID. SDL's list of mappings is not safe from two threads: call it only from
/// the test in `sdl.rs` that has the list to itself.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub fn wrong_layouts(reports: &[Reported], mapping: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let mut bad = Vec::new();
    // Xbox controllers read through XInput all have SDL's one layout, set up only as SDL starts.
    for r in reports.iter().filter(|r| r.is_here() && !r.path.starts_with("XInput#")) {
        let got = mapping(&r.guid).map_or("none".into(), |m| fields(&m));
        if got != r.expect.layout {
            bad.push(format!("{} ({}):\n  got  {got}\n  want {}", r.what, r.id, r.expect.layout));
        }
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_only_read_what_the_controller_has() {
        for r in reports() {
            if r.expect.layout == "none" {
                continue;
            }
            assert_eq!(out_of_reach(&r, &r.expect.layout), r.expect.known_wrong, "{} ({})", r.what, r.id);
        }
    }

    #[test]
    fn entries_hold_together_and_name_nobody() {
        let reports = reports();
        assert!(reports.len() >= 18);
        for r in &reports {
            assert!(["windows", "linux", "macos"].contains(&r.os.as_str()), "{}", r.what);
            let (v, p) = r.ids();
            // The GUID holds the ids too, each with its low byte first.
            let in_guid = |at: usize| u16::from_str_radix(&r.guid[at..at + 4], 16).unwrap().swap_bytes();
            assert_eq!((in_guid(8), in_guid(16)), (v, p), "{}", r.what);
            let sorted = fields(&format!("guid,name,{}", r.expect.layout));
            assert_eq!(sorted, r.expect.layout, "{}: not in order", r.what);
            assert!(!r.path.contains("Users") && !r.path.contains("home"), "{}", r.what);
        }
    }

    /// The check finds what it is for: the right stick turned a quarter, as the Twin USB Joystick
    /// had it for a month, and a layout made for a pad with more buttons.
    #[test]
    fn a_wrong_layout_is_caught() {
        let mut r = reports().into_iter().find(|r| r.id == "2563:0555").unwrap();
        r.os = std::env::consts::OS.into();
        let right = format!("guid,name,{}", r.expect.layout);
        let turned = right.replace("rightx:a2", "rightx:a9").replace("righty:a3", "righty:a2").replace("a9", "a3");
        assert!(turned != right);
        let one = std::slice::from_ref(&r);
        assert!(wrong_layouts(one, |_| Some(right.clone())).is_empty());
        assert_eq!(wrong_layouts(one, |_| Some(turned.clone())).len(), 1);
        assert_eq!(wrong_layouts(one, |_| None).len(), 1);
        assert_eq!(out_of_reach(&r, "a:b11,b:b12,dpup:h0.1,leftx:a4,lefty:a3~,x:+a0"), ["b:b12", "leftx:a4"]);
    }
}
