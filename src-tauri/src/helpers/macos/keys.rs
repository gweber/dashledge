//! The user's keys in `~/.config/edge-tasten/tasten.json`, the icons macOS shows for their
//! apps, and the programs a key starts.
use super::super::core::{keys::{press, Desk, File, Keys, Layout}, Refused};
use super::{folder, run, save};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

/// The keys a new user starts with.
const FIRST: &str = include_str!("../keys.json");
/// A longer shortcut keeps running; the key just stops waiting for it.
const PATIENCE: Duration = Duration::from_secs(4);
/// Draws the icon macOS shows for an app into a 256 px PNG.
const ICON: &str = "
ObjC.import('AppKit');
function run([app, out]) {
  const ws = $.NSWorkspace.sharedWorkspace;
  let path = app;
  if (!app.startsWith('/')) {
    const found = ws.fullPathForApplication($(app));
    if (found.isNil()) throw new Error('App nicht gefunden');
    path = found.js;
  }
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
    null, 256, 256, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
  $.NSGraphicsContext.saveGraphicsState;
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
  ws.iconForFile($(path)).drawInRectFromRectOperationFraction($.NSMakeRect(0, 0, 256, 256), $.NSZeroRect, 2, 1);
  $.NSGraphicsContext.restoreGraphicsState;
  if (!rep.representationUsingTypeProperties(4, $.NSDictionary.dictionary).writeToFileAtomically($(out), true)) throw new Error('PNG');
}
";

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
struct OnDisk(PathBuf);
impl File for OnDisk {
    fn changed(&self) -> Option<SystemTime> {
        if !self.0.exists() {
            let _ = save(&self.0, FIRST.as_bytes());
        }
        std::fs::metadata(&self.0).and_then(|m| m.modified()).ok()
    }
    fn read(&self) -> Option<String> {
        std::fs::read_to_string(&self.0).ok()
    }
}
struct Mac;
impl Desk for Mac {
    fn running(&self, app: &str) -> bool {
        run("/usr/bin/pgrep", &["-x", app], Duration::from_secs(3)).is_some_and(|o| o.status.success())
    }
    fn home(&self) -> Option<String> {
        dirs::home_dir().map(|h| h.display().to_string())
    }
    fn start(&self, command: Vec<String>, id: String) -> Result<(), Refused> {
        start(command, id, PATIENCE)
    }
}

/// The keys on this Mac.
pub struct Here;
impl Keys for Here {
    fn layout(&self) -> Layout {
        static LAYOUT: LazyLock<Mutex<Layout>> = LazyLock::new(Default::default);
        let mut layout = lock(&LAYOUT);
        layout.refresh(&OnDisk(folder("edge-tasten").join("tasten.json")));
        layout.clone()
    }
    fn press(&self, body: &Value) -> Result<(), Refused> {
        press(&self.layout(), body, &Mac)
    }
    fn icon(&self, name: &str) -> Option<Vec<u8>> {
        static DRAWING: Mutex<()> = Mutex::new(());
        let app = self.layout().app(name)?;
        let file = folder("edge-tasten").join("icons").join(format!("{name}.png"));
        let _one = lock(&DRAWING);
        if !file.is_file() {
            std::fs::create_dir_all(file.parent()?).ok()?;
            run("/usr/bin/osascript", &["-l", "JavaScript", "-e", ICON, &app, file.to_str()?], Duration::from_secs(10))?;
        }
        std::fs::read(file).ok()
    }
}

/// Runs a key's program, once at a time, and waits a little to hear whether it failed.
fn start(command: Vec<String>, id: String, patience: Duration) -> Result<(), Refused> {
    static RUNNING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    if !lock(&RUNNING).insert(id.clone()) {
        return Err("läuft noch".into());
    }
    let (tell, told) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let ran = std::process::Command::new(&command[0]).args(&command[1..])
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).output();
        let result = match ran {
            Ok(out) if out.status.success() => Ok(()),
            Ok(out) => Err(match String::from_utf8_lossy(&out.stderr).trim().lines().last() {
                Some(line) => line.chars().take(160).collect(),
                None => format!("Fehler {}", out.status.code().unwrap_or(-1)),
            }),
            Err(_) => Err("nicht ausführbar".to_owned()),
        };
        lock(&RUNNING).remove(&id);
        let _ = tell.send(result);
    });
    told.recv_timeout(patience).unwrap_or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_user_gets_a_file_with_keys() {
        let dir = tempfile::tempdir().unwrap();
        let (file, mut layout) = (OnDisk(dir.path().join("sub/tasten.json")), Layout::default());
        layout.refresh(&file);
        assert_eq!((layout.keys.is_empty(), layout.error.as_str()), (false, ""));
    }

    #[test]
    fn a_key_reports_a_failure_and_doesnt_run_twice() {
        let sh = |script: &str| ["/bin/sh", "-c", script].map(String::from).to_vec();
        let wait = Duration::from_secs(5);
        assert_eq!(start(sh("true"), "a".into(), wait), Ok(()));
        assert_eq!(start(sh("echo one >&2; echo two >&2; exit 3"), "b".into(), wait), Err("two".into()));
        assert_eq!(start(sh("exit 3"), "c".into(), wait), Err("Fehler 3".into()));
        assert_eq!(start(vec!["/no/such".into()], "d".into(), wait), Err("nicht ausführbar".into()));
        assert_eq!(start(sh("sleep 1"), "e".into(), Duration::from_millis(50)), Ok(()), "still running");
        assert_eq!(start(sh("true"), "e".into(), wait), Err("läuft noch".into()));
    }
}
