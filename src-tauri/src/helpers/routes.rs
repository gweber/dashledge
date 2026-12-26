//! Each part's routes: a widget's request in, the core's answer out.
use super::core::{focus::Session, keys::Keys, sensors::Readings, Refused};
use super::http::{Answer, Message};
use serde_json::json;

pub fn keys(keys: &impl Keys, request: &Message) -> Answer {
    match (request.method(), request.path()) {
        ("GET", "/v1/keys") => {
            let layout = keys.layout();
            Answer::json(200, &json!({"rev": layout.rev, "keys": layout.shown(), "error": layout.error}))
        }
        ("GET", path) => match path.strip_prefix("/v1/icon/").and_then(|p| p.strip_suffix(".png")).and_then(|name| keys.icon(name)) {
            Some(png) => Answer::png(png),
            None => not_found(),
        },
        ("POST", "/v1/press") => match request.json() {
            Some(body) => done(keys.press(&body)),
            None => Answer::json(400, &json!({"error": "Ungültige Anfrage"})),
        },
        _ => not_found(),
    }
}

pub fn focus(focus: &impl Session, request: &Message) -> Answer {
    match (request.method(), request.path()) {
        ("GET", "/v1/stand") => {
            let (on, error) = focus.state();
            Answer::json(200, &json!({"an": on, "fehler": error}))
        }
        ("POST", path @ ("/v1/an" | "/v1/aus")) => match focus.ask(path == "/v1/an") {
            Ok(()) => Answer::json(200, &json!({"ok": true})),
            Err(error) => Answer::json(502, &json!({"error": error})),
        },
        _ => not_found(),
    }
}

pub fn sensors(sensors: &impl Readings, request: &Message) -> Answer {
    match (request.method(), request.path()) {
        ("GET", "/v1/werte") => Answer::json(200, &sensors.read()),
        _ => not_found(),
    }
}

fn not_found() -> Answer {
    Answer::json(404, &json!({"error": "Nicht gefunden"}))
}
/// A change's answer: the widgets show `error` when it didn't work.
fn done(result: Result<(), Refused>) -> Answer {
    Answer::json(200, &match result {
        Ok(()) => json!({"ok": true}),
        Err(error) => json!({"ok": false, "error": error}),
    })
}
