//! Polaczenia wychodzace: bezposrednio albo przez proxy konta.
//! Zasada: jesli konto ma ustawione proxy, nigdy nie laczy sie bez niego.
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use base64::prelude::*;

const TIMEOUT: Duration = Duration::from_secs(10);

/// Blad z wiadomoscia dla czlowieka. `fatal`: ponawianie nic nie da, trzeba cos zmienic.
#[derive(Debug, Clone, PartialEq)]
pub struct Fail {
    pub msg: String,
    pub fatal: bool,
}

impl Fail {
    pub fn new(msg: impl Into<String>) -> Self {
        Fail { msg: msg.into(), fatal: false }
    }

    pub fn fatal(msg: impl Into<String>) -> Self {
        Fail { msg: msg.into(), fatal: true }
    }
}

pub type Net<T> = Result<T, Fail>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Socks5,
    Socks4,
    Http,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Proxy {
    pub kind: Option<Kind>,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
}

fn unescape(s: &str) -> String {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let hex = s.get(i + 1..i + 3).filter(|_| b[i] == b'%').and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_owned())
}

/// host:port, host:port:user:haslo albo [typ://]user:haslo@host:port. Pusty tekst = brak proxy.
pub fn parse_proxy(text: &str) -> Net<Option<Proxy>> {
    let mut s = text.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let mut kind = None;
    let scheme = s.split_once("://");
    if let Some((name, rest)) = scheme {
        kind = Some(match name.to_ascii_lowercase().as_str() {
            "socks5" | "socks5h" | "socks" => Kind::Socks5,
            "socks4" | "socks4a" => Kind::Socks4,
            "http" | "https" => Kind::Http,
            _ => return Err(Fail::fatal(format!("Nieznany typ proxy: {name}"))),
        });
        s = rest.trim_end_matches('/');
    }
    let (mut user, mut pass) = (String::new(), String::new());
    let mut address = s.to_owned();
    if let Some((cred, rest)) = s.rsplit_once('@') {
        let (u, p) = cred.split_once(':').unwrap_or((cred, ""));
        let fix = |v: &str| if scheme.is_some() { unescape(v) } else { v.to_owned() };
        (user, pass) = (fix(u), fix(p));
        address = rest.to_owned();
    } else {
        let parts: Vec<&str> = s.splitn(4, ':').collect();
        if let [host, port, u, p] = parts[..] {
            (user, pass) = (u.to_owned(), p.to_owned());
            address = format!("{host}:{port}");
        }
    }
    let good = address.split_once(':').and_then(|(host, port)| {
        let ok = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
        Some((host.to_owned(), port.parse::<u16>().ok().filter(|p| ok && *p > 0)?))
    });
    let (host, port) = good.ok_or_else(|| Fail::fatal("Proxy wpisz jako IP:PORT:LOGIN:HASŁO"))?;
    Ok(Some(Proxy { kind, host, port, user, pass }))
}

fn dial(host: &str, port: u16) -> std::io::Result<TcpStream> {
    let mut last = std::io::Error::new(std::io::ErrorKind::NotFound, "nie ma takiego adresu");
    for addr in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&addr, TIMEOUT) {
            Ok(s) => {
                s.set_nodelay(true)?;
                return Ok(s);
            }
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Krotki, zrozumialy powod bledu sieci.
pub fn why(e: &std::io::Error) -> String {
    use std::io::ErrorKind::*;
    match e.kind() {
        TimedOut | WouldBlock => "brak odpowiedzi".into(),
        ConnectionRefused => "serwer jest wyłączony albo zły port".into(),
        ConnectionReset | ConnectionAborted | BrokenPipe | UnexpectedEof => "połączenie zostało zerwane".into(),
        NotFound => "nie ma takiego adresu".into(),
        HostUnreachable | NetworkUnreachable => "brak drogi do serwera".into(),
        _ if e.to_string().contains("lookup") || matches!(e.raw_os_error(), Some(11001 | 11004)) => "nie ma takiego adresu".into(),
        _ => e.to_string(),
    }
}

#[derive(Debug)]
enum Step {
    /// Zly login albo haslo.
    Auth,
    /// Pod adresem nie ma proxy.
    Gone,
    /// Proxy dziala, ale nie laczy z tym serwerem.
    Refused(String),
    /// Rozmowa sie nie udala: moze to inny typ proxy.
    Odd(&'static str),
}

impl From<std::io::Error> for Step {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        match e.kind() {
            TimedOut | WouldBlock => Step::Odd("Proxy nie odpowiada"),
            _ => Step::Odd("Proxy zerwało połączenie"),
        }
    }
}

impl From<Step> for Fail {
    fn from(s: Step) -> Self {
        match s {
            Step::Auth => Fail::fatal("Zły login lub hasło proxy"),
            Step::Gone => Fail::new("Nie można połączyć się z proxy"),
            Step::Refused(m) => Fail::new(m),
            Step::Odd(m) => Fail::new(m),
        }
    }
}

fn to_proxy(p: &Proxy) -> Result<TcpStream, Step> {
    let s = dial(&p.host, p.port).map_err(|_| Step::Gone)?;
    s.set_read_timeout(Some(TIMEOUT))?;
    s.set_write_timeout(Some(TIMEOUT))?;
    Ok(s)
}

fn socks5(p: &Proxy, host: &str, port: u16) -> Result<TcpStream, Step> {
    const ODD: Step = Step::Odd("Proxy odpowiedziało niezrozumiale");
    let mut s = to_proxy(p)?;
    s.write_all(if p.user.is_empty() { &[5, 1, 0] } else { &[5, 2, 0, 2] })?;
    let mut two = [0; 2];
    s.read_exact(&mut two)?;
    match two {
        [5, 0] => {}
        [5, 2] => {
            if p.user.len() > 255 || p.pass.len() > 255 {
                return Err(Step::Auth);
            }
            let mut m = vec![1, p.user.len() as u8];
            m.extend(p.user.as_bytes());
            m.push(p.pass.len() as u8);
            m.extend(p.pass.as_bytes());
            s.write_all(&m)?;
            // Czesc proxy po zlym hasle po prostu zamyka polaczenie.
            s.read_exact(&mut two).map_err(|e| if e.kind() == std::io::ErrorKind::UnexpectedEof { Step::Auth } else { e.into() })?;
            if two[1] != 0 {
                return Err(Step::Auth);
            }
        }
        [5, 255] => return Err(Step::Auth),
        _ => return Err(ODD),
    }
    let mut m = vec![5, 1, 0];
    match host.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => {
            m.push(1);
            m.extend(ip.octets());
        }
        Ok(IpAddr::V6(ip)) => {
            m.push(4);
            m.extend(ip.octets());
        }
        Err(_) => {
            m.extend([3, host.len().min(255) as u8]);
            m.extend(&host.as_bytes()[..host.len().min(255)]);
        }
    }
    m.extend(port.to_be_bytes());
    s.write_all(&m)?;
    let mut head = [0; 4];
    s.read_exact(&mut head)?;
    if head[0] != 5 {
        return Err(ODD);
    }
    if head[1] != 0 {
        let reason = match head[1] {
            2 => "to proxy nie pozwala na takie połączenie",
            3 | 4 => "nie ma drogi do serwera",
            5 => "serwer nie przyjmuje połączeń",
            6 => "serwer nie odpowiada",
            _ => "błąd po stronie proxy",
        };
        return Err(Step::Refused(format!("Proxy odmówiło połączenia z serwerem: {reason}")));
    }
    let rest = match head[3] {
        1 => 4,
        4 => 16,
        _ => {
            let mut n = [0];
            s.read_exact(&mut n)?;
            n[0] as usize
        }
    };
    s.read_exact(&mut vec![0; rest + 2])?;
    Ok(s)
}

fn socks4(p: &Proxy, host: &str, port: u16) -> Result<TcpStream, Step> {
    let mut s = to_proxy(p)?;
    let mut m = vec![4, 1];
    m.extend(port.to_be_bytes());
    let ip = host.parse::<std::net::Ipv4Addr>();
    m.extend(ip.as_ref().map_or([0, 0, 0, 1], |i| i.octets()));
    m.extend(p.user.as_bytes());
    m.push(0);
    if ip.is_err() {
        m.extend(host.as_bytes());
        m.push(0);
    }
    s.write_all(&m)?;
    let mut r = [0; 8];
    s.read_exact(&mut r)?;
    if r[1] != 90 {
        return Err(Step::Refused("Proxy odmówiło połączenia z serwerem".into()));
    }
    Ok(s)
}

fn http_connect(p: &Proxy, host: &str, port: u16) -> Result<TcpStream, Step> {
    let mut s = to_proxy(p)?;
    let mut m = format!("CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\n");
    if !p.user.is_empty() {
        m += &format!("Proxy-Authorization: Basic {}\r\n", BASE64_STANDARD.encode(format!("{}:{}", p.user, p.pass)));
    }
    m += "\r\n";
    s.write_all(m.as_bytes())?;
    // Bajt po bajcie, zeby nie zabrac poczatku danych serwera.
    let head = read_head(&mut s)?;
    match status(&head) {
        200 => Ok(s),
        407 => Err(Step::Auth),
        0 => Err(Step::Odd("Proxy odpowiedziało niezrozumiale")),
        n => Err(Step::Refused(format!("Proxy odmówiło połączenia z serwerem ({n})"))),
    }
}

fn read_head(s: &mut impl Read) -> std::io::Result<String> {
    let mut got = Vec::new();
    let mut b = [0];
    while !got.ends_with(b"\r\n\r\n") {
        if got.len() > 32768 {
            return Err(std::io::Error::other("zbyt długi nagłówek"));
        }
        s.read_exact(&mut b)?;
        got.push(b[0]);
    }
    Ok(String::from_utf8_lossy(&got).into_owned())
}

fn status(head: &str) -> u16 {
    let ok = head.starts_with("HTTP/1.");
    head.split(' ').nth(1).filter(|_| ok).and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

/// Laczy z host:port. Bez podanego typu probuje SOCKS5, a potem HTTP, i zapamietuje, co zadzialalo.
pub fn connect(proxy: Option<&Proxy>, host: &str, port: u16) -> Net<TcpStream> {
    static KNOWN: LazyLock<Mutex<HashMap<String, Kind>>> = LazyLock::new(Default::default);
    let Some(p) = proxy else {
        return dial(host, port).map_err(|e| Fail::new(format!("Nie można połączyć się z serwerem: {}", why(&e))));
    };
    let key = format!("{}:{}", p.host, p.port);
    let go = |kind| match kind {
        Kind::Socks5 => socks5(p, host, port),
        Kind::Socks4 => socks4(p, host, port),
        Kind::Http => http_connect(p, host, port),
    };
    let known = p.kind.or_else(|| KNOWN.lock().unwrap().get(&key).copied());
    let stream = match known {
        Some(kind) => go(kind)?,
        None => match go(Kind::Socks5) {
            Ok(s) => {
                KNOWN.lock().unwrap().insert(key, Kind::Socks5);
                s
            }
            Err(Step::Odd(first)) => match go(Kind::Http) {
                Ok(s) => {
                    KNOWN.lock().unwrap().insert(key, Kind::Http);
                    s
                }
                Err(Step::Odd(_)) => return Err(Fail::new(first)),
                Err(e) => return Err(e.into()),
            },
            Err(e) => return Err(e.into()),
        },
    };
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(stream)
}

/// Adres serwera tak, jak rozumie go gra: port z tekstu, inaczej rekord SRV, inaczej 25565.
pub fn resolve_server(text: &str) -> Net<(String, u16)> {
    let text = text.trim();
    if let Some((host, port)) = text.split_once(':') {
        let port = port.parse().map_err(|_| Fail::fatal("Zły adres serwera"))?;
        return Ok((host.to_owned(), port));
    }
    if text.is_empty() {
        return Err(Fail::fatal("Zły adres serwera"));
    }
    if text.parse::<IpAddr>().is_err()
        && text.contains('.')
        && let Some(found) = srv::lookup(&format!("_minecraft._tcp.{text}"))
    {
        return Ok(found);
    }
    Ok((text.to_owned(), 25565))
}

#[cfg(windows)]
mod srv {
    use std::ptr::null_mut;
    use windows_sys::Win32::NetworkManagement::Dns::*;

    pub fn lookup(name: &str) -> Option<(String, u16)> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut list: *mut DNS_RECORDW = null_mut();
        // SAFETY: nazwa konczy sie zerem, a liste zwalniamy dokladnie raz.
        unsafe {
            let bad = DnsQuery_W(wide.as_ptr(), DNS_TYPE_SRV, DNS_QUERY_STANDARD, null_mut(), &mut list as *mut _ as *mut _, null_mut());
            if bad != 0 {
                return None;
            }
            let mut found = None;
            let mut at = list;
            while !at.is_null() && found.is_none() {
                if (*at).wType == DNS_TYPE_SRV {
                    let srv = &(*at).Data.Srv;
                    let target = srv.pNameTarget;
                    let len = (0..).take_while(|&i| *target.add(i) != 0).count();
                    let host = String::from_utf16_lossy(std::slice::from_raw_parts(target, len));
                    found = Some((host.trim_end_matches('.').to_owned(), srv.wPort));
                }
                at = (*at).pNext;
            }
            DnsFree(list as *const _, DnsFreeRecordList);
            found.filter(|(h, p)| !h.is_empty() && *p > 0)
        }
    }
}

#[cfg(not(windows))]
mod srv {
    use std::net::UdpSocket;
    use std::time::Duration;

    pub fn lookup(name: &str) -> Option<(String, u16)> {
        let conf = std::fs::read_to_string("/etc/resolv.conf").ok()?;
        let server = conf.lines().find_map(|l| l.strip_prefix("nameserver ")).map(str::trim)?.to_owned();
        let mut q = vec![0x4b, 0x4d, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for part in name.split('.') {
            q.push(part.len() as u8);
            q.extend(part.as_bytes());
        }
        q.extend([0, 0, 33, 0, 1]);
        let s = UdpSocket::bind("0.0.0.0:0").ok()?;
        s.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
        s.send_to(&q, (server.as_str(), 53)).ok()?;
        let mut b = [0; 1500];
        let n = s.recv(&mut b).ok()?;
        let b = &b[..n];
        let answers = u16::from_be_bytes([*b.get(6)?, *b.get(7)?]);
        let mut at = q.len();
        for _ in 0..answers {
            name_at(b, &mut at)?;
            let kind = u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]);
            let len = u16::from_be_bytes([*b.get(at + 8)?, *b.get(at + 9)?]) as usize;
            at += 10;
            if kind == 33 {
                let port = u16::from_be_bytes([*b.get(at + 4)?, *b.get(at + 5)?]);
                return Some((name_at(b, &mut (at + 6))?, port));
            }
            at += len;
        }
        None
    }

    fn name_at(b: &[u8], at: &mut usize) -> Option<String> {
        let mut out: Vec<String> = Vec::new();
        let mut i = *at;
        let mut jumped = false;
        for _ in 0..128 {
            let n = *b.get(i)? as usize;
            if n & 0xc0 == 0xc0 {
                let to = (n & 0x3f) << 8 | *b.get(i + 1)? as usize;
                if !jumped {
                    *at = i + 2;
                }
                jumped = true;
                i = to;
            } else if n == 0 {
                if !jumped {
                    *at = i + 1;
                }
                return Some(out.join("."));
            } else {
                out.push(String::from_utf8_lossy(b.get(i + 1..i + 1 + n)?).into_owned());
                i += n + 1;
            }
        }
        None
    }
}

// ---- HTTP ----

pub trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(url: &str) -> Net<Url> {
    let bad = || Fail::new("Zły adres strony");
    let (scheme, rest) = url.split_once("://").ok_or_else(bad)?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return Err(bad()),
    };
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (host, tail) = rest.split_at(cut);
    let host = host.rsplit('@').next().unwrap_or(host);
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) => (h, p.parse().map_err(|_| bad())?),
        None => (host, if secure { 443 } else { 80 }),
    };
    let tail = tail.split('#').next().unwrap_or("");
    // Znaki nowej linii w adresie z serwera nie moga dopisac wlasnych naglowkow.
    if host.is_empty() || url.chars().any(|c| c.is_control() || c == ' ') {
        return Err(bad());
    }
    let path = if tail.starts_with('/') { tail.to_owned() } else { format!("/{tail}") };
    Ok(Url { secure, host: host.to_owned(), port, path })
}

fn tls(host: &str, tcp: TcpStream) -> Net<Box<dyn Stream>> {
    static CONFIG: LazyLock<Arc<rustls::ClientConfig>> = LazyLock::new(|| {
        let mut roots = rustls::RootCertStore { roots: webpki_roots::TLS_SERVER_ROOTS.to_vec() };
        // Certyfikaty z systemu: antywirusy podstawiaja wlasny.
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().expect("tls");
        Arc::new(config.with_root_certificates(roots).with_no_client_auth())
    });
    let name = rustls::pki_types::ServerName::try_from(host.to_owned()).map_err(|_| Fail::new("Zły adres strony"))?;
    let conn = rustls::ClientConnection::new(CONFIG.clone(), name).map_err(|e| Fail::new(format!("Błąd szyfrowania: {e}")))?;
    Ok(Box::new(rustls::StreamOwned::new(conn, tcp)))
}

pub struct Reply {
    pub status: u16,
    /// Surowy naglowek razem z pusta linia na koncu.
    pub head: String,
    pub stream: Box<dyn Stream>,
}

impl Reply {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().skip(1).find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name))).map(|(_, v)| v.trim())
    }

    /// Cala tresc, do 64 MB: miesci sie w tym takze nowa wersja programu.
    pub fn body(mut self) -> Net<Vec<u8>> {
        const MAX: u64 = 1 << 26;
        let broken = |e: std::io::Error| Fail::new(format!("Błąd pobierania: {}", why(&e)));
        let mut out = Vec::new();
        if self.header("transfer-encoding").is_some_and(|v| v.eq_ignore_ascii_case("chunked")) {
            loop {
                let mut line = Vec::new();
                while !line.ends_with(b"\r\n") {
                    let mut b = [0];
                    self.stream.read_exact(&mut b).map_err(broken)?;
                    line.push(b[0]);
                    if line.len() > 256 {
                        return Err(Fail::new("Błąd pobierania"));
                    }
                }
                let size = String::from_utf8_lossy(&line).trim().split(';').next().and_then(|s| u64::from_str_radix(s, 16).ok());
                let size = size.filter(|s| s + out.len() as u64 <= MAX).ok_or_else(|| Fail::new("Błąd pobierania"))?;
                if size == 0 {
                    return Ok(out);
                }
                let at = out.len();
                out.resize(at + size as usize, 0);
                self.stream.read_exact(&mut out[at..]).map_err(broken)?;
                self.stream.read_exact(&mut [0; 2]).map_err(broken)?;
            }
        }
        match self.header("content-length").and_then(|v| v.parse::<u64>().ok()) {
            Some(n) => {
                out.resize(n.min(MAX) as usize, 0);
                self.stream.read_exact(&mut out).map_err(broken)?;
            }
            // Bez dlugosci tresc konczy sie razem z polaczeniem; TLS bywa wtedy zamykany niegrzecznie.
            None => match (&mut self.stream).take(MAX).read_to_end(&mut out) {
                Err(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => return Err(broken(e)),
                _ => {}
            },
        }
        Ok(out)
    }
}

pub fn request(proxy: Option<&Proxy>, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Net<Reply> {
    let u = parse_url(url)?;
    let tcp = connect(proxy, &u.host, u.port)?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(20)));
    let mut stream: Box<dyn Stream> = if u.secure { tls(&u.host, tcp)? } else { Box::new(tcp) };
    let host = if u.port == if u.secure { 443 } else { 80 } { u.host.clone() } else { format!("{}:{}", u.host, u.port) };
    let mut m = format!("{method} {} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept-Encoding: identity\r\n", u.path);
    for (k, v) in headers {
        m += &format!("{k}: {v}\r\n");
    }
    if let Some(b) = body {
        m += &format!("Content-Length: {}\r\n", b.len());
    }
    m += "\r\n";
    let mut all = m.into_bytes();
    all.extend(body.unwrap_or_default());
    let broken = |e: std::io::Error| Fail::new(format!("Nie można połączyć się ze stroną {}: {}", u.host, why(&e)));
    stream.write_all(&all).and_then(|_| stream.flush()).map_err(broken)?;
    let head = read_head(&mut stream).map_err(broken)?;
    Ok(Reply { status: status(&head), head, stream })
}

/// Sprawdza proxy tak, jak uzyje go gra, i podaje IP widoczne w internecie oraz czas w ms.
pub fn test_proxy(text: &str) -> Net<(String, u128)> {
    let proxy = parse_proxy(text)?;
    let started = Instant::now();
    let reply = request(proxy.as_ref(), "GET", "http://checkip.amazonaws.com/", &[], None)?;
    let ip = String::from_utf8_lossy(&reply.body()?).trim().to_owned();
    if ip.parse::<IpAddr>().is_err() {
        return Err(Fail::new("Proxy połączyło się, ale nie przepuszcza danych"));
    }
    Ok((ip, started.elapsed().as_millis()))
}

pub fn local(port: u16) -> SocketAddr {
    ([127, 0, 0, 1], port).into()
}
