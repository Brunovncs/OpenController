//! A Flydigi pad as OpenController reads and writes it beside SDL: an older pad's own report
//! ([`V1Reader`]) or an Apex 5's device, and what it writes to either from the pad's writer thread.

use super::trigger::Command;
use super::writer::{Wire, Writer};
use super::{Kind, Port, V1Reader, air_rate};
use crate::mapping::PadState;
use crate::side::{self, Ctx, Out, Polled, SideReader};
use std::thread::JoinHandle;
use std::time::Instant;

/// What the engine knows of a Flydigi pad beside its reader, and of the other listing of its one
/// pad.
#[derive(Default)]
pub(crate) struct Link {
    /// Which Flydigi pad it is, once SDL or the pad said.
    pub kind: Option<Kind>,
    /// One of the two listings of a receiver's one pad (`LISTED_TWICE`), or a newer pad's XInput
    /// listing beside SDL's own. Both read the pad's own report, so only the one driving the slot
    /// puts it in its state and sends trigger effects: the silent one would otherwise take the slot
    /// over with its sticks at rest.
    pub twin: bool,
    /// Whether its own Flydigi report goes into its state: always but for the twin not driving.
    pub takes_report: bool,
    /// Its state as SDL alone read it, before its own report went in: what tells which twin the
    /// player uses, as the report reaches both.
    pub sdl_state: PadState,
    /// A Flydigi pad in its 360 mode being told to switch to Android: since when, and the step of
    /// `ANDROID_KNOCK` to send next.
    pub knock: Option<(Instant, usize)>,
}

enum Handle {
    V1(V1Reader),
    /// Only written to.
    V2,
}

/// A Flydigi pad's own handle and its writer thread.
pub(crate) struct Side {
    handle: Handle,
    writer: Writer,
}

impl Side {
    /// An older pad's own report, read here and written to from its writer.
    pub fn v1(r: V1Reader) -> Side {
        let writer = Writer::start(r.port().cloned(), Wire::V1);
        Side { handle: Handle::V1(r), writer }
    }

    /// An Apex 5's device, for its triggers.
    pub fn v2(port: Port) -> Side {
        Side { handle: Handle::V2, writer: Writer::start(Some(port), Wire::V2) }
    }
}

impl SideReader for Side {
    fn kind(&self) -> side::Kind {
        match self.handle {
            Handle::V1(_) => side::Kind::FlydigiV1,
            Handle::V2 => side::Kind::FlydigiV2,
        }
    }

    /// An older pad's report: its battery, and an Apex 2's triggers, extra buttons and air mouse.
    /// SDL tells of a new report only when something it reads changes, so a trigger or C pressed
    /// alone would otherwise never be forwarded. A pad SDL did not name says which it is here.
    fn poll(&mut self, cx: &Ctx, now: Instant) -> Polled {
        let Handle::V1(r) = &mut self.handle else { return Polled::default() };
        let read = r.read(now);
        // Opened again or lost by that read.
        self.writer.set_port(r.port());
        if r.ask_again(now) {
            self.writer.ask();
        }
        Polled { input: read.input || read.motion && cx.gyro_on, power: r.power(), model: r.info.map(|i| (i.model, r.receiver)) }
    }

    fn apply(&self, cx: &Ctx, state: &mut PadState, now: Instant) {
        if let Handle::V1(r) = &self.handle
            && cx.apex2
            && cx.takes_report
        {
            r.apply(state, now);
        }
    }

    /// An Apex 2's air mouse: no accelerometer, and nothing to tilt by. The silent twin of a
    /// receiver stays still, as its sticks do.
    fn motion(&mut self, cx: &Ctx, _: Instant) -> Option<side::Sensed> {
        let Handle::V1(r) = &self.handle else { return None };
        cx.apex2.then(|| side::Sensed { rate: Some(if cx.takes_report { air_rate(r.air) } else { [0.; 3] }), accel: None })
    }

    fn drives_triggers(&self) -> bool {
        true
    }

    fn output(&mut self, out: Out) -> Option<bool> {
        match out {
            Out::Triggers(wanted) => self.writer.want(wanted),
            Out::Quiet => self.writer.forget(),
        }
        self.writer.took()
    }

    fn describe(&self) -> Option<String> {
        let Handle::V1(r) = &self.handle else { return None };
        Some(format!("last right {} down {}, taken as 1 °/s a unit; the pad said {:?}", r.air.0, r.air.1, r.info))
    }

    fn close(self: Box<Self>, retry: bool) -> Option<JoinHandle<()>> {
        self.writer.close(retry)
    }
}

/// The effects both triggers should have: a game mod's over the Lab's, side by side.
pub(crate) fn wanted(mods: [Option<Command>; 2], lab: [crate::lab::TriggerEffect; 2]) -> [Command; 2] {
    let lab = lab.map(Command::from_effect);
    [0, 1].map(|i| mods[i].unwrap_or(lab[i]))
}
