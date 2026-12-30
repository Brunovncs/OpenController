//! The core of OpenController: the engine that reads every connected controller through SDL 3
//! and presents each one to games as a virtual Xbox 360 controller (ViGEmBus on Windows, or the
//! experimental VIIPER, and uinput on Linux), hiding the original (HidHide, an evdev grab), and the protocol between the
//! resident process and the window. On macOS, which lets no program create controllers, it
//! types keys for extra buttons and sets lights. What differs between systems sits behind
//! `cfg` in [`platform`] and its modules; the mapping, device and roster logic is plain Rust and
//! tested on its own.

// Printing reaches no one in a release build on Windows: `oc_log!` writes to the log instead.
#![cfg_attr(not(test), deny(clippy::print_stdout, clippy::print_stderr))]

pub mod binding;
mod desktop;
pub mod device;
pub mod ds3;
pub mod ds4;
pub mod dsu;
pub mod extras;
pub mod flydigi;
pub mod i18n;
pub mod lab;
pub mod log;
pub mod mapping;
mod microphone;
pub mod models;
pub mod motion;
pub mod net;
pub mod number;
pub mod paths;
pub mod profile;
pub mod rating;
pub mod report;
pub mod rings;
pub mod roster;
pub mod trigger_effect;
pub mod unlisted;
pub mod wheel;

mod engine;
pub mod handheld;
mod hiding;
pub mod hidtap;
mod input;
pub mod instance;
pub mod ipc;
pub mod keyboard;
pub mod learn;
pub mod platform;
mod plug;
pub mod proc;
pub mod rt;
pub mod sdl;
mod side;
#[cfg(test)]
mod testbench;
pub mod update;
mod vbus;
pub mod wire;

#[cfg(windows)]
pub mod bluetooth;
#[cfg(windows)]
mod bus;
#[cfg(windows)]
pub mod devnode;
#[cfg(windows)]
pub mod drivers;
#[cfg(windows)]
pub mod hidhide;
#[cfg(windows)]
pub mod vigem;
#[cfg(windows)]
pub mod viiper;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub mod xinput;
#[cfg(windows)]
pub use win::Handle;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;

pub use engine::{Command, Config, Driver, Engine, GRACE, Live, LivePad, PadKey, PadView, Role, Snapshot};

/// The app's id: its data folder's name, the instance and pipe names' start, the desktop entry's
/// and the Wayland app id.
pub const APP_ID: &str = "io.github.brunovncs.open-controller";
