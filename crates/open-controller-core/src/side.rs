//! What OpenController reads from a controller beside SDL, through a handle of its own: the
//! reports and writes SDL leaves out. A Flydigi pad's own report and triggers ([`crate::flydigi`]),
//! a DualShock 3's motion ([`crate::ds3`]) and a handheld PC's own buttons ([`crate::handheld`])
//! each come through one [`SideReader`] the engine holds with the controller, so the engine asks
//! them the same few things at the same points of a pass.

use crate::device::Power;
use crate::flydigi::trigger::Command;
use crate::mapping::PadState;
use std::thread::JoinHandle;
use std::time::Instant;

/// Which reader it is, for what only one of them answers (a report on the controller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// An older Flydigi pad's own report, on the cable or its receiver.
    FlydigiV1,
    /// An Apex 5's device, for its triggers.
    FlydigiV2,
    /// A DualShock 3's motion.
    Sixaxis,
    /// A handheld PC's own buttons, for its built-in controller.
    Handheld,
}

/// What the engine says of the controller as a reader works.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Ctx {
    /// Read as a Flydigi Apex 2, whose triggers and extra buttons SDL reads wrong.
    pub apex2: bool,
    /// Its own report goes into its state: always but for a receiver's listing that does not
    /// drive its slot.
    pub takes_report: bool,
    /// Games read it directly: a handheld's built-in controller.
    pub native: bool,
    /// Its gyro's reports are on.
    pub gyro_on: bool,
    /// The up and down and sideways tilt is worked out from the accelerometer.
    pub tilt: bool,
}

/// What a reader took in since the last pass.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Polled {
    /// The controller has something new to forward.
    pub input: bool,
    /// The battery, as the controller told it.
    pub power: Option<Power>,
    /// A Flydigi pad said which model it is, and whether it is on its receiver.
    pub model: Option<(u8, bool)>,
}

/// The motion a reader read in place of SDL's: the gyro in radians per second and the
/// accelerometer in m/s².
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sensed {
    pub rate: Option<[f32; 3]>,
    pub accel: Option<[f32; 3]>,
}

/// What a reader is asked to send.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Out {
    /// The effects a Flydigi pad's triggers should have, left and right.
    Triggers([Command; 2]),
    /// Another listing of the pad drives its triggers: this one sends nothing.
    Quiet,
}

pub(crate) trait SideReader {
    fn kind(&self) -> Kind;

    /// Takes in what the device sent since the last pass, without waiting.
    fn poll(&mut self, cx: &Ctx, now: Instant) -> Polled;

    /// Puts what it read in the state SDL gave.
    fn apply(&self, cx: &Ctx, state: &mut PadState, now: Instant);

    /// The motion it reads in place of SDL's, while the gyro is on; `None` leaves SDL's.
    fn motion(&mut self, _cx: &Ctx, _now: Instant) -> Option<Sensed> {
        None
    }

    /// The controller's sensors were turned on or off: nothing read before counts.
    fn reset_motion(&mut self) {}

    /// Whether it sends a Flydigi pad's trigger effects.
    fn drives_triggers(&self) -> bool {
        false
    }

    /// Sends what it is asked to, away from the input thread. Whether the controller took the
    /// last thing sent, once it is known.
    fn output(&mut self, _out: Out) -> Option<bool> {
        None
    }

    /// What it knows of the controller, for a report on it.
    fn describe(&self) -> Option<String> {
        None
    }

    /// Lets go of the controller, undoing what it set that would outlast it: with `retry`, a
    /// refused write is tried once more. A thread still finishing that, to wait for.
    fn close(self: Box<Self>, _retry: bool) -> Option<JoinHandle<()>> {
        None
    }
}
