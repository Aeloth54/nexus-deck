use nexus_config::{Config, ConfigError};
use serde_json::Value;

const EXAMPLE: &str = include_str!("config-example.json");

#[test]
fn reads_pages_faders_and_categories() {
    let c = Config::parse(EXAMPLE).expect("valid");
    let pages = c.pages().expect("pages");
    let names: Vec<_> = pages.iter().map(|(n, _)| *n).collect();
    assert_eq!(
        names,
        ["Home", "Gioco", "Archivio"],
        "the order of the pages must be respected"
    );
    assert!(pages[2].1.hidden);
    assert_eq!(
        pages[0].1.buttons.iter().flatten().count(),
        2,
        "the empty cell is skipped"
    );
    assert_eq!(c.hardware_faders["5"], "@mic");
    assert_eq!(
        c.audio_categories["games"].executables(),
        ["game one.exe", "due.exe"]
    );
}

#[test]
fn unknown_fields_are_not_lost() {
    let before: Value = serde_json::from_str(EXAMPLE).expect("json");
    let c = Config::parse(EXAMPLE).expect("valid");
    assert_eq!(serde_json::to_value(&c).expect("json"), before);

    let page = &c.pages().expect("pages")[0].1;
    assert_eq!(
        serde_json::to_value(page).expect("json")["buttons"][0]["futureField"],
        7
    );
}

#[test]
fn finds_buttons_outside_the_grid() {
    let c = Config::parse(EXAMPLE).expect("valid");
    let pages = c.pages().expect("pages");
    assert!(pages[0].1.out_of_grid().is_empty());
    assert_eq!(pages[1].1.out_of_grid()[0].name, "Fuori");
}

#[test]
fn refuses_newer_formats_and_broken_json() {
    assert!(matches!(
        Config::parse(r#"{"schema_version":99}"#),
        Err(ConfigError::TooNew { found: 99 })
    ));
    assert!(matches!(Config::parse("{"), Err(ConfigError::Json(_))));
}
