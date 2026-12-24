#![allow(clippy::unwrap_used)]

use nexus_config::{Config, Settings};

fn config() -> Config {
    Config::parse(
        r#"{"schema_version":3,"hardware_faders_count":5,
        "hardware_faders":{"0":"@master","1":"@browser","2":"spotify.exe","4":"@chat"}}"#,
    )
    .unwrap()
}

#[test]
fn it_starts_from_the_python_app_faders() {
    let dir = std::env::temp_dir().join(format!("nexus-impostazioni-{}", std::process::id()));
    let path = dir.join("settings.json");
    let mut s = Settings::load(&path, &config()).unwrap();
    assert_eq!(
        s.faders,
        ["master", "browser", "spotify.exe", "", "chat", "mic"],
        "the sixth is the microphone"
    );

    s.resize(7);
    assert_eq!(s.faders[5..], ["mic", ""], "the extra ones are free");
    s.faders[5] = "games".into();
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path, &config()).unwrap(), s);

    std::fs::write(&path, "{rotto").unwrap();
    assert!(
        Settings::load(&path, &config()).is_err(),
        "a broken file is not silently overwritten"
    );
    assert!(Settings::mend(&path).unwrap());
    assert_eq!(Settings::load(&path, &config()).unwrap(), s);
}
