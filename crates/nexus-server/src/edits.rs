//! What an AI app can change: the pages of the deck, the widgets, the wallpapers and the home.
//! Every change is first worked out, then shown on the screen, and made only after a yes. Those of
//! Nexus can be undone from the Studio.

use crate::{App, Question, api, mcp::Said, mcp::named, mcp::programs, view};
use nexus_config::{ConfigError, Widget, widgets};
use nexus_core::{HOME, LIGHT};
use nexus_links::Entity;
use nexus_text::tr;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::{Arc, PoisonError};

/// As in the Studio.
const GRID_MOST: u32 = 20;
/// In one question: they must be readable.
const ITEMS_MOST: usize = 40;
const TEXT_MOST: usize = 2000;
/// Changes that can still be undone.
const KEPT: usize = 20;
const NO_ROOM: &str =
    "There is no room on that page: ask for more rows or columns, or free some cells";

/// Something that was one way and becomes another: turned around, it undoes itself.
#[derive(Debug, Clone)]
pub(crate) enum Edit {
    Page {
        name: String,
        /// Its turn among the pages.
        at: usize,
        before: Option<Value>,
        after: Option<Value>,
    },
    Widgets(Vec<(Option<Widget>, Option<Widget>)>),
    Wallpapers {
        before: Option<String>,
        after: Option<String>,
    },
}

/// One that was made.
#[derive(Debug, Clone)]
pub(crate) struct Change {
    id: u64,
    when: i64,
    title: String,
    /// Missing for the home: what it did can't be taken back.
    edit: Option<Edit>,
    undone: bool,
}

/// Worked out, not made yet.
struct Plan {
    title: String,
    lines: Vec<String>,
    edit: Edit,
    /// The items of the page that get the icon of a program.
    icons: Vec<(usize, PathBuf)>,
}

impl Edit {
    fn turned(self) -> Self {
        match self {
            Self::Page {
                name,
                at,
                before,
                after,
            } => Self::Page {
                name,
                at,
                before: after,
                after: before,
            },
            Self::Widgets(all) => Self::Widgets(all.into_iter().map(|(b, a)| (a, b)).collect()),
            Self::Wallpapers { before, after } => Self::Wallpapers {
                before: after,
                after: before,
            },
        }
    }

    /// Only if things are still as they were: what the user did in the meantime wins.
    fn make(&self, app: &App) -> Result<(), ConfigError> {
        match self {
            Self::Page {
                name,
                at,
                before,
                after,
            } => {
                let (mut config, revision) = app.desk.raw_config()?;
                put_page(&mut config, name, *at, before.as_ref(), after.as_ref())?;
                app.desk.save_config(&config, &revision).map(drop)
            }
            Self::Widgets(all) => app.desk.change_widgets(all),
            Self::Wallpapers { before, after } => {
                let (mut screens, mark) = app.desk.screen_settings();
                if screens.active != *before {
                    return Err(ConfigError::Stale);
                }
                screens.active.clone_from(after);
                app.desk.set_screens(screens, Some(&mark))
            }
        }
    }
}

fn put_page(
    config: &mut Value,
    name: &str,
    at: usize,
    before: Option<&Value>,
    after: Option<&Value>,
) -> Result<(), ConfigError> {
    let pages = config["pages"].as_object_mut().ok_or(ConfigError::Stale)?;
    if pages.get(name) != before {
        return Err(ConfigError::Stale);
    }
    match after {
        Some(page) if before.is_some() => {
            pages.insert(name.into(), page.clone());
        }
        Some(page) => {
            pages.shift_insert(at.min(pages.len()), name.into(), page.clone());
        }
        None => {
            pages.shift_remove(name);
            let seen = pages.iter().find(|(_, p)| p["isHidden"] != true);
            let next = seen.map(|(n, _)| n.clone()).ok_or_else(|| {
                ConfigError::Invalid(tr!("At least one visible page is needed").into())
            })?;
            if config["active_page"] == name {
                config["active_page"] = json!(next);
            }
        }
    }
    Ok(())
}

// ---- Asking and doing

/// One question at a time, or a yes could be for another one.
async fn agreed(app: &App, title: &str, lines: Vec<String>) -> Result<(), String> {
    let _one = app
        .asking
        .try_lock()
        .map_err(|_| "Another question is already on the user's screen: wait for it")?;
    let question = Question {
        title: title.to_owned(),
        lines,
    };
    match (app.host.ask)(question).await {
        Some(true) => Ok(()),
        Some(false) => Err("The user said no. Don't try again unless they bring it up".into()),
        None => Err("Nexus asked on the PC's screen and nobody answered. Nothing changed".into()),
    }
}

fn remember(app: &App, title: String, edit: Option<Edit>) {
    let mut all = app.changes.lock().unwrap_or_else(PoisonError::into_inner);
    let id = all.last().map_or(1, |c| c.id + 1);
    if all.len() == KEPT {
        all.remove(0);
    }
    all.push(Change {
        id,
        when: nexus_apps::now_ms(),
        title,
        edit,
        undone: false,
    });
}

async fn carry_out(app: &Arc<App>, mut plan: Plan) -> Said {
    agreed(app, &plan.title, plan.lines).await?;
    let desk = app.clone();
    let work = move || {
        if let Edit::Page {
            after: Some(page), ..
        } = &mut plan.edit
        {
            for (i, path) in plan.icons {
                if let Ok(icon) = api::icon_of(&desk, &path) {
                    page["buttons"][i]["icon"] = json!(icon);
                }
            }
        }
        plan.edit.make(&desk).map(|()| plan.edit)
    };
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(edit)) => {
            remember(app, plan.title, Some(edit));
            Ok("Done. The user can undo it in Nexus Studio, Connections, AI".into())
        }
        Ok(Err(ConfigError::Stale)) => {
            Err("It changed while the user was being asked: look again and retry".into())
        }
        Ok(Err(e)) => Err(e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// For the Studio, newest first.
pub(crate) fn list(app: &App) -> Vec<Value> {
    let all = app.changes.lock().unwrap_or_else(PoisonError::into_inner);
    let one = |c: &Change| json!({ "id": c.id, "when": c.when, "title": c.title, "undone": c.undone, "can": c.edit.is_some() });
    all.iter().rev().map(one).collect()
}

/// It blocks for a moment.
pub(crate) fn undo(app: &App, id: u64) -> Result<(), String> {
    let mut all = app.changes.lock().unwrap_or_else(PoisonError::into_inner);
    let change = all.iter_mut().find(|c| c.id == id && !c.undone);
    let gone = || tr!("This change can't be undone any more").to_owned();
    let change = change.ok_or_else(gone)?;
    let edit = change.edit.clone().ok_or_else(gone)?;
    edit.turned().make(app).map_err(|e| match e {
        ConfigError::Stale => {
            tr!("It was changed again after that: undo the later change first, or fix it by hand")
                .into()
        }
        e => e.to_string(),
    })?;
    change.undone = true;
    Ok(())
}

// ---- Words

/// Without what could hide or turn around the text of the question.
fn clean(text: &str, most: usize) -> String {
    let hidden = |c: char| {
        (c.is_control() && c != '\n')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    let kept = text.chars().filter(|c| !hidden(*c)).take(most);
    kept.collect::<String>().trim().to_owned()
}

fn short(text: &str) -> String {
    clean(text, 60).replace('\n', " ")
}

fn read<T: serde::de::DeserializeOwned>(with: &Value) -> Result<T, String> {
    serde_json::from_value(with.clone()).map_err(|e| format!("Wrong arguments: {e}"))
}

// ---- The deck

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageEdit {
    page: String,
    #[serde(default)]
    new: bool,
    #[serde(default)]
    delete: bool,
    rows: Option<u32>,
    columns: Option<u32>,
    #[serde(default)]
    add: Vec<Item>,
    #[serde(default)]
    change: Vec<Moved>,
    #[serde(default)]
    remove: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    what: String,
    #[serde(default)]
    target: String,
    name: Option<String>,
    icon: Option<String>,
    x: Option<u32>,
    y: Option<u32>,
    w: Option<u32>,
    h: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Moved {
    id: usize,
    name: Option<String>,
    icon: Option<String>,
    x: Option<u32>,
    y: Option<u32>,
    w: Option<u32>,
    h: Option<u32>,
}

pub(crate) const ITEMS: [&str; 19] = [
    "app",
    "website",
    "page",
    "home",
    "home_level",
    "volume",
    "brightness",
    "music",
    "lyrics",
    "pc_load",
    "batteries",
    "weather",
    "calendar",
    "game",
    "pc_time",
    "timer",
    "stopwatch",
    "audio_output",
    "microphone",
];

pub(crate) async fn page(app: &Arc<App>, who: &str, with: &Value) -> Said {
    let edit: PageEdit = read(with)?;
    let plan = plan_page(app, who, edit).await?;
    carry_out(app, plan).await
}

async fn plan_page(app: &Arc<App>, who: &str, edit: PageEdit) -> Result<Plan, String> {
    let (config, _) = app.desk.raw_config().map_err(|e| e.to_string())?;
    let pages = config["pages"].as_object().ok_or("There are no pages")?;
    let name = clean(&edit.page, 40).replace('\n', " ");
    if name.is_empty() {
        return Err("\"page\" is missing".into());
    }
    let there = pages.keys().position(|n| *n == name);
    let before = pages.get(&name).cloned();
    match (&before, edit.new) {
        (Some(_), true) => return Err("There is already a page with this name".into()),
        (None, false) => {
            return Err("There is no such page: see list_deck, or ask for a new one".into());
        }
        _ => {}
    }
    let at = there.unwrap_or(pages.len());
    if edit.delete {
        if before.is_none() {
            return Err("A new page can't be deleted".into());
        }
        return Ok(Plan {
            title: tr!(
                "{who} wants to delete the page “{page}”",
                who = who,
                page = name
            ),
            lines: Vec::new(),
            edit: Edit::Page {
                name,
                at,
                before,
                after: None,
            },
            icons: Vec::new(),
        });
    }
    if edit.add.len() + edit.change.len() + edit.remove.len() > ITEMS_MOST {
        return Err(format!("At most {ITEMS_MOST} items at a time"));
    }
    let mut page = before
        .clone()
        .unwrap_or_else(|| json!({ "rows": 3, "cols": 6, "isHidden": false, "buttons": [] }));
    let mut lines = Vec::new();
    let mut size = |key: &str, wanted: Option<u32>| match wanted {
        Some(n) if !(1..=GRID_MOST).contains(&n) => {
            Err(format!("Rows and columns go from 1 to {GRID_MOST}"))
        }
        Some(n) if page[key] != n => {
            page[key] = json!(n);
            Ok(true)
        }
        _ => Ok(false),
    };
    let resized = size("rows", edit.rows)? | size("cols", edit.columns)?;
    let grid = [&page["cols"], &page["rows"]].map(|n| n.as_u64().unwrap_or(1) as u32);
    if resized {
        lines.push(tr!(
            "Makes it {rows} rows by {columns} columns",
            rows = grid[1],
            columns = grid[0]
        ));
    }
    let mut buttons = page["buttons"].as_array().cloned().unwrap_or_default();
    let known = |buttons: &[Value], i: usize| {
        let there = buttons.get(i).is_some_and(Value::is_object);
        there
            .then_some(())
            .ok_or(format!("There is no item {i} on that page: see list_deck"))
    };
    for i in edit.remove {
        known(&buttons, i)?;
        lines.push(tr!("Removes “{name}”", name = title(&buttons[i])));
        // The others keep their number.
        buttons[i] = Value::Null;
    }
    let mut touched = Vec::new();
    for m in edit.change {
        known(&buttons, m.id)?;
        let was = title(&buttons[m.id]);
        let b = &mut buttons[m.id];
        let old = spot(b);
        if let Some(new) = m.name.map(|n| short(&n)) {
            b["name"] = json!(new);
        }
        if let Some(icon) = m.icon {
            b["icon"] = json!(icon_name(&icon)?);
        }
        for (key, to) in [("x", m.x), ("y", m.y), ("w", m.w), ("h", m.h)] {
            if let Some(to) = to {
                b[key] = json!(to);
            }
        }
        touched.push(m.id);
        lines.push(match (title(b) != was, spot(b) != old) {
            (true, false) => tr!("“{old}” becomes “{new}”", old = was, new = title(b)),
            (true, true) => tr!(
                "Moves “{old}”, which becomes “{new}”",
                old = was,
                new = title(b)
            ),
            (false, true) => tr!("Moves or resizes “{name}”", name = was),
            (false, false) => tr!("Changes the icon of “{name}”", name = was),
        });
    }
    if resized {
        touched = (0..buttons.len())
            .filter(|i| buttons[*i].is_object())
            .collect();
    }
    if let Some(i) = touched
        .iter()
        .find(|i| !fits(&buttons, spot(&buttons[**i]), Some(**i), grid))
    {
        return Err(format!(
            "\"{}\" would end up outside the page or on another item",
            title(&buttons[*i])
        ));
    }
    let mut icons = Vec::new();
    for item in edit.add {
        let wanted = [item.x, item.y];
        let (mut made, line, program) = make(app, &config, item).await?;
        let [_, _, w, h] = spot(&made);
        let place = match wanted {
            [Some(x), Some(y)] => Some([x, y, w, h]).filter(|s| fits(&buttons, *s, None, grid)),
            _ => free(&buttons, w, h, grid),
        };
        let [x, y, w, h] = place.ok_or(NO_ROOM)?;
        for (key, value) in [("x", x), ("y", y), ("w", w), ("h", h)] {
            made[key] = json!(value);
        }
        if let Some(program) = program {
            icons.push((buttons.len(), program));
        }
        lines.push(line);
        buttons.push(made);
    }
    if icons.is_empty() {
        while buttons.last().is_some_and(Value::is_null) {
            buttons.pop();
        }
    }
    page["buttons"] = json!(buttons);
    if before.as_ref() == Some(&page) {
        return Err("Nothing would change".into());
    }
    let title = match before {
        Some(_) => tr!(
            "{who} wants to change the page “{page}”",
            who = who,
            page = name
        ),
        None => tr!(
            "{who} wants to make the page “{page}”",
            who = who,
            page = name
        ),
    };
    Ok(Plan {
        title,
        lines,
        edit: Edit::Page {
            name,
            at,
            before,
            after: Some(page),
        },
        icons,
    })
}

fn title(button: &Value) -> String {
    let name = short(button["name"].as_str().unwrap_or_default());
    match name.is_empty() {
        true => tr!("Without a name").into(),
        false => name,
    }
}

/// Column, row, width and height.
fn spot(b: &Value) -> [u32; 4] {
    let n = |key: &str| b[key].as_u64().and_then(|n| u32::try_from(n).ok());
    let side = |key: &str| n(key).filter(|n| *n > 0).unwrap_or(1);
    [
        n("x").unwrap_or(0),
        n("y").unwrap_or(0),
        side("w"),
        side("h"),
    ]
}

fn fits(all: &[Value], [x, y, w, h]: [u32; 4], except: Option<usize>, grid: [u32; 2]) -> bool {
    let inside = x.saturating_add(w) <= grid[0] && y.saturating_add(h) <= grid[1];
    let on = |b: &Value| {
        let [bx, by, bw, bh] = spot(b);
        x < bx.saturating_add(bw)
            && bx < x.saturating_add(w)
            && y < by.saturating_add(bh)
            && by < y.saturating_add(h)
    };
    let mut others = all
        .iter()
        .enumerate()
        .filter(|(i, b)| Some(*i) != except && b.is_object());
    inside && !others.any(|(_, b)| on(b))
}

/// The first free place, also trying to shrink the item, as in the Studio.
fn free(all: &[Value], w: u32, h: u32, grid: [u32; 2]) -> Option<[u32; 4]> {
    [(w, h), (w.min(2), 1), (1, 1)]
        .into_iter()
        .find_map(|(w, h)| {
            let mut cells = (0..grid[1]).flat_map(|y| (0..grid[0]).map(move |x| [x, y, w, h]));
            cells.find(|s| fits(all, *s, None, grid))
        })
}

fn icon_name(icon: &str) -> Result<&str, String> {
    let word = |w: &str| {
        !w.is_empty()
            && w.len() < 60
            && w.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let good = match icon.split_once(' ') {
        Some((family, name)) => {
            matches!(family, "fa-solid" | "fa-regular" | "fa-brands")
                && name.strip_prefix("fa-").is_some_and(word)
        }
        None => icon.strip_prefix("mdi:").is_some_and(word),
    };
    good.then_some(icon).ok_or(format!(
        "\"{icon}\" isn't an icon: use \"fa-solid fa-NAME\" or \"mdi:NAME\""
    ))
}

/// The item, how to say it, and the program whose icon it takes.
async fn make(
    app: &Arc<App>,
    config: &Value,
    item: Item,
) -> Result<(Value, String, Option<PathBuf>), String> {
    let target = item.target.trim();
    let mut more = Map::new();
    let mut own = |key: &str, value: &str| more.insert(key.into(), json!(value));
    let mut program = None;
    let button = "button";
    // Kind, name, icon, size and what it does.
    let (kind, name, icon, size, does) = match item.what.as_str() {
        "app" => {
            let all = programs(app).await?;
            let found = all.iter().find(|p| named(p).eq_ignore_ascii_case(target));
            let found = found.ok_or(format!("There is no app \"{target}\": see find_apps"))?;
            let path = found["path"].as_str().unwrap_or_default();
            own("actionType", "exe");
            own("actionValue", path);
            own("processName", found["exe"].as_str().unwrap_or_default());
            if item.icon.is_none() {
                program = Some(PathBuf::from(path));
            }
            let name = named(found).to_owned();
            let does = tr!("opens {what}", what = name);
            (button, name, "fa-solid fa-rocket".to_owned(), (1, 1), does)
        }
        "website" => {
            let good = ["https://", "http://"]
                .iter()
                .any(|s| target.starts_with(s));
            if !good
                || target.len() > 300
                || target != clean(target, 300)
                || target.contains(char::is_whitespace)
            {
                return Err(
                    "\"target\" is a web address of at most 300 letters, with https://".into(),
                );
            }
            own("actionType", "url");
            own("actionValue", target);
            let host = target.split('/').nth(2).unwrap_or_default().to_owned();
            let does = tr!("opens {what}", what = target);
            (button, host, "fa-solid fa-globe".into(), (1, 1), does)
        }
        "page" => {
            if config["pages"].get(target).is_none() {
                return Err(format!("There is no page \"{target}\": see list_deck"));
            }
            own("actionType", "change_page");
            own("actionValue", target);
            let does = tr!("goes to the page {what}", what = target);
            (
                button,
                target.into(),
                "fa-solid fa-arrow-right".into(),
                (1, 1),
                does,
            )
        }
        what @ ("home" | "home_level") => {
            let e = entity(app, target).await?;
            let does = tr!(
                "Home Assistant, {what}",
                what = format!("{} ({})", short(&e.name), e.id)
            );
            let icon = match e.icon.is_empty() {
                true => "fa-solid fa-lightbulb".into(),
                false => e.icon,
            };
            if what == "home" {
                own("actionType", "home_assistant");
                own("actionValue", &e.id);
                (button, e.name, icon, (1, 1), does)
            } else if e.level.is_some() {
                own("widgetData", &format!("{HOME}{}", e.id));
                ("category_volume", e.name, icon, (2, 1), does)
            } else {
                return Err(format!("\"{target}\" has no level to change: use \"home\""));
            }
        }
        "volume" => {
            let settings = app.desk.config().map_err(|e| e.to_string())?;
            let found = view::choices(&settings)
                .into_iter()
                .find(|c| c.id == target && !c.id.starts_with(HOME) && !c.id.starts_with(LIGHT));
            let found =
                found.ok_or(format!("There is no volume \"{target}\": see list_volumes"))?;
            own("widgetData", target);
            let does = tr!("volume of {what}", what = found.name);
            (
                "category_volume",
                found.name.clone(),
                "fa-solid fa-volume-high".into(),
                (2, 1),
                does,
            )
        }
        "brightness" => {
            let id = if target.is_empty() || target == "all" {
                "*"
            } else {
                target
            };
            let screens = app.desk.screens.state().monitors;
            if id != "*" && !screens.iter().any(|m| m.id == id) {
                return Err("There is no such screen: see pc_status".into());
            }
            own("widgetData", &format!("{LIGHT}{id}"));
            let name = tr!("Brightness").to_owned();
            (
                "category_volume",
                name.clone(),
                "fa-solid fa-sun".into(),
                (2, 1),
                name,
            )
        }
        "pc_load" => {
            if !["cpu", "gpu", "ram"].contains(&target) {
                return Err("\"target\" is cpu, gpu or ram".into());
            }
            own("widgetData", target);
            let name = target.to_uppercase();
            (
                "sys_stat",
                name.clone(),
                "fa-solid fa-microchip".into(),
                (2, 1),
                name,
            )
        }
        "timer" => {
            let minutes = target.parse::<u32>().ok().filter(|m| (1..=999).contains(m));
            let minutes = minutes.ok_or("\"target\" is how many minutes, from 1 to 999")?;
            own("widgetData", &minutes.to_string());
            let does = tr!("{minutes} minutes", minutes = minutes);
            (
                "timer",
                "Timer".into(),
                "fa-solid fa-hourglass-half".into(),
                (2, 1),
                does,
            )
        }
        other => {
            let (kind, name, icon, size) = match other {
                "music" => ("media", tr!("Music"), "music", (3, 2)),
                "lyrics" => ("lyrics", tr!("Lyrics"), "align-center", (3, 2)),
                "batteries" => ("battery", tr!("Batteries"), "battery-half", (2, 2)),
                "weather" => ("weather", tr!("Weather"), "cloud-sun", (2, 1)),
                "calendar" => ("calendar", tr!("Calendar"), "calendar", (3, 3)),
                "game" => ("game_session", tr!("Game session"), "gamepad", (3, 2)),
                "pc_time" => ("hours", tr!("Time at the PC"), "hourglass-end", (3, 2)),
                "stopwatch" => ("stopwatch", tr!("Stopwatch"), "stopwatch", (2, 1)),
                "audio_output" => ("audio_output", tr!("Audio output"), "headphones", (1, 1)),
                "microphone" => ("audio_input", tr!("Microphone"), "microphone", (1, 1)),
                _ => return Err(format!("\"what\" is one of: {}", ITEMS.join(", "))),
            };
            (
                kind,
                name.to_owned(),
                format!("fa-solid fa-{icon}"),
                size,
                name.to_owned(),
            )
        }
    };
    let name = item
        .name
        .as_deref()
        .map(short)
        .unwrap_or_else(|| short(&name));
    let icon = match &item.icon {
        Some(chosen) => icon_name(chosen)?.to_owned(),
        None => icon,
    };
    let line = match does == name {
        true => tr!("Adds “{name}”", name = name),
        false => tr!("Adds “{name}”: {what}", name = name, what = does),
    };
    let mut made = json!({
        "name": name, "icon": icon, "elementType": kind, "actionType": "", "actionValue": "", "showLabel": true,
        "w": item.w.unwrap_or(size.0).max(1), "h": item.h.unwrap_or(size.1).max(1),
    });
    if let Some(made) = made.as_object_mut() {
        made.append(&mut more);
    }
    Ok((made, line, program))
}

// ---- The widgets

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WidgetsEdit {
    #[serde(default)]
    add: Vec<Dress>,
    #[serde(default)]
    change: Vec<Dress>,
    #[serde(default)]
    remove: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Dress {
    /// Only to change one.
    id: Option<String>,
    /// Only to add one.
    kind: Option<String>,
    screen: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    w: Option<f64>,
    h: Option<f64>,
    text: Option<String>,
    look: Option<Map<String, Value>>,
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "clock" => tr!("Clock"),
        "note" => tr!("Note"),
        "sound" => tr!("Sound wave"),
        "voice" => tr!("Microphone wave"),
        "stats" => tr!("CPU, GPU and RAM"),
        "lyrics" => tr!("Lyrics"),
        "weather" => tr!("Weather"),
        "media" => tr!("Music"),
        _ => tr!("Appointments"),
    }
}

/// How big they start, in points, as in the Studio.
fn start_size(kind: &str) -> (f64, f64) {
    match kind {
        "clock" => (300.0, 150.0),
        "note" => (260.0, 220.0),
        "sound" => (460.0, 140.0),
        "voice" => (300.0, 100.0),
        "stats" => (260.0, 130.0),
        "lyrics" => (420.0, 200.0),
        "weather" => (300.0, 150.0),
        "media" => (360.0, 130.0),
        _ => (280.0, 260.0),
    }
}

pub(crate) fn widgets(app: &App) -> Value {
    let all = app.desk.settings().borrow().widgets.clone();
    let one = |w: Widget| {
        let mut look = json!(w.look);
        if let Some(look) = look.as_object_mut() {
            look.retain(|_, v| !v.is_null());
        }
        json!({ "id": w.id, "kind": w.kind, "screen": w.screen, "x": w.x, "y": w.y, "w": w.w, "h": w.h, "look": look })
    };
    all.into_iter().map(one).collect()
}

pub(crate) async fn dress(app: &Arc<App>, who: &str, with: &Value) -> Said {
    let edit: WidgetsEdit = read(with)?;
    let plan = plan_widgets(app, who, edit)?;
    carry_out(app, plan).await
}

fn plan_widgets(app: &App, who: &str, edit: WidgetsEdit) -> Result<Plan, String> {
    let count = edit.add.len() + edit.change.len() + edit.remove.len();
    if count == 0 || count > ITEMS_MOST {
        return Err(format!("From 1 to {ITEMS_MOST} widgets at a time"));
    }
    let now = app.desk.settings().borrow().widgets.clone();
    let screens = app.desk.screens.state().monitors;
    let find = |id: &str| {
        let found = now.iter().find(|w| w.id == id).cloned();
        found.ok_or(format!("There is no widget \"{id}\": see list_widgets"))
    };
    let where_is = |id: &str| {
        let found = screens.iter().find(|m| m.id == id);
        found.map_or_else(|| tr!("a missing screen").to_owned(), |m| m.name.clone())
    };
    let mut lines = Vec::new();
    let mut pairs: Vec<(Option<Widget>, Option<Widget>)> = Vec::new();
    for id in edit.remove {
        let old = find(&id)?;
        lines.push(tr!(
            "Removes “{what}” from the screen {screen}",
            what = kind_name(&old.kind),
            screen = where_is(&old.screen)
        ));
        pairs.push((Some(old), None));
    }
    for d in edit.change {
        let old = find(d.id.as_deref().unwrap_or_default())?;
        if pairs
            .iter()
            .any(|(b, _)| b.as_ref().is_some_and(|b| b.id == old.id))
        {
            return Err("The same widget is there twice".into());
        }
        let mut new = old.clone();
        let text = put_on(&mut new, d, &screens)?;
        lines.push(tr!(
            "Changes “{what}” on the screen {screen}",
            what = kind_name(&new.kind),
            screen = where_is(&new.screen)
        ));
        lines.extend(text);
        pairs.push((Some(old), Some(tidy(new)?)));
    }
    for d in edit.add {
        let kind = d.kind.clone().unwrap_or_default();
        if !widgets::KINDS.contains(&kind.as_str()) {
            return Err(format!("\"kind\" is one of: {}", widgets::KINDS.join(", ")));
        }
        let main = screens.iter().find(|m| m.primary).or(screens.first());
        let screen = match &d.screen {
            Some(id) => screens.iter().find(|m| m.id == *id),
            None => main,
        };
        let screen = screen.ok_or("There is no such screen: see pc_status")?;
        let (w, h) = start_size(&kind);
        let side = |points: f64, pixels: i32| {
            (points * screen.scale.max(1.0) / f64::from(pixels.max(1))).min(1.0)
        };
        let (w, h) = (
            d.w.unwrap_or(side(w, screen.area.w)),
            d.h.unwrap_or(side(h, screen.area.h)),
        );
        let gone = |w: &Widget| {
            pairs
                .iter()
                .any(|(b, _)| b.as_ref().is_some_and(|b| b.id == w.id))
        };
        let taken: Vec<_> = now
            .iter()
            .filter(|w| !gone(w))
            .chain(pairs.iter().filter_map(|(_, a)| a.as_ref()))
            .filter(|w| w.screen == screen.id)
            .collect();
        let (x, y) = corner(&taken, w, h);
        let id = format!("ai-{}-{}", nexus_apps::now_ms(), pairs.len());
        let mut new = Widget {
            id,
            kind,
            screen: screen.id.clone(),
            x,
            y,
            w,
            h,
            ..Default::default()
        };
        let text = put_on(&mut new, d, &screens)?;
        lines.push(tr!(
            "Puts “{what}” on the screen {screen}",
            what = kind_name(&new.kind),
            screen = where_is(&new.screen)
        ));
        lines.extend(text);
        pairs.push((None, Some(tidy(new)?)));
    }
    if pairs.iter().all(|(before, after)| before == after) {
        return Err("Nothing would change".into());
    }
    Ok(Plan {
        title: tr!(
            "{who} wants to change the widgets on the desktop",
            who = who
        ),
        lines,
        edit: Edit::Widgets(pairs),
        icons: Vec::new(),
    })
}

/// The first free place from the top right going down: icons are on the left.
fn corner(taken: &[&Widget], w: f64, h: f64) -> (f64, f64) {
    const STEP: f64 = 0.01;
    const EDGE: f64 = 0.02;
    let free = |x: f64, y: f64| {
        !taken.iter().any(|t| {
            x < t.x + t.w + STEP && t.x < x + w + STEP && y < t.y + t.h + STEP && t.y < y + h + STEP
        })
    };
    let mut x = 1.0 - w - EDGE;
    while x >= 0.0 {
        let mut y = EDGE * 3.0;
        while y + h + EDGE <= 1.0 {
            if free(x, y) {
                return (x, y);
            }
            y += STEP;
        }
        x -= STEP;
    }
    ((1.0 - w).max(0.0) / 2.0, (1.0 - h).max(0.0) / 2.0)
}

/// What was asked on the widget. It gives the line for a new text.
fn put_on(
    w: &mut Widget,
    d: Dress,
    screens: &[nexus_screens::Monitor],
) -> Result<Option<String>, String> {
    if let Some(screen) = d.screen {
        if !screens.iter().any(|m| m.id == screen) {
            return Err("There is no such screen: see pc_status".into());
        }
        w.screen = screen;
    }
    for (side, wanted) in [
        (&mut w.x, d.x),
        (&mut w.y, d.y),
        (&mut w.w, d.w),
        (&mut w.h, d.h),
    ] {
        if let Some(wanted) = wanted {
            if !(0.0..=1.0).contains(&wanted) {
                return Err("x, y, w and h are parts of the screen, from 0 to 1".into());
            }
            *side = wanted;
        }
    }
    if let Some(look) = d.look {
        let mut all = json!(w.look);
        for (key, value) in look {
            if all.get(&key).is_none() {
                return Err(format!("There is no \"{key}\" in the look of a widget"));
            }
            all[key] = value;
        }
        w.look = read(&all)?;
    }
    let Some(text) = d.text else { return Ok(None) };
    if w.kind != "note" {
        return Err("Only notes have a text".into());
    }
    if text.chars().count() > TEXT_MOST {
        return Err(format!("A text has at most {TEXT_MOST} letters"));
    }
    w.text = clean(&text, TEXT_MOST);
    Ok(Some(tr!("It says: {text}", text = w.text)))
}

fn tidy(widget: Widget) -> Result<Widget, String> {
    let all = widgets::tidy(vec![widget], &[]);
    all.into_iter()
        .next()
        .ok_or("That widget can't be made".into())
}

// ---- The wallpapers

pub(crate) fn wallpapers(app: &App) -> Value {
    let (screens, _) = app.desk.screen_settings();
    let one = |s: &nexus_config::WallSet| json!({ "id": s.id, "name": s.name, "in_use": screens.active.as_ref() == Some(&s.id) });
    screens.sets.iter().map(one).collect()
}

pub(crate) async fn wallpaper(app: &Arc<App>, who: &str, id: &str) -> Said {
    let (screens, _) = app.desk.screen_settings();
    let set = screens.sets.iter().find(|s| s.id == id);
    let set = set.ok_or("There is no such group: see list_wallpapers")?;
    if screens.active.as_deref() == Some(id) {
        return Ok("It's already in use".into());
    }
    let plan = Plan {
        title: tr!("{who} wants to change the wallpapers", who = who),
        lines: vec![tr!("Uses the group “{name}”", name = set.name)],
        edit: Edit::Wallpapers {
            before: screens.active.clone(),
            after: Some(id.to_owned()),
        },
        icons: Vec::new(),
    };
    carry_out(app, plan).await
}

// ---- The home

/// Among those on the pages, or else among all.
async fn entity(app: &App, id: &str) -> Result<Entity, String> {
    let here = app
        .desk
        .links
        .subscribe()
        .borrow()
        .entities
        .get(id)
        .cloned();
    if let Some(e) = here {
        return Ok(e);
    }
    let all = app
        .desk
        .links
        .home_entities()
        .await
        .map_err(|e| e.to_string())?;
    let found = all.into_iter().map(|l| l.entity).find(|e| e.id == id);
    found.ok_or(format!("There is no \"{id}\" at home: see find_home_items"))
}

pub(crate) async fn find_home(app: &App, name: &str) -> Said {
    let name = name.to_lowercase();
    let mut all = app
        .desk
        .links
        .home_entities()
        .await
        .map_err(|e| e.to_string())?;
    all.retain(|l| {
        let texts = [&l.entity.id, &l.entity.name, &l.area];
        texts.iter().any(|t| t.to_lowercase().contains(&name))
    });
    let one = |l: &nexus_links::Listed| json!({ "id": l.entity.id, "name": l.entity.name, "area": l.area, "state": l.entity.state, "level": l.entity.level });
    Ok(all.iter().take(40).map(one).collect())
}

pub(crate) async fn home(app: &Arc<App>, who: &str, with: &Value) -> Said {
    let id = with["id"].as_str().unwrap_or_default();
    let known = app
        .desk
        .links
        .subscribe()
        .borrow()
        .entities
        .get(id)
        .cloned();
    let known = known
        .ok_or("That item isn't on the pages of the deck: see home_status, or propose to add it")?;
    if app.desk.links.home_risky(id) {
        return Err("Locks, alarms, gates and doors are only for the user".into());
    }
    let kind = id.split_once('.').map_or("", |(kind, _)| kind);
    let name = short(&known.name);
    if let Some(level) = with["level"].as_u64() {
        let level = u8::try_from(level).ok().filter(|l| *l <= 100);
        let level = level.ok_or("\"level\" goes from 0 to 100")?;
        if known.level.is_none() {
            return Err("That item has no level".into());
        }
        let title = tr!(
            "{who} wants to set “{name}” to {level}%",
            who = who,
            name = name,
            level = level
        );
        agreed(app, &title, vec![known.id]).await?;
        app.desk.links.home_level(id, level);
        remember(app, title, None);
        return Ok("Done".into());
    }
    let switch = matches!(
        kind,
        "light"
            | "switch"
            | "fan"
            | "input_boolean"
            | "climate"
            | "humidifier"
            | "siren"
            | "remote"
            | "media_player"
            | "group"
    );
    let (service, title) = match with["do"].as_str().unwrap_or_default() {
        "on" if switch => (
            Some("homeassistant.turn_on"),
            tr!("{who} wants to turn on “{name}”", who = who, name = name),
        ),
        "off" if switch => (
            Some("homeassistant.turn_off"),
            tr!("{who} wants to turn off “{name}”", who = who, name = name),
        ),
        "open" if kind == "cover" => (
            Some("cover.open_cover"),
            tr!("{who} wants to open “{name}”", who = who, name = name),
        ),
        "close" if kind == "cover" => (
            Some("cover.close_cover"),
            tr!("{who} wants to close “{name}”", who = who, name = name),
        ),
        "run" if matches!(kind, "scene" | "script" | "button" | "input_button" | "automation" | "vacuum") => {
            (None, tr!("{who} wants to start “{name}”", who = who, name = name))
        }
        _ => return Err("That item can't do that: on and off for lights and switches, open and close for blinds, run for scenes, scripts and buttons, or a level".into()),
    };
    agreed(app, &title, vec![known.id]).await?;
    let done = app.desk.links.home_press(id, service, None).await;
    done.map_err(|e| e.to_string())?;
    remember(app, title, None);
    Ok("Done".into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_page_comes_back_where_it_was() {
        let page = |rows: u32| json!({ "rows": rows, "cols": 2, "buttons": [] });
        let start =
            json!({ "active_page": "B", "pages": { "A": page(1), "B": page(2), "C": page(3) } });
        let mut now = start.clone();
        put_page(&mut now, "B", 1, Some(&page(2)), None).unwrap();
        assert_eq!(now["active_page"], "A");
        assert!(
            put_page(&mut now, "A", 0, Some(&page(9)), None).is_err(),
            "it changed since"
        );
        put_page(&mut now, "B", 1, None, Some(&page(2))).unwrap();
        assert_eq!(now["pages"].to_string(), start["pages"].to_string());
        put_page(&mut now, "A", 0, Some(&page(1)), None).unwrap();
        put_page(&mut now, "B", 0, Some(&page(2)), None).unwrap();
        assert!(
            put_page(&mut now, "C", 0, Some(&page(3)), None).is_err(),
            "one must stay"
        );
    }

    #[test]
    fn items_never_end_up_on_each_other() {
        let all = [
            json!({ "x": 0, "y": 0, "w": 2, "h": 1 }),
            Value::Null,
            json!({ "x": 0, "y": 1 }),
        ];
        assert!(!fits(&all, [1, 0, 1, 1], None, [3, 2]));
        assert!(fits(&all, [1, 0, 1, 1], Some(0), [3, 2]));
        assert!(!fits(&all, [u32::MAX, 0, 2, 1], None, [3, 2]));
        assert_eq!(free(&all, 2, 1, [3, 2]), Some([1, 1, 2, 1]));
        assert_eq!(free(&all, 3, 3, [3, 2]), Some([1, 1, 2, 1]));
        assert_eq!(free(&all, 1, 1, [1, 2]), None);
    }

    #[test]
    fn a_text_cannot_hide_anything() {
        assert_eq!(clean(" a\u{202e}b\u{200b}\u{7}c ", 9), "abc");
        assert!(icon_name("fa-solid fa-house").is_ok() && icon_name("mdi:lamp").is_ok());
        for bad in [
            "/user-icons/a.png",
            "fa-solid fa-a\" x",
            "mdi:",
            "https://a.it/b.png",
        ] {
            assert!(icon_name(bad).is_err(), "{bad}");
        }
    }
}
