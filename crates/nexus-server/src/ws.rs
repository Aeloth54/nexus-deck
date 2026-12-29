//! One connection: greeting, pages, then taps coming in and state going out.

use crate::{App, Hand, Side, access, pairing, view};
use axum::extract::ws::{Message, WebSocket};
use nexus_actions::ActionError;
use nexus_audio::{APP, MIC, State};
use nexus_config::{Button, ConfigError, Page};
use nexus_core::{HOME, LIGHT, Now, Pressed};
use nexus_extras::{Live, MediaCommand, dictation::Heard};
use nexus_faders::{Calibrate, Link};
use nexus_links::{Card, Kind, State as Links, Turn};
use nexus_screens::lights::{ALL, Levels};
use nexus_text::tr;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeSet, HashMap},
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{broadcast, mpsc};
use tokio::task::JoinSet;
use tokio::time::{Instant, interval, sleep_until, timeout};

const HELLO_WAIT: Duration = Duration::from_secs(5);
const BEAT: Duration = Duration::from_secs(5);
const SILENCE_MAX: Duration = Duration::from_secs(16);
/// The second tap of a confirmation: not at once, because an accidental double tap isn't enough.
const CONFIRM_FROM: Duration = Duration::from_millis(400);
const CONFIRM_TO: Duration = Duration::from_millis(3500);
/// A fader sends 130 values a second: 30 are enough for the phone, the audio takes them all.
/// Windows wakes who sleeps every 15.6 ms: asking for 33 made them 21.
const PACE: Duration = Duration::from_millis(25);
/// The bar and the Studio are on this PC: they follow the hand.
const PACE_HERE: Duration = Duration::from_millis(12);
/// Characters of a question: the page sends no more, and a message has room for them.
const QUESTION_MOST: usize = 1000;
/// Letters written at a time.
const WRITE_MOST: usize = 5000;

#[derive(Debug, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum FromDeck {
    Hello {
        /// Screen on the PC: it gets the faders and can change them.
        #[serde(default)]
        studio: bool,
        /// The name the device gave itself.
        #[serde(default)]
        device: Option<String>,
        /// Inside the Nexus app, which can turn the screen on and off.
        #[serde(default)]
        app: bool,
        /// What it's called, to recognize it in the Studio.
        #[serde(default)]
        name: String,
        /// The app can take texts, links and files.
        #[serde(default)]
        takes: bool,
    },
    /// Answer to `Prove`: empty if it has no key.
    Proof {
        mac: String,
    },
    Press(Tap),
    /// Locks and gates move at the second identical message.
    Vol {
        id: String,
        v: u8,
    },
    Mute {
        id: String,
    },
    Media {
        c: Player,
    },
    /// Asks for a list to choose from.
    List(Source),
    /// Chooses an entry of the last list; `queue`: only queued.
    Pick {
        n: usize,
        #[serde(default)]
        queue: bool,
    },
    /// The wallpaper groups and the photos of one of them: the one in use, if it isn't said.
    Groups {
        #[serde(default)]
        set: Option<String>,
        #[serde(default)]
        screen: Option<usize>,
    },
    /// Shows one of those photos.
    Photo {
        set: String,
        screen: usize,
        id: String,
    },
    /// The open control panel; without an item it's closed.
    Panel {
        #[serde(default)]
        entity: Option<String>,
    },
    /// A gesture in that panel. Here too locks and gates want it twice.
    Control {
        entity: String,
        key: String,
        value: Value,
    },
    /// The brightness of the monitors is on screen: their keys may have changed it.
    Lights,
    /// The PC plays from there.
    Output {
        id: String,
    },
    /// The deck was dark with the PC, and someone touched it.
    Wake,
    /// A question for the AI. `n` comes back with every piece of the answer; `fresh`: it has
    /// nothing to do with the earlier ones.
    Ask {
        n: u32,
        text: String,
        #[serde(default)]
        fresh: bool,
    },
    /// The answer is no longer needed.
    Hush,
    /// The key to dictate is held: the PC listens, and writes. `n` comes back with every piece.
    Hear {
        n: u32,
        tongue: String,
    },
    /// The key was released.
    Lift,
    /// Words said to the phone, to write where the cursor is.
    Write {
        text: String,
    },
    /// A parcel arrived.
    Got {
        id: String,
    },
    /// The finger on the touchpad: how far it went.
    Point {
        x: i32,
        y: i32,
    },
    /// A mouse button; without `down` it's a whole click.
    Click {
        side: Finger,
        #[serde(default)]
        down: Option<bool>,
    },
    Roll {
        x: i32,
        y: i32,
    },
    /// Letters and keys, from the keyboard of the phone.
    Letters {
        text: String,
    },
    Keys {
        keys: String,
    },
    // From here on only from the Studio, on the PC.
    Assign {
        fader: usize,
        target: String,
    },
    Count {
        n: usize,
    },
    /// The order of the faders.
    Flip {
        on: bool,
    },
    Calibrate {
        step: Step,
    },
    /// For how many minutes the PC stays awake: 0 always, nothing no longer.
    Awake {
        #[serde(default)]
        minutes: Option<u32>,
    },
    /// Turns on or off one screen of the PC.
    Turn {
        screen: String,
        on: bool,
    },
    /// Covers it in black instead of turning it off.
    Black {
        screen: String,
        on: bool,
    },
    /// The list of the screens is open.
    Turned,
    /// Answer to a phone asking to come in.
    Pair {
        id: u64,
        ok: bool,
    },
}

/// Tap on an item; `sub` if it's inside folder `i`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
struct Tap {
    page: String,
    i: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    sub: Option<usize>,
    /// Long press.
    #[serde(default)]
    hold: bool,
    /// The pages that were on screen: with their number, because they may have changed in the
    /// meantime.
    #[serde(default, skip_serializing)]
    layout: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(tag = "from", rename_all = "lowercase")]
enum Source {
    Spotify {
        tab: Kind,
    },
    /// The wallpapers of that widget.
    Walls {
        wall: usize,
    },
}

/// What is behind the last list sent.
enum Listed {
    Cards(Vec<Card>),
    Walls(String, Vec<String>),
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Finger {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Player {
    Toggle,
    Next,
    Previous,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Step {
    Start,
    Finish,
    Cancel,
}

#[derive(Debug, Serialize)]
#[serde(tag = "t", rename_all = "lowercase")]
enum ToDeck<'a> {
    Denied,
    /// First of all: a page left open from another version reloads before saying anything else,
    /// because it may not know how to come in any more.
    Build {
        build: String,
    },
    /// Something for the phone: a text, a link or a file to take at `/parcel/{id}`.
    Parcel {
        id: String,
        what: Value,
    },
    /// Phone already approved: sign this, to show it has the key.
    Prove {
        nonce: &'a str,
    },
    /// New phone: show the code and wait.
    Waiting {
        code: &'a str,
    },
    Key {
        key: &'a str,
    },
    Pairing {
        list: Vec<pairing::Request>,
    },
    Layout {
        n: u64,
        /// Pages up to 0.1.26 look for it here.
        build: String,
        active: &'a str,
        /// For personal icons and backgrounds: only to phones.
        #[serde(skip_serializing_if = "Option::is_none")]
        files: Option<String>,
        pages: Vec<view::PageView>,
    },
    Vol {
        id: &'a str,
        v: Option<u8>,
        m: bool,
        on: bool,
        /// Before moving it wants a confirmation.
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        ask: bool,
    },
    /// A channel that is gone, such as an app removed from its group.
    VolGone {
        id: &'a str,
    },
    Audio {
        output: Option<&'a str>,
        mic: Option<&'a str>,
        /// Id and name of each output: only the screens of the PC choose one.
        #[serde(skip_serializing_if = "Option::is_none")]
        outputs: Option<&'a [(String, String)]>,
    },
    /// The colors to wear.
    Theme(&'a nexus_core::theme::Worn),
    /// Of the weather, where no other one is chosen.
    City {
        name: &'a str,
    },
    Faders {
        link: &'static str,
        firmware: &'a str,
        calibrating: bool,
        /// Version of the firmware inside Nexus and last upload.
        bundled: &'static str,
        flash: Option<&'a nexus_faders::Flash>,
        faders: Vec<FaderView<'a>>,
        flipped: bool,
        choices: &'a [view::Choice],
    },
    Mixer {
        faders: Vec<Option<view::Choice>>,
    },
    Stats {
        cpu: Option<u8>,
        ram: Option<u8>,
        gpu: Option<u8>,
        gpu_temp: Option<u8>,
    },
    /// Value and kind of every sensor shown.
    Sensors {
        list: &'a std::collections::BTreeMap<String, (i64, nexus_extras::sensors::Kind)>,
    },
    Media {
        media: Option<MediaView<'a>>,
    },
    Batteries {
        list: Vec<view::BatteryView<'a>>,
    },
    Panel {
        entity: &'a str,
        name: &'a str,
        text: String,
        risky: bool,
        controls: &'a [nexus_links::Control],
    },
    /// The screens with the wallpaper group in use, in millimeters.
    Desktop {
        set: Option<&'a str>,
        w: f64,
        h: f64,
        screens: Vec<ScreenView<'a>>,
    },
    Wall {
        id: String,
        total: usize,
        index: usize,
        image: Option<&'a str>,
    },
    Error {
        text: String,
    },
    /// Games, running apps, automatic page and buttons waiting for the second action.
    Now {
        running: &'a BTreeSet<String>,
        alts: &'a BTreeSet<String>,
        page: Option<&'a str>,
        game: Option<GameView<'a>>,
    },
    Bin {
        n: Option<u64>,
    },
    Radios {
        wifi: Option<bool>,
        bluetooth: Option<bool>,
    },
    /// A second tap is needed.
    Confirm(&'a Tap),
    /// States of Home Assistant, OBS, weather, calendars and printers.
    Home {
        list: Vec<EntityView<'a>>,
    },
    Obs {
        on: Vec<&'a str>,
    },
    Weather {
        list: &'a std::collections::BTreeMap<String, nexus_links::Weather>,
    },
    Agenda {
        list: &'a [nexus_links::Event],
    },
    Printers {
        list: &'a std::collections::BTreeMap<String, nexus_links::Printer>,
    },
    Spotify {
        on: bool,
        /// Is the current track among the favorites?
        liked: Option<bool>,
    },
    List {
        #[serde(flatten)]
        source: &'a Source,
        items: Vec<ListItem>,
    },
    Groups(crate::groups::Groups),
    OpenSpotify,
    /// A piece of an answer, or how it ended.
    Answer {
        n: u32,
        #[serde(flatten)]
        said: Value,
    },
    /// How it goes while the PC is dictated to: what it understands, it writes by itself.
    Heard {
        n: u32,
        #[serde(flatten)]
        said: Value,
    },
    /// Turn the screen on or off: only to the app.
    Screen {
        on: bool,
    },
    /// The screens of the PC turned off, or on again: the deck goes with them.
    Rest {
        on: bool,
        /// Takes the colors of the cover.
        tint: bool,
    },
    /// The words of the track that is playing.
    Lyrics {
        song: Option<&'a nexus_links::Lyrics>,
    },
    /// The time spent at the PC today, if it's measured.
    Hours {
        today: Option<crate::hours::Today>,
    },
    /// Until when the PC stays awake, and its screens.
    Power {
        awake: Option<i64>,
        screens: Vec<PowerView<'a>>,
    },
    /// Phones get only the scene of now.
    Scenes {
        list: Vec<Value>,
        run: nexus_core::Run,
    },
    Say {
        text: String,
    },
    /// Go to this page.
    Go {
        page: String,
    },
    Alive,
}

#[derive(Debug, Serialize)]
struct EntityView<'a> {
    id: &'a str,
    text: String,
    on: bool,
    ok: bool,
    /// Holding it opens the controls.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    panel: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<[u8; 3]>,
    /// Where a camera can be seen: only those authorized know.
    #[serde(skip_serializing_if = "Option::is_none")]
    live: Option<String>,
}

#[derive(Debug, Serialize)]
struct PowerView<'a> {
    id: &'a str,
    name: String,
    off: bool,
    black: bool,
}

#[derive(Debug, Serialize)]
struct ListItem {
    name: String,
    detail: String,
    image: Option<String>,
}

#[derive(Debug, Serialize)]
struct GameView<'a> {
    title: &'a str,
    profile: &'a str,
    cover: Option<&'a str>,
    /// How many milliseconds it's been open: the phone's clock may differ.
    elapsed: i64,
}

#[derive(Debug, Serialize)]
struct FaderView<'a> {
    target: &'a str,
    v: Option<u8>,
}

#[derive(Debug, Serialize)]
struct MediaView<'a> {
    title: &'a str,
    artist: &'a str,
    playing: bool,
    cover: Option<&'a str>,
    accent: Option<&'a str>,
    second: Option<&'a str>,
    /// Position now and duration, in milliseconds: then the phone counts by itself.
    time: Option<(i64, i64)>,
}

async fn send(socket: &mut WebSocket, message: &ToDeck<'_>) -> Result<(), axum::Error> {
    let text = serde_json::to_string(message).map_err(axum::Error::new)?;
    give(socket, Message::Text(text.into())).await
}

fn power<'a>(
    settings: &nexus_config::Settings,
    monitors: &'a [nexus_screens::Monitor],
    off: &BTreeSet<String>,
) -> ToDeck<'a> {
    // Two of the same model are told apart by their order.
    let name = |i: usize| {
        let name = &monitors[i].name;
        let same =
            |list: &[nexus_screens::Monitor]| list.iter().filter(|m| m.name == *name).count();
        match same(monitors) {
            1 => name.clone(),
            _ => format!("{name}, {}", same(&monitors[..=i])),
        }
    };
    let view = |(i, m): (usize, &'a nexus_screens::Monitor)| PowerView {
        id: &m.id,
        name: name(i),
        off: off.contains(&m.id),
        black: settings.black.contains(&m.id),
    };
    ToDeck::Power {
        awake: settings.awake,
        screens: monitors.iter().enumerate().map(view).collect(),
    }
}

/// The next command for the screen; for those without the app it never comes.
async fn command(screen: &mut Option<broadcast::Receiver<bool>>) -> bool {
    loop {
        match screen {
            None => std::future::pending().await,
            Some(commands) => match commands.recv().await {
                Ok(on) => return on,
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => *screen = None,
            },
        }
    }
}

/// A phone fallen asleep stops receiving: after a while the connection closes, and when it wakes up
/// it opens another.
async fn give(socket: &mut WebSocket, message: Message) -> Result<(), axum::Error> {
    let sent = timeout(SILENCE_MAX, socket.send(message)).await;
    sent.map_err(axum::Error::new)?
}

pub async fn run(mut socket: WebSocket, app: Arc<App>, peer: SocketAddr) {
    let (studio, device, in_app, name, takes) = match timeout(HELLO_WAIT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
            Ok(FromDeck::Hello {
                studio,
                device,
                app,
                name,
                takes,
            }) => (studio, device, app, name, takes),
            _ => return,
        },
        _ => return,
    };
    let local = app.trusts(peer);
    if studio && !local {
        tracing::warn!("Studio refused to {}", peer.ip());
        let _ = send(&mut socket, &ToDeck::Denied).await;
        return;
    }
    let build = crate::ui_build();
    if send(&mut socket, &ToDeck::Build { build }).await.is_err() {
        return;
    }
    let mut forgotten = app.known.subscribe();
    let id = device.as_deref().filter(|d| crate::phones::valid(d));
    if !local {
        let Some(id) = id else {
            let _ = send(&mut socket, &ToDeck::Denied).await;
            return;
        };
        if !proven(&mut socket, &app, id).await {
            let mut key = String::new();
            let answer = match pair(&mut socket, &app, peer).await {
                Ok(Some(true)) => match app.known.approve(id, &name) {
                    Ok(new) => {
                        key = new;
                        ToDeck::Key { key: &key }
                    }
                    Err(e) => {
                        tracing::error!("phone not saved: {e}");
                        ToDeck::Denied
                    }
                },
                Ok(Some(false)) => ToDeck::Denied,
                Ok(None) | Err(_) => return,
            };
            let _ = send(&mut socket, &answer).await;
            drop(key);
            return;
        }
    }
    let what = if studio { "Studio" } else { "deck" };
    tracing::info!("{what} connected: {}", peer.ip());
    let (done, mut results) = mpsc::unbounded_channel();
    let phone = id.filter(|_| !local);
    let _here = phone.map(|id| app.arrived(peer.ip().to_canonical(), id));
    if !local {
        // Needed to turn its screen back on.
        app.desk
            .links
            .phone_seen(device.as_deref(), &peer.ip().to_canonical().to_string());
    }
    // Only what has a key: the PC itself isn't a phone.
    let taker = phone.filter(|_| takes);
    let _takes = taker.map(|id| app.bridge.taker(id));
    let mut session = Session {
        taker: taker.map(str::to_owned),
        points: false,
        hand: None,
        obs: Vec::new(),
        listed: None,
        panel: None,
        panel_due: false,
        choices: Vec::new(),
        lights: studio,
        done: done.clone(),
        asked: None,
        moving: None,
        app: &app,
        studio,
        pages: HashMap::new(),
        calibrating: false,
        walls: Vec::new(),
        aliases: view::Aliases::default(),
        layout: 0,
        asks: false,
        dictates: false,
        hears: false,
        hearing: None,
        writing: writer(app.clone(), done.clone()),
        talk: Arc::default(),
        answering: JoinSet::new(),
        screen: (in_app && !studio).then(|| app.desk.links.phone_app()),
        files: phone.map(|_| app.known.files()),
    };
    // Forgotten by the Studio: it's out at once, not the next time.
    let sent_away = async {
        loop {
            if forgotten.changed().await.is_err() || phone.is_none() {
                std::future::pending::<()>().await;
            }
            if phone.is_some_and(|id| !app.known.has(id)) {
                return;
            }
        }
    };
    tokio::select! {
        end = session.run(&mut socket, &mut results) => if let Err(e) = end {
            tracing::debug!("connection closed: {e}");
        },
        () = sent_away => {}
    }
    if session.calibrating {
        // Window closed halfway: the earlier calibration counts.
        app.desk.faders.calibrate(Calibrate::Cancel);
    }
    tracing::info!("{what} disconnected: {}", peer.ip());
}

/// Does it have the key it was given? It doesn't send it: it signs a number never used before.
async fn proven(socket: &mut WebSocket, app: &App, id: &str) -> bool {
    if !app.known.has(id) {
        return false;
    }
    let Ok(nonce) = access::new_key() else {
        return false;
    };
    if send(socket, &ToDeck::Prove { nonce: &nonce })
        .await
        .is_err()
    {
        return false;
    }
    match timeout(HELLO_WAIT, socket.recv()).await {
        Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str(&text) {
            Ok(FromDeck::Proof { mac }) => app.known.right(id, &format!("enter:{nonce}"), &mac),
            _ => false,
        },
        _ => false,
    }
}

/// Waits for the Studio's answer; `None` if the phone leaves first.
async fn pair(
    socket: &mut WebSocket,
    app: &App,
    peer: SocketAddr,
) -> Result<Option<bool>, axum::Error> {
    let Some(mut waiting) = app.pairing.ask(peer.ip()) else {
        return Ok(Some(false));
    };
    tracing::info!("{} asks to join", peer.ip());
    let code = waiting.code.clone();
    send(socket, &ToDeck::Waiting { code: &code }).await?;
    let mut beat = interval(BEAT);
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            ok = waiting.answer() => {
                tracing::info!("{}: {}", peer.ip(), if ok { "approved" } else { "refused" });
                return Ok(Some(ok));
            }
            _ = beat.tick() => {
                if heard.elapsed() > SILENCE_MAX { return Ok(None); }
                send(socket, &ToDeck::Alive).await?;
                give(socket, Message::Ping(Default::default())).await?;
            }
            message = socket.recv() => match message {
                Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(None),
                Some(Ok(_)) => heard = Instant::now(),
            }
        }
    }
}

/// No single message goes across more than a few screens.
fn near(n: i32) -> i32 {
    n.clamp(-5000, 5000)
}

/// Writes what is dictated, until the connection closes and nothing is left.
fn writer(app: Arc<App>, done: mpsc::UnboundedSender<Outcome>) -> mpsc::UnboundedSender<String> {
    let (writing, mut words) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(text) = words.recv().await {
            let app = app.clone();
            let written = tokio::task::spawn_blocking(move || (app.host.write)(&text)).await;
            if let Ok(Err(e)) = written {
                let _ = done.send(Outcome::Failed(e));
            }
        }
    });
    writing
}

/// Moves the mouse and presses the keys, in order. A button never stays down when the phone leaves.
fn hand(app: Arc<App>, done: mpsc::UnboundedSender<Outcome>) -> std::sync::mpsc::Sender<Hand> {
    let (moving, moves) = std::sync::mpsc::channel::<Hand>();
    std::thread::spawn(move || {
        let mut held = BTreeSet::new();
        while let Ok(first) = moves.recv() {
            let mut next = Some(first);
            while let Some(mut now) = next.take() {
                // Late moves become one: the pointer must not lag behind the finger.
                if let Hand::Move(x, y) = &mut now {
                    while let Ok(more) = moves.try_recv() {
                        let Hand::Move(dx, dy) = more else {
                            next = Some(more);
                            break;
                        };
                        *x = x.saturating_add(dx);
                        *y = y.saturating_add(dy);
                    }
                }
                if let Hand::Button(side, down) = now {
                    if down {
                        held.insert(side);
                    } else {
                        held.remove(&side);
                    }
                }
                if let Err(e) = (app.host.hand)(&now) {
                    let _ = done.send(Outcome::Failed(e));
                }
            }
        }
        for side in held {
            let _ = (app.host.hand)(&Hand::Button(side, false));
        }
    });
    moving
}

/// Only words: no Enter, Tab or other keys. The space at the end divides them from the next ones.
fn one_line(text: &str) -> String {
    let text: String = text.chars().take(WRITE_MOST).collect();
    let mut line = String::new();
    for word in text.split(|c: char| c.is_whitespace() || c.is_control()) {
        if !word.is_empty() {
            line.push_str(word);
            line.push(' ');
        }
    }
    line
}

enum Outcome {
    Tap(Tap, Result<Pressed, ActionError>),
    List(Source, Result<(Vec<ListItem>, Listed), String>),
    Groups(Result<crate::groups::Groups, String>),
    /// A command with nothing else to say if it goes well.
    Failed(String),
    Said(String),
    Answer(u32, Value),
    Heard(u32, Heard),
}

struct Session<'a> {
    /// Commands for the phone's screen.
    screen: Option<broadcast::Receiver<bool>>,
    files: Option<String>,
    app: &'a Arc<App>,
    /// How the taps went: they run separately, a macro may last minutes.
    done: mpsc::UnboundedSender<Outcome>,
    /// The tap waiting for confirmation.
    asked: Option<(Tap, Instant)>,
    /// Sensitive item, command and value waiting for the second tap.
    moving: Option<((String, Value, Value), Instant)>,
    studio: bool,
    /// The pages sent to this deck: the indexes of the taps refer to these.
    pages: HashMap<String, Page>,
    /// Calibration started by this connection.
    calibrating: bool,
    /// Wallpaper folders: the deck knows only their number.
    walls: Vec<String>,
    aliases: view::Aliases,
    /// OBS commands of the buttons, to show their state.
    obs: Vec<String>,
    listed: Option<Listed>,
    /// Entity whose controls are open.
    panel: Option<String>,
    panel_due: bool,
    choices: Vec<view::Choice>,
    /// Whether the brightness of the monitors can be seen here.
    lights: bool,
    /// The number of the last pages sent.
    layout: u64,
    /// Whether the key of the AI is on the pages: without it the phone can't ask.
    asks: bool,
    /// The same for the key to dictate: without it the phone can't write.
    dictates: bool,
    /// Whether one of those keys uses the PC's microphone: without it, it never opens.
    hears: bool,
    /// Whether the touchpad is on the pages: without it the phone can't move the mouse.
    points: bool,
    /// Made at the first touch.
    hand: Option<std::sync::mpsc::Sender<Hand>>,
    /// The phone, if its app can take things.
    taker: Option<String>,
    /// It listens as long as this is here.
    hearing: Option<Box<dyn Send + Sync>>,
    /// What was dictated: one piece at a time, in order.
    writing: mpsc::UnboundedSender<String>,
    /// The conversation with the AI, and who is answering: it stops with the connection.
    talk: Arc<Mutex<Vec<Turn>>>,
    answering: JoinSet<()>,
}

impl Session<'_> {
    async fn run(
        &mut self,
        socket: &mut WebSocket,
        results: &mut mpsc::UnboundedReceiver<Outcome>,
    ) -> Result<(), axum::Error> {
        let desk = &self.app.desk;
        if !self.load(socket).await? {
            return Ok(());
        }

        let mut audio = desk.audio.subscribe();
        let mut faders = desk.faders.subscribe();
        let mut settings = desk.settings();
        let mut requests = self.app.pairing.subscribe();
        let mut requests_due = self.studio;
        // With no deck or Studio open nothing is read.
        let mut live = desk.extras.subscribe();
        let mut live_due = true;
        let (mut now, mut alts) = (desk.now(), desk.alts());
        let mut now_due = true;
        let (mut screens, mut screens_due) = (desk.screens.subscribe(), true);
        let (mut lights, mut lights_due) = (desk.screens.lights.subscribe(), true);
        let mut lit = desk.screens.power.lit();
        let mut rested = None;
        let mut dark = desk.screens.dark.subscribe();
        let mut chosen = desk.settings();
        let mut power_due = true;
        let (mut scene, mut page) = (desk.scene_run(), desk.scene_page());
        let mut scenes_due = true;
        let mut sent_scenes = String::new();
        let mut sent_city: Option<String> = None;
        let mut sent_power = String::new();
        let mut sent_lights = Levels::default();
        let mut sent_live = Live::default();
        let mut sent: Option<State> = None;
        let (mut audio_due, mut faders_due) = (true, true);
        let mut next = Instant::now();
        let (mut links, mut version) = (desk.links.subscribe(), desk.version());
        let (mut links_due, mut links_all) = (true, true);
        let mut sent_links = Links::default();
        let mut theme = desk.theme();
        theme.mark_changed();
        let mut beat = interval(BEAT);
        let mut heard = Instant::now();
        let mut hours = self.app.hours.today();
        hours.mark_changed();
        let mut parcels = self.app.bridge.news();
        parcels.mark_changed();
        let mut given = BTreeSet::new();
        loop {
            tokio::select! {
                Ok(()) = parcels.changed(), if self.taker.is_some() => {
                    let phone = self.taker.clone().unwrap_or_default();
                    for (id, what) in self.app.bridge.waiting(&phone) {
                        if given.insert(id.clone()) {
                            send(socket, &ToDeck::Parcel { id, what }).await?;
                        }
                    }
                }
                Ok(()) = theme.changed() => {
                    let now = theme.borrow_and_update().clone();
                    send(socket, &ToDeck::Theme(&now)).await?;
                }
                Ok(()) = hours.changed() => {
                    let today = hours.borrow_and_update().clone();
                    send(socket, &ToDeck::Hours { today }).await?;
                }
                // If the audio or fader thread is missing, `changed` gives an error: it simply
                // stops being listened to.
                Ok(()) = audio.changed(), if !audio_due => audio_due = true,
                Ok(()) = faders.changed(), if self.studio && !faders_due => faders_due = true,
                Ok(()) = settings.changed(), if !faders_due => faders_due = true,
                Ok(()) = live.changed(), if !live_due => live_due = true,
                Ok(()) = requests.changed(), if self.studio && !requests_due => requests_due = true,
                Ok(()) = now.changed(), if !now_due => now_due = true,
                Ok(()) = alts.changed(), if !now_due => now_due = true,
                Ok(()) = screens.changed(), if !screens_due => screens_due = true,
                Ok(()) = lit.changed(), if !power_due => power_due = true,
                Ok(()) = dark.changed(), if self.studio && !power_due => power_due = true,
                Ok(()) = chosen.changed(), if !power_due => {
                    power_due = true;
                    scenes_due = true;
                }
                Ok(()) = scene.changed(), if !scenes_due => scenes_due = true,
                Ok(()) = page.changed() => {
                    let to = page.borrow_and_update().1.clone();
                    if !self.studio {
                        send(socket, &ToDeck::Go { page: to }).await?;
                    }
                }
                Ok(()) = lights.changed(), if !lights_due => lights_due = true,
                Ok(()) = version.changed() => {
                    self.load(socket).await?;
                    // Their brightness may be on the pages now.
                    screens_due = true;
                    // Wallpapers and batteries depend on the pages: all are sent again.
                    sent_live = Live::default();
                    live_due = true;
                    // The choices for the faders depend on the categories.
                    faders_due = true;
                    links_all = true;
                    links_due = true;
                }
                Ok(()) = links.changed(), if !links_due => links_due = true,
                on = command(&mut self.screen) => send(socket, &ToDeck::Screen { on }).await?,
                Some(outcome) = results.recv() => {
                    let (tap, result) = match outcome {
                        Outcome::Tap(tap, result) => (tap, result),
                        Outcome::Said(text) => {
                            send(socket, &ToDeck::Say { text }).await?;
                            continue;
                        }
                        Outcome::Answer(n, said) => {
                            send(socket, &ToDeck::Answer { n, said }).await?;
                            continue;
                        }
                        Outcome::Heard(n, heard) => {
                            let said = match heard {
                                Heard::Ready => json!({ "ready": true }),
                                Heard::Done => json!({ "done": true }),
                                Heard::Failed(why) => json!({ "why": why }),
                            };
                            send(socket, &ToDeck::Heard { n, said }).await?;
                            continue;
                        }
                        Outcome::Failed(text) => {
                            send(socket, &ToDeck::Error { text }).await?;
                            continue;
                        }
                        Outcome::Groups(Ok(groups)) => {
                            send(socket, &ToDeck::Groups(groups)).await?;
                            continue;
                        }
                        Outcome::Groups(Err(text)) => {
                            send(socket, &ToDeck::Error { text }).await?;
                            continue;
                        }
                        Outcome::List(source, Ok((items, listed))) => {
                            self.listed = Some(listed);
                            send(socket, &ToDeck::List { source: &source, items }).await?;
                            continue;
                        }
                        Outcome::List(source, Err(text)) => {
                            self.listed = None;
                            send(socket, &ToDeck::List { source: &source, items: Vec::new() }).await?;
                            send(socket, &ToDeck::Error { text }).await?;
                            continue;
                        }
                    };
                    let message = match result {
                        Ok(Pressed::Said(text)) => ToDeck::Say { text },
                        Ok(Pressed::SpotifyList) => ToDeck::OpenSpotify,
                        Ok(Pressed::Done) => continue,
                        Ok(Pressed::Page(page)) => ToDeck::Go { page },
                        Ok(Pressed::Confirm) => {
                            let (tap, _) = self.asked.insert((tap, Instant::now()));
                            ToDeck::Confirm(tap)
                        }
                        Err(e) => ToDeck::Error { text: e.to_string() },
                    };
                    send(socket, &message).await?;
                }
                () = sleep_until(next), if audio_due || faders_due || live_due || requests_due || now_due || links_due || screens_due || lights_due || power_due => {
                    if std::mem::take(&mut power_due) || (screens_due && self.studio) {
                        lit.mark_unchanged();
                        let settings = chosen.borrow_and_update().clone();
                        let now = (desk.rests(), settings.tint);
                        if !self.studio && rested != Some(now) {
                            rested = Some(now);
                            send(socket, &ToDeck::Rest { on: now.0, tint: now.1 }).await?;
                        }
                        let off = dark.borrow_and_update().clone();
                        if self.studio {
                            let monitors = desk.screens.state().monitors;
                            let text = serde_json::to_string(&power(&settings, &monitors, &off)).map_err(axum::Error::new)?;
                            if text != sent_power {
                                give(socket, Message::Text(text.clone().into())).await?;
                                sent_power = text;
                            }
                        }
                    }
                    if std::mem::take(&mut scenes_due) {
                        let mut run = scene.borrow_and_update().clone();
                        let mut list = Vec::new();
                        if self.studio {
                            let all = chosen.borrow().scenes.clone();
                            let one = |s: &nexus_config::Scene| json!({ "id": s.id, "name": s.name, "icon": s.icon });
                            list = all.iter().map(one).collect();
                        } else {
                            run.steps.clear();
                        }
                        let text = serde_json::to_string(&ToDeck::Scenes { list, run }).map_err(axum::Error::new)?;
                        if text != sent_scenes {
                            give(socket, Message::Text(text.clone().into())).await?;
                            sent_scenes = text;
                        }
                    }
                    if std::mem::take(&mut screens_due) {
                        let now = screens.borrow_and_update().clone();
                        if self.lights {
                            desk.screens.lights.look();
                        }
                        send(socket, &desktop(&now)).await?;
                    }
                    if std::mem::take(&mut lights_due) {
                        let now = lights.borrow_and_update().clone();
                        send_lights(socket, &sent_lights, &now).await?;
                        // Their names among the choices.
                        faders_due |= sent_lights.len() != now.len();
                        sent_lights = now;
                    }
                    let city = settings.borrow().bar.city.clone();
                    if sent_city.as_ref() != Some(&city) {
                        send(socket, &ToDeck::City { name: &city }).await?;
                        sent_city = Some(city);
                    }
                    if std::mem::take(&mut links_due) {
                        let now = links.borrow_and_update().clone();
                        let old = (!std::mem::take(&mut links_all)).then_some(&sent_links);
                        self.send_links(socket, old, &now).await?;
                        self.send_panel(socket, old, &now).await?;
                        // Names of the lights on the faders.
                        faders_due |= sent_links.entities.len() != now.entities.len();
                        sent_links = now;
                    }
                    if std::mem::take(&mut now_due) {
                        let (now, alts) = (now.borrow_and_update().clone(), alts.borrow_and_update().clone());
                        send_now(socket, &now, &alts).await?;
                    }
                    if std::mem::take(&mut audio_due) {
                        let now = audio.borrow_and_update().clone();
                        send_audio(socket, sent.as_ref(), &now, self.studio).await?;
                        sent = Some(now);
                    }
                    if std::mem::take(&mut live_due) {
                        let now = live.borrow_and_update().clone();
                        self.send_live(socket, &sent_live, &now).await?;
                        sent_live = now;
                    }
                    if std::mem::take(&mut requests_due) {
                        let list = requests.borrow_and_update().clone();
                        send(socket, &ToDeck::Pairing { list }).await?;
                    }
                    let faders_changed = std::mem::take(&mut faders_due);
                    let choices: Vec<_> = self.choices.iter().cloned().chain(view::light_choices(&sent_lights)).chain(view::home_choices(sent_links.entities.values())).collect();
                    if faders_changed && !self.studio {
                        let faders = view::mixer(&settings.borrow_and_update().faders, &choices);
                        send(socket, &ToDeck::Mixer { faders }).await?;
                    }
                    if faders_changed && self.studio {
                        let status = faders.borrow_and_update().clone();
                        let (assigned, flipped) = {
                            let now = settings.borrow_and_update();
                            (now.faders.clone(), now.faders_flipped)
                        };
                        let list = assigned.iter().enumerate().map(|(i, target)| FaderView {
                            target,
                            v: status.positions.get(i).copied().flatten(),
                        });
                        send(socket, &ToDeck::Faders {
                            link: match status.link {
                                Link::Off => "off",
                                Link::Missing => "missing",
                                Link::Busy => "busy",
                                Link::Connected => "connected",
                            },
                            firmware: &status.firmware,
                            calibrating: status.calibrating,
                            bundled: nexus_faders::flash::version(),
                            flash: status.flash.as_ref(),
                            faders: list.collect(),
                            flipped,
                            choices: &choices,
                        }).await?;
                    }
                    next = Instant::now() + if self.studio { PACE_HERE } else { PACE };
                }
                _ = beat.tick() => {
                    if heard.elapsed() > SILENCE_MAX { return Ok(()); }
                    send(socket, &ToDeck::Alive).await?;
                    give(socket, Message::Ping(Default::default())).await?;
                }
                message = socket.recv() => {
                    let Some(message) = message else { return Ok(()) };
                    heard = Instant::now();
                    match message? {
                        Message::Text(text) => match serde_json::from_str(&text) {
                            Ok(message) => {
                                if let Err(text) = self.act(message) {
                                    send(socket, &ToDeck::Error { text }).await?;
                                }
                                links_due |= self.panel_due;
                            }
                            Err(e) => tracing::debug!("message ignored: {e}"),
                        },
                        Message::Close(_) => return Ok(()),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Reads the configuration again and sends the pages. `false` if it can't.
    async fn load(&mut self, socket: &mut WebSocket) -> Result<bool, axum::Error> {
        let loaded = self
            .app
            .desk
            .config()
            .and_then(|c| Ok((view::pages(&c, self.studio)?, c)));
        let (views, config) = match loaded {
            Ok(loaded) => loaded,
            Err(e) => {
                tracing::error!("{e}");
                let text = tr!("The PC can't read the configuration").to_owned();
                send(socket, &ToDeck::Error { text }).await?;
                return Ok(false);
            }
        };
        let sent: BTreeSet<String> = views.iter().map(|v| v.name.clone()).collect();
        let inside = views.iter().flat_map(|v| &v.grid.items);
        let all = inside.flat_map(|i| i.folder.iter().flat_map(|f| &f.items).chain([i]));
        let all: Vec<_> = all.collect();
        let light = |t: &String| t.starts_with(LIGHT);
        let faders = self.app.desk.settings().borrow().faders.iter().any(light);
        self.lights =
            self.studio || faders || all.iter().any(|i| i.target.as_ref().is_some_and(light));
        self.asks = all.iter().any(|i| i.kind == "ask");
        self.points = all.iter().any(|i| i.kind == "touchpad");
        self.dictates = all.iter().any(|i| i.kind == "dictate");
        self.hears = all.iter().any(|i| i.kind == "dictate" && !i.extra.by_phone);
        if !self.hears {
            self.hearing = None;
        }
        self.obs = all.iter().filter_map(|i| i.extra.obs.clone()).collect();
        self.layout += 1;
        let message = ToDeck::Layout {
            n: self.layout,
            build: crate::ui_build(),
            active: &config.active_page,
            files: self.files.clone(),
            pages: views,
        };
        send(socket, &message).await?;
        let pages = config.pages().map_err(axum::Error::new)?;
        let pages = pages.into_iter().filter(|(n, _)| sent.contains(*n));
        self.pages = pages.map(|(n, p)| (n.to_owned(), p)).collect();
        self.walls = nexus_core::wallpaper_folders(&config);
        self.aliases = view::Aliases::of(&config);
        self.choices = view::choices(&config);
        // The indexes may have changed: an earlier confirmation or list no longer holds.
        self.asked = None;
        self.listed = None;
        Ok(true)
    }

    fn list(&self, source: Source) -> Result<(), String> {
        let (app, done) = (self.app.clone(), self.done.clone());
        let folder = match &source {
            Source::Walls { wall } => Some(
                self.walls
                    .get(*wall)
                    .cloned()
                    .ok_or(tr!("Wallpaper not found"))?,
            ),
            Source::Spotify { .. } => None,
        };
        tokio::spawn(async move {
            let found = match (&source, folder) {
                (Source::Spotify { tab }, _) => app.cards(*tab).await,
                (_, folder) => {
                    let (extras, folder) = (app.desk.extras.clone(), folder.unwrap_or_default());
                    tokio::task::spawn_blocking(move || {
                        let (names, items) = extras
                            .gallery(&folder)
                            .into_iter()
                            .map(|(name, id)| {
                                (
                                    name,
                                    ListItem {
                                        name: String::new(),
                                        detail: String::new(),
                                        image: Some(id),
                                    },
                                )
                            })
                            .unzip();
                        (items, Listed::Walls(folder, names))
                    })
                    .await
                    .map_err(|e| e.to_string())
                }
            };
            let _ = done.send(Outcome::List(source, found));
        });
        Ok(())
    }

    fn pick(&self, n: usize, queue: bool) {
        match &self.listed {
            Some(Listed::Walls(folder, names)) => {
                if let Some(name) = names.get(n) {
                    self.app.desk.extras.wallpaper(folder, name);
                }
            }
            Some(Listed::Cards(cards)) => {
                let Some(card) = cards.get(n).cloned() else {
                    return;
                };
                let (app, done) = (self.app.clone(), self.done.clone());
                tokio::spawn(async move {
                    let links = &app.desk.links;
                    if !queue && links.spotify_closed() {
                        let text = tr!("Opening Spotify on the PC…").into();
                        let _ = done.send(Outcome::Said(text));
                    }
                    let result = if queue {
                        links.spotify_queue(&card.uri).await
                    } else {
                        links.spotify_play(&card.uri, card.context.as_deref()).await
                    };
                    if let Err(e) = result {
                        tracing::warn!("Spotify from the deck: {e}");
                        let _ = done.send(Outcome::Failed(e.to_string()));
                    }
                });
            }
            None => {}
        }
    }

    /// The controls of the open item, when they change.
    async fn send_panel(
        &mut self,
        socket: &mut WebSocket,
        old: Option<&Links>,
        now: &Links,
    ) -> Result<(), axum::Error> {
        let fresh = std::mem::take(&mut self.panel_due);
        let Some(entity) = self.panel.as_ref().and_then(|id| now.entities.get(id)) else {
            return Ok(());
        };
        if !fresh && old.and_then(|o| o.entities.get(&entity.id)) == Some(entity) {
            return Ok(());
        }
        let message = ToDeck::Panel {
            entity: &entity.id,
            name: &entity.name,
            text: entity.text(),
            risky: self.app.desk.links.home_risky(&entity.id),
            controls: &entity.controls,
        };
        send(socket, &message).await
    }

    /// Missing `old`: everything from scratch.
    async fn send_links(
        &self,
        socket: &mut WebSocket,
        old: Option<&Links>,
        now: &Links,
    ) -> Result<(), axum::Error> {
        if old.is_none_or(|o| o.entities != now.entities) {
            let view = |e: &'_ nexus_links::Entity| (e.text(), e.on(), e.available());
            let list = now.entities.values().map(|e| {
                let (text, on, ok) = view(e);
                EntityView {
                    id: &e.id,
                    text,
                    on,
                    ok,
                    panel: !e.controls.is_empty(),
                    color: e.color,
                    live: self.app.camera_path(e),
                }
            });
            send(
                socket,
                &ToDeck::Home {
                    list: list.collect(),
                },
            )
            .await?;
            for e in now.entities.values() {
                let before = old.and_then(|o| o.entities.get(&e.id));
                if e.level.is_some() && before != Some(e) {
                    let id = format!("{HOME}{}", e.id);
                    let m = !e.on() && e.id.starts_with("light.");
                    send(
                        socket,
                        &ToDeck::Vol {
                            id: &id,
                            v: e.level,
                            m,
                            on: e.available(),
                            ask: self.app.desk.links.home_risky(&e.id),
                        },
                    )
                    .await?;
                }
            }
        }
        if old.is_none_or(|o| o.obs_state != now.obs_state) {
            let on = self
                .obs
                .iter()
                .filter(|c| now.obs_state.on(c))
                .map(String::as_str)
                .collect();
            send(socket, &ToDeck::Obs { on }).await?;
        }
        if old.is_none_or(|o| o.weather != now.weather) {
            send(socket, &ToDeck::Weather { list: &now.weather }).await?;
        }
        if old.is_none_or(|o| o.events != now.events) {
            send(socket, &ToDeck::Agenda { list: &now.events }).await?;
        }
        if old.is_none_or(|o| o.lyrics != now.lyrics) {
            let song = now.lyrics.as_deref();
            send(socket, &ToDeck::Lyrics { song }).await?;
        }
        if old.is_none_or(|o| o.printers != now.printers) {
            let list = &now.printers;
            send(socket, &ToDeck::Printers { list }).await?;
        }
        if old.is_none_or(|o| (o.spotify.is_some(), o.liked) != (now.spotify.is_some(), now.liked))
        {
            send(
                socket,
                &ToDeck::Spotify {
                    on: now.spotify.is_some(),
                    liked: now.liked,
                },
            )
            .await?;
        }
        Ok(())
    }

    fn act(&mut self, message: FromDeck) -> Result<(), String> {
        let desk = &self.app.desk;
        let saved = |r: Result<(), ConfigError>| {
            r.map_err(|e| {
                tracing::error!("{e}");
                tr!("Can't save the settings").to_owned()
            })
        };
        match message {
            FromDeck::Press(tap) => return self.press(tap).map_err(|e| e.to_string()),
            FromDeck::Vol { id, v } => {
                if !desk.set_level(&id, v, false) && self.again((id.clone(), Value::Null, v.into()))
                {
                    self.app.desk.set_level(&id, v, true);
                }
            }
            FromDeck::Mute { id } => {
                let (app, done) = (self.app.clone(), self.done.clone());
                tokio::spawn(async move {
                    if let Err(e) = app.desk.toggle(&id).await {
                        let _ = done.send(Outcome::Failed(e.to_string()));
                    }
                });
            }
            FromDeck::Panel { entity } => {
                self.panel_due = entity.is_some();
                self.panel = entity;
            }
            FromDeck::Control { entity, key, value } => {
                if desk.links.home_risky(&entity)
                    && !self.again((entity.clone(), key.clone().into(), value.clone()))
                {
                    return Ok(());
                }
                let (app, done) = (self.app.clone(), self.done.clone());
                tokio::spawn(async move {
                    let links = &app.desk.links;
                    if let Err(e) = links.home_control(&entity, &key, &value).await {
                        let _ = done.send(Outcome::Failed(e.to_string()));
                    }
                });
            }
            FromDeck::Lights => desk.screens.lights.look(),
            // The phone goes from one to the next with its own button.
            FromDeck::Output { id } if self.studio => desk.audio.use_output(&id),
            FromDeck::Output { .. } => {}
            FromDeck::Wake => desk.screens.power.wake(),
            FromDeck::Ask { n, text, fresh } => self.ask(n, &text, fresh),
            FromDeck::Hush => self.answering.abort_all(),
            FromDeck::Write { text } => self.write(&text),
            FromDeck::Hear { n, tongue } => self.hear(n, &tongue),
            FromDeck::Lift => self.hearing = None,
            FromDeck::Got { id } => {
                if let Some(phone) = &self.taker {
                    self.app.bridge.told(phone, &id);
                }
            }
            FromDeck::Point { x, y } => self.touch([Hand::Move(near(x), near(y))]),
            FromDeck::Roll { x, y } => self.touch([Hand::Roll(near(x), near(y))]),
            FromDeck::Click { side, down } => {
                let side = match side {
                    Finger::Left => Side::Left,
                    Finger::Right => Side::Right,
                    Finger::Middle => Side::Middle,
                };
                match down {
                    Some(down) => self.touch([Hand::Button(side, down)]),
                    None => self.touch([Hand::Button(side, true), Hand::Button(side, false)]),
                }
            }
            FromDeck::Letters { text } => {
                let text = text.chars().filter(|c| !c.is_control() || *c == '\n');
                self.touch([Hand::Type(text.take(WRITE_MOST).collect())]);
            }
            FromDeck::Keys { keys } => self.touch([Hand::Keys(keys)]),
            FromDeck::List(source) => self.list(source)?,
            FromDeck::Pick { n, queue } => self.pick(n, queue),
            FromDeck::Groups { set, screen } => {
                let (app, done) = (self.app.clone(), self.done.clone());
                tokio::task::spawn_blocking(move || {
                    let _ = done.send(Outcome::Groups(crate::groups::look(&app.desk, set, screen)));
                });
            }
            FromDeck::Photo { set, screen, id } => {
                let (app, done) = (self.app.clone(), self.done.clone());
                tokio::task::spawn_blocking(move || {
                    if let Err(e) = crate::groups::show(&app.desk, &set, screen, &id) {
                        let _ = done.send(Outcome::Failed(e));
                    }
                });
            }
            FromDeck::Media { c } => desk.extras.media(match c {
                Player::Toggle => MediaCommand::Toggle,
                Player::Next => MediaCommand::Next,
                Player::Previous => MediaCommand::Previous,
            }),
            FromDeck::Hello { .. } | FromDeck::Proof { .. } => {}
            _ if !self.studio => return Err(tr!("Can only be changed from the PC").into()),
            FromDeck::Assign { fader, target } => return saved(desk.assign(fader, &target)),
            FromDeck::Pair { id, ok } => self.app.pairing.answer(id, ok),
            FromDeck::Awake { minutes } => return saved(desk.keep_awake(minutes)),
            FromDeck::Turn { screen, on } => return desk.turn_screen(&screen, on),
            FromDeck::Black { screen, on } => return saved(desk.set_black(&screen, on)),
            FromDeck::Turned => desk.screens.dark.look(),
            FromDeck::Count { n } => return saved(desk.set_count(n)),
            FromDeck::Flip { on } => return saved(desk.flip_faders(on)),
            FromDeck::Calibrate { step } => {
                self.calibrating = step == Step::Start;
                desk.faders.calibrate(match step {
                    Step::Start => Calibrate::Start,
                    Step::Finish => Calibrate::Finish,
                    Step::Cancel => Calibrate::Cancel,
                });
            }
        }
        Ok(())
    }

    fn touch<const N: usize>(&mut self, what: [Hand; N]) {
        if self.points {
            let made = || hand(self.app.clone(), self.done.clone());
            let hand = self.hand.get_or_insert_with(made);
            for what in what {
                let _ = hand.send(what);
            }
        }
    }

    fn write(&self, text: &str) {
        let text = one_line(text);
        if self.dictates && !text.is_empty() {
            let _ = self.writing.send(text);
        }
    }

    fn hear(&mut self, n: u32, tongue: &str) {
        self.hearing = None;
        if !self.hears {
            return;
        }
        let audio = self.app.desk.audio.subscribe();
        if audio.borrow().channels.get(MIC).is_some_and(|m| m.muted) {
            let why = tr!("The PC's microphone is muted").to_owned();
            let _ = self.done.send(Outcome::Heard(n, Heard::Failed(why)));
            return;
        }
        let done = self.done.clone();
        let tell = move |heard| {
            let _ = done.send(Outcome::Heard(n, heard));
        };
        self.hearing = Some((self.app.host.hear)(tongue, Box::new(tell)));
    }

    fn ask(&mut self, n: u32, text: &str, fresh: bool) {
        let text: String = text.trim().chars().take(QUESTION_MOST).collect();
        if !self.asks || text.is_empty() {
            return;
        }
        // One at a time.
        self.answering = JoinSet::new();
        {
            let mut talk = crate::ask::lock(&self.talk);
            if fresh {
                talk.clear();
            }
            // The one before had no answer.
            if talk.last().is_some_and(|t| t.mine) {
                talk.pop();
            }
            talk.push(Turn { mine: true, text });
        }
        let (app, done, talk) = (self.app.clone(), self.done.clone(), self.talk.clone());
        self.answering.spawn(async move {
            let tell = |said| {
                let _ = done.send(Outcome::Answer(n, said));
            };
            crate::ask::from_deck(&app, &talk, tell).await;
        });
    }

    /// Is it the second tap? The PC decides: a phone can't call itself already sure.
    fn again(&mut self, wanted: (String, Value, Value)) -> bool {
        let waited = match &self.moving {
            Some((asked, at)) if *asked == wanted => Some(at.elapsed()),
            _ => None,
        };
        // An accidental double tap doesn't confirm, but doesn't cancel either.
        if waited.is_some_and(|w| w < CONFIRM_FROM) {
            return false;
        }
        let sure = waited.is_some_and(|w| w <= CONFIRM_TO);
        self.moving = (!sure).then(|| (wanted, Instant::now()));
        sure
    }

    fn find(&self, page: &str, i: usize, sub: Option<usize>) -> Option<Button> {
        let page = self.pages.get(page)?;
        let button = page.buttons.get(i)?.clone()?;
        match sub {
            None => Some(button),
            Some(sub) => button.folder()?.buttons.get(sub)?.clone(),
        }
    }

    fn press(&mut self, tap: Tap) -> Result<(), ActionError> {
        if tap.layout.is_some_and(|n| n != self.layout) {
            // There may be another button in that place now.
            return Err(ActionError::Failed(
                tr!("the pages have just changed, tap again").into(),
            ));
        }
        let button = self
            .find(&tap.page, tap.i, tap.sub)
            .ok_or(ActionError::Unsupported)?;
        let waited = match &self.asked {
            Some((asked, at)) if *asked == tap => Some(at.elapsed()),
            _ => None,
        };
        if waited.is_some_and(|w| w < CONFIRM_FROM) {
            return Ok(());
        }
        let sure = waited.is_some_and(|w| w <= CONFIRM_TO);
        self.asked = None;
        tracing::info!(
            "button \"{}\" ({}){}",
            button.name,
            tap.page,
            if tap.hold { ", long press" } else { "" }
        );
        let (app, done) = (self.app.clone(), self.done.clone());
        tokio::spawn(async move {
            let id = format!("{}/{}/{:?}/{}", tap.page, tap.i, tap.sub, tap.hold);
            let result = app.desk.press(&id, &button, tap.hold, sure).await;
            if let Err(e) = &result {
                tracing::warn!("button \"{}\": {e}", button.name);
            }
            // If the deck has left there is nobody to tell any more.
            let _ = done.send(Outcome::Tap(tap, result));
        });
        Ok(())
    }

    /// Only the changed widgets.
    async fn send_live(
        &self,
        socket: &mut WebSocket,
        old: &Live,
        now: &Live,
    ) -> Result<(), axum::Error> {
        if old.stats != now.stats
            && let Some(s) = now.stats
        {
            let stats = ToDeck::Stats {
                cpu: s.cpu,
                ram: s.ram,
                gpu: s.gpu,
                gpu_temp: s.gpu_temp,
            };
            send(socket, &stats).await?;
        }
        if old.sensors != now.sensors {
            let list = &now.sensors;
            send(socket, &ToDeck::Sensors { list }).await?;
        }
        if old.media != now.media {
            let media = now.media.as_ref().map(|m| MediaView {
                title: &m.title,
                artist: &m.artist,
                playing: m.playing,
                cover: m.cover.as_deref(),
                accent: m.accent.as_deref(),
                second: m.second.as_deref(),
                time: m.time.map(|t| t.now()),
            });
            send(socket, &ToDeck::Media { media }).await?;
            let song = now.media.as_ref().map(|m| nexus_links::Song {
                title: m.title.clone(),
                artist: m.artist.clone(),
                length: m.time.map(|t| t.now().1),
            });
            self.app.desk.links.play(song);
        }
        if old.bin != now.bin {
            send(socket, &ToDeck::Bin { n: now.bin }).await?;
        }
        if old.radios != now.radios {
            let nexus_extras::Radios { wifi, bluetooth } = now.radios;
            send(socket, &ToDeck::Radios { wifi, bluetooth }).await?;
        }
        if old.batteries != now.batteries {
            let list = now.batteries.iter().map(|b| self.aliases.show(b)).collect();
            send(socket, &ToDeck::Batteries { list }).await?;
        }
        for (folder, wall) in &now.wallpapers {
            if old.wallpapers.get(folder) != Some(wall)
                && let Some(id) = self.walls.iter().position(|w| w == folder)
            {
                let (total, index, image) = (wall.total, wall.index, wall.image.as_deref());
                send(
                    socket,
                    &ToDeck::Wall {
                        id: id.to_string(),
                        total,
                        index,
                        image,
                    },
                )
                .await?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct ScreenView<'a> {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    image: Option<&'a str>,
    /// The picture covers all the screens: here a piece of it is seen.
    span: bool,
}

fn desktop(now: &nexus_screens::State) -> ToDeck<'_> {
    let places = || now.monitors.iter().map(|m| m.place);
    let x = places().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let y = places().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let all = now.shown.get("");
    let screens = now.monitors.iter().map(|m| ScreenView {
        x: m.place.x - x,
        y: m.place.y - y,
        w: m.place.w,
        h: m.place.h,
        image: all.or(now.shown.get(&m.id)).map(|s| s.id.as_str()),
        span: all.is_some(),
    });
    ToDeck::Desktop {
        set: now.set.as_deref(),
        w: places().map(|p| p.right() - x).fold(0.0, f64::max),
        h: places().map(|p| p.bottom() - y).fold(0.0, f64::max),
        screens: screens.collect(),
    }
}

async fn send_now(
    socket: &mut WebSocket,
    now: &Now,
    alts: &BTreeSet<String>,
) -> Result<(), axum::Error> {
    let game = now.game.as_ref().map(|g| GameView {
        title: &g.title,
        profile: &g.profile,
        cover: g.cover.as_deref(),
        elapsed: nexus_core::now_ms() - g.started,
    });
    let message = ToDeck::Now {
        running: &now.running,
        alts,
        page: now.page.as_deref(),
        game,
    };
    send(socket, &message).await
}

/// A monitor is a slider like the volumes.
async fn send_lights(
    socket: &mut WebSocket,
    old: &Levels,
    now: &Levels,
) -> Result<(), axum::Error> {
    // For all of them together, the first one speaks.
    let shown = |all: &Levels| -> HashMap<String, u8> {
        let first = all.values().min_by_key(|l| l.at).map(|l| l.level);
        let first = first.map(|l| (format!("{LIGHT}{ALL}"), l));
        let each = all.iter().map(|(id, l)| (format!("{LIGHT}{id}"), l.level));
        each.chain(first).collect()
    };
    let (old, now) = (shown(old), shown(now));
    for id in old.keys().filter(|id| !now.contains_key(*id)) {
        send(socket, &ToDeck::VolGone { id }).await?;
    }
    for (id, level) in now.iter().filter(|(id, l)| old.get(*id) != Some(l)) {
        let message = ToDeck::Vol {
            id,
            v: Some(*level),
            m: false,
            on: true,
            ask: false,
        };
        send(socket, &message).await?;
    }
    Ok(())
}

/// Sends only what changed since the last time. The volumes of the single apps are for the Studio
/// (`all`), not for the phone.
async fn send_audio(
    socket: &mut WebSocket,
    old: Option<&State>,
    now: &State,
    all: bool,
) -> Result<(), axum::Error> {
    let shown = |id: &str| all || !id.starts_with(APP);
    for id in old.iter().flat_map(|o| o.channels.keys()) {
        if shown(id) && !now.channels.contains_key(id) {
            send(socket, &ToDeck::VolGone { id }).await?;
        }
    }
    for (id, c) in &now.channels {
        if shown(id) && old.and_then(|o| o.channels.get(id)) != Some(c) {
            send(
                socket,
                &ToDeck::Vol {
                    id,
                    v: c.level,
                    m: c.muted,
                    on: c.active,
                    ask: false,
                },
            )
            .await?;
        }
    }
    let shown = |s: &State| {
        let outputs = all.then(|| s.outputs.clone());
        (s.output.clone(), s.mic.clone(), outputs)
    };
    if old.is_none_or(|o| shown(o) != shown(now)) {
        let names = ToDeck::Audio {
            output: now.output.as_deref(),
            mic: now.mic.as_deref(),
            outputs: all.then_some(&now.outputs),
        };
        send(socket, &names).await?;
    }
    Ok(())
}

impl App {
    /// Spotify's cards with the covers already prepared for the phone.
    async fn cards(&self, tab: Kind) -> Result<(Vec<ListItem>, Listed), String> {
        let links = &self.desk.links;
        let cards = links.spotify_cards(tab).await.map_err(|e| e.to_string())?;
        let images =
            futures_util::future::join_all(cards.iter().map(|c| self.picture(c.image.as_deref())))
                .await;
        let items = cards.iter().zip(images).map(|(c, image)| ListItem {
            name: c.name.clone(),
            detail: c.detail.clone(),
            image,
        });
        Ok((items.collect(), Listed::Cards(cards)))
    }

    async fn picture(&self, url: Option<&str>) -> Option<String> {
        let url = url?;
        let lock = || {
            self.pictures
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        let known = lock().get(url).cloned();
        if let Some(id) = known.filter(|id| self.desk.extras.image(id).is_some()) {
            return Some(id);
        }
        let data = self.desk.links.picture(url).await?;
        let extras = self.desk.extras.clone();
        let id = tokio::task::spawn_blocking(move || extras.picture(&data))
            .await
            .ok()??;
        let mut pictures = lock();
        // The old addresses are no longer needed: their picture is already gone.
        if pictures.len() > 400 {
            pictures.clear();
        }
        pictures.insert(url.to_owned(), id.clone());
        Some(id)
    }
}
