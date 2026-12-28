//! Ramki, kompresja i szyfrowanie na jednym gniezdzie TCP. Kazde gniazdo ma dwa watki:
//! czytajacy i piszacy, wiec wolny serwer albo wolna gra nie zatrzymuja konta.
use std::io::{Read, Write};
use std::net::{Shutdown, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use aes::Aes128;
use aes::cipher::{BlockEncrypt, KeyInit};
use flate2::Compression;
use flate2::read::{ZlibDecoder, ZlibEncoder};

use crate::net::why;
use crate::proto::{Raw, Reader, put_varint};

const MAX_FRAME: usize = 1 << 21;
const MAX_INFLATED: usize = 1 << 23;

pub enum ConnEvent {
    Packet(Raw),
    Closed(String),
}

enum Out {
    Packet(Raw),
    Threshold(i32),
    Encrypt([u8; 16]),
}

/// AES-CFB8, ktorym Minecraft szyfruje polaczenie z serwerem premium.
struct Cipher {
    aes: Aes128,
    iv: [u8; 16],
}

impl Cipher {
    fn new(key: [u8; 16]) -> Self {
        Cipher { aes: Aes128::new(&key.into()), iv: key }
    }

    fn run(&mut self, data: &mut [u8], decrypt: bool) {
        for b in data {
            let mut block = self.iv.into();
            self.aes.encrypt_block(&mut block);
            let out = *b ^ block[0];
            self.iv.copy_within(1.., 0);
            self.iv[15] = if decrypt { *b } else { out };
            *b = out;
        }
    }
}

pub struct Conn {
    queue: Option<Sender<Out>>,
    key: Arc<Mutex<Option<[u8; 16]>>>,
}

impl Conn {
    /// `server`: polaczenie z serwerem, ktory w trakcie logowania moze wlaczyc kompresje.
    pub fn open(stream: TcpStream, server: bool, event: impl Fn(ConnEvent) + Send + 'static) -> std::io::Result<Conn> {
        let key = Arc::new(Mutex::new(None));
        let (queue, rx) = channel();
        let input = stream.try_clone()?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(Duration::from_secs(20)))?;
        let shared = key.clone();
        std::thread::Builder::new().name("czyta".into()).stack_size(256 << 10).spawn(move || {
            let mut reading = Reading { login: server, threshold: -1, buf: Vec::new() };
            let reason = reading.run(input, &shared, &event);
            event(ConnEvent::Closed(reason));
        })?;
        std::thread::Builder::new().name("pisze".into()).stack_size(256 << 10).spawn(move || {
            let _ = write_all(&stream, rx);
            // Najpierw to, co bylo w kolejce, potem chwila na odebranie i koniec.
            let _ = stream.shutdown(Shutdown::Write);
            std::thread::sleep(Duration::from_millis(500));
            let _ = stream.shutdown(Shutdown::Both);
        })?;
        Ok(Conn { queue: Some(queue), key })
    }

    fn put(&self, out: Out) {
        if let Some(q) = &self.queue {
            let _ = q.send(out);
        }
    }

    pub fn send(&self, raw: impl Into<Raw>) {
        self.put(Out::Packet(raw.into()));
    }

    pub fn threshold(&self, n: i32) {
        self.put(Out::Threshold(n));
    }

    /// Od tej chwili wszystko w obie strony jest szyfrowane. `last` idzie jeszcze jawnie.
    pub fn encrypt(&self, key: [u8; 16], last: Vec<u8>) {
        *self.key.lock().unwrap() = Some(key);
        self.send(last);
        self.put(Out::Encrypt(key));
    }

    /// Zamyka, ale najpierw wysyla to, co juz jest w kolejce.
    pub fn close(&mut self) {
        self.queue = None;
    }
}

struct Reading {
    login: bool,
    threshold: i32,
    buf: Vec<u8>,
}

impl Reading {
    fn run(&mut self, mut input: TcpStream, key: &Mutex<Option<[u8; 16]>>, event: &impl Fn(ConnEvent)) -> String {
        let mut cipher: Option<Cipher> = None;
        let mut chunk = vec![0; 32768];
        loop {
            let n = match input.read(&mut chunk) {
                Ok(0) => return "Połączenie zostało zamknięte".into(),
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return format!("Połączenie przerwane: {}", why(&e)),
            };
            if cipher.is_none() {
                cipher = key.lock().unwrap().map(Cipher::new);
            }
            if let Some(c) = &mut cipher {
                c.run(&mut chunk[..n], true);
            }
            self.buf.extend(&chunk[..n]);
            let mut at = 0;
            loop {
                match self.frame(at) {
                    Ok(Some((raw, next))) => {
                        at = next;
                        if !raw.is_empty() {
                            event(ConnEvent::Packet(Arc::new(raw)));
                        }
                    }
                    Ok(None) => break,
                    Err(e) => return format!("Błąd danych: {e}"),
                }
            }
            self.buf.drain(..at);
        }
    }

    fn frame(&mut self, at: usize) -> Result<Option<(Vec<u8>, usize)>, String> {
        let rest = &self.buf[at..];
        if !rest.iter().take(5).any(|b| b & 0x80 == 0) {
            return if rest.len() >= 5 { Err("zła ramka".into()) } else { Ok(None) };
        }
        let mut r = Reader::new(rest);
        let len = usize::try_from(r.varint()?).ok().filter(|&l| l <= MAX_FRAME).ok_or("zła ramka")?;
        let Ok(frame) = r.take(len) else { return Ok(None) };
        let next = at + r.at;
        let raw = if self.threshold >= 0 {
            let mut f = Reader::new(frame);
            let size = usize::try_from(f.varint()?).ok().filter(|&s| s <= MAX_INFLATED).ok_or("zbyt duży pakiet")?;
            let body = &frame[f.at..];
            if size == 0 {
                body.to_vec()
            } else {
                let mut out = Vec::with_capacity(size);
                ZlibDecoder::new(body).take(MAX_INFLATED as u64).read_to_end(&mut out).map_err(|e| e.to_string())?;
                out
            }
        } else {
            frame.to_vec()
        };
        if self.login {
            // Kompresja obowiazuje juz od nastepnego pakietu, dlatego zauwaza ja watek czytajacy.
            let mut p = Reader::new(&raw);
            match p.varint()? {
                3 => self.threshold = p.varint()?,
                2 => self.login = false,
                _ => {}
            }
        }
        Ok(Some((raw, next)))
    }
}

fn write_all(mut stream: &TcpStream, rx: Receiver<Out>) -> std::io::Result<()> {
    let mut threshold = -1;
    let mut cipher: Option<Cipher> = None;
    let mut buf = Vec::new();
    while let Ok(first) = rx.recv() {
        let mut next = Some(first);
        while let Some(out) = next {
            match out {
                Out::Threshold(n) => threshold = n,
                Out::Encrypt(key) => {
                    stream.write_all(&buf)?;
                    buf.clear();
                    cipher = Some(Cipher::new(key));
                }
                Out::Packet(raw) => {
                    let from = buf.len();
                    frame(&raw, threshold, &mut buf)?;
                    if let Some(c) = &mut cipher {
                        c.run(&mut buf[from..], false);
                    }
                }
            }
            next = if buf.len() < 65536 { rx.try_recv().ok() } else { None };
        }
        stream.write_all(&buf)?;
        buf.clear();
        buf.shrink_to(65536);
    }
    Ok(())
}

fn frame(raw: &[u8], threshold: i32, out: &mut Vec<u8>) -> std::io::Result<()> {
    if threshold < 0 {
        put_varint(out, raw.len() as i32);
        out.extend(raw);
    } else if raw.len() < threshold as usize {
        put_varint(out, raw.len() as i32 + 1);
        out.push(0);
        out.extend(raw);
    } else {
        let mut body = Vec::new();
        put_varint(&mut body, raw.len() as i32);
        ZlibEncoder::new(raw, Compression::fast()).read_to_end(&mut body)?;
        put_varint(out, body.len() as i32);
        out.extend(body);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cfb8_tam_i_z_powrotem() {
        let key = *b"0123456789abcdef";
        let text = b"dowolny tekst, dluzszy niz jeden blok".to_vec();
        let mut data = text.clone();
        Cipher::new(key).run(&mut data[..], false);
        assert_ne!(data, text);
        let (a, b) = data.split_at_mut(7);
        let mut c = Cipher::new(key);
        c.run(a, true);
        c.run(b, true);
        assert_eq!(data, text);
    }
}
