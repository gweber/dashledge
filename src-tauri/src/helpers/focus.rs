//! The Tempelhof widget's helper: the shortcut "Fokus an" when a session begins and "Fokus
//! aus" when it ends. The widget says on or off and nothing else, and repeats "on" every
//! half minute. When that stops, because its page closed or the Mac slept, the focus is
//! switched off by itself. Without the two shortcuts, which the user makes, nothing happens.
use super::http::{Answer, Message};
use super::{folder, not_found, run};
use serde_json::json;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, Once};
use std::time::{Duration, Instant};

const SHORTCUTS: &str = "/usr/bin/shortcuts";
const SILENCE: Duration = Duration::from_secs(120);

fn name(on: bool) -> &'static str {
    if on { "Fokus an" } else { "Fokus aus" }
}

pub fn answer(request: &Message) -> Answer {
    work();
    match (request.method(), request.path()) {
        ("GET", "/v1/stand") => {
            let focus = lock();
            Answer::json(200, &json!({"an": focus.on, "fehler": focus.error}))
        }
        ("POST", path @ ("/v1/an" | "/v1/aus")) => match lock().ask(path == "/v1/an", Instant::now()) {
            error if error.is_empty() => Answer::json(200, &json!({"ok": true})),
            error => Answer::json(502, &json!({"error": error})),
        },
        _ => not_found(),
    }
}

/// Brings the Mac to the state the widget last asked for, one shortcut at a time.
#[derive(Default)]
struct Focus {
    on: bool,
    want: bool,
    heard: Option<Instant>,
    error: String,
    tried: Option<Instant>,
}
static FOCUS: LazyLock<Mutex<Focus>> = LazyLock::new(Default::default);
fn lock() -> std::sync::MutexGuard<'static, Focus> {
    FOCUS.lock().unwrap_or_else(|e| e.into_inner())
}
/// Stays while the focus is on, so it's switched off even after a crash.
fn mark() -> PathBuf {
    folder("edge-fokus").join("an")
}

impl Focus {
    fn ask(&mut self, on: bool, now: Instant) -> String {
        if self.tried.is_none_or(|t| now - t > Duration::from_secs(60)) {
            self.error.clear(); // an old failure says nothing about a new session
        }
        (self.want, self.heard) = (on, Some(now));
        self.error.clone()
    }
    /// The shortcut to run now, if any.
    fn next(&mut self, now: Instant) -> Option<bool> {
        if self.want && self.heard.is_none_or(|h| now - h > SILENCE) {
            self.want = false;
        }
        let resting = !self.error.is_empty() && self.tried.is_some_and(|t| now - t < Duration::from_secs(20));
        (self.want != self.on && !resting).then_some(self.want)
    }
    fn ran(&mut self, want: bool, result: Result<(), String>, now: Instant) {
        self.tried = Some(now);
        match result {
            Ok(()) => {
                self.on = want;
                self.error.clear();
            }
            // A session is told once and not tried forever.
            Err(error) => {
                self.error = error;
                self.want &= !want;
            }
        }
    }
}

fn shortcut(name: &str) -> Result<(), String> {
    let out = run(SHORTCUTS, &["run", name], Duration::from_secs(20)).ok_or_else(|| format!("Kurzbefehl {name} antwortet nicht"))?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>();
    Err(if why.is_empty() { format!("Kurzbefehl {name} ist fehlgeschlagen") } else { why })
}
/// Whether the user made both shortcuts.
fn ready() -> bool {
    let list = run(SHORTCUTS, &["list"], Duration::from_secs(20)).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    [true, false].iter().all(|on| list.lines().any(|l| l.trim() == name(*on)))
}
fn switch(want: bool) -> Result<(), String> {
    if want && !ready() {
        return Ok(());
    }
    shortcut(name(want))?;
    if want { super::save(&mark(), b"").map_err(|e| e.to_string()) } else { let _ = std::fs::remove_file(mark()); Ok(()) }
}

fn work() {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| loop {
            let next = lock().next(Instant::now());
            match next {
                Some(want) => {
                    // Off without its mark was an "on" that did nothing.
                    let result = if want || mark().exists() { switch(want) } else { Ok(()) };
                    lock().ran(want, result, Instant::now());
                }
                None => std::thread::sleep(Duration::from_millis(500)),
            }
        });
    });
}
/// At launch: takes over a focus a crash left on, which then ends by itself.
pub fn resume() {
    if cfg!(target_os = "macos") && mark().exists() {
        {
            let mut focus = lock();
            (focus.on, focus.want, focus.heard) = (true, true, Some(Instant::now()));
        }
        work();
    }
}
/// Before Dashledge quits.
pub fn stop() {
    if cfg!(target_os = "macos") && lock().on && mark().exists() {
        let _ = run(SHORTCUTS, &["run", name(false)], Duration::from_secs(3)).map(|_| std::fs::remove_file(mark()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_follows_the_session_and_ends_when_it_falls_silent() {
        let (mut focus, start) = (Focus::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(focus.next(start), None);
        assert_eq!(focus.ask(true, start), "");
        assert_eq!(focus.next(start), Some(true));
        focus.ran(true, Ok(()), start);
        focus.ask(true, at(100));
        assert_eq!((focus.next(at(200)), focus.next(at(221))), (None, Some(false)));
    }

    #[test]
    fn a_failed_shortcut_is_told_once_and_not_tried_forever() {
        let (mut focus, start) = (Focus::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        focus.ask(true, start);
        focus.ran(true, Err("weg".into()), start);
        assert_eq!(focus.next(at(30)), None, "given up");
        assert_eq!(focus.ask(true, at(30)), "weg");
        assert_eq!(focus.ask(true, at(90)), "", "a new session tries again");
        assert_eq!(focus.next(at(90)), Some(true));
        focus.ran(true, Ok(()), at(90));
        focus.ask(false, at(95));
        focus.ran(false, Err("weg".into()), at(95));
        assert_eq!((focus.next(at(100)), focus.next(at(116))), (None, Some(false)), "off is tried until it works");
    }
}
