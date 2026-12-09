//! What the engine reads controllers through: SDL ([`crate::sdl`]) when it runs, and a scripted
//! stand-in in tests, which replay what controllers did through the same engine code. Only the
//! calls the engine makes are here, one to one with SDL's.

use crate::device::{Form, PadType, Power, SdlConnection};
use crate::extras::Features;
use crate::mapping::{PadState, RawInput};
use crate::report::Facts;
use crate::sdl::{Event, Gamepad, Joystick, Sdl};

/// Where controllers come and go, and are opened.
pub(crate) trait InputSource {
    fn poll(&self) -> Option<Event>;
    fn open(&self, id: u32) -> Option<Box<dyn Pad>>;
    fn is_gamepad(&self, id: u32) -> bool;
    fn joystick_info(&self, id: u32) -> (String, u16, u16);
    fn joystick_form(&self, id: u32) -> Form;
    fn joystick_path(&self, id: u32) -> String;
    fn joystick_guid(&self, id: u32) -> String;
    fn open_joystick(&self, id: u32) -> Option<Box<dyn Stick>>;
    fn joystick_facts(&self, id: u32) -> Facts;
    fn add_mapping(&self, line: &str) -> bool;
    fn split_joycons(&self, on: bool);
    fn joycons(&self) -> Vec<(bool, String)>;
}

/// An open gamepad: see [`Gamepad`] for each.
pub(crate) trait Pad {
    fn read(&self, out: &mut PadState);
    fn read_raw(&self, out: &mut RawInput) -> bool;
    fn name(&self) -> String;
    fn vendor(&self) -> u16;
    fn product(&self) -> u16;
    fn serial(&self) -> Option<String>;
    fn path(&self) -> String;
    fn pad_type(&self) -> PadType;
    fn form(&self) -> Form;
    fn connection(&self) -> SdlConnection;
    fn power(&self) -> Power;
    fn flydigi_type(&self) -> Option<u8>;
    fn has_button(&self, b: u32) -> bool;
    fn features(&self) -> Features;
    fn facts(&self) -> Facts;
    fn set_sensors(&self, gyro: bool, accel: bool) -> Result<(), String>;
    fn accel(&self) -> Option<[f32; 3]>;
    fn gyro(&self) -> Option<[f32; 3]>;
    fn gyro_enabled(&self) -> bool;
    fn rumble(&self, low: u16, high: u16, ms: u32);
    fn rumble_triggers(&self, left: u16, right: u16, ms: u32);
    fn set_player(&self, index: i32);
    fn player(&self) -> Option<u8>;
    fn extend_mapping(&self, fields: &str);
    fn set_led(&self, color: [u8; 3]);
    fn set_ds4_light(&self, color: [u8; 3], low: u16, high: u16);
    fn trigger_effect(&self, effects: [crate::lab::TriggerEffect; 2]) -> Result<(), String>;
}

/// An open joystick without a gamepad layout.
pub(crate) trait Stick {
    fn read(&self, out: &mut RawInput) -> bool;
}

impl InputSource for Sdl {
    fn poll(&self) -> Option<Event> {
        Sdl::poll(self)
    }
    fn open(&self, id: u32) -> Option<Box<dyn Pad>> {
        Sdl::open(self, id).map(|p| Box::new(p) as _)
    }
    fn is_gamepad(&self, id: u32) -> bool {
        Sdl::is_gamepad(self, id)
    }
    fn joystick_info(&self, id: u32) -> (String, u16, u16) {
        Sdl::joystick_info(self, id)
    }
    fn joystick_form(&self, id: u32) -> Form {
        Sdl::joystick_form(self, id)
    }
    fn joystick_path(&self, id: u32) -> String {
        Sdl::joystick_path(self, id)
    }
    fn joystick_guid(&self, id: u32) -> String {
        Sdl::joystick_guid(self, id)
    }
    fn open_joystick(&self, id: u32) -> Option<Box<dyn Stick>> {
        Sdl::open_joystick(self, id).map(|j| Box::new(j) as _)
    }
    fn joystick_facts(&self, id: u32) -> Facts {
        Sdl::joystick_facts(self, id)
    }
    fn add_mapping(&self, line: &str) -> bool {
        Sdl::add_mapping(self, line)
    }
    fn split_joycons(&self, on: bool) {
        Sdl::split_joycons(self, on)
    }
    fn joycons(&self) -> Vec<(bool, String)> {
        Sdl::joycons(self)
    }
}

impl Pad for Gamepad {
    fn read(&self, out: &mut PadState) {
        Gamepad::read(self, out)
    }
    fn read_raw(&self, out: &mut RawInput) -> bool {
        Gamepad::read_raw(self, out)
    }
    fn name(&self) -> String {
        Gamepad::name(self)
    }
    fn vendor(&self) -> u16 {
        Gamepad::vendor(self)
    }
    fn product(&self) -> u16 {
        Gamepad::product(self)
    }
    fn serial(&self) -> Option<String> {
        Gamepad::serial(self)
    }
    fn path(&self) -> String {
        Gamepad::path(self)
    }
    fn pad_type(&self) -> PadType {
        Gamepad::pad_type(self)
    }
    fn form(&self) -> Form {
        Gamepad::form(self)
    }
    fn connection(&self) -> SdlConnection {
        Gamepad::connection(self)
    }
    fn power(&self) -> Power {
        Gamepad::power(self)
    }
    fn flydigi_type(&self) -> Option<u8> {
        Gamepad::flydigi_type(self)
    }
    fn has_button(&self, b: u32) -> bool {
        Gamepad::has_button(self, b)
    }
    fn features(&self) -> Features {
        Gamepad::features(self)
    }
    fn facts(&self) -> Facts {
        Gamepad::facts(self)
    }
    fn set_sensors(&self, gyro: bool, accel: bool) -> Result<(), String> {
        Gamepad::set_sensors(self, gyro, accel)
    }
    fn accel(&self) -> Option<[f32; 3]> {
        Gamepad::accel(self)
    }
    fn gyro(&self) -> Option<[f32; 3]> {
        Gamepad::gyro(self)
    }
    fn gyro_enabled(&self) -> bool {
        Gamepad::gyro_enabled(self)
    }
    fn rumble(&self, low: u16, high: u16, ms: u32) {
        Gamepad::rumble(self, low, high, ms)
    }
    fn rumble_triggers(&self, left: u16, right: u16, ms: u32) {
        Gamepad::rumble_triggers(self, left, right, ms)
    }
    fn set_player(&self, index: i32) {
        Gamepad::set_player(self, index)
    }
    fn player(&self) -> Option<u8> {
        Gamepad::player(self)
    }
    fn extend_mapping(&self, fields: &str) {
        Gamepad::extend_mapping(self, fields)
    }
    fn set_led(&self, color: [u8; 3]) {
        Gamepad::set_led(self, color)
    }
    fn set_ds4_light(&self, color: [u8; 3], low: u16, high: u16) {
        Gamepad::set_ds4_light(self, color, low, high)
    }
    fn trigger_effect(&self, effects: [crate::lab::TriggerEffect; 2]) -> Result<(), String> {
        Gamepad::trigger_effect(self, effects)
    }
}

impl Stick for Joystick {
    fn read(&self, out: &mut RawInput) -> bool {
        Joystick::read(self, out)
    }
}
