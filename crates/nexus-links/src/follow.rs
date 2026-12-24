//! The items taken from a Home Assistant dashboard follow the changes made there.
//!
//! Every item remembers in `fromHome` how it was when last read: only what is still the same in the
//! deck changes, so the edits made in the Studio stay.

use crate::boards::Board;
use serde_json::{Map, Value, json};

type Button = Map<String, Value>;

/// What an item does. If this is the same, it's the same item even under another name.
const DOES: [&str; 6] = [
    "elementType",
    "actionType",
    "actionValue",
    "service",
    "data",
    "widgetData",
];

struct Piece<'a> {
    board: &'a str,
    group: &'a str,
    now: &'a Button,
}

/// Updates the pages and tells how many items changed.
pub fn refresh(config: &mut Value, boards: &[Board]) -> usize {
    let mut pieces = Vec::new();
    for board in boards {
        for group in &board.groups {
            for piece in &group.pieces {
                let Some(now) = piece.button["fromHome"]["was"].as_object() else {
                    continue;
                };
                pieces.push(Piece {
                    board: &board.title,
                    group: &group.title,
                    now,
                });
            }
        }
    }
    // A card already on the deck can't be the new version of another one.
    let mut taken = Vec::new();
    each(config, &mut |b| {
        taken.extend(b["fromHome"]["was"].as_object().cloned())
    });
    let mut changed = 0;
    each(config, &mut |b| {
        changed += usize::from(one(b, &pieces, &taken))
    });
    changed
}

/// Every item on the pages, also inside folders.
fn each(config: &mut Value, run: &mut impl FnMut(&mut Value)) {
    let pages = config["pages"].as_object_mut();
    let lists = pages
        .into_iter()
        .flat_map(|p| p.values_mut())
        .filter_map(|page| page["buttons"].as_array_mut());
    for button in lists.flatten().filter(|b| b.is_object()) {
        let inside = button
            .get_mut("folder")
            .and_then(|f| f.get_mut("buttons"))
            .and_then(Value::as_array_mut);
        for button in inside.into_iter().flatten().filter(|b| b.is_object()) {
            run(button);
        }
        run(button);
    }
}

fn does_same(a: &Button, b: &Button) -> bool {
    DOES.iter().all(|k| a.get(*k) == b.get(*k))
}

fn alike(a: &Button, b: &Button) -> usize {
    a.iter().filter(|(k, v)| b.get(*k) == Some(v)).count()
}

fn one(button: &mut Value, pieces: &[Piece], taken: &[Button]) -> bool {
    let Some(button) = button.as_object_mut() else {
        return false;
    };
    let was = match button.get("fromHome") {
        // "Don't follow any more", chosen in the Studio.
        Some(Value::Bool(false)) => return false,
        Some(link) => link["was"].as_object().cloned(),
        None => None,
    };
    let Some(was) = was else {
        return adopt(button, pieces);
    };
    let link = &button["fromHome"];
    let (board, group) = (link["board"].clone(), link["group"].clone());
    let here = || pieces.iter().filter(|p| board == p.board);
    if here().any(|p| *p.now == was) {
        return false;
    }
    let free = || here().filter(|p| !taken.contains(p.now));
    let same = free().filter(|p| does_same(&was, p.now));
    let best = same.max_by_key(|p| (group == p.group, alike(&was, p.now)));
    let found = best.or_else(|| {
        // It changed action: it's the same only if name, icon and place point to a single item.
        let mut twins = free().filter(|p| {
            group == p.group
                && ["name", "icon", "elementType", "actionType"]
                    .iter()
                    .all(|k| was.get(*k) == p.now.get(*k))
        });
        twins.next().filter(|_| twins.next().is_none())
    });
    let Some(found) = found else {
        return false;
    };
    let keys: Vec<String> = was.keys().chain(found.now.keys()).cloned().collect();
    for key in keys {
        if button.get(&key) != was.get(&key) {
            continue;
        }
        match found.now.get(&key) {
            Some(value) => button.insert(key, value.clone()),
            None => button.remove(&key),
        };
    }
    remember(button, found);
    true
}

/// An item added before this link existed, or by hand but the same as one in a dashboard.
fn adopt(button: &mut Button, pieces: &[Piece]) -> bool {
    let text = |key: &str| button.get(key).and_then(Value::as_str).unwrap_or_default();
    let home = text("actionType") == "home_assistant" || text("widgetData").starts_with("ha:");
    if !home {
        return false;
    }
    let slim: Button = button
        .iter()
        // The Studio writes unused fields as empty.
        .filter(|(_, v)| **v != "" && !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let full = |p: &&Piece| {
        DOES.iter().all(|k| {
            let now = p.now.get(*k).filter(|v| **v != "");
            slim.get(*k) == now
        })
    };
    let best = pieces.iter().filter(full);
    let Some(best) = best.max_by_key(|p| alike(&slim, p.now)) else {
        return false;
    };
    remember(button, best);
    true
}

fn remember(button: &mut Button, piece: &Piece) {
    let link = json!({"board": piece.board, "group": piece.group, "was": piece.now});
    button.insert("fromHome".into(), link);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::boards;
    use crate::home::Entity;

    fn boards(cards: Value) -> Vec<Board> {
        let a = json!({"friendly_name": "Sala", "supported_color_modes": ["onoff"]});
        let light = Entity::read("light.sala", "on", a.as_object().unwrap());
        let entities = [("light.sala".to_owned(), light)].into();
        let config = json!({"views": [{"title": "V", "cards": cards}]});
        vec![boards::read("Camera", "", &config, &entities)]
    }
    fn light(name: &str, icon: &str) -> Value {
        json!({"type": "tile", "entity": "light.sala", "name": name, "icon": icon})
    }
    fn red(color: Value) -> Value {
        json!({"type": "shortcut", "label": "Rosso", "icon": "mdi:circle", "tap_action": {"action": "perform-action",
            "perform_action": "light.turn_on", "target": {"entity_id": "light.sala"}, "data": {"rgb_color": color}}})
    }
    fn page(boards: &[Board]) -> Value {
        let pieces = &boards[0].groups[0].pieces;
        let buttons: Vec<&Value> = pieces.iter().map(|p| &p.button).collect();
        json!({"pages": {"P": {"buttons": buttons}}})
    }

    #[test]
    fn follows_changes_but_leaves_those_of_the_studio() {
        let old = boards(json!([light("Luce", "mdi:lamp"), red(json!([255, 0, 0]))]));
        let mut config = page(&old);
        assert_eq!(refresh(&mut config, &old), 0, "nothing changed");
        config["pages"]["P"]["buttons"][0]["name"] = json!("La mia");
        config["pages"]["P"]["buttons"][0]["x"] = json!(3);
        let new = boards(json!([
            light("Lampada", "mdi:ceiling-light"),
            red(json!([200, 0, 0]))
        ]));
        assert_eq!(refresh(&mut config, &new), 2);
        let b = &config["pages"]["P"]["buttons"];
        assert_eq!(
            (&b[0]["name"], &b[0]["icon"], &b[0]["x"]),
            (&json!("La mia"), &json!("mdi:ceiling-light"), &json!(3))
        );
        assert_eq!(b[1]["data"], json!({"rgb_color": [200, 0, 0]}));
        assert_eq!(refresh(&mut config, &new), 0, "only once");
        // Removed from the dashboard: on the deck it stays.
        assert_eq!(refresh(&mut config, &boards(json!([]))), 0);
        // Only one of two identical ones is left: the missing one doesn't take its place.
        let two = boards(json!([light("A", "mdi:a"), light("B", "mdi:b")]));
        assert_eq!(
            refresh(&mut page(&two), &boards(json!([light("B", "mdi:b")]))),
            0
        );
        config["pages"]["P"]["buttons"][0]["fromHome"] = json!(false);
        assert_eq!(
            refresh(&mut config, &old),
            1,
            "the first one no longer follows"
        );
    }

    #[test]
    fn earlier_pieces_are_recognized() {
        let old = boards(json!([
            light("Luce", "mdi:lamp"),
            light("Altra", "mdi:sofa")
        ]));
        let mut config = json!({"pages": {"P": {"buttons": [
            {"name": "Altra", "icon": "mdi:sofa", "elementType": "button", "actionType": "home_assistant", "actionValue": "light.sala", "widgetData": ""},
            {"name": "Sito", "elementType": "button", "actionType": "url", "actionValue": "x"},
            null,
            {"elementType": "folder", "folder": {"buttons": [{"name": "Mia", "elementType": "button", "actionType": "home_assistant", "actionValue": "light.sala"}]}}
        ]}}});
        assert_eq!(refresh(&mut config, &old), 2);
        let new = boards(json!([
            light("Luce", "mdi:lamp"),
            light("Divano", "mdi:sofa")
        ]));
        refresh(&mut config, &new);
        let b = &config["pages"]["P"]["buttons"];
        assert_eq!(b[0]["name"], "Divano");
        assert!(b[1].get("fromHome").is_none());
        assert_eq!(b[3]["folder"]["buttons"][0]["name"], "Mia");
    }
}
