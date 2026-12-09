use open_controller_core::devnode;
use open_controller_core::hidhide::Cloak;
use open_controller_core::mapping::XusbReport;
use open_controller_core::vigem::{Bus, Overlapped};
use std::process::Command;
use std::time::Duration;

/// What the virtual controller holds, to tell it apart in `xinputwatch`'s output.
const MARK: i16 = 12345;

/// The XInput slots a game sees right now, from a process HidHide does not let through.
#[allow(clippy::disallowed_methods)]
fn slots(step: &str) {
    println!("\n== {step}");
    let watch = std::env::current_exe().unwrap().with_file_name("xinputwatch.exe");
    match Command::new(&watch).arg("1").output() {
        Ok(out) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<&str> = text.lines().filter(|l| l.contains("slot")).collect();
            if lines.is_empty() {
                println!("no slot connected");
            }
            for l in lines {
                let mark = if l.contains(&format!("{MARK:6}")) { "   <- the virtual controller" } else { "" };
                println!("{}{mark}", l.trim());
            }
        }
        Err(e) => println!("could not run {}: {e}", watch.display()),
    }
}

fn hex(s: Option<String>) -> Option<u16> {
    u16::from_str_radix(&s?, 16).ok()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (vendor, product) = (hex(args.next()).unwrap_or(0x2dc8), hex(args.next()).unwrap_or(0x310b));
    println!("XInput devices:");
    for d in devnode::xinput_devices() {
        println!("  {d}");
    }
    let ids = devnode::xinput_instances(vendor, product);
    println!("{vendor:04x}:{product:04x}: {ids:?}");
    if ids.is_empty() {
        return println!("no XInput device with those ids");
    }
    slots("before");

    let journal = std::env::temp_dir().join("xinputhide-journal.json");
    let mut cloak = match Cloak::start(&journal) {
        Ok(c) => c,
        Err(e) => return println!("HidHide: {e:?}"),
    };
    if let Err(e) = cloak.hide(&ids) {
        println!("hiding failed: {e:?}");
    }
    std::thread::sleep(Duration::from_millis(500));
    slots("hidden");

    let bus = match Bus::connect() {
        Ok(b) => Some(b),
        Err(e) => {
            println!("ViGEmBus: {e}");
            None
        }
    };
    let mut io = Overlapped::new();
    if let Some(bus) = &bus
        && let Ok(serial) = bus.plug_x360(&mut io)
    {
        std::thread::sleep(Duration::from_millis(1000));
        let report = XusbReport { thumb_lx: MARK, ..Default::default() };
        let _ = bus.submit(&mut io, serial, &report);
        println!("\nViGEmBus says the virtual controller is in slot {:?}", bus.user_index(&mut io, serial));
        std::thread::sleep(Duration::from_millis(300));
        slots("hidden, virtual controller plugged in");
        let _ = bus.unplug(&mut io, serial);
        std::thread::sleep(Duration::from_millis(500));
    }

    if let Err(e) = cloak.reveal_all() {
        println!("REVEALING FAILED, run it again or open OpenController: {e:?}");
    }
    std::thread::sleep(Duration::from_millis(500));
    slots("shown again");
}
