//! Talks to one SNMP agent over UDP, within fixed limits.
//!
//! - One socket per request, connected to the agent, so only its datagrams arrive.
//!   Datagrams that don't decode or don't match the request are ignored.
//! - Timeout 1–10 s per try (2 s by default), at most 2 retries.
//! - At most `MAX_OIDS` OIDs per request and `MAX_REPETITIONS` per GetBulk; a walk
//!   stops at its subtree's end, after `WALK_LIMIT` values or `WALK_TIME`, and fails
//!   if the agent returns OIDs out of order.
//! - A caller gets values only, never the message, so the community in a v1/v2c reply
//!   header can't reach a package. Values that echo the community or a passphrase are
//!   masked.
//! - Errors are fixed text: never the address, the community or a key.

use super::ber;
use super::pdu::{CommunityMessage, Kind, Pdu, Value, VarBind, Version};
use super::usm::{Peer, Refusal, User};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use tokio::net::UdpSocket;
use zeroize::Zeroizing;

pub const MAX_OIDS: usize = 64;
pub const MAX_REPETITIONS: u32 = 50;
pub const WALK_LIMIT: usize = 2000;
pub const WALK_TIME: Duration = Duration::from_secs(20);
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(2);
pub const MAX_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_RETRIES: u32 = 2;
/// Datagrams that don't belong to a request, read and dropped before it gives up early.
const MAX_STRAYS: usize = 32;

static NEXT_ID: AtomicI32 = AtomicI32::new(1);

fn next_id() -> i32 {
    // Request and message IDs stay positive, as some agents mishandle negative ones.
    (NEXT_ID.fetch_add(1, Ordering::Relaxed) & 0x3fff_ffff) + 1
}

pub enum Security {
    /// SNMP v2c with a community.
    Community(Zeroizing<Vec<u8>>),
    /// SNMPv3 with a user; `secrets` are its passphrases, to mask in values.
    Usm { user: User, secrets: Vec<Zeroizing<Vec<u8>>> },
}

/// One agent: where it is and how to reach it. Keep it for the connection's life, so an
/// SNMPv3 user's keys and the agent's engine details aren't worked out again.
pub struct Agent {
    host: String,
    port: u16,
    security: Security,
    peer: tokio::sync::Mutex<Peer>,
    /// The agent last answered on its IPv6 address: ask there first.
    ipv6: AtomicBool,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub timeout: Duration,
    pub retries: u32,
}

impl Default for Options {
    fn default() -> Self {
        Options { timeout: DEFAULT_TIMEOUT, retries: 1 }
    }
}

impl Options {
    /// Options from a connector's numbers, clamped to the limits.
    pub fn clamped(timeout_ms: Option<u64>, retries: Option<u64>) -> Options {
        let timeout = timeout_ms.map_or(DEFAULT_TIMEOUT, |ms| Duration::from_millis(ms).clamp(Duration::from_secs(1), MAX_TIMEOUT));
        Options { timeout, retries: retries.map_or(1, |r| r.min(MAX_RETRIES as u64) as u32) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Get(Vec<Vec<u32>>),
    Next(Vec<Vec<u32>>),
    Bulk { non_repeaters: u32, max_repetitions: u32, oids: Vec<Vec<u32>> },
    Walk { oid: Vec<u32>, limit: usize },
}

#[cfg(target_os = "macos")]
const NO_ANSWER: &str = "The device didn’t answer. Check its address, that SNMP is on, and that it allows this Mac.";
#[cfg(not(target_os = "macos"))]
const NO_ANSWER: &str = "The device didn’t answer. Check its address, that SNMP is on, and that it allows this computer.";

fn status_text(status: i64) -> &'static str {
    match status {
        1 => "The device’s reply would be too large. Ask for fewer OIDs at a time.",
        2 | 6 | 16 => "The device refused access to that OID for this community or user.",
        5 => "The device reported a general error.",
        _ => "The device reported an error.",
    }
}

impl Agent {
    pub fn new(address: &reqwest::Url, security: Security) -> Result<Agent, String> {
        let host = address.host_str().filter(|_| address.scheme() == "snmp").ok_or("This isn’t an SNMP connection.")?;
        let host = host.trim_start_matches('[').trim_end_matches(']').to_string();
        Ok(Agent { host, port: address.port().unwrap_or(161), security, peer: tokio::sync::Mutex::new(Peer::new()), ipv6: AtomicBool::new(false) })
    }

    /// Where to ask: the host's first IPv4 and first IPv6 address.
    async fn targets(&self) -> Result<Vec<SocketAddr>, String> {
        let found: Vec<SocketAddr> = tokio::net::lookup_host((self.host.as_str(), self.port)).await.map(Iterator::collect).unwrap_or_default();
        match one_per_family(&found, self.ipv6.load(Ordering::Relaxed)) {
            targets if targets.is_empty() => Err("The device’s address couldn’t be found.".into()),
            targets => Ok(targets),
        }
    }

    async fn socket(target: SocketAddr) -> Result<UdpSocket, String> {
        let local: SocketAddr = if target.is_ipv4() { "0.0.0.0:0".parse().unwrap() } else { "[::]:0".parse().unwrap() };
        let socket = UdpSocket::bind(local).await.map_err(|_| "Campo-Deck couldn’t open an SNMP socket.")?;
        socket.connect(target).await.map_err(|_| "Campo-Deck couldn’t reach the device.")?;
        Ok(socket)
    }

    /// Sends `request` until `accept` takes a reply or the tries run out.
    async fn exchange<T>(&self, opts: Options, request: &[u8], mut accept: impl FnMut(&[u8]) -> Option<Result<T, String>>) -> Result<T, String> {
        let mut last = Err(NO_ANSWER.into());
        for target in self.targets().await? {
            match self.exchange_with(target, opts, request, &mut accept).await {
                Ok(Some(result)) => {
                    self.ipv6.store(target.is_ipv6(), Ordering::Relaxed);
                    return result;
                }
                Ok(None) => last = Err(NO_ANSWER.into()),
                Err(why) => last = Err(why),
            }
        }
        last
    }

    /// `exchange` with one address; `None` when nothing there answered.
    async fn exchange_with<T>(&self, target: SocketAddr, opts: Options, request: &[u8], accept: &mut impl FnMut(&[u8]) -> Option<Result<T, String>>) -> Result<Option<Result<T, String>>, String> {
        let socket = Self::socket(target).await?;
        let mut buf = vec![0u8; ber::MAX_MESSAGE];
        for _ in 0..=opts.retries {
            socket.send(request).await.map_err(|_| "Campo-Deck couldn’t reach the device.")?;
            let deadline = Instant::now() + opts.timeout;
            let mut strays = 0;
            while strays < MAX_STRAYS {
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                match tokio::time::timeout(left, socket.recv(&mut buf)).await {
                    Err(_) => break,
                    // A refused port (ICMP unreachable) surfaces as a receive error.
                    Ok(Err(_)) => return Ok(None),
                    Ok(Ok(n)) => match accept(&buf[..n]) {
                        Some(result) => return Ok(Some(result)),
                        None => strays += 1,
                    },
                }
            }
        }
        Ok(None)
    }

    /// One request and its Response PDU.
    async fn request(&self, opts: Options, kind: Kind, oids: Vec<Vec<u32>>) -> Result<Pdu, String> {
        if oids.is_empty() || oids.len() > MAX_OIDS {
            return Err(format!("Ask for 1–{MAX_OIDS} OIDs at a time."));
        }
        let request_id = next_id();
        let pdu = Pdu::request(kind, request_id, oids);
        let reply = match &self.security {
            Security::Community(community) => {
                let message = CommunityMessage { version: Version::V2c, community: community.to_vec(), pdu };
                let bytes = message.encode();
                self.exchange(opts, &bytes, |reply| {
                    let m = CommunityMessage::decode(reply).ok()?;
                    (m.version == Version::V2c && m.community == community.as_slice() && m.pdu.request_id == request_id && m.pdu.kind == Kind::Response)
                        .then_some(Ok(m.pdu))
                })
                .await?
            }
            Security::Usm { user, .. } => self.usm_request(opts, user, &pdu).await?,
        };
        if reply.error_status != 0 {
            return Err(status_text(reply.error_status).into());
        }
        Ok(reply)
    }

    async fn usm_request(&self, opts: Options, user: &User, pdu: &Pdu) -> Result<Pdu, String> {
        let mut peer = self.peer.lock().await;
        if !peer.discovered() {
            self.discover(opts, user, &mut peer).await?;
        }
        // One resync is allowed: a Report of unknownEngineID or notInTimeWindow has
        // already taught the peer the agent's engine and clock.
        for attempt in 0..2 {
            let msg_id = next_id();
            let bytes = peer.seal(user, msg_id, pdu);
            let outcome = self
                .exchange(opts, &bytes, |reply| match peer.open(user, msg_id, reply) {
                    Ok(answer) if answer.request_id == pdu.request_id && answer.kind == Kind::Response => Some(Ok(Ok(answer))),
                    Ok(_) => None,
                    Err(Refusal::Report(why @ ("notInTimeWindow" | "unknownEngineID"))) => Some(Ok(Err(why))),
                    Err(Refusal::Report(why)) => Some(Err(why.to_string())),
                    // A reply for another message, or forged: wait for the right one.
                    Err(Refusal::Invalid("The SNMPv3 reply doesn’t match the request.")) => None,
                    Err(Refusal::Invalid(why)) => Some(Err(why.to_string())),
                })
                .await?;
            match outcome {
                Ok(answer) => return Ok(answer),
                Err(_) if attempt == 0 => continue,
                Err(_) => break,
            }
        }
        Err("The device kept refusing SNMPv3 timing. Check its clock and engine ID.".into())
    }

    async fn discover(&self, opts: Options, user: &User, peer: &mut Peer) -> Result<(), String> {
        let msg_id = next_id();
        let request = Peer::discovery(msg_id, next_id());
        self.exchange(opts, &request, |reply| {
            let (msg, _) = super::pdu::V3Message::decode(reply).ok()?;
            (msg.msg_id == msg_id).then(|| peer.discover(user, reply).map_err(|r| match r {
                Refusal::Report(why) | Refusal::Invalid(why) => why.to_string(),
            }))
        })
        .await
    }

    /// Runs an operation and returns its values, masked.
    pub async fn run(&self, op: Op, opts: Options) -> Result<Vec<VarBind>, String> {
        let mut values = match op {
            Op::Get(oids) => self.request(opts, Kind::Get, oids).await?.varbinds,
            Op::Next(oids) => self.request(opts, Kind::GetNext, oids).await?.varbinds,
            Op::Bulk { non_repeaters, max_repetitions, oids } => {
                if non_repeaters as usize > oids.len() || max_repetitions == 0 || max_repetitions > MAX_REPETITIONS {
                    return Err(format!("GetBulk takes 1–{MAX_REPETITIONS} repetitions and no more non-repeaters than OIDs."));
                }
                self.request(opts, Kind::GetBulk { non_repeaters, max_repetitions }, oids).await?.varbinds
            }
            Op::Walk { oid, limit } => self.walk(opts, oid, limit.clamp(1, WALK_LIMIT)).await?,
        };
        self.mask(&mut values);
        Ok(values)
    }

    async fn walk(&self, opts: Options, subtree: Vec<u32>, limit: usize) -> Result<Vec<VarBind>, String> {
        let started = Instant::now();
        let mut out: Vec<VarBind> = Vec::new();
        let mut cursor = subtree.clone();
        loop {
            if started.elapsed() > WALK_TIME {
                return Err("The walk took too long. Walk a smaller subtree.".into());
            }
            let want = (limit - out.len()).min(MAX_REPETITIONS as usize) as u32;
            let reply = self.request(opts, Kind::GetBulk { non_repeaters: 0, max_repetitions: want }, vec![cursor.clone()]).await?;
            if reply.varbinds.is_empty() {
                return Ok(out);
            }
            for vb in reply.varbinds {
                if matches!(vb.value, Value::EndOfMibView) || !dashledge_package_core::snmp::within(&subtree, &vb.oid) {
                    return Ok(out);
                }
                if vb.oid <= cursor {
                    return Err("The device returned OIDs out of order.".into());
                }
                cursor = vb.oid.clone();
                out.push(vb);
                if out.len() >= limit {
                    return Ok(out);
                }
            }
        }
    }

    /// Blanks any echo of the community or a passphrase in string values. Short secrets
    /// are blanked only as a whole value, so `public` inside ordinary text isn't mangled
    /// while a value that *is* the community still is.
    fn mask(&self, values: &mut [VarBind]) {
        let secrets: Vec<&[u8]> = match &self.security {
            Security::Community(c) => vec![c.as_slice()],
            Security::Usm { secrets, .. } => secrets.iter().map(|s| s.as_slice()).collect(),
        };
        for vb in values {
            if let Value::String(bytes) | Value::Opaque(bytes) = &mut vb.value {
                for secret in secrets.iter().filter(|s| !s.is_empty()) {
                    mask_bytes(bytes, secret);
                }
            }
        }
    }
}

/// A name often has both kinds of address, IPv6 first, while an SNMP agent listens on IPv4
/// alone unless told otherwise. So ask IPv4 first, then IPv6; `ipv6` when that's the one
/// that answered last time.
fn one_per_family(found: &[SocketAddr], ipv6: bool) -> Vec<SocketAddr> {
    [ipv6, !ipv6].into_iter().filter_map(|v6| found.iter().copied().find(|a| a.is_ipv6() == v6)).collect()
}

/// A short secret, such as the usual communities `public` and `private`, is also an ordinary
/// word: masking it inside a longer text would garble names like `/srv/public`.
fn mask_bytes(bytes: &mut [u8], secret: &[u8]) {
    if secret.len() < 8 {
        if bytes == secret {
            bytes.fill(b'*');
        }
        return;
    }
    let mut i = 0;
    while i + secret.len() <= bytes.len() {
        if &bytes[i..i + secret.len()] == secret {
            bytes[i..i + secret.len()].fill(b'*');
            i += secret.len();
        } else {
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::usm::{agent::Agent as V3Agent, AuthProtocol, Credentials, PrivProtocol};
    use super::*;
    use std::net::UdpSocket as StdSocket;

    /// A fake agent on localhost: `answer` turns each request into zero or more replies.
    fn responder(mut answer: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static) -> u16 {
        let socket = StdSocket::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        socket.set_read_timeout(Some(Duration::from_secs(15))).unwrap();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65_535];
            while let Ok((n, from)) = socket.recv_from(&mut buf) {
                for reply in answer(&buf[..n]) {
                    let _ = socket.send_to(&reply, from);
                }
            }
        });
        port
    }

    fn agent(port: u16, community: &str) -> Agent {
        let url = reqwest::Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        Agent::new(&url, Security::Community(Zeroizing::new(community.as_bytes().to_vec()))).unwrap()
    }

    fn quick() -> Options {
        Options { timeout: Duration::from_millis(300), retries: 1 }
    }

    fn reply_to(request: &[u8], varbinds: Vec<VarBind>) -> Vec<u8> {
        let m = CommunityMessage::decode(request).unwrap();
        CommunityMessage { version: m.version, community: m.community, pdu: Pdu { kind: Kind::Response, request_id: m.pdu.request_id, error_status: 0, error_index: 0, varbinds } }.encode()
    }

    fn oid(s: &str) -> Vec<u32> {
        dashledge_package_core::snmp::parse(s).unwrap()
    }

    fn run(agent: &Agent, op: Op, opts: Options) -> Result<Vec<VarBind>, String> {
        tauri::async_runtime::block_on(agent.run(op, opts))
    }

    #[test]
    fn a_get_returns_values_and_an_echoed_community_comes_back_masked() {
        let port = responder(|req| {
            vec![reply_to(req, vec![
                VarBind { oid: oid("1.3.6.1.2.1.1.5.0"), value: Value::String(b"core-switch".to_vec()) },
                VarBind { oid: oid("1.3.6.1.2.1.1.4.0"), value: Value::String(b"ops; community=s3cret-community".to_vec()) },
            ])]
        });
        let values = run(&agent(port, "s3cret-community"), Op::Get(vec![oid("1.3.6.1.2.1.1.5.0"), oid("1.3.6.1.2.1.1.4.0")]), quick()).unwrap();
        assert_eq!(values[0].value, Value::String(b"core-switch".to_vec()));
        assert_eq!(values[1].value, Value::String(b"ops; community=****************".to_vec()));
    }

    #[test]
    fn a_name_that_contains_the_usual_community_stays_readable() {
        for (text, secret, want) in [("/srv/public", "public", "/srv/public"), ("public", "public", "******"), ("private-lan", "private", "private-lan"), ("x-long-secret-y", "long-secret", "x-***********-y")] {
            let mut bytes = text.as_bytes().to_vec();
            mask_bytes(&mut bytes, secret.as_bytes());
            assert_eq!(String::from_utf8(bytes).unwrap(), want);
        }
    }

    #[test]
    fn a_short_community_is_masked_only_as_a_whole_value() {
        let port = responder(|req| {
            vec![reply_to(req, vec![
                VarBind { oid: oid("1.3.6.1.2.1.1.1.0"), value: Value::String(b"publisher pub".to_vec()) },
                VarBind { oid: oid("1.3.6.1.2.1.1.4.0"), value: Value::String(b"pub".to_vec()) },
            ])]
        });
        let values = run(&agent(port, "pub"), Op::Get(vec![oid("1.3.6.1.2.1.1.1.0"), oid("1.3.6.1.2.1.1.4.0")]), quick()).unwrap();
        assert_eq!(values[0].value, Value::String(b"publisher pub".to_vec()));
        assert_eq!(values[1].value, Value::String(b"***".to_vec()));
    }

    #[test]
    fn garbage_strays_and_other_communities_are_ignored() {
        let port = responder(|req| {
            let m = CommunityMessage::decode(req).unwrap();
            let mut wrong_id = m.clone();
            wrong_id.pdu.request_id ^= 1;
            let mut spoofed = m.clone();
            spoofed.community = b"other".to_vec();
            let good = reply_to(req, vec![VarBind { oid: oid("1.3.6.1.2.1.1.5.0"), value: Value::String(b"ok".to_vec()) }]);
            vec![vec![0x30, 0x82, 0xff], reply_to(&wrong_id.encode(), vec![]), reply_to(&spoofed.encode(), vec![]), good]
        });
        let values = run(&agent(port, "public"), Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), quick()).unwrap();
        assert_eq!(values[0].value, Value::String(b"ok".to_vec()));
    }

    #[test]
    fn an_agent_on_ipv4_answers_though_its_name_also_has_an_ipv6_address() {
        let addrs: Vec<SocketAddr> = ["[fd00::1]:161", "[fd00::2]:161", "10.0.0.2:161", "10.0.0.3:161"].iter().map(|a| a.parse().unwrap()).collect();
        assert_eq!(one_per_family(&addrs, false), [addrs[2], addrs[0]]);
        assert_eq!(one_per_family(&addrs, true), [addrs[0], addrs[2]]);
        assert_eq!(one_per_family(&addrs[..2], false), [addrs[0]]);
        assert!(one_per_family(&[], false).is_empty());
        // localhost's IPv6 address refuses the port; IPv4 answers, and is asked first from then on.
        let port = responder(|request| vec![reply_to(request, vec![VarBind { oid: oid("1.3.6.1.2.1.1.5.0"), value: Value::String(b"host".to_vec()) }])]);
        let url = reqwest::Url::parse(&format!("snmp://localhost:{port}")).unwrap();
        let agent = Agent::new(&url, Security::Community(Zeroizing::new(b"public".to_vec()))).unwrap();
        agent.ipv6.store(true, Ordering::Relaxed);
        assert!(run(&agent, Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), quick()).is_ok());
        assert!(!agent.ipv6.load(Ordering::Relaxed), "it answered on IPv4");
    }

    #[test]
    fn silence_times_out_with_text_that_names_nothing() {
        let tries = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = tries.clone();
        let port = responder(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            vec![]
        });
        let started = Instant::now();
        let err = run(&agent(port, "s3cret-community"), Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), Options { timeout: Duration::from_millis(200), retries: 2 }).unwrap_err();
        assert_eq!(err, NO_ANSWER);
        assert!(err.ends_with(if cfg!(target_os = "macos") { "allows this Mac." } else { "allows this computer." }));
        assert!(!err.contains("127.0.0.1") && !err.contains("s3cret"));
        assert_eq!(tries.load(Ordering::SeqCst), 3, "one try and two retries");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn error_status_becomes_fixed_text() {
        let port = responder(|req| {
            let mut m = CommunityMessage::decode(req).unwrap();
            m.pdu.kind = Kind::Response;
            m.pdu.error_status = 16;
            vec![m.encode()]
        });
        assert!(run(&agent(port, "public"), Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), quick()).unwrap_err().contains("refused access"));
    }

    #[test]
    fn a_walk_stops_at_its_subtree_and_refuses_oids_out_of_order() {
        // ifDescr for three interfaces, then the next column.
        let table: Vec<(Vec<u32>, Value)> = (1..=3)
            .map(|i| (oid(&format!("1.3.6.1.2.1.2.2.1.2.{i}")), Value::String(format!("eth{i}").into_bytes())))
            .chain(std::iter::once((oid("1.3.6.1.2.1.2.2.1.3.1"), Value::Integer(6))))
            .collect();
        let rows = table.clone();
        let port = responder(move |req| {
            let m = CommunityMessage::decode(req).unwrap();
            let Kind::GetBulk { max_repetitions, .. } = m.pdu.kind else { panic!("walks use GetBulk") };
            let after = &m.pdu.varbinds[0].oid;
            let next: Vec<VarBind> = rows.iter().filter(|(o, _)| o > after).take(max_repetitions.min(2) as usize).map(|(o, v)| VarBind { oid: o.clone(), value: v.clone() }).collect();
            let next = if next.is_empty() { vec![VarBind { oid: after.clone(), value: Value::EndOfMibView }] } else { next };
            vec![reply_to(req, next)]
        });
        let values = run(&agent(port, "public"), Op::Walk { oid: oid("1.3.6.1.2.1.2.2.1.2"), limit: 100 }, quick()).unwrap();
        assert_eq!(values.iter().map(|v| v.oid.last().copied().unwrap()).collect::<Vec<_>>(), [1, 2, 3], "stops before ifType");
        let capped = run(&agent(port, "public"), Op::Walk { oid: oid("1.3.6.1.2.1.2.2.1.2"), limit: 2 }, quick()).unwrap();
        assert_eq!(capped.len(), 2);

        let looping = responder(|req| {
            let m = CommunityMessage::decode(req).unwrap();
            let same = m.pdu.varbinds[0].oid.clone();
            let same = if same.len() == 10 { [same, vec![1]].concat() } else { same };
            vec![reply_to(req, vec![VarBind { oid: same, value: Value::Integer(1) }])]
        });
        assert_eq!(run(&agent(looping, "public"), Op::Walk { oid: oid("1.3.6.1.2.1.2.2.1.2"), limit: 100 }, quick()).unwrap_err(), "The device returned OIDs out of order.");
    }

    #[test]
    fn request_sizes_are_bounded() {
        let a = agent(9, "public");
        assert!(run(&a, Op::Get(vec![]), quick()).is_err());
        assert!(run(&a, Op::Get(vec![oid("1.3.6.1.2.1.1.5.0"); MAX_OIDS + 1]), quick()).unwrap_err().contains("1–64"));
        assert!(run(&a, Op::Bulk { non_repeaters: 0, max_repetitions: MAX_REPETITIONS + 1, oids: vec![oid("1.3.6.1.2.1.1")] }, quick()).is_err());
        assert!(run(&a, Op::Bulk { non_repeaters: 2, max_repetitions: 5, oids: vec![oid("1.3.6.1.2.1.1")] }, quick()).is_err());
        let o = Options::clamped(Some(60_000), Some(9));
        assert_eq!((o.timeout, o.retries), (MAX_TIMEOUT, MAX_RETRIES));
        assert_eq!(Options::clamped(Some(5), None).timeout, Duration::from_secs(1));
    }

    #[test]
    fn snmpv3_discovers_the_engine_then_reads_with_auth_and_privacy() {
        let engine = [0x80, 0x00, 0x1f, 0x88, 0x80, 0x11, 0x22, 0x33, 0x44];
        let v3 = V3Agent::new(&engine, Some((AuthProtocol::Sha256, "auth-passphrase")), Some((PrivProtocol::Aes128, "priv-passphrase")));
        let port = responder(move |req| {
            let (msg, _) = super::super::pdu::V3Message::decode(req).unwrap();
            if msg.usm.engine_id.is_empty() {
                return vec![v3.report(msg.msg_id, 4)];
            }
            let (msg_id, user, pdu) = v3.read(req);
            let answer = Pdu { kind: Kind::Response, request_id: pdu.request_id, error_status: 0, error_index: 0,
                varbinds: vec![VarBind { oid: pdu.varbinds[0].oid.clone(), value: Value::String(b"pve; key priv-passphrase".to_vec()) }] };
            vec![v3.reply(msg_id, &user, &answer)]
        });
        let creds = Credentials { user: "dl-authpriv", level: "authPriv", auth_protocol: "SHA-256", auth_passphrase: "auth-passphrase", priv_protocol: "AES-128", priv_passphrase: "priv-passphrase" };
        let secrets = vec![Zeroizing::new(b"auth-passphrase".to_vec()), Zeroizing::new(b"priv-passphrase".to_vec())];
        let url = reqwest::Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        let a = Agent::new(&url, Security::Usm { user: User::new(&creds).unwrap(), secrets }).unwrap();
        let first = run(&a, Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), quick()).unwrap();
        assert_eq!(first[0].value, Value::String(b"pve; key ***************".to_vec()));
        assert!(run(&a, Op::Get(vec![oid("1.3.6.1.2.1.1.3.0")]), quick()).is_ok(), "the engine is remembered");
    }

    #[test]
    fn a_wrong_snmpv3_passphrase_is_named_by_the_agents_report() {
        let engine = [0x80, 0, 0, 0, 1, 2];
        let v3 = V3Agent::new(&engine, Some((AuthProtocol::Sha1, "the-real-passphrase")), None);
        let port = responder(move |req| {
            let (msg, _) = super::super::pdu::V3Message::decode(req).unwrap();
            vec![v3.report(msg.msg_id, if msg.usm.engine_id.is_empty() { 4 } else { 5 })]
        });
        let creds = Credentials { user: "dl", level: "authNoPriv", auth_protocol: "SHA", auth_passphrase: "a-wrong-passphrase", priv_protocol: "", priv_passphrase: "" };
        let url = reqwest::Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        let a = Agent::new(&url, Security::Usm { user: User::new(&creds).unwrap(), secrets: vec![] }).unwrap();
        assert_eq!(run(&a, Op::Get(vec![oid("1.3.6.1.2.1.1.5.0")]), quick()).unwrap_err(), "The SNMPv3 authentication passphrase or protocol is wrong.");
    }
}
