//! Makes the Edge's picture warmer, by scaling the color table macOS sends through for that
//! one display. Nothing is stored in the display, and macOS drops the change by itself when
//! Dashledge quits or crashes.

/// Daylight white, which leaves the picture as it is.
pub const NEUTRAL: i32 = 6500;
pub const WARMEST: i32 = 2700;

/// How much of red, green and blue white keeps at `kelvin`: Tanner Helland's fit of a black
/// body's color, relative to `NEUTRAL`.
fn white(kelvin: i32) -> [f32; 3] {
    let raw = |kelvin: i32| {
        let t = f64::from(kelvin.clamp(WARMEST, NEUTRAL)) / 100.;
        [255., 99.470_802_586_1 * t.ln() - 161.119_568_166_1, 138.517_731_223_1 * (t - 10.).ln() - 305.044_792_730_7]
    };
    let (color, neutral) = (raw(kelvin), raw(NEUTRAL));
    std::array::from_fn(|i| (color[i] / neutral[i]).clamp(0., 1.) as f32)
}

/// A display's table for red, green and blue: what it's sent for each brightness, 0 to 1.
type Table = [Vec<f32>; 3];

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn warmed(base: &Table, kelvin: i32) -> Table {
    let white = white(kelvin);
    std::array::from_fn(|i| base[i].iter().map(|v| v * white[i]).collect())
}

/// Shows the display `id` at `kelvin`. Harmless to repeat: macOS puts its own table back
/// when the Mac wakes or its displays change, so this runs again now and then.
///
/// The table to scale is read once, before the first change, so a display's calibration
/// stays and one change never builds on another.
#[cfg(target_os = "macos")]
pub fn show(id: u32, identity: crate::edge_power::Identity, kelvin: i32) {
    use std::sync::Mutex;
    static BASE: Mutex<Option<(crate::edge_power::Identity, Table)>> = Mutex::new(None);
    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGDisplayGammaTableCapacity(display: u32) -> u32;
        fn CGGetDisplayTransferByTable(display: u32, capacity: u32, red: *mut f32, green: *mut f32, blue: *mut f32, count: *mut u32) -> i32;
        fn CGSetDisplayTransferByTable(display: u32, size: u32, red: *const f32, green: *const f32, blue: *const f32) -> i32;
    }
    let mut base = BASE.lock().unwrap_or_else(|e| e.into_inner());
    if base.as_ref().is_none_or(|(of, _)| *of != identity) {
        if kelvin >= NEUTRAL {
            return; // never changed
        }
        // SAFETY: each table holds `capacity` values, and `count` says how many were written.
        let table = unsafe {
            let capacity = CGDisplayGammaTableCapacity(id);
            let mut table: Table = std::array::from_fn(|_| vec![0.; capacity as usize]);
            let mut count = 0;
            let [red, green, blue] = &mut table;
            if CGGetDisplayTransferByTable(id, capacity, red.as_mut_ptr(), green.as_mut_ptr(), blue.as_mut_ptr(), &mut count) != 0 || count < 2 {
                crate::log("edge: couldn't read its color table");
                return;
            }
            table.iter_mut().for_each(|channel| channel.truncate(count as usize));
            table
        };
        *base = Some((identity, table));
    }
    let Some((_, table)) = base.as_ref() else { return };
    let [red, green, blue] = warmed(table, kelvin);
    // SAFETY: three tables of the same length, copied during the call.
    if unsafe { CGSetDisplayTransferByTable(id, red.len() as u32, red.as_ptr(), green.as_ptr(), blue.as_ptr()) } != 0 {
        crate::log("edge: didn't take the color");
    }
}
#[cfg(not(target_os = "macos"))]
pub fn show(_id: u32, _identity: crate::edge_power::Identity, _kelvin: i32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warmer_takes_blue_first_and_never_adds_light() {
        assert_eq!(white(NEUTRAL), [1., 1., 1.]);
        assert_eq!(white(9000), [1., 1., 1.]);
        let mut last = white(NEUTRAL);
        for kelvin in (WARMEST..NEUTRAL).rev().step_by(100) {
            let now = white(kelvin);
            assert!(now[0] == 1. && now[1] < last[1] && now[2] < last[2] && now[2] < now[1], "{kelvin}: {now:?}");
            last = now;
        }
        assert!(last[1] > 0.6 && last[2] > 0.3, "still readable at its warmest: {last:?}");
    }

    #[test]
    fn a_displays_own_calibration_is_kept() {
        let base: Table = [vec![0., 0.4, 0.9], vec![0., 0.5, 1.], vec![0., 0.45, 0.95]];
        assert_eq!(warmed(&base, NEUTRAL), base);
        let warm = warmed(&base, 3000);
        assert_eq!(warm[0], base[0]);
        assert!((warm[2][1] / warm[2][2] - 0.45 / 0.95).abs() < 1e-6, "its curve stays");
    }
}
