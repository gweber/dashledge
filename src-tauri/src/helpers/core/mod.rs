//! What Dashledge does for a widget on the Mac, without knowing how: no HTTP, no programs, no
//! files. Each module names what it needs of the Mac as a trait, which `macos/` implements and
//! its tests stand in for. `tests/architecture.test.mjs` holds it to that.
pub mod focus;
pub mod keys;
pub mod sensors;

/// A message for the person at the display, in German: the widgets translate it.
pub type Refused = String;
