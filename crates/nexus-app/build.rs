fn main() {
    // What the page of the bar can ask for; who can is written in `capabilities`.
    let commands = tauri_build::AppManifest::new().commands(&[
        "bar_state",
        "bar_icon",
        "bar_do",
        "bar_open",
        "bar_menu",
        "bar_choose",
        "bar_shape",
        "bar_apps",
        "bar_find",
        "bar_inside",
        "bar_known",
        "bar_windows",
        "bar_live",
        "bar_clips",
        "bar_link",
        "bar_net",
        "bar_wifi",
        "bar_vpn",
        "bar_speed",
        "bar_radio",
        "bar_ai",
        "bar_claude",
        "bar_remover",
        "ground_state",
        "ground_shape",
        "ground_lift",
        "ground_waves",
        "ask_state",
        "ask_shape",
        "ask_answer",
    ]);
    println!("cargo::rerun-if-changed=nexus.manifest");
    let windows =
        tauri_build::WindowsAttributes::new().app_manifest(include_str!("nexus.manifest"));
    let attributes = tauri_build::Attributes::new()
        .app_manifest(commands)
        .windows_attributes(windows);
    if let Err(e) = tauri_build::try_build(attributes) {
        println!("cargo::error={e:#}");
    }
}
