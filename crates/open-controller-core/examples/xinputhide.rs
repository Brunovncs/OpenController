//! Whether a controller read through XInput can be taken from games and replaced by a virtual
//! one: hides it with HidHide, plugs a virtual Xbox 360 controller in and, at each step, shows the
//! XInput slots a game sees (through `xinputwatch`, which HidHide does not let through).
//!
//!     cargo build -p open-controller-core --example xinputwatch
//!     cargo run -p open-controller-core --example xinputhide -- 2dc8 310b
//!
//! Windows only. Quit OpenController first: both would manage HidHide.

#[cfg(windows)]
include!("windows/xinputhide.rs");

#[cfg(not(windows))]
fn main() {
    eprintln!("this example hides XInput controllers, which only Windows has");
}
