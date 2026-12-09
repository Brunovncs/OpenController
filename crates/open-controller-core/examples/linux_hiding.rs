//! Checks hiding on Linux with a real controller that SDL reads through `hidraw` (a DualShock 4 or
//! DualSense on a cable): a second process, standing for a game, finds it before hiding and not
//! while it is hidden, OpenController's own code still opens it, and showing it gives the node back.
//!
//!     cargo build -p open-controller-core --example linux_hiding
//!     ./target/debug/examples/linux_hiding            # the whole check
//!     ./target/debug/examples/linux_hiding hold       # hides until Enter, to try a game meanwhile
//!     ./target/debug/examples/linux_hiding crash      # hides, then dies without showing it again
//!     ./target/debug/examples/linux_hiding recover    # the next start opens what was left closed
//!
//! Needs the device rule (OWNER on the controller's `hidraw` node) and read access to its event
//! nodes, as a desktop session gives the user at the seat.

#[cfg(target_os = "linux")]
include!("linux/hiding.rs");

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("this example checks hiding on Linux");
}
