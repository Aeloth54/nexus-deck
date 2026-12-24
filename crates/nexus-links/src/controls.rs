//! The controls that open on a long press: those of the item's window in Home Assistant.

use crate::home::domain;
use nexus_text::tr;
use serde::Serialize;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Control {
    /// It comes back from the phone together with the chosen value.
    pub key: &'static str,
    pub label: &'static str,
    #[serde(flatten)]
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum What {
    Slider {
        value: Option<f64>,
        min: f64,
        max: f64,
        step: f64,
        unit: &'static str,
    },
    /// One among many: modes, effects, sources.
    Choice {
        value: Option<String>,
        options: Vec<Pick>,
    },
    /// Buttons: the value is the service to call.
    Buttons {
        options: Vec<Pick>,
    },
    Color {
        value: Option<[u8; 3]>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pick {
    pub value: String,
    pub label: String,
    #[serde(skip_serializing_if = "str::is_empty")]
    pub icon: &'static str,
    /// It's the current state.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub on: bool,
}

fn button(service: &str, label: &str, icon: &'static str, on: bool) -> Pick {
    Pick {
        value: service.into(),
        label: label.into(),
        icon,
        on,
    }
}

fn buttons(key: &'static str, options: Vec<Pick>) -> Option<Control> {
    let what = What::Buttons { options };
    Some(Control {
        key,
        label: "",
        what,
    })
    .filter(|c| !matches!(&c.what, What::Buttons { options } if options.is_empty()))
}

struct Of<'a> {
    state: &'a str,
    attributes: &'a Map<String, Value>,
}

impl Of<'_> {
    fn number(&self, key: &str) -> Option<f64> {
        self.attributes.get(key).and_then(Value::as_f64)
    }

    fn can(&self, feature: u64) -> bool {
        let own = self.attributes.get("supported_features");
        own.and_then(Value::as_u64).unwrap_or(0) & feature != 0
    }

    fn slider(
        &self,
        key: &'static str,
        label: &'static str,
        value: Option<f64>,
        (min, max, step): (f64, f64, f64),
        unit: &'static str,
    ) -> Option<Control> {
        (max > min && step > 0.0).then_some(Control {
            key,
            label,
            what: What::Slider {
                value,
                min,
                max,
                step,
                unit,
            },
        })
    }

    /// `list`: the attribute with the choices; `now`: the one with the current choice.
    fn choice(
        &self,
        key: &'static str,
        label: &'static str,
        list: &str,
        now: Option<&str>,
    ) -> Option<Control> {
        let options: Vec<Pick> = self
            .attributes
            .get(list)?
            .as_array()?
            .iter()
            .filter_map(Value::as_str)
            .map(|v| button(v, word(v), "", false))
            .collect();
        let value = match now {
            Some(attribute) => self.attributes.get(attribute).and_then(Value::as_str),
            None => Some(self.state),
        };
        (!options.is_empty()).then(|| Control {
            key,
            label,
            what: What::Choice {
                value: value.map(str::to_owned),
                options,
            },
        })
    }

    fn power(&self) -> Option<Control> {
        let off = matches!(self.state, "off" | "standby" | "unavailable" | "unknown");
        buttons(
            "power",
            vec![
                button("turn_on", tr!("Turn on"), "fa-solid fa-power-off", !off),
                button("turn_off", tr!("Turn off"), "fa-solid fa-power-off", off),
            ],
        )
    }
}

/// The Home Assistant words met most often.
fn word(value: &str) -> &str {
    match value {
        "off" => tr!("Off"),
        "on" => tr!("On"),
        "heat" => tr!("Heat"),
        "cool" => tr!("Cool"),
        "heat_cool" => tr!("Heat and cool"),
        "auto" => tr!("Automatic"),
        "dry" => tr!("Dehumidify"),
        "fan_only" => tr!("Fan"),
        "low" => tr!("Low"),
        "medium" => tr!("Medium"),
        "high" => tr!("High"),
        "none" => tr!("None"),
        "eco" => tr!("Eco"),
        "away" => tr!("Away"),
        "home" => tr!("Home"),
        "sleep" => tr!("Night"),
        "comfort" => tr!("Comfort"),
        "boost" => tr!("Boost"),
        other => other,
    }
}

pub fn of(id: &str, state: &str, attributes: &Map<String, Value>) -> Vec<Control> {
    if state == "unavailable" {
        return Vec::new();
    }
    let e = Of { state, attributes };
    let kind = domain(id);
    let found = match kind {
        "light" => light(&e),
        "cover" => vec![
            buttons(
                "move",
                [
                    (
                        1,
                        "open_cover",
                        tr!("Open"),
                        "fa-solid fa-arrow-up",
                        "opening",
                    ),
                    (8, "stop_cover", tr!("Stop"), "fa-solid fa-stop", ""),
                    (
                        2,
                        "close_cover",
                        tr!("Close"),
                        "fa-solid fa-arrow-down",
                        "closing",
                    ),
                ]
                .into_iter()
                .filter(|(f, ..)| e.can(*f))
                .map(|(_, s, l, i, on)| button(s, l, i, state == on))
                .collect(),
            ),
            e.can(4)
                .then(|| {
                    let now = e.number("current_position");
                    e.slider("position", tr!("Position"), now, (0.0, 100.0, 1.0), "%")
                })
                .flatten(),
            e.can(128)
                .then(|| {
                    let now = e.number("current_tilt_position");
                    e.slider("tilt", tr!("Slats"), now, (0.0, 100.0, 1.0), "%")
                })
                .flatten(),
        ],
        "media_player" => media(&e),
        "climate" => {
            let limits = (
                e.number("min_temp").unwrap_or(7.0),
                e.number("max_temp").unwrap_or(35.0),
                e.number("target_temp_step").unwrap_or(0.5),
            );
            vec![
                e.can(1)
                    .then(|| {
                        let now = e.number("temperature");
                        e.slider("temperature", tr!("Temperature"), now, limits, "°")
                    })
                    .flatten(),
                e.choice("hvac_mode", tr!("Mode"), "hvac_modes", None),
                e.choice(
                    "preset_mode",
                    tr!("Preset"),
                    "preset_modes",
                    Some("preset_mode"),
                ),
                e.choice("fan_mode", tr!("Fan"), "fan_modes", Some("fan_mode")),
                e.choice(
                    "swing_mode",
                    tr!("Swing"),
                    "swing_modes",
                    Some("swing_mode"),
                ),
            ]
        }
        "fan" => vec![
            e.power(),
            e.can(1)
                .then(|| {
                    let step = e.number("percentage_step").unwrap_or(1.0);
                    let now = e.number("percentage");
                    e.slider("percentage", tr!("Speed"), now, (0.0, 100.0, step), "%")
                })
                .flatten(),
            e.choice(
                "preset_mode",
                tr!("Preset"),
                "preset_modes",
                Some("preset_mode"),
            ),
        ],
        "humidifier" => {
            let limits = (
                e.number("min_humidity").unwrap_or(0.0),
                e.number("max_humidity").unwrap_or(100.0),
                1.0,
            );
            vec![
                e.power(),
                e.slider(
                    "humidity",
                    tr!("Humidity"),
                    e.number("humidity"),
                    limits,
                    "%",
                ),
                e.choice("mode", tr!("Mode"), "available_modes", Some("mode")),
            ]
        }
        "lock" => vec![buttons(
            "move",
            vec![
                button(
                    "unlock",
                    tr!("Open"),
                    "fa-solid fa-lock-open",
                    state == "unlocked",
                ),
                button("lock", tr!("Close"), "fa-solid fa-lock", state == "locked"),
            ],
        )],
        "vacuum" => vec![
            buttons(
                "move",
                [
                    (8192, "start", tr!("Start"), "fa-solid fa-play"),
                    (4, "pause", tr!("Pause"), "fa-solid fa-pause"),
                    (
                        16,
                        "return_to_base",
                        tr!("Return to dock"),
                        "fa-solid fa-house",
                    ),
                    (512, "locate", tr!("Locate"), "fa-solid fa-bell"),
                ]
                .into_iter()
                .filter(|(f, ..)| e.can(*f))
                .map(|(_, s, l, i)| button(s, l, i, false))
                .collect(),
            ),
            e.choice(
                "fan_speed",
                tr!("Power"),
                "fan_speed_list",
                Some("fan_speed"),
            ),
        ],
        "select" | "input_select" => vec![e.choice("option", "", "options", None)],
        "number" | "input_number" => e
            .number("min")
            .zip(e.number("max"))
            .map(|(min, max)| {
                let step = e.number("step").unwrap_or(1.0);
                e.slider(
                    "value",
                    tr!("Value"),
                    state.parse().ok(),
                    (min, max, step),
                    "",
                )
            })
            .into_iter()
            .collect(),
        "automation" => vec![buttons(
            "move",
            vec![
                button(
                    "turn_on",
                    tr!("Enable"),
                    "fa-solid fa-toggle-on",
                    state == "on",
                ),
                button(
                    "turn_off",
                    tr!("Disable"),
                    "fa-solid fa-toggle-off",
                    state == "off",
                ),
                button("trigger", tr!("Run now"), "fa-solid fa-play", false),
            ],
        )],
        _ => Vec::new(),
    };
    found.into_iter().flatten().collect()
}

fn light(e: &Of) -> Vec<Option<Control>> {
    let modes = e.attributes.get("supported_color_modes");
    let modes: Vec<&str> = modes
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let on = e.state == "on";
    let color = modes
        .iter()
        .any(|m| matches!(*m, "hs" | "xy" | "rgb" | "rgbw" | "rgbww"));
    let bright = e
        .number("brightness")
        .filter(|_| on)
        .map_or(0.0, |b| (b / 2.55).round());
    let warm = (
        e.number("min_color_temp_kelvin").unwrap_or(2000.0),
        e.number("max_color_temp_kelvin").unwrap_or(6500.0),
        50.0,
    );
    vec![
        e.power(),
        modes
            .iter()
            .any(|m| *m != "onoff")
            .then(|| {
                e.slider(
                    "brightness",
                    tr!("Brightness"),
                    Some(bright),
                    (0.0, 100.0, 1.0),
                    "%",
                )
            })
            .flatten(),
        modes
            .contains(&"color_temp")
            .then(|| {
                let now = e.number("color_temp_kelvin");
                e.slider("warmth", tr!("Warm or cool white"), now, warm, "K")
            })
            .flatten(),
        color.then(|| Control {
            key: "color",
            label: tr!("Color"),
            what: What::Color {
                value: rgb(e.state, e.attributes),
            },
        }),
        modes
            .contains(&"white")
            .then(|| {
                let on = e.attributes.get("color_mode").is_some_and(|m| m == "white");
                buttons(
                    "white",
                    vec![button("white", tr!("White"), "fa-solid fa-sun", on)],
                )
            })
            .flatten(),
        e.choice("effect", tr!("Effect"), "effect_list", Some("effect")),
    ]
}

fn media(e: &Of) -> Vec<Option<Control>> {
    let off = matches!(e.state, "off" | "standby");
    let playing = e.state == "playing";
    let play = if playing {
        "fa-solid fa-pause"
    } else {
        "fa-solid fa-play"
    };
    let transport = [
        (
            16,
            "media_previous_track",
            tr!("Previous"),
            "fa-solid fa-backward-step",
        ),
        (
            1 | 16384,
            "media_play_pause",
            if playing { tr!("Pause") } else { tr!("Play") },
            play,
        ),
        (
            32,
            "media_next_track",
            tr!("Next"),
            "fa-solid fa-forward-step",
        ),
    ];
    let power = [
        (
            128,
            "turn_on",
            tr!("Turn on"),
            "fa-solid fa-power-off",
            !off,
        ),
        (
            256,
            "turn_off",
            tr!("Turn off"),
            "fa-solid fa-power-off",
            off,
        ),
    ];
    let transport = transport.into_iter().filter(|(f, ..)| !off && e.can(*f));
    let power = power.into_iter().filter(|(f, ..)| e.can(*f));
    let volume = e.number("volume_level").map(|v| (v * 100.0).round());
    vec![
        buttons(
            "move",
            transport
                .map(|(_, s, l, i)| button(s, l, i, false))
                .collect(),
        ),
        e.can(4)
            .then(|| e.slider("volume", tr!("Volume"), volume, (0.0, 100.0, 1.0), "%"))
            .flatten(),
        buttons(
            "power",
            power.map(|(_, s, l, i, on)| button(s, l, i, on)).collect(),
        ),
        e.can(2048)
            .then(|| e.choice("source", tr!("Source"), "source_list", Some("source")))
            .flatten(),
        e.can(65536)
            .then(|| {
                e.choice(
                    "sound_mode",
                    tr!("Sound"),
                    "sound_mode_list",
                    Some("sound_mode"),
                )
            })
            .flatten(),
    ]
}

/// The color of a light that is on.
pub fn rgb(state: &str, attributes: &Map<String, Value>) -> Option<[u8; 3]> {
    let list = attributes.get("rgb_color").filter(|_| state == "on")?;
    let one = |i: usize| list.get(i)?.as_u64().and_then(|v| u8::try_from(v).ok());
    Some([one(0)?, one(1)?, one(2)?])
}

/// From the gesture on the phone to the command. It accepts only what the panel offers now.
pub fn service(controls: &[Control], key: &str, value: &Value) -> Option<(String, Value)> {
    let control = controls.iter().find(|c| c.key == key)?;
    match &control.what {
        What::Buttons { options } => {
            let chosen = value.as_str()?;
            options.iter().find(|o| o.value == chosen)?;
            Some(match chosen {
                "white" => ("turn_on".into(), json!({"white": 255})),
                _ => (chosen.into(), json!({})),
            })
        }
        What::Choice { options, .. } => {
            let chosen = value.as_str()?;
            options.iter().find(|o| o.value == chosen)?;
            let service = match key {
                "effect" => "turn_on",
                "hvac_mode" => "set_hvac_mode",
                "preset_mode" => "set_preset_mode",
                "fan_mode" => "set_fan_mode",
                "swing_mode" => "set_swing_mode",
                "fan_speed" => "set_fan_speed",
                "mode" => "set_mode",
                "source" => "select_source",
                "sound_mode" => "select_sound_mode",
                "option" => "select_option",
                _ => return None,
            };
            Some((service.into(), json!({key: chosen})))
        }
        What::Slider { min, max, .. } => {
            let v = value.as_f64()?.clamp(*min, *max);
            let whole = v.round() as i64;
            let (service, field, v) = match key {
                "brightness" => ("turn_on", "brightness_pct", json!(whole)),
                "warmth" => ("turn_on", "color_temp_kelvin", json!(whole)),
                "position" => ("set_cover_position", "position", json!(whole)),
                "tilt" => ("set_cover_tilt_position", "tilt_position", json!(whole)),
                "volume" => ("volume_set", "volume_level", json!(v / 100.0)),
                "temperature" => ("set_temperature", "temperature", json!(v)),
                "percentage" => ("set_percentage", "percentage", json!(whole)),
                "humidity" => ("set_humidity", "humidity", json!(whole)),
                "value" => ("set_value", "value", json!(v)),
                _ => return None,
            };
            Some((service.into(), json!({field: v})))
        }
        What::Color { .. } => {
            let list = value.as_array().filter(|l| l.len() == 3)?;
            let color: Option<Vec<u8>> = list
                .iter()
                .map(|v| v.as_u64().and_then(|v| u8::try_from(v).ok()))
                .collect();
            Some(("turn_on".into(), json!({"rgb_color": color?})))
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn controls(id: &str, state: &str, attributes: Value) -> Vec<Control> {
        of(id, state, attributes.as_object().unwrap())
    }
    fn keys(c: &[Control]) -> Vec<&str> {
        c.iter().map(|c| c.key).collect()
    }

    #[test]
    fn a_light_has_the_controls_it_supports() {
        let modes = json!({"supported_color_modes": ["color_temp", "rgb", "white"], "brightness": 128,
            "rgb_color": [255, 0, 0], "min_color_temp_kelvin": 2700, "max_color_temp_kelvin": 6500});
        let c = controls("light.a", "on", modes);
        assert_eq!(
            keys(&c),
            ["power", "brightness", "warmth", "color", "white"]
        );
        assert_eq!(
            service(&c, "brightness", &json!(250)),
            Some(("turn_on".into(), json!({"brightness_pct": 100})))
        );
        assert_eq!(
            service(&c, "color", &json!([1, 2, 3])),
            Some(("turn_on".into(), json!({"rgb_color": [1, 2, 3]})))
        );
        assert_eq!(service(&c, "color", &json!([1, 2, 300])), None);
        assert_eq!(
            service(&c, "power", &json!("reload")),
            None,
            "only what is there"
        );
        let plain = controls("light.b", "on", json!({"supported_color_modes": ["onoff"]}));
        assert_eq!(keys(&plain), ["power"]);
    }

    #[test]
    fn the_shutter_opens_stops_and_goes_to_a_position() {
        let c = controls(
            "cover.t",
            "opening",
            json!({"supported_features": 15, "current_position": 40}),
        );
        assert_eq!(keys(&c), ["move", "position"]);
        assert_eq!(
            service(&c, "move", &json!("stop_cover")),
            Some(("stop_cover".into(), json!({})))
        );
        assert_eq!(
            service(&c, "position", &json!(50)),
            Some(("set_cover_position".into(), json!({"position": 50})))
        );
        assert!(controls("cover.t", "unavailable", json!({"supported_features": 15})).is_empty());
    }

    #[test]
    fn television_climate_and_choices() {
        let tv = controls(
            "media_player.tv",
            "playing",
            json!({"supported_features": 1 | 4 | 32 | 2048, "volume_level": 0.3, "source_list": ["HDMI 1"]}),
        );
        assert_eq!(keys(&tv), ["move", "volume", "source"]);
        assert_eq!(
            service(&tv, "source", &json!("HDMI 1")),
            Some(("select_source".into(), json!({"source": "HDMI 1"})))
        );
        assert_eq!(service(&tv, "source", &json!("HDMI 9")), None);
        let climate = controls(
            "climate.c",
            "heat",
            json!({"supported_features": 1, "temperature": 20.5, "min_temp": 16, "max_temp": 30, "hvac_modes": ["off", "heat"]}),
        );
        assert_eq!(keys(&climate), ["temperature", "hvac_mode"]);
        assert!(controls("switch.s", "on", json!({})).is_empty());
    }
}
