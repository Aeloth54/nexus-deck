fn main() {
    // What the page of the bar can ask for; who can is written in `capabilities`.
    let commands = tauri_build::AppManifest::new().commands(&[
        "bar_state",
        "bar_icon",
        "bar_do",
        "bar_open",
        "bar_hint",
        "bar_menu",
        "bar_choose",
        "bar_shape",
        "bar_apps",
        "bar_find",
        "bar_inside",
        "bar_known",
        "bar_windows",
        "bar_desks",
        "bar_wall",
        "bar_rise",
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
        "bar_shell",
        "bar_shell_choose",
        "bar_rename",
        "bar_jumps",
        "bar_jump",
        "bar_lately",
        "bar_user",
        "bar_settings",
        "bar_quick",
        "bar_tongues",
        "ground_state",
        "ground_shape",
        "ground_lift",
        "ground_studio",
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
