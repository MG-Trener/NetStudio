fn main() {
    println!("cargo:rerun-if-env-changed=NETSTUDIO_BUILD_SHA");
    tauri_build::build();
}
