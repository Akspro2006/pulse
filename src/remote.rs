//! Phone remote: a tiny web server on the local network. It serves the phone app (one
//! page) and two endpoints:
//!   GET  /api/state  - live readings and settings as JSON
//!   POST /api/do     - a change, as JSON, e.g. {"profile":2}
//! Both need the pairing key in the X-Pulse-Key header. The key only travels in the QR
//! code's URL fragment, which browsers never send to the server, so it stays out of
//! request lines and logs. Off unless switched on in Pulse.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const PORT: u16 = 47821;

/// The demo has a port of its own, so it runs beside an installed Pulse.
pub fn port() -> u16 {
    if crate::settings::NO_SAVE.load(Ordering::Relaxed) { PORT + 1 } else { PORT }
}

const PAGE: &str = include_str!("../phone/index.html");
const ICON: &[u8] = include_bytes!("../phone/icon.png");
const MANIFEST: &str = r##"{"name":"Pulse","short_name":"Pulse","start_url":"/","display":"standalone","background_color":"#0c1322","theme_color":"#0c1322","icons":[{"src":"/icon.png","sizes":"256x256","type":"image/png"}]}"##;

pub struct Remote {
    stop: Arc<AtomicBool>,
    /// Latest state as JSON, refreshed by the UI thread.
    pub state: Arc<Mutex<String>>,
    /// Unix seconds of the last request from a paired phone.
    pub last_seen: Arc<AtomicU64>,
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // wake the accept() call so the thread can see the flag
        let _ = TcpStream::connect_timeout(&([127, 0, 0, 1], port()).into(), Duration::from_millis(200));
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Starts serving. `on_cmd` gets each change a phone asks for (already authenticated).
pub fn start(bind: [u8; 4], key: String, on_cmd: impl Fn(serde_json::Value) + Send + Sync + 'static) -> Result<Remote, String> {
    let listener = TcpListener::bind((std::net::Ipv4Addr::from(bind), port())).map_err(|e| format!("port {}: {e}", port()))?;
    let stop = Arc::new(AtomicBool::new(false));
    let state = Arc::new(Mutex::new(String::from("{}")));
    let last_seen = Arc::new(AtomicU64::new(0));
    let on_cmd = Arc::new(on_cmd);
    let (st, sta, ls) = (stop.clone(), state.clone(), last_seen.clone());
    std::thread::Builder::new()
        .name("remote".into())
        .spawn(move || {
            for conn in listener.incoming() {
                if st.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(conn) = conn else { continue };
                let (key, sta, ls, on_cmd) = (key.clone(), sta.clone(), ls.clone(), on_cmd.clone());
                std::thread::spawn(move || {
                    let _ = serve(conn, &key, &sta, &ls, &*on_cmd);
                });
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Remote { stop, state, last_seen })
}

fn same(a: &str, b: &str) -> bool {
    // constant time, so the key can't be guessed a character at a time
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn serve(mut c: TcpStream, key: &str, state: &Mutex<String>, last_seen: &AtomicU64, on_cmd: &dyn Fn(serde_json::Value)) -> std::io::Result<()> {
    // only devices on the home network: never anything routed in from outside
    if !c.peer_addr().map(|p| local_net(p.ip())).unwrap_or(false) {
        return Ok(());
    }
    c.set_read_timeout(Some(Duration::from_secs(5)))?;
    // read the head, then the body if there is one (small requests only)
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 2048];
    let head_end = loop {
        let n = c.read(&mut tmp)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
        if buf.len() > 16 * 1024 {
            return respond(&mut c, "413 Payload Too Large", "text/plain", b"too large");
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let (method, path) = (first.next().unwrap_or(""), first.next().unwrap_or("/"));
    let path = path.split('?').next().unwrap_or("/");
    let mut given_key = "";
    let mut len = 0usize;
    for l in lines {
        if let Some((k, v)) = l.split_once(':') {
            let v = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "x-pulse-key" => given_key = v,
                "content-length" => len = v.parse().unwrap_or(0).min(8 * 1024),
                _ => {}
            }
        }
    }
    let given_key = given_key.to_string();
    while buf.len() < head_end + len {
        let n = c.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
    }
    let body = &buf[head_end..(head_end + len).min(buf.len())];

    match (method, path) {
        ("GET", "/") | ("GET", "/index.html") => respond(&mut c, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        ("GET", "/manifest.webmanifest") => respond(&mut c, "200 OK", "application/manifest+json", MANIFEST.as_bytes()),
        ("GET", "/icon.png") => respond(&mut c, "200 OK", "image/png", ICON),
        (_, p) if p.starts_with("/api/") => {
            if !same(&given_key, key) {
                return respond(&mut c, "401 Unauthorized", "application/json", br#"{"error":"pair"}"#);
            }
            last_seen.store(now(), Ordering::Relaxed);
            match (method, p) {
                ("GET", "/api/state") => {
                    let s = state.lock().unwrap().clone();
                    respond(&mut c, "200 OK", "application/json", s.as_bytes())
                }
                ("GET", p) if p.starts_with("/api/icon/") => {
                    let exe = &p["/api/icon/".len()..].replace("%20", " ");
                    let named = cfg!(not(windows)) || exe.ends_with(".exe");
                    let ok = named && !exe.is_empty() && exe.len() < 100 && exe.bytes().all(|b| b.is_ascii_alphanumeric() || b"._- +".contains(&b));
                    match crate::appinfo::png(&exe.to_ascii_lowercase()).filter(|_| ok) {
                        Some(png) => respond(&mut c, "200 OK", "image/png", &png),
                        None => respond(&mut c, "404 Not Found", "application/json", br#"{"error":"none"}"#),
                    }
                }
                ("POST", "/api/do") => match serde_json::from_slice::<serde_json::Value>(body) {
                    Ok(v) if v.is_object() => {
                        on_cmd(v);
                        respond(&mut c, "200 OK", "application/json", b"{\"ok\":true}")
                    }
                    _ => respond(&mut c, "400 Bad Request", "application/json", br#"{"error":"json"}"#),
                },
                _ => respond(&mut c, "404 Not Found", "application/json", br#"{"error":"none"}"#),
            }
        }
        _ => respond(&mut c, "404 Not Found", "text/plain", b"not found"),
    }
}

fn respond(c: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    c.write_all(head.as_bytes())?;
    c.write_all(body)?;
    c.flush()
}

fn local_net(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local(),
        std::net::IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return local_net(v4.into());
            }
            v.is_loopback() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

/// The laptop's address on the local network (the one the default route uses).
/// Connecting a UDP socket sends nothing; it only picks the outgoing interface.
pub fn lan_ip() -> Option<std::net::IpAddr> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

/// A fresh random pairing key (128 bits, from the OS random source).
pub fn new_key() -> String {
    let mut b = [0u8; 16];
    #[cfg(windows)]
    unsafe {
        let _ = windows::Win32::Security::Cryptography::BCryptGenRandom(
            None,
            &mut b,
            windows::Win32::Security::Cryptography::BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        );
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let ok = std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).is_ok();
        assert!(ok, "no random source for the pairing key");
    }
    b.iter().map(|x| format!("{x:02x}")).collect()
}
