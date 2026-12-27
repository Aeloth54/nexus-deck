//! The questions to an AI written in the search, and who answers them.

use crate::{App, api};
use axum::body::{Body, Bytes};
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use nexus_links::{Eyes, Mind, Piece, Turn};
use nexus_text::tr;
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::mpsc;

pub fn router() -> Router<Arc<App>> {
    Router::new().route("/api/ask", get(minds).put(set).post(ask))
}

async fn minds(State(app): State<Arc<App>>) -> Json<Value> {
    let list = app.desk.links.minds().await;
    let key = app.desk.links.has(nexus_links::Secret::ClaudeKey);
    let chosen = app.desk.settings().borrow().ask.clone();
    Json(json!({ "chosen": chosen, "key": key, "list": list }))
}

async fn set(
    State(app): State<Arc<App>>,
    Json(new): Json<nexus_config::Ask>,
) -> Result<Json<Value>, api::Oops> {
    let known = |id: &String| serde_json::from_value::<Mind>(json!(id)).is_ok();
    if new.favorite.as_ref().is_some_and(|id| !known(id)) {
        return Err(api::oops(tr!("Invalid value")));
    }
    app.desk.set_ask(new)?;
    Ok(Json(json!({})))
}

#[derive(Deserialize)]
struct Asked {
    who: Mind,
    turns: Vec<Turn>,
    /// About a text that others may have written: whoever answers has no tools, or that text could
    /// make use of them.
    #[serde(default)]
    about: bool,
    /// A PNG, as an address of the page.
    picture: Option<String>,
}

/// A line for each piece: `{"text"}` or `{"doing"}`, then `{"done"}` or `{"error"}`. If the page goes away, whoever
/// was answering is stopped.
async fn ask(State(app): State<Arc<App>>, Json(asked): Json<Asked>) -> Response {
    let (out, mut heard) = mpsc::channel::<Piece>(16);
    let (last, ended) = tokio::sync::oneshot::channel();
    let chosen = app.desk.settings().borrow().ask.clone();
    let picture = asked.picture.as_deref();
    let picture = picture.map(|p| p.trim_start_matches("data:image/png;base64,").to_owned());
    tokio::spawn(async move {
        let model = match asked.who {
            Mind::Claude => chosen.claude,
            Mind::Ollama => chosen.ollama,
            _ => None,
        };
        // They see what the user lets the AI apps see.
        let mut eyes = Eyes {
            web: !asked.about,
            picture,
            ..Eyes::default()
        };
        if !asked.about && app.desk.settings().borrow().ai.on {
            eyes.nexus = Some(app.port);
            let weather = crate::mcp::weather(&app);
            eyes.facts = Some(format!(
                "The weather where the user is, from Nexus: {weather}"
            ));
        }
        let links = &app.desk.links;
        let done = links.ask(asked.who, model.as_deref(), &asked.turns, &eyes, &out);
        let _ = last.send(match done.await {
            Ok(()) => json!({ "done": true }),
            Err(e) => json!({ "error": e.0 }),
        });
    });
    let line = |v: Value| Ok::<_, Infallible>(Bytes::from(format!("{v}\n")));
    let mut ended = Some(ended);
    let lines = futures_util::stream::poll_fn(move |cx| {
        use std::task::Poll;
        match heard.poll_recv(cx) {
            Poll::Ready(Some(text)) => Poll::Ready(Some(line(json!(text)))),
            Poll::Pending => Poll::Pending,
            // All the pieces were given: now how it went.
            Poll::Ready(None) => match &mut ended {
                None => Poll::Ready(None),
                Some(end) => std::pin::Pin::new(end).poll(cx).map(|how| {
                    ended = None;
                    how.ok().map(line)
                }),
            },
        }
    });
    let kind = [("content-type", "application/x-ndjson")];
    (kind, Body::from_stream(lines)).into_response()
}
