//! The commands Home Assistant offers for a specific item, with the values it accepts.

use crate::home::domain;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Command {
    /// `light.turn_on`
    pub service: String,
    /// In English, as Home Assistant writes it. The Studio translates the common ones.
    pub name: String,
    pub description: String,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Field {
    pub key: String,
    pub name: String,
    pub description: String,
    pub required: bool,
    /// Among the options that Home Assistant also keeps collapsed.
    pub extra: bool,
    pub kind: Kind,
    pub options: Vec<Choice>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Text,
    Number,
    Bool,
    Select,
    Color,
    Time,
    Date,
    /// Everything else: written as JSON.
    Json,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

/// `services` is the answer of `/api/services`: a list of `{domain, services}`.
pub fn for_entity(services: &Value, id: &str, attributes: &Map<String, Value>) -> Vec<Command> {
    let kind = domain(id);
    let list = services.as_array().into_iter().flatten();
    let group = list.filter(|g| g["domain"] == kind);
    let all = group.flat_map(|g| g["services"].as_object().into_iter().flatten());
    all.filter(|(name, service)| suits(service, id, name, attributes))
        .map(|(name, service)| {
            let mut fields = Vec::new();
            read_fields(&service["fields"], false, attributes, &mut fields);
            Command {
                service: format!("{kind}.{name}"),
                name: text(&service["name"]).unwrap_or(name).to_owned(),
                description: text(&service["description"]).unwrap_or_default().to_owned(),
                fields,
            }
        })
        .collect()
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty())
}

/// Does the command apply to this item?
fn suits(service: &Value, id: &str, name: &str, attributes: &Map<String, Value>) -> bool {
    // Scripts that take values are also a command of their own.
    if id.strip_prefix("script.") == Some(name) {
        return service["fields"].as_object().is_some_and(|f| !f.is_empty());
    }
    let Some(target) = service["target"].as_object() else {
        return false;
    };
    let filters = match target.get("entity") {
        Some(Value::Array(list)) => list.iter().collect(),
        Some(one @ Value::Object(_)) => vec![one],
        _ => return true,
    };
    let one = |f: &&Value| {
        let named = |key: &str, own: Option<&str>| match &f[key] {
            Value::Null => true,
            Value::Array(list) => list.iter().any(|v| v.as_str() == own),
            value => value.as_str() == own,
        };
        let class = attributes.get("device_class").and_then(Value::as_str);
        named("domain", Some(domain(id)))
            && named("device_class", class)
            && features(&f["supported_features"], attributes)
    };
    filters.is_empty() || filters.iter().any(one)
}

/// One of the listed capabilities is enough.
fn features(wanted: &Value, attributes: &Map<String, Value>) -> bool {
    let Some(list) = wanted.as_array() else {
        return true;
    };
    let own = attributes.get("supported_features").and_then(Value::as_u64);
    let own = own.unwrap_or(0);
    let mut masks = list.iter().filter_map(Value::as_u64);
    list.is_empty() || masks.any(|m| own & m == m)
}

fn accepted(filter: &Value, attributes: &Map<String, Value>) -> bool {
    let one = |(key, allowed): (&String, &Value)| {
        let allowed = allowed.as_array().map(Vec::as_slice).unwrap_or_default();
        match attributes.get(key) {
            Some(Value::Array(own)) => own.iter().any(|v| allowed.contains(v)),
            Some(own) => allowed.contains(own),
            None => false,
        }
    };
    features(&filter["supported_features"], attributes)
        && filter["attribute"]
            .as_object()
            .is_none_or(|wanted| wanted.iter().all(one))
}

fn read_fields(
    fields: &Value,
    extra: bool,
    attributes: &Map<String, Value>,
    found: &mut Vec<Field>,
) {
    for (key, field) in fields.as_object().into_iter().flatten() {
        // A collapsed group of other options.
        if field["fields"].is_object() {
            read_fields(&field["fields"], true, attributes, found);
        } else if accepted(&field["filter"], attributes) && key != "entity_id" {
            found.push(read_field(key, field, extra, attributes));
        }
    }
}

fn read_field(key: &str, field: &Value, extra: bool, attributes: &Map<String, Value>) -> Field {
    let empty = Value::Null;
    let selector = field["selector"].as_object();
    let (kind, rules) = selector
        .and_then(|s| s.iter().next())
        .map_or(("text", &empty), |(k, v)| (k.as_str(), v));
    let mut options = own_options(key, attributes);
    let several = rules["multiple"] == true;
    if options.is_empty() && kind == "select" {
        options = choices(&rules["options"]);
    }
    let kind = match kind {
        _ if several => Kind::Json,
        // The numbers of `number.set_value` are declared as free text.
        _ if key == "value" && attributes.contains_key("min") => Kind::Number,
        _ if !options.is_empty() => Kind::Select,
        "number" | "color_temp" => Kind::Number,
        "boolean" | "constant" => Kind::Bool,
        "color_rgb" => Kind::Color,
        "time" => Kind::Time,
        "date" => Kind::Date,
        "object" | "media" | "action" | "target" | "location" => Kind::Json,
        _ => Kind::Text,
    };
    // The item's own limits count more than the command's generic ones.
    let own = |name: Option<&str>| name.and_then(|n| attributes.get(n)?.as_f64());
    let (min, max, step) = match key {
        "temperature" | "target_temp_high" | "target_temp_low" => {
            (Some("min_temp"), Some("max_temp"), Some("target_temp_step"))
        }
        "color_temp_kelvin" => (
            Some("min_color_temp_kelvin"),
            Some("max_color_temp_kelvin"),
            None,
        ),
        "humidity" => (Some("min_humidity"), Some("max_humidity"), None),
        "value" => (Some("min"), Some("max"), Some("step")),
        _ => (None, None, None),
    };
    let unit = match kind {
        Kind::Number if key == "color_temp_kelvin" => "K",
        Kind::Number if key == "value" => attributes
            .get("unit_of_measurement")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        _ => text(&rules["unit_of_measurement"]).unwrap_or_default(),
    };
    Field {
        key: key.to_owned(),
        name: text(&field["name"]).unwrap_or(key).to_owned(),
        description: text(&field["description"]).unwrap_or_default().to_owned(),
        required: field["required"] == true,
        extra,
        kind,
        options,
        min: own(min).or(rules["min"].as_f64()),
        max: own(max).or(rules["max"].as_f64()),
        step: own(step).or(rules["step"].as_f64()),
        unit: unit.to_owned(),
    }
}

fn choices(options: &Value) -> Vec<Choice> {
    let one = |o: &Value| {
        let value = o.as_str().or(o["value"].as_str())?;
        Some(Choice {
            value: value.to_owned(),
            label: o["label"].as_str().unwrap_or(value).to_owned(),
        })
    };
    let list = options.as_array().into_iter().flatten();
    list.filter_map(one).collect()
}

/// The effects, sources, modes... that the item says it has.
fn own_options(key: &str, attributes: &Map<String, Value>) -> Vec<Choice> {
    let list = match key {
        "effect" => "effect_list",
        "source" => "source_list",
        "sound_mode" => "sound_mode_list",
        "preset_mode" => "preset_modes",
        "hvac_mode" => "hvac_modes",
        "fan_mode" => "fan_modes",
        "swing_mode" => "swing_modes",
        "swing_horizontal_mode" => "swing_horizontal_modes",
        "fan_speed" => "fan_speed_list",
        "option" => "options",
        "mode" => "available_modes",
        "operation_mode" => "operation_list",
        "activity" => "activity_list",
        "tone" => "available_tones",
        _ => return Vec::new(),
    };
    attributes.get(list).map(choices).unwrap_or_default()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn services() -> Value {
        json!([
            {"domain": "light", "services": {
                "turn_on": {"name": "Turn on light", "target": {"entity": [{"domain": ["light"]}]}, "fields": {
                    "transition": {"filter": {"supported_features": [32]}, "selector": {"number": {"min": 0, "max": 300}}},
                    "brightness_pct": {"name": "Brightness", "filter": {"attribute": {"supported_color_modes": ["brightness", "hs"]}},
                        "selector": {"number": {"min": 0, "max": 100, "unit_of_measurement": "%"}}},
                    "rgb_color": {"filter": {"attribute": {"supported_color_modes": ["hs"]}}, "selector": {"color_rgb": {}}},
                    "effect": {"filter": {"supported_features": [4]}, "selector": {"state": {"attribute": "effect", "multiple": false}}},
                    "additional_fields": {"collapsed": true, "fields": {"profile": {"selector": {"text": null}}}}
                }},
                "reload": {"name": "Reload", "fields": {}}
            }},
            {"domain": "climate", "services": {
                "turn_on": {"target": {"entity": [{"domain": ["climate"], "supported_features": [256]}]}, "fields": {}},
                "toggle": {"target": {"entity": [{"domain": ["climate"], "supported_features": [128, 256]}]}, "fields": {}},
                "set_temperature": {"target": {"entity": [{"domain": ["climate"]}]}, "fields": {
                    "temperature": {"required": true, "selector": {"number": {"min": 0, "max": 250}}},
                    "hvac_mode": {"selector": {"state": {}}}
                }}
            }},
            {"domain": "number", "services": {"set_value": {"target": {"entity": [{"domain": ["number"]}]},
                "fields": {"value": {"required": true, "selector": {"text": null}}}}}},
            {"domain": "script", "services": {
                "turn_on": {"target": {"entity": [{"domain": ["script"]}]}, "fields": {}},
                "volume": {"fields": {"quanto": {"required": true, "selector": {"number": {"min": 0, "max": 50}}}}},
                "buonanotte": {"fields": {}}
            }}
        ])
    }

    fn of(id: &str, attributes: Value) -> Vec<Command> {
        for_entity(&services(), id, attributes.as_object().unwrap())
    }

    fn names(commands: &[Command]) -> Vec<&str> {
        commands.iter().map(|c| c.service.as_str()).collect()
    }

    #[test]
    fn a_light_shows_only_what_it_can_do() {
        let plain = of("light.a", json!({"supported_color_modes": ["onoff"]}));
        assert_eq!(
            names(&plain),
            ["light.turn_on"],
            "reloading does not concern the light"
        );
        let keys = |c: &Command| c.fields.iter().map(|f| f.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&plain[0]), ["profile"]);
        let rich = of(
            "light.a",
            json!({"supported_color_modes": ["hs"], "supported_features": 36, "effect_list": ["Fuoco", "Onda"]}),
        );
        let field = |key: &str| rich[0].fields.iter().find(|f| f.key == key).unwrap();
        assert_eq!(field("brightness_pct").kind, Kind::Number);
        assert_eq!(field("brightness_pct").unit, "%");
        assert_eq!(field("rgb_color").kind, Kind::Color);
        assert_eq!(field("effect").kind, Kind::Select);
        assert_eq!(field("effect").options[1].value, "Onda");
        assert!(field("profile").extra && !field("effect").extra);
    }

    #[test]
    fn limits_and_modes_are_those_of_the_item() {
        let c = of(
            "climate.a",
            json!({"supported_features": 256, "min_temp": 16, "max_temp": 30, "hvac_modes": ["heat", "off"]}),
        );
        assert_eq!(names(&c).len(), 3);
        let set = c
            .iter()
            .find(|c| c.service.ends_with("temperature"))
            .unwrap();
        let of_key = |key: &str| set.fields.iter().find(|f| f.key == key).unwrap();
        let t = of_key("temperature");
        assert!(t.required);
        assert_eq!((t.min, t.max), (Some(16.0), Some(30.0)));
        assert_eq!(of_key("hvac_mode").options.len(), 2);
        assert_eq!(
            names(&of("climate.b", json!({}))),
            ["climate.set_temperature"]
        );

        let n = of(
            "number.a",
            json!({"min": 5, "max": 9, "unit_of_measurement": "s"}),
        );
        let value = &n[0].fields[0];
        assert_eq!(
            (value.kind, value.max, value.unit.as_str()),
            (Kind::Number, Some(9.0), "s")
        );
    }

    #[test]
    fn a_script_with_values_asks_for_them() {
        assert_eq!(
            names(&of("script.volume", json!({}))),
            ["script.turn_on", "script.volume"]
        );
        assert_eq!(
            names(&of("script.buonanotte", json!({}))),
            ["script.turn_on"]
        );
        assert!(of("sensor.t", json!({})).is_empty());
    }
}
