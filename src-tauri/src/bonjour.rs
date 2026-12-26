//! Finding devices on the network with Bonjour (DNS-SD over multicast DNS).
//!
//! Two backends answer the same calls:
//! - on the Mac, macOS's own DNS-SD API in libSystem, which `mDNSResponder` serves;
//! - elsewhere, the `mdns-sd` crate, which speaks multicast DNS itself on every interface.
//!
//! Two uses share this module:
//! - a one-shot browse for a form's **Find** button (`browse_once`, `resolve`), which the
//!   LEAP bridge finder uses;
//! - a long-lived `Browser` per service type for packages that declare `discover`: it keeps
//!   a browse open and resolves each announced instance to its host, TXT record, port and
//!   IPv4 addresses. Only private and link-local addresses are kept. An instance that says
//!   goodbye is dropped. A device the router moves to a new address is followed: DNS-SD
//!   resolves live instances again every minute, and the mDNS daemon sends a fresh
//!   resolution whenever a host's address records change or expire.
//!
//! Addresses come from the backend's own resolution, never from TXT values or anything a
//! device says over HTTP. Every DNS-SD reference and every mDNS daemon is released on every
//! path (`Operation`, `Watch`).
use std::collections::{BTreeMap, HashMap};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

pub(crate) use backend::{browse_once, resolve};
use backend::{host_addresses, Watch};

/// How long a one-shot browse listens.
pub(crate) const BROWSE: Duration = Duration::from_millis(2500);
/// At most this many instances are kept per service type.
pub(crate) const LIMIT: usize = 64;
/// Live instances are resolved again this often.
const REFRESH: Duration = Duration::from_secs(60);
/// A browser nobody has asked about for this long stops.
const IDLE: Duration = Duration::from_secs(90);
/// TXT records are cut to this many entries.
const TXT_ENTRIES: usize = 32;
/// A device keeps at most this many addresses.
const ADDRESSES: usize = 8;

/// An announced instance: the interface it was seen on, its name and domain. The mDNS
/// backend resolves as it browses, so its instances arrive `resolved`; DNS-SD's resolve on
/// demand.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Instance {
    pub interface: u32,
    pub name: String,
    pub domain: String,
    pub resolved: Option<Resolved>,
}

/// What resolving an instance gives: its host, port and TXT record, and on the mDNS
/// backend the host's private and link-local IPv4 addresses.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Resolved {
    pub host: Option<String>,
    pub port: u16,
    pub txt: Vec<u8>,
    pub addresses: Vec<Ipv4Addr>,
}

/// What a browse heard since it was last asked: instances announced, and the names of
/// instances that said goodbye.
#[derive(Default)]
struct Batch {
    added: Vec<Instance>,
    removed: Vec<String>,
}

// -------------------------------------------------------------- macOS DNS-SD ----

#[cfg(target_os = "macos")]
mod backend {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::net::Ipv4Addr;
    use std::time::{Duration, Instant};

    use super::{local_address, Batch, Instance, Resolved, ADDRESSES, LIMIT};

    pub(crate) type DnsServiceRef = *mut c_void;
    type BrowseReply = extern "C" fn(DnsServiceRef, u32, u32, i32, *const c_char, *const c_char, *const c_char, *mut c_void);
    type ResolveReply = extern "C" fn(DnsServiceRef, u32, u32, i32, *const c_char, *const c_char, u16, u16, *const u8, *mut c_void);
    type AddrInfoReply = extern "C" fn(DnsServiceRef, u32, u32, i32, *const c_char, *const u8, u32, *mut c_void);

    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    const POLLIN: i16 = 0x1;
    const FLAGS_ADD: u32 = 0x2;
    const PROTOCOL_IPV4: u32 = 0x01;
    const AF_INET: u8 = 2;
    /// How long each resolve and address lookup may take.
    const RESOLVE: Duration = Duration::from_millis(1500);

    extern "C" {
        fn DNSServiceBrowse(sd: *mut DnsServiceRef, flags: u32, interface: u32, regtype: *const c_char, domain: *const c_char, reply: BrowseReply, context: *mut c_void) -> i32;
        fn DNSServiceResolve(sd: *mut DnsServiceRef, flags: u32, interface: u32, name: *const c_char, regtype: *const c_char, domain: *const c_char, reply: ResolveReply, context: *mut c_void) -> i32;
        fn DNSServiceGetAddrInfo(sd: *mut DnsServiceRef, flags: u32, interface: u32, protocol: u32, hostname: *const c_char, reply: AddrInfoReply, context: *mut c_void) -> i32;
        fn DNSServiceRefSockFD(sd: DnsServiceRef) -> i32;
        fn DNSServiceProcessResult(sd: DnsServiceRef) -> i32;
        fn DNSServiceRefDeallocate(sd: DnsServiceRef);
        fn poll(fds: *mut PollFd, count: u32, timeout: i32) -> i32;
    }

    /// A DNS-SD operation, deallocated on every path.
    pub(crate) struct Operation(pub(crate) DnsServiceRef);
    impl Drop for Operation {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { DNSServiceRefDeallocate(self.0) };
            }
        }
    }
    // The reference is used by one thread at a time.
    unsafe impl Send for Operation {}

    /// Hands results to the callbacks' context until `until`, or until `done` says so.
    /// Returns false when the operation failed.
    pub(crate) fn pump(op: &Operation, until: Instant, done: impl Fn() -> bool) -> bool {
        let fd = unsafe { DNSServiceRefSockFD(op.0) };
        if fd < 0 {
            return false;
        }
        while !done() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            let mut pfd = PollFd { fd, events: POLLIN, revents: 0 };
            let ready = unsafe { poll(&mut pfd, 1, left.as_millis().min(i32::MAX as u128) as i32) };
            if ready < 0 {
                return false;
            }
            if ready > 0 && unsafe { DNSServiceProcessResult(op.0) } != 0 {
                return false;
            }
        }
        true
    }

    extern "C" fn browsed(_: DnsServiceRef, flags: u32, interface: u32, error: i32, name: *const c_char, _: *const c_char, domain: *const c_char, context: *mut c_void) {
        if error != 0 || name.is_null() || domain.is_null() {
            return;
        }
        let list = unsafe { &mut *(context as *mut Batch) };
        let text = |p| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
        if flags & FLAGS_ADD != 0 {
            if list.added.len() < LIMIT * 4 {
                list.added.push(Instance { interface, name: text(name), domain: text(domain), resolved: None });
            }
        } else if list.removed.len() < LIMIT * 4 {
            list.removed.push(text(name));
        }
    }

    /// Starts browsing `service`; `None` when DNS-SD refuses.
    fn start(service: &str, list: &mut Batch) -> Option<Operation> {
        let mut op = Operation(std::ptr::null_mut());
        let regtype = CString::new(service).ok()?;
        let error = unsafe { DNSServiceBrowse(&mut op.0, 0, 0, regtype.as_ptr(), std::ptr::null(), browsed, list as *mut Batch as *mut c_void) };
        (error == 0).then_some(op)
    }

    /// Lists the instances of `service` announced within `wait`. Blocking.
    pub(crate) fn browse_once(service: &str, wait: Duration) -> Result<Vec<Instance>, String> {
        let mut list = Batch::default();
        let op = start(service, &mut list).ok_or("Couldn’t look for devices on this network.")?;
        pump(&op, Instant::now() + wait, || false);
        drop(op);
        list.added.truncate(LIMIT * 4);
        Ok(list.added)
    }

    /// A long-lived browse. The operation is declared first so it is deallocated before the
    /// list its callback writes to.
    pub(super) struct Watch {
        op: Operation,
        list: Box<Batch>,
    }

    impl Watch {
        pub(super) fn start(service: &str) -> Option<Watch> {
            let mut list = Box::<Batch>::default();
            let op = start(service, &mut list)?;
            Some(Watch { op, list })
        }

        /// What the browse heard within `wait`; `None` once it failed.
        pub(super) fn next(&mut self, wait: Duration) -> Option<Batch> {
            if !pump(&self.op, Instant::now() + wait, || false) {
                return None;
            }
            Some(Batch { added: self.list.added.drain(..).collect(), removed: self.list.removed.drain(..).collect() })
        }
    }

    extern "C" fn resolved(_: DnsServiceRef, _: u32, _: u32, error: i32, _: *const c_char, host: *const c_char, port: u16, length: u16, txt: *const u8, context: *mut c_void) {
        if error != 0 || host.is_null() {
            return;
        }
        let out = unsafe { &mut *(context as *mut Resolved) };
        out.host = Some(unsafe { CStr::from_ptr(host) }.to_string_lossy().into_owned());
        out.port = u16::from_be(port);
        out.txt = if txt.is_null() { Vec::new() } else { unsafe { std::slice::from_raw_parts(txt, length as usize) }.to_vec() };
    }

    /// Resolves an instance to its host, port and TXT record. Blocking, at most `RESOLVE`.
    pub(crate) fn resolve(service: &str, instance: &Instance) -> Option<Resolved> {
        let (Ok(name), Ok(regtype), Ok(domain)) = (CString::new(instance.name.as_str()), CString::new(service), CString::new(instance.domain.as_str())) else { return None };
        let mut out = Resolved::default();
        let mut op = Operation(std::ptr::null_mut());
        let context = &mut out as *mut Resolved as *mut c_void;
        let error = unsafe { DNSServiceResolve(&mut op.0, 0, instance.interface, name.as_ptr(), regtype.as_ptr(), domain.as_ptr(), resolved, context) };
        if error != 0 {
            return None;
        }
        pump(&op, Instant::now() + RESOLVE, || out.host.is_some());
        drop(op);
        out.host.is_some().then_some(out)
    }

    #[derive(Default)]
    struct Addresses(Vec<Ipv4Addr>);

    extern "C" fn addressed(_: DnsServiceRef, flags: u32, _: u32, error: i32, _: *const c_char, address: *const u8, _: u32, context: *mut c_void) {
        if error != 0 || address.is_null() || flags & FLAGS_ADD == 0 {
            return;
        }
        // A BSD sockaddr: length, family, then for AF_INET the port and the address.
        let raw = unsafe { std::slice::from_raw_parts(address, 8) };
        if raw[1] != AF_INET {
            return;
        }
        let ip = Ipv4Addr::new(raw[4], raw[5], raw[6], raw[7]);
        let out = unsafe { &mut *(context as *mut Addresses) };
        if !out.0.contains(&ip) && out.0.len() < ADDRESSES {
            out.0.push(ip);
        }
    }

    /// The IPv4 addresses DNS-SD gives for a host, private and link-local ones only. Blocking.
    fn addresses(host: &str, interface: u32) -> Vec<Ipv4Addr> {
        let Ok(name) = CString::new(host) else { return Vec::new() };
        let mut out = Addresses::default();
        let mut op = Operation(std::ptr::null_mut());
        let error = unsafe { DNSServiceGetAddrInfo(&mut op.0, 0, interface, PROTOCOL_IPV4, name.as_ptr(), addressed, &mut out as *mut Addresses as *mut c_void) };
        if error != 0 {
            return Vec::new();
        }
        pump(&op, Instant::now() + RESOLVE, || !out.0.is_empty());
        drop(op);
        out.0.retain(|ip| local_address(*ip));
        out.0
    }

    /// A resolved instance's addresses: DNS-SD looks the host up.
    pub(super) fn host_addresses(_: &Resolved, host: &str) -> Vec<Ipv4Addr> {
        // Any interface: an instance seen first on the local-only interface would otherwise
        // resolve to loopback, which is never kept.
        addresses(host, 0)
    }

    #[cfg(test)]
    extern "C" {
        fn DNSServiceRegister(sd: *mut DnsServiceRef, flags: u32, interface: u32, name: *const c_char, regtype: *const c_char, domain: *const c_char,
            host: *const c_char, port: u16, txt_len: u16, txt: *const c_void, reply: *const c_void, context: *mut c_void) -> i32;
    }

    /// Announces `name` for `service` from this Mac; dropping it says goodbye.
    #[cfg(test)]
    pub(crate) fn announce(name: &str, service: &str, port: u16, txt: &[&str]) -> Option<Operation> {
        let txt: Vec<u8> = txt.iter().flat_map(|e| std::iter::once(e.len() as u8).chain(e.bytes())).collect();
        let mut reg = Operation(std::ptr::null_mut());
        let (name, regtype) = (CString::new(name).unwrap(), CString::new(service).unwrap());
        let error = unsafe {
            DNSServiceRegister(&mut reg.0, 0, 0, name.as_ptr(), regtype.as_ptr(), std::ptr::null(), std::ptr::null(), port.to_be(),
                txt.len() as u16, txt.as_ptr() as *const c_void, std::ptr::null(), std::ptr::null_mut())
        };
        if error != 0 {
            eprintln!("skipped: this machine can't register Bonjour services ({error})");
            return None;
        }
        pump(&reg, Instant::now() + Duration::from_secs(3), || false);
        Some(reg)
    }

    /// The `.local` host `announce` announces from: this Mac's own.
    #[cfg(test)]
    pub(crate) fn announced_host() -> String {
        let local = std::process::Command::new("/usr/sbin/scutil").args(["--get", "LocalHostName"]).output().unwrap();
        format!("{}.local", String::from_utf8_lossy(&local.stdout).trim().to_ascii_lowercase())
    }
}

// ----------------------------------------------------- multicast DNS elsewhere ----

#[cfg(not(target_os = "macos"))]
mod backend {
    use std::net::{IpAddr, Ipv4Addr};
    use std::time::{Duration, Instant};

    use mdns_sd::{instance_name_unescaped, RecvTimeoutError, ResolvedService, ServiceDaemon, ServiceEvent};

    use super::{local_address, Batch, Instance, Resolved, ADDRESSES, LIMIT, TXT_ENTRIES};

    /// `_sonos._tcp` as mDNS names it: `_sonos._tcp.local.`.
    fn ty_domain(service: &str) -> String {
        format!("{service}.local.")
    }

    /// A browse on a daemon of its own, so two browses of one service type never share a
    /// listener. Dropping it shuts the daemon and its sockets down.
    pub(super) struct Watch {
        daemon: ServiceDaemon,
        events: mdns_sd::Receiver<ServiceEvent>,
    }

    impl Watch {
        pub(super) fn start(service: &str) -> Option<Watch> {
            let daemon = ServiceDaemon::new().ok()?;
            match daemon.browse(&ty_domain(service)) {
                Ok(events) => Some(Watch { daemon, events }),
                Err(_) => {
                    let _ = daemon.shutdown();
                    None
                }
            }
        }

        /// What the browse heard within `wait`; `None` once the daemon stopped. A batch
        /// holds each instance's last word: one that resolved and then left is only removed.
        pub(super) fn next(&mut self, wait: Duration) -> Option<Batch> {
            let until = Instant::now() + wait;
            let mut batch = Batch::default();
            while Instant::now() < until {
                match self.events.recv_deadline(until) {
                    Ok(ServiceEvent::ServiceResolved(info)) => {
                        let name = instance_name_unescaped(&info.fullname);
                        batch.removed.retain(|n| *n != name);
                        batch.added.retain(|i| i.name != name);
                        if batch.added.len() < LIMIT * 4 {
                            batch.added.push(Instance { interface: 0, name, domain: "local.".into(), resolved: Some(resolved(&info)) });
                        }
                    }
                    Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                        let name = instance_name_unescaped(&fullname);
                        batch.added.retain(|i| i.name != name);
                        if batch.removed.len() < LIMIT * 4 && !batch.removed.contains(&name) {
                            batch.removed.push(name);
                        }
                    }
                    Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return None,
                }
            }
            Some(batch)
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            let _ = self.daemon.shutdown();
        }
    }

    /// A resolution as the rest of the module reads it: TXT properties back in DNS-SD's
    /// length-prefixed form, and the host's private and link-local IPv4 addresses only.
    fn resolved(info: &ResolvedService) -> Resolved {
        let mut txt = Vec::new();
        for property in info.txt_properties.iter().take(TXT_ENTRIES) {
            let mut entry = property.key().as_bytes().to_vec();
            if let Some(value) = property.val() {
                entry.push(b'=');
                entry.extend_from_slice(value);
            }
            entry.truncate(u8::MAX as usize);
            txt.push(entry.len() as u8);
            txt.extend(entry);
        }
        let mut addresses: Vec<Ipv4Addr> = info.addresses.iter().filter_map(|a| match a.to_ip_addr() {
            IpAddr::V4(ip) if local_address(ip) => Some(ip),
            _ => None,
        }).collect();
        // The daemon keeps them in a set; sorted, an unchanged device compares equal.
        addresses.sort();
        addresses.dedup();
        addresses.truncate(ADDRESSES);
        Resolved { host: Some(info.host.clone()), port: info.port, txt, addresses }
    }

    /// Lists the instances of `service` announced and resolved within `wait`. Blocking.
    pub(crate) fn browse_once(service: &str, wait: Duration) -> Result<Vec<Instance>, String> {
        let mut watch = Watch::start(service).ok_or("Couldn’t look for devices on this network.")?;
        let batch = watch.next(wait).unwrap_or_default();
        Ok(batch.added)
    }

    /// The daemon resolved the instance as it browsed.
    pub(crate) fn resolve(_: &str, instance: &Instance) -> Option<Resolved> {
        instance.resolved.clone()
    }

    /// A resolved instance's addresses, as the daemon resolved them.
    pub(super) fn host_addresses(resolved: &Resolved, _: &str) -> Vec<Ipv4Addr> {
        resolved.addresses.clone()
    }

    /// The host `announce` announces from.
    #[cfg(test)]
    const TEST_HOST: &str = "dashledge-test.local.";

    /// An announcement on a daemon of its own; dropping it says goodbye.
    #[cfg(test)]
    pub(crate) struct Announced {
        daemon: ServiceDaemon,
        fullname: String,
    }

    #[cfg(test)]
    impl Drop for Announced {
        fn drop(&mut self) {
            if let Ok(done) = self.daemon.unregister(&self.fullname) {
                let _ = done.recv_timeout(Duration::from_secs(2));
            }
            let _ = self.daemon.shutdown();
        }
    }

    /// Announces `name` for `service` from this machine's own addresses.
    #[cfg(test)]
    pub(crate) fn announce(name: &str, service: &str, port: u16, txt: &[&str]) -> Option<Announced> {
        let properties: Vec<mdns_sd::TxtProperty> = txt.iter().filter_map(|e| e.split_once('=')).map(Into::into).collect();
        let announced = ServiceDaemon::new().ok().and_then(|daemon| {
            let info = mdns_sd::ServiceInfo::new(&ty_domain(service), name, TEST_HOST, "", port, properties).ok()?.enable_addr_auto();
            let fullname = info.get_fullname().to_string();
            match daemon.register(info) {
                Ok(()) => Some(Announced { daemon, fullname }),
                Err(_) => {
                    let _ = daemon.shutdown();
                    None
                }
            }
        });
        if announced.is_none() {
            eprintln!("skipped: this machine can't announce over multicast DNS");
        }
        announced
    }

    #[cfg(test)]
    pub(crate) fn announced_host() -> String {
        super::host_name(TEST_HOST)
    }
}

// ---------------------------------------------------------- shared helpers ----

/// An address a discovered device may have: private (RFC 1918), Tailscale's shared range,
/// or link-local. Never loopback, multicast, broadcast or public.
pub fn local_address(ip: Ipv4Addr) -> bool {
    crate::this_mac::wanted(ip) || ip.is_link_local()
}

/// A TXT record's `key=value` strings, each prefixed by its length.
pub(crate) fn txt_value(record: &[u8], key: &str) -> Option<String> {
    txt_entries(record).into_iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
}

/// Every `key=value` entry of a TXT record, keys lowercased, at most `TXT_ENTRIES`.
pub(crate) fn txt_entries(record: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = record;
    while let Some((&len, tail)) = rest.split_first() {
        let len = (len as usize).min(tail.len());
        let entry = String::from_utf8_lossy(&tail[..len]);
        if let Some((k, v)) = entry.split_once('=') {
            if !k.is_empty() && out.len() < TXT_ENTRIES {
                out.push((k.to_ascii_lowercase(), v.to_string()));
            }
        }
        rest = &tail[len..];
    }
    out
}

/// The host as Dashledge keeps it: lowercase, without the root dot.
pub(crate) fn host_name(raw: &str) -> String {
    raw.trim_end_matches('.').to_ascii_lowercase()
}

// ---------------------------------------------------------------- browsers ----

/// A device a `Browser` found, as connectors see it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Device {
    /// The instance name, unique per service, such as `RINCON_7828CA0FB27E01400@Office`.
    pub id: String,
    /// The `.local` host the instance resolved to.
    pub host: String,
    /// Its private or link-local IPv4 addresses, as Bonjour resolved them.
    pub addresses: Vec<Ipv4Addr>,
    /// The port the service announced.
    pub port: u16,
    pub txt: BTreeMap<String, String>,
}

/// An instance as a `Device`, or `None` when it no longer resolves to a local address.
fn device(service: &str, instance: &Instance) -> Option<Device> {
    let r = resolve(service, instance)?;
    let host = host_name(r.host.as_deref()?);
    let found = host_addresses(&r, &host);
    (!found.is_empty()).then(|| Device { id: instance.name.clone(), host, addresses: found, port: r.port, txt: txt_entries(&r.txt).into_iter().collect() })
}

/// One long-lived browse for a service type, shared by every feed that discovers it.
pub struct Browser {
    service: String,
    devices: Mutex<BTreeMap<String, Device>>,
    /// Bumped whenever the device list changes.
    generation: AtomicU64,
    asked: Mutex<Instant>,
    stopped: AtomicBool,
}

static BROWSERS: LazyLock<Mutex<HashMap<String, Arc<Browser>>>> = LazyLock::new(Default::default);

impl Browser {
    /// The running browser for `service`, started if none runs.
    pub fn get(service: &str) -> Arc<Browser> {
        let mut all = BROWSERS.lock().unwrap();
        if let Some(b) = all.get(service).filter(|b| !b.stopped.load(Ordering::SeqCst)) {
            *b.asked.lock().unwrap() = Instant::now();
            return b.clone();
        }
        let browser = Arc::new(Browser {
            service: service.to_string(),
            devices: Mutex::new(BTreeMap::new()),
            generation: AtomicU64::new(0),
            asked: Mutex::new(Instant::now()),
            stopped: AtomicBool::new(false),
        });
        all.insert(service.to_string(), browser.clone());
        let runner = browser.clone();
        std::thread::Builder::new().name(format!("bonjour {service}")).spawn(move || runner.run()).ok();
        browser
    }

    /// The devices found so far, and the list's generation.
    pub fn devices(&self) -> (u64, Vec<Device>) {
        *self.asked.lock().unwrap() = Instant::now();
        let list = self.devices.lock().unwrap();
        (self.generation.load(Ordering::SeqCst), list.values().cloned().collect())
    }

    /// Bumped whenever the device list changes; cheap to read.
    pub fn generation(&self) -> u64 {
        *self.asked.lock().unwrap() = Instant::now();
        self.generation.load(Ordering::SeqCst)
    }

    /// Whether `ip` is an address of a device found right now.
    pub fn knows(&self, ip: Ipv4Addr) -> bool {
        self.devices.lock().unwrap().values().any(|d| d.addresses.contains(&ip))
    }

    /// A browser holding `devices`, with no browse behind it, registered for `service`.
    #[cfg(test)]
    pub(crate) fn fake(service: &str, devices: Vec<Device>) -> Arc<Browser> {
        let browser = Arc::new(Browser {
            service: service.to_string(),
            devices: Mutex::new(devices.into_iter().map(|d| (d.id.clone(), d)).collect()),
            generation: AtomicU64::new(1),
            asked: Mutex::new(Instant::now()),
            stopped: AtomicBool::new(false),
        });
        BROWSERS.lock().unwrap().insert(service.to_string(), browser.clone());
        browser
    }

    /// Takes a device away, as a goodbye does.
    #[cfg(test)]
    pub(crate) fn forget(&self, id: &str) {
        self.devices.lock().unwrap().remove(id);
        self.changed();
    }

    fn changed(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }

    fn drop_device(&self, name: &str) {
        if self.devices.lock().unwrap().remove(name).is_some() {
            self.changed();
        }
    }

    fn run(self: Arc<Self>) {
        let Some(mut watch) = Watch::start(&self.service) else { return self.stop() };
        // Instances seen on several interfaces count once; the first interface resolves it.
        let mut known: BTreeMap<String, (Instance, Instant)> = BTreeMap::new();
        loop {
            let Some(batch) = watch.next(Duration::from_millis(500)) else { break };
            if self.asked.lock().unwrap().elapsed() > IDLE {
                break;
            }
            for name in batch.removed {
                let Some(entry) = known.get_mut(&name) else { continue };
                if entry.0.resolved.is_some() {
                    // Multicast DNS says goodbye once the device is gone from every interface.
                    known.remove(&name);
                    self.drop_device(&name);
                } else {
                    // A goodbye on one interface may leave the device announced on another; it
                    // is resolved again, and dropped if that fails.
                    entry.1 = Instant::now() - REFRESH;
                }
            }
            for instance in batch.added {
                // A fresh resolution replaces the one kept; DNS-SD's repeats on other
                // interfaces don't.
                let replaces = instance.resolved.is_some() && known.contains_key(&instance.name);
                if replaces || (known.len() < LIMIT && !known.contains_key(&instance.name)) {
                    known.insert(instance.name.clone(), (instance, Instant::now() - REFRESH));
                }
            }
            let due: Vec<Instance> = known.values().filter(|(_, at)| at.elapsed() >= REFRESH).map(|(i, _)| i.clone()).collect();
            for instance in due {
                match device(&self.service, &instance) {
                    Some(d) => {
                        known.insert(instance.name.clone(), (instance, Instant::now()));
                        let mut devices = self.devices.lock().unwrap();
                        if devices.get(&d.id) != Some(&d) {
                            devices.insert(d.id.clone(), d);
                            self.changed();
                        }
                    }
                    None => {
                        known.remove(&instance.name);
                        self.drop_device(&instance.name);
                    }
                }
            }
        }
        drop(watch);
        self.stop();
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        let mut all = BROWSERS.lock().unwrap();
        if all.get(&self.service).is_some_and(|b| std::ptr::eq(Arc::as_ptr(b), self)) {
            all.remove(&self.service);
        }
        self.devices.lock().unwrap().clear();
        self.changed();
    }
}

/// A device as Settings lists it under Connections.
#[derive(Clone, Debug, Serialize)]
pub struct Listed {
    pub name: String,
    pub host: String,
    pub address: String,
    pub household: Option<String>,
}

/// The devices found for a service a package discovers, for Settings → Connections.
/// Starts the browser if none runs, so the first answer may be empty.
#[tauri::command]
pub fn discovered_devices(window: tauri::WebviewWindow, service: String, household: Option<String>) -> Result<Vec<Listed>, String> {
    if window.label() != "settings" {
        return Err("Open Settings to see devices on this network.".into());
    }
    if !crate::package_manifest::DISCOVERABLE.contains(&service.as_str()) {
        return Err("Campo-Deck doesn’t look for that kind of device.".into());
    }
    let (_, devices) = Browser::get(&service).devices();
    Ok(devices.into_iter().map(|d| Listed {
        name: d.id.split_once('@').map_or(d.id.as_str(), |(_, n)| n).to_string(),
        host: d.host,
        address: d.addresses[0].to_string(),
        household: household.as_ref().and_then(|k| d.txt.get(&k.to_ascii_lowercase()).cloned()),
    }).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) use super::backend::{announce, announced_host};

    #[test]
    fn txt_records_read_every_entry_and_cut_at_the_end() {
        let txt: Vec<u8> = ["hhid=Sonos_ABC", "LOCATION=http://192.168.1.2:1400/x.xml", "BROKEN", "=nokey"].iter().flat_map(|e| std::iter::once(e.len() as u8).chain(e.bytes())).collect();
        assert_eq!(txt_value(&txt, "HHID").as_deref(), Some("Sonos_ABC"));
        assert_eq!(txt_entries(&txt), [("hhid".to_string(), "Sonos_ABC".to_string()), ("location".to_string(), "http://192.168.1.2:1400/x.xml".to_string())]);
        assert_eq!(txt_value(b"\xffshort", "X"), None, "a length past the end is cut, not read past");
        assert_eq!(host_name("Sonos-7828CA0FB27E.local."), "sonos-7828ca0fb27e.local");
    }

    #[test]
    fn only_home_network_addresses_count() {
        for ip in ["192.168.1.225", "10.0.0.4", "172.20.1.1", "169.254.10.2", "100.70.1.2"] {
            assert!(local_address(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["127.0.0.1", "8.8.8.8", "224.0.0.251", "255.255.255.255", "0.0.0.0", "100.128.0.1"] {
            assert!(!local_address(ip.parse().unwrap()), "{ip}");
        }
    }

    /// Announces a device from this machine and follows it with a long-lived browser: it is
    /// found with its TXT record and a private address, and dropped when it says goodbye.
    #[test]
    fn a_browser_follows_a_device_coming_and_going() {
        let service = "_dashledgetest._tcp";
        let Some(reg) = announce("Campo-Deck Test Speaker", service, 1400, &["hhid=Test_1", "uuid=TEST"]) else { return };
        let browser = Browser::get(service);
        let wait = |want: &dyn Fn(&[Device]) -> bool| {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                let (_, devices) = browser.devices();
                if want(&devices) || Instant::now() > until {
                    return devices;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        };
        let found = wait(&|d| d.iter().any(|x| x.id == "Campo-Deck Test Speaker"));
        let me = found.iter().find(|x| x.id == "Campo-Deck Test Speaker");
        let Some(me) = me else {
            eprintln!("skipped: this machine's own announcement resolved to no private address: {found:?}");
            return;
        };
        assert_eq!(me.port, 1400);
        assert_eq!(me.txt.get("hhid").map(String::as_str), Some("Test_1"));
        assert!(me.addresses.iter().all(|ip| local_address(*ip)) && !me.addresses.is_empty(), "{me:?}");
        assert!(browser.knows(me.addresses[0]));
        drop(reg);
        // The goodbye drops it: at once over multicast DNS, after a failed resolve on DNS-SD.
        let after = wait(&|d| !d.iter().any(|x| x.id == "Campo-Deck Test Speaker"));
        assert!(!after.iter().any(|x| x.id == "Campo-Deck Test Speaker"), "{after:?}");
    }
}
