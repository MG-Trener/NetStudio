fn main() {
    println!("cargo:rerun-if-env-changed=NETSTUDIO_BUILD_SHA");
    println!("cargo:rerun-if-env-changed=NETSTUDIO_BUILD_CHANNEL");
    tauri_build::build();
}
