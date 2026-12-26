//! Focus around a session. The widget says on or off and nothing else, and repeats "on"
//! every half minute. When that stops, because its page closed or the Mac slept, the focus
//! is switched off by itself.
use std::time::{Duration, Instant};

const SILENCE: Duration = Duration::from_secs(120);

/// What a widget can ask of the focus.
pub trait Session {
    /// Whether it's on, and what went wrong last.
    fn state(&self) -> (bool, String);
    fn ask(&self, on: bool) -> Result<(), String>;
}
/// What switches the focus. Without the user's two shortcuts nothing happens.
pub trait Switch {
    fn ready(&self) -> bool;
    fn set(&self, on: bool) -> Result<(), String>;
    /// A note that the focus is on, which outlives a crash.
    fn noted(&self) -> bool;
    fn note(&self, on: bool) -> Result<(), String>;
}

/// Brings the Mac to the state the widget last asked for, one shortcut at a time.
#[derive(Default)]
pub struct Focus {
    pub on: bool,
    want: bool,
    heard: Option<Instant>,
    pub error: String,
    tried: Option<Instant>,
}
impl Focus {
    /// Takes over a focus that a crash left on, which then ends by itself.
    pub fn resume(&mut self, now: Instant) {
        (self.on, self.want, self.heard) = (true, true, Some(now));
    }
    pub fn ask(&mut self, on: bool, now: Instant) -> String {
        if self.tried.is_none_or(|t| now - t > Duration::from_secs(60)) {
            self.error.clear(); // an old failure says nothing about a new session
        }
        (self.want, self.heard) = (on, Some(now));
        self.error.clone()
    }
    /// The shortcut to run now, if any.
    pub fn next(&mut self, now: Instant) -> Option<bool> {
        if self.want && self.heard.is_none_or(|h| now - h > SILENCE) {
            self.want = false;
        }
        let resting = !self.error.is_empty() && self.tried.is_some_and(|t| now - t < Duration::from_secs(20));
        (self.want != self.on && !resting).then_some(self.want)
    }
    pub fn ran(&mut self, want: bool, result: Result<(), String>, now: Instant) {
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

/// Carries out what `Focus::next` asked for.
pub fn switch(mac: &impl Switch, on: bool) -> Result<(), String> {
    // Off without its note was an "on" that did nothing.
    if if on { !mac.ready() } else { !mac.noted() } {
        return Ok(());
    }
    mac.set(on)?;
    mac.note(on)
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

    #[test]
    fn only_a_focus_we_switched_on_is_switched_off() {
        struct Fake(bool, std::cell::RefCell<Vec<&'static str>>);
        impl Switch for Fake {
            fn ready(&self) -> bool { self.0 }
            fn set(&self, on: bool) -> Result<(), String> { self.1.borrow_mut().push(if on { "on" } else { "off" }); Ok(()) }
            fn noted(&self) -> bool { self.1.borrow().last() == Some(&"noted") }
            fn note(&self, on: bool) -> Result<(), String> { self.1.borrow_mut().push(if on { "noted" } else { "gone" }); Ok(()) }
        }
        for (ready, did) in [(true, vec!["on", "noted", "off", "gone"]), (false, vec![])] {
            let mac = Fake(ready, Default::default());
            for on in [true, false, false] {
                switch(&mac, on).unwrap();
            }
            assert_eq!(*mac.1.borrow(), did);
        }
    }
}
