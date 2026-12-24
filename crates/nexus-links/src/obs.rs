//! OBS, through its WebSocket (protocol 5). Commands are written as in the Python app:
//! `Command:a|b`.

use crate::{Link, LinkError, Secret, Shared, fail};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use nexus_text::tr;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, tungstenite::Message};

const WAIT: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(5);
/// General, scenes, audio and outputs.
const EVENTS: u32 = 1 | 1 << 2 | 1 << 3 | 1 << 6;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Obs {
    pub scene: String,
    pub recording: bool,
    pub paused: bool,
    pub streaming: bool,
    pub replay: bool,
    pub camera: bool,
    pub muted: BTreeSet<String>,
}

impl Obs {
    /// The state that a button with that command shows as on.
    pub fn on(&self, command: &str) -> bool {
        let (name, arguments) = parse(command);
        match name {
            "SetCurrentProgramScene" => arguments.first().is_some_and(|s| *s == self.scene),
            "ToggleRecord" | "StartRecord" | "StopRecord" => self.recording,
            "ToggleRecordPause" => self.paused,
            "ToggleStream" | "StartStream" | "StopStream" => self.streaming,
            "ToggleReplayBuffer" => self.replay,
            "ToggleVirtualCam" => self.camera,
            "ToggleInputMute" => arguments.first().is_some_and(|i| self.muted.contains(*i)),
            _ => false,
        }
    }
}

pub struct Request {
    command: String,
    answer: oneshot::Sender<Result<(), LinkError>>,
}

pub fn parse(command: &str) -> (&str, Vec<&str>) {
    match command.trim().split_once(':') {
        Some((name, rest)) => (name.trim(), rest.split('|').map(str::trim).collect()),
        None => (command.trim(), Vec::new()),
    }
}

fn request(command: &str) -> Result<(&str, Value), LinkError> {
    let (name, arguments) = parse(command);
    let first = || match arguments.first() {
        Some(a) if !a.is_empty() => Ok(*a),
        _ => fail(tr!("The OBS command needs a name")),
    };
    Ok(match name {
        "SetCurrentProgramScene" | "SetCurrentPreviewScene" => {
            (name, json!({"sceneName": first()?}))
        }
        "ToggleInputMute" => (name, json!({"inputName": first()?})),
        "MuteInput" => (
            "SetInputMute",
            json!({"inputName": first()?, "inputMuted": true}),
        ),
        "UnmuteInput" => (
            "SetInputMute",
            json!({"inputName": first()?, "inputMuted": false}),
        ),
        "SetCurrentSceneTransition" => (name, json!({"transitionName": first()?})),
        "SetCurrentSceneCollection" => (name, json!({"sceneCollectionName": first()?})),
        "SetCurrentProfile" => (name, json!({"profileName": first()?})),
        "TriggerHotkeyByName" => (name, json!({"hotkeyName": first()?})),
        "ToggleRecord"
        | "StartRecord"
        | "StopRecord"
        | "ToggleRecordPause"
        | "SplitRecordFile"
        | "CreateRecordChapter"
        | "ToggleStream"
        | "StartStream"
        | "StopStream"
        | "ToggleReplayBuffer"
        | "SaveReplayBuffer"
        | "ToggleVirtualCam"
        | "TriggerStudioModeTransition" => (name, json!({})),
        _ => return fail(tr!("This OBS command is not available in Nexus yet")),
    })
}

pub async fn ask(inbox: &mpsc::Sender<Request>, command: &str) -> Result<(), LinkError> {
    request(command)?;
    let (answer, wait) = oneshot::channel();
    let closed = || LinkError(tr!("OBS is not running or not connected").into());
    inbox
        .try_send(Request {
            command: command.to_owned(),
            answer,
        })
        .map_err(|_| closed())?;
    timeout(WAIT, wait)
        .await
        .map_err(|_| closed())?
        .map_err(|_| closed())?
}

pub async fn run(shared: Arc<Shared>, mut inbox: mpsc::Receiver<Request>) {
    let mut changed = shared.changed.subscribe();
    loop {
        changed.borrow_and_update();
        let host = shared.secrets.get(Secret::ObsHost);
        let failed = match &host {
            None => Link::Off,
            Some(host) => tokio::select! {
                e = connected(&shared, host, &mut inbox) => Link::Failed(e.0),
                _ = changed.changed() => continue,
            },
        };
        let off = failed == Link::Off;
        shared.state.send_if_modified(|s| {
            let different = s.obs != failed;
            s.obs = failed;
            s.obs_state = Obs::default();
            different
        });
        // While OBS is closed the buttons get their answer at once.
        let refuse = async {
            while let Some(r) = inbox.recv().await {
                let _ = r
                    .answer
                    .send(fail(tr!("OBS is not running or not connected")));
            }
            std::future::pending::<()>().await
        };
        tokio::select! {
            () = refuse => {},
            _ = changed.changed() => {},
            () = sleep(RETRY), if !off => {},
        }
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn read(socket: &mut Socket) -> Result<(u64, Value), LinkError> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                if let Ok(mut v) = serde_json::from_str::<Value>(&text) {
                    return Ok((v["op"].as_u64().unwrap_or(99), v["d"].take()));
                }
            }
            Some(Ok(Message::Close(Some(frame)))) if u16::from(frame.code) == 4009 => {
                return fail(tr!("Wrong OBS password"));
            }
            Some(Ok(Message::Close(_)) | Err(_)) | None => return fail(tr!("OBS was closed")),
            Some(Ok(_)) => {}
        }
    }
}

async fn write(socket: &mut Socket, op: u64, data: Value) -> Result<(), LinkError> {
    let text = json!({"op": op, "d": data}).to_string();
    socket
        .send(Message::text(text))
        .await
        .map_err(|_| LinkError(tr!("OBS was closed").into()))
}

fn proof(password: &str, salt: &str, challenge: &str) -> String {
    let hash =
        |text: String| base64::engine::general_purpose::STANDARD.encode(Sha256::digest(text));
    hash(hash(format!("{password}{salt}")) + challenge)
}

/// Ends only with an error.
async fn connected(shared: &Shared, host: &str, inbox: &mut mpsc::Receiver<Request>) -> LinkError {
    match session(shared, host, inbox).await {
        Err(e) => e,
        Ok(never) => match never {},
    }
}

async fn session(
    shared: &Shared,
    host: &str,
    inbox: &mut mpsc::Receiver<Request>,
) -> Result<std::convert::Infallible, LinkError> {
    let address = if host.contains(':') {
        host.to_owned()
    } else {
        format!("{host}:4455")
    };
    let closed = || LinkError(tr!("OBS is not running, or its WebSocket server is off").into());
    let opened = timeout(
        WAIT,
        tokio_tungstenite::connect_async(format!("ws://{address}")),
    )
    .await;
    let (mut socket, _) = opened.map_err(|_| closed())?.map_err(|_| closed())?;
    let slow = |_| LinkError(tr!("OBS is not responding").into());
    let (_, hello) = timeout(WAIT, read(&mut socket)).await.map_err(slow)??;
    let mut identify = json!({"rpcVersion": 1, "eventSubscriptions": EVENTS});
    let auth = &hello["authentication"];
    if let (Some(salt), Some(challenge)) = (auth["salt"].as_str(), auth["challenge"].as_str()) {
        let password = shared.secrets.get(Secret::ObsPassword).unwrap_or_default();
        identify["authentication"] = proof(&password, salt, challenge).into();
    }
    write(&mut socket, 1, identify).await?;
    let (op, _) = timeout(WAIT, read(&mut socket)).await.map_err(slow)??;
    if op != 2 {
        return fail(tr!("OBS refuses the connection"));
    }
    tracing::info!("OBS connected");
    let mut state = Obs::default();
    let mut needs = shared.needs.subscribe();
    needs.mark_changed();
    let mut known = BTreeSet::new();
    for name in [
        "GetCurrentProgramScene",
        "GetRecordStatus",
        "GetStreamStatus",
        "GetReplayBufferStatus",
        "GetVirtualCamStatus",
    ] {
        write(
            &mut socket,
            6,
            json!({"requestType": name, "requestId": name}),
        )
        .await?;
    }
    let mut waiting: HashMap<String, oneshot::Sender<Result<(), LinkError>>> = HashMap::new();
    let mut count = 0u64;
    loop {
        shared.state.send_if_modified(|s| {
            let different = s.obs != Link::Connected || s.obs_state != state;
            s.obs = Link::Connected;
            s.obs_state = state.clone();
            different
        });
        tokio::select! {
            message = read(&mut socket) => match message? {
                (5, event) => event_of(&mut state, &event),
                (7, answer) => {
                    let id = answer["requestId"].as_str().unwrap_or_default();
                    match waiting.remove(id) {
                        Some(reply) => {
                            let good = answer["requestStatus"]["result"] == true;
                            let _ = reply.send(if good { Ok(()) } else { fail(tr!("OBS couldn't run the command")) });
                        }
                        None => first_state(&mut state, id, &answer["responseData"]),
                    }
                }
                _ => {}
            },
            // A button added just now must also know whether its microphone is muted.
            Ok(()) = needs.changed() => {
                let inputs = needs.borrow_and_update().obs_inputs.clone();
                for input in inputs {
                    let id = format!("mute:{input}");
                    let ask = json!({"requestType": "GetInputMute", "requestId": id, "requestData": {"inputName": input}});
                    if known.insert(input) {
                        write(&mut socket, 6, ask).await?;
                    }
                }
            }
            Some(r) = inbox.recv() => match request(&r.command) {
                Ok((name, data)) => {
                    count += 1;
                    let id = format!("button {count}");
                    waiting.retain(|_, w| !w.is_closed());
                    waiting.insert(id.clone(), r.answer);
                    write(&mut socket, 6, json!({"requestType": name, "requestId": id, "requestData": data})).await?;
                }
                Err(e) => drop(r.answer.send(Err(e))),
            },
        }
    }
}

fn first_state(state: &mut Obs, id: &str, data: &Value) {
    let active = data["outputActive"] == true;
    match id {
        "GetCurrentProgramScene" => {
            let name = data["currentProgramSceneName"]
                .as_str()
                .or(data["sceneName"].as_str());
            state.scene = name.unwrap_or_default().into();
        }
        "GetRecordStatus" => {
            (state.recording, state.paused) = (active, data["outputPaused"] == true)
        }
        "GetStreamStatus" => state.streaming = active,
        "GetReplayBufferStatus" => state.replay = active,
        "GetVirtualCamStatus" => state.camera = active,
        _ => {
            if let Some(input) = id
                .strip_prefix("mute:")
                .filter(|_| data["inputMuted"] == true)
            {
                state.muted.insert(input.into());
            }
        }
    }
}

fn event_of(state: &mut Obs, event: &Value) {
    let data = &event["eventData"];
    let active = data["outputActive"] == true;
    match event["eventType"].as_str().unwrap_or_default() {
        "CurrentProgramSceneChanged" => {
            state.scene = data["sceneName"].as_str().unwrap_or_default().into()
        }
        "RecordStateChanged" => {
            state.recording = active;
            state.paused = data["outputState"] == "OBS_WEBSOCKET_OUTPUT_PAUSED";
            // While paused OBS says the output isn't active, but the recording is there.
            state.recording |= state.paused;
        }
        "StreamStateChanged" => state.streaming = active,
        "ReplayBufferStateChanged" => state.replay = active,
        "VirtualcamStateChanged" => state.camera = active,
        "InputMuteStateChanged" => {
            let input = data["inputName"].as_str().unwrap_or_default();
            if data["inputMuted"] == true {
                state.muted.insert(input.into());
            } else {
                state.muted.remove(input);
            }
        }
        _ => {}
    }
}
