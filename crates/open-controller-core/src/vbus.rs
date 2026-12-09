//! The virtual controller bus as the engine and the plug thread use it: the system's
//! ([`platform::Bus`]), or in tests a stand-in that records what games would have been shown.

use crate::mapping::XusbReport;
use crate::platform::{self, Bus, BusError, Feedback, Io, Report};
use crate::profile::Output;
use crossbeam_channel::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;

pub(crate) enum VBus {
    Real(Arc<Bus>),
    #[cfg(test)]
    Fake(Arc<fake::Recorder>),
}

impl VBus {
    /// Plugs in a virtual controller of the kind asked for; its serial on the bus.
    pub fn plug(&self, io: &mut Io, output: Output) -> Result<u32, BusError> {
        match self {
            VBus::Real(b) => platform::plug(b, io, output),
            #[cfg(test)]
            VBus::Fake(f) => Ok(f.plug(output)),
        }
    }

    pub fn unplug(&self, io: &mut Io, serial: u32) -> Result<(), u32> {
        match self {
            VBus::Real(b) => b.unplug(io, serial),
            #[cfg(test)]
            VBus::Fake(f) => {
                f.unplug(serial);
                Ok(())
            }
        }
    }

    pub fn submit(&self, io: &mut Io, serial: u32, report: &Report) -> Result<(), u32> {
        match self {
            VBus::Real(b) => platform::submit(b, io, serial, report),
            #[cfg(test)]
            VBus::Fake(f) => {
                f.submit(serial, *report);
                Ok(())
            }
        }
    }

    /// Starts the thread that passes on the rumble a game asks of a virtual controller.
    pub fn listen(&self, serial: u32, output: Output, tx: Sender<Feedback>) -> Option<JoinHandle<()>> {
        match self {
            VBus::Real(b) => Some(platform::listen(b, serial, output, tx)),
            #[cfg(test)]
            VBus::Fake(_) => None,
        }
    }

    pub fn cancel_all(&self) {
        match self {
            VBus::Real(b) => b.cancel_all(),
            #[cfg(test)]
            VBus::Fake(_) => {}
        }
    }

    /// The bus driver's version, as its maker numbers it.
    pub fn version(&self) -> Option<String> {
        match self {
            VBus::Real(b) => platform::bus_version(b),
            #[cfg(test)]
            VBus::Fake(_) => None,
        }
    }

    /// Why a bus that worked stopped working; `None` while it works.
    pub fn lost(&self) -> Option<String> {
        match self {
            VBus::Real(b) => platform::bus_lost(b),
            #[cfg(test)]
            VBus::Fake(_) => None,
        }
    }

    /// The XInput slot that shows `marker`, where games look for controllers (Windows).
    pub fn find_player(&self, marker: &XusbReport) -> Option<u8> {
        match self {
            VBus::Real(_) => xinput_find(marker),
            #[cfg(test)]
            VBus::Fake(f) => f.find(marker),
        }
    }

    /// Whether XInput has a slot no controller holds.
    pub fn has_free_slot(&self) -> bool {
        match self {
            VBus::Real(_) => xinput_has_free_slot(),
            #[cfg(test)]
            VBus::Fake(f) => f.has_free_slot(),
        }
    }
}

#[cfg(windows)]
fn xinput_find(marker: &XusbReport) -> Option<u8> {
    crate::xinput::find(marker)
}

#[cfg(not(windows))]
fn xinput_find(_: &XusbReport) -> Option<u8> {
    None
}

#[cfg(windows)]
fn xinput_has_free_slot() -> bool {
    crate::xinput::has_free_slot()
}

#[cfg(not(windows))]
fn xinput_has_free_slot() -> bool {
    false
}

/// A bus that keeps what it was asked, and gives its controllers XInput slots as Windows does:
/// the first free one, read back by the report a controller shows.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::{Condvar, Mutex, PoisonError};

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Event {
        Plugged(u32, Output),
        Report(u32, Report),
        Unplugged(u32),
    }

    /// A virtual controller plugged in: its serial, XInput slot and last report.
    struct Pad {
        serial: u32,
        slot: Option<u8>,
        last: Option<Report>,
    }

    #[derive(Default)]
    struct Inner {
        serials: u32,
        events: Vec<Event>,
        pads: Vec<Pad>,
    }

    #[derive(Default)]
    pub struct Recorder {
        inner: Mutex<Inner>,
        /// Plugs wait while it is set, as a bus slow to answer keeps them.
        hold: (Mutex<bool>, Condvar),
    }

    impl Recorder {
        fn inner(&self) -> std::sync::MutexGuard<'_, Inner> {
            self.inner.lock().unwrap_or_else(PoisonError::into_inner)
        }

        /// Keeps the plugs asked for from finishing, or lets them.
        pub fn hold(&self, on: bool) {
            *self.hold.0.lock().unwrap_or_else(PoisonError::into_inner) = on;
            self.hold.1.notify_all();
        }

        pub fn held(&self) -> bool {
            *self.hold.0.lock().unwrap_or_else(PoisonError::into_inner)
        }

        pub(super) fn plug(&self, output: Output) -> u32 {
            let held = self.hold.0.lock().unwrap_or_else(PoisonError::into_inner);
            drop(self.hold.1.wait_while(held, |h| *h).unwrap_or_else(PoisonError::into_inner));
            let mut i = self.inner();
            i.serials += 1;
            let serial = i.serials;
            let slot = (output == Output::Xbox360).then(|| (0..4).find(|s| !i.pads.iter().any(|p| p.slot == Some(*s)))).flatten();
            i.pads.push(Pad { serial, slot, last: None });
            i.events.push(Event::Plugged(serial, output));
            serial
        }

        pub(super) fn unplug(&self, serial: u32) {
            let mut i = self.inner();
            i.pads.retain(|p| p.serial != serial);
            i.events.push(Event::Unplugged(serial));
        }

        pub(super) fn submit(&self, serial: u32, report: Report) {
            let mut i = self.inner();
            if let Some(p) = i.pads.iter_mut().find(|p| p.serial == serial) {
                p.last = Some(report);
            }
            i.events.push(Event::Report(serial, report));
        }

        pub(super) fn find(&self, marker: &XusbReport) -> Option<u8> {
            self.inner().pads.iter().find(|p| p.last == Some(Report::Xusb(*marker))).and_then(|p| p.slot)
        }

        pub(super) fn has_free_slot(&self) -> bool {
            self.inner().pads.iter().filter(|p| p.slot.is_some()).count() < 4
        }

        /// Everything asked of it, in order.
        pub fn events(&self) -> Vec<Event> {
            self.inner().events.clone()
        }

        /// The serials of the controllers plugged in now, in the order they were.
        pub fn plugged(&self) -> Vec<u32> {
            self.inner().pads.iter().map(|p| p.serial).collect()
        }

        /// What a controller plugged in now shows.
        pub fn shows(&self, serial: u32) -> Option<Report> {
            self.inner().pads.iter().find(|p| p.serial == serial).and_then(|p| p.last)
        }
    }
}
