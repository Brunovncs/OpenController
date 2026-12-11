// The icon is resource 1, which GPUI uses for the window. No manifest here: GPUI embeds its own.
// The version block is `assets/version.rc`, as for the resident process.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=../../assets/ui.rc");
        println!("cargo:rerun-if-changed=../../assets/version.rc");
        println!("cargo:rerun-if-changed=../../assets/icon.ico");
        let out = version_header("open-controller-ui", "OpenController window");
        embed_resource::compile("../../assets/ui.rc", embed_resource::ParamsIncludeDirs([out])).manifest_optional().unwrap();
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
