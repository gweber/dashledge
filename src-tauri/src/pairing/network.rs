//! The network a paired device is on, searched over Bonjour.
use super::core::{Found, Search};
use crate::bonjour::{browse_once, host_name, resolve, Instance, BROWSE};

pub(super) struct Bonjour;
impl Search for Bonjour {
    type Name = Instance;
    /// Blocking: it listens for a few seconds.
    fn names(&self, service: &str) -> Result<Vec<Instance>, String> {
        browse_once(service, BROWSE)
    }
    fn locate(&self, service: &str, instance: &Instance) -> Option<Found> {
        let host = resolve(service, instance)?.host?;
        Some(Found { host: host_name(&host), label: instance.name.clone() })
    }
}
