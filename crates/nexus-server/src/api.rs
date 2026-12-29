//! What the Studio needs. It answers only to this PC.

use crate::{App, Ask, access, view};
use axum::extract::{ConnectInfo, Path as UrlPath, Query, Request, State};
use axum::http::{StatusCode, header};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use nexus_apps::menu;
use nexus_config::{Button, ConfigError, Page, Volumes};
use nexus_core::Pressed;
use nexus_links::{Board, Command, Link, LinkError, Listed, Secret, Service};
use nexus_screens::MouseState;
use nexus_text::tr;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::PoisonError;

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .merge(crate::mcp::router())
        .merge(crate::ask::router())
        .route("/api/config", get(config).put(save))
        .route(
            "/api/backups",
            get(backups).post(restore).put(keep_now).delete(remove_copy),
        )
        .route("/api/button/test", post(try_button))
        .route("/api/export", post(export))
        .route("/api/import", post(import))
        .route("/api/choose/{kind}", post(pick))
        .route("/api/icons", get(icons))
        .route("/api/programs", get(programs))
        .route("/api/programs/icon", get(listed_icon))
        .route("/api/games", get(games))
        .route("/api/games/cover", get(game_cover))
        .route("/api/icon", post(program_icon))
        .route("/api/links", get(links).put(secrets))
        .route("/api/links/test", post(test_link))
        .route("/api/links/open", post(open_link))
        .route("/api/guide", post(guide))
        .route("/api/calendars", put(set_calendars).post(read_calendars))
        .route("/api/calendars/home", get(home_calendars))
        .route("/api/phone/screen", post(phone_screen))
        .route("/api/entities", get(entities))
        .route("/api/dashboards", get(boards))
        .route("/api/sensors", get(sensors))
        .route("/api/printers", get(printers))
        .route("/api/entities/{id}/commands", get(commands))
        .route("/api/pico", post(pico))
        .route("/api/screens", get(screens).put(set_screens))
        .route("/api/screens/next", post(next_wallpaper))
        .route("/api/screens/photos", get(photos))
        .route("/api/screens/preview", get(preview))
        .route("/api/screens/show", post(show_photo))
        .route("/api/bar", get(bar).put(set_bar))
        .route("/api/take", post(take))
        .route("/api/texts", get(texts).put(set_texts))
        .route("/api/scenes", get(scenes).put(set_scenes))
        .route("/api/scenes/now", get(scene_now))
        .route("/api/scenes/start", post(start_scene))
        .route("/api/scenes/back", post(scene_back))
        .route("/api/widgets", get(widgets).put(set_widgets))
        .route("/api/fonts", get(fonts))
        .route("/api/widgets/{id}/text", put(write_note))
        .route("/api/bar/pins", put(set_pins))
        .route("/api/bar/icons", put(set_icons))
        .route("/api/bar/icon", get(pin_icon))
        .route("/api/spotify", post(spotify_login).delete(spotify_logout))
        .route("/spotify/callback", get(spotify_back))
        .route("/api/update", axum::routing::post(update))
        .route("/api/system", put(system).get(system_now))
        .route("/api/system/restart", post(restart))
        .route("/api/system/folder", post(open_folder))
        .route(
            "/api/hours",
            get(crate::hours::look)
                .put(crate::hours::set)
                .delete(crate::hours::clear),
        )
        .route("/api/hours/icon", get(crate::hours::icon))
        .route("/api/theme", get(themes).put(set_theme))
        .route("/api/sound", get(sound).put(set_sound))
        .route("/api/phone/qr.svg", get(phone_code))
        .route("/api/phone/forget", post(forget_phones))
        .route("/api/phone/name", post(name_phone))
        .route("/api/phone/send", post(crate::bridge::send))
        .route("/api/phone/share", get(share_now).post(open_received))
        .layer(axum::middleware::from_fn(only_here))
        // A configuration with many pages would exceed the usual 2 MB limit only by mistake.
        .layer(axum::extract::DefaultBodyLimit::max(8 << 20))
}

async fn only_here(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if !access::local(peer) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

/// Error already written for the user.
pub(crate) struct Oops(StatusCode, pub String);

impl IntoResponse for Oops {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

impl From<ConfigError> for Oops {
    fn from(e: ConfigError) -> Self {
        let code = match e {
            ConfigError::Stale => StatusCode::CONFLICT,
            _ => StatusCode::BAD_REQUEST,
        };
        Self(code, e.to_string())
    }
}

impl From<LinkError> for Oops {
    fn from(e: LinkError) -> Self {
        Self(StatusCode::BAD_GATEWAY, e.0)
    }
}

pub(crate) fn oops(text: impl ToString) -> Oops {
    Oops(StatusCode::BAD_REQUEST, text.to_string())
}

pub(crate) type Answer = Result<Json<Value>, Oops>;
pub(crate) type Shared = State<Arc<App>>;

/// Work that waits for the disk or the user.
pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Oops> {
    tokio::task::spawn_blocking(work).await.map_err(oops)
}

async fn config(State(app): Shared) -> Answer {
    let (mut config, revision) = app.desk.raw_config()?;
    let views = view::pages(&app.desk.config()?, true)?;
    // A JavaScript object always puts names made only of digits first: the order travels
    // separately.
    if let Some(pages) = config["pages"].as_object() {
        let order: Vec<_> = pages.keys().cloned().collect();
        config[ORDER] = json!(order);
    }
    Ok(Json(
        json!({ "config": config, "revision": revision, "views": views }),
    ))
}

#[derive(Deserialize)]
struct Save {
    config: Value,
    revision: String,
}

/// The order of the pages, only between here and the Studio: in the file it's the order they are
/// written in.
const ORDER: &str = "page_order";

fn in_order(config: &mut Value) {
    let order = config
        .as_object_mut()
        .and_then(|c| c.shift_remove(ORDER))
        .unwrap_or_default();
    let (Some(order), Some(pages)) = (order.as_array(), config["pages"].as_object_mut()) else {
        return;
    };
    let mut sorted = serde_json::Map::new();
    for name in order.iter().filter_map(Value::as_str) {
        if let Some(page) = pages.shift_remove(name) {
            sorted.insert(name.to_owned(), page);
        }
    }
    sorted.append(pages);
    *pages = sorted;
}

async fn save(State(app): Shared, Json(mut new): Json<Save>) -> Answer {
    in_order(&mut new.config);
    blocking(move || {
        let (config, revision) = app.desk.save_config(&new.config, &new.revision)?;
        Ok(Json(
            json!({ "revision": revision, "views": view::pages(&config, true)? }),
        ))
    })
    .await?
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Touch {
    Tap,
    Hold,
    /// The second action of a button that alternates two.
    Second,
}

#[derive(Deserialize)]
struct Trial {
    page: String,
    i: usize,
    sub: Option<usize>,
    touch: Touch,
    /// Has already said yes to the confirmation.
    #[serde(default)]
    sure: bool,
    /// The right window is in front: typing is fine.
    #[serde(default)]
    ready: bool,
}

/// Presses a button from the Studio. The alternation between two actions on the decks doesn't
/// change.
async fn try_button(State(app): Shared, Json(new): Json<Trial>) -> Answer {
    let config = app.desk.config()?;
    let page = config
        .pages()?
        .into_iter()
        .find(|(name, _)| *name == new.page);
    let place = |page: Page, i: usize| page.buttons.into_iter().nth(i).flatten();
    let mut button = page
        .and_then(|(_, page)| place(page, new.i))
        .and_then(|b| match new.sub {
            Some(sub) => place(b.folder()?, sub),
            None => Some(b),
        })
        .ok_or_else(|| oops(tr!("This button no longer exists")))?;
    let other = button.extra.remove("altAction");
    let hold = matches!(new.touch, Touch::Hold);
    if matches!(new.touch, Touch::Second) {
        let name = std::mem::take(&mut button.name);
        button = other
            .as_ref()
            .and_then(Button::step)
            .ok_or_else(|| oops(tr!("This button has no second action")))?;
        button.name = name;
    }
    let step = if hold {
        button.extra.get("holdAction").and_then(Button::step)
    } else {
        Some(button.clone()).filter(|b| b.element_type == "button")
    };
    if let Some(Ok(action)) = step.as_ref().map(nexus_actions::plan) {
        let asked = step.is_some_and(|s| s.extra.get("confirm") == Some(&Value::Bool(true)));
        if (action.needs_confirm() || asked) && !new.sure {
            return Ok(Json(json!({ "now": "confirm" })));
        }
        if action.types() && !new.ready {
            return Ok(Json(json!({ "now": "types" })));
        }
    }
    tracing::info!("testing button \"{}\" ({})", button.name, new.page);
    let id = format!("test {}/{}/{:?}", new.page, new.i, new.sub);
    let done = app.desk.press(&id, &button, hold, new.sure).await;
    Ok(Json(match done.map_err(oops)? {
        Pressed::Done => json!({ "now": "done" }),
        Pressed::Confirm => json!({ "now": "confirm" }),
        Pressed::Page(page) => json!({ "now": "page", "page": page }),
        Pressed::Said(text) => json!({ "now": "done", "text": text }),
        Pressed::SpotifyList => {
            json!({ "now": "done", "text": tr!("The phone opens the list of what to listen to.") })
        }
    }))
}

async fn backups(State(app): Shared) -> Answer {
    blocking(move || Ok(Json(json!(app.desk.history())))).await?
}

async fn keep_now(State(app): Shared) -> Answer {
    Ok(Json(json!({ "new": app.desk.keep_now()? })))
}

async fn remove_copy(State(app): Shared, Json(Name { name }): Json<Name>) -> Answer {
    app.desk.remove_copy(&name)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct Name {
    name: String,
}

async fn restore(State(app): Shared, Json(Name { name }): Json<Name>) -> Answer {
    app.desk.restore(&name)?;
    Ok(Json(json!({})))
}

/// Windows dialog to choose a file. `None`: canceled.
async fn dialog(
    title: &str,
    filter: Option<Kind>,
    ask: impl FnOnce(rfd::FileDialog) -> Option<PathBuf> + Send + 'static,
) -> Result<Option<PathBuf>, Oops> {
    let title = title.to_owned();
    blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some((name, kinds)) = filter {
            dialog = dialog.add_filter(name, kinds);
        }
        ask(dialog)
    })
    .await
}

pub(crate) async fn choose_files() -> Result<Option<Vec<PathBuf>>, Oops> {
    let title = tr!("Choose what to send to the phone").to_owned();
    blocking(move || rfd::FileDialog::new().set_title(title).pick_files()).await
}

type Kind = (&'static str, &'static [&'static str]);

fn json_file() -> Option<Kind> {
    Some((tr!("Nexus configuration"), &["json"]))
}

fn pictures_only() -> Option<Kind> {
    Some((tr!("Pictures"), &["png", "jpg", "jpeg", "webp", "bmp"]))
}

/// Those that Windows also accepts as a wallpaper.
fn photos_only() -> Option<Kind> {
    Some((tr!("Pictures"), &["png", "jpg", "jpeg", "bmp"]))
}

fn programs_only() -> Option<Kind> {
    Some((tr!("Programs"), &["exe", "lnk", "bat", "cmd"]))
}

/// The current configuration, or the given backup.
async fn export(State(app): Shared, copy: Option<Json<Name>>) -> Answer {
    let text = match copy {
        Some(Json(Name { name })) => app.desk.read_copy(&name)?,
        None => serde_json::to_string_pretty(&app.desk.raw_config()?.0).map_err(oops)?,
    };
    let to = dialog(tr!("Export the configuration"), json_file(), |d| {
        d.set_file_name("nexus.json").save_file()
    })
    .await?;
    let Some(to) = to else {
        return Ok(Json(json!({ "done": false })));
    };
    std::fs::write(to, text).map_err(|_| oops(tr!("Can't write that file")))?;
    Ok(Json(json!({ "done": true })))
}

async fn import(State(app): Shared) -> Answer {
    let Some(from) = dialog(tr!("Import a configuration"), json_file(), |d| {
        d.pick_file()
    })
    .await?
    else {
        return Ok(Json(json!({ "done": false })));
    };
    let text = std::fs::read_to_string(from).map_err(|_| oops(tr!("Can't read that file")))?;
    let new: Value =
        serde_json::from_str(&text).map_err(|_| oops(tr!("That file is not a configuration")))?;
    let (_, revision) = app.desk.raw_config()?;
    app.desk.save_config(&new, &revision)?;
    Ok(Json(json!({ "done": true })))
}

async fn pick(State(app): Shared, UrlPath(kind): UrlPath<String>) -> Answer {
    let file = match kind.as_str() {
        "icon" => dialog(tr!("Choose an icon"), pictures_only(), |d| d.pick_file()).await?,
        "background" => {
            dialog(tr!("Choose a wallpaper"), pictures_only(), |d| {
                d.pick_file()
            })
            .await?
        }
        "picture" => dialog(tr!("Choose a picture"), photos_only(), |d| d.pick_file()).await?,
        "program" => dialog(tr!("Choose a program"), programs_only(), |d| d.pick_file()).await?,
        "folder" => dialog(tr!("Choose a folder"), None, |d| d.pick_folder()).await?,
        _ => return Err(oops("Unknown kind")),
    };
    let Some(file) = file else {
        return Ok(Json(json!({ "path": null })));
    };
    let path = match kind.as_str() {
        "icon" | "background" => {
            blocking(move || copy_picture(&app, &file, kind == "background")).await??
        }
        _ => file.display().to_string(),
    };
    Ok(Json(json!({ "path": path })))
}

/// Copies a picture among Nexus' own, already the right size for the phone.
fn copy_picture(app: &App, file: &Path, background: bool) -> Result<String, Oops> {
    let image = image::open(file).map_err(|_| oops(tr!("This picture won't open")))?;
    let (folder, url, side) = if background {
        ("backgrounds", "/user-bg", 1600)
    } else {
        ("icons", "/user-icons", 256)
    };
    let small = if image.width().max(image.height()) > side {
        image.resize(side, side, image::imageops::FilterType::Lanczos3)
    } else {
        image
    };
    let name = format!(
        "{}.{}",
        crate::access::new_key().map_err(oops)?,
        if background { "jpg" } else { "png" }
    );
    let folder = app.desk.folder(folder);
    std::fs::create_dir_all(&folder).map_err(oops)?;
    let saved = if background {
        small.into_rgb8().save(folder.join(&name))
    } else {
        small.save(folder.join(&name))
    };
    saved.map_err(oops)?;
    Ok(format!("{url}/{name}"))
}

/// The pictures already among Nexus' icons.
async fn icons(State(app): Shared) -> Result<Json<Vec<String>>, Oops> {
    let root = app.desk.folder("icons");
    blocking(move || {
        let mut found = Vec::new();
        let mut todo = vec![root.clone()];
        while let Some(folder) = todo.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    todo.push(path);
                } else if let Ok(inside) = path.strip_prefix(&root) {
                    let inside = inside.to_string_lossy().replace('\\', "/");
                    if access::safe_icon_path(&inside).is_some() {
                        found.push(format!("/user-icons/{inside}"));
                    }
                }
            }
        }
        found.sort();
        Json(found)
    })
    .await
}

async fn programs(State(app): Shared) -> Answer {
    let all = all_programs(&app).await?;
    let paths = all.iter().filter_map(|p| p["path"].as_str());
    *app.programs.lock().unwrap_or_else(PoisonError::into_inner) =
        paths.map(str::to_owned).collect();
    Ok(Json(json!(all)))
}

/// The installed apps and games, by name.
pub(crate) async fn all_programs(app: &App) -> Result<Vec<Value>, Oops> {
    let library = app.desk.apps.subscribe().borrow().library.clone();
    let games = library.iter().map(|(exe, g)| {
        json!({ "name": g.title, "exe": exe, "path": format!("steam://rungameid/{}", g.id), "game": true })
    });
    let mut all: Vec<Value> = games.collect();
    all.extend(
        blocking(menu::programs)
            .await?
            .into_iter()
            .map(|p| json!({ "name": p.name, "exe": p.exe, "path": p.path, "game": false })),
    );
    let store = blocking(nexus_bar::start::from_store).await?;
    let known: std::collections::HashSet<String> = all
        .iter()
        .filter_map(|p| p["exe"].as_str().map(str::to_owned))
        .collect();
    all.extend(
        store
            .into_iter()
            .filter(|a| !known.contains(&a.exe))
            .map(|a| json!({ "name": a.name, "exe": a.exe, "path": a.path, "game": false })),
    );
    // The games stay first.
    let order = |p: &Value| p["name"].as_str().unwrap_or_default().to_lowercase();
    all.sort_by_key(|p| (p["game"] != true, order(p)));
    Ok(all)
}

/// The icon of one of the programs above.
async fn listed_icon(
    State(app): Shared,
    Query(IconOf { path }): Query<IconOf>,
) -> Result<Response, Oops> {
    let path = path.to_string_lossy().into_owned();
    let listed = app
        .programs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .contains(&path);
    if !listed {
        return Err(oops(tr!("Program not found")));
    }
    let png = blocking(move || nexus_bar::icon_file(&path)).await?;
    let png = png.ok_or_else(|| oops(tr!("This program has no icon")))?;
    let headers = [
        (axum::http::header::CONTENT_TYPE, "image/png"),
        (axum::http::header::CACHE_CONTROL, "private, max-age=3600"),
    ];
    Ok((headers, png).into_response())
}

/// The installed Steam games.
async fn games(State(app): Shared) -> Json<Value> {
    let library = app.desk.apps.subscribe().borrow().library.clone();
    let games = library
        .iter()
        .map(|(exe, g)| json!({ "exe": exe, "title": g.title, "cover": g.cover.is_some() }));
    Json(games.collect())
}

#[derive(Deserialize)]
struct CoverOf {
    exe: String,
}

/// The cover Steam already has on the PC, as it is.
async fn game_cover(
    State(app): Shared,
    Query(CoverOf { exe }): Query<CoverOf>,
) -> Result<Response, Oops> {
    let library = app.desk.apps.subscribe().borrow().library.clone();
    let file = library.get(&exe).and_then(|g| g.cover.clone());
    let file = file.ok_or_else(|| oops(tr!("This game has no cover")))?;
    let data = tokio::fs::read(file)
        .await
        .map_err(|_| oops(tr!("Can't read the cover")))?;
    let headers = [
        (axum::http::header::CONTENT_TYPE, "image/jpeg"),
        (axum::http::header::CACHE_CONTROL, "private, max-age=3600"),
    ];
    Ok((headers, data).into_response())
}

#[derive(Deserialize)]
struct IconOf {
    path: PathBuf,
}

/// Extracts a program's icon and puts it among Nexus' own.
async fn program_icon(State(app): Shared, Json(IconOf { path }): Json<IconOf>) -> Answer {
    let icon = blocking(move || icon_of(&app, &path)).await??;
    Ok(Json(json!({ "icon": icon })))
}

pub(crate) fn icon_of(app: &App, path: &Path) -> Result<String, Oops> {
    if !path.is_file() {
        return Err(oops(tr!("Program not found")));
    }
    let (w, h, points) = menu::icon(path).ok_or_else(|| oops(tr!("This program has no icon")))?;
    let picture =
        image::RgbaImage::from_raw(w, h, points).ok_or_else(|| oops(tr!("Invalid icon")))?;
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let stem: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    // Many different programs are called "launcher.exe": where they are counts in the name too.
    let place = path.to_string_lossy().to_lowercase();
    let name = format!("{stem}-{}.png", nexus_config::store::revision(&place));
    let folder = app.desk.folder("icons").join("apps");
    std::fs::create_dir_all(&folder).map_err(oops)?;
    picture.save(folder.join(&name)).map_err(oops)?;
    Ok(format!("/user-icons/apps/{name}"))
}

async fn screens(State(app): Shared) -> Json<Value> {
    let now = app.desk.screens.state();
    let area = |a: nexus_screens::Area| json!({ "x": a.x, "y": a.y, "w": a.w, "h": a.h });
    let monitors = now.monitors.iter().map(|m| {
        json!({
            "id": m.id, "name": m.name, "primary": m.primary,
            "area": area(m.area), "place": m.place, "guessed": m.guessed, "panel": m.panel,
        })
    });
    let mouse = match now.mouse {
        MouseState::Off => "off",
        MouseState::On => "on",
        MouseState::Game => "game",
        MouseState::OneScreen => "one",
        MouseState::Failed => "failed",
    };
    let shown: HashMap<_, _> = now.shown.iter().map(|(k, s)| (k, &s.file)).collect();
    let (settings, revision) = app.desk.screen_settings();
    Json(json!({
        "settings": settings, "revision": revision,
        "monitors": monitors.collect::<Vec<_>>(),
        "mouse": mouse, "shown": shown, "error": now.error,
        "desks": nexus_bar::desks::look().names,
    }))
}

/// The bar and the screens it can be on.
async fn bar(State(app): Shared) -> Json<Value> {
    let bar = app.desk.settings().borrow().bar.clone();
    let monitors = app.desk.screens.state().monitors;
    let monitors = monitors.iter().map(|m| {
        json!({
            "id": m.id, "name": m.name, "primary": m.primary, "place": m.place,
            "wide": f64::from(m.area.w) / f64::from(m.area.h.max(1)),
            "usual": nexus_config::snap::usual(m.area.w, m.area.h),
        })
    });
    Json(json!({
        "bar": bar, "monitors": monitors.collect::<Vec<_>>(),
        "layouts": nexus_config::snap::ready(),
    }))
}

async fn widgets(State(app): Shared) -> Json<Value> {
    let widgets = app.desk.settings().borrow().widgets.clone();
    let monitors = app.desk.screens.state().monitors;
    let monitors = monitors.iter().map(|m| {
        json!({
            "id": m.id, "name": m.name, "primary": m.primary, "place": m.place,
            // In points, as the widgets are drawn.
            "w": f64::from(m.area.w) / m.scale.max(0.5), "h": f64::from(m.area.h) / m.scale.max(0.5),
        })
    });
    Json(json!({ "widgets": widgets, "monitors": monitors.collect::<Vec<_>>() }))
}

async fn fonts() -> Result<Json<Vec<String>>, Oops> {
    blocking(|| Json(nexus_screens::fonts())).await
}

async fn set_widgets(State(app): Shared, Json(new): Json<Vec<nexus_config::Widget>>) -> Answer {
    blocking(move || {
        app.desk.set_widgets(new)?;
        Ok(Json(json!({})))
    })
    .await?
}

#[derive(Deserialize)]
struct Note {
    text: String,
}

async fn write_note(
    State(app): Shared,
    UrlPath(id): UrlPath<String>,
    Json(new): Json<Note>,
) -> Answer {
    blocking(move || {
        app.desk.write_note(&id, &new.text)?;
        Ok(Json(json!({})))
    })
    .await?
}

async fn set_bar(State(app): Shared, Json(new): Json<nexus_config::Bar>) -> Answer {
    blocking(move || {
        app.desk.set_bar(new)?;
        Ok(Json(json!({})))
    })
    .await?
}

/// The icon of a pinned app, for the bar in the Studio.
async fn pin_icon(State(app): Shared, Query(IconOf { path }): Query<IconOf>) -> Answer {
    let path = path.to_string_lossy().into_owned();
    let pinned = |b: &nexus_config::Bar| b.pins.iter().any(|p| p.path == path);
    if !pinned(&app.desk.settings().borrow().bar) {
        return Err(oops(tr!("Program not found")));
    }
    blocking(move || Ok(Json(json!({ "icon": nexus_bar::icon(&path) })))).await?
}

async fn set_icons(State(app): Shared, Json(new): Json<Vec<String>>) -> Answer {
    blocking(move || {
        app.desk.set_icons(new)?;
        Ok(Json(json!({})))
    })
    .await?
}

#[derive(Deserialize)]
struct Take {
    color: bool,
}

async fn take(State(app): Shared, Json(what): Json<Take>) -> Answer {
    let text = app.desk.take(what.color).await.map_err(oops)?;
    Ok(Json(json!({ "text": text })))
}

async fn texts(State(app): Shared) -> Answer {
    Ok(Json(json!(app.desk.settings().borrow().texts)))
}

async fn set_texts(State(app): Shared, Json(new): Json<Vec<nexus_config::Ready>>) -> Answer {
    blocking(move || {
        app.desk.set_texts(new)?;
        Ok(Json(json!(app.desk.settings().borrow().texts)))
    })
    .await?
}

/// The scenes, with what can be chosen for them.
async fn scenes(State(app): Shared) -> Answer {
    let scenes = app.desk.settings().borrow().scenes.clone();
    let outputs = app.desk.audio.subscribe().borrow().outputs.clone();
    Ok(Json(json!({ "scenes": scenes, "outputs": outputs })))
}

async fn set_scenes(State(app): Shared, Json(new): Json<Vec<nexus_config::Scene>>) -> Answer {
    blocking(move || {
        app.desk.set_scenes(new)?;
        Ok(Json(json!({})))
    })
    .await?
}

async fn scene_now(State(app): Shared) -> Answer {
    Ok(Json(json!(app.desk.scene_now().await.map_err(oops)?)))
}

#[derive(Deserialize)]
struct StartScene {
    id: String,
    /// One step of the last one, again.
    only: Option<usize>,
}

async fn start_scene(State(app): Shared, Json(what): Json<StartScene>) -> Answer {
    let done = app.desk.start_scene(&what.id, what.only).await;
    done.map_err(oops)?;
    Ok(Json(json!({})))
}

async fn scene_back(State(app): Shared) -> Answer {
    app.desk.scene_back().await.map_err(oops)?;
    Ok(Json(json!({})))
}

async fn set_pins(State(app): Shared, Json(new): Json<Vec<nexus_config::Pin>>) -> Answer {
    blocking(move || {
        app.desk.set_pins(new)?;
        Ok(Json(json!({})))
    })
    .await?
}

#[derive(Deserialize)]
struct Start {
    revision: Option<String>,
}

async fn set_screens(
    State(app): Shared,
    Query(start): Query<Start>,
    Json(new): Json<nexus_config::Screens>,
) -> Answer {
    if !new.places.values().all(nexus_config::Place::is_sane) {
        return Err(oops(tr!("Invalid screen size")));
    }
    if !new.panels.values().all(nexus_config::Panel::is_sane) {
        return Err(oops(tr!("The size must be between 5 and 200 inches")));
    }
    blocking(move || {
        app.desk.set_screens(new, start.revision.as_deref())?;
        Ok(Json(json!({ "revision": app.desk.screen_settings().1 })))
    })
    .await?
}

async fn next_wallpaper(State(app): Shared) -> Json<Value> {
    app.desk.screens.next_wallpaper();
    Json(json!({}))
}

#[derive(Deserialize)]
struct Source {
    set: String,
    key: String,
}

/// The photos of a source of a group.
async fn photos(State(app): Shared, Query(Source { set, key }): Query<Source>) -> Answer {
    let screens = app.desk.settings().borrow().screens.clone();
    let set = screens.sets.iter().find(|s| s.id == set);
    let source = set
        .and_then(|s| s.sources.get(&key))
        .ok_or_else(|| oops(tr!("This group has no pictures")))?;
    let source = PathBuf::from(source);
    let files = blocking(move || nexus_screens::photos(&source)).await?;
    Ok(Json(json!(files)))
}

#[derive(Deserialize)]
struct Photo {
    file: PathBuf,
}

/// A photo just big enough to place it. Only those of the groups: it's not a way to read the disk.
async fn preview(
    State(app): Shared,
    Query(Photo { file }): Query<Photo>,
) -> Result<Response, Oops> {
    let screens = app.desk.settings().borrow().screens.clone();
    let data = blocking(move || {
        let mut sources = screens.sets.iter().flat_map(|s| s.sources.values());
        if !sources.any(|s| nexus_screens::photos(Path::new(s)).contains(&file)) {
            return Err(oops(tr!("This picture is not in any group")));
        }
        nexus_screens::preview(&file).map_err(oops)
    })
    .await??;
    // The Studio puts it several times on the same page: it's prepared only once.
    let headers = [
        (axum::http::header::CONTENT_TYPE, "image/jpeg"),
        (axum::http::header::CACHE_CONTROL, "private, max-age=300"),
    ];
    Ok((headers, data).into_response())
}

#[derive(Deserialize)]
struct ShowPhoto {
    key: String,
    file: PathBuf,
}

async fn show_photo(
    State(app): Shared,
    Json(ShowPhoto { key, file }): Json<ShowPhoto>,
) -> Json<Value> {
    app.desk.screens.show(key, file);
    Json(json!({}))
}

#[derive(Deserialize)]
struct Pico {
    /// New Pico: MicroPython goes first.
    new: bool,
}

async fn pico(State(app): Shared, Json(Pico { new }): Json<Pico>) -> Answer {
    let micropython = match new {
        false => None,
        true if blocking(nexus_faders::flash::new_pico).await?.is_none() => {
            return Err(oops(tr!(
                "No new Pico found: unplug it, then plug it in while holding BOOTSEL"
            )));
        }
        true => Some(app.desk.links.micropython().await?),
    };
    app.desk.faders.flash(micropython);
    Ok(Json(json!({})))
}

fn link_view(link: &Link) -> Value {
    match link {
        Link::Off => json!({ "state": "off" }),
        Link::Connecting => json!({ "state": "connecting" }),
        Link::Connected => json!({ "state": "connected" }),
        Link::Failed(why) => json!({ "state": "failed", "why": why }),
    }
}

async fn links(State(app): Shared) -> Json<Value> {
    let links = &app.desk.links;
    let state = links.subscribe().borrow().clone();
    let filled = |s| links.has(s);
    Json(json!({
        "home": { "link": link_view(&state.home), "url": links.public(Secret::HomeUrl), "token": filled(Secret::HomeToken) },
        "spotify": { "user": state.spotify, "client": links.public(Secret::SpotifyClient), "back": back(&app) },
        "obs": { "link": link_view(&state.obs), "host": links.public(Secret::ObsHost), "password": filled(Secret::ObsPassword) },
        "phone": { "link": link_view(&links.phone()), "host": links.public(Secret::PhoneHost), "password": filled(Secret::PhonePassword), "here": app.here(), "app": links.has_phone_app() },
        "calendars": calendars_view(&app),
        "ai": app.desk.settings().borrow().ai,
    }))
}

async fn secrets(State(app): Shared, Json(new): Json<BTreeMap<Secret, String>>) -> Answer {
    // Only the Spotify sign-in, the deck and the list of the calendars write these.
    let ours = [
        Secret::SpotifyRefresh,
        Secret::SpotifyUser,
        Secret::PhoneId,
        Secret::Calendars,
    ];
    if ours.iter().any(|s| new.contains_key(s)) {
        return Err(oops("Can't be set by hand"));
    }
    app.desk.links.save(&new)?;
    Ok(Json(json!({})))
}

fn calendars_view(app: &App) -> Vec<Value> {
    let view = |c: nexus_links::Connected| {
        let mut view = json!(c);
        view["link"] = link_view(&c.link);
        view
    };
    app.desk.links.calendars().into_iter().map(view).collect()
}

async fn set_calendars(State(app): Shared, Json(new): Json<Vec<nexus_links::Wanted>>) -> Answer {
    app.desk.links.set_calendars(new)?;
    Ok(Json(json!({})))
}

/// Reads them again now.
async fn read_calendars(State(app): Shared) -> Json<Value> {
    app.desk.links.refresh_calendars();
    Json(json!({}))
}

async fn home_calendars(State(app): Shared) -> Answer {
    let all = app.desk.links.home_calendars().await?;
    let all = all
        .into_iter()
        .map(|(id, name)| json!({ "id": id, "name": name }));
    Ok(Json(all.collect()))
}

#[derive(Deserialize)]
struct Which {
    service: Service,
}

async fn test_link(State(app): Shared, Json(Which { service }): Json<Which>) -> Answer {
    app.desk.links.test(service).await?;
    Ok(Json(json!({})))
}

/// Opens the service's page in the browser. Whoever asks doesn't choose the address.
async fn open_link(State(app): Shared, Json(Which { service }): Json<Which>) -> Answer {
    let page = match service {
        Service::Home => app.desk.links.public(Secret::HomeUrl),
        Service::Spotify => Some("https://developer.spotify.com/dashboard".into()),
        Service::Phone | Service::Obs => None,
    };
    let page = page.ok_or_else(|| oops(tr!("There is no page to open")))?;
    let open = nexus_actions::Action::Open(page);
    blocking(move || nexus_actions::run(&open))
        .await?
        .map_err(oops)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct Screen {
    on: bool,
}

/// Where the guide talks about each page of the Studio.
fn guide_for(page: &str) -> &'static str {
    match page {
        "pages" | "phone" => "install",
        "bar" => "a-bar-for-the-pc",
        "widgets" => "widgets-on-the-desktop",
        "screens" => "one-photo-on-every-screen",
        "audio" => "a-volume-for-every-app",
        "scenes" => "scenes-of-the-pc",
        "tools" => "ready-texts",
        "games" => "time-at-the-pc",
        "links" => "ask-an-ai-from-the-search",
        "system" => "if-something-goes-wrong",
        _ => "nexus",
    }
}

#[derive(Deserialize)]
struct Guide {
    page: String,
}

/// In the browser: the Studio only shows itself.
async fn guide(Json(Guide { page }): Json<Guide>) -> Answer {
    let part = guide_for(&page);
    let page = format!("https://github.com/Aeloth54/nexus-deck#{part}");
    let open = nexus_actions::Action::Open(page);
    blocking(move || nexus_actions::run(&open))
        .await?
        .map_err(oops)?;
    Ok(Json(json!({})))
}

async fn phone_screen(State(app): Shared, Json(Screen { on }): Json<Screen>) -> Answer {
    app.desk.links.phone_screen(on).await?;
    Ok(Json(json!({})))
}

async fn entities(State(app): Shared) -> Result<Json<Vec<Listed>>, Oops> {
    Ok(Json(app.desk.links.home_entities().await?))
}

/// The 3D printers on the home network.
async fn printers(State(app): Shared) -> Result<Json<Vec<nexus_links::Found>>, Oops> {
    let home = match (app.host.home_address)() {
        Some(std::net::IpAddr::V4(ip)) => ip,
        _ => std::net::Ipv4Addr::UNSPECIFIED,
    };
    Ok(Json(app.desk.links.find_printers(home).await?))
}

/// `null` if the sensor service isn't there.
async fn sensors() -> Json<Option<Vec<nexus_extras::sensors::Sensor>>> {
    let list = tokio::task::spawn_blocking(nexus_extras::sensors::list).await;
    Json(list.ok().flatten())
}

async fn boards(State(app): Shared) -> Result<Json<Vec<Board>>, Oops> {
    Ok(Json(app.desk.links.home_boards().await?))
}

async fn commands(
    State(app): Shared,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Vec<Command>>, Oops> {
    Ok(Json(app.desk.links.home_commands(&id).await?))
}

/// The redirect address to write in the Spotify app.
fn back(app: &App) -> String {
    format!("http://127.0.0.1:{}/spotify/callback", app.port)
}

/// The sign-in happens in the usual browser, where the user is already signed in to Spotify.
async fn spotify_login(State(app): Shared) -> Answer {
    let page = app.desk.links.spotify_login(&back(&app))?;
    let open = nexus_actions::Action::Open(page);
    blocking(move || nexus_actions::run(&open))
        .await?
        .map_err(oops)?;
    Ok(Json(json!({})))
}

async fn spotify_logout(State(app): Shared) -> Answer {
    app.desk.links.spotify_logout()?;
    Ok(Json(json!({})))
}

async fn spotify_back(
    State(app): Shared,
    Query(query): Query<HashMap<String, String>>,
) -> Html<String> {
    let get = |key: &str| query.get(key).map(String::as_str).unwrap_or_default();
    let text = match (get("error"), get("code")) {
        ("", code) if !code.is_empty() => {
            match app.desk.links.spotify_finish(code, get("state")).await {
                Ok(_) => tr!("Spotify is connected. You can close this page.").to_owned(),
                Err(e) => e.0,
            }
        }
        _ => tr!("Spotify sign-in canceled.").to_owned(),
    };
    // The text may contain words coming from outside.
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    Html(format!(
        "<!doctype html><meta charset=utf-8><title>Nexus</title><body style='background:#0a0c10;color:#e9ecf1;\
         font:18px Segoe UI,sans-serif;display:grid;place-content:center;height:90vh'><p>{text}</p>"
    ))
}

async fn phone_code(State(app): Shared) -> Result<Response, Oops> {
    let page = (app.host.phone_address)()
        .ok_or_else(|| oops(tr!("Phone access is off in the settings")))?;
    let code = qrcode::QrCode::new(page).map_err(oops)?;
    let svg = code.render::<qrcode::render::svg::Color>().build();
    let headers = [
        (header::CONTENT_TYPE, "image/svg+xml"),
        (header::CACHE_CONTROL, "no-store"),
    ];
    Ok((headers, svg).into_response())
}

#[derive(Deserialize)]
struct Forget {
    /// Without it: all of them.
    id: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    id: String,
    name: String,
}

async fn name_phone(State(app): Shared, Json(it): Json<Named>) -> Answer {
    app.known.rename(&it.id, &it.name).map_err(oops)?;
    Ok(Json(json!({ "phones": app.phone_list() })))
}

async fn forget_phones(State(app): Shared, Json(which): Json<Forget>) -> Answer {
    app.known.forget(which.id.as_deref()).map_err(oops)?;
    Ok(Json(json!({ "phones": app.phone_list() })))
}

/// For the bar: whether phones can share, and which ones there are.
async fn share_now(State(app): Shared) -> Json<Value> {
    let on = app.desk.settings().borrow().share;
    let phones: Vec<_> = app
        .phone_list()
        .into_iter()
        .map(|mut p| {
            p["takes"] = p["id"]
                .as_str()
                .is_some_and(|id| app.bridge.takes(id))
                .into();
            p
        })
        .collect();
    Json(json!({ "on": on, "phones": phones }))
}

/// Opens the folder with what came from the phones.
async fn open_received(State(app): Shared) -> Answer {
    let folder = (app.host.received)().ok_or_else(|| oops("No folder"))?;
    blocking(move || {
        std::fs::create_dir_all(&folder).map_err(oops)?;
        nexus_actions::run(&nexus_actions::Action::Open(folder.display().to_string())).map_err(oops)
    })
    .await??;
    Ok(Json(json!({})))
}

async fn restart(State(app): Shared) -> Json<Value> {
    (app.host.restart)();
    Json(json!({}))
}

async fn open_folder(State(app): Shared) -> Answer {
    let folder = nexus_actions::Action::Open(app.desk.folder("").display().to_string());
    blocking(move || nexus_actions::run(&folder))
        .await?
        .map_err(oops)?;
    Ok(Json(json!({})))
}

/// What was chosen, and each theme as it would be now, to choose from.
async fn themes(State(app): Shared) -> Json<Value> {
    let chosen = app.desk.settings().borrow().theme.clone();
    let now = app.desk.theme().borrow().id.clone();
    let desk = app.clone();
    let tones = tokio::task::spawn_blocking(move || desk.desk.tones()).await;
    let tones = tones.unwrap_or_default();
    let all: Vec<_> = nexus_config::THEMES
        .iter()
        .map(|id| {
            let accent = chosen.colors.get(*id).map(String::as_str);
            nexus_core::theme::wear(id, accent, tones.as_ref())
        })
        .collect();
    Json(json!({ "chosen": chosen, "now": now, "all": all }))
}

async fn set_theme(State(app): Shared, Json(new): Json<nexus_config::Themes>) -> Answer {
    let done = tokio::task::spawn_blocking(move || app.desk.set_theme(new)).await;
    done.map_err(oops)??;
    Ok(Json(json!({})))
}

async fn sound(State(app): Shared) -> Json<Volumes> {
    Json(app.desk.settings().borrow().sound.clone())
}

async fn set_sound(State(app): Shared, Json(new): Json<Volumes>) -> Answer {
    app.desk.set_sound(new)?;
    Ok(Json(json!({})))
}

async fn system_now(State(app): Shared) -> Json<Value> {
    let settings = app.desk.settings().borrow().clone();
    Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "folder": app.desk.folder(""),
        "lan": settings.lan,
        "faders": settings.use_faders,
        "autostart": (app.host.autostart)(None),
        "phone": (app.host.phone_address)(),
        "phones": app.phone_list(),
        "installed": app.host.installed,
        "auto": settings.auto_update,
        "rests": settings.deck_rests,
        "share": settings.share,
        "tint": settings.tint,
        "language": settings.language,
        "update": (app.host.update)(Ask::Show),
    }))
}

#[derive(Deserialize)]
struct System {
    lan: bool,
    faders: bool,
    autostart: bool,
    auto: bool,
    #[serde(default)]
    rests: bool,
    #[serde(default)]
    share: bool,
    #[serde(default)]
    tint: bool,
    /// `None`: the language of Windows.
    language: Option<String>,
}

#[derive(Deserialize)]
struct Updating {
    ask: Ask,
}

async fn update(State(app): Shared, Json(new): Json<Updating>) -> Answer {
    let asked = tokio::task::spawn_blocking(move || (app.host.update)(new.ask)).await;
    Ok(Json(json!(asked.unwrap_or_default())))
}

/// Network, faders and language take effect at the next start: `restart` restarts Nexus right away.
async fn system(State(app): Shared, Json(new): Json<System>) -> Answer {
    let old = app.desk.settings().borrow().clone();
    app.desk.set_startup(new.lan, new.faders)?;
    if old.auto_update != new.auto {
        app.desk.set_auto_update(new.auto)?;
    }
    if old.deck_rests != new.rests {
        app.desk.set_deck_rests(new.rests)?;
    }
    if old.tint != new.tint {
        app.desk.set_tint(new.tint)?;
    }
    if old.share != new.share {
        app.desk.set_share(new.share)?;
        (app.host.sharing)(new.share);
    }
    if old.language != new.language {
        if new
            .language
            .as_deref()
            .is_some_and(|l| !nexus_text::LANGUAGES.contains(&l))
        {
            return Err(oops("Unknown language"));
        }
        app.desk.set_language(new.language.clone())?;
    }
    if new.autostart != (app.host.autostart)(None) {
        (app.host.autostart)(Some(new.autostart));
    }
    let restart =
        old.lan != new.lan || old.use_faders != new.faders || old.language != new.language;
    if restart {
        (app.host.restart)();
    }
    Ok(Json(json!({ "restart": restart })))
}
