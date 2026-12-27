//! What the phone needs to know in order to draw. Paths and commands stay on the PC.

use nexus_actions::Action;
use nexus_audio::{MASTER, MIC};
use nexus_config::{Button, Config, ConfigError, Page};
use nexus_core::{HOME, LIGHT};
use nexus_extras::Battery;
use nexus_links::Entity;
use nexus_screens::lights::{ALL, Levels};
use nexus_text::tr;
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Debug, Serialize)]
pub struct PageView {
    pub name: String,
    /// It's not among the tabs: a game, an app or a button opens it.
    pub hidden: bool,
    /// What the top bar shows, on the right.
    pub bar: Vec<BarItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    #[serde(flatten)]
    pub grid: Grid,
}

#[derive(Debug, Serialize)]
pub struct Background {
    color: Option<String>,
    image: Option<String>,
    /// How much to darken the picture, in percent.
    dim: u64,
}

fn background(page: &Page) -> Option<Background> {
    let value = page.extra.get("background")?;
    let color = value["color"].as_str().filter(|c| {
        c.len() <= 9
            && c.strip_prefix('#')
                .is_some_and(|c| c.chars().all(|c| c.is_ascii_hexdigit()))
    });
    let image = value["image"].as_str().filter(|i| {
        let name = i.strip_prefix("/user-bg/").unwrap_or_default();
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
    });
    (color.is_some() || image.is_some()).then(|| Background {
        color: color.map(str::to_owned),
        image: image.map(str::to_owned),
        dim: value["dim"].as_u64().unwrap_or(40).min(80),
    })
}

#[derive(Debug, Serialize)]
pub struct Grid {
    pub rows: u32,
    pub cols: u32,
    pub items: Vec<ItemView>,
}

#[derive(Debug, Serialize)]
pub struct BarItem {
    pub kind: String,
    pub label: bool,
    pub secs: bool,
    /// Only for the weather.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemView {
    /// Position in the configuration's list: it's what comes back with the tap.
    pub i: usize,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub kind: String,
    pub name: String,
    pub icon: String,
    pub label: bool,
    pub scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Volumes: the category. Statistics: which one. Dice: the sides. Wallpaper: which folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// For mute buttons: the channel whose state is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mutes: Option<&'static str>,
    /// Batteries not to show in this widget.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<Grid>,
    #[serde(flatten)]
    pub extra: Extra,
}

/// What only some buttons need.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extra {
    /// Executable of the app: the button shows whether it's running.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// The scene it starts: the button shows whether it's the last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    /// Home Assistant entity or OBS command whose state is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    /// The state text isn't wanted.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub quiet: bool,
    /// Not even the dot for when it's active.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub silent: bool,
    /// In place of the icon there is the video.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub camera: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub obs: Option<String>,
    /// Buttons that show a state: `bin`, `close`, `play`, `like`, `wifi` or `bluetooth`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shows: Option<&'static str>,
    /// Look when the state is active.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_name: Option<String>,
    /// Two-action button: whose state it is and how it looks before the second one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt_icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt_name: Option<String>,
    /// Dictation: the phone listens, not the PC.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub by_phone: bool,
    /// Holding it does something else.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hold: bool,
}

fn extra(b: &Button) -> Extra {
    if b.element_type != "button" {
        return Extra {
            by_phone: b.element_type == "dictate" && b.text("dictateFrom") == Some("phone"),
            ..Extra::default()
        };
    }
    let text = |key: &str| b.text(key).map(str::to_owned);
    let other = |key: &str| b.extra.get(key).and_then(Button::step).is_some();
    let alt = text("altId").filter(|_| other("altAction"));
    let (entity, obs) = match nexus_actions::plan(b) {
        _ if alt.is_some() => (None, None),
        Ok(Action::Home { .. }) if b.text("homeState") == Some("none") => (None, None),
        Ok(Action::Home { entity, .. }) => (Some(entity), None),
        Ok(Action::Obs(command)) => (None, Some(command)),
        _ => (None, None),
    };
    Extra {
        camera: entity.as_deref().is_some_and(|e| e.starts_with("camera."))
            && b.text("service").is_none(),
        silent: b.text("homeState") == Some("hidden"),
        by_phone: false,
        entity,
        obs,
        shows: match nexus_actions::plan(b) {
            _ if alt.is_some() => None,
            Ok(Action::EmptyBin) => Some("bin"),
            Ok(Action::ToggleWifi) => Some("wifi"),
            Ok(Action::ToggleBluetooth) => Some("bluetooth"),
            Ok(Action::CloseGame) => Some("close"),
            Ok(Action::MediaToggle) => Some("play"),
            Ok(Action::SpotifyLike) => Some("like"),
            _ => None,
        },
        quiet: b.text("homeState") == Some("quiet"),
        on_color: text("onColor"),
        on_icon: text("onIcon"),
        on_name: text("onName"),
        alt_icon: text("altIcon").filter(|_| alt.is_some()),
        alt_name: text("altName").filter(|_| alt.is_some()),
        alt,
        hold: b.app().is_some() || other("holdAction"),
        app: b.app(),
        scene: (b.element_type == "button" && b.action_type == "scene")
            .then(|| b.action_value.trim().to_owned())
            .filter(|s| !s.is_empty()),
    }
}

/// An entry among which to choose what a fader moves.
#[derive(Debug, Clone, Serialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub icon: String,
}

/// Home Assistant's adjustable entities among the choices for the faders.
pub fn home_choices<'a>(
    entities: impl Iterator<Item = &'a Entity> + 'a,
) -> impl Iterator<Item = Choice> + 'a {
    entities.filter(|e| e.level.is_some()).map(|e| Choice {
        id: format!("{HOME}{}", e.id),
        name: e.name.clone(),
        icon: match e.id.split('.').next().unwrap_or_default() {
            "light" => "fa-solid fa-lightbulb",
            "cover" => "fa-solid fa-table-columns",
            "media_player" => "fa-solid fa-tv",
            "fan" => "fa-solid fa-fan",
            _ => "fa-solid fa-sliders",
        }
        .into(),
    })
}

/// The brightness of the monitors, and of all of them together.
pub fn light_choices(lights: &Levels) -> Vec<Choice> {
    let choice = |id: &str, name: &str| Choice {
        id: format!("{LIGHT}{id}"),
        name: name.into(),
        icon: "fa-solid fa-sun".into(),
    };
    let mut lights: Vec<_> = lights.iter().collect();
    lights.sort_by_key(|(_, l)| l.at);
    match lights[..] {
        // The same id wherever Nexus goes.
        [(_, only)] => vec![choice(ALL, &only.name)],
        [] => Vec::new(),
        _ => std::iter::once(choice(ALL, tr!("All the monitors")))
            .chain(lights.iter().map(|(id, l)| choice(id, &l.name)))
            .collect(),
    }
}

pub fn choices(config: &Config) -> Vec<Choice> {
    let choice = |id: &str, name: &str, icon: &str| Choice {
        id: id.into(),
        name: name.into(),
        icon: icon.into(),
    };
    let mut all = vec![choice(MASTER, tr!("Master"), "fa-solid fa-volume-high")];
    let categories = config.audio_categories.iter();
    all.extend(
        categories
            .filter(|(id, _)| *id != MASTER && *id != MIC)
            .map(|(id, c)| choice(id, &c.name, &c.icon)),
    );
    all.push(choice(MIC, tr!("Microphone"), "fa-solid fa-microphone"));
    all
}

/// `all`: also the hidden pages nothing can open, for the Studio.
pub fn pages(config: &Config, all: bool) -> Result<Vec<PageView>, ConfigError> {
    let walls = nexus_core::wallpaper_folders(config);
    let common = config.extra.get("top_bar");
    let pages = config.pages()?;
    let reachable = nexus_core::Rules::read(config).reachable(&pages);
    Ok(pages
        .into_iter()
        .filter(|(name, page)| all || !page.hidden || reachable.contains(*name))
        .map(|(name, page)| {
            let own = page.extra.get("top_bar").filter(|b| b["mode"] == "custom");
            PageView {
                name: name.to_owned(),
                hidden: page.hidden,
                bar: own.or(common).map(bar).unwrap_or_default(),
                background: background(&page),
                grid: grid(&page, &walls),
            }
        })
        .collect())
}

fn grid(page: &Page, walls: &[String]) -> Grid {
    let items = page.buttons.iter().enumerate();
    Grid {
        rows: page.rows.max(1),
        cols: page.cols.max(1),
        items: items
            .filter_map(|(i, b)| b.as_ref().map(|b| item(i, b, walls)))
            .collect(),
    }
}

fn bar(config: &Value) -> Vec<BarItem> {
    let items = config["items"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let shown = config["show"].as_bool().unwrap_or(true);
    items
        .iter()
        .filter(|_| shown)
        .filter_map(|i| {
            Some(BarItem {
                kind: i["type"].as_str()?.to_owned(),
                label: i["label"].as_bool().unwrap_or(true),
                secs: i["secs"].as_bool().unwrap_or(false),
                city: i["city"].as_str().map(|c| c.trim().to_owned()),
            })
        })
        .collect()
}

fn item(i: usize, b: &Button, walls: &[String]) -> ItemView {
    let data = b.text("widgetData");
    let target = match b.element_type.as_str() {
        // The folder's path stays on the PC.
        "wallpaper" => walls
            .iter()
            .position(|w| Some(w.as_str()) == data)
            .map(|n| n.to_string()),
        "category_volume" | "sys_stat" | "dice" | "weather" | "timer" | "ask" | "dictate" => {
            data.map(str::to_owned)
        }
        "printer" => data.map(|d| d.trim().to_owned()),
        _ => None,
    };
    let hidden = b.extra.get("hiddenDevices").and_then(Value::as_array);
    ItemView {
        i,
        x: b.x,
        y: b.y,
        w: b.w.max(1),
        h: b.h.max(1),
        kind: b.element_type.clone(),
        name: b.name.clone(),
        icon: b.icon.clone(),
        label: b
            .extra
            .get("showLabel")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        scale: b
            .extra
            .get("iconScale")
            .and_then(Value::as_f64)
            .unwrap_or(1.0),
        color: b.text("iconColor").map(str::to_owned),
        target,
        mutes: match nexus_actions::plan(b) {
            _ if b.element_type == "audio_input" => Some(MIC),
            _ if b.element_type != "button"
                || b.extra.get("altAction").is_some_and(Value::is_object) =>
            {
                None
            }
            Ok(Action::ToggleMicMute) => Some(MIC),
            Ok(Action::ToggleMasterMute) => Some(MASTER),
            _ => None,
        },
        hide: hidden
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        folder: b.folder().map(|f| grid(&f, walls)),
        extra: extra(b),
    }
}

/// The Mixer page: one channel per fader, `None` if it's free.
pub fn mixer(faders: &[String], choices: &[Choice]) -> Vec<Option<Choice>> {
    let channel = |target: &String| {
        choices
            .iter()
            .find(|c| c.id == *target)
            .cloned()
            .unwrap_or_else(|| Choice {
                id: target.clone(),
                name: target.replace(".exe", ""),
                icon: "fa-solid fa-sliders".into(),
            })
    };
    faders
        .iter()
        .map(|t| (!t.is_empty()).then(|| channel(t)))
        .collect()
}

/// Names and icons chosen by the user for the batteries.
#[derive(Default)]
pub struct Aliases(Map<String, Value>);

#[derive(Debug, Serialize)]
pub struct BatteryView<'a> {
    id: &'a str,
    name: &'a str,
    icon: &'a str,
    level: u8,
    charging: bool,
}

impl Aliases {
    pub fn of(config: &Config) -> Self {
        Self(
            config
                .extra
                .get("battery_aliases")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default(),
        )
    }

    pub fn show<'a>(&'a self, b: &'a Battery) -> BatteryView<'a> {
        let own = |key: &str| {
            self.0
                .get(&b.id)?
                .get(key)?
                .as_str()
                .filter(|s| !s.is_empty())
        };
        let icon = match b.kind {
            "gamepad" => "fa-solid fa-gamepad",
            "mouse" => "fa-solid fa-computer-mouse",
            "keyboard" => "fa-solid fa-keyboard",
            "headphones" => "fa-solid fa-headphones",
            _ => "fa-solid fa-battery-half",
        };
        BatteryView {
            id: &b.id,
            name: own("name").unwrap_or(&b.name),
            icon: own("icon").unwrap_or(icon),
            level: b.level,
            charging: b.charging,
        }
    }
}
