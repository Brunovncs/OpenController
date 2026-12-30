//! What OpenController writes to a Flydigi pad, from a thread of its own: its triggers' effects
//! and the question of which pad it is. A write waits for the pad, up to a second on Windows for
//! one that does not take it, and the input thread must never wait on one pad while every player's
//! input waits with it. Only the latest effect wanted is kept; the thread leaves Flydigi's gap
//! between two commands and tells the input thread whether the pad took each.

use super::trigger::{self, Command};
use super::{ASK_MODEL, Port};
use std::cell::Cell;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// The time Flydigi's app leaves between its two triggers' commands.
pub const TRIGGER_GAP: Duration = Duration::from_millis(100);
/// How often an effect is sent again while it is on, should the pad have been turned off and on.
pub const TRIGGER_RESEND: Duration = Duration::from_secs(5);
/// How long after a write the pad refused it is tried again. SDL finds these writes fail now and
/// then.
pub const TRIGGER_RETRY: Duration = Duration::from_secs(1);

/// What a Flydigi pad's triggers were told, left and right, and when; `None` while they were told
/// nothing, so the effect stored in the pad by Flydigi's app stays until there is one to send.
#[derive(Clone, Copy, Debug, Default)]
pub struct TriggersTold {
    told: [Option<(Command, Instant)>; 2],
    /// The last command sent, either side, and which: Flydigi's app waits this long between the
    /// two, and the other side goes first next time, so one changing often cannot starve it.
    wrote: Option<(Instant, usize)>,
    /// A side whose last write failed, and when to try it again.
    retry: [Option<Instant>; 2],
}

impl TriggersTold {
    /// The side to send next and what to send it, if any is due now.
    pub fn next(&self, wanted: [Command; 2], now: Instant) -> Option<(usize, Command)> {
        if self.wrote.is_some_and(|(w, _)| now.duration_since(w) < TRIGGER_GAP) {
            return None;
        }
        let first = self.wrote.map_or(0, |(_, side)| 1 - side);
        [first, 1 - first].into_iter().find_map(|side| {
            // A refused write only waits: what is due then is judged as ever, so a pad never
            // told anything is not told "off" either.
            if self.retry[side].is_some_and(|at| now < at) {
                return None;
            }
            let w = wanted[side];
            let due = match self.told[side] {
                None => !w.is_off(),
                Some((t, at)) => t != w || !w.is_off() && now.duration_since(at) >= TRIGGER_RESEND,
            };
            due.then_some((side, w))
        })
    }

    pub fn sent(&mut self, side: usize, c: Command, now: Instant) {
        self.told[side] = Some((c, now));
        self.wrote = Some((now, side));
        self.retry[side] = None;
    }

    /// The pad refused the write: tried again in a while, whatever is wanted then.
    pub fn failed(&mut self, side: usize, now: Instant) {
        self.wrote = Some((now, side));
        self.retry[side] = Some(now + TRIGGER_RETRY);
    }

    /// Whether an effect the pad was given may still be on.
    pub fn any_on(&self) -> bool {
        self.told.iter().flatten().any(|(c, _)| !c.is_off())
    }

    /// The first moment after `now` when [`TriggersTold::next`] may find something new due: the gap
    /// ending, a retry, a resend. `None` when only a new effect can.
    fn wake_at(&self, now: Instant) -> Option<Instant> {
        let gap = self.wrote.map(|(w, _)| w + TRIGGER_GAP);
        let resend = self.told.iter().flatten().filter(|(c, _)| !c.is_off()).map(|&(_, at)| at + TRIGGER_RESEND);
        gap.into_iter().chain(self.retry.iter().flatten().copied()).chain(resend).filter(|&t| t > now).min()
    }
}

/// Which report a pad takes its trigger commands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wire {
    /// The older pads' (Apex 3 and 4): output report 0x05.
    V1,
    /// The Apex 5's: output report 0x03.
    V2,
}

impl Wire {
    fn report(self, side: usize, c: Command) -> Vec<u8> {
        let n = if side == 0 { trigger::LEFT } else { trigger::RIGHT };
        match self {
            Wire::V1 => trigger::v1_report(n, c).to_vec(),
            Wire::V2 => trigger::v2_report(n, c).to_vec(),
        }
    }
}

#[derive(Default)]
struct State {
    /// Where to write; none while the pad's handle is lost.
    port: Option<Port>,
    /// The effects the triggers should have; `None` while another listing of the pad drives them,
    /// and nothing is sent.
    wanted: Option<[Command; 2]>,
    told: TriggersTold,
    /// The pad is to be asked which it is.
    ask: bool,
    /// Whether the pad took the last trigger command, until the input thread reads it.
    took: Option<bool>,
    /// Set to close: with `true`, a refused "off" is tried once more.
    close: Option<bool>,
}

type Shared = (Mutex<State>, Condvar);

fn lock(s: &Shared) -> MutexGuard<'_, State> {
    s.0.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One pad's writer thread.
pub struct Writer {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    pub fn start(port: Option<Port>, wire: Wire) -> Writer {
        let shared = Arc::new((Mutex::new(State { port, ..State::default() }), Condvar::new()));
        let theirs = shared.clone();
        let thread = std::thread::Builder::new().name("open-controller-flydigi".into()).spawn(move || run(&theirs, wire)).ok();
        Writer { shared, thread }
    }

    /// Where to write from now on: the pad's handle opened again, or lost.
    pub fn set_port(&self, port: Option<&Port>) {
        let mut s = lock(&self.shared);
        let same = match (&s.port, port) {
            (Some(a), Some(b)) => a.same(b),
            (None, None) => true,
            _ => false,
        };
        if !same {
            s.port = port.cloned();
            self.shared.1.notify_one();
        }
    }

    /// Asks the pad which it is and how charged; the answer comes in its report.
    pub fn ask(&self) {
        lock(&self.shared).ask = true;
        self.shared.1.notify_one();
    }

    /// The effects the triggers should have now. Only a change wakes the thread.
    pub fn want(&self, wanted: [Command; 2]) {
        let mut s = lock(&self.shared);
        if s.wanted != Some(wanted) {
            s.wanted = Some(wanted);
            self.shared.1.notify_one();
        }
    }

    /// Another listing of the pad drives its triggers: nothing is sent, and they are told afresh
    /// should this one drive them again.
    pub fn forget(&self) {
        let mut s = lock(&self.shared);
        s.wanted = None;
        s.told = TriggersTold::default();
    }

    /// Whether the pad took the last trigger command, once, after it was sent.
    pub fn took(&self) -> Option<bool> {
        lock(&self.shared).took.take()
    }

    /// Turns off an effect the pad may still have, which it would keep until it is turned off
    /// otherwise, and ends the thread. With `retry`, a refused write is tried once more. The thread
    /// to wait for, if it still runs.
    pub fn close(mut self, retry: bool) -> Option<JoinHandle<()>> {
        self.stop(retry)
    }

    fn stop(&mut self, retry: bool) -> Option<JoinHandle<()>> {
        let mut s = lock(&self.shared);
        s.close.get_or_insert(retry);
        self.shared.1.notify_one();
        drop(s);
        self.thread.take()
    }
}

impl Drop for Writer {
    /// Not waited for: SDL waits for it before it quits (`sdl::leave`).
    fn drop(&mut self) {
        if let Some(t) = self.stop(false) {
            crate::sdl::leave(t);
        }
    }
}

thread_local! {
    /// Set on a writer thread: a handle it drops goes to `GRAVE` (see `Port`'s drop).
    pub(super) static ON_WRITER: Cell<bool> = const { Cell::new(false) };
}

/// Marks the thread it runs on as one that never closes a device itself.
pub(crate) fn on_writer() {
    ON_WRITER.with(|w| w.set(true));
}

/// Handles writer threads let go of, for the input thread to close.
static GRAVE: Mutex<Vec<Arc<super::Device>>> = Mutex::new(Vec::new());

pub(super) fn bury(d: Arc<super::Device>) {
    GRAVE.lock().unwrap_or_else(PoisonError::into_inner).push(d);
}

/// Closes the handles nobody holds any more.
pub(super) fn let_go() {
    let Ok(mut g) = GRAVE.try_lock() else { return };
    if !g.is_empty() {
        g.retain(|d| Arc::strong_count(d) > 1);
    }
}

fn run(shared: &Shared, wire: Wire) {
    on_writer();
    let mut s = lock(shared);
    let retry = loop {
        if let Some(retry) = s.close {
            break retry;
        }
        if std::mem::take(&mut s.ask) {
            let port = s.port.clone();
            drop(s);
            if let Some(p) = port {
                p.write(&ASK_MODEL);
            }
            s = lock(shared);
            continue;
        }
        let now = Instant::now();
        let due = s.wanted.and_then(|w| s.told.next(w, now));
        if let Some((side, c)) = due {
            // A lost handle refuses, as the pad would: tried again after a while.
            let port = s.port.clone();
            drop(s);
            let took = port.is_some_and(|p| p.write(&wire.report(side, c)));
            s = lock(shared);
            // Forgotten meanwhile: another listing drives the triggers now.
            if s.wanted.is_some() {
                if took {
                    s.told.sent(side, c, now);
                } else {
                    s.told.failed(side, now);
                }
                s.took = Some(took);
            }
            continue;
        }
        s = match s.told.wake_at(now) {
            Some(at) => shared.1.wait_timeout(s, at - now).map_or_else(|e| e.into_inner().0, |(g, _)| g),
            None => shared.1.wait(s).unwrap_or_else(PoisonError::into_inner),
        };
    };
    let (told, port) = (s.told, s.port.clone());
    drop(s);
    if let Some(p) = port.filter(|_| told.any_on()) {
        clear(&p, wire, retry);
    }
}

/// Turns both triggers off, Flydigi's gap apart.
fn clear(p: &Port, wire: Wire, retry: bool) {
    for side in 0..2 {
        if side == 1 {
            std::thread::sleep(TRIGGER_GAP);
        }
        if !p.write(&wire.report(side, Command::OFF)) {
            if !retry {
                // Unplugged, most likely: the other side would be refused too.
                return;
            }
            std::thread::sleep(TRIGGER_GAP);
            p.write(&wire.report(side, Command::OFF));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flydigi::trigger::mode;

    #[test]
    fn flydigi_triggers_are_told_one_side_at_a_time_and_only_when_needed() {
        let race = Command { mode: mode::RACE, params: [40, 200, 0, 0, 0] };
        let lock = Command { mode: mode::LOCK, params: [90, 255, 0, 0, 0] };
        let off = Command::OFF;
        let t0 = Instant::now();
        let mut told = TriggersTold::default();
        assert_eq!(told.next([off, off], t0), None, "nothing on: what the pad keeps from Flydigi's app stays");
        assert_eq!(told.next([race, lock], t0), Some((0, race)));
        told.sent(0, race, t0);
        assert_eq!(told.next([race, lock], t0 + TRIGGER_GAP / 2), None, "Flydigi's gap between the two");
        let t1 = t0 + TRIGGER_GAP;
        assert_eq!(told.next([race, lock], t1), Some((1, lock)));
        told.sent(1, lock, t1);
        let t2 = t1 + TRIGGER_GAP;
        assert_eq!(told.next([race, lock], t2), None, "both told");
        assert!(told.any_on());
        // Again after a while, should the pad have been turned off and on.
        assert_eq!(told.next([race, lock], t0 + TRIGGER_RESEND), Some((0, race)));
        // Turned off: cleared once, then left alone.
        assert_eq!(told.next([off, lock], t2), Some((0, off)));
        told.sent(0, off, t2);
        let t3 = t2 + TRIGGER_RESEND * 2;
        assert_eq!(told.next([off, lock], t3), Some((1, lock)), "only the side still on is sent again");
        told.sent(1, off, t3);
        assert!(!told.any_on());
        assert_eq!(told.next([off, off], t3 + TRIGGER_RESEND * 2), None);
    }

    #[test]
    fn a_trigger_changing_all_the_time_does_not_starve_the_other() {
        let mut told = TriggersTold::default();
        let mut t = Instant::now();
        let right = Command { mode: mode::LOCK, params: [90, 255, 0, 0, 0] };
        let mut right_sent = false;
        for i in 0..6u8 {
            // A mod moving the left effect at every look.
            let left = Command { mode: mode::RACE, params: [i * 10, 200, 0, 0, 0] };
            if let Some((side, c)) = told.next([left, right], t) {
                told.sent(side, c, t);
                right_sent |= side == 1;
            }
            t += TRIGGER_GAP;
        }
        assert!(right_sent);
    }

    #[test]
    fn a_refused_trigger_write_is_tried_again() {
        let race = Command { mode: mode::RACE, params: [40, 200, 0, 0, 0] };
        let t0 = Instant::now();
        let mut told = TriggersTold::default();
        told.sent(0, race, t0);
        let t1 = t0 + TRIGGER_GAP;
        // Turning it off fails: the effect would stay on without another try.
        assert_eq!(told.next([Command::OFF, Command::OFF], t1), Some((0, Command::OFF)));
        told.failed(0, t1);
        assert_eq!(told.next([Command::OFF, Command::OFF], t1 + TRIGGER_GAP), None, "not at once");
        assert_eq!(told.next([Command::OFF, Command::OFF], t1 + TRIGGER_RETRY), Some((0, Command::OFF)));
        told.sent(0, Command::OFF, t1 + TRIGGER_RETRY);
        assert!(!told.any_on());
        assert_eq!(told.next([Command::OFF, Command::OFF], t1 + TRIGGER_RETRY * 3), None);
        // A first effect refused, then turned off before the retry: the pad, never told
        // anything, keeps what Flydigi's app stored.
        let mut fresh = TriggersTold::default();
        assert_eq!(fresh.next([race, Command::OFF], t0), Some((0, race)));
        fresh.failed(0, t0);
        assert_eq!(fresh.next([Command::OFF, Command::OFF], t0 + TRIGGER_RETRY), None);
    }

    #[test]
    fn the_writer_wakes_only_when_something_can_come_due() {
        let race = Command { mode: mode::RACE, params: [40, 200, 0, 0, 0] };
        let t0 = Instant::now();
        let mut told = TriggersTold::default();
        assert_eq!(told.wake_at(t0), None, "nothing told: only a new effect wakes it");
        told.sent(0, race, t0);
        assert_eq!(told.wake_at(t0), Some(t0 + TRIGGER_GAP), "the gap first");
        assert_eq!(told.wake_at(t0 + TRIGGER_GAP), Some(t0 + TRIGGER_RESEND), "then the resend of an effect on");
        told.failed(1, t0 + TRIGGER_GAP);
        assert_eq!(told.wake_at(t0 + TRIGGER_GAP * 2), Some(t0 + TRIGGER_GAP + TRIGGER_RETRY), "a retry before that");
        told.sent(0, Command::OFF, t0 + TRIGGER_GAP * 3);
        assert_eq!(told.wake_at(t0 + TRIGGER_RETRY * 2), None, "off and nothing to retry");
    }

    #[test]
    fn a_writer_without_a_handle_never_holds_the_input_thread() {
        // No pad to write to: wanting effects, forgetting them and closing all return at once.
        let w = Writer::start(None, Wire::V1);
        let race = Command { mode: mode::RACE, params: [40, 200, 0, 0, 0] };
        let asked = Instant::now();
        for i in 0..1000u16 {
            w.want([race, if i % 2 == 0 { Command::OFF } else { race }]);
        }
        w.ask();
        w.forget();
        assert_ne!(w.took(), Some(true), "nothing to take it");
        let t = w.close(true).expect("the thread runs");
        assert!(asked.elapsed() < Duration::from_millis(200), "took {:?}", asked.elapsed());
        let until = Instant::now() + Duration::from_secs(2);
        while !t.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(t.is_finished(), "closing ends the thread");
    }
}
