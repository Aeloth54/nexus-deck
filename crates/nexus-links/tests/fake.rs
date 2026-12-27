//! The links talk to fake servers on the same PC: nothing goes out to the network.
#![allow(clippy::unwrap_used)]

use axum::extract::{Path, Query, State as AxumState, WebSocketUpgrade, ws};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Json, Router};
use nexus_links::{
    Eyes, Kind, Link, Links, Mind, Needs, Phase, Piece, Secret, Service, Services, State, Turn,
};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::time::timeout;

type Calls = Arc<Mutex<Vec<(String, Value)>>>;

async fn serve(router: Router) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move { axum::serve(listener, router).await });
    address
}

fn links(name: &str, services: Services) -> Links {
    let file = std::env::temp_dir().join(format!("nexus-links-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&file);
    Links::start(file, services)
}

async fn until(links: &Links, ok: impl Fn(&State) -> bool) -> State {
    let mut state = links.subscribe();
    let found = timeout(Duration::from_secs(8), state.wait_for(|s| ok(s))).await;
    found.expect("state never reached").unwrap().clone()
}

async fn called(calls: &Calls, ok: impl Fn(&(String, Value)) -> bool) {
    timeout(Duration::from_secs(5), async {
        while !calls.lock().unwrap().iter().any(&ok) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("call never arrived: {:?}", calls.lock().unwrap()));
}

fn authorized(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .is_some_and(|a| a == "Bearer buono")
}

async fn home_socket(mut socket: ws::WebSocket) {
    let say = |v: Value| ws::Message::Text(v.to_string().into());
    socket
        .send(say(json!({"type": "auth_required"})))
        .await
        .unwrap();
    while let Some(Ok(message)) = socket.recv().await {
        // Pings come through here too, and they close nothing.
        let ws::Message::Text(text) = message else {
            continue;
        };
        let v: Value = serde_json::from_str(&text).unwrap();
        let answers = match v["type"].as_str().unwrap() {
            "auth" if v["access_token"] == "buono" => vec![json!({"type": "auth_ok"})],
            "auth" => vec![json!({"type": "auth_invalid"})],
            "subscribe_entities" => {
                assert_eq!(
                    v["entity_ids"],
                    json!(["cover.t", "light.sala"]),
                    "only the used entities are followed"
                );
                vec![
                    json!({"type": "result", "success": true}),
                    json!({"type": "event", "event": {"a": {"light.sala": {"s": "off", "a": {"friendly_name": "Sala", "supported_color_modes": ["brightness"]}},
                        "cover.t": {"s": "opening", "a": {"supported_features": 15, "current_position": 30}}}}}),
                    json!({"type": "event", "event": {"c": {"light.sala": {"+": {"s": "on", "a": {"brightness": 255}}}}}}),
                ]
            }
            "lovelace/dashboards/list" => vec![
                json!({"id": v["id"], "type": "result", "success": true, "result": [{"url_path": "casa", "title": "Casa"}]}),
            ],
            // The default one is generated automatically: there is nothing to read.
            "lovelace/config" if v["url_path"].is_null() => {
                vec![json!({"id": v["id"], "type": "result", "success": false})]
            }
            "lovelace/config" => vec![json!({"id": v["id"], "type": "result", "success": true,
                "result": {"views": [{"cards": [{"type": "tile", "entity": "light.sala"}]}]}})],
            "camera/webrtc/offer" => {
                assert_eq!(v["offer"], "proposta");
                vec![
                    json!({"id": 1, "type": "result", "success": true}),
                    json!({"id": 1, "type": "event", "event": {"type": "answer", "answer": "risposta"}}),
                ]
            }
            _ => vec![],
        };
        for a in answers {
            socket.send(say(a)).await.unwrap();
        }
    }
}

#[tokio::test]
async fn home_assistant() {
    let calls = Calls::default();
    let service = |AxumState(calls): AxumState<Calls>,
                   Path(name): Path<(String, String)>,
                   headers: HeaderMap,
                   Json(body): Json<Value>| async move {
        if !authorized(&headers) {
            return StatusCode::UNAUTHORIZED;
        }
        calls
            .lock()
            .unwrap()
            .push((format!("{}.{}", name.0, name.1), body));
        StatusCode::OK
    };
    let states = async || {
        Json(json!([
        {"entity_id": "sensor.t", "state": "20", "attributes": {"friendly_name": "Temperatura"}},
        {"entity_id": "light.sala", "state": "on", "attributes": {"friendly_name": "Sala"}}]))
    };
    let router = Router::new()
        .route(
            "/api/websocket",
            any(async |up: WebSocketUpgrade| up.on_upgrade(home_socket)),
        )
        .route("/api/services/{domain}/{name}", post(service))
        .route("/api/states", get(states))
        .route(
            "/api/config",
            get(async |headers: HeaderMap| match authorized(&headers) {
                true => Ok(Json(json!({}))),
                false => Err(StatusCode::UNAUTHORIZED),
            }),
        )
        .route(
            "/api/states/light.sala",
            get(async || Json(json!({"state": "on", "attributes": {}}))),
        )
        .route("/api/camera_proxy/camera.c", get(async || "foto"))
        .route(
            "/api/services",
            get(async || {
                Json(json!([{"domain": "light", "services": {
                "turn_on": {"target": {"entity": [{"domain": ["light"]}]}, "fields": {}}}}]))
            }),
        )
        .route(
            "/api/template",
            post(async || r#"[["light.sala", "Salotto"]]"#),
        )
        .with_state(calls.clone());
    let address = serve(router).await;

    let links = links("casa", Services::default());
    links.configure(Needs {
        entities: ["light.sala".to_owned(), "cover.t".to_owned()].into(),
        ..Needs::default()
    });
    assert!(
        links.home_press("light.sala", None, None).await.is_err(),
        "not connected yet"
    );
    links.set(Secret::HomeUrl, &address).unwrap();
    links.set(Secret::HomeToken, "cattivo").unwrap();
    let refused = links.test(Service::Home).await.unwrap_err();
    assert!(refused.0.contains("token"), "{refused}");
    let state = until(&links, |s| matches!(s.home, Link::Failed(_))).await;
    assert!(matches!(state.home, Link::Failed(e) if e.contains("token")));

    links.set(Secret::HomeToken, "buono").unwrap();
    links.test(Service::Home).await.unwrap();
    let state = until(&links, |s| {
        s.entities
            .get("light.sala")
            .is_some_and(|e| e.level == Some(100))
    })
    .await;
    assert_eq!(
        (state.home, state.entities["light.sala"].name.as_str()),
        (Link::Connected, "Sala")
    );

    links.home_press("light.sala", None, None).await.unwrap();
    called(&calls, |(n, b)| {
        n == "homeassistant.toggle" && b["entity_id"] == "light.sala"
    })
    .await;
    links
        .home_press(
            "light.sala",
            Some("light.turn_on"),
            Some(json!({"color_name": "red"})),
        )
        .await
        .unwrap();
    called(&calls, |(n, b)| {
        n == "light.turn_on" && b["color_name"] == "red"
    })
    .await;
    for level in 1..=60 {
        links.home_level("light.sala", level);
    }
    called(&calls, |(n, b)| {
        n == "light.turn_on" && b["brightness_pct"] == 60
    })
    .await;
    let levels = calls
        .lock()
        .unwrap()
        .iter()
        .filter(|(_, b)| b["brightness_pct"].is_u64())
        .count();
    assert!(
        levels <= 2,
        "intermediate values are skipped, {levels} arrived"
    );
    // It's opening: another tap stops it.
    links.home_press("cover.t", None, None).await.unwrap();
    called(&calls, |(n, b)| {
        n == "cover.stop_cover" && b["entity_id"] == "cover.t"
    })
    .await;
    links
        .home_control("cover.t", "position", &json!(50))
        .await
        .unwrap();
    called(&calls, |(n, b)| {
        n == "cover.set_cover_position" && *b == json!({"entity_id": "cover.t", "position": 50})
    })
    .await;
    assert!(
        links
            .home_control("lock.altra", "move", &json!("unlock"))
            .await
            .is_err()
    );
    // A script called by name receives only its own values.
    links
        .home_press(
            "script.apri",
            Some("script.apri"),
            Some(json!({"app": "Netflix"})),
        )
        .await
        .unwrap();
    called(&calls, |(n, b)| {
        n == "script.apri" && *b == json!({"app": "Netflix"})
    })
    .await;
    assert_eq!(links.home_photo("camera.c").await.unwrap(), b"foto");
    let mut video = links.home_video("camera.c", "proposta").await.unwrap();
    assert_eq!(video.recv().await.unwrap()["answer"], "risposta");
    let boards = links.home_boards().await.unwrap();
    assert_eq!((boards.len(), boards[0].title.as_str()), (1, "Casa"));
    assert_eq!(
        boards[0].groups[0].pieces[0].button["actionValue"],
        "light.sala"
    );

    let list = links.home_entities().await.unwrap();
    assert_eq!(
        (list[0].entity.id.as_str(), list[0].area.as_str()),
        ("light.sala", "Salotto")
    );
    assert_eq!(list[1].area, "", "no room");
    let commands = links.home_commands("light.sala").await.unwrap();
    assert_eq!(commands[0].service, "light.turn_on");
    assert!(links.home_commands("light.a/../b").await.is_err());

    // Another address never gets the earlier token.
    links.set(Secret::HomeUrl, "http://127.0.0.1:9").unwrap();
    assert!(!links.has(Secret::HomeToken));
    until(&links, |s| s.home == Link::Off && s.entities.is_empty()).await;
}

async fn obs_socket(mut socket: ws::WebSocket) {
    let say = |op: u64, d: Value| ws::Message::Text(json!({"op": op, "d": d}).to_string().into());
    let auth = json!({"salt": "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=", "challenge": "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY="});
    socket
        .send(say(0, json!({"rpcVersion": 1, "authentication": auth})))
        .await
        .unwrap();
    while let Some(Ok(ws::Message::Text(text))) = socket.recv().await {
        let v: Value = serde_json::from_str(&text).unwrap();
        let d = &v["d"];
        if v["op"] == 1 {
            // Test value from the obs-websocket documentation, password "supersecretpassword".
            assert_eq!(
                d["authentication"],
                "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4="
            );
            socket
                .send(say(2, json!({"negotiatedRpcVersion": 1})))
                .await
                .unwrap();
            continue;
        }
        let kind = d["requestType"].as_str().unwrap();
        let data = match kind {
            "GetCurrentProgramScene" => json!({"currentProgramSceneName": "Gioco"}),
            "GetInputMute" => json!({"inputMuted": true}),
            _ => json!({"outputActive": false}),
        };
        let good = d["requestData"]["sceneName"] != "Manca";
        socket.send(say(7, json!({"requestId": d["requestId"], "requestStatus": {"result": good}, "responseData": data}))).await.unwrap();
        if kind == "ToggleRecord" {
            let event = json!({"eventType": "RecordStateChanged", "eventData": {"outputActive": true, "outputState": "OBS_WEBSOCKET_OUTPUT_STARTED"}});
            socket.send(say(5, event)).await.unwrap();
        }
    }
}

#[tokio::test]
async fn obs() {
    let router = Router::new().route(
        "/",
        any(async |up: WebSocketUpgrade| up.on_upgrade(obs_socket)),
    );
    let address = serve(router).await;
    let links = links("obs", Services::default());
    links.configure(Needs {
        obs_inputs: ["Mic".to_owned()].into(),
        ..Needs::default()
    });
    assert!(
        links.obs("ToggleRecord").await.is_err(),
        "not connected yet"
    );
    links
        .set(Secret::ObsPassword, "supersecretpassword")
        .unwrap();
    let closed = "127.0.0.1:9".to_owned();
    links.save(&[(Secret::ObsHost, closed)].into()).unwrap();
    assert!(links.test(Service::Obs).await.is_err(), "OBS chiuso");
    links.set(Secret::ObsHost, &address).unwrap();
    links.test(Service::Obs).await.unwrap();
    let state = until(&links, |s| {
        s.obs_state.scene == "Gioco" && !s.obs_state.muted.is_empty()
    })
    .await;
    assert!(
        state.obs_state.on("SetCurrentProgramScene:Gioco")
            && state.obs_state.on("ToggleInputMute:Mic")
    );
    // A button added with OBS already connected.
    links.configure(Needs {
        obs_inputs: ["Mic".to_owned(), "Musica".to_owned()].into(),
        ..Needs::default()
    });
    until(&links, |s| s.obs_state.on("ToggleInputMute:Musica")).await;
    links.obs("ToggleRecord").await.unwrap();
    assert!(
        until(&links, |s| s.obs_state.recording)
            .await
            .obs_state
            .on("ToggleRecord")
    );
    assert!(links.obs("SetCurrentProgramScene:Manca").await.is_err());
    assert!(links.obs("Inventato").await.is_err());
}

const TRACK: &str = "spotify:track:0000000000000000000001";
const ALBUM: &str = "spotify:album:0000000000000000000002";
const LIST: &str = "spotify:playlist:0000000000000000000003";

async fn spotify_api(
    AxumState(calls): AxumState<Calls>,
    method: axum::http::Method,
    Path(path): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
    body: String,
) -> Response {
    if !authorized(&headers) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let body: Value = serde_json::from_str(&body).unwrap_or_default();
    calls.lock().unwrap().push((
        format!("{method} {path}"),
        json!({"query": query, "body": body}),
    ));
    let track = json!({"uri": TRACK, "name": "Vignette", "artists": [{"name": "A"}, {"name": "B"}],
        "album": {"uri": ALBUM, "name": "Disco", "artists": [{"name": "A"}], "images": [
            {"url": "https://i.example/640", "width": 640}, {"url": "https://i.example/300", "width": 300}]}});
    let answer = match path.as_str() {
        "me" => json!({"display_name": "Prova"}),
        "me/player/currently-playing" => json!({"item": track}),
        "me/library/contains" => {
            let calls = calls.lock().unwrap();
            let last = calls.iter().rev().find(|(n, _)| n.ends_with(" me/library"));
            json!([last.is_some_and(|(n, _)| n.starts_with("PUT"))])
        }
        "me/player/recently-played" => json!({"items": [
            {"track": track, "context": {"uri": LIST}}, {"track": track, "context": null}]}),
        "me/playlists" => {
            json!({"items": [{"uri": LIST, "name": "Mia", "owner": {"display_name": "Io"}, "images": null}, null]})
        }
        "me/player/devices" => {
            let opened = calls.lock().unwrap().iter().any(|(n, _)| n == "opened");
            let mut devices = vec![json!({"id": "tel", "type": "Smartphone", "is_active": true})];
            // Closed, but still in the list of Spotify.
            let ghost = calls.lock().unwrap().iter().any(|(n, _)| n == "ghost");
            let name = std::env::var("COMPUTERNAME").unwrap_or("x".into());
            let pc = json!({"id": "pc", "type": "Computer", "name": name});
            devices.extend((opened || ghost).then_some(pc));
            json!({ "devices": devices })
        }
        "me/player" => {
            let calls = calls.lock().unwrap();
            let says = |what: &str| calls.iter().filter(|(n, _)| n == what).count();
            // The first time Spotify has just opened, and doesn't listen.
            let on = calls
                .iter()
                .filter(|(n, v)| n == "PUT me/player/play" && v["query"]["device_id"] == "pc");
            let pc = says("opened") > 0 && on.count() > 1;
            json!({"is_playing": pc || says("playing") > 0, "device": {"id": if pc { "pc" } else { "tel" }}})
        }
        "me/player/play" if body["context_uri"] == LIST && body["offset"].is_object() => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({"error": {"message": "no"}})),
            )
                .into_response();
        }
        _ => return StatusCode::NO_CONTENT.into_response(),
    };
    Json(answer).into_response()
}

struct Player(Calls);

impl nexus_links::Player for Player {
    fn running(&self) -> bool {
        self.0.lock().unwrap().iter().any(|(n, _)| n == "opened")
    }

    fn open(&self) -> bool {
        self.0.lock().unwrap().push(("opened".into(), Value::Null));
        true
    }
}

#[tokio::test]
async fn spotify() {
    let calls = Calls::default();
    let token = async |AxumState(calls): AxumState<Calls>,
                       axum::Form(form): axum::Form<HashMap<String, String>>| {
        let first = form["grant_type"] == "authorization_code";
        calls.lock().unwrap().push(("token".into(), json!(form)));
        // The first token has already expired for the API: it must be renewed automatically.
        Json(
            json!({"access_token": if first { "buono" } else { "altro" }, "refresh_token": "r2", "expires_in": 3600}),
        )
    };
    let router = Router::new()
        .route("/api/token", post(token))
        .route("/v1/{*path}", any(spotify_api))
        .with_state(calls.clone());
    let address = serve(router).await;
    let services = Services {
        spotify_accounts: format!("http://{address}"),
        spotify_api: format!("http://{address}/v1"),
        ..Services::default()
    };
    let links = links("spotify", services);
    let back = "http://127.0.0.1:8100/spotify/callback";
    assert!(links.spotify_login(back).is_err(), "Client ID missing");
    links
        .set(Secret::SpotifyClient, "0123456789abcdef0123456789abcdef")
        .unwrap();
    let page = links.spotify_login(back).unwrap();
    assert!(
        page.contains("code_challenge_method=S256")
            && page.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A8100%2Fspotify%2Fcallback")
    );
    let state = page
        .split("state=")
        .nth(1)
        .unwrap()
        .split('&')
        .next()
        .unwrap()
        .to_owned();
    assert!(links.spotify_finish("codice", "falso").await.is_err());
    assert_eq!(
        links.spotify_finish("codice", &state).await.unwrap(),
        "Prova"
    );
    assert!(
        links.spotify_finish("codice", &state).await.is_err(),
        "valid only once"
    );
    assert_eq!(links.subscribe().borrow().spotify.as_deref(), Some("Prova"));

    let liked = || links.subscribe().borrow().liked;
    let song = || "Vignette".to_owned();
    assert_eq!(links.spotify_look().await.unwrap().as_deref(), Some(TRACK));
    assert_eq!(liked(), Some(false));
    assert_eq!(links.spotify_like(None).await.unwrap(), (song(), true));
    assert_eq!(liked(), Some(true));
    links.spotify_look().await.unwrap();
    assert_eq!(liked(), Some(true));
    assert_eq!(links.spotify_like(None).await.unwrap(), (song(), false));
    assert_eq!(liked(), Some(false));
    called(&calls, |(n, v)| {
        n == "DELETE me/library" && v["query"]["uris"] == TRACK
    })
    .await;
    // Track changed: the first tap adds, it never removes the wrong one.
    links.spotify_forget().await;
    assert_eq!(liked(), None);
    assert!(links.spotify_like(Some(false)).await.is_err());
    assert_eq!(links.spotify_like(None).await.unwrap(), (song(), true));
    called(&calls, |(n, v)| {
        n == "PUT me/library" && v["query"]["uris"] == TRACK
    })
    .await;
    let songs = links.spotify_cards(Kind::Tracks).await.unwrap();
    assert_eq!(songs.len(), 1, "no duplicates");
    assert_eq!(
        (
            songs[0].detail.as_str(),
            songs[0].context.as_deref(),
            songs[0].image.as_deref()
        ),
        ("A, B", Some(LIST), Some("https://i.example/300"))
    );
    assert_eq!(
        links.spotify_cards(Kind::Albums).await.unwrap()[0].uri,
        ALBUM
    );
    assert_eq!(
        links.spotify_cards(Kind::Playlists).await.unwrap()[0].name,
        "Mia"
    );
    // The playlist can't be used: the track starts on its own, on the device found.
    links.spotify_play(TRACK, Some(LIST)).await.unwrap();
    called(&calls, |(n, v)| {
        n == "PUT me/player/play"
            && v["body"]["uris"][0] == TRACK
            && v["query"]["device_id"] == "tel"
    })
    .await;
    // Closed on the PC, while another device says it's playing: it opens and starts here.
    let note = |what: &str| calls.lock().unwrap().push((what.into(), Value::Null));
    links.spotify_player(Player(calls.clone()));
    let on = |device: &str| {
        let calls = calls.lock().unwrap();
        let last = calls.iter().rev().find(|(n, _)| n == "PUT me/player/play");
        last.is_some_and(|(_, v)| v["query"]["device_id"] == device)
    };
    note("playing");
    note("ghost");
    assert!(links.spotify_closed());
    links.spotify_play(ALBUM, None).await.unwrap();
    assert!(on("pc") && !links.spotify_closed());
    let opened = |calls: &Calls| {
        calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(n, _)| n == "opened")
            .count()
    };
    links.spotify_play(TRACK, None).await.unwrap();
    assert_eq!(opened(&calls), 1, "already open");
    links.spotify_queue(TRACK).await.unwrap();
    assert!(links.spotify_play("https://altro", None).await.is_err());

    links.spotify_logout().unwrap();
    assert!(links.spotify_like(None).await.is_err() && !links.has(Secret::SpotifyRefresh));
}

#[tokio::test]
async fn only_one_phone_is_followed() {
    let links = links("telefono", Services::default());
    let host = || links.public(Secret::PhoneHost);
    let (phone, other) = ("a".repeat(32), "b".repeat(32));
    links.phone_seen(None, "192.168.1.9");
    assert_eq!(
        host(),
        None,
        "whoever does not introduce itself is not the phone"
    );
    links.phone_seen(Some(&phone), "192.168.1.20");
    links.phone_seen(Some(&other), "192.168.1.30");
    assert_eq!(
        host().as_deref(),
        Some("192.168.1.20"),
        "the first one counts"
    );
    links.phone_seen(Some(&phone), "192.168.1.21");
    assert_eq!(host().as_deref(), Some("192.168.1.21"), "it moved");
    // Another one is chosen in the Studio.
    links.set(Secret::PhoneHost, "192.168.1.30").unwrap();
    links.phone_seen(Some(&phone), "192.168.1.21");
    assert_eq!(host().as_deref(), Some("192.168.1.30"));
    links.phone_seen(Some(&other), "192.168.1.30");
    links.phone_seen(Some(&other), "192.168.1.31");
    assert_eq!(host().as_deref(), Some("192.168.1.31"));
}

#[tokio::test]
async fn calendars_from_a_link_and_from_home_assistant() {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let today = now.unwrap().as_secs() as i64 / 86_400 * 86_400;
    let router = Router::new()
        .route(
            "/segreto.ics",
            get(async || {
                "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20200101T100000Z\r\nDTEND:20200101T110000Z\r\nSUMMARY:Ogni giorno\r\nRRULE:FREQ=DAILY\r\nEND:VEVENT\r\nEND:VCALENDAR"
            }),
        )
        .route("/pagina", get(async || "<html></html>"))
        .route(
            "/api/calendars/calendar.casa",
            get(async |headers: HeaderMap, Query(q): Query<HashMap<String, String>>| {
                assert!(authorized(&headers) && q["start"] < q["end"]);
                Json(json!([{"summary": "Cena", "location": "Roma",
                    "start": {"dateTime": "2026-12-25T20:00:00+01:00"}, "end": {"dateTime": "2026-12-25T21:00:00+01:00"}}]))
            }),
        );
    let address = serve(router).await;
    let links = links("calendari", Services::default());
    links.set(Secret::HomeUrl, &address).unwrap();
    links.set(Secret::HomeToken, "buono").unwrap();
    let one = |name: &str, link: Option<String>, home: Option<&str>| nexus_links::Wanted {
        name: name.into(),
        color: "#89B4FA".into(),
        link,
        home: home.map(str::to_owned),
        ..Default::default()
    };
    let wrong = one("x", Some("ftp://a".into()), None);
    assert!(links.set_calendars(vec![wrong]).is_err());
    let wrong = one("x", None, Some("light.sala"));
    assert!(links.set_calendars(vec![wrong]).is_err());
    links
        .set_calendars(vec![
            one(
                "Lavoro",
                Some(format!("http://{address}/segreto.ics")),
                None,
            ),
            one("Casa", None, Some("calendar.casa")),
            one("Rotto", Some(format!("http://{address}/pagina")), None),
        ])
        .unwrap();
    let state = until(&links, |s| {
        s.calendars.len() == 3 && s.calendars.values().all(|l| *l != Link::Connecting)
    })
    .await;
    let mine = |name: &str| {
        state
            .events
            .iter()
            .filter(|e| e.calendar == name)
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(mine("Lavoro").len() > 400);
    assert!(
        mine("Lavoro")
            .iter()
            .any(|e| e.start == (today + 36_000) * 1000)
    );
    assert_eq!(
        (mine("Casa")[0].title.as_str(), mine("Casa")[0].start),
        ("Cena", 1_798_225_200_000)
    );
    let list = links.calendars();
    let shown = serde_json::to_string(&list).unwrap();
    assert!(!shown.contains("segreto"), "the link stays here");
    assert!(matches!(&list[2].link, Link::Failed(why) if why.contains("iCal")));

    // A new name keeps the link; those left out go away with their appointments.
    let renamed = nexus_links::Wanted {
        id: Some(list[0].id.clone()),
        ..one("Ufficio", None, None)
    };
    links.set_calendars(vec![renamed]).unwrap();
    let state = until(&links, |s| {
        s.calendars.len() == 1 && s.events.iter().all(|e| e.calendar == "Ufficio")
    })
    .await;
    assert!(state.events.len() > 400);
    links.set_calendars(Vec::new()).unwrap();
    until(&links, |s| s.events.is_empty()).await;
    assert!(!links.has(Secret::Calendars));
}

#[tokio::test]
async fn weather() {
    let router = Router::new()
        .route(
            "/geo",
            get(async || Json(json!({"results": [{"latitude": 1.5, "longitude": 2.5}]}))),
        )
        .route(
            "/oggi",
            get(async |Query(q): Query<HashMap<String, String>>| {
                assert_eq!(q["latitude"], "1.5");
                Json(
                    json!({"current": {"temperature_2m": 11.6, "weather_code": 3, "is_day": 1},
                "hourly": {"time": ["2026-12-25T13:00", "2026-12-25T14:00", "2026-12-25T15:00"], "temperature_2m": [11.6, 12.0, 12.4],
                    "weather_code": [3, 3, 61], "is_day": [1, 1, 1], "precipitation_probability": [0, 10, null]},
                "daily": {"time": ["2026-12-25", "2026-12-26"], "temperature_2m_max": [14.2, 9.0], "temperature_2m_min": [6.8, 1.2],
                    "weather_code": [3, 71], "precipitation_probability_max": [10, 80]}}),
                )
            }),
        );
    let address = serve(router).await;
    let services = Services {
        geocoding: format!("http://{address}/geo"),
        forecast: format!("http://{address}/oggi"),
        ..Services::default()
    };
    let links = links("meteo", services);
    links.configure(Needs {
        cities: ["Città".to_owned()].into(),
        ..Needs::default()
    });
    let state = until(&links, |s| !s.weather.is_empty()).await;
    let w = &state.weather["Città"];
    assert_eq!(
        (w.temperature, w.min, w.max, w.text),
        (12, Some(7), Some(14), "Cloudy")
    );
    let hour = &w.hours[0];
    assert_eq!(
        (w.hours.len(), hour.time.as_str(), hour.rain),
        (1, "15:00", None)
    );
    let snow = &w.days[1];
    assert_eq!(
        (snow.min, snow.max, snow.text, snow.rain),
        (1, 9, "Snow", Some(80))
    );
}

#[tokio::test]
async fn printers_are_only_read() {
    // A fake Moonraker: any other request, a command above all, is a 404 and fails the test.
    let answer = Arc::new(Mutex::new((200, "printing")));
    let now = answer.clone();
    let query = async move |uri: axum::http::Uri| {
        assert!(uri.query().unwrap().contains("print_stats"));
        let (status, state) = *now.lock().unwrap();
        let body = json!({"result": {"status": {"webhooks": {"state": "ready"},
            "print_stats": {"state": state, "filename": "vaso.gcode", "print_duration": 600.0},
            "display_status": {"progress": 0.25}}}});
        (
            axum::http::StatusCode::from_u16(status).unwrap(),
            Json(body),
        )
    };
    let address = serve(Router::new().route("/printer/objects/query", get(query))).await;
    let links = links("stampanti", Services::default());
    // Changing the list asks again at once.
    let follow = |printers: &[&str]| {
        links.configure(Needs {
            printers: printers.iter().map(|p| (*p).to_owned()).collect(),
            ..Needs::default()
        });
    };
    follow(&[&address, "127.0.0.1:1"]);
    let phase = async |phase: Phase| {
        let state = until(&links, |s| {
            s.printers.get(&address).is_some_and(|p| p.phase == phase)
        });
        state.await.printers
    };
    let all = phase(Phase::Printing).await;
    let p = &all[&address];
    assert_eq!(
        (p.percent, p.left, p.file.as_str()),
        (Some(25), Some(30), "vaso")
    );
    assert_eq!(all["127.0.0.1:1"].phase, Phase::Off);

    *answer.lock().unwrap() = (200, "complete");
    follow(&[&address]);
    assert_eq!(phase(Phase::Done).await[&address].percent, Some(100));
    *answer.lock().unwrap() = (401, "");
    follow(&[&address, "127.0.0.1:1"]);
    phase(Phase::Denied).await;

    // Off the pages, it's no longer asked.
    links.configure(Needs::default());
    until(&links, |s| s.printers.is_empty()).await;
}

#[tokio::test]
async fn questions_to_an_ai() {
    let calls = Calls::default();
    let claude = async |AxumState(calls): AxumState<Calls>,
                        headers: HeaderMap,
                        Json(body): Json<Value>| {
        let key = headers["x-api-key"].to_str().unwrap().to_owned();
        let bad = key != "chiave";
        calls.lock().unwrap().push((key, body));
        if bad {
            let why = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid key"}});
            return (StatusCode::UNAUTHORIZED, why.to_string()).into_response();
        }
        let piece = |t: &str| {
            format!(
                "event: content_block_delta\ndata: {}\n\n",
                json!({"type": "content_block_delta", "delta": {"type": "text_delta", "text": t}})
            )
        };
        format!("event: ping\ndata: {{}}\n\n{}{}", piece("Ci"), piece("ao")).into_response()
    };
    let ollama = async |AxumState(calls): AxumState<Calls>, Json(body): Json<Value>| {
        calls.lock().unwrap().push(("ollama".into(), body));
        // The last line has no end.
        "{\"message\":{\"content\":\"o\"}}\n{\"message\":{\"content\":\"k\"},\"done\":true}"
    };
    let router = Router::new()
        .route("/v1/messages", post(claude))
        .route("/api/chat", post(ollama))
        .route(
            "/api/tags",
            get(async || Json(json!({"models": [{"name": "a:latest"}, {"name": "b:7b"}]}))),
        )
        .with_state(calls.clone());
    let address = serve(router).await;
    let services = Services {
        claude: format!("http://{address}"),
        ollama: format!("http://{address}"),
        ..Services::default()
    };
    let links = links("ask", services);
    let turn = |mine, text: &str| Turn {
        mine,
        text: text.into(),
    };
    let turns = [turn(true, "uno"), turn(false, "due"), turn(true, "tre")];
    let facts = Some("È nuvoloso.".into());
    let eyes = Eyes {
        facts,
        ..Eyes::default()
    };
    let ask = async |mind, model: Option<&str>, turns: &[Turn]| {
        let (out, mut heard) = tokio::sync::mpsc::channel(99);
        let done = links.ask(mind, model, turns, &eyes, &out).await;
        drop(out);
        let mut all = String::new();
        while let Some(piece) = heard.recv().await {
            if let Piece::Text(piece) = piece {
                all += &piece;
            }
        }
        done.map(|()| all).map_err(|e| e.0)
    };

    links.set(Secret::ClaudeKey, "altra").unwrap();
    assert_eq!(
        ask(Mind::Claude, None, &turns).await,
        Err("invalid key".into())
    );
    links.set(Secret::ClaudeKey, "chiave").unwrap();
    assert_eq!(links.public(Secret::ClaudeKey), None);
    assert_eq!(
        ask(Mind::Claude, Some("haiku"), &turns).await,
        Ok("Ciao".into())
    );
    let sent = calls.lock().unwrap().pop().unwrap().1;
    assert!(sent["model"].as_str().unwrap().contains("haiku"));
    assert!(sent["system"].as_str().unwrap().contains("nuvoloso"));
    assert_eq!(
        sent["messages"][1],
        json!({"role": "assistant", "content": "due"})
    );

    assert_eq!(
        ask(Mind::Ollama, Some("b:7b"), &turns).await,
        Ok("ok".into())
    );
    let sent = calls.lock().unwrap().pop().unwrap().1;
    assert_eq!(
        (&sent["model"], &sent["messages"][0]["role"]),
        (&json!("b:7b"), &json!("system"))
    );
    // With a picture, only the last question has it.
    let look = Eyes {
        picture: Some("iVBORw0=".into()),
        ..Eyes::default()
    };
    for (mind, at) in [
        (Mind::Claude, "/messages/2/content/0/source/data"),
        (Mind::Ollama, "/messages/3/images/0"),
    ] {
        let (out, _heard) = tokio::sync::mpsc::channel(99);
        links.ask(mind, None, &turns, &look, &out).await.unwrap();
        let sent = calls.lock().unwrap().pop().unwrap().1;
        assert_eq!(sent.pointer(at), Some(&json!("iVBORw0=")));
        assert_eq!(sent.to_string().matches("iVBOR").count(), 1);
    }
    // A model that was removed: the first there is.
    ask(Mind::Ollama, Some("z"), &turns).await.unwrap();
    assert_eq!(calls.lock().unwrap().pop().unwrap().1["model"], "a:latest");

    assert!(
        ask(Mind::Ollama, None, &turns[..2]).await.is_err(),
        "no question"
    );
    let minds = links.minds().await;
    assert!(minds[0].ready && minds[3].ready);
    assert_eq!(minds[3].models[0], ("a:latest".to_owned(), "a".to_owned()));
}

#[tokio::test]
async fn lyrics_only_when_shown() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let router = Router::new().route(
        "/search",
        get(async move |Query(q): Query<HashMap<String, String>>| {
            seen.lock().unwrap().push(q["track_name"].clone());
            Json(
                json!([{"duration": 100.0, "syncedLyrics": "[00:01.00]one", "plainLyrics": "one"}]),
            )
        }),
    );
    let address = serve(router).await;
    let services = Services {
        lyrics: format!("http://{address}/search"),
        ..Services::default()
    };
    let links = links("lyrics", services);
    let song = |title: &str| {
        Some(nexus_links::Song {
            title: title.into(),
            artist: "The Band".into(),
            length: Some(100_000),
        })
    };
    links.play(song("First"));
    tokio::time::sleep(Duration::from_millis(1600)).await;
    assert!(asked.lock().unwrap().is_empty(), "nobody shows them");
    links.configure(Needs {
        lyrics: true,
        ..Needs::default()
    });
    // A track skipped at once is not asked for.
    links.play(song("Skipped"));
    links.play(song("Second"));
    let state = until(&links, |s| s.lyrics.is_some()).await;
    let found = state.lyrics.unwrap();
    assert_eq!((found.title.as_str(), found.timed), ("Second", true));
    assert_eq!(found.lines, [(1000, "one".to_owned())]);
    assert_eq!(*asked.lock().unwrap(), ["Second"]);
}
