//! Switches the focus with the user's shortcuts "Fokus an" and "Fokus aus", one at a time.
use super::super::core::focus::{switch, Focus, Session, Switch};
use super::{folder, run, save};
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex, MutexGuard, Once};
use std::time::{Duration, Instant};

const SHORTCUTS: &str = "/usr/bin/shortcuts";

struct Shortcuts {
    patience: Duration,
}
const USUAL: Shortcuts = Shortcuts { patience: Duration::from_secs(20) };
fn name(on: bool) -> &'static str {
    if on { "Fokus an" } else { "Fokus aus" }
}

fn mark() -> PathBuf {
    folder("edge-fokus").join("an")
}
impl Switch for Shortcuts {
    fn ready(&self) -> bool {
        let list = run(SHORTCUTS, &["list"], self.patience).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        [true, false].iter().all(|on| list.lines().any(|l| l.trim() == name(*on)))
    }
    fn set(&self, on: bool) -> Result<(), String> {
        let name = name(on);
        let out = run(SHORTCUTS, &["run", name], self.patience).ok_or_else(|| format!("Kurzbefehl {name} antwortet nicht"))?;
        if out.status.success() {
            return Ok(());
        }
        let why = String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>();
        Err(if why.is_empty() { format!("Kurzbefehl {name} ist fehlgeschlagen") } else { why })
    }
    fn noted(&self) -> bool {
        mark().exists()
    }
    fn note(&self, on: bool) -> Result<(), String> {
        if on { save(&mark(), b"").map_err(|e| e.to_string()) } else { let _ = std::fs::remove_file(mark()); Ok(()) }
    }
}

static FOCUS: LazyLock<Mutex<Focus>> = LazyLock::new(Default::default);
fn lock() -> MutexGuard<'static, Focus> {
    FOCUS.lock().unwrap_or_else(|e| e.into_inner())
}
/// The focus, kept up by a thread that starts with its first use.
fn focus() -> MutexGuard<'static, Focus> {
    static STARTED: Once = Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| loop {
            let next = lock().next(Instant::now());
            match next {
                Some(on) => {
                    let result = switch(&USUAL, on);
                    lock().ran(on, result, Instant::now());
                }
                None => std::thread::sleep(Duration::from_millis(500)),
            }
        });
    });
    lock()
}
/// The focus on this Mac.
pub struct Here;
impl Session for Here {
    fn state(&self) -> (bool, String) {
        let focus = focus();
        (focus.on, focus.error.clone())
    }
    fn ask(&self, on: bool) -> Result<(), String> {
        let error = focus().ask(on, Instant::now());
        if error.is_empty() { Ok(()) } else { Err(error) }
    }
}
/// At launch: takes over a focus a crash left on.
pub fn resume() {
    if cfg!(target_os = "macos") && USUAL.noted() {
        focus().resume(Instant::now());
    }
}
/// Before Dashledge quits.
pub fn stop() {
    if cfg!(target_os = "macos") && lock().on {
        let _ = switch(&Shortcuts { patience: Duration::from_secs(3) }, false);
    }
}
