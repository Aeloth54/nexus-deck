//! Home Assistant: states come from the WebSocket, commands go through REST calls, which tell at
//! once whether they failed.

use crate::agenda;
use crate::boards::{self, Board};
use crate::commands::{self, Command};
use crate::controls::{self, Control};
use crate::ics::Found;
use crate::{Link, LinkError, Secret, Shared, fail, network};
use futures_util::{SinkExt, StreamExt};
use nexus_text::tr;
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, interval, sleep, timeout};
use tokio_tungstenite::tungstenite::Message;

const WAIT: Duration = Duration::from_secs(8);
const RETRY_MAX: Duration = Duration::from_secs(30);
/// A dragged slider sends at most seven values a second.
const LEVEL_PACE: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Entity {
    pub id: String,
    pub name: String,
    pub state: String,
    pub unit: String,
    /// `None`: not adjustable.
    pub level: Option<u8>,
    /// Door, gate, window...
    pub class: String,
    /// The one chosen in Home Assistant, or its usual one: `mdi:lamp`.
    pub icon: String,
    /// Of a light that is on.
    #[serde(skip)]
    pub color: Option<[u8; 3]>,
    #[serde(skip)]
    pub controls: Vec<Control>,
    #[serde(skip)]
    range: Option<(f64, f64)>,
    /// A group with something in it that must not move by mistake.
    #[serde(skip)]
    pub guards: bool,
}

impl Entity {
    pub fn read(id: &str, state: &str, attributes: &Map<String, Value>) -> Self {
        let text = |key: &str| {
            attributes
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let name = text("friendly_name");
        let number = |key: &str| attributes.get(key).and_then(Value::as_f64);
        let range = number("min").zip(number("max")).filter(|(a, b)| b > a);
        let percent = |v: f64| v.round().clamp(0.0, 100.0) as u8;
        let level = match domain(id) {
            "light" => {
                let modes = attributes
                    .get("supported_color_modes")
                    .and_then(Value::as_array);
                let dims = modes.is_some_and(|m| m.iter().any(|m| m != "onoff"));
                dims.then(|| {
                    number("brightness")
                        .filter(|_| state == "on")
                        .map_or(0, |b| percent(b / 2.55))
                })
            }
            "cover" => number("current_position").map(percent),
            "media_player" => number("volume_level").map(|v| percent(v * 100.0)),
            "fan" => number("percentage").map(|p| if state == "on" { percent(p) } else { 0 }),
            "number" | "input_number" => range
                .zip(state.parse::<f64>().ok())
                .map(|((min, max), v)| percent((v - min) / (max - min) * 100.0)),
            _ => None,
        };
        Self {
            name: if name.is_empty() { id.to_owned() } else { name },
            id: id.to_owned(),
            state: state.to_owned(),
            unit: text("unit_of_measurement"),
            level,
            icon: match text("icon") {
                own if own.is_empty() => usual_icon(id, &text("device_class")).to_owned(),
                own => own,
            },
            color: controls::rgb(state, attributes),
            controls: controls::of(id, state, attributes),
            class: text("device_class"),
            range,
            guards: domain(id) == "group"
                && named(Some(&json!({"entity_id": attributes.get("entity_id")})))
                    .iter()
                    .any(|inside| risky(inside, None)),
        }
    }

    pub fn available(&self) -> bool {
        match self.state.as_str() {
            "unavailable" | "" => false,
            // A button never pressed can be pressed.
            "unknown" => self.momentary(),
            _ => true,
        }
    }

    /// Buttons and scenes: their state is only the date of the last time.
    fn momentary(&self) -> bool {
        matches!(domain(&self.id), "button" | "input_button" | "scene")
    }

    /// On, open, playing...
    pub fn on(&self) -> bool {
        matches!(
            self.state.as_str(),
            "on" | "open"
                | "opening"
                | "playing"
                | "unlocked"
                | "unlocking"
                | "home"
                | "cleaning"
                | "heat"
                | "cool"
                | "heat_cool"
                | "auto"
                | "dry"
                | "fan_only"
        ) && domain(&self.id) != "sensor"
    }

    /// The state as read on the button.
    pub fn text(&self) -> String {
        if self.momentary() && self.state != "unavailable" {
            return String::new();
        }
        let word = match self.state.as_str() {
            "on" if domain(&self.id) == "binary_sensor" => match self.class.as_str() {
                "door" | "window" | "opening" | "garage_door" => tr!("Open#f"),
                "motion" | "occupancy" | "presence" => tr!("Motion"),
                _ => tr!("Yes"),
            },
            "off" if domain(&self.id) == "binary_sensor" => match self.class.as_str() {
                "door" | "window" | "opening" | "garage_door" => tr!("Closed#f"),
                "motion" | "occupancy" | "presence" => tr!("None"),
                _ => tr!("No"),
            },
            "on" => {
                return self
                    .level
                    .filter(|_| domain(&self.id) != "media_player")
                    .map_or(tr!("On").into(), |l| format!("{l}%"));
            }
            "off" => tr!("Off"),
            "open" => tr!("Open#m"),
            "opening" => tr!("Opening"),
            "closed" => tr!("Closed#m"),
            "closing" => tr!("Closing"),
            "locked" => tr!("Locked"),
            "unlocked" => tr!("Unlocked"),
            "playing" => tr!("Playing"),
            "paused" => tr!("Paused"),
            "idle" | "standby" => tr!("Idle"),
            "home" => tr!("Home"),
            "not_home" => tr!("Away#state"),
            "cleaning" => tr!("Cleaning"),
            "docked" => tr!("Docked"),
            "returning" => tr!("Returning to dock"),
            "unavailable" | "unknown" => tr!("Unavailable"),
            "sunny" => tr!("Clear"),
            "clear-night" => tr!("Clear"),
            "partlycloudy" => tr!("Partly cloudy"),
            "cloudy" => tr!("Cloudy"),
            "rainy" | "pouring" => tr!("Rain"),
            "snowy" | "snowy-rainy" => tr!("Snow"),
            "fog" => tr!("Fog"),
            "windy" | "windy-variant" => tr!("Windy"),
            "lightning" | "lightning-rainy" => tr!("Thunderstorm"),
            other => {
                let unit = if self.unit.is_empty() {
                    String::new()
                } else {
                    format!(" {}", self.unit)
                };
                let comma = nexus_text::language() == "it" && other.parse::<f64>().is_ok();
                return format!("{}{unit}", other.replacen('.', ",", comma.into()));
            }
        };
        word.to_owned()
    }
}

/// The icon Home Assistant shows when none is chosen.
fn usual_icon(id: &str, class: &str) -> &'static str {
    match (domain(id), class) {
        ("light", _) => "mdi:lightbulb",
        ("switch", "outlet") => "mdi:power-socket-it",
        ("switch" | "input_boolean", _) => "mdi:toggle-switch-variant",
        ("cover", "garage") => "mdi:garage",
        ("cover", "gate") => "mdi:gate",
        ("cover", "door") => "mdi:door",
        ("cover", "curtain") => "mdi:curtains",
        ("cover", "blind" | "shade") => "mdi:blinds",
        ("cover", _) => "mdi:window-shutter-open",
        ("media_player", "tv") => "mdi:television",
        ("media_player", "speaker") => "mdi:speaker",
        ("media_player", _) => "mdi:cast",
        ("remote", _) => "mdi:remote",
        ("climate", _) => "mdi:thermostat",
        ("fan", _) => "mdi:fan",
        ("humidifier", _) => "mdi:air-humidifier",
        ("lock", _) => "mdi:lock",
        ("vacuum", _) => "mdi:robot-vacuum",
        ("scene", _) => "mdi:palette",
        ("script", _) => "mdi:script-text",
        ("automation", _) => "mdi:robot",
        ("button" | "input_button", "restart") => "mdi:restart",
        ("button" | "input_button", _) => "mdi:gesture-tap-button",
        ("number" | "input_number", _) => "mdi:ray-vertex",
        ("select" | "input_select", _) => "mdi:format-list-bulleted",
        ("weather", _) => "mdi:weather-partly-cloudy",
        ("person" | "device_tracker", _) => "mdi:account",
        ("camera", _) => "mdi:video",
        ("sensor", "temperature") => "mdi:thermometer",
        ("sensor", "humidity") => "mdi:water-percent",
        ("sensor", "battery") => "mdi:battery",
        ("sensor", "power" | "energy") => "mdi:flash",
        ("binary_sensor", "door") => "mdi:door",
        ("binary_sensor", "window") => "mdi:window-closed",
        ("binary_sensor", "motion" | "occupancy") => "mdi:motion-sensor",
        ("sensor" | "binary_sensor", _) => "mdi:eye",
        _ => "mdi:home-assistant",
    }
}

pub fn domain(id: &str) -> &str {
    id.split_once('.').map_or("", |(d, _)| d)
}

fn valid(id: &str) -> bool {
    let part = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
    };
    id.split_once('.').is_some_and(|(a, b)| part(a) && part(b))
}

pub fn risky(id: &str, entity: Option<&Entity>) -> bool {
    match domain(id) {
        "lock" | "alarm_control_panel" | "valve" => true,
        // Without news from Home Assistant it could be a gate: better ask.
        "cover" => entity.is_none_or(|e| matches!(e.class.as_str(), "garage" | "gate" | "door")),
        "group" => entity.is_none_or(|e| e.guards),
        _ => false,
    }
}

/// A command that doesn't say which item: it applies to an area, a label or the whole home.
pub fn risky_everywhere(service: Option<&str>) -> bool {
    matches!(
        service.and_then(|s| s.split_once('.')).map(|(d, _)| d),
        Some("lock" | "cover" | "valve" | "alarm_control_panel" | "homeassistant" | "group")
    )
}

/// Besides items, the data names areas, floors, devices or labels.
pub fn wide(data: Option<&Value>) -> bool {
    ["area_id", "floor_id", "device_id", "label_id"]
        .iter()
        .any(|k| data.is_some_and(|d| !d[*k].is_null()))
}

/// The items written in a command's data.
pub fn named(data: Option<&Value>) -> Vec<String> {
    match data.map(|d| &d["entity_id"]) {
        Some(Value::String(list)) => list.split(',').map(|e| e.trim().to_owned()).collect(),
        Some(Value::Array(list)) => list
            .iter()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

struct Access {
    url: String,
    token: String,
}

impl Access {
    fn of(shared: &Shared) -> Result<Self, LinkError> {
        match (
            shared.secrets.get(Secret::HomeUrl),
            shared.secrets.get(Secret::HomeToken),
        ) {
            (Some(url), Some(token)) => Ok(Self { url, token }),
            _ => fail(tr!(
                "Home Assistant is not connected: open Nexus Studio, Connections"
            )),
        }
    }
}

async fn answer(
    sent: Result<reqwest::Response, reqwest::Error>,
) -> Result<reqwest::Response, LinkError> {
    let answer = sent.map_err(|e| network("Home Assistant", &e))?;
    match answer.status().as_u16() {
        200..=299 => Ok(answer),
        401 | 403 => fail(tr!(
            "Home Assistant rejects the access token: create a new one"
        )),
        400 | 404 => fail(tr!("Home Assistant doesn't know this command or entity")),
        500 => fail(tr!("Home Assistant couldn't run the command")),
        code => fail(tr!(
            "Home Assistant answered with error {code}",
            code = code
        )),
    }
}

async fn get(shared: &Shared, path: &str) -> Result<Value, LinkError> {
    let access = Access::of(shared)?;
    let sent = shared
        .http
        .get(format!("{}/api/{path}", access.url))
        .bearer_auth(&access.token)
        .send()
        .await;
    let answer = answer(sent).await?.json().await;
    answer.map_err(|e| network("Home Assistant", &e))
}

pub fn is_calendar(id: &str) -> bool {
    valid(id) && domain(id) == "calendar"
}

/// Entity and name of its calendars.
pub async fn calendars(shared: &Shared) -> Result<Vec<(String, String)>, LinkError> {
    let all = get(shared, "calendars").await?;
    let read = |v: &Value| {
        let id = v["entity_id"].as_str()?;
        Some((id.to_owned(), v["name"].as_str().unwrap_or(id).to_owned()))
    };
    Ok(all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(read)
        .collect())
}

/// The appointments of one of them between two moments.
pub async fn events(
    shared: &Shared,
    id: &str,
    (from, to): (i64, i64),
) -> Result<Vec<Found>, LinkError> {
    if !is_calendar(id) {
        return fail(tr!("Invalid Home Assistant entity"));
    }
    let (from, to) = (agenda::to_iso(from), agenda::to_iso(to));
    let all = get(shared, &format!("calendars/{id}?start={from}&end={to}")).await?;
    let all = all.as_array().into_iter().flatten();
    Ok(all.filter_map(agenda::from_home).collect())
}

/// Checks address and token.
pub async fn ping(shared: &Shared) -> Result<(), LinkError> {
    get(shared, "config").await.map(drop)
}

/// The area of every entity. Without permission for templates there are simply no areas.
async fn areas(shared: &Shared) -> BTreeMap<String, String> {
    const ASK: &str = "{% set ns = namespace(l=[]) %}{% for s in states %}{% set a = area_name(s.entity_id) %}{% if a %}{% set ns.l = ns.l + [[s.entity_id, a]] %}{% endif %}{% endfor %}{{ ns.l | to_json }}";
    let Ok(access) = Access::of(shared) else {
        return BTreeMap::new();
    };
    let sent = shared
        .http
        .post(format!("{}/api/template", access.url))
        .bearer_auth(&access.token)
        .json(&json!({"template": ASK}))
        .send()
        .await;
    let text = match answer(sent).await {
        Ok(answer) => answer.text().await.unwrap_or_default(),
        Err(_) => return BTreeMap::new(),
    };
    let pairs: Vec<(String, String)> = serde_json::from_str(&text).unwrap_or_default();
    pairs.into_iter().collect()
}

/// An entity as seen in the Studio's list.
#[derive(Debug, Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub entity: Entity,
    pub says: String,
    pub on: bool,
    pub area: String,
}

pub async fn all(shared: &Shared) -> Result<Vec<Listed>, LinkError> {
    let (states, areas) = tokio::join!(get(shared, "states"), areas(shared));
    let read = |v: &Value| {
        let (id, state) = (v["entity_id"].as_str()?, v["state"].as_str()?);
        let entity = Entity::read(id, state, v["attributes"].as_object()?);
        Some(Listed {
            says: entity.text(),
            on: entity.on(),
            area: areas.get(id).cloned().unwrap_or_default(),
            entity,
        })
    };
    let states = states?;
    let mut found: Vec<Listed> = states
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(read)
        .collect();
    found.sort_by_key(|e| {
        (
            domain(&e.entity.id).to_owned(),
            e.entity.name.to_lowercase(),
        )
    });
    Ok(found)
}

/// What can be done with that entity.
pub async fn commands(shared: &Shared, id: &str) -> Result<Vec<Command>, LinkError> {
    if !valid(id) {
        return fail(tr!("Invalid Home Assistant entity"));
    }
    let path = format!("states/{id}");
    let (state, services) = tokio::join!(get(shared, &path), get(shared, "services"));
    let state = state?;
    let attributes = state["attributes"].as_object().cloned();
    Ok(commands::for_entity(
        &services?,
        id,
        &attributes.unwrap_or_default(),
    ))
}

/// The dashboards, already split into items for the deck.
pub async fn boards(shared: &Shared) -> Result<Vec<Board>, LinkError> {
    let access = Access::of(shared)?;
    let (states, boards) = tokio::join!(all(shared), timeout(WAIT * 2, dashboards(&access)));
    let entities = states?.into_iter().map(|e| (e.entity.id.clone(), e.entity));
    let entities = entities.collect();
    let boards =
        boards.map_err(|_| LinkError(tr!("Home Assistant is not responding").into()))??;
    let read = |(title, icon, config): &(String, String, Value)| {
        boards::read(title, icon, config, &entities)
    };
    let mut found: Vec<Board> = boards.iter().map(read).collect();
    found.retain(|b| !b.groups.is_empty());
    Ok(found)
}

/// Title, icon and configuration of every dashboard. They are only in the WebSocket.
async fn dashboards(access: &Access) -> Result<Vec<(String, String, Value)>, LinkError> {
    let lost = || LinkError(tr!("Home Assistant can't be reached").into());
    let url = format!("{}/api/websocket", access.url.replacen("http", "ws", 1));
    let connecting = tokio_tungstenite::connect_async(&url).await;
    let (mut socket, _) = connecting.map_err(|_| lost())?;
    let mut found: Vec<(String, String, Value)> = Vec::new();
    // 1 is the list, 2 the default dashboard, the others follow in order.
    let mut waiting = 0;
    loop {
        let text = match socket.next().await {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(lost()),
            Some(Ok(_)) => continue,
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let mut ask = Vec::new();
        match (value["type"].as_str(), value["id"].as_u64()) {
            (Some("auth_required"), _) => {
                ask.push(json!({"type": "auth", "access_token": access.token}));
            }
            (Some("auth_invalid"), _) => {
                return fail(tr!(
                    "Home Assistant rejects the access token: create a new one"
                ));
            }
            (Some("auth_ok"), _) => {
                ask.push(json!({"id": 1, "type": "lovelace/dashboards/list"}));
            }
            (Some("result"), Some(1)) => {
                found.push((
                    tr!("Overview").into(),
                    "mdi:view-dashboard".into(),
                    Value::Null,
                ));
                ask.push(json!({"id": 2, "type": "lovelace/config", "url_path": null}));
                for board in value["result"].as_array().into_iter().flatten() {
                    let text = |key: &str| board[key].as_str().unwrap_or_default().to_owned();
                    let id = found.len() + 2;
                    ask.push(
                        json!({"id": id, "type": "lovelace/config", "url_path": board["url_path"]}),
                    );
                    found.push((text("title"), text("icon"), Value::Null));
                }
                waiting = found.len();
            }
            // Those generated automatically have no configuration: an error comes back and they are
            // skipped.
            (Some("result"), Some(id)) => {
                let slot = usize::try_from(id).ok().and_then(|i| found.get_mut(i - 2));
                if let Some(slot) = slot {
                    slot.2 = value["result"].clone();
                    waiting -= 1;
                }
                if waiting == 0 {
                    return Ok(found);
                }
            }
            _ => {}
        }
        for message in ask {
            let sent = socket.send(Message::text(message.to_string())).await;
            sent.map_err(|_| lost())?;
        }
    }
}

/// A camera never sends photos this big: beyond that it's an error.
const PHOTO_MAX: usize = 12 * 1024 * 1024;

pub async fn photo(shared: &Shared, id: &str) -> Result<Vec<u8>, LinkError> {
    if !valid(id) {
        return fail(tr!("Invalid Home Assistant entity"));
    }
    let access = Access::of(shared)?;
    let sent = shared
        .http
        .get(format!("{}/api/camera_proxy/{id}", access.url))
        .bearer_auth(&access.token)
        .send()
        .await;
    let answer = answer(sent).await?;
    // The declared size may be missing or wrong: what arrives is counted.
    let mut answer = answer;
    let mut photo = Vec::new();
    while let Some(part) = answer
        .chunk()
        .await
        .map_err(|e| network("Home Assistant", &e))?
    {
        if photo.len() + part.len() > PHOTO_MAX {
            return fail(tr!("The camera sent a picture that is too large"));
        }
        photo.extend_from_slice(&part);
    }
    Ok(photo)
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn video(
    shared: &Shared,
    id: &str,
    offer: &str,
) -> Result<mpsc::Receiver<Value>, LinkError> {
    let access = Access::of(shared)?;
    let ask = json!({"id": 1, "type": "camera/webrtc/offer", "entity_id": id, "offer": offer});
    let opening = timeout(WAIT, async {
        let lost = || LinkError(tr!("Home Assistant can't be reached").into());
        let url = format!("{}/api/websocket", access.url.replacen("http", "ws", 1));
        let connecting = tokio_tungstenite::connect_async(&url).await;
        let (mut socket, _) = connecting.map_err(|_| lost())?;
        let auth = json!({"type": "auth", "access_token": access.token});
        for message in [auth, ask] {
            let sent = match socket.next().await {
                Some(Ok(Message::Text(text))) if !text.contains("auth_invalid") => {
                    socket.send(Message::text(message.to_string())).await
                }
                _ => return Err(lost()),
            };
            sent.map_err(|_| lost())?;
        }
        Ok(socket)
    });
    let opened = opening.await;
    let socket =
        opened.map_err(|_| LinkError(tr!("Home Assistant is not responding").into()))??;
    let (say, heard) = mpsc::channel(16);
    tokio::spawn(relay(socket, say));
    Ok(heard)
}

/// Closing this connection closes the video too.
async fn relay(mut socket: Socket, say: mpsc::Sender<Value>) {
    loop {
        let message = tokio::select! {
            () = say.closed() => break,
            message = socket.next() => message,
        };
        let text = match message {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(_)) | Err(_)) | None => break,
            Some(Ok(_)) => continue,
        };
        let Ok(mut value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let event = match value["type"].as_str() {
            Some("event") => value["event"].take(),
            Some("result") if value["success"] == false => json!({"type": "error"}),
            _ => continue,
        };
        if say.send(event).await.is_err() {
            break;
        }
    }
    let _ = socket.close(None).await;
}

/// A gesture in the control panel.
pub async fn control(shared: &Shared, id: &str, key: &str, value: &Value) -> Result<(), LinkError> {
    let entity = shared.state.borrow().entities.get(id).cloned();
    let entity = entity.ok_or(LinkError(tr!("This item is not on the pages").into()))?;
    let Some((service, mut data)) = controls::service(&entity.controls, key, value) else {
        return fail(tr!("This item doesn't have this control"));
    };
    data["entity_id"] = json!(id);
    call(shared, domain(id), &service, data).await
}

async fn call(shared: &Shared, domain: &str, service: &str, data: Value) -> Result<(), LinkError> {
    let access = Access::of(shared)?;
    let url = format!("{}/api/services/{domain}/{service}", access.url);
    let sent = shared
        .http
        .post(url)
        .bearer_auth(&access.token)
        .json(&data)
        .send()
        .await;
    answer(sent).await.map(drop)
}

pub async fn press(
    shared: &Shared,
    id: &str,
    service: Option<&str>,
    data: Option<Value>,
) -> Result<(), LinkError> {
    // A command taken from a dashboard may apply to an area or to nothing in particular.
    let nothing = id.is_empty() && service.is_some();
    if !valid(id) && !nothing {
        return fail(tr!("Invalid Home Assistant entity"));
    }
    let mut body = data
        .and_then(|d| d.as_object().cloned())
        .unwrap_or_default();
    // A script called by name receives only its own values.
    if !nothing && service != Some(id) {
        body.insert("entity_id".into(), json!(id));
    }
    let state = shared
        .state
        .borrow()
        .entities
        .get(id)
        .map(|e| e.state.clone());
    let state = state.unwrap_or_default();
    // As in Home Assistant: if it's already moving, another tap stops it.
    let moving = matches!(
        (service, state.as_str()),
        (None | Some("cover.toggle"), "opening" | "closing")
            | (Some("cover.open_cover"), "opening")
            | (Some("cover.close_cover"), "closing")
    );
    if domain(id) == "cover" && moving {
        return call(shared, "cover", "stop_cover", json!({"entity_id": id})).await;
    }
    if let Some(service) = service {
        if !valid(service) {
            return fail(tr!("Invalid Home Assistant command"));
        }
        let (domain, name) = service.split_once('.').unwrap_or_default();
        return call(shared, domain, name, body.into()).await;
    }
    let (domain, name) = natural(id, &state)?;
    call(shared, domain, name, body.into()).await
}

/// What a tap does on that kind of entity.
fn natural<'a>(id: &'a str, state: &str) -> Result<(&'a str, &'static str), LinkError> {
    let kind = domain(id);
    Ok(match kind {
        "light" | "switch" | "fan" | "input_boolean" | "group" | "humidifier" | "siren"
        | "climate" | "remote" => ("homeassistant", "toggle"),
        "cover" | "valve" => (kind, "toggle"),
        "media_player" => (kind, "media_play_pause"),
        "scene" | "script" => (kind, "turn_on"),
        "button" | "input_button" => (kind, "press"),
        "automation" => (kind, "trigger"),
        "lock" => (
            kind,
            if state == "unlocked" {
                "lock"
            } else {
                "unlock"
            },
        ),
        "vacuum" => (
            kind,
            if state == "cleaning" {
                "return_to_base"
            } else {
                "start"
            },
        ),
        _ => return fail(tr!("This entity is read-only")),
    })
}

/// The last value asked for every entity.
#[derive(Default)]
pub struct Levels {
    wanted: Mutex<BTreeMap<String, u8>>,
    notify: Notify,
}

impl Levels {
    pub fn set(&self, id: &str, level: u8) {
        self.wanted
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_owned(), level);
        self.notify.notify_one();
    }
}

pub async fn send_levels(shared: Arc<Shared>, levels: Arc<Levels>) {
    loop {
        levels.notify.notified().await;
        let wanted =
            std::mem::take(&mut *levels.wanted.lock().unwrap_or_else(PoisonError::into_inner));
        for (id, level) in wanted {
            if let Err(e) = set_level(&shared, &id, level).await {
                tracing::warn!("{id}: {e}");
            }
        }
        sleep(LEVEL_PACE).await;
    }
}

async fn set_level(shared: &Shared, id: &str, level: u8) -> Result<(), LinkError> {
    let range = shared.state.borrow().entities.get(id).and_then(|e| e.range);
    let (service, key, value) = match domain(id) {
        "light" => ("turn_on", "brightness_pct", json!(level)),
        "cover" => ("set_cover_position", "position", json!(level)),
        "media_player" => (
            "volume_set",
            "volume_level",
            json!(f64::from(level) / 100.0),
        ),
        "fan" => ("set_percentage", "percentage", json!(level)),
        "number" | "input_number" => {
            let Some((min, max)) = range else {
                return fail("unknown limits");
            };
            (
                "set_value",
                "value",
                json!(min + (max - min) * f64::from(level) / 100.0),
            )
        }
        _ => return fail("not adjustable"),
    };
    call(
        shared,
        domain(id),
        service,
        json!({"entity_id": id, key: value}),
    )
    .await
}

/// Keeps the states up to date. Never ends.
pub async fn run(shared: Arc<Shared>) {
    let (mut changed, mut needs) = (shared.changed.subscribe(), shared.needs.subscribe());
    let mut retry = Duration::from_secs(1);
    let link = |link: Link| {
        shared.state.send_if_modified(|s| {
            let different = s.home != link;
            if link != Link::Connected {
                // Old states: better say they aren't known.
                let had = !s.entities.is_empty();
                s.entities.clear();
                s.home = link;
                return different || had;
            }
            s.home = link;
            different
        });
    };
    loop {
        changed.borrow_and_update();
        needs.borrow_and_update();
        let Ok(access) = Access::of(&shared) else {
            link(Link::Off);
            Shared::reconfigured(&mut changed, &mut needs).await;
            continue;
        };
        if shared.state.borrow().home == Link::Off {
            link(Link::Connecting);
        }
        let began = Instant::now();
        let ended = tokio::select! {
            ended = follow(&shared, &access) => ended,
            () = Shared::reconfigured(&mut changed, &mut needs) => {
                // In the Studio changes come in bursts.
                sleep(Duration::from_millis(300)).await;
                retry = Duration::from_secs(1);
                continue;
            }
        };
        tracing::warn!("Home Assistant: {ended}");
        link(Link::Failed(ended.0));
        if began.elapsed() > Duration::from_secs(60) {
            retry = Duration::from_secs(1);
        }
        tokio::select! {
            () = sleep(retry) => retry = (retry * 2).min(RETRY_MAX),
            () = Shared::reconfigured(&mut changed, &mut needs) => retry = Duration::from_secs(1),
        }
    }
}

/// One connection, for as long as it lasts.
async fn follow(shared: &Shared, access: &Access) -> LinkError {
    match connected(shared, access).await {
        Err(e) => e,
        Ok(never) => match never {},
    }
}

async fn connected(
    shared: &Shared,
    access: &Access,
) -> Result<std::convert::Infallible, LinkError> {
    let url = format!("{}/api/websocket", access.url.replacen("http", "ws", 1));
    let lost = || LinkError(tr!("Home Assistant can't be reached").into());
    let (mut socket, _) = timeout(WAIT, tokio_tungstenite::connect_async(&url))
        .await
        .map_err(|_| lost())?
        .map_err(|_| lost())?;
    // Attributes arrive in pieces: they are kept whole here.
    let mut raw = Raw::new();
    let mut beat = interval(Duration::from_secs(20));
    let mut heard = Instant::now();
    loop {
        let message = tokio::select! {
            m = socket.next() => m,
            _ = beat.tick() => {
                if heard.elapsed() > Duration::from_secs(50) {
                    return Err(lost());
                }
                socket.send(Message::Ping(Default::default())).await.map_err(|_| lost())?;
                continue;
            }
        };
        heard = Instant::now();
        let text = match message {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(_)) | Err(_)) | None => {
                return fail(tr!("Home Assistant closed the connection"));
            }
            Some(Ok(_)) => continue,
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        match value["type"].as_str().unwrap_or_default() {
            "auth_required" => {
                let hello = json!({"type": "auth", "access_token": access.token});
                socket
                    .send(Message::text(hello.to_string()))
                    .await
                    .map_err(|_| lost())?;
            }
            "auth_invalid" => {
                return fail(tr!(
                    "Home Assistant rejects the access token: create a new one"
                ));
            }
            "auth_ok" => {
                let wanted: Vec<String> = shared
                    .needs
                    .borrow()
                    .entities
                    .iter()
                    .filter(|e| valid(e))
                    .cloned()
                    .collect();
                tracing::info!(
                    "Home Assistant connected, entities followed: {}",
                    wanted.len()
                );
                if !wanted.is_empty() {
                    let ask = json!({"id": 1, "type": "subscribe_entities", "entity_ids": wanted});
                    socket
                        .send(Message::text(ask.to_string()))
                        .await
                        .map_err(|_| lost())?;
                }
                // Those who aren't administrators may not get the latter notices: never mind.
                for (id, event) in [
                    (2, "lovelace_updated"),
                    (3, "entity_registry_updated"),
                    (4, "homeassistant_started"),
                ] {
                    let ask = json!({"id": id, "type": "subscribe_events", "event_type": event});
                    let sent = socket.send(Message::text(ask.to_string())).await;
                    sent.map_err(|_| lost())?;
                }
                shared.boards.send_modify(|n| *n += 1);
                shared.state.send_modify(|s| {
                    s.home = Link::Connected;
                    s.entities.clear();
                });
            }
            "event" if value["id"].as_u64().is_some_and(|id| id != 1) => {
                shared.boards.send_modify(|n| *n += 1);
            }
            "event" => {
                apply(&mut raw, &value["event"]);
                let entities: BTreeMap<String, Entity> = raw
                    .iter()
                    .map(|(id, (state, attributes))| {
                        (id.clone(), Entity::read(id, state, attributes))
                    })
                    .collect();
                shared.state.send_if_modified(|s| {
                    let different = s.entities != entities;
                    if different {
                        s.entities = entities;
                    }
                    different
                });
            }
            _ => {}
        }
    }
}

type Raw = BTreeMap<String, (String, Map<String, Value>)>;

/// Compact format of `subscribe_entities`: `a` added, `c` changed, `r` removed.
fn apply(raw: &mut Raw, event: &Value) {
    let merge = |entry: &mut (String, Map<String, Value>), new: &Value| {
        if let Some(state) = new["s"].as_str() {
            entry.0 = state.to_owned();
        }
        if let Some(attributes) = new["a"].as_object() {
            entry.1.extend(attributes.clone());
        }
    };
    for (id, new) in event["a"].as_object().into_iter().flatten() {
        let mut entry = Default::default();
        merge(&mut entry, new);
        raw.insert(id.clone(), entry);
    }
    for (id, change) in event["c"].as_object().into_iter().flatten() {
        let Some(entry) = raw.get_mut(id) else {
            continue;
        };
        merge(entry, &change["+"]);
        for gone in change["-"]["a"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            entry.1.remove(gone);
        }
    }
    for id in event["r"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        raw.remove(id);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn entity(id: &str, state: &str, attributes: Value) -> Entity {
        Entity::read(id, state, attributes.as_object().unwrap())
    }

    #[test]
    fn states_become_texts_and_levels() {
        let light = entity(
            "light.sala",
            "on",
            json!({"friendly_name": "Sala", "supported_color_modes": ["brightness"], "brightness": 128}),
        );
        assert_eq!(
            (light.name.as_str(), light.level, light.text().as_str()),
            ("Sala", Some(50), "50%")
        );
        let off = entity(
            "light.sala",
            "off",
            json!({"supported_color_modes": ["brightness"], "brightness": null}),
        );
        assert_eq!(
            (off.level, off.on(), off.text().as_str()),
            (Some(0), false, "Off")
        );
        assert_eq!(
            entity("light.x", "on", json!({"supported_color_modes": ["onoff"]})).level,
            None
        );
        assert_eq!(
            entity("sensor.t", "21.5", json!({"unit_of_measurement": "°C"})).text(),
            "21.5 °C"
        );
        assert_eq!(
            entity("binary_sensor.p", "on", json!({"device_class": "door"})).text(),
            "Open"
        );
        assert_eq!(
            entity("input_number.n", "15", json!({"min": 10, "max": 30})).level,
            Some(25)
        );
        assert_eq!(
            entity("light.y", "unavailable", json!({})).text(),
            "Unavailable"
        );
        let button = entity("button.r", "unknown", json!({}));
        assert!(button.text().is_empty() && button.available());
        assert_eq!(
            entity("scene.s", "2026-12-23T10:00:00+00:00", json!({})).text(),
            ""
        );
    }

    #[test]
    fn changes_arrive_in_pieces() {
        let mut raw = Raw::new();
        apply(
            &mut raw,
            &json!({"a": {"light.a": {"s": "off", "a": {"x": 1, "y": 2}}}}),
        );
        apply(
            &mut raw,
            &json!({"c": {"light.a": {"+": {"s": "on", "a": {"z": 3}}, "-": {"a": ["x"]}}, "light.altro": {"+": {"s": "on"}}}}),
        );
        assert_eq!(raw["light.a"].0, "on");
        assert_eq!(
            Value::from(raw["light.a"].1.clone()),
            json!({"y": 2, "z": 3})
        );
        apply(&mut raw, &json!({"r": ["light.a"]}));
        assert!(raw.is_empty());
    }

    #[test]
    fn a_tap_does_the_natural_thing() {
        assert_eq!(
            natural("light.a", "on").unwrap(),
            ("homeassistant", "toggle")
        );
        assert_eq!(natural("lock.porta", "locked").unwrap(), ("lock", "unlock"));
        assert_eq!(
            natural("vacuum.r", "cleaning").unwrap(),
            ("vacuum", "return_to_base")
        );
        assert!(natural("sensor.t", "3").is_err());
        assert!(risky("lock.porta", None) && risky("cover.sconosciuta", None));
        assert!(!risky(
            "cover.tenda",
            Some(&entity("cover.tenda", "open", json!({})))
        ));
        assert!(risky(
            "cover.box",
            Some(&entity(
                "cover.box",
                "closed",
                json!({"device_class": "garage"})
            ))
        ));
        for id in ["alarm_control_panel.casa", "valve.acqua", "group.ignoto"] {
            assert!(risky(id, None), "{id}");
        }
        let group = |list| entity("group.g", "on", json!({"entity_id": list}));
        assert!(!risky("group.g", Some(&group(json!(["light.a"])))));
        for inside in ["lock.porta", "cover.box", "group.altro"] {
            let group = group(json!(["light.a", inside]));
            assert!(risky("group.g", Some(&group)), "{inside}");
        }
        assert!(!valid("light.a/../x") && !valid("light") && valid("light.a_1"));
    }
}
