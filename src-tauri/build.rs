fn main() {
    // Recompile the Windows icon resource when only the artwork changes.
    println!("cargo:rerun-if-changed=icons/icon.ico");
    tauri_build::build()
}
