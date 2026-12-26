//! Turns the Edge's panel off and on and sets its brightness from the menu bar, over its video cable (DDC/CI, see
//! `ddc.m`). macOS keeps the display connected meanwhile, so windows stay where they are and
//! the dashboard keeps running. Only the Mac has this; elsewhere the menu leaves it out.
//!
//! Commands go to the display with the Edge's own vendor, model and serial, and the main
//! display is never turned off. The Edge's touchscreen goes away with its panel, so a touch
//! can't wake it: the menu does, and quitting Dashledge turns it on again.
//!
//! The brightness can also follow the clock: dim in the evening, bright in the morning
//! (`Schedule`), and so can how warm its white is (`edge_color.rs`). Moving the slider wins until the next evening or morning.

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
        lock(&CLOCK).sent = None;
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
    lock(&CLOCK).moved_by_hand(local_minute());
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

/// The brightness through the day, from the preferences. Times are minutes after local midnight.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Schedule {
    evening: u32,
    morning: u32,
    dim: i32,
    bright: i32,
}
/// How long a change takes, and in how many steps. Few, because a display may store each
/// one in memory that wears out.
const FADE: u32 = 30;
const STEPS: u32 = 10;

impl Schedule {
    fn from(prefs: &crate::general::General) -> Option<Self> {
        let minute = |time: &str| {
            let (hours, minutes) = time.split_once(':')?;
            Some(hours.parse::<u32>().ok()? * 60 + minutes.parse::<u32>().ok()?)
        };
        let (evening, morning) = (minute(&prefs.dim_from)?, minute(&prefs.dim_to)?);
        (prefs.dim_evenings && evening != morning)
            .then(|| Self { evening, morning, dim: prefs.dim_level.into(), bright: prefs.day_level.into() })
    }
    /// Whether `minute` is after the evening's time, and how many minutes after that or the
    /// morning's.
    fn phase(&self, minute: u32) -> (bool, u32) {
        let since = |start: u32| (minute + 1440 - start) % 1440;
        let (evening, morning) = (since(self.evening), since(self.morning));
        (evening < morning, evening.min(morning))
    }
    fn level(&self, minute: u32) -> i32 {
        self.between(minute, self.bright, self.dim)
    }
    /// `day` or `night`, or on its way from one to the other.
    fn between(&self, minute: u32, day: i32, night: i32) -> i32 {
        let (evening, since) = self.phase(minute);
        let (from, to) = if evening { (day, night) } else { (night, day) };
        let step = (since * STEPS / FADE + 1).min(STEPS) as i32;
        from + (to - from) * step / STEPS as i32
    }
}

/// What following the clock has done so far.
#[derive(Default)]
struct Clock {
    schedule: Option<Schedule>,
    /// The brightness it gave the Edge last. None before the first one, and once the Edge
    /// may have forgotten it.
    sent: Option<i32>,
    /// Set by moving the slider: whether that was after the evening's time. The clock waits
    /// until that changes.
    held: Option<bool>,
}
impl Clock {
    fn moved_by_hand(&mut self, minute: u32) {
        self.held = self.schedule.map(|s| s.phase(minute).0);
    }
    /// The brightness to give the Edge now, if it needs another one. New settings count at
    /// once; turning the schedule off gives the day's brightness back.
    fn next(&mut self, schedule: Option<Schedule>, minute: u32) -> Option<i32> {
        if schedule != self.schedule {
            let before = std::mem::replace(&mut self.schedule, schedule);
            self.held = None;
            if schedule.is_none() {
                return before.map(|s| s.bright).filter(|level| self.sent.take().is_some_and(|sent| sent != *level));
            }
        }
        let schedule = self.schedule?;
        if self.held.is_some_and(|evening| evening == schedule.phase(minute).0) {
            return None;
        }
        self.held = None;
        Some(schedule.level(minute)).filter(|level| self.sent != Some(*level))
    }
}
static CLOCK: Mutex<Clock> = Mutex::new(Clock { schedule: None, sent: None, held: None });

/// The color the Edge has now.
static KELVIN: AtomicI32 = AtomicI32::new(crate::edge_color::NEUTRAL);

fn local_minute() -> u32 {
    use chrono::Timelike;
    let now = chrono::Local::now();
    now.hour() * 60 + now.minute()
}

/// Gives the Edge the brightness for this time of day. Run every few seconds; the cable is
/// used only when it changes. An Edge that is off or unplugged gets it once it's back.
/// `again` also repeats the color, which macOS forgets now and then.
pub fn follow_clock(again: bool) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let edge = crate::touch::edge_identity().filter(|_| dark().is_none()).map(|(edge, _)| edge);
    let Some(edge) = edge else {
        lock(&CLOCK).sent = None;
        return;
    };
    let prefs = crate::general::general_settings();
    let schedule = Schedule::from(&prefs);
    let (day, night) = (i32::from(prefs.day_kelvin), i32::from(prefs.dim_kelvin));
    let kelvin = schedule.map_or(day, |s| s.between(local_minute(), day, night));
    if KELVIN.swap(kelvin, SeqCst) != kelvin || again {
        if let Some(id) = crate::touch::edge_display_id() {
            crate::edge_color::show(id, edge, kelvin);
        }
    }
    let Some(level) = lock(&CLOCK).next(schedule, local_minute()) else { return };
    let _busy = lock(&BUSY);
    if edge.read(BRIGHTNESS).is_some_and(|(_, max)| set_brightness(&edge, level, max)) && schedule.is_some() {
        lock(&CLOCK).sent = Some(level);
    }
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

    const NIGHT: Schedule = Schedule { evening: 20 * 60, morning: 7 * 60, dim: 30, bright: 90 };

    #[test]
    fn the_edge_dims_and_brightens_over_half_an_hour() {
        let at = |hour: u32, minute: u32| NIGHT.level(hour * 60 + minute);
        assert_eq!([at(19, 59), at(20, 0), at(20, 14), at(20, 27), at(23, 59), at(0, 0), at(6, 59)], [90, 84, 60, 30, 30, 30, 30]);
        assert_eq!([at(7, 0), at(7, 15), at(7, 27), at(12, 0)], [36, 66, 90, 90]);
        let steps: std::collections::BTreeSet<_> = (0..1440).map(|m| NIGHT.level(m)).collect();
        assert!(steps.len() <= 2 * STEPS as usize);
        assert_eq!([12, 20, 23].map(|hour| NIGHT.between(hour * 60, 6500, 3500)), [6500, 6200, 3500], "the color goes along");
        let early = Schedule { evening: 60, morning: 9 * 60, ..NIGHT };
        assert_eq!([early.level(30), early.level(120), early.level(600)], [90, 30, 90], "an evening after midnight");
    }

    #[test]
    fn moving_the_slider_wins_until_the_next_evening_or_morning() {
        let mut clock = Clock::default();
        assert_eq!(clock.next(Some(NIGHT), 12 * 60), Some(90));
        clock.sent = Some(90);
        assert_eq!(clock.next(Some(NIGHT), 13 * 60), None, "nothing to change");
        clock.moved_by_hand(13 * 60);
        assert_eq!(clock.next(Some(NIGHT), 19 * 60), None);
        assert_eq!(clock.next(Some(NIGHT), 20 * 60 + 40), Some(30));
        clock.sent = Some(30);
        clock.moved_by_hand(22 * 60);
        assert_eq!(clock.next(Some(NIGHT), 6 * 60), None, "past midnight is the same evening");
        assert_eq!(clock.next(Some(Schedule { dim: 20, ..NIGHT }), 6 * 60), Some(20), "new settings count at once");
    }

    #[test]
    fn turning_the_schedule_off_gives_the_day_back() {
        let mut clock = Clock { schedule: Some(NIGHT), sent: Some(30), held: None };
        assert_eq!(clock.next(None, 22 * 60), Some(90));
        assert_eq!(clock.next(None, 22 * 60), None);
        assert_eq!(Clock::default().next(None, 0), None, "never touched without a schedule");
        let mut prefs = crate::general::General::default();
        assert_eq!(Schedule::from(&prefs), None);
        prefs.dim_evenings = true;
        assert_eq!(Schedule::from(&prefs), Some(Schedule { evening: 1200, morning: 420, dim: 30, bright: 95 }));
        prefs.dim_to = prefs.dim_from.clone();
        assert_eq!(Schedule::from(&prefs), None, "no evening at all");
    }

    #[test]
    fn an_unknown_brightness_is_left_alone() {
        let edge = fake(0);
        assert!(switch_on(&edge, None));
        assert!(edge.sent.borrow().iter().all(|s| s.0 == POWER));
    }
}
