//! A fake deck talks to the real server. The audio is fake: the PC's volume doesn't change.
#![allow(clippy::unwrap_used)]

use futures_util::{SinkExt, StreamExt};
use nexus_apps::{Apps, Playing, State};
use nexus_audio::Audio;
use nexus_config::Place;
use nexus_core::{Desk, Parts};
use nexus_extras::dictation::{Heard, Tell};
use nexus_extras::{Battery, Extras, Live, Media, Stats};
use nexus_links::{Entity, Links, State as Outside, Weather};
use nexus_screens::{Area, Monitor, Screens, Shown, State as ScreenState};
use nexus_server::{App, Arrived, Hand, Host, Side};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{net::TcpListener, time::timeout};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

type Deck =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn live() -> Live {
    let mouse = Battery {
        id: "M1".into(),
        name: "Razer lungo".into(),
        kind: "mouse",
        level: 54,
        charging: false,
    };
    Live {
        stats: Some(Stats {
            cpu: Some(7),
            ..Default::default()
        }),
        media: Some(Media {
            title: "Vignette".into(),
            playing: true,
            ..Default::default()
        }),
        batteries: vec![mouse],
        radios: nexus_extras::Radios {
            wifi: Some(true),
            bluetooth: Some(false),
        },
        sensors: [(
            "cpu_temp".to_owned(),
            (51, nexus_extras::sensors::Kind::Temperature),
        )]
        .into(),
        ..Default::default()
    }
}

/// Three screens like the real ones, with a picture each.
fn desktop() -> ScreenState {
    let sizes = [
        ("a", -527.0, 38.0, 527.0, 296.0),
        ("b", 0.0, 0.0, 798.0, 334.0),
        ("c", 798.0, 38.0, 527.0, 296.0),
    ];
    let monitor = |(id, x, y, w, h): (&str, f64, f64, f64, f64)| Monitor {
        id: id.into(),
        name: id.into(),
        primary: id == "b",
        area: Area::default(),
        place: Place { x, y, w, h },
        guessed: Place { x, y, w, h },
        ..Default::default()
    };
    let shown = |(n, id): (usize, &str)| {
        let mut jpeg = std::io::Cursor::new(Vec::new());
        let color = image::Rgb([60 + 80 * n as u8, 90, 200 - 80 * n as u8]);
        image::RgbImage::from_pixel(16, 9, color)
            .write_to(&mut jpeg, image::ImageFormat::Jpeg)
            .unwrap();
        let shown = Shown {
            name: "x.jpg".into(),
            file: "x.jpg".into(),
            id: format!("sfondo-{id}"),
            small: Arc::new(jpeg.into_inner()),
        };
        (id.to_owned(), shown)
    };
    ScreenState {
        monitors: sizes.map(monitor).into(),
        set: Some("Mare".into()),
        shown: ["a", "b", "c"].into_iter().enumerate().map(shown).collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn the_code_for_the_phone() {
    let host = Host {
        phone_address: Box::new(|| Some("http://192.168.1.2:8100/".into())),
        ..Host::default()
    };
    let (address, _, _, _) = start_hosted("codice", host).await;
    let get = async |path: &str| {
        reqwest::get(format!("http://{address}/api/{path}"))
            .await
            .unwrap()
    };
    let now: Value = get("system").await.json().await.unwrap();
    assert_eq!(now["phone"], "http://192.168.1.2:8100/");
    assert_eq!(now["phones"], json!([]));
    let code = get("phone/qr.svg").await;
    assert_eq!(code.headers()["content-type"], "image/svg+xml");
    let plain = qrcode::QrCode::new("http://192.168.1.2:8100/").unwrap();
    let plain = plain.render::<qrcode::render::svg::Color>().build();
    assert_eq!(code.text().await.unwrap(), plain);
}

async fn start(name: &str) -> (String, PathBuf) {
    let (address, proof, _, _) = start_with_apps(name).await;
    (address, proof)
}

async fn start_with_apps(name: &str) -> (String, PathBuf, Apps, Links) {
    start_hosted(name, Host::default()).await
}

async fn start_hosted(name: &str, host: Host) -> (String, PathBuf, Apps, Links) {
    start_with_audio(name, host, Audio::fake()).await
}

async fn start_with_audio(name: &str, host: Host, audio: Audio) -> (String, PathBuf, Apps, Links) {
    let (address, proof, apps, links, _) = start_app(name, host, audio).await;
    (address, proof, apps, links)
}

async fn start_app(
    name: &str,
    host: Host,
    audio: Audio,
) -> (String, PathBuf, Apps, Links, Arc<App>) {
    let dir = std::env::temp_dir().join(format!("nexus-test-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let proof = dir.join("premuto.txt");
    let config = json!({"schema_version": 3, "active_page": "Home",
        "game_profiles": {"doom.exe": {"title": "Doom", "page": "Partita"}}, "hardware_faders_count": 5, "battery_aliases": {"M1": {"name": "Mouse"}}, "hardware_faders": {"0": "@master", "1": "@music"},
        "audio_categories": {"master": {"name": "Master"}, "music": {"name": "Music", "targets": "spotify.exe"}},
        "pages": {
        "Home": {"rows": 2, "cols": 2, "buttons": [
            null,
            {"name": "Prova", "elementType": "button", "actionType": "cmd",
             "actionValue": format!("echo ok>\"{}\"", proof.display()), "x": 0, "y": 0},
            {"name": "Futuro", "elementType": "button", "actionType": "system", "actionValue": "night_light", "x": 1, "y": 0},
            {"name": "Mic", "elementType": "button", "actionType": "system", "actionValue": "toggle_mic_mute", "x": 1, "y": 1},
            {"name": "Uscita", "elementType": "audio_output"},
            {"name": "Cartella", "elementType": "folder", "folder": {"rows": 1, "cols": 2, "buttons": [
                {"name": "Mic", "elementType": "button", "actionType": "system", "actionValue": "toggle_mic_mute"},
                {"name": "Sfondo", "elementType": "wallpaper", "widgetData": "C:\\segreta"}]}},
            {"name": "Spegni", "elementType": "button", "actionType": "system", "actionValue": "shutdown",
             "holdAction": {"type": "change_page", "value": "Segreta"}},
            {"name": "Due", "elementType": "button", "actionType": "system", "actionValue": "toggle_mic_mute",
             "altId": "a1", "altName": "Pagina", "altAction": {"type": "change_page", "value": "Partita"}},
            {"name": "Sfondi", "elementType": "button", "actionType": "wallpapers", "actionValue": "mare"}
        ]},
        "Partita": {"rows": 1, "cols": 1, "isHidden": true, "buttons": []},
        "Segreta": {"rows": 1, "cols": 1, "isHidden": true, "background": {"image": "/user-bg/a.jpg", "color": "url(x)"}, "buttons": [
            {"name": "Luce", "elementType": "button", "actionType": "home_assistant", "actionValue": "light.sala"},
            {"name": "Porta", "elementType": "button", "actionType": "home_assistant", "actionValue": "lock.porta"},
            {"name": "Luce", "elementType": "category_volume", "widgetData": "ha:light.sala"},
            {"name": "Reg", "elementType": "button", "actionType": "obs", "actionValue": "ToggleRecord"},
            {"name": "Meteo", "elementType": "weather", "widgetData": "Roma"},
            {"name": "Tutto", "elementType": "button", "actionType": "home_assistant", "actionValue": "", "service": "light.turn_off",
             "data": {"area_id": "sala"}, "homeState": "none", "confirm": true},
            {"name": "Cancello", "elementType": "button", "actionType": "home_assistant", "actionValue": "camera.c", "homeState": "hidden"},
            {"name": "Esco", "elementType": "button", "actionType": "sequence", "steps": [
                {"type": "home_assistant", "value": "light.sala"}, {"type": "home_assistant", "value": "cover.box"}]},
            {"name": "Box", "elementType": "category_volume", "widgetData": "ha:cover.box"},
            {"name": "Rete", "elementType": "button", "actionType": "system", "actionValue": "toggle_wifi"},
            {"name": "Cuffie", "elementType": "button", "actionType": "system", "actionValue": "toggle_bluetooth"},
            {"name": "Via", "elementType": "button", "actionType": "sequence", "steps": [{"type": "system", "value": "toggle_wifi"}]}]},
        "Nascosta": {"rows": 1, "cols": 1, "isHidden": true, "buttons": [
            {"name": "No", "elementType": "button", "actionType": "cmd", "actionValue": "exit"}]}
    }});
    let config_path = dir.join("config.json");
    std::fs::write(&config_path, config.to_string()).unwrap();
    let settings = dir.join("settings.json");
    let _ = std::fs::remove_file(&settings);
    let apps = Apps::fake(State::default());
    let links = Links::fake(Outside::default());
    let parts = Parts {
        audio,
        extras: Extras::fake(live()),
        apps: apps.clone(),
        links: links.clone(),
        screens: Screens::fake(desktop()),
    };
    let app = App::new(
        Desk::open(config_path, settings, parts, false).unwrap(),
        Arc::new(nexus_server::Phones::open(None).unwrap()),
        8100,
        host,
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    let app = Arc::new(app);
    tokio::spawn(nexus_server::serve(listener, app.clone()));
    (address, proof, apps, links, app)
}

async fn say(deck: &mut Deck, message: Value) {
    deck.send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

/// Next message of the kind asked for; the others are skipped.
async fn next(deck: &mut Deck, kind: &str) -> Value {
    timeout(Duration::from_secs(5), async {
        loop {
            if let Message::Text(text) = deck.next().await.unwrap().unwrap() {
                let value: Value = serde_json::from_str(&text).unwrap();
                if value["t"] == kind {
                    return value;
                }
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("no \"{kind}\" message"))
}

#[tokio::test]
async fn without_audio_the_deck_stays_connected() {
    let (address, ..) = start_with_audio("muto", Host::default(), Audio::gone()).await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    next(&mut deck, "layout").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    say(&mut deck, json!({"t": "press", "page": "Home", "i": 6})).await;
    next(&mut deck, "confirm").await;
}

#[tokio::test]
async fn wifi_off_asks_for_confirmation_bluetooth_on_does_not() {
    let (address, _) = start("radio").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let layout = next(&mut deck, "layout").await;
    let mut pages = layout["pages"].as_array().unwrap().iter();
    let page = pages.find(|p| p["name"] == "Segreta").unwrap();
    let shows = |i: usize| {
        let mut items = page["items"].as_array().unwrap().iter();
        items.find(|b| b["i"] == i).unwrap()["shows"].clone()
    };
    assert_eq!((shows(9), shows(10)), (json!("wifi"), json!("bluetooth")));
    let radios = next(&mut deck, "radios").await;
    assert_eq!(
        (&radios["wifi"], &radios["bluetooth"]),
        (&json!(true), &json!(false))
    );
    let tap = |i| json!({"t": "press", "page": "Segreta", "i": i});
    for i in [9, 11] {
        say(&mut deck, tap(i)).await;
        assert_eq!(next(&mut deck, "confirm").await["i"], i);
    }
    // Here the test doesn't touch the real Bluetooth: it gets to the action and stops.
    say(&mut deck, tap(10)).await;
    let end = next(&mut deck, "error").await;
    assert!(end["text"].as_str().unwrap().contains("prova"));
}

#[tokio::test]
async fn offers_the_app_to_the_phone() {
    let (address, _) = start("app").await;
    let url = format!("http://{address}/app/nexus.apk");
    let reply = reqwest::get(url).await.unwrap();
    assert!(reply.status().is_success());
    assert!(reply.bytes().await.unwrap().starts_with(b"PK"));
    assert!(nexus_server::phone_app_version() > 0);
}

#[tokio::test]
async fn the_app_commands_the_screen() {
    let (address, _) = start("schermo").await;
    let screen = async |on: bool| {
        let client = reqwest::Client::new();
        let url = format!("http://{address}/api/phone/screen");
        client
            .post(url)
            .json(&json!({"on": on}))
            .send()
            .await
            .unwrap()
            .status()
    };
    let (mut browser, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut browser, json!({"t": "hello"})).await;
    next(&mut browser, "layout").await;
    assert!(!screen(false).await.is_success(), "a browser can't do it");

    let (mut app, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut app, json!({"t": "hello", "app": true})).await;
    next(&mut app, "layout").await;
    for on in [false, true] {
        assert!(screen(on).await.is_success());
        assert_eq!(next(&mut app, "screen").await["on"], on);
    }
    app.close(None).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!screen(true).await.is_success(), "the app has left");
}

/// A phone: here nothing trusts the fact of being on the same PC.
#[tokio::test]
async fn a_phone_gets_in_with_its_key_and_can_be_forgotten() {
    let host = Host {
        trust_local: false,
        ..Host::default()
    };
    let (address, _, _, _, app) = start_app("phone", host, Audio::fake()).await;
    let folder = app.desk.folder("icons");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("mia.png"), "x").unwrap();
    let open = async || {
        let url = format!("ws://{address}/ws");
        connect_async(url).await.unwrap().0
    };
    let hello = |id: &str| json!({"t": "hello", "device": id, "name": "Cucina"});
    let id = "a".repeat(32);

    // Without a valid name, or claiming to be the Studio, there is no way in.
    let studio = json!({"t": "hello", "device": id, "studio": true});
    for bad in [json!({"t": "hello"}), hello("../x"), studio] {
        let mut phone = open().await;
        say(&mut phone, bad).await;
        next(&mut phone, "denied").await;
    }

    let mut phone = open().await;
    say(&mut phone, hello(&id)).await;
    // A page left open from another version must find out before being asked anything.
    assert_eq!(
        next(&mut phone, "build").await["build"]
            .as_str()
            .unwrap()
            .len(),
        62
    );
    let code = next(&mut phone, "waiting").await["code"].clone();
    let asked = app.pairing.subscribe().borrow()[0].clone();
    assert_eq!(code, asked.code);
    app.pairing.answer(asked.id, true);
    let key = next(&mut phone, "key").await["key"].clone();
    let key = key.as_str().unwrap();
    assert_eq!(app.known.list()[0].name, "Cucina");

    // A wrong signature leads back to the approval.
    let mut fake = open().await;
    say(&mut fake, hello(&id)).await;
    next(&mut fake, "prove").await;
    say(&mut fake, json!({"t": "proof", "mac": key})).await;
    next(&mut fake, "waiting").await;
    drop(fake);

    let mut phone = open().await;
    say(&mut phone, hello(&id)).await;
    let nonce = next(&mut phone, "prove").await["nonce"].clone();
    let text = format!("enter:{}", nonce.as_str().unwrap());
    let mac = app.known.sign(&id, &text).unwrap();
    say(&mut phone, json!({"t": "proof", "mac": mac})).await;
    let layout = next(&mut phone, "layout").await;

    // Personal pictures want the secret part that came with the pages.
    let icon = async |pass: &str| {
        let url = format!("http://{address}/user-icons/mia.png{pass}");
        reqwest::get(url).await.unwrap().status()
    };
    let pass = format!("?s={}", layout["files"].as_str().unwrap());
    assert_eq!(
        (icon("").await, icon("?s=x").await),
        (
            reqwest::StatusCode::NOT_FOUND,
            reqwest::StatusCode::NOT_FOUND
        )
    );
    assert_eq!(icon(&pass).await, 200);

    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/phone/forget");
    let left = http
        .post(url)
        .json(&json!({"id": id}))
        .send()
        .await
        .unwrap();
    assert_eq!(left.json::<Value>().await.unwrap()["phones"], json!([]));
    timeout(Duration::from_secs(5), async {
        while let Some(Ok(message)) = phone.next().await {
            if message.is_close() {
                break;
            }
        }
    })
    .await
    .expect("forgotten, it must leave at once");
    let mut phone = open().await;
    say(&mut phone, hello(&id)).await;
    next(&mut phone, "waiting").await;
}

#[tokio::test]
async fn the_pc_counts_the_second_tap() {
    let (address, _, _, links) = start_with_apps("cancello").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    next(&mut deck, "layout").await;
    let garage = json!({"device_class": "garage", "current_position": 0, "supported_features": 15});
    let garage = Entity::read("cover.box", "closed", garage.as_object().unwrap());
    links.pretend(Outside {
        entities: [("cover.box".to_owned(), garage)].into(),
        ..Outside::default()
    });
    next(&mut deck, "home").await;
    let press = |value: &str| json!({"t": "control", "entity": "cover.box", "key": "move", "value": value, "sure": true});
    let quiet = async |deck: &mut Deck| {
        let wait = Duration::from_millis(500);
        timeout(wait, next(deck, "error")).await.is_err()
    };
    // Calling itself already sure isn't enough, nor is a different command or an accidental double
    // tap.
    for value in ["open", "close", "close"] {
        say(&mut deck, press(value)).await;
    }
    assert!(quiet(&mut deck).await, "it must not move");
    say(&mut deck, press("close")).await;
    // In tests there is no home: the error tells that the command left.
    next(&mut deck, "error").await;
    assert!(quiet(&mut deck).await);
}

#[tokio::test]
async fn from_the_tap_to_the_action_on_the_pc() {
    let (address, proof) = start("tocco").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;

    let layout = next(&mut deck, "layout").await;
    let pages = layout["pages"].as_array().unwrap();
    let names: Vec<_> = pages.iter().map(|p| (&p["name"], &p["hidden"])).collect();
    assert_eq!(
        names,
        [
            (&json!("Home"), &json!(false)),
            (&json!("Partita"), &json!(true)),
            (&json!("Segreta"), &json!(true))
        ],
        "only hidden pages that something can open are sent"
    );
    assert_eq!(layout["build"].as_str().unwrap().len(), 62);
    assert_eq!(layout["pages"][0]["items"][0]["i"], 1);
    assert!(
        !layout.to_string().contains("echo"),
        "commands stay on the PC"
    );

    say(&mut deck, json!({"t": "press", "page": "Home", "i": 1})).await;
    let done = timeout(Duration::from_secs(10), async {
        while !proof.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    done.await.expect("the command must leave");

    for (page, i) in [("Home", 2), ("Home", 0), ("Home", 99), ("Nascosta", 0)] {
        say(&mut deck, json!({"t": "press", "page": page, "i": i})).await;
        next(&mut deck, "error").await;
    }
}

#[tokio::test]
async fn the_studio_tests_a_button() {
    let (address, proof) = start("prova").await;
    let _ = std::fs::remove_file(&proof);
    let http = reqwest::Client::new();
    let touch = async |body: Value| {
        let url = format!("http://{address}/api/button/test");
        let answer = http.post(url).json(&body).send().await.unwrap();
        (
            answer.status().as_u16(),
            answer.json::<Value>().await.unwrap(),
        )
    };
    let tap = |i: usize, touch: &str| json!({"page": "Home", "i": i, "touch": touch});
    assert_eq!(touch(tap(1, "tap")).await, (200, json!({"now": "done"})));
    let done = timeout(Duration::from_secs(10), async {
        while !proof.exists() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    });
    done.await.expect("the command must leave");
    assert_eq!(touch(tap(6, "tap")).await.1["now"], "confirm");
    assert_eq!(touch(tap(6, "hold")).await.1["page"], "Segreta");
    // The second action can be tested on its own, as many times as needed.
    for _ in 0..2 {
        assert_eq!(touch(tap(7, "second")).await.1["page"], "Partita");
    }
    assert_eq!(touch(tap(2, "second")).await.0, 400);
    assert_eq!(touch(tap(0, "tap")).await.0, 400);
    let inside = json!({"page": "Home", "i": 5, "sub": 0, "touch": "tap"});
    assert_eq!(touch(inside).await.1["now"], "done");

    // The Studio sends the pages as JavaScript orders them, and the real order separately.
    let url = format!("http://{address}/api/config");
    let mut now: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    let page = json!({"rows": 1, "cols": 1, "buttons": []});
    let first = now["config"]["page_order"][0].as_str().unwrap().to_owned();
    now["config"]["pages"]["2"] = page.clone();
    now["config"]["pages"]["10"] = page;
    let order = now["config"]["page_order"].as_array_mut().unwrap();
    order.insert(1, "10".into());
    order.insert(2, "2".into());
    let saved = http.put(&url).json(&now).send().await.unwrap();
    let saved: Value = saved.json().await.unwrap();
    let names: Vec<_> = (0..3).map(|i| saved["views"][i]["name"].clone()).collect();
    assert_eq!(names, [first.as_str(), "10", "2"]);

    // What types waits for the right window to be in front.
    let url = format!("http://{address}/api/config");
    let mut now: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    let button = &mut now["config"]["pages"]["Home"]["buttons"][1];
    button["actionType"] = "type_text".into();
    button["actionValue"] = "ciao".into();
    button["confirm"] = true.into();
    http.put(&url).json(&now).send().await.unwrap();
    assert_eq!(touch(tap(1, "tap")).await.1["now"], "confirm");
    let sure = json!({"page": "Home", "i": 1, "touch": "tap", "sure": true});
    assert_eq!(touch(sure).await.1["now"], "types");
}

/// Next state of a channel that satisfies the request.
async fn channel(deck: &mut Deck, id: &str, ok: impl Fn(&Value) -> bool) {
    loop {
        let vol = next(deck, "vol").await;
        if vol["id"] == id && ok(&vol) {
            return;
        }
    }
}

#[tokio::test]
async fn volumes_reach_every_deck() {
    let (address, _) = start("volume").await;
    let (mut a, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    let (mut b, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    for deck in [&mut a, &mut b] {
        say(deck, json!({"t": "hello"})).await;
        assert_eq!(
            next(deck, "layout").await["pages"][0]["items"][2]["mutes"],
            "mic"
        );
        channel(deck, "music", |c| c["v"] == 40 && c["m"] == false).await;
    }
    say(&mut a, json!({"t": "vol", "id": "music", "v": 70})).await;
    channel(&mut b, "music", |c| c["v"] == 70).await;
    say(&mut b, json!({"t": "press", "page": "Home", "i": 3})).await;
    channel(&mut a, "mic", |c| c["m"] == true).await;
    say(&mut b, json!({"t": "press", "page": "Home", "i": 4})).await;
    while next(&mut a, "audio").await["output"] != "Speakers" {}

    // Faders can't be changed from a phone.
    say(&mut a, json!({"t": "assign", "fader": 0, "target": "mic"})).await;
    assert_eq!(
        next(&mut a, "error").await["text"],
        "Can only be changed from the PC"
    );
}

#[tokio::test]
async fn only_the_studio_sees_the_single_apps() {
    let (address, _) = start("volume-app").await;
    let app = "app:spotify.exe";
    let url = format!("ws://{address}/ws");
    let (mut phone, _) = connect_async(&url).await.unwrap();
    let (mut studio, _) = connect_async(&url).await.unwrap();
    say(&mut phone, json!({"t": "hello"})).await;
    say(&mut studio, json!({"t": "hello", "studio": true})).await;
    say(&mut studio, json!({"t": "vol", "id": app, "v": 15})).await;
    channel(&mut studio, app, |c| c["v"] == 15).await;
    say(&mut studio, json!({"t": "vol", "id": "music", "v": 66})).await;
    loop {
        let vol = next(&mut phone, "vol").await;
        assert!(!vol["id"].as_str().unwrap().starts_with("app:"));
        if vol["id"] == "music" && vol["v"] == 66 {
            break;
        }
    }
}

#[tokio::test]
async fn folders_and_live_widgets() {
    let (address, _) = start("widget").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let layout = next(&mut deck, "layout").await;
    let folder = &layout["pages"][0]["items"][4]["folder"];
    assert_eq!(folder["items"][1]["target"], "0");
    assert!(
        !layout.to_string().contains("segreta"),
        "paths stay on the PC"
    );

    assert_eq!(next(&mut deck, "stats").await["cpu"], 7);
    let sensors = next(&mut deck, "sensors").await;
    assert_eq!(sensors["list"]["cpu_temp"], json!([51, "Temperature"]));
    assert_eq!(next(&mut deck, "media").await["media"]["title"], "Vignette");
    assert_eq!(
        next(&mut deck, "batteries").await["list"][0]["name"],
        "Mouse"
    );
    let mixer = next(&mut deck, "mixer").await;
    assert_eq!(mixer["faders"].as_array().unwrap().len(), 6);
    assert_eq!(
        (&mixer["faders"][1]["name"], &mixer["faders"][2]),
        (&json!("Music"), &Value::Null)
    );

    say(
        &mut deck,
        json!({"t": "press", "page": "Home", "i": 5, "sub": 0}),
    )
    .await;
    channel(&mut deck, "mic", |c| c["m"] == true).await;
    say(
        &mut deck,
        json!({"t": "press", "page": "Home", "i": 5, "sub": 9}),
    )
    .await;
    next(&mut deck, "error").await;
}

#[tokio::test]
async fn faders_are_reassigned_from_the_pc() {
    let (address, _) = start("fader").await;
    let (mut pc, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut pc, json!({"t": "hello", "studio": true})).await;
    let first = next(&mut pc, "faders").await;
    assert_eq!(first["link"], "off");
    assert_eq!(first["faders"].as_array().unwrap().len(), 6);
    assert_eq!(first["faders"][1]["target"], "music");

    assert_eq!(first["faders"][5]["target"], "mic");
    assert_eq!(first["flipped"], false);
    say(&mut pc, json!({"t": "flip", "on": true})).await;
    let turned = next(&mut pc, "faders").await;
    assert_eq!(turned["flipped"], true);
    assert_eq!(
        turned["faders"][1]["target"], "music",
        "each number keeps its own"
    );
    say(&mut pc, json!({"t": "count", "n": 7})).await;
    assert_eq!(next(&mut pc, "faders").await["faders"][6]["target"], "");
    say(
        &mut pc,
        json!({"t": "assign", "fader": 5, "target": "music"}),
    )
    .await;
    assert_eq!(
        next(&mut pc, "faders").await["faders"][5]["target"],
        "music"
    );
}

#[tokio::test]
async fn another_site_does_not_get_in() {
    let (address, _) = start("sito").await;
    let mut request = format!("ws://{address}/ws").into_client_request().unwrap();
    request
        .headers_mut()
        .insert("origin", "https://sito.example".parse().unwrap());
    assert!(connect_async(request).await.is_err());
}

#[tokio::test]
async fn shutdown_wants_two_separate_taps() {
    let (address, _) = start("conferma").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let shutdown = json!({"t": "press", "page": "Home", "i": 6});
    say(&mut deck, shutdown.clone()).await;
    let asked = next(&mut deck, "confirm").await;
    assert_eq!((&asked["page"], &asked["i"]), (&json!("Home"), &json!(6)));
    // A double tap too quick doesn't count: if it did the error would arrive.
    say(&mut deck, shutdown.clone()).await;
    let early = timeout(Duration::from_millis(300), next(&mut deck, "error")).await;
    assert!(early.is_err());
    tokio::time::sleep(Duration::from_millis(200)).await;
    // With fake apps the action stops here, but it gets here.
    say(&mut deck, shutdown).await;
    assert_eq!(next(&mut deck, "error").await["text"], "Failed: prova");

    say(
        &mut deck,
        json!({"t": "press", "page": "Home", "i": 6, "hold": true}),
    )
    .await;
    assert_eq!(next(&mut deck, "go").await["page"], "Segreta");
}

#[tokio::test]
async fn a_two_action_button_alternates_them() {
    let (address, _) = start("due").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let layout = next(&mut deck, "layout").await;
    let item = &layout["pages"][0]["items"][6];
    assert_eq!((&item["alt"], &item["mutes"]), (&json!("a1"), &Value::Null));
    assert_eq!(next(&mut deck, "now").await["alts"], json!([]));
    let press = json!({"t": "press", "page": "Home", "i": 7});
    say(&mut deck, press.clone()).await;
    assert_eq!(next(&mut deck, "now").await["alts"], json!(["a1"]));
    say(&mut deck, press).await;
    assert_eq!(next(&mut deck, "go").await["page"], "Partita");
    assert_eq!(next(&mut deck, "now").await["alts"], json!([]));
}

#[tokio::test]
async fn a_game_opens_its_page() {
    let (address, _, apps, _) = start_with_apps("gioco").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let quiet = next(&mut deck, "now").await;
    assert_eq!(
        (&quiet["page"], &quiet["game"]),
        (&Value::Null, &Value::Null)
    );

    let game = Playing {
        exe: "doom.exe".into(),
        title: "Doom".into(),
        cover: None,
        folder: None,
        started: nexus_core::now_ms() - 60_000,
        fresh: false,
    };
    apps.pretend(State {
        games: vec![game],
        ..Default::default()
    });
    let now = next(&mut deck, "now").await;
    assert_eq!(
        (&now["page"], &now["game"]["title"]),
        (&json!("Partita"), &json!("Doom"))
    );
    assert!(now["game"]["elapsed"].as_i64().unwrap() >= 60_000);

    apps.pretend(State::default());
    assert_eq!(next(&mut deck, "now").await["page"], Value::Null);
}

#[tokio::test]
async fn lights_obs_and_weather_reach_the_deck() {
    let (address, _, _, links) = start_with_apps("casa").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let layout = next(&mut deck, "layout").await;
    let page = layout["pages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Segreta")
        .unwrap();
    assert_eq!(
        page["background"],
        json!({"color": null, "image": "/user-bg/a.jpg", "dim": 40})
    );
    assert_eq!(page["items"][0]["entity"], "light.sala");
    assert_eq!(next(&mut deck, "home").await["list"], json!([]));

    let attributes = json!({"friendly_name": "Sala", "supported_color_modes": ["brightness"], "brightness": 128});
    let camera = Entity::read("camera.c", "idle", &Default::default());
    let light = Entity::read("light.sala", "on", attributes.as_object().unwrap());
    let garage = json!({"friendly_name": "Box", "device_class": "garage", "current_position": 0, "supported_features": 15});
    let garage = Entity::read("cover.box", "closed", garage.as_object().unwrap());
    let mut state = Outside {
        entities: [
            ("cover.box".to_owned(), garage),
            ("light.sala".to_owned(), light),
            ("camera.c".to_owned(), camera),
        ]
        .into(),
        weather: [(
            "Roma".to_owned(),
            Weather {
                temperature: 12,
                ..Default::default()
            },
        )]
        .into(),
        ..Default::default()
    };
    state.obs_state.recording = true;
    links.pretend(state);
    let home = next(&mut deck, "home").await;
    // The camera's address has a secret part; without it nothing can be seen.
    let live = home["list"][0]["live"].as_str().unwrap().to_owned();
    assert!(live.len() > 32 && live.ends_with("/camera.c"));
    let status = async |path: String| {
        let answer = reqwest::get(format!("http://{address}/camera/{path}/photo")).await;
        answer.unwrap().status().as_u16()
    };
    assert_eq!(status(live.clone()).await, 502, "home not connected");
    assert_eq!(status("sbagliato/camera.c".into()).await, 404);
    assert_eq!(status(live.replace("camera.c", "camera.altra")).await, 404);
    assert_eq!(
        (&page["items"][6]["camera"], &page["items"][6]["silent"]),
        (&json!(true), &json!(true))
    );
    assert_eq!(
        json!([home["list"][2]]),
        json!([{"id": "light.sala", "text": "50%", "on": true, "ok": true, "panel": true}])
    );
    let garage = next(&mut deck, "vol").await;
    assert_eq!(
        (&garage["id"], &garage["ask"]),
        (&json!("ha:cover.box"), &json!(true))
    );
    let slider = next(&mut deck, "vol").await;
    assert_eq!(slider["ask"], Value::Null);
    assert_eq!(
        (&slider["id"], &slider["v"]),
        (&json!("ha:light.sala"), &json!(50))
    );
    assert_eq!(next(&mut deck, "obs").await["on"], json!(["ToggleRecord"]));
    assert_eq!(
        next(&mut deck, "weather").await["list"]["Roma"]["temperature"],
        12
    );

    // A lock wants two taps, and can't be driven as a slider.
    say(&mut deck, json!({"t": "press", "page": "Segreta", "i": 1})).await;
    assert_eq!(next(&mut deck, "confirm").await["i"], 1);
    say(&mut deck, json!({"t": "mute", "id": "ha:lock.porta"})).await;
    next(&mut deck, "error").await;

    // The same if the gate is inside a macro or moves with a slider.
    say(&mut deck, json!({"t": "press", "page": "Segreta", "i": 7})).await;
    assert_eq!(next(&mut deck, "confirm").await["i"], 7);
    say(
        &mut deck,
        json!({"t": "vol", "id": "ha:cover.box", "v": 40}),
    )
    .await;

    // A card that asks for confirmation in Home Assistant asks here too.
    say(&mut deck, json!({"t": "press", "page": "Segreta", "i": 5})).await;
    assert_eq!(next(&mut deck, "confirm").await["i"], 5);

    // The controls arrive when they are opened; a gesture they don't offer is refused.
    say(&mut deck, json!({"t": "panel", "entity": "light.sala"})).await;
    let panel = next(&mut deck, "panel").await;
    assert_eq!(panel["name"], "Sala");
    assert_eq!(panel["controls"][1]["key"], "brightness");
    assert_eq!(panel["controls"][1]["value"], 50.0);
    say(
        &mut deck,
        json!({"t": "control", "entity": "light.sala", "key": "color", "value": "unlock"}),
    )
    .await;
    next(&mut deck, "error").await;

    // Spotify isn't connected: the list is empty and the user knows why.
    say(
        &mut deck,
        json!({"t": "list", "from": "spotify", "tab": "tracks"}),
    )
    .await;
    let list = next(&mut deck, "list").await;
    assert_eq!(
        (&list["tab"], &list["items"]),
        (&json!("tracks"), &json!([]))
    );
    assert!(
        next(&mut deck, "error").await["text"]
            .as_str()
            .unwrap()
            .contains("Spotify")
    );
}

#[tokio::test]
async fn the_studio_saves_and_the_decks_update() {
    let (address, _) = start("studio").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    next(&mut deck, "layout").await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/config");
    let mut now: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(
        now["views"].as_array().unwrap().len(),
        4,
        "all the pages to the Studio"
    );
    now["config"]["pages"]["Home"]["buttons"][1]["name"] = "Cambiato".into();
    let saved = http.put(&url).json(&now).send().await.unwrap();
    assert_eq!(saved.status(), 200);
    let layout = next(&mut deck, "layout").await;
    assert_eq!(layout["pages"][0]["items"][0]["name"], "Cambiato");
    // The same hash doesn't hold twice.
    assert_eq!(
        http.put(&url).json(&now).send().await.unwrap().status(),
        409
    );
    let copies: Value = http
        .get(format!("http://{address}/api/backups"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(copies.as_array().unwrap().len(), 1);
    assert_eq!(copies[0]["changes"], Value::Null, "it is the oldest");
    let url_copies = format!("http://{address}/api/backups");
    let kept = http.put(&url_copies).send().await.unwrap();
    assert_eq!(kept.json::<Value>().await.unwrap()["new"], true);
    let copies: Value = http
        .get(&url_copies)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(copies[0]["changes"], json!(["Page Home changed"]));
    let name = json!({"name": copies[0]["name"]});
    for wanted in [200, 400] {
        let gone = http.delete(&url_copies).json(&name).send().await.unwrap();
        assert_eq!(gone.status(), wanted);
    }

    let other = http
        .get(&url)
        .header("origin", "https://sito.example")
        .send()
        .await
        .unwrap();
    assert_eq!(other.status(), 403);
    let secret = json!({"spotify_refresh": "x"});
    let links = format!("http://{address}/api/links");
    assert_eq!(
        http.put(&links)
            .json(&secret)
            .send()
            .await
            .unwrap()
            .status(),
        400
    );
    let status: Value = http.get(&links).send().await.unwrap().json().await.unwrap();
    assert_eq!(
        status["spotify"]["back"],
        "http://127.0.0.1:8100/spotify/callback"
    );
    assert_eq!(status["phone"]["link"]["state"], "off");
    let put = async |body: Value| http.put(&links).json(&body).send().await.unwrap().status();
    let good = json!({"home_url": "casa:8123", "home_token": "segreto"});
    assert_eq!(put(good).await, 200);
    let moved = json!({"home_url": "altra:8123"});
    assert_eq!(put(moved).await, 502, "the key does not follow the address");
    let status = http.get(&links).send().await.unwrap().text().await.unwrap();
    assert!(!status.contains("segreto"));
    let status: Value = serde_json::from_str(&status).unwrap();
    assert_eq!(status["home"]["url"], "http://casa:8123");
    assert_eq!(status["home"]["token"], true);
    let open = http
        .post(format!("{links}/open"))
        .json(&json!({"service": "obs"}));
    assert_eq!(open.send().await.unwrap().status(), 400);
}

#[tokio::test]
async fn the_bar_keeps_its_pins() {
    let (address, _) = start("bar").await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/bar");
    let read = async || -> Value { http.get(&url).send().await.unwrap().json().await.unwrap() };
    let put = async |url: String, body: Value| {
        let answer = http.put(url).json(&body).send().await.unwrap();
        answer.status()
    };
    let first = read().await;
    assert_eq!(first["bar"]["on"], false, "off until someone wants it");
    assert_eq!(first["monitors"].as_array().unwrap().len(), 3);

    let pins = json!([{"name": "Editor", "path": "C:\\e.lnk", "exe": "e.exe"}]);
    assert_eq!(put(format!("{url}/pins"), pins.clone()).await, 200);
    let new = json!({"on": true, "screens": {"a": "left"}, "end": ["clock", "clock", "what"], "pins": []});
    assert_eq!(put(url.clone(), new).await, 200);
    assert_eq!(put(format!("{url}/icons"), json!(["chat.exe"])).await, 200);
    assert_eq!(put(url.clone(), read().await["bar"].take()).await, 200);
    let bar = read().await["bar"].take();
    assert_eq!(bar["pins"], pins);
    assert_eq!(bar["icons"], json!(["chat.exe"]));
    assert_eq!(bar["screens"], json!({"a": "left"}));
    assert_eq!(bar["end"], json!(["clock"]));
    assert_eq!(
        put(url.clone(), json!({"screens": {"a": "middle"}})).await,
        422
    );

    let page = http
        .get(format!("http://{address}/bar.html"))
        .send()
        .await
        .unwrap();
    let policy = page.headers()["content-security-policy"].to_str().unwrap();
    assert!(policy.contains("data:") && policy.contains("frame-ancestors 'none'"));
}

#[tokio::test]
async fn a_scene_starts_and_goes_back() {
    let audio = Audio::fake();
    let (address, _, _, _, app) = start_app("scenes", Host::default(), audio).await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/scenes");
    let open = async |studio: bool| {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({"t": "hello", "studio": studio})).await;
        deck
    };
    let (mut studio, mut deck) = (open(true).await, open(false).await);
    assert_eq!(next(&mut studio, "scenes").await["list"], json!([]));
    let level = || {
        app.desk.audio.subscribe().borrow().channels["master"]
            .level
            .unwrap()
    };
    let now: Value = http
        .get(format!("{url}/now"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(now["audio"]["levels"]["master"], level());

    let all =
        json!([{"id": "a", "name": "Work", "page": "P", "audio": {"levels": {"master": 12}}}]);
    let saved = http.put(&url).json(&all).send().await.unwrap();
    assert_eq!(saved.status(), 200);
    assert_eq!(next(&mut studio, "scenes").await["list"][0]["name"], "Work");
    let call = async |what: &str, body: Value| {
        let sent = http.post(format!("{url}/{what}")).json(&body).send().await;
        sent.unwrap().status()
    };
    assert_eq!(call("start", json!({"id": "none"})).await, 400);
    assert_eq!(level(), 40);
    assert_eq!(call("start", json!({"id": "a"})).await, 200);
    assert_eq!(next(&mut deck, "go").await["page"], "P");
    timeout(Duration::from_secs(5), async {
        while next(&mut studio, "scenes").await["run"]["busy"] != false || level() != 12 {}
    })
    .await
    .unwrap();
    // The phone doesn't get what is on the PC.
    app.desk.set_deck_rests(true).unwrap();
    let told = next(&mut open(false).await, "scenes").await;
    assert_eq!(
        (&told["run"]["id"], &told["run"]["steps"]),
        (&json!("a"), &json!([]))
    );
    assert_eq!(call("back", json!({})).await, 200);
    timeout(Duration::from_secs(5), async {
        while level() != 40 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn the_deck_sleeps_with_the_screens() {
    let audio = Audio::fake();
    let (address, _, _, _, app) = start_app("rest", Host::default(), audio).await;
    let open = async |studio: bool| {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({"t": "hello", "studio": studio})).await;
        deck
    };
    let mut deck = open(false).await;
    assert_eq!(next(&mut deck, "rest").await["on"], false);
    app.desk.set_deck_rests(true).unwrap();
    app.desk.screens.power.pretend(false);
    assert_eq!(next(&mut deck, "rest").await["on"], true);
    assert_eq!(next(&mut open(false).await, "rest").await["on"], true);
    say(&mut deck, json!({"t": "wake"})).await;
    app.desk.screens.power.pretend(true);
    assert_eq!(next(&mut deck, "rest").await["on"], false);

    let mut studio = open(true).await;
    assert_eq!(next(&mut studio, "power").await["awake"], Value::Null);
    say(&mut studio, json!({"t": "awake", "minutes": 0})).await;
    assert_eq!(next(&mut studio, "power").await["awake"], 0);
    say(&mut studio, json!({"t": "awake"})).await;
    assert_eq!(next(&mut studio, "power").await["awake"], Value::Null);
    // The last one stays on.
    for screen in ["a", "b"] {
        say(
            &mut studio,
            json!({"t": "turn", "screen": screen, "on": false}),
        )
        .await;
        let now = next(&mut studio, "power").await;
        let its = |s: &&Value| s["id"] == screen;
        assert_eq!(
            now["screens"].as_array().unwrap().iter().find(its).unwrap()["off"],
            true
        );
    }
    say(
        &mut studio,
        json!({"t": "turn", "screen": "c", "on": false}),
    )
    .await;
    next(&mut studio, "error").await;
    let off = app.desk.screens.dark.subscribe().borrow().clone();
    assert!(!off.contains("c"), "{off:?}");
}

#[tokio::test]
async fn widgets_keep_what_the_notes_say() {
    let (address, _) = start("widgets").await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/widgets");
    let put = async |url: String, body: Value| {
        let answer = http.put(url).json(&body).send().await.unwrap();
        answer.status().as_u16()
    };
    let note = |x: f64| json!([{"id": "n", "kind": "note", "screen": "a", "x": x, "y": 0.1, "w": 0.2, "h": 0.2, "text": ""}]);
    assert_eq!(put(url.clone(), note(0.1)).await, 200);
    assert_eq!(
        put(format!("{url}/n/text"), json!({"text": "milk"})).await,
        200
    );
    assert_ne!(
        put(format!("{url}/gone/text"), json!({"text": "milk"})).await,
        200
    );
    assert_eq!(put(url.clone(), note(0.5)).await, 200);
    let now: Value = reqwest::get(&url).await.unwrap().json().await.unwrap();
    assert_eq!(
        (&now["widgets"][0]["text"], &now["widgets"][0]["x"]),
        (&json!("milk"), &json!(0.5))
    );
    assert_eq!(now["monitors"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn a_button_switches_wallpaper_group() {
    let (address, _) = start("screens").await;
    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    next(&mut deck, "layout").await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/screens");
    let put = async |body: Value| http.put(&url).json(&body).send().await.unwrap().status();
    let read = async || -> Value { http.get(&url).send().await.unwrap().json().await.unwrap() };

    // A tap on pages that are no longer those presses nothing.
    say(
        &mut deck,
        json!({"t": "press", "page": "Home", "i": 8, "layout": 0}),
    )
    .await;
    let late = next(&mut deck, "error").await;
    assert!(late["text"].as_str().unwrap().contains("changed"));

    let tap = json!({"t": "press", "page": "Home", "i": 8, "layout": 1});
    say(&mut deck, tap.clone()).await;
    next(&mut deck, "error").await;

    let wrong = json!({"places": {"a": {"x": 0, "y": 0, "w": 0, "h": 300}}});
    assert_eq!(put(wrong).await, 400, "a screen of zero width");
    let wrong = json!({"panels": {"a": {"inches": 0}}});
    assert_eq!(put(wrong).await, 400, "zero inches");
    let set = json!({"id": "mare", "name": "Mare", "sources": {"a": "C:\\photos"}, "minutes": 5});
    assert_eq!(put(json!({"mouse": true, "sets": [set]})).await, 200);
    let now = read().await;
    assert_eq!(now["settings"]["mouse"], true);
    assert_eq!(now["settings"]["active"], Value::Null);
    say(&mut deck, tap).await;
    timeout(Duration::from_secs(5), async {
        while read().await["settings"]["active"] != "mare" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the group must change");

    // The Studio had started from earlier: it must not put the old group back without noticing.
    let save = async |revision: &Value, body: &Value| {
        let url = format!("{url}?revision={}", revision.as_str().unwrap());
        http.put(url).json(body).send().await.unwrap()
    };
    assert_eq!(save(&now["revision"], &now["settings"]).await.status(), 409);
    let now = read().await;
    let saved = save(&now["revision"], &json!({})).await;
    assert_eq!(saved.status(), 200);
    let saved: Value = saved.json().await.unwrap();
    assert_eq!(saved["revision"], read().await["revision"]);
}

#[tokio::test]
async fn the_studio_sees_only_the_photos_of_the_groups() {
    let (address, proof) = start("photos").await;
    let folder = proof.parent().unwrap().join("photos");
    std::fs::create_dir_all(&folder).unwrap();
    let photo = |name: &str| {
        let file = folder.join(name);
        image::RgbImage::new(2000, 1000).save(&file).unwrap();
        file
    };
    let (one, two) = (photo("1.png"), photo("2.png"));
    let outside = proof.parent().unwrap().join("fuori.png");
    std::fs::copy(&one, &outside).unwrap();
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/screens");
    let view = json!({"zoom": 2.0, "x": 0.25, "y": 0.5});
    let set = json!({"id": "s", "name": "S", "span": true, "sources": {"": folder},
        "views": {"": {one.to_str().unwrap(): view}}});
    let put = http.put(&url).json(&json!({"sets": [set]}));
    assert_eq!(put.send().await.unwrap().status(), 200);
    let now: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
    assert_eq!(
        now["settings"]["sets"][0]["views"][""][one.to_str().unwrap()],
        view
    );

    let ask = async |what: &str, query: &[(&str, &str)]| {
        let url = reqwest::Url::parse_with_params(&format!("{url}/{what}"), query).unwrap();
        http.get(url).send().await.unwrap()
    };
    let list: Vec<PathBuf> = ask("photos", &[("set", "s"), ("key", "")])
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(list, [one.clone(), two]);
    let good = ask("preview", &[("file", one.to_str().unwrap())]).await;
    assert_eq!(good.status(), 200);
    let good = image::load_from_memory(&good.bytes().await.unwrap()).unwrap();
    assert_eq!((good.width(), good.height()), (1600, 800));
    let bad = ask("preview", &[("file", outside.to_str().unwrap())]).await;
    assert_eq!(bad.status(), 400);
}

#[tokio::test]
async fn the_wallpaper_widget_follows_the_group_in_use() {
    let (address, _) = start("widget").await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/screens");
    let folder = std::env::temp_dir().join(format!("nexus-monti-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["1.png", "2.png"] {
        let photo = image::RgbImage::new(960, 540);
        photo.save(folder.join(name)).unwrap();
    }
    let sets_names = json!([{"id": "mare", "name": "Mare"}, {"id": "monti", "name": "Monti"}]);
    let sets = json!([{"id": "mare", "name": "Mare"},
        {"id": "monti", "name": "Monti", "same": true, "sources": {"": folder}}]);
    let put = http
        .put(&url)
        .json(&json!({"sets": sets, "active": "mare"}));
    assert_eq!(put.send().await.unwrap().status(), 200);

    let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
    say(&mut deck, json!({"t": "hello"})).await;
    let desktop = next(&mut deck, "desktop").await;
    assert_eq!(
        (&desktop["set"], &desktop["w"]),
        (&json!("Mare"), &json!(1852.0))
    );
    let middle = &desktop["screens"][1];
    assert_eq!(
        (&middle["x"], &middle["span"]),
        (&json!(527.0), &json!(false))
    );
    let image = middle["image"].as_str().unwrap();
    let image = http.get(format!("http://{address}/image/{image}"));
    assert_eq!(image.send().await.unwrap().status(), 200);

    // Holding it shows the groups and the photos of the one in use.
    say(&mut deck, json!({"t": "groups"})).await;
    let groups = next(&mut deck, "groups").await;
    assert_eq!(groups["sets"], sets_names);
    assert_eq!(
        (&groups["set"], &groups["photos"]),
        (&json!("mare"), &json!([]))
    );
    assert_eq!(groups["screens"].as_array().unwrap().len(), 3);

    // Looking at another group doesn't change anything; touching its photo does.
    say(&mut deck, json!({"t": "groups", "set": "monti"})).await;
    let groups = next(&mut deck, "groups").await;
    let photos = groups["photos"].as_array().unwrap();
    assert_eq!((photos.len(), &groups["now"]), (2, &Value::Null));
    assert_eq!(groups["screens"], json!([]));
    let small = http.get(format!(
        "http://{address}/image/{}",
        photos[1].as_str().unwrap()
    ));
    let small = small.send().await.unwrap().bytes().await.unwrap();
    assert_eq!(image::load_from_memory(&small).unwrap().width(), 480);
    // An id from this group doesn't work in another one.
    say(
        &mut deck,
        json!({"t": "photo", "set": "mare", "screen": 0, "id": photos[1]}),
    )
    .await;
    next(&mut deck, "error").await;
    say(
        &mut deck,
        json!({"t": "photo", "set": "monti", "screen": 0, "id": photos[1]}),
    )
    .await;
    let active = async || -> Value {
        let now: Value = http.get(&url).send().await.unwrap().json().await.unwrap();
        now["settings"]["active"].clone()
    };
    timeout(Duration::from_secs(5), async {
        while active().await != "monti" {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("the group must change");
}

/// To look at the deck in the browser with fake screens, without touching the real wallpaper.
#[tokio::test]
#[ignore = "stays on for a while"]
async fn to_look_at() {
    let (address, _) = start("guardare").await;
    println!("http://{address}/");
    tokio::time::sleep(Duration::from_secs(600)).await;
}

#[tokio::test]
async fn the_studio_sees_the_games_and_their_covers() {
    let (address, proof, apps, _) = start_with_apps("games").await;
    let cover = proof.with_file_name("cover.jpg");
    std::fs::write(&cover, b"a photo").unwrap();
    let game = |title: &str, cover| nexus_apps::Game {
        id: "1".into(),
        title: title.into(),
        cover,
        folder: Default::default(),
    };
    let library = [
        ("a.exe".to_owned(), game("With cover", Some(cover))),
        ("b.exe".to_owned(), game("Without", None)),
    ];
    apps.pretend(State {
        library: std::sync::Arc::new(library.into()),
        ..Default::default()
    });
    let get = async |path: &str| {
        reqwest::get(format!("http://{address}/api/games{path}"))
            .await
            .unwrap()
    };
    let list: Value = get("").await.json().await.unwrap();
    assert_eq!(
        list,
        json!([{"exe": "a.exe", "title": "With cover", "cover": true},
               {"exe": "b.exe", "title": "Without", "cover": false}])
    );
    let good = get("/cover?exe=a.exe").await;
    assert_eq!(good.bytes().await.unwrap(), "a photo");
    for other in ["b.exe", "c.exe"] {
        let status = get(&format!("/cover?exe={other}")).await.status();
        assert_eq!(status, 400, "{other}");
    }
}

#[tokio::test]
async fn an_ai_app_sees_and_does_only_what_the_user_lets_it() {
    let (address, _, _, _) = start_hosted("mcp", Host::default()).await;
    let http = reqwest::Client::new();
    let ask = async |method: &str, params: Value| -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 7, "method": method, "params": params });
        let sent = http.post(format!("http://{address}/mcp")).json(&body);
        let answer: Value = sent.send().await.unwrap().json().await.unwrap();
        assert_eq!(answer["id"], 7);
        answer
    };
    let call = async |name: &str, with: Value| -> (bool, String) {
        let said = ask("tools/call", json!({ "name": name, "arguments": with })).await;
        let said = &said["result"];
        let text = said["content"][0]["text"].as_str().unwrap().to_owned();
        (said["isError"] == false, text)
    };
    let allow = async |on: bool, acts: bool| {
        let sent = http.put(format!("http://{address}/api/ai"));
        let sent = sent.json(&json!({ "on": on, "acts": acts })).send().await;
        assert!(sent.unwrap().status().is_success());
    };

    let hello = ask("initialize", json!({ "protocolVersion": "2025-06-18" })).await;
    assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
    // Newer apps try this first, and then the older way.
    assert_eq!(
        ask("server/discover", json!({})).await["error"]["code"],
        -32601
    );
    assert_eq!(
        ask("tools/call", json!({ "name": "shell" })).await["error"]["code"],
        -32602
    );
    let note = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
    let sent = http
        .post(format!("http://{address}/mcp"))
        .json(&note)
        .send();
    assert_eq!(sent.await.unwrap().status(), 202);

    // Off until the user says so.
    assert!(!call("pc_status", json!({})).await.0);
    allow(true, false).await;
    let (good, text) = call("pc_status", json!({})).await;
    assert!(good && text.contains("Vignette"), "{text}");
    assert!(!call("music", json!({ "do": "next" })).await.0);
    let (good, text) = call("list_deck", json!({})).await;
    assert!(good && text.contains("Prova"));
    assert!(!text.contains("echo ok"), "the commands stay here");

    allow(true, true).await;
    let level = json!({ "id": "music", "level": 30 });
    assert!(call("set_volume", level).await.0);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let (_, text) = call("list_volumes", json!({})).await;
    let volumes: Value = serde_json::from_str(&text).unwrap();
    let music = volumes["volumes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == "music");
    assert_eq!(music.unwrap()["level"], 30);
    for (name, wrong) in [
        ("set_volume", json!({ "id": "ha:light.sala", "level": 3 })),
        ("set_volume", json!({ "id": "music", "level": 300 })),
        ("set_volume", json!({ "id": "music" })),
        (
            "open_app",
            json!({ "name": "C:\\Windows\\System32\\cmd.exe" }),
        ),
        ("place_window", json!({ "id": 1, "place": "left" })),
        ("set_brightness", json!({ "screen": "none", "level": 3 })),
        ("music", json!({ "do": "delete" })),
    ] {
        assert!(!call(name, wrong.clone()).await.0, "{name} {wrong}");
    }

    // A page open in the browser stays out.
    let sent = http.post(format!("http://{address}/mcp")).json(&note);
    let sent = sent.header("origin", "https://sito.example").send().await;
    assert_eq!(sent.unwrap().status(), 403);
}

#[tokio::test]
async fn an_ai_app_changes_things_only_after_a_yes() {
    use std::sync::Mutex;
    let asked: Arc<Mutex<Vec<nexus_server::Question>>> = Arc::default();
    let (yes, seen) = (Arc::new(Mutex::new(Some(false))), asked.clone());
    let answer = yes.clone();
    let host = Host {
        ask: Box::new(move |question| {
            seen.lock().unwrap().push(question);
            Box::pin(std::future::ready(*answer.lock().unwrap()))
        }),
        ..Host::default()
    };
    let (address, _, _, links, app) = start_app("mcp-edits", host, Audio::fake()).await;
    let http = reqwest::Client::new();
    let api = async |method: reqwest::Method, path: &str, body: Value| -> (bool, Value) {
        let sent = http.request(method, format!("http://{address}/api/{path}"));
        let answer = sent.json(&body).send().await.unwrap();
        (answer.status().is_success(), answer.json().await.unwrap())
    };
    let call = async |name: &str, with: Value| -> (bool, String) {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": with } });
        let sent = http.post(format!("http://{address}/mcp"));
        let sent = sent.header("x-nexus-app", "claude-code").json(&body);
        let said: Value = sent.send().await.unwrap().json().await.unwrap();
        let said = &said["result"];
        let text = said["content"][0]["text"].as_str().unwrap().to_owned();
        (said["isError"] == false, text)
    };
    let put = reqwest::Method::PUT;
    let post = reqwest::Method::POST;
    let start = app.desk.raw_config().unwrap().0;
    let page = json!({ "page": "Lavoro", "new": true, "rows": 2, "columns": 3, "add": [
        { "what": "app", "target": "notepad" },
        { "what": "website", "target": "https://example.org/a?b=c", "name": "Sito" },
        { "what": "page", "target": "Home", "x": 2, "y": 1 },
        { "what": "volume", "target": "music" }
    ] });

    // Looking and acting aren't enough.
    api(put.clone(), "ai", json!({ "on": true, "acts": true })).await;
    assert!(!call("edit_deck_page", page.clone()).await.0);
    assert!(asked.lock().unwrap().is_empty());
    api(put.clone(), "ai", json!({ "on": true, "edits": true })).await;

    // No, and nobody there.
    for reply in [Some(false), None] {
        *yes.lock().unwrap() = reply;
        assert!(!call("edit_deck_page", page.clone()).await.0);
        assert_eq!(app.desk.raw_config().unwrap().0, start);
    }
    let shown = asked.lock().unwrap()[0].clone();
    assert!(shown.title.contains("Claude") && shown.title.contains("Lavoro"));
    assert_eq!(shown.lines.len(), 5);
    assert!(shown.lines[2].contains("https://example.org/a?b=c"));

    *yes.lock().unwrap() = Some(true);
    let (good, text) = call("edit_deck_page", page.clone()).await;
    assert!(good, "{text}");
    let now = app.desk.raw_config().unwrap().0;
    let made = now["pages"]["Lavoro"]["buttons"].as_array().unwrap();
    let spots: Vec<_> = made
        .iter()
        .map(|b| (b["x"].clone(), b["y"].clone(), b["w"].clone()))
        .collect();
    let spot = |x: u32, y: u32, w: u32| (json!(x), json!(y), json!(w));
    assert_eq!(
        spots,
        [spot(0, 0, 1), spot(1, 0, 1), spot(2, 1, 1), spot(0, 1, 2)]
    );
    assert_eq!(made[1]["actionType"], "url");

    // What can't be done never reaches the user.
    let count = asked.lock().unwrap().len();
    for wrong in [
        json!({ "page": "Lavoro", "add": [{ "what": "cmd", "target": "del" }] }),
        json!({ "page": "Lavoro", "add": [{ "what": "website", "target": "file:///c:/a.exe" }] }),
        json!({ "page": "Lavoro", "add": [{ "what": "page", "target": "Home", "actionType": "cmd" }] }),
        json!({ "page": "Lavoro", "change": [{ "id": 0, "x": 1 }] }),
        json!({ "page": "Lavoro", "change": [{ "id": 0, "icon": "https://a.it/x.png" }] }),
        json!({ "page": "Lavoro", "columns": 1 }),
        json!({ "page": "Lavoro", "remove": [9] }),
        json!({ "page": "Boh", "delete": true }),
        json!({ "page": "Lavoro" }),
    ] {
        assert!(!call("edit_deck_page", wrong.clone()).await.0, "{wrong}");
    }
    assert_eq!(asked.lock().unwrap().len(), count);

    // Swapped and renamed, then undone from the Studio, one after the other.
    let swap = json!({ "page": "Lavoro", "remove": [2], "change": [{ "id": 0, "x": 1, "name": "Blocco" }, { "id": 1, "x": 0 }] });
    assert!(call("edit_deck_page", swap).await.0);
    let (_, changes) = api(reqwest::Method::GET, "ai/changes", json!({})).await;
    assert_eq!(changes.as_array().unwrap().len(), 2);
    let undo = |id: u32| format!("ai/changes/{id}/undo");
    assert!(
        !api(post.clone(), &undo(1), json!({})).await.0,
        "the page changed after that"
    );
    assert!(api(post.clone(), &undo(2), json!({})).await.0);
    assert_eq!(app.desk.raw_config().unwrap().0, now);
    assert!(api(post.clone(), &undo(1), json!({})).await.0);
    assert_eq!(app.desk.raw_config().unwrap().0, start);
    assert!(!api(post.clone(), &undo(1), json!({})).await.0, "only once");

    // The widgets, with what the notes say.
    let widgets = || app.desk.settings().borrow().widgets.clone();
    let had = widgets();
    let add = json!({ "add": [{ "kind": "note", "text": "Latte" }, { "kind": "clock", "look": { "style": "day" } }] });
    let (good, text) = call("edit_widgets", add).await;
    assert!(good, "{text}");
    let made = widgets();
    assert_eq!(made.len(), had.len() + 2);
    let note = made.iter().find(|w| w.text == "Latte").unwrap().id.clone();
    let edit = json!({ "change": [{ "id": note, "text": "Pane", "x": 0.1, "look": { "color": "#112233" } }] });
    assert!(call("edit_widgets", edit).await.0);
    let shown = asked.lock().unwrap().last().unwrap().clone();
    assert!(shown.lines.iter().any(|l| l.contains("Pane")));
    assert_eq!(
        widgets().iter().find(|w| w.id == note).unwrap().text,
        "Pane"
    );
    for wrong in [
        json!({ "add": [{ "kind": "page" }] }),
        json!({ "change": [{ "id": "boh" }] }),
        json!({ "change": [{ "id": note, "x": 4 }] }),
        json!({ "change": [{ "id": note, "look": { "script": "x" } }] }),
    ] {
        assert!(!call("edit_widgets", wrong.clone()).await.0, "{wrong}");
    }
    let (_, changes) = api(reqwest::Method::GET, "ai/changes", json!({})).await;
    let last = changes[0]["id"].as_u64().unwrap() as u32;
    assert!(api(post.clone(), &undo(last), json!({})).await.0);
    assert_eq!(widgets(), made);
    assert!(api(post.clone(), &undo(last - 1), json!({})).await.0);
    assert_eq!(widgets(), had);

    // The home: what is on the pages, without what opens the house.
    links.pretend(home_with(&[
        ("light.sala", "off"),
        ("lock.porta", "locked"),
    ]));
    let count = asked.lock().unwrap().len();
    for wrong in [
        json!({ "id": "lock.porta", "do": "off" }),
        json!({ "id": "light.altra", "do": "on" }),
        json!({ "id": "light.sala", "do": "open" }),
    ] {
        assert!(!call("home_control", wrong.clone()).await.0, "{wrong}");
    }
    assert_eq!(asked.lock().unwrap().len(), count);
    // Here Home Assistant isn't real: it gets there after the yes, and stops.
    let (_, text) = call("home_control", json!({ "id": "light.sala", "do": "on" })).await;
    assert_eq!(
        (text.as_str(), asked.lock().unwrap().len()),
        ("prova", count + 1)
    );
}

fn home_with(all: &[(&str, &str)]) -> nexus_links::State {
    let one = |(id, state): &(&str, &str)| {
        let entity = nexus_links::Entity::read(id, state, &serde_json::Map::new());
        ((*id).to_owned(), entity)
    };
    nexus_links::State {
        entities: all.iter().map(one).collect(),
        ..Default::default()
    }
}

#[tokio::test]
async fn a_question_says_how_it_ended() {
    let (address, _, _, _, app) = start_app("ask", Host::default(), Audio::fake()).await;
    let http = reqwest::Client::new();
    let url = format!("http://{address}/api/ask");
    let wrong = http.put(&url).json(&json!({ "favorite": "boh" })).send();
    assert!(!wrong.await.unwrap().status().is_success());
    let good = http.put(&url).json(&json!({ "favorite": "ollama" })).send();
    assert!(good.await.unwrap().status().is_success());
    let chosen = app.desk.settings().borrow().ask.favorite.clone();
    assert_eq!(chosen.as_deref(), Some("ollama"));
    // Nothing is asked for real: there is no question.
    let asked = json!({ "who": "ollama", "turns": [{ "mine": false, "text": "x" }] });
    let answer = http.post(&url).json(&asked).send().await.unwrap();
    let text = answer.text().await.unwrap();
    let last: Value = serde_json::from_str(text.trim()).unwrap();
    assert!(last["error"].is_string(), "{text}");
}

/// Only with its key on the pages, and to the favorite.
#[tokio::test]
async fn the_deck_asks_an_ai() {
    let (address, proof, _, _, app) = start_app("voce", Host::default(), Audio::fake()).await;
    let ask = |n: u32| json!({ "t": "ask", "n": n, "text": " Che ore sono? ", "fresh": true });
    let enter = async || {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({ "t": "hello" })).await;
        next(&mut deck, "layout").await;
        deck
    };
    let mut deck = enter().await;
    say(&mut deck, ask(1)).await;
    let answer = timeout(Duration::from_millis(500), next(&mut deck, "answer")).await;
    assert!(answer.is_err(), "asked without its key");

    let path = proof.with_file_name("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["pages"]["Partita"]["buttons"] =
        json!([{ "name": "IA", "elementType": "ask", "widgetData": "it-IT" }]);
    std::fs::write(&path, config.to_string()).unwrap();
    let mut deck = enter().await;
    say(&mut deck, ask(2)).await;
    let answer = next(&mut deck, "answer").await;
    assert_eq!(answer["n"], 2);
    // Nobody was chosen: nothing leaves the PC.
    assert!(app.desk.settings().borrow().ask.favorite.is_none());
    assert!(answer["error"].is_string(), "{answer}");
}

/// Only with its key on the pages, in order, and never a key such as Enter.
#[tokio::test]
async fn the_deck_dictates() {
    let written: Arc<Mutex<Vec<String>>> = Arc::default();
    let to = written.clone();
    let host = Host {
        write: Box::new(move |text| {
            to.lock().unwrap().push(text.to_owned());
            Ok(())
        }),
        ..Host::default()
    };
    let (address, proof, ..) = start_app("detta", host, Audio::fake()).await;
    let enter = async || {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({ "t": "hello" })).await;
        next(&mut deck, "layout").await;
        deck
    };
    let mut deck = enter().await;
    say(&mut deck, json!({ "t": "write", "text": "no" })).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(written.lock().unwrap().is_empty(), "wrote without its key");

    let path = proof.with_file_name("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["pages"]["Partita"]["buttons"] = json!([{ "name": "Detta", "elementType": "dictate" }]);
    std::fs::write(&path, config.to_string()).unwrap();
    let mut deck = enter().await;
    for text in [" Ciao,\ncome\tstai? ", " \r\n ", "Bene."] {
        say(&mut deck, json!({ "t": "write", "text": text })).await;
    }
    for _ in 0..40 {
        if written.lock().unwrap().len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(*written.lock().unwrap(), ["Ciao, come stai? ", "Bene. "]);
}

/// The PC's microphone opens only with its key, and closes when the finger lifts.
#[tokio::test]
async fn the_deck_dictates_to_the_pc() {
    struct Mic(Arc<Mutex<Vec<String>>>, Arc<Mutex<Option<Tell>>>);
    impl Drop for Mic {
        fn drop(&mut self) {
            self.0.lock().unwrap().push("closed".into());
            let tell = self.1.lock().unwrap().take().unwrap();
            tell(Heard::Done);
        }
    }
    let seen: Arc<Mutex<Vec<String>>> = Arc::default();
    let open = seen.clone();
    let host = Host {
        hear: Box::new(move |tongue, tell| {
            open.lock().unwrap().push(format!("open {tongue}"));
            tell(Heard::Ready);
            Box::new(Mic(open.clone(), Arc::new(Mutex::new(Some(tell)))))
        }),
        ..Host::default()
    };
    let (address, proof, ..) = start_app("ascolta", host, Audio::fake()).await;
    let path = proof.with_file_name("config.json");
    let enter = async |from: &str| {
        let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        config["pages"]["Partita"]["buttons"] =
            json!([{ "name": "Detta", "elementType": "dictate", "dictateFrom": from }]);
        std::fs::write(&path, config.to_string()).unwrap();
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({ "t": "hello" })).await;
        next(&mut deck, "layout").await;
        deck
    };
    let press = json!({ "t": "hear", "n": 7, "tongue": "it-IT" });
    let mut deck = enter("phone").await;
    say(&mut deck, press.clone()).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(seen.lock().unwrap().is_empty(), "listened without its key");

    let mut deck = enter("").await;
    say(&mut deck, press).await;
    assert_eq!(next(&mut deck, "heard").await["ready"], true);
    say(&mut deck, json!({ "t": "lift" })).await;
    let end = next(&mut deck, "heard").await;
    assert_eq!((&end["n"], &end["done"]), (&json!(7), &json!(true)));
    assert_eq!(*seen.lock().unwrap(), ["open it-IT", "closed"]);
}

/// What a phone gives arrives whole, with its name, and only if it's one of ours.
#[tokio::test]
async fn phone_and_pc_share() {
    let folder = std::env::temp_dir().join(format!("nexus-ponte-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let seen: Arc<Mutex<Vec<Arrived>>> = Arc::default();
    let (to, at) = (seen.clone(), folder.clone());
    let host = Host {
        received: Box::new(move || Some(at.clone())),
        arrived: Box::new(move |what| {
            to.lock().unwrap().push(what);
            Ok(())
        }),
        ..Host::default()
    };
    let (address, _, _, _, app) = start_app("ponte", host, Audio::fake()).await;
    let web = reqwest::Client::new();
    let me = "a".repeat(32);
    let begin = async || {
        let ask = web.post(format!("http://{address}/give"));
        let answer = ask.json(&json!({ "device": me })).send().await.unwrap();
        answer.json::<Value>().await.unwrap()
    };
    assert_eq!(begin().await["error"], "stranger");
    app.known.approve(&me, "Mio").unwrap();
    assert_eq!(begin().await["error"], "off");
    app.desk.set_share(true).unwrap();

    let sign = |text: String| app.known.sign(&me, &text).unwrap();
    let give = async |nonce: &str, query: &[(&str, &str)], body: &str| {
        let to = reqwest::Url::parse_with_params(&format!("http://{address}/give/{nonce}"), query);
        let sent = web.post(to.unwrap()).body(body.to_owned()).send().await;
        sent.unwrap().status().as_u16()
    };
    for text in ["https://example.com/a", " two\nlines "] {
        let nonce = begin().await["nonce"].as_str().unwrap().to_owned();
        let mac = sign(format!("give:{nonce}:text:{text}"));
        let query = [("kind", "text"), ("mac", mac.as_str())];
        assert_eq!(give(&nonce, &query, text).await, 200);
        assert_eq!(give(&nonce, &query, text).await, 403, "used twice");
    }
    let nonce = begin().await["nonce"].as_str().unwrap().to_owned();
    let mac = sign(format!("give:{nonce}:text:one"));
    let changed = [("kind", "text"), ("mac", mac.as_str())];
    assert_eq!(
        give(&nonce, &changed, "two").await,
        403,
        "changed on the way"
    );
    for (body, answer) in [("ciao", 200), ("ciao", 200), ("ci", 400), ("ciao!", 400)] {
        let nonce = begin().await["nonce"].as_str().unwrap().to_owned();
        let mac = sign(format!("give:{nonce}:file:4:../foto è.jpg"));
        let query = [
            ("kind", "file"),
            ("name", "../foto è.jpg"),
            ("size", "4"),
            ("mac", &mac),
        ];
        assert_eq!(give(&nonce, &query, body).await, answer);
    }
    let files = [folder.join("foto è.jpg"), folder.join("foto è (2).jpg")];
    assert_eq!(
        *seen.lock().unwrap(),
        [
            Arrived::Link("https://example.com/a".into()),
            Arrived::Text("two\nlines".into()),
            Arrived::File(files[0].clone()),
            Arrived::File(files[1].clone()),
        ]
    );
    assert_eq!(std::fs::read_to_string(&files[1]).unwrap(), "ciao");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 2, "leftovers");

    // The other way round. It isn't connected: it waits.
    let send = web.post(format!("http://{address}/api/phone/send"));
    let what = json!({ "text": "https://example.com/b", "files": [files[0]] });
    let said = send.json(&what).send().await.unwrap().text().await.unwrap();
    assert!(said.contains("Mio"), "{said}");
    std::fs::remove_dir_all(&folder).unwrap();
}

/// A phone that comes in gets what was waiting, once, and takes the file.
#[tokio::test]
async fn the_phone_takes_what_is_for_it() {
    let host = Host {
        trust_local: false,
        ..Host::default()
    };
    let (address, proof, _, _, app) = start_app("pacchi", host, Audio::fake()).await;
    let me = "b".repeat(32);
    let key = app.known.approve(&me, "Mio").unwrap();
    assert!(!key.is_empty());
    app.desk.set_share(true).unwrap();
    let file = proof.with_file_name("a b.txt");
    std::fs::write(&file, "x".repeat(200_000)).unwrap();
    let web = reqwest::Client::new();
    let send = web.post(format!("http://{address}/api/phone/send"));
    let sent = send
        .json(&json!({ "text": "ciao", "files": [file] }))
        .send();
    assert_eq!(sent.await.unwrap().status(), 200);
    let enter = async || {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(
            &mut deck,
            json!({ "t": "hello", "device": me, "app": true, "takes": true }),
        )
        .await;
        let nonce = next(&mut deck, "prove").await["nonce"]
            .as_str()
            .unwrap()
            .to_owned();
        let mac = app.known.sign(&me, &format!("enter:{nonce}"));
        say(&mut deck, json!({ "t": "proof", "mac": mac })).await;
        deck
    };
    let mut deck = enter().await;
    let text = next(&mut deck, "parcel").await;
    assert_eq!(text["what"], json!({ "kind": "text", "text": "ciao" }));
    let what = next(&mut deck, "parcel").await;
    assert_eq!(
        what["what"],
        json!({ "kind": "file", "name": "a b.txt", "size": 200_000 })
    );
    say(&mut deck, json!({ "t": "got", "id": text["id"] })).await;
    say(&mut deck, json!({ "t": "got", "id": what["id"] })).await;
    let take = async |id: &str| {
        let got = reqwest::get(format!("http://{address}/parcel/{id}")).await;
        got.unwrap()
    };
    let got = take(what["id"].as_str().unwrap()).await;
    assert_eq!(got.headers()["content-length"], "200000");
    assert_eq!(got.text().await.unwrap().len(), 200_000);
    assert_eq!(take(text["id"].as_str().unwrap()).await.status(), 404);
    app.known.forget(None).unwrap();
    assert_eq!(take(what["id"].as_str().unwrap()).await.status(), 404);
}

/// The mouse moves only with the touchpad on the pages, and no button stays down.
#[tokio::test]
async fn the_deck_is_a_touchpad() {
    let moved: Arc<Mutex<Vec<Hand>>> = Arc::default();
    let to = moved.clone();
    let host = Host {
        hand: Box::new(move |hand| {
            to.lock().unwrap().push(hand.clone());
            Ok(())
        }),
        ..Host::default()
    };
    let (address, proof, ..) = start_app("touchpad", host, Audio::fake()).await;
    let enter = async || {
        let (mut deck, _) = connect_async(format!("ws://{address}/ws")).await.unwrap();
        say(&mut deck, json!({ "t": "hello" })).await;
        next(&mut deck, "layout").await;
        deck
    };
    let mut deck = enter().await;
    say(&mut deck, json!({ "t": "click", "side": "left" })).await;
    say(&mut deck, json!({ "t": "keys", "keys": "enter" })).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(moved.lock().unwrap().is_empty(), "moved without its key");

    let path = proof.with_file_name("config.json");
    let mut config: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    config["pages"]["Partita"]["buttons"] = json!([{ "name": "T", "elementType": "touchpad" }]);
    std::fs::write(&path, config.to_string()).unwrap();
    let mut deck = enter().await;
    for message in [
        json!({ "t": "click", "side": "right" }),
        json!({ "t": "letters", "text": "a\u{7}\nb" }),
        json!({ "t": "keys", "keys": "ctrl+c" }),
        json!({ "t": "roll", "x": 0, "y": 999999 }),
        json!({ "t": "click", "side": "left", "down": true }),
    ] {
        say(&mut deck, message).await;
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(deck);
    let all = [
        Hand::Button(Side::Right, true),
        Hand::Button(Side::Right, false),
        Hand::Type("a\nb".into()),
        Hand::Keys("ctrl+c".into()),
        Hand::Roll(0, 5000),
        Hand::Button(Side::Left, true),
        Hand::Button(Side::Left, false),
    ];
    for _ in 0..60 {
        if moved.lock().unwrap().len() >= all.len() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(*moved.lock().unwrap(), all);
}
