//! Turns the Edge's panel off and on and sets its brightness from the menu bar, over its video cable (DDC/CI, see
//! `ddc.m`). macOS keeps the display connected meanwhile, so windows stay where they are and
//! the dashboard keeps running. Only the Mac has this; elsewhere the menu leaves it out.
//!
//! Commands go to the display with the Edge's own vendor, model and serial, and the main
//! display is never turned off. The Edge's touchscreen goes away with its panel, so a touch
//! can't wake it: the menu does, and quitting Dashledge turns it on again.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::Duration;

/// What tells one display from another on its cable: its EDID vendor, model and serial.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Identity {
    pub vendor: u32,
    pub model: u32,
    pub serial: u32,
}

/// The display settings used here, by their number in the VESA monitor command set.
const POWER: u8 = 0xD6;
const BRIGHTNESS: u8 = 0x10;
const POWER_ON: u16 = 1;
/// The Edge ignores 2 (standby). It takes 4, goes dark, reports 2 from then on and still
/// listens to its cable. 5 may leave a display that only its own button wakes.
const POWER_OFF: u16 = 4;

/// A display's settings, read and written over its cable.
trait Panel {
    /// The value and the highest one it takes.
    fn read(&self, code: u8) -> Option<(u16, u16)>;
    fn get(&self, code: u8) -> Option<u16> {
        self.read(code).map(|(value, _)| value)
    }
    fn set(&self, code: u8, value: u16) -> bool;
    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

#[cfg(target_os = "macos")]
impl Panel for Identity {
    fn read(&self, code: u8) -> Option<(u16, u16)> {
        let mut max = 0;
        // SAFETY: `max` outlives the call; the rest are plain numbers.
        let value = unsafe { ew_ddc_get(self.vendor, self.model, self.serial, code, &mut max) };
        Some((u16::try_from(value).ok()?, u16::try_from(max).ok()?))
    }
    fn set(&self, code: u8, value: u16) -> bool {
        // SAFETY: plain numbers.
        unsafe { ew_ddc_set(self.vendor, self.model, self.serial, code, value) == 0 }
    }
}
#[cfg(target_os = "macos")]
extern "C" {
    fn ew_ddc_get(vendor: u32, model: u32, serial: u32, code: u8, max: *mut i32) -> i32;
    fn ew_ddc_set(vendor: u32, model: u32, serial: u32, code: u8, value: u16) -> i32;
    fn ew_brightness_slider(status_item: *mut std::ffi::c_void, index: std::ffi::c_long, changed: extern "C" fn(i32), opened: extern "C" fn());
    fn ew_brightness_show(percent: i32);
}
#[cfg(not(target_os = "macos"))]
impl Panel for Identity {
    fn read(&self, _code: u8) -> Option<(u16, u16)> {
        None
    }
    fn set(&self, _code: u8, _value: u16) -> bool {
        false
    }
}

/// Turns the panel off. Returns the brightness it had, which some displays forget. Taking
/// a command isn't following it, so a panel that still says it's on is asked again. One
/// that no longer answers is dark.
fn switch_off(panel: &impl Panel) -> Result<Option<u16>, ()> {
    let brightness = panel.get(BRIGHTNESS);
    for _ in 0..3 {
        let sent = panel.set(POWER, POWER_OFF);
        panel.wait(Duration::from_millis(1000));
        if sent && panel.get(POWER) != Some(POWER_ON) {
            return Ok(brightness);
        }
    }
    Err(())
}

/// Turns the panel on and gives it back its brightness. A panel that is waking may miss a
/// command, so it's asked until it says it's on.
fn switch_on(panel: &impl Panel, brightness: Option<u16>) -> bool {
    let mut on = false;
    for _ in 0..4 {
        let sent = panel.set(POWER, POWER_ON);
        panel.wait(Duration::from_millis(1500));
        on = sent && panel.get(POWER) == Some(POWER_ON);
        if on {
            break;
        }
    }
    if let Some(before) = brightness.filter(|_| on) {
        if panel.get(BRIGHTNESS).is_some_and(|now| now != before) {
            panel.set(BRIGHTNESS, before);
        }
    }
    on
}

/// The panel's brightness in percent of what it can do.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn brightness(panel: &impl Panel) -> Option<i32> {
    let (value, max) = panel.read(BRIGHTNESS).filter(|(_, max)| *max > 0)?;
    Some((f64::from(value.min(max)) * 100. / f64::from(max)).round() as i32)
}
fn set_brightness(panel: &impl Panel, percent: i32, max: u16) -> bool {
    panel.set(BRIGHTNESS, (f64::from(percent.clamp(0, 100)) * f64::from(max) / 100.).round() as u16)
}

/// The Edge while it's dark.
#[derive(Clone, Copy)]
struct Dark {
    edge: Identity,
    /// To give back to it. None when something else turned it off, which quitting leaves so.
    brightness: Option<u16>,
    ours: bool,
}
static DARK: Mutex<Option<Dark>> = Mutex::new(None);
/// Held while commands are on the cable, so two clicks can't mix theirs.
static BUSY: Mutex<()> = Mutex::new(());

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
fn dark() -> Option<Dark> {
    *lock(&DARK)
}

/// Reads the Edge's power into `DARK`. A dark Edge that doesn't answer stays dark here, so
/// the menu can still turn it on.
fn look() {
    let Some((edge, _)) = crate::touch::edge_identity() else { return };
    match edge.get(POWER) {
        Some(POWER_ON) => *lock(&DARK) = None,
        Some(_) if dark().is_none() => *lock(&DARK) = Some(Dark { edge, brightness: None, ours: false }),
        _ => {}
    }
}
fn turn_off() {
    let Some((edge, false)) = crate::touch::edge_identity() else { return };
    match switch_off(&edge) {
        Ok(brightness) => {
            *lock(&DARK) = Some(Dark { edge, brightness, ours: true });
            crate::log("edge: turned off");
        }
        Err(()) => crate::log("edge: didn't turn off"),
    }
}
fn turn_on(was: Dark) {
    if switch_on(&was.edge, was.brightness) {
        *lock(&DARK) = None;
        crate::log("edge: turned on");
    } else {
        crate::log("edge: didn't confirm that it turned on");
    }
}

/// The menu's click: off when it's on, on when it's dark, whatever turned it off. Off the
/// main thread, since a display takes a moment to answer.
pub fn toggle() {
    std::thread::spawn(|| {
        let busy = lock(&BUSY);
        look();
        match dark() {
            Some(was) => turn_on(was),
            None => turn_off(),
        }
        show_state(busy);
    });
}

/// Asks the Edge whether it can be turned off and whether it's dark now, for the menu. Run
/// when Dashledge starts and whenever the Edge comes, goes or moves.
pub fn refresh() {
    if !cfg!(target_os = "macos") {
        return;
    }
    std::thread::spawn(|| {
        let busy = lock(&BUSY);
        look();
        show_state(busy);
    });
}
/// `refresh`, while the Edge is dark: its own button, waking the Mac or another app may have
/// turned it on.
pub fn refresh_if_dark() {
    if dark().is_some() {
        refresh();
    }
}
/// Shows the state in the menu. The menu is changed on the main thread, which may be in
/// `restore` waiting for the cable, so the cable is let go first.
fn show_state(busy: std::sync::MutexGuard<'_, ()>) {
    let off = dark().is_some();
    let ready = off || matches!(crate::touch::edge_identity(), Some((edge, false)) if edge.get(POWER).is_some());
    #[cfg(target_os = "macos")]
    {
        let level = crate::touch::edge_identity().filter(|_| !off).and_then(|(edge, _)| brightness(&edge));
        // SAFETY: a plain number; it's shown on the main thread.
        unsafe { ew_brightness_show(level.unwrap_or(-1)) };
    }
    drop(busy);
    crate::tray::set_edge_power(off, ready);
}

/// Adds the brightness slider to the menu bar's menu. Main thread.
#[cfg(target_os = "macos")]
pub fn add_slider(status_item: *mut std::ffi::c_void, index: std::ffi::c_long) {
    extern "C" fn opened() {
        refresh();
    }
    // SAFETY: the status item is alive for the call, and both callbacks are plain functions.
    unsafe { ew_brightness_slider(status_item, index, slid, opened) };
}
/// Where the slider was last dragged to and the Edge isn't yet; -1 when it's there.
static WANTED: AtomicI32 = AtomicI32::new(-1);
static SETTING: AtomicBool = AtomicBool::new(false);
/// A drag sends many values, the cable takes a few a second: one thread sends the newest and
/// skips those in between.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
extern "C" fn slid(percent: i32) {
    WANTED.store(percent, SeqCst);
    if SETTING.swap(true, SeqCst) {
        return;
    }
    std::thread::spawn(|| loop {
        {
            let _busy = lock(&BUSY);
            let edge = crate::touch::edge_identity().filter(|_| dark().is_none()).map(|(edge, _)| edge);
            let max = edge.and_then(|edge| edge.read(BRIGHTNESS)).map(|(_, max)| max);
            while let (percent @ 0.., Some(edge), Some(max)) = (WANTED.swap(-1, SeqCst), edge, max) {
                if !set_brightness(&edge, percent, max) {
                    crate::log("edge: didn't take the brightness");
                }
            }
        }
        SETTING.store(false, SeqCst);
        // A value that came in just before that still needs a thread.
        if WANTED.load(SeqCst) < 0 || SETTING.swap(true, SeqCst) {
            return;
        }
    });
}

/// Before Dashledge quits: an Edge it turned off comes back on, since the menu goes too.
pub fn restore() {
    let _busy = lock(&BUSY);
    if let Some(was) = dark().filter(|d| d.ours) {
        turn_on(was);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A display that, like the Edge, reports 2 when it's off and forgets its brightness. It
    /// misses the first `deaf` power commands after each change.
    struct Fake {
        power: RefCell<u16>,
        brightness: RefCell<u16>,
        brightest: u16,
        deaf: RefCell<u32>,
        sent: RefCell<Vec<(u8, u16)>>,
    }
    fn fake(deaf: u32) -> Fake {
        Fake { power: RefCell::new(1), brightness: RefCell::new(95), brightest: 100, deaf: RefCell::new(deaf), sent: RefCell::default() }
    }
    impl Panel for Fake {
        fn read(&self, code: u8) -> Option<(u16, u16)> {
            Some(if code == POWER { (*self.power.borrow(), 5) } else { (*self.brightness.borrow(), self.brightest) })
        }
        fn set(&self, code: u8, value: u16) -> bool {
            self.sent.borrow_mut().push((code, value));
            if code == BRIGHTNESS {
                *self.brightness.borrow_mut() = value;
            } else if *self.deaf.borrow() > 0 {
                *self.deaf.borrow_mut() -= 1;
            } else {
                *self.power.borrow_mut() = if value == POWER_OFF { 2 } else { value };
                if value == POWER_ON {
                    *self.brightness.borrow_mut() = 100;
                }
            }
            true
        }
        fn wait(&self, _time: Duration) {}
    }

    #[test]
    fn the_edge_comes_back_with_the_brightness_it_had() {
        let edge = fake(0);
        let before = switch_off(&edge).unwrap();
        assert_eq!((before, *edge.power.borrow()), (Some(95), 2));
        assert!(switch_on(&edge, before));
        assert_eq!((*edge.power.borrow(), *edge.brightness.borrow()), (POWER_ON, 95));
    }

    #[test]
    fn a_waking_edge_is_asked_again_but_not_forever() {
        let edge = fake(0);
        let before = switch_off(&edge).unwrap();
        *edge.deaf.borrow_mut() = 2;
        assert!(switch_on(&edge, before));
        assert_eq!(*edge.brightness.borrow(), 95);

        let before = switch_off(&edge).unwrap();
        edge.sent.borrow_mut().clear();
        *edge.deaf.borrow_mut() = 99;
        assert!(!switch_on(&edge, before));
        assert_eq!(*edge.sent.borrow(), vec![(POWER, POWER_ON); 4]);
    }

    #[test]
    fn an_edge_that_stays_on_is_never_called_off() {
        assert_eq!(switch_off(&fake(1)), Ok(Some(95)), "the second command worked");
        assert_eq!(switch_off(&fake(99)), Err(()));
    }

    #[test]
    fn the_slider_works_in_percent_of_what_the_panel_takes() {
        let edge = fake(0);
        assert_eq!(brightness(&edge), Some(95));
        let edge = Fake { brightest: 255, ..fake(0) };
        assert!(set_brightness(&edge, 40, 255));
        assert_eq!((*edge.brightness.borrow(), brightness(&edge)), (102, Some(40)));
        set_brightness(&edge, 400, 255);
        assert_eq!(brightness(&edge), Some(100));
        assert_eq!(brightness(&Fake { brightest: 0, ..fake(0) }), None);
    }

    #[test]
    fn an_unknown_brightness_is_left_alone() {
        let edge = fake(0);
        assert!(switch_on(&edge, None));
        assert!(edge.sent.borrow().iter().all(|s| s.0 == POWER));
    }
}
