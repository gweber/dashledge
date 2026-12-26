//! How full the disk is, how warm the chip is, how fast the fan turns and how many apps are
//! open. Everything is measured at most every few seconds, however often a widget asks.
use serde_json::{json, Value};
use std::time::{Duration, Instant};

/// What a widget can ask of the sensors.
pub trait Readings {
    fn read(&self) -> Value;
}
/// The Mac being measured.
pub trait Machine {
    /// Bytes used and in all.
    fn disk(&self) -> Option<(u64, u64)>;
    fn apps(&self) -> Option<i32>;
}

#[derive(Default)]
struct Kept(Option<(Instant, Value)>);
impl Kept {
    fn every(&mut self, seconds: u64, measure: impl FnOnce() -> Option<Value>) -> Value {
        if self.0.as_ref().is_none_or(|(at, _)| at.elapsed() >= Duration::from_secs(seconds)) {
            self.0 = Some((Instant::now(), measure().unwrap_or_default()));
        }
        self.0.as_ref().map(|(_, v)| v.clone()).unwrap_or_default()
    }
}
pub struct Values<M, C> {
    machine: M,
    sensors: Option<Sensors<C>>,
    disk: Kept,
    temperature: Kept,
    fan: Kept,
    apps: Kept,
}
impl<M: Machine, C: Chip> Values<M, C> {
    /// Without a chip that answers there is no temperature or fan.
    pub fn new(machine: M, chip: Option<C>) -> Self {
        Values { machine, sensors: chip.and_then(Sensors::new), disk: Kept::default(), temperature: Kept::default(), fan: Kept::default(), apps: Kept::default() }
    }
    pub fn read(&mut self) -> Value {
        let (machine, sensors) = (&self.machine, &mut self.sensors);
        json!({
            "disk": self.disk.every(30, || machine.disk().map(|(used, total)| json!({"used": used, "total": total}))),
            "temperature": self.temperature.every(4, || sensors.as_mut()?.temperature().map(Value::from)),
            "fan": self.fan.every(4, || sensors.as_mut()?.fan()),
            "apps": self.apps.every(15, || machine.apps().map(Value::from)),
        })
    }
}

/// The Mac's sensor chip takes and gives 80 bytes: key at 0, size and type at 28, result at
/// 40, command at 42, number at 44, value at 48.
pub type Packet = [u8; 80];
pub trait Chip {
    fn ask(&self, question: &Packet) -> Option<Packet>;
}
type Key = [u8; 4];
const INFO: u8 = 9;
const READ: u8 = 5;
const NAME: u8 = 8;

struct Sensors<C> {
    chip: C,
    warm: Vec<Key>,
}
impl<C: Chip> Sensors<C> {
    fn new(chip: C) -> Option<Self> {
        let mut sensors = Sensors { chip, warm: Vec::new() };
        let (size, _) = sensors.info(*b"#KEY")?;
        let count = sensors.ask(READ, *b"#KEY", size, 0)?;
        let count = u32::from_be_bytes(count[48..52].try_into().ok()?).min(10_000);
        sensors.warm = (0..count).filter_map(|i| {
            let key = u32::from_ne_bytes(sensors.ask(NAME, [0; 4], 0, i)?[..4].try_into().ok()?).to_be_bytes();
            let chip = key[0] == b'T' && b"pefg".contains(&key[1]);
            (chip && sensors.info(key)?.1 == *b"flt ").then_some(key)
        }).collect();
        Some(sensors)
    }
    fn ask(&self, command: u8, key: Key, size: u32, number: u32) -> Option<Packet> {
        let mut question = [0; 80];
        question[..4].copy_from_slice(&u32::from_be_bytes(key).to_ne_bytes());
        question[28..32].copy_from_slice(&size.to_ne_bytes());
        question[42] = command;
        question[44..48].copy_from_slice(&number.to_ne_bytes());
        self.chip.ask(&question).filter(|a| a[40] == 0)
    }
    fn info(&self, key: Key) -> Option<(u32, Key)> {
        let a = self.ask(INFO, key, 0, 0)?;
        let number = |at: usize| Some(u32::from_ne_bytes(a[at..at + 4].try_into().ok()?));
        Some((number(28)?, number(32)?.to_be_bytes()))
    }
    fn value(&self, key: Key) -> Option<f64> {
        let (size, kind) = self.info(key)?;
        let a = self.ask(READ, key, size, 0)?;
        match (&kind, size) {
            (b"flt ", 4) => Some(f32::from_le_bytes(a[48..52].try_into().ok()?).into()),
            (b"fpe2", 2) => Some(f64::from(u16::from_be_bytes([a[48], a[49]])) / 4.),
            _ => None,
        }
    }
    /// The warmest quarter of the chip's sensors, on average.
    fn temperature(&mut self) -> Option<f64> {
        let mut seen: Vec<f64> = self.warm.iter().filter_map(|k| self.value(*k)).filter(|v| (10.0..125.).contains(v)).collect();
        seen.sort_by(|a, b| b.total_cmp(a));
        seen.truncate((seen.len() / 4).max(1));
        (!seen.is_empty()).then(|| (seen.iter().sum::<f64>() / seen.len() as f64 * 10.).round() / 10.)
    }
    fn fan(&mut self) -> Option<Value> {
        let [now, low, high] = [*b"F0Ac", *b"F0Mn", *b"F0Mx"].map(|k| self.value(k));
        let (now, low, high) = (now?, low?, high?);
        (high > low).then(|| json!({"rpm": now.round() as i64, "min": low.round() as i64, "max": high.round() as i64}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Keys with their type and value, listed in order.
    struct Fake(Vec<(Key, Key, Vec<u8>)>);
    impl Chip for Fake {
        fn ask(&self, q: &Packet) -> Option<Packet> {
            let mut a = [0; 80];
            let number = u32::from_ne_bytes(q[44..48].try_into().unwrap()) as usize;
            if q[42] == NAME {
                a[..4].copy_from_slice(&u32::from_be_bytes(self.0[number].0).to_ne_bytes());
                return Some(a);
            }
            let key = u32::from_ne_bytes(q[..4].try_into().unwrap()).to_be_bytes();
            let Some((_, kind, value)) = self.0.iter().find(|k| k.0 == key) else {
                a[40] = 132;
                return Some(a);
            };
            if q[42] == INFO {
                a[28..32].copy_from_slice(&(value.len() as u32).to_ne_bytes());
                a[32..36].copy_from_slice(&u32::from_be_bytes(*kind).to_ne_bytes());
            } else {
                a[48..48 + value.len()].copy_from_slice(value);
            }
            Some(a)
        }
    }

    #[test]
    fn the_chips_warmest_sensors_and_the_fan_are_read() {
        let warm = |name: &Key, v: f32| (*name, *b"flt ", v.to_le_bytes().to_vec());
        let mut keys = vec![warm(b"Tp01", 50.), warm(b"Tp02", 70.26), warm(b"Tg03", 0.), warm(b"Te04", 40.), warm(b"TA05", 99.), warm(b"Tp06", 60.),
            warm(b"F0Ac", 1300.4), warm(b"F0Mn", 1000.), (*b"F0Mx", *b"fpe2", (3500u16 * 4).to_be_bytes().to_vec())];
        keys.push((*b"#KEY", *b"ui32", (keys.len() as u32 + 1).to_be_bytes().to_vec()));
        let mut sensors = Sensors::new(Fake(keys)).unwrap();
        assert_eq!(sensors.warm.len(), 5, "not the room's");
        assert_eq!(sensors.temperature(), Some(70.3));
        assert_eq!(sensors.fan(), Some(json!({"rpm": 1300, "min": 1000, "max": 3500})));
        let mut still = Sensors::new(Fake(vec![(*b"#KEY", *b"ui32", vec![0, 0, 0, 1])])).unwrap();
        assert_eq!((still.temperature(), still.fan()), (None, None), "a Mac without a fan");
    }

    #[test]
    fn a_value_is_kept_for_its_time() {
        let mut kept = Kept::default();
        assert_eq!(kept.every(60, || Some(1.into())), 1);
        assert_eq!(kept.every(60, || Some(2.into())), 1);
        assert_eq!(kept.every(0, || None), Value::Null);
    }

    #[test]
    fn a_mac_whose_chip_stays_silent_still_tells_the_rest() {
        struct Desk;
        impl Machine for Desk {
            fn disk(&self) -> Option<(u64, u64)> { Some((3, 10)) }
            fn apps(&self) -> Option<i32> { Some(4) }
        }
        let values = Values::<_, Fake>::new(Desk, None).read();
        assert_eq!(values, json!({"disk": {"used": 3, "total": 10}, "temperature": null, "fan": null, "apps": 4}));
    }
}
