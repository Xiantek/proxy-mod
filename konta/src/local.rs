//! Drzwi dla prawdziwego Minecrafta: kazde konto ma swoj port na 127.0.0.1.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::json;

use crate::conn::Conn;
use crate::data::GAME;
use crate::engine::{Core, PACK_PORT, Status};
use crate::proto::{Dir, Phase, Raw, Val, decode, encode, hex, name_of};

pub struct Session {
    pub conn: Conn,
    /// Play znaczy, ze gra skonczyla logowanie i czeka na przejecie konta albo juz nim steruje.
    phase: Phase,
    pub settings: Option<Raw>,
    pub look: Option<Val>,
    pub payloads: Vec<Raw>,
    /// Paczki zasobow pokazane tej grze. false: serwer dostal juz wczesniej odpowiedz.
    pub packs: HashMap<u128, bool>,
    pub swallow_batch: bool,
    pub joined: bool,
    pub config_version: u64,
    /// Gra po konfiguracji potrzebuje chwili. Pakiety przyslane od razu zrywaja jej polaczenie.
    pub calm: Instant,
    until: Instant,
}

impl Session {
    pub fn new(conn: Conn) -> Self {
        Session {
            conn,
            phase: Phase::Handshaking,
            settings: None,
            look: None,
            payloads: Vec::new(),
            packs: HashMap::new(),
            swallow_batch: false,
            joined: false,
            config_version: 0,
            calm: Instant::now(),
            until: Instant::now() + Duration::from_secs(60),
        }
    }
}

impl Core {
    pub fn kick(&mut self, id: u64, text: &str) {
        let in_phase = self.in_phase;
        let Some(mut s) = self.sessions.remove(&id) else { return };
        let mut reason = vec![8];
        reason.extend((text.len() as u16).to_be_bytes());
        reason.extend(text.as_bytes());
        // Gra moze byc akurat w dowolnej z dwoch faz, zaleznie od tego, co dostala od serwera.
        let phase = if s.phase == Phase::Play && s.joined && in_phase == Phase::Config { Phase::Config } else { s.phase };
        match phase {
            Phase::Login => s.conn.send(encode(phase, Dir::Client, "disconnect", &map! { "reason" => json!({ "text": text }).to_string() })),
            Phase::Config => s.conn.send(encode(phase, Dir::Client, "disconnect", &map! { "reason" => reason })),
            Phase::Play => s.conn.send(encode(phase, Dir::Client, "kick_disconnect", &map! { "reason" => reason })),
            _ => {}
        }
        s.conn.close();
    }

    /// Klient, ktory sie nie przedstawi, nie moze wisiec w nieskonczonosc.
    pub fn expire_sessions(&mut self, now: Instant) {
        let late: Vec<u64> = self.sessions.iter().filter(|(_, s)| !s.joined && now > s.until).map(|(id, _)| *id).collect();
        for id in late {
            self.waiting.retain(|w| *w != id);
            self.kick(id, "Konto nie zdążyło wejść na serwer. Spróbuj ponownie");
        }
    }

    /// Przy koncie z proxy paczka tez idzie przez to proxy, dlatego gra pobiera ja od nas.
    pub fn offer_pack(&mut self, id: u64, pack: &Val, live: bool) {
        let in_phase = self.in_phase;
        let Some(s) = self.sessions.get_mut(&id) else { return };
        let uuid = pack.get("uuid").uuid();
        s.packs.insert(uuid, live);
        let mut pack = pack.clone();
        if !self.cfg.proxy.is_empty() {
            pack.set("url", format!("http://127.0.0.1:{PACK_PORT}/paczka/{}/{}", self.cfg.id, hex(uuid)).into());
        }
        let phase = if s.phase == Phase::Play { in_phase } else { Phase::Config };
        s.conn.send(encode(phase, Dir::Client, "add_resource_pack", &pack));
    }

    pub fn from_window(&mut self, id: u64, raw: Raw) -> Result<(), String> {
        let Some(s) = self.sessions.get_mut(&id) else { return Ok(()) };
        let phase = s.phase;
        if phase == Phase::Play {
            // Zanim konto przejmie okno, gra nic waznego nie wysyla.
            return if self.local == Some(id) { self.from_local(id, raw) } else { Ok(()) };
        }
        let name = name_of(phase, Dir::Server, &raw);
        let read = || decode(phase, Dir::Server, &raw);
        match (phase, name) {
            (Phase::Handshaking, "set_protocol") => {
                let p = read()?;
                if p.get("nextState").int() == 1 {
                    s.phase = Phase::Status;
                } else {
                    s.phase = Phase::Login;
                    if p.get("protocolVersion").int() != GAME.protocol {
                        self.kick(id, &format!("Wejdź wersją {}", GAME.version));
                    }
                }
            }
            (Phase::Handshaking, _) => return Err("to nie jest Minecraft".into()),
            (Phase::Status, "ping_start") => {
                let word = match self.status() {
                    Status::Online if self.local.is_some() => "§eotwarte w innym oknie",
                    Status::Online => "§agotowe, wchodź",
                    Status::Connecting => "§6łączy się",
                    Status::Waiting => "§6czeka na ponowne połączenie",
                    Status::Stopped => "§cwyłączone",
                };
                let players = self.state.players.len();
                let info = json!({
                    "version": { "name": GAME.version, "protocol": GAME.protocol },
                    "players": { "max": players, "online": players },
                    "description": { "text": format!("§f{} §7- {word}", self.cfg.nick) }
                });
                self.sessions[&id].conn.send(encode(phase, Dir::Client, "server_info", &map! { "response" => info.to_string() }));
            }
            (Phase::Status, "ping") => s.conn.send(encode(phase, Dir::Client, "ping", &read()?)),
            (Phase::Login, "login_start") => {
                let nick = self.cfg.nick.clone();
                match self.success.clone() {
                    None if self.status() == Status::Stopped => self.kick(id, &format!("Konto {nick} jest wyłączone. Uruchom je w aplikacji Konta")),
                    None => self.kick(id, &format!("Konto {nick} jeszcze się łączy. Spróbuj za chwilę")),
                    _ if self.local.is_some() || !self.waiting.is_empty() => self.kick(id, &format!("Konto {nick} jest już otwarte w innym oknie")),
                    Some(raw) => self.sessions[&id].conn.send(raw),
                }
            }
            (Phase::Login, "login_acknowledged") => {
                s.phase = Phase::Config;
                s.config_version = self.config_version;
                for raw in self.state.config_raws() {
                    s.conn.send(raw.clone());
                }
                let packs: Vec<Val> = self.state.packs.iter().map(|(_, p)| p.clone()).collect();
                for p in &packs {
                    self.offer_pack(id, p, false);
                }
                self.sessions[&id].conn.send(encode(Phase::Config, Dir::Client, "finish_configuration", &Val::Null));
            }
            (Phase::Config, "settings") => {
                s.look = Some(read()?);
                s.settings = Some(raw);
            }
            // Marke klienta serwer juz zna. Kanaly modow przekazujemy przy wejsciu.
            (Phase::Config, "custom_payload") if read()?.get("channel").str() == "minecraft:register" => s.payloads.push(raw),
            (Phase::Config, "finish_configuration") => {
                s.phase = Phase::Play;
                s.calm = Instant::now() + Duration::from_millis(250);
                self.waiting.push_back(id);
            }
            _ => {}
        }
        Ok(())
    }
}
