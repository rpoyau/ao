//! Loopback display adapter. Only a local file change can trigger a rebuild.
//! An HTTP request can only read the last verified revision.
use super::Page;
use std::{
    fs,
    io::{self, Read, Write},
    net::{TcpListener, TcpStream},
    rc::Rc,
    time::{Duration, Instant, SystemTime},
};

const HEADER_LIMIT: usize = 8192;
const CLIENT_LIMIT: usize = 16;
const QUIET: Duration = Duration::from_millis(90);
type Reply = Rc<[u8]>;

fn reply(status: &str, kind: &str, body: &str) -> Reply {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         Cross-Origin-Resource-Policy: same-origin\r\n\
         Content-Security-Policy: default-src 'none'; frame-ancestors 'none'; base-uri 'none'; \
         connect-src 'self'; frame-src 'self' about:; style-src 'unsafe-inline'; script-src 'unsafe-inline'; \
         font-src data:; img-src data: blob:\r\n"
    );
    if status != "204 No Content" {
        out.push_str(&format!(
            "Content-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    out.push_str("\r\n");
    out.push_str(body);
    Rc::from(out.as_bytes())
}

fn status(code: &str) -> Reply {
    reply(code, "text/plain", "")
}

#[derive(Debug, PartialEq)]
enum Target<'a> {
    Page,
    Changes(&'a str),
    Icon,
}

fn target<'a>(bytes: &'a [u8], host: &str) -> Result<Target<'a>, &'static str> {
    const BAD: &str = "400 Bad Request";
    const DENY: &str = "403 Forbidden";
    let head = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.strip_suffix("\r\n\r\n"))
        .ok_or(BAD)?;
    let mut lines = head.split("\r\n");
    let path = lines
        .next()
        .and_then(|s| s.strip_prefix("GET "))
        .and_then(|s| s.strip_suffix(" HTTP/1.1"))
        .filter(|s| s.bytes().all(|c| c.is_ascii_graphic()))
        .ok_or(BAD)?;
    let mut got_host = false;
    for line in lines {
        let (field, raw) = line.split_once(':').ok_or(BAD)?;
        if field.is_empty()
            || !field
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !raw.bytes().all(|c| c == b'\t' || (32..127).contains(&c))
        {
            return Err(BAD);
        }
        let value = raw.trim();
        match field.to_ascii_lowercase().as_str() {
            "host" if got_host || value != host => return Err(DENY),
            "host" => got_host = true,
            "origin" if value.strip_prefix("http://") != Some(host) => return Err(DENY),
            "sec-fetch-site" if !matches!(value, "same-origin" | "none") => return Err(DENY),
            "transfer-encoding" | "upgrade" => return Err(BAD),
            "content-length" if value != "0" => return Err(BAD),
            _ => (),
        }
    }
    if !got_host {
        return Err(DENY);
    }
    match path {
        "/" => Ok(Target::Page),
        "/favicon.ico" => Ok(Target::Icon),
        _ => {
            let since = path
                .strip_prefix("/changes?since=")
                .ok_or("404 Not Found")?;
            if since.len() > 128
                || !since
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._~-".contains(&c))
            {
                return Err(BAD);
            }
            Ok(Target::Changes(since))
        }
    }
}

struct Published {
    rev: String,
    html: Reply,
    data: Reply,
    stale: bool,
}

impl Published {
    fn new(page: Page) -> Self {
        Self {
            rev: page.rev,
            html: reply("200 OK", "text/html", &page.html),
            data: reply("200 OK", "application/json", &page.data),
            stale: false,
        }
    }

    fn answer(&self, header: &[u8], host: &str) -> Reply {
        match target(header, host) {
            Ok(Target::Page) => self.html.clone(),
            Ok(Target::Changes(_)) if self.stale => reply(
                "503 Service Unavailable",
                "text/plain",
                "Input unavailable. Keeping the last verified revision.\n",
            ),
            Ok(Target::Changes(s)) if s != self.rev => self.data.clone(),
            Ok(_) => status("204 No Content"),
            Err(code) => status(code),
        }
    }
}

// Both phases have absolute deadlines. Each pass takes at most one nonblocking
// read or write per socket, with no extra threads or unbounded request queues.
struct Client {
    stream: TcpStream,
    head: Vec<u8>,
    output: Option<Reply>,
    sent: usize,
    until: Instant,
}
impl Client {
    fn step(&mut self, page: &Published, host: &str) -> bool {
        if Instant::now() >= self.until {
            return false;
        }
        if let Some(packet) = &self.output {
            return match self.stream.write(&packet[self.sent..]) {
                Ok(0) => false,
                Ok(n) => {
                    self.sent += n;
                    self.sent < packet.len()
                }
                Err(e) => e.kind() == io::ErrorKind::WouldBlock,
            };
        }
        let mut buf = [0u8; HEADER_LIMIT];
        match self.stream.read(&mut buf[..HEADER_LIMIT - self.head.len()]) {
            Ok(0) => return false,
            Ok(n) => self.head.extend_from_slice(&buf[..n]),
            Err(e) => return e.kind() == io::ErrorKind::WouldBlock,
        }
        self.output = Some(if self.head.windows(4).any(|s| s == b"\r\n\r\n") {
            page.answer(&self.head, host)
        } else if self.head.len() == HEADER_LIMIT {
            status("431 Request Header Fields Too Large")
        } else {
            return true;
        });
        self.until = Instant::now() + Duration::from_secs(10);
        true
    }
}

#[derive(PartialEq)]
struct Stamp {
    size: u64,
    modified: SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}
fn stamp(path: &str) -> Option<Stamp> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let m = fs::metadata(path).ok()?;
    if !m.is_file() {
        return None;
    }
    Some(Stamp {
        size: m.len(),
        modified: m.modified().ok()?,
        #[cfg(unix)]
        identity: (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()),
    })
}

pub(super) fn serve(
    port: u16,
    paths: &[&str],
    mut build: impl FnMut() -> Result<Page, String>,
) -> Result<(), String> {
    let files = || paths.iter().map(|p| stamp(p)).collect::<Vec<_>>();
    let mut observed = files();
    if observed.contains(&None) {
        return Err("expected readable regular JITUI inputs".into());
    }
    let mut page = Published::new(build()?);
    if observed != files() {
        return Err("inputs changed during initial projection".into());
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let host = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .to_string();
    writeln!(io::stdout(), "http://{host}/").map_err(|e| e.to_string())?;
    io::stdout().flush().map_err(|e| e.to_string())?;

    let mut clients: Vec<Client> = Vec::new();
    let mut due = None;
    let mut next_scan = Instant::now();
    loop {
        let now = Instant::now();
        if now >= next_scan {
            next_scan = now + Duration::from_millis(50);
            let current = files();
            if current != observed {
                observed = current;
                due = Some(now + QUIET);
            } else if due.is_some_and(|d| d <= now) {
                let next = if observed.contains(&None) {
                    Err("missing JITUI input".into())
                } else {
                    build()
                };
                // Discard a revision that straddles a replacement or edit.
                if files() == observed {
                    match next {
                        Ok(p) => {
                            page = Published::new(p);
                            due = None;
                        }
                        Err(error) => {
                            if !page.stale {
                                eprintln!("JITUI kept the prior revision. {error}");
                            }
                            page.stale = true;
                            due = Some(Instant::now() + Duration::from_secs(2));
                        }
                    }
                }
            }
        }
        while clients.len() < CLIENT_LIMIT {
            match listener.accept() {
                Ok((stream, peer)) => {
                    if peer.ip().is_loopback() && stream.set_nonblocking(true).is_ok() {
                        clients.push(Client {
                            stream,
                            head: Vec::new(),
                            output: None,
                            sent: 0,
                            until: Instant::now() + Duration::from_secs(2),
                        });
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e.to_string()),
            }
        }
        clients.retain_mut(|c| c.step(&page, &host));
        std::thread::sleep(Duration::from_millis(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "127.0.0.1:3030";
    fn get(path: &str, extra: &str) -> Vec<u8> {
        format!("GET {path} HTTP/1.1\r\nHost: {HOST}\r\n{extra}\r\n").into_bytes()
    }

    #[test]
    fn accepts_only_the_same_origin_and_the_declared_views() {
        assert_eq!(
            target(&get("/", "Sec-Fetch-Site: none\r\n"), HOST),
            Ok(Target::Page)
        );
        assert_eq!(
            target(
                &get("/changes?since=a9-f", "Origin: http://127.0.0.1:3030\r\n"),
                HOST
            ),
            Ok(Target::Changes("a9-f"))
        );
        for bad in [
            "Host: 127.0.0.1:3030\r\n",
            "Origin: https://example.org\r\n",
            "Origin: null\r\n",
            "Sec-Fetch-Site: cross-site\r\n",
            "Content-Length: 2\r\n",
            "Transfer-Encoding: chunked\r\n",
            " Host: localhost\r\n",
        ] {
            assert!(target(&get("/", bad), HOST).is_err());
        }
        for path in ["/..", "/file", "/changes?since=x&path=y", "/?other"] {
            assert!(target(&get(path, ""), HOST).is_err());
        }
        assert!(target(&get("/", ""), "localhost:3030").is_err());
        assert!(target(b"GET / HTTP/1.1\r\n\r\n", HOST).is_err());
        assert!(target(b"PUT / HTTP/1.1\r\nHost: 127.0.0.1:3030\r\n\r\n", HOST).is_err());
    }

    #[test]
    fn stale_input_cannot_displace_last_verified_publication() {
        let mut page = Published::new(Page {
            rev: "abc".into(),
            data: "{\"rev\":\"abc\"}".into(),
            html: "<p>Ω</p>".into(),
        });
        let poll = |rev| get(&format!("/changes?since={rev}"), "");
        assert!(page
            .answer(&poll("abc"), HOST)
            .starts_with(b"HTTP/1.1 204 "));
        assert!(page
            .answer(&poll("old"), HOST)
            .ends_with(br#"{"rev":"abc"}"#));
        page.stale = true;
        assert!(page
            .answer(&poll("old"), HOST)
            .starts_with(b"HTTP/1.1 503 "));
        assert!(page
            .answer(&get("/", ""), HOST)
            .ends_with("<p>Ω</p>".as_bytes()));
    }
}
