// Resource 1 is the icon, for Explorer; 2 and 3 are the notification-area icon for a dark and a
// light taskbar. The manifest opts into
// Common Controls 6, without which the tray menu's TaskDialogIndirect import fails and the
// program does not start, and into per-monitor DPI awareness. The version block is
// `assets/version.rc`, filled from the header written here: a header rather than `-D` values,
// since rc.exe and windres take quotes on their command lines differently.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../assets/tray.rc");
        println!("cargo:rerun-if-changed=../../assets/version.rc");
        println!("cargo:rerun-if-changed=../../assets/tray.manifest");
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
        println!("cargo:rerun-if-changed=../../assets/tray-dark.ico");
        println!("cargo:rerun-if-changed=../../assets/tray-light.ico");
        let out = version_header("open-controller", "OpenController");
        embed_resource::compile("../../assets/tray.rc", embed_resource::ParamsIncludeDirs([out])).manifest_optional().unwrap();
    }
}

fn version_header(name: &str, description: &str) -> String {
    let out = std::env::var("OUT_DIR").unwrap();
    let v = |part: &str| std::env::var(format!("CARGO_PKG_VERSION_{part}")).unwrap();
    let header = format!(
        "#define OC_VERSION {},{},{},0\n#define OC_VERSION_STR \"{}\"\n#define OC_NAME \"{name}\"\n#define OC_FILE \"{name}.exe\"\n#define OC_DESCRIPTION \"{description}\"\n",
        v("MAJOR"),
        v("MINOR"),
        v("PATCH"),
        std::env::var("CARGO_PKG_VERSION").unwrap(),
    );
    std::fs::write(std::path::Path::new(&out).join("oc_version.h"), header).unwrap();
    out
}
