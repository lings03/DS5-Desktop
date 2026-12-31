fn main() {
    println!("cargo:rerun-if-changed=assets/app-icon/icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    let manifest = std::fs::read_to_string("Cargo.toml").expect("Cargo.toml");
    let firmware = manifest
        .lines()
        .find_map(|line| line.strip_prefix("supported-firmware = "))
        .map(|value| value.trim().trim_matches('"'))
        .expect("package.metadata.ds5.supported-firmware");
    println!("cargo:rustc-env=SUPPORTED_FIRMWARE={firmware}");

    // The application manifest comes from GPUI; this adds the icon and version.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/app-icon/icon.ico");
        resource.set("ProductName", "DS5 Dongle");
        resource.set("FileDescription", "DS5 Dongle");
        resource.compile().expect("Windows resources");
    }
}
