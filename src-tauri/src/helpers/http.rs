//! Just enough HTTP/1.1 for the helpers: a server on 127.0.0.1 that takes one request per
//! connection, and reading a message, which the Hue client uses too.
use super::Served;
use ring::constant_time::verify_slices_are_equal;
use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::time::Duration;

/// A request or a response.
#[derive(Debug, Default)]
pub struct Message {
    /// Its first line, such as `GET /v1/rooms HTTP/1.1`.
    pub first: String,
    /// Names in lower case.
    headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}
impl Message {
    pub fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v)
    }
    pub fn method(&self) -> &str {
        self.first.split(' ').next().unwrap_or_default()
    }
    pub fn path(&self) -> &str {
        self.first.split(' ').nth(1).unwrap_or_default()
    }
    pub fn json(&self) -> Option<Value> {
        serde_json::from_slice(&self.body).ok().filter(Value::is_object)
    }
}

pub struct Answer {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}
impl Answer {
    pub fn json(status: u16, value: &Value) -> Self {
        Answer { status, content_type: "application/json", body: value.to_string().into_bytes() }
    }
    pub fn png(body: Vec<u8>) -> Self {
        Answer { status: 200, content_type: "image/png", body }
    }
}

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}
fn line(from: &mut impl BufRead) -> io::Result<String> {
    let mut raw = Vec::new();
    from.take(16 * 1024).read_until(b'\n', &mut raw)?;
    if raw.pop() != Some(b'\n') {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    if raw.last() == Some(&b'\r') {
        raw.pop();
    }
    String::from_utf8(raw).map_err(|_| bad("header"))
}

/// Reads one message with a body of up to `most` bytes.
pub fn read(from: &mut impl BufRead, most: usize) -> io::Result<Message> {
    let mut message = Message { first: line(from)?, ..Default::default() };
    loop {
        let text = line(from)?;
        if text.is_empty() {
            break;
        }
        let (name, value) = text.split_once(':').ok_or_else(|| bad("header"))?;
        if message.headers.len() == 100 {
            return Err(bad("too many headers"));
        }
        message.headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    let mut take = |from: &mut dyn BufRead, size: usize| {
        if size > most - message.body.len() {
            return Err(bad("too long"));
        }
        let start = message.body.len();
        message.body.resize(start + size, 0);
        from.read_exact(&mut message.body[start..])
    };
    let header = |name: &str| message.headers.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    if header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
        loop {
            let size = line(from)?;
            let size = usize::from_str_radix(size.split(';').next().unwrap_or_default().trim(), 16).map_err(|_| bad("chunk"))?;
            if size == 0 {
                while !line(from)?.is_empty() {}
                break;
            }
            take(from, size)?;
            line(from)?;
        }
    } else if let Some(size) = header("content-length") {
        take(from, size.parse().map_err(|_| bad("length"))?)?;
    }
    Ok(message)
}

fn write(to: &mut impl Write, answer: &Answer) -> io::Result<()> {
    write!(to, "HTTP/1.1 {} -\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        answer.status, answer.content_type, answer.body.len())?;
    to.write_all(&answer.body)?;
    to.flush()
}

/// Requests answered at once. A widget sends a few; more is a mistake.
const AT_ONCE: usize = 32;

/// Listens on a free port of 127.0.0.1 and answers requests that carry the key.
pub fn serve(key: String, answer: fn(&Message) -> Answer) -> Result<Served, String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let (expected, host) = (Arc::new(format!("Bearer {key}")), Arc::new(format!("127.0.0.1:{port}")));
    let busy = Arc::new(AtomicUsize::new(0));
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            };
            if busy.fetch_add(1, SeqCst) >= AT_ONCE {
                busy.fetch_sub(1, SeqCst);
                continue;
            }
            let (expected, host, busy) = (expected.clone(), host.clone(), busy.clone());
            std::thread::spawn(move || {
                let _ = one(stream, &expected, &host, answer);
                busy.fetch_sub(1, SeqCst);
            });
        }
    });
    Ok(Served { port, key })
}
fn one(stream: TcpStream, expected: &str, host: &str, answer: fn(&Message) -> Answer) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(15)))?;
    stream.set_write_timeout(Some(Duration::from_secs(15)))?;
    let mut reader = BufReader::new(&stream);
    let request = match read(&mut reader, 4096) {
        Ok(request) => request,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => return write(&mut &stream, &Answer::json(400, &json!({"error": "Ungültige Anfrage"}))),
        Err(e) => return Err(e),
    };
    let reply = if request.header("host") != host {
        Answer::json(403, &json!({"error": "Nur auf diesem Mac"}))
    } else if verify_slices_are_equal(request.header("authorization").as_bytes(), expected.as_bytes()).is_err() {
        Answer::json(401, &json!({"error": "Schlüssel abgelehnt"}))
    } else {
        // A bug in one helper answers as one instead of leaving the widget waiting.
        std::panic::catch_unwind(|| answer(&request)).unwrap_or_else(|_| Answer::json(500, &json!({"error": "Fehler im Helfer"})))
    };
    write(&mut &stream, &reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut out = String::new();
        stream.read_to_string(&mut out).unwrap();
        out
    }

    #[test]
    fn a_helper_answers_only_its_key_on_its_own_address() {
        let served = serve("secret".into(), |r| Answer::json(200, &json!({"path": r.path(), "body": r.json()}))).unwrap();
        let send = |host: &str, key: &str| ask(served.port, &format!("POST /v1/x HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {key}\r\nContent-Length: 7\r\n\r\n{{\"a\":1}}"));
        let host = format!("127.0.0.1:{}", served.port);
        assert!(send(&host, "secret").ends_with(r#"{"body":{"a":1},"path":"/v1/x"}"#));
        assert!(send(&host, "secreT").starts_with("HTTP/1.1 401"));
        assert!(send("evil.example", "secret").starts_with("HTTP/1.1 403"), "a page that points its name here");
        assert!(ask(served.port, &format!("GET / HTTP/1.1\r\nHost: {host}\r\nContent-Length: 99999\r\n\r\n")).starts_with("HTTP/1.1 400"));
    }

    #[test]
    fn chunked_and_plain_bodies_are_read_and_long_ones_refused() {
        let chunked = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4;x=1\r\nWiki\r\n5\r\npedia\r\n0\r\n\r\nnext";
        let mut from = BufReader::new(chunked.as_bytes());
        assert_eq!(read(&mut from, 100).unwrap().body, b"Wikipedia");
        let mut rest = String::new();
        from.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "next", "the next answer on a kept connection");
        assert!(read(&mut BufReader::new(chunked.as_bytes()), 8).is_err());
        assert!(read(&mut BufReader::new("GET / HTTP/1.1\r\nContent-Length: 5\r\n\r\nab".as_bytes()), 100).is_err());
    }
}
