//! Home Assistant's dashboards become ready-made pieces: one deck button for every card.

use crate::home::{Entity, domain};
use nexus_text::tr;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

#[derive(Debug, PartialEq, Serialize)]
pub struct Board {
    pub title: String,
    pub icon: String,
    pub groups: Vec<Group>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Group {
    pub title: String,
    pub icon: String,
    pub pieces: Vec<Piece>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Piece {
    /// What it does, in a few words.
    pub detail: String,
    /// The button as it is in the configuration, without a position.
    pub button: Value,
}

type Entities = BTreeMap<String, Entity>;

/// `config` is the dashboard as Home Assistant saves it.
pub fn read(title: &str, icon: &str, config: &Value, entities: &Entities) -> Board {
    let views = config["views"].as_array().map(Vec::as_slice);
    let views = views.unwrap_or_default();
    let mut groups = Vec::new();
    for view in views {
        let name = view["title"].as_str().unwrap_or(title);
        let mut group = Group {
            title: name.to_owned(),
            icon: text(view, "icon").unwrap_or(icon).to_owned(),
            pieces: Vec::new(),
        };
        walk(&view["badges"], entities, &mut group, &mut groups);
        walk(&view["cards"], entities, &mut group, &mut groups);
        for section in view["sections"].as_array().into_iter().flatten() {
            if let Some(title) = text(section, "title") {
                start(&mut group, &mut groups, title, "");
            }
            walk(&section["cards"], entities, &mut group, &mut groups);
        }
        groups.push(group);
    }
    groups.retain(|g| !g.pieces.is_empty());
    for group in &mut groups {
        for piece in &mut group.pieces {
            // While Home Assistant is starting many things are missing: those that don't answer
            // prove nothing.
            let id = ["actionValue", "widgetData"].iter().find_map(|k| {
                let id = piece.button[k].as_str()?;
                entities.get(id.trim_start_matches("ha:"))
            });
            if id.is_some_and(|e| e.state == "unavailable") {
                continue;
            }
            // To recognize it and update it when it changes here. The deck decides the size.
            let mut was = piece.button.clone();
            if let Some(was) = was.as_object_mut() {
                was.remove("w");
            }
            piece.button["fromHome"] = json!({"board": title, "group": group.title, "was": was});
        }
    }
    Board {
        title: title.to_owned(),
        icon: icon.to_owned(),
        groups,
    }
}

fn start(group: &mut Group, done: &mut Vec<Group>, title: &str, icon: &str) {
    let next = Group {
        title: title.to_owned(),
        icon: icon.to_owned(),
        pieces: Vec::new(),
    };
    done.push(std::mem::replace(group, next));
}

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str().filter(|s| !s.trim().is_empty())
}

/// Cards may sit inside other cards.
fn walk(cards: &Value, entities: &Entities, group: &mut Group, done: &mut Vec<Group>) {
    for card in cards.as_array().into_iter().flatten() {
        // In badges and lists the id is enough.
        if let Some(id) = card.as_str() {
            group.pieces.extend(piece(&json!({"entity": id}), entities));
            continue;
        }
        if card["type"] == "heading" {
            let title = text(card, "heading").unwrap_or_default();
            start(group, done, title, text(card, "icon").unwrap_or_default());
            continue;
        }
        group.pieces.extend(piece(card, entities));
        for inside in ["cards", "entities", "chips"] {
            walk(&card[inside], entities, group, done);
        }
        if card["card"].is_object() {
            walk(&json!([card["card"]]), entities, group, done);
        }
    }
}

fn piece(card: &Value, entities: &Entities) -> Option<Piece> {
    let tap = [&card["tap_action"], &card["icon_tap_action"]];
    let own = tap.iter().find_map(|a| action(a));
    let entity = text(card, "entity").filter(|id| entities.contains_key(*id));
    let known = entity.and_then(|id| entities.get(id));
    let icon = text(card, "icon")
        .map(str::to_owned)
        .or_else(|| Some(known?.icon.clone()));
    let name = ["name", "label", "title"]
        .iter()
        .find_map(|k| text(card, k))
        .or(known.map(|e| e.name.as_str()));
    let mut button = Map::new();
    let detail = match (own, entity) {
        (Some((fields, detail)), _) => {
            button.extend(fields);
            // A specific command is neither on nor off.
            button.insert("homeState".into(), json!("none"));
            detail
        }
        (None, Some(id)) => {
            let features: Vec<&str> = card["features"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f["type"].as_str())
                .collect();
            let bar = features.iter().any(|f| {
                matches!(
                    *f,
                    "light-brightness"
                        | "media-player-volume-slider"
                        | "fan-speed"
                        | "numeric-input"
                )
            });
            // When off the volume isn't known, but the slider is there all the same.
            let off = domain(id) == "media_player";
            if bar && known.is_some_and(|e| off || e.level.is_some()) {
                button.insert("elementType".into(), json!("category_volume"));
                button.insert("widgetData".into(), json!(format!("ha:{id}")));
                button.insert("w".into(), json!(2));
                tr!("Slider").into()
            } else {
                home(&mut button, id);
                // In the dashboard an automation is enabled and disabled.
                if domain(id) == "automation" {
                    button.insert("service".into(), json!("automation.toggle"));
                }
                if card["hide_state"] == true {
                    button.insert("homeState".into(), json!("quiet"));
                }
                known.map(Entity::text).unwrap_or_default()
            }
        }
        (None, None) => return None,
    };
    if let Some(color) = text(card, "color").and_then(color) {
        // For a card the color counts when on, for a shortcut always.
        let key = if button.get("homeState") == Some(&json!("none")) {
            "iconColor"
        } else {
            "onColor"
        };
        button.insert(key.into(), json!(color));
    }
    button.insert("name".into(), json!(name.unwrap_or(tr!("Button"))));
    let icon = icon.unwrap_or_else(|| "mdi:gesture-tap-button".into());
    button.insert("icon".into(), json!(icon));
    button.insert("showLabel".into(), json!(true));
    Some(Piece {
        detail,
        button: button.into(),
    })
}

fn home(button: &mut Map<String, Value>, entity: &str) {
    button.insert("elementType".into(), json!("button"));
    button.insert("actionType".into(), json!("home_assistant"));
    button.insert("actionValue".into(), json!(entity));
}

/// The action written in the card, if it has one that can be done from here.
fn action(tap: &Value) -> Option<(Map<String, Value>, String)> {
    let mut button = Map::new();
    let kind = tap["action"].as_str()?;
    let detail = match kind {
        "perform-action" | "call-service" => {
            let service = text(tap, "perform_action").or(text(tap, "service"))?;
            let target = tap["target"].as_object().cloned().unwrap_or_default();
            let mut data = tap["data"].as_object().cloned().unwrap_or_default();
            data.extend(tap["service_data"].as_object().cloned().unwrap_or_default());
            let mut ids = target.get("entity_id").or(data.get("entity_id")).cloned();
            // A single one goes in its place; with several items, areas or devices all stays in the
            // data.
            if let Some(Value::Array(list)) = &ids
                && list.len() == 1
            {
                ids = list.first().cloned();
            }
            data.remove("entity_id");
            let mut entity = "";
            match &ids {
                Some(Value::String(id)) => entity = id,
                Some(many) => {
                    data.insert("entity_id".into(), many.clone());
                }
                None if domain(service) == "script" => entity = service,
                None => {}
            }
            data.extend(target.iter().filter(|(k, _)| *k != "entity_id").map(own));
            home(&mut button, entity);
            button.insert("service".into(), json!(service));
            if !data.is_empty() {
                button.insert("data".into(), data.into());
            }
            tr!("Command").to_owned()
        }
        "url" => {
            let url = text(tap, "url_path").filter(|u| u.starts_with("http"))?;
            button.insert("elementType".into(), json!("button"));
            button.insert("actionType".into(), json!("url"));
            button.insert("actionValue".into(), json!(url));
            tr!("Opens a website on the PC").to_owned()
        }
        _ => return None,
    };
    if tap["confirmation"].is_object() || tap["confirmation"] == true {
        button.insert("confirm".into(), json!(true));
    }
    Some((button, detail))
}

fn own((key, value): (&String, &Value)) -> (String, Value) {
    (key.clone(), value.clone())
}

/// Home Assistant's color names.
fn color(name: &str) -> Option<String> {
    let known = match name {
        "red" => "#f44336",
        "pink" => "#e91e63",
        "purple" => "#926bc7",
        "deep-purple" => "#7e57c2",
        "indigo" => "#5c6bc0",
        "blue" => "#2196f3",
        "light-blue" => "#03a9f4",
        "cyan" => "#00bcd4",
        "teal" => "#009688",
        "green" => "#4caf50",
        "light-green" => "#8bc34a",
        "lime" => "#cddc39",
        "yellow" => "#ffeb3b",
        "amber" => "#ffc107",
        "orange" => "#ff9800",
        "deep-orange" => "#ff6f22",
        "brown" => "#a1887f",
        "light-grey" => "#bdbdbd",
        "grey" => "#9e9e9e",
        "dark-grey" => "#757575",
        "blue-grey" => "#78909c",
        "white" => "#ffffff",
        hex => {
            let digits = hex.strip_prefix('#')?;
            let ok = digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit());
            return ok.then(|| hex.to_owned());
        }
    };
    Some(known.to_owned())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn entities() -> Entities {
        let one = |id: &str, state: &str, a: Value| {
            let e = Entity::read(id, state, a.as_object().unwrap());
            (id.to_owned(), e)
        };
        [
            one(
                "light.sala",
                "on",
                json!({"friendly_name": "Sala", "supported_color_modes": ["rgb"], "brightness": 255}),
            ),
            one("cover.t", "open", json!({"device_class": "shutter", "supported_features": 15, "current_position": 9})),
            one("automation.sera", "on", json!({"friendly_name": "Sera"})),
        ]
        .into()
    }

    fn board(cards: Value) -> Board {
        let config = json!({"views": [{"title": "Camera", "badges": ["cover.t"], "sections": [{"cards": cards}]}]});
        read("Casa", "mdi:home", &config, &entities())
    }

    #[test]
    fn cards_become_buttons_grouped_by_title() {
        let b = board(json!([
            {"type": "heading", "heading": "Luci", "icon": "mdi:lamp"},
            {"type": "tile", "entity": "light.sala", "name": "Luci", "icon": "mdi:ceiling-light", "features": [{"type": "light-brightness"}]},
            {"type": "tile", "entity": "light.sala", "hide_state": true, "color": "purple"},
            {"type": "tile", "entity": "light.sparita"},
            {"type": "vertical-stack", "cards": [{"type": "tile", "entity": "automation.sera"}]},
        ]));
        let titles: Vec<_> = b
            .groups
            .iter()
            .map(|g| (g.title.as_str(), g.pieces.len()))
            .collect();
        assert_eq!(titles, [("Camera", 1), ("Luci", 3)]);
        assert_eq!(
            b.groups[0].pieces[0].button["icon"],
            "mdi:window-shutter-open"
        );
        let lights = &b.groups[1].pieces;
        assert_eq!(lights[0].button["widgetData"], "ha:light.sala");
        assert_eq!(lights[0].button["name"], "Luci");
        assert_eq!(lights[1].button["name"], "Sala");
        assert_eq!(lights[1].button["homeState"], "quiet");
        assert_eq!(lights[1].button["onColor"], "#926bc7");
        assert_eq!(lights[2].button["service"], "automation.toggle");
    }

    #[test]
    fn shortcuts_keep_their_command() {
        let b = board(json!([
            {"type": "shortcut", "label": "Rosso", "icon": "mdi:circle", "color": "red", "tap_action": {"action": "perform-action",
                "perform_action": "light.turn_on", "target": {"entity_id": "light.sala"}, "data": {"rgb_color": [255, 0, 0]}}},
            {"type": "shortcut", "label": "Netflix", "tap_action": {"action": "perform-action", "perform_action": "script.apri", "data": {"app": "Netflix"},
                "confirmation": {"text": "Sicuro?"}}},
            {"type": "button", "name": "Tutte", "tap_action": {"action": "call-service", "service": "light.turn_off", "target": {"area_id": "sala"}}},
            {"type": "shortcut", "label": "Film", "tap_action": {"action": "url", "url_path": "https://esempio.it"}},
            {"type": "shortcut", "label": "Altrove", "tap_action": {"action": "navigate", "navigation_path": "/x"}},
        ]));
        let p: Vec<_> = b.groups[0].pieces[1..].iter().map(|p| &p.button).collect();
        assert_eq!(p.len(), 4, "navigating in Home Assistant is no use here");
        assert_eq!(
            (&p[0]["actionValue"], &p[0]["service"]),
            (&json!("light.sala"), &json!("light.turn_on"))
        );
        assert_eq!(p[0]["data"], json!({"rgb_color": [255, 0, 0]}));
        assert_eq!(
            (&p[0]["iconColor"], &p[0]["homeState"]),
            (&json!("#f44336"), &json!("none"))
        );
        assert_eq!(
            (&p[1]["actionValue"], &p[1]["confirm"]),
            (&json!("script.apri"), &json!(true))
        );
        assert_eq!(p[1]["data"], json!({"app": "Netflix"}));
        assert_eq!(
            (&p[2]["actionValue"], &p[2]["data"]),
            (&json!(""), &json!({"area_id": "sala"}))
        );
        assert_eq!(p[3]["actionType"], "url");
    }
}
