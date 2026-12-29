//! Jedno konto: polaczenie z serwerem, zycie bez okna i oddanie sterowania prawdziwej grze.
//! Kazde konto ma wlasny watek, ktory jako jedyny dotyka jego stanu.
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::net::{TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use md5::{Digest, Md5};
use serde_json::Value;

use crate::auth;
use crate::conn::{Conn, ConnEvent};
use crate::data::GAME;
use crate::captcha::Captcha;
use crate::lobby::LobbyData;
use crate::items;
use crate::local::Session;
use crate::mine::{MineData, Job, Stats, Trip};
use crate::net::{self, Fail, Net};
use crate::physics::{Body, Walk};
use crate::proto::{self, Dir, Phase, Raw, Val, decode, encode, name_of, reid};
use crate::state::State;
use crate::store::{AccountCfg, Store};
use crate::text::{clean, has, normalize, of, plain};
use crate::world::{Hit, Pos, Vec3};

const TICK: Duration = Duration::from_millis(50);
const IDLE: Duration = Duration::from_millis(250);
const SILENCE: Duration = Duration::from_secs(30);
pub const OUR_TELEPORT: i64 = 0x3fff_ff01;
const RETRY: [u64; 5] = [5, 10, 20, 40, 60];
const LINES: usize = 500;
/// Pod tym portem gra pobiera paczki zasobow kont, ktore maja proxy.
pub const PACK_PORT: u16 = 25600;

// ---- co widac z zewnatrz ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Status {
    #[default]
    Stopped,
    Connecting,
    Waiting,
    Online,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Info,
    Chat,
    Me,
    Error,
    Mine,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub time: SystemTime,
    pub kind: Kind,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    pub status: Status,
    pub detail: String,
    /// Konto jest teraz otwarte w Minecrafcie.
    pub open: bool,
    /// Serwer sprawdza, czy gra czlowiek, i nikt jeszcze nie otworzyl gry.
    pub captcha: bool,
    pub health: i64,
    pub food: i64,
    pub pos: Option<Pos>,
    pub players: usize,
    pub note: String,
    /// Kopanie czeka na cos, co musi zrobic czlowiek.
    pub trouble: bool,
    /// Serwer wyrzucil konto, bo sprawdza, czy gra czlowiek.
    pub refused: bool,
    /// Wysokosc, na ktorej ma isc tunel.
    pub height: Option<i32>,
    /// Najblizszy obcy gracz i odleglosc w blokach.
    pub near: Option<(String, u32)>,
    pub stats: Stats,
    /// Rosnie z kazda nowa linia dziennika.
    pub lines: u64,
}

#[derive(Default)]
pub struct Shared {
    pub view: Mutex<View>,
    pub lines: Mutex<VecDeque<Line>>,
    /// Adresy paczek zasobow tego konta.
    pub packs: Mutex<HashMap<u128, String>>,
    /// Kiedy ktos ostatnio patrzyl na obraz z tego konta, i sam obraz.
    pub watched: Mutex<Option<Instant>>,
    pub scene: Mutex<Option<Arc<crate::preview::Scene>>>,
}

pub enum Cmd {
    Start,
    Stop(String),
    /// Nowe ustawienia. Zmiana adresu, nicku albo proxy laczy konto od nowa.
    Config(Box<AccountCfg>),
    Queue,
    Say(String),
    /// Jednorazowy kurs do bazy albo jego czesc.
    Trip(Trip),
    /// Skrzynka na rudy to ta, na ktora patrzy postac.
    PickChest,
    Quit,
    #[cfg(test)]
    Crash,
}

pub enum Event {
    Cmd(Cmd),
    Dialed(u64, Net<Dialed>),
    Joined(u64, Net<auth::Shared>),
    Server(u64, ConnEvent),
    Local(u64, ConnEvent),
}

pub struct Dialed {
    stream: TcpStream,
    host: String,
    port: u16,
    session: Option<auth::Session>,
}

pub type Notify = Arc<dyn Fn() + Send + Sync>;

pub struct Handle {
    pub tx: Sender<Event>,
    pub shared: Arc<Shared>,
}

impl Handle {
    pub fn cmd(&self, cmd: Cmd) {
        let _ = self.tx.send(Event::Cmd(cmd));
    }

    pub fn view(&self) -> View {
        self.shared.view.lock().unwrap().clone()
    }
}

pub fn spawn(cfg: AccountCfg, door: TcpListener, store: Arc<Store>, notify: Notify) -> std::io::Result<Handle> {
    let (tx, rx) = channel();
    let shared = Arc::new(Shared::default());
    let handle = Handle { tx: tx.clone(), shared: shared.clone() };
    door.set_nonblocking(true)?;
    std::thread::Builder::new().name(cfg.nick.clone()).spawn(move || {
        let mut core = Core::new(cfg, store.clone(), shared.clone(), tx.clone(), notify.clone());
        loop {
            let core_ref = Rc::new(RefCell::new(core));
            let mut account = Account { core: core_ref.clone(), job: None };
            if catch_unwind(AssertUnwindSafe(|| account.run(&rx, &door))).is_ok() {
                return;
            }
            // Nieprzewidziany blad: konto zaczyna od czystego stanu i samo wraca na serwer.
            let mut old = core_ref.borrow_mut();
            old.drop_all("Wewnętrzny błąd programu");
            let cfg = store.account(&old.cfg.id).unwrap_or_else(|| old.cfg.clone());
            core = Core::new(cfg, store.clone(), shared.clone(), tx.clone(), notify.clone());
            (core.wanted, core.attempt, core.tries, core.logged) = (old.wanted, old.attempt, old.tries, old.logged);
            core.next_session = old.next_session;
            core.mine.stats = old.mine.stats;
            core.lost("Wewnętrzny błąd programu", false);
        }
    })?;
    Ok(handle)
}

struct Account {
    core: Rc<RefCell<Core>>,
    job: Option<Job>,
}

impl Account {
    fn run(&mut self, rx: &Receiver<Event>, door: &TcpListener) {
        let mut next = Instant::now() + TICK;
        loop {
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(Event::Cmd(Cmd::Quit)) | Err(RecvTimeoutError::Disconnected) => {
                    self.core.borrow_mut().stop("Program został zamknięty");
                    return;
                }
                Ok(event) => self.core.borrow_mut().on_event(event),
                Err(RecvTimeoutError::Timeout) => {}
            }
            let mut steps = 0;
            while Instant::now() >= next && steps < 4 {
                self.tick();
                steps += 1;
                next += if self.core.borrow().ready { TICK } else { IDLE };
            }
            if steps == 0 {
                continue;
            }
            // Zegar bywa niedokladny: nadrabiamy najwyzej kilka krokow.
            let now = Instant::now();
            if now > next + Duration::from_millis(200) {
                next = now;
            }
            while let Ok((stream, _)) = door.accept() {
                let _ = stream.set_nonblocking(false);
                self.core.borrow_mut().welcome(stream);
            }
            let mut core = self.core.borrow_mut();
            core.timers();
            core.watch();
            core.publish();
        }
    }

    fn tick(&mut self) {
        {
            let mut c = self.core.borrow_mut();
            c.admit();
            if c.placed && c.in_phase == Phase::Play {
                c.captcha_tick();
            }
            if !c.quiet() || !c.placed {
                return;
            }
            c.unloaded = if c.loaded { 0 } else { c.unloaded + 1 };
            // Tak jak gra: po 3 sekundach idzie dalej takze w pustym swiecie logowania.
            if !c.loaded && (c.unloaded > 60 || c.state.world.has(c.state.me.pos.x, c.state.me.pos.z)) {
                c.loaded = true;
                c.send("player_loaded", Val::Null);
            }
            if !c.loaded || c.state.health <= 0.0 {
                c.send("tick_end", Val::Null);
                return;
            }
            c.lobby_tick();
        }
        crate::mine::tick(&self.core, &mut self.job);
        let mut c = self.core.borrow_mut();
        let c = &mut *c;
        c.send_walk();
        if c.ready && c.view != c.wanted_view() && c.quiet() {
            c.view = c.wanted_view();
            let settings = quiet_settings(c.look.as_ref(), c.view);
            c.send("settings", settings);
        }
        if c.state.vehicle().is_none() {
            c.body.tick(&mut c.state, c.walk);
            c.send_position(false);
        }
        if c.quiet() {
            c.send("tick_end", Val::Null);
        }
    }
}

// ---- wnetrze ----

/// Odpowiedz, na ktora czeka serwer.
#[derive(Clone, Copy, PartialEq)]
enum Reply {
    Pong(i64),
    Pack(u128),
    Known,
    Conduct,
    Finish,
    Reconfigure,
    Batch,
    Teleport(i64),
}

impl Reply {
    fn same(self, other: Reply) -> bool {
        self == other || matches!((self, other), (Reply::Teleport(_), Reply::Teleport(_)))
    }
}

#[derive(Default)]
struct Hands {
    sprint: bool,
    input: bool,
    using: bool,
}

pub struct Dig {
    pub pos: Pos,
    face: usize,
    progress: f64,
    slot: usize,
}

#[derive(Default)]
struct Sent {
    pos: Vec3,
    yaw: f64,
    pitch: f64,
    ground: bool,
    idle: u32,
}

pub struct Core {
    pub cfg: AccountCfg,
    pub store: Arc<Store>,
    pub shared: Arc<Shared>,
    pub tx: Sender<Event>,
    notify: Notify,
    seen: View,
    published: Option<Instant>,
    logged: u64,

    wanted: bool,
    status: Status,
    detail: String,
    attempt: u64,
    tries: usize,
    retry_at: Option<Instant>,
    heard: Instant,
    online_since: Option<Instant>,
    respawn_at: Option<Instant>,
    premium: Option<auth::Session>,

    pub conn: Option<Conn>,
    pub state: State,
    body: Body,
    pub in_phase: Phase,
    pub out_phase: Phase,
    owed: Vec<Reply>,
    pub sessions: HashMap<u64, Session>,
    next_session: u64,
    pub local: Option<u64>,
    pub waiting: VecDeque<u64>,
    /// Okienko z haslem, na ktore nikt jeszcze nie odpowiedzial: od kiedy mozna i w jakiej fazie.
    pub asked: Option<(Instant, Phase, serde_json::Value)>,
    bundle: bool,
    placed: bool,
    loaded: bool,
    /// Ile tickow czekamy na swiat wokol postaci.
    unloaded: u32,
    pub ready: bool,
    sequence: i64,
    pub slot_updates: u64,
    signed: i64,
    hands: Hands,
    /// Klawisze trzymane przez konto bez okna i blok, ktory wlasnie kopie.
    pub walk: Walk,
    walked: Walk,
    pub dig: Option<Dig>,
    dig_rest: u32,
    /// O jaki zasieg swiata poprosilismy serwer.
    view: i64,
    look: Option<Val>,
    refused: bool,
    sent: Sent,
    pub config_version: u64,
    /// Pakiet, ktorym serwer potwierdzil logowanie. Dostaje go tez otwarta gra.
    pub success: Option<Raw>,
    pub mine: MineData,
    pub lobby: LobbyData,
    pub captcha: Captcha,
}

/// Bez okna wystarcza najblizsze kawalki swiata: mniej pamieci i mniej danych z proxy.
fn quiet_settings(look: Option<&Val>, view: i64) -> Val {
    let mut s = map! {
        "locale" => "pl_pl", "viewDistance" => view, "chatFlags" => 0, "chatColors" => true, "skinParts" => 127, "mainHand" => 1,
        "enableTextFiltering" => false, "enableServerListing" => true, "particleStatus" => "minimal"
    };
    // Z ustawien gry zostawiamy po zamknieciu okna tylko wyglad postaci i jezyk.
    if let Some(l) = look {
        for k in ["locale", "skinParts", "mainHand"] {
            s.set(k, l.get(k).clone());
        }
    }
    s
}

pub fn offline_uuid(name: &str) -> u128 {
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}")).into();
    h[6] = h[6] & 0x0f | 0x30;
    h[8] = h[8] & 0x3f | 0x80;
    u128::from_be_bytes(h)
}

/// Laczy z serwerem w osobnym watku, zeby konto w tym czasie moglo odpowiadac.
fn dial(cfg: &AccountCfg, session: Option<auth::Session>, store: &Store) -> Net<Dialed> {
    let proxy = net::parse_proxy(&cfg.proxy)?;
    let session = match (cfg.premium, session) {
        (false, _) => None,
        (true, Some(s)) if s.until > Instant::now() => Some(s),
        (true, _) => {
            let http = auth::Http { proxy: proxy.as_ref(), reroute: reroute() };
            let (key, s) = auth::refresh(&http, &cfg.token)?;
            store.update(&cfg.id, |c| {
                c.token = key;
                c.nick = s.name.clone();
            });
            Some(s)
        }
    };
    let (host, port) = net::resolve_server(&cfg.server)?;
    let stream = net::connect(proxy.as_ref(), &host, port)?;
    Ok(Dialed { stream, host, port, session })
}

/// Tylko do testow: zastepcze adresy uslug logowania.
pub static REROUTE: std::sync::OnceLock<Box<dyn Fn(&str) -> String + Send + Sync>> = std::sync::OnceLock::new();

pub fn reroute() -> Option<&'static dyn Fn(&str) -> String> {
    REROUTE.get().map(|f| &**f as &dyn Fn(&str) -> String)
}

impl Core {
    pub(crate) fn new(cfg: AccountCfg, store: Arc<Store>, shared: Arc<Shared>, tx: Sender<Event>, notify: Notify) -> Core {
        Core {
            cfg,
            store,
            shared,
            tx,
            notify,
            seen: View::default(),
            published: None,
            logged: 0,
            wanted: false,
            status: Status::Stopped,
            detail: String::new(),
            attempt: 0,
            tries: 0,
            retry_at: None,
            heard: Instant::now(),
            online_since: None,
            respawn_at: None,
            premium: None,
            conn: None,
            state: State::default(),
            body: Body::default(),
            in_phase: Phase::Login,
            out_phase: Phase::Login,
            owed: Vec::new(),
            sessions: HashMap::new(),
            next_session: 0,
            local: None,
            waiting: VecDeque::new(),
            asked: None,
            bundle: false,
            placed: false,
            loaded: false,
            unloaded: 0,
            ready: false,
            sequence: 0,
            slot_updates: 0,
            signed: 0,
            hands: Hands::default(),
            walk: Walk::default(),
            walked: Walk::default(),
            dig: None,
            dig_rest: 0,
            view: 0,
            look: None,
            refused: false,
            sent: Sent::default(),
            config_version: 0,
            success: None,
            mine: MineData::default(),
            lobby: LobbyData::default(),
            captcha: Captcha::default(),
        }
    }

    fn clear(&mut self) {
        self.state = State::default();
        self.asked = None;
        self.body = Body::default();
        (self.in_phase, self.out_phase) = (Phase::Login, Phase::Login);
        self.owed.clear();
        (self.bundle, self.placed, self.loaded, self.ready) = (false, false, false, false);
        (self.sequence, self.signed, self.config_version) = (0, 0, 0);
        self.hands = Hands::default();
        (self.walk, self.walked, self.dig, self.dig_rest) = (Walk::default(), Walk::default(), None, 0);
        self.sent = Sent::default();
        self.success = None;
        self.shared.packs.lock().unwrap().clear();
    }

    pub fn log(&mut self, kind: Kind, text: impl Into<String>) {
        let mut lines = self.shared.lines.lock().unwrap();
        lines.push_back(Line { time: SystemTime::now(), kind, text: text.into() });
        if lines.len() > LINES {
            lines.pop_front();
        }
        self.logged += 1;
    }

    fn set_status(&mut self, status: Status, detail: impl Into<String>) {
        (self.status, self.detail) = (status, detail.into());
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Okno programu wystarczy odswiezac cztery razy na sekunde.
    fn publish(&mut self) {
        if self.published.is_some_and(|t| t.elapsed() < IDLE) && self.seen.status == self.status && self.seen.open == self.local.is_some() {
            return;
        }
        self.published = Some(Instant::now());
        let online = self.status == Status::Online;
        let s = &self.state;
        let view = View {
            status: self.status,
            detail: match self.retry_at {
                Some(t) => format!("{}. Ponowię za {} s", self.detail, t.saturating_duration_since(Instant::now()).as_secs() + 1),
                None if self.detail.is_empty() && self.conn.is_some() => self.entry_problem().unwrap_or_default(),
                None => self.detail.clone(),
            },
            open: self.local.is_some(),
            captcha: online && self.captcha.on && self.local.is_none(),
            health: if online { s.health.ceil() as i64 } else { 0 },
            food: if online { s.food } else { 0 },
            pos: (online && self.placed).then(|| s.me.pos.floor()),
            players: if online { s.players.len() } else { 0 },
            note: self.mine.note.clone(),
            trouble: self.mine.trouble,
            refused: self.refused && self.status == Status::Stopped,
            height: self.mine.height.filter(|_| online),
            near: self.mine.near.clone().filter(|_| online),
            stats: self.mine.stats,
            lines: self.logged,
        };
        let mut shared = self.shared.view.lock().unwrap();
        if *shared != view {
            *shared = view.clone();
            drop(shared);
            self.seen = view;
            (self.notify)();
        }
    }

    // ---- laczenie ----

    fn on_event(&mut self, event: Event) {
        match event {
            Event::Cmd(cmd) => self.on_cmd(cmd),
            Event::Dialed(n, r) if n == self.attempt && self.wanted => match r {
                Ok(d) => self.open(d),
                Err(e) => self.lost(&e.msg, e.fatal),
            },
            Event::Joined(n, r) if n == self.attempt => match r {
                Ok((key, secret, token)) => {
                    let last = encode(Phase::Login, Dir::Server, "encryption_begin", &map! { "sharedSecret" => secret, "verifyToken" => token });
                    if let Some(c) = &self.conn {
                        c.encrypt(key, last);
                    }
                }
                Err(e) => {
                    self.premium = None;
                    self.lost(&e.msg, e.fatal);
                }
            },
            Event::Server(n, e) if n == self.attempt && self.conn.is_some() => match e {
                ConnEvent::Packet(raw) => {
                    self.heard = Instant::now();
                    if let Err(e) = self.receive(raw) {
                        self.lost(&format!("Błąd: {e}"), false);
                    }
                }
                ConnEvent::Closed(why) => self.lost(&why, false),
            },
            Event::Local(id, ConnEvent::Packet(raw)) => {
                if let Err(e) = self.from_window(id, raw)
                    && let Some(mut s) = self.sessions.remove(&id)
                {
                    self.log(Kind::Error, format!("Okno gry: {e}"));
                    s.conn.close();
                    self.detach(id, &s);
                }
            }
            Event::Local(id, ConnEvent::Closed(_)) => {
                if let Some(mut s) = self.sessions.remove(&id) {
                    s.conn.close();
                    self.detach(id, &s);
                }
            }
            _ => {}
        }
    }

    fn on_cmd(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Start if !self.wanted => {
                self.wanted = true;
                self.tries = 0;
                self.refused = false;
                self.connect();
            }
            Cmd::Queue if !self.wanted => self.set_status(Status::Waiting, "Czeka na swoją kolej"),
            Cmd::Stop(why) => self.stop(&why),
            #[cfg(test)]
            Cmd::Crash => panic!("proba"),
            Cmd::Config(cfg) => {
                let mut old = std::mem::replace(&mut self.cfg, *cfg);
                // Miejsce kopania zna najlepiej samo konto.
                self.cfg.mine = old.mine.take();
                if old.dig.on != self.cfg.dig.on {
                    self.mine.note.clear();
                    self.mine.trouble = false;
                    // Czlowiek wlacza kopanie tam, gdzie postac teraz stoi.
                    self.forget_mine();
                }
                if old.dig.way != self.cfg.dig.way || old.dig.height != self.cfg.dig.height {
                    self.mine.restart = true;
                    self.forget_mine();
                }
                let new = &self.cfg;
                if old.password != new.password {
                    self.lobby.logins = 0;
                }
                if old.mode != new.mode {
                    self.lobby.new_mode();
                }
                if old.token != new.token || old.premium != new.premium {
                    self.premium = None;
                }
                let moved = old.nick != new.nick || old.server != new.server || old.proxy != new.proxy || old.premium != new.premium;
                if moved && self.wanted {
                    self.stop("");
                    self.on_cmd(Cmd::Start);
                } else if moved && self.status == Status::Stopped {
                    // Blad dotyczyl starych ustawien.
                    self.set_status(Status::Stopped, "");
                }
            }
            Cmd::Trip(trip) => {
                if !self.quiet() || !self.loaded || !self.has_mine_items() {
                    self.log(Kind::Info, "Konto musi być na serwerze, bez otwartego okna gry i z kilofem");
                } else {
                    (self.mine.trip, self.mine.asked, self.mine.restart) = (trip, true, true);
                }
            }
            Cmd::PickChest => {
                let hit = self.target().filter(|h| self.status == Status::Online && crate::mine::is_container(GAME.blocks.name(h.state)));
                match hit {
                    Some(h) => {
                        self.cfg.dig.chest = Some(h.pos);
                        self.store.update(&self.cfg.id, |c| c.dig.chest = Some(h.pos));
                        self.log(Kind::Mine, format!("Zapisano skrzynkę na rudy: {} {} {}", h.pos.0, h.pos.1, h.pos.2));
                    }
                    None => self.log(Kind::Error, "Postać nie patrzy na skrzynkę. Otwórz konto w Minecrafcie, podejdź do skrzynki i patrz na nią"),
                }
            }
            Cmd::Say(text) => {
                if !self.say(&text) {
                    self.log(Kind::Info, "Konto nie jest teraz na serwerze");
                }
            }
            _ => {}
        }
    }

    fn stop(&mut self, why: &str) {
        self.wanted = false;
        self.retry_at = None;
        self.attempt += 1;
        self.drop_all(if why.is_empty() { "Konto zostało zatrzymane" } else { why });
        self.set_status(Status::Stopped, why);
    }

    fn drop_all(&mut self, why: &str) {
        self.mine.restart = true;
        self.lobby.reset();
        (self.online_since, self.respawn_at) = (None, None);
        if let Some(mut c) = self.conn.take() {
            c.close();
        }
        let shown: Vec<u64> = self.local.take().into_iter().chain(self.waiting.drain(..)).collect();
        for id in shown {
            self.kick(id, why);
        }
        self.ready = false;
    }

    fn connect(&mut self) {
        self.attempt += 1;
        self.retry_at = None;
        self.clear();
        self.set_status(Status::Connecting, "");
        // Klucz premium moglo odnowic poprzednie wejscie.
        if let Some(c) = self.store.account(&self.cfg.id) {
            self.cfg.token = c.token;
            self.cfg.nick = c.nick;
        }
        let through = net::parse_proxy(&self.cfg.proxy).ok().flatten();
        let through = through.map_or(" bez proxy".into(), |p| format!(" przez proxy {}:{}", p.host, p.port));
        self.log(Kind::Info, format!("Łączę z {}{through}", self.cfg.server));
        let (cfg, session, store) = (self.cfg.clone(), self.premium.clone(), self.store.clone());
        let (tx, attempt) = (self.tx.clone(), self.attempt);
        std::thread::spawn(move || {
            let _ = tx.send(Event::Dialed(attempt, dial(&cfg, session, &store)));
        });
    }

    fn open(&mut self, d: Dialed) {
        let (tx, attempt) = (self.tx.clone(), self.attempt);
        let conn = match Conn::open(d.stream, true, move |e| drop(tx.send(Event::Server(attempt, e)))) {
            Ok(c) => c,
            Err(e) => return self.lost(&format!("Błąd połączenia: {e}"), false),
        };
        self.heard = Instant::now();
        self.premium = d.session;
        let (name, uuid) = match &self.premium {
            Some(s) => (s.name.clone(), s.uuid),
            None => (self.cfg.nick.clone(), offline_uuid(&self.cfg.nick)),
        };
        self.cfg.nick = name.clone();
        let hello = map! { "protocolVersion" => GAME.protocol, "serverHost" => d.host, "serverPort" => d.port as i64, "nextState" => 2 };
        conn.send(encode(Phase::Handshaking, Dir::Server, "set_protocol", &hello));
        conn.send(encode(Phase::Login, Dir::Server, "login_start", &map! { "username" => name, "playerUUID" => uuid }));
        self.conn = Some(conn);
    }

    pub fn lost(&mut self, reason: &str, fatal: bool) {
        self.attempt += 1;
        self.drop_all(reason);
        self.log(Kind::Error, reason);
        let t = normalize(reason);
        // Serwer chce sprawdzic, czy gra czlowiek. Ponawianie tego nie zmieni, a moze skonczyc sie banem.
        if refuses_bots(&t) && self.wanted {
            (self.wanted, self.refused) = (false, true);
            return self.set_status(Status::Stopped, format!("Serwer nie wpuścił konta: weryfikacja. Napisał: „{}”", reason.trim_start_matches("Wyrzucono: ")));
        }
        let banned = t.split(|c: char| !c.is_alphanumeric()).any(|w| w == "ban") || has(&t, &["zbanowan", "banned", "whitelist", "white-list", "biala lista"]);
        if !self.wanted {
            return;
        }
        if fatal || banned || !self.cfg.reconnect {
            self.wanted = false;
            return self.set_status(Status::Stopped, reason);
        }
        // Losowy dodatek, zeby konta nie wracaly wszystkie naraz.
        let extra = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.subsec_nanos() as u64 % 3000);
        let wait = Duration::from_millis(RETRY[self.tries.min(RETRY.len() - 1)] * 1000 + extra);
        self.tries += 1;
        self.set_status(Status::Waiting, reason.trim_end_matches('.'));
        self.retry_at = Some(Instant::now() + wait);
    }

    fn timers(&mut self) {
        let now = Instant::now();
        let due = |t: Option<Instant>| t.is_some_and(|t| now >= t);
        if due(self.retry_at) {
            self.connect();
        }
        if self.conn.is_some() && now - self.heard > SILENCE {
            self.lost("Serwer przestał odpowiadać", false);
        }
        if self.online_since.is_some_and(|t| now - t > Duration::from_secs(120)) {
            self.tries = 0;
        }
        if due(self.respawn_at) {
            self.respawn_at = None;
            if self.quiet() && self.state.health <= 0.0 {
                self.send("client_command", map! { "actionId" => "perform_respawn" });
            }
        }
        self.finish_dialog(now);
        self.expire_sessions(now);
    }

    fn welcome(&mut self, stream: TcpStream) {
        self.next_session += 1;
        let (id, tx) = (self.next_session, self.tx.clone());
        if let Ok(conn) = Conn::open(stream, false, move |e| drop(tx.send(Event::Local(id, e)))) {
            self.sessions.insert(id, Session::new(conn));
        }
    }

    // ---- pakiety od serwera ----

    pub fn send(&self, name: &str, params: Val) {
        if let Some(c) = &self.conn {
            c.send(encode(self.out_phase, Dir::Server, name, &params));
        }
    }

    fn send_raw(&self, raw: Raw) {
        if let Some(c) = &self.conn {
            c.send(raw);
        }
    }

    fn forward(&self, raw: &Raw) {
        if let Some(s) = self.local.and_then(|id| self.sessions.get(&id)) {
            s.conn.send(raw.clone());
        }
    }

    /// Zamyka w otwartej grze okienko, na ktore odpowiedziala aplikacja.
    pub fn hide_dialog(&self) {
        if self.in_phase == Phase::Play {
            self.forward(&Arc::new(encode(Phase::Play, Dir::Client, "clear_dialog", &map! {})));
        }
    }

    /// Odpowiedz, ktorej serwer oczekuje. Daje ja otwarta gra, a jesli zniknie, to my.
    fn answer(&mut self, reply: Reply) {
        if self.local.is_some() {
            self.owed.retain(|r| !r.same(reply));
            self.owed.push(reply);
        } else {
            self.reply(reply);
        }
    }

    fn paid(&mut self, reply: Reply) {
        self.owed.retain(|r| !r.same(reply));
    }

    fn reply(&mut self, reply: Reply) {
        match reply {
            Reply::Pong(id) => self.send("pong", map! { "id" => id }),
            Reply::Pack(uuid) => [3, 4, 0].iter().for_each(|r| self.send("resource_pack_receive", map! { "uuid" => uuid, "result" => *r })),
            Reply::Known => self.send("select_known_packs", map! { "packs" => Vec::<Val>::new() }),
            Reply::Conduct => self.send("accept_code_of_conduct", Val::Null),
            Reply::Finish => {
                self.send("finish_configuration", Val::Null);
                self.out_phase = Phase::Play;
            }
            Reply::Reconfigure => {
                self.send("configuration_acknowledged", Val::Null);
                self.out_phase = Phase::Config;
            }
            Reply::Batch => self.send("chunk_batch_received", map! { "chunksPerTick" => 20.0 }),
            Reply::Teleport(id) => {
                self.send("teleport_confirm", map! { "teleportId" => id });
                self.send_position(true);
            }
        }
    }

    fn receive(&mut self, raw: Raw) -> Result<(), String> {
        let phase = self.in_phase;
        let name = name_of(phase, Dir::Client, &raw);
        if phase == Phase::Login {
            return self.on_login(name, raw);
        }
        if !self.common(name, &raw)? {
            if phase == Phase::Config { self.on_config(name, &raw)? } else { self.on_play(name, &raw)? }
            self.forward(&raw);
        }
        self.admit();
        Ok(())
    }

    fn on_login(&mut self, name: &str, raw: Raw) -> Result<(), String> {
        let p = decode(Phase::Login, Dir::Client, &raw)?;
        match name {
            "compress" => self.conn.iter().for_each(|c| c.threshold(p.get("threshold").int() as i32)),
            "encryption_begin" => {
                let session = self.premium.clone().filter(|_| p.get("shouldAuthenticate").bool());
                if session.is_none() && p.get("shouldAuthenticate").bool() {
                    let msg = "Ten serwer wpuszcza tylko konta premium. Dodaj to konto jako premium i zaloguj je przez Microsoft";
                    self.lost(msg, true);
                    return Ok(());
                }
                let (tx, attempt, proxy) = (self.tx.clone(), self.attempt, self.cfg.proxy.clone());
                std::thread::spawn(move || {
                    let done = net::parse_proxy(&proxy).and_then(|proxy| {
                        let http = auth::Http { proxy: proxy.as_ref(), reroute: reroute() };
                        auth::join(&http, session.as_ref(), p.get("serverId").str(), p.get("publicKey").bin(), p.get("verifyToken").bin())
                    });
                    let _ = tx.send(Event::Joined(attempt, done));
                });
            }
            "login_plugin_request" => self.send("login_plugin_response", map! { "messageId" => p.get("messageId").clone() }),
            "cookie_request" => self.send("cookie_response", map! { "key" => p.get("cookie").clone() }),
            "disconnect" => {
                let reason = p.get("reason").str();
                let reason = serde_json::from_str::<Value>(reason).map_or_else(|_| reason.to_owned(), |v| plain(&v));
                self.lost(&format!("Serwer odmówił: {}", clean(&reason)), false);
            }
            "success" => {
                self.success = Some(raw);
                self.send("login_acknowledged", Val::Null);
                (self.in_phase, self.out_phase) = (Phase::Config, Phase::Config);
                let mut brand = Vec::new();
                proto::put_string(&mut brand, "vanilla");
                self.send("custom_payload", map! { "channel" => "minecraft:brand", "data" => brand });
                self.view = self.wanted_view();
                self.send("settings", quiet_settings(None, self.view));
            }
            _ => {}
        }
        Ok(())
    }

    /// Pakiety wspolne dla obu faz. Zwraca true, gdy sprawa jest zalatwiona.
    fn common(&mut self, name: &str, raw: &Raw) -> Result<bool, String> {
        if !["keep_alive", "cookie_request", "store_cookie", "transfer", "disconnect", "kick_disconnect", "ping", "add_resource_pack", "remove_resource_pack"].contains(&name) {
            return Ok(false);
        }
        let p = decode(self.in_phase, Dir::Client, raw)?;
        match name {
            "keep_alive" => self.send("keep_alive", p),
            "cookie_request" => {
                let key = p.get("cookie").str();
                let value = self.state.cookies.get(key).cloned().unwrap_or_default();
                self.send("cookie_response", map! { "key" => key, "value" => value });
            }
            "store_cookie" => drop(self.state.cookies.insert(p.get("key").str().to_owned(), p.get("value").clone())),
            "transfer" => {
                // Gra polaczylaby sie z nowym adresem sama, z pominieciem proxy. Dlatego nie puszczamy tego dalej.
                let to = format!("{}:{}", clean(p.get("host").str()), p.get("port").int());
                self.lost(&format!("Serwer każe przejść na {to}. Wpisz ten adres w ustawieniach konta"), true);
            }
            "disconnect" | "kick_disconnect" => {
                let why = clean(&of(p.get("reason")));
                self.lost(&format!("Wyrzucono: {}", if why.trim().is_empty() { "bez powodu" } else { why.trim() }), false);
            }
            "ping" => {
                self.answer(Reply::Pong(p.get("id").int()));
                self.forward(raw);
            }
            "add_resource_pack" => {
                let uuid = p.get("uuid").uuid();
                self.shared.packs.lock().unwrap().insert(uuid, p.get("url").str().to_owned());
                self.state.packs.retain(|(u, _)| *u != uuid);
                self.state.packs.push((uuid, p.clone()));
                self.answer(Reply::Pack(uuid));
                if let Some(id) = self.local {
                    self.offer_pack(id, &p, true);
                }
            }
            _ => {
                match p.get("uuid") {
                    Val::Null => self.state.packs.clear(),
                    u => self.state.packs.retain(|(k, _)| *k != u.uuid()),
                }
                self.forward(raw);
            }
        }
        Ok(true)
    }

    fn on_config(&mut self, name: &'static str, raw: &Raw) -> Result<(), String> {
        self.state.observe_config(name, raw)?;
        match name {
            "select_known_packs" => self.answer(Reply::Known),
            "code_of_conduct" => self.answer(Reply::Conduct),
            "show_dialog" => {
                let d = decode(Phase::Config, Dir::Client, raw)?;
                self.on_dialog(d.get("dialog"));
            }
            "clear_dialog" => self.asked = None,
            "finish_configuration" => {
                self.state.finish_config();
                self.config_version += 1;
                self.in_phase = Phase::Play;
                self.answer(Reply::Finish);
            }
            _ => {}
        }
        Ok(())
    }

    fn on_play(&mut self, name: &'static str, raw: &Raw) -> Result<(), String> {
        let p = match self.state.observe(name, raw) {
            Ok(p) => p,
            Err(first) => {
                if let Some(e) = first {
                    self.log(Kind::Info, format!("Pominięto niezrozumiały pakiet {name}: {e}"));
                }
                Val::Null
            }
        };
        match name {
            "bundle_delimiter" => self.bundle = !self.bundle,
            "login" => {
                if p.is_null() {
                    return Err("nie można odczytać wejścia do gry".into());
                }
                self.body = Body::default();
                (self.placed, self.loaded, self.ready) = (false, false, true);
                self.lobby.reset();
                self.forget_dialog();
                self.captcha = Captcha::default();
                self.set_status(Status::Online, "");
                self.log(Kind::Info, "Konto jest na serwerze");
                self.online_since = Some(Instant::now());
            }
            "respawn" => self.loaded = false,
            "start_configuration" => {
                self.state.start_config();
                self.in_phase = Phase::Config;
                self.mine.restart = true;
                self.answer(Reply::Reconfigure);
            }
            "chunk_batch_finished" => self.answer(Reply::Batch),
            "position" if !p.is_null() => {
                self.placed = true;
                self.answer(Reply::Teleport(p.get("teleportId").int()));
            }
            "update_health" if self.state.health <= 0.0 && self.local.is_none() => {
                self.log(Kind::Info, "Postać zginęła");
                self.plan_respawn();
            }
            "window_items" | "set_slot" | "set_player_inventory" | "set_cursor_item" => self.slot_updates += 1,
            "show_dialog" => {
                let d = decode(Phase::Play, Dir::Client, raw)?;
                self.on_dialog(d.get("dialog"));
            }
            "clear_dialog" => self.asked = None,
            "system_chat" | "profileless_chat" | "player_chat" | "set_title_text" | "set_title_subtitle" | "action_bar" => self.on_text(name, raw),
            _ => {}
        }
        Ok(())
    }

    fn plan_respawn(&mut self) {
        if self.cfg.respawn {
            self.respawn_at = Some(Instant::now() + Duration::from_secs(1));
        }
    }

    fn on_text(&mut self, name: &'static str, raw: &Raw) {
        let Ok(p) = decode(Phase::Play, Dir::Client, raw) else { return };
        let text = match name {
            "player_chat" => {
                if !p.get("signature").is_null() {
                    self.count_signed();
                }
                let body = match p.get("unsignedChatContent") {
                    Val::Null => p.get("plainMessage").str().to_owned(),
                    c => of(c),
                };
                format!("<{}> {body}", of(p.get("networkName")))
            }
            "profileless_chat" => format!("<{}> {}", of(p.get("name")), of(p.get("message"))),
            "system_chat" => of(p.get("content")),
            _ => of(p.get("text")),
        };
        let text = clean(&text);
        if text.trim().is_empty() {
            return;
        }
        let kind = if name == "system_chat" && p.get("isActionBar").bool() { "action_bar" } else { name };
        if !["action_bar", "set_title_text", "set_title_subtitle"].contains(&kind) {
            self.log(Kind::Chat, text.clone());
        }
        // Prosbe o haslo przysyla serwer. Slowo /login napisane przez innego gracza nic nie znaczy.
        if !["player_chat", "profileless_chat"].contains(&kind) {
            self.lobby_message(&text);
            self.captcha_text(&text, kind == "system_chat");
        }
    }

    /// Serwer rozlacza, gdy nikt nie potwierdza podpisanych wiadomosci. Otwarta gra robi to sama.
    fn count_signed(&mut self) {
        if self.local.is_none() {
            self.signed += 1;
            if self.signed >= 64 {
                self.flush_signed();
            }
        }
    }

    fn flush_signed(&mut self) {
        if self.signed > 0 {
            self.send("message_acknowledgement", map! { "count" => self.signed });
            self.signed = 0;
        }
    }

    // ---- zycie bez okna ----

    /// Postac stoi w wczytanym swiecie, wiec jest co pokazac.
    pub fn in_world(&self) -> bool {
        self.status == Status::Online && self.placed && self.state.world.has(self.state.me.pos.x, self.state.me.pos.z)
    }

    pub fn quiet(&self) -> bool {
        self.ready && self.local.is_none() && self.in_phase == Phase::Play && self.out_phase == Phase::Play
    }

    fn send_position(&mut self, force: bool) {
        let (me, was) = (self.state.me, &mut self.sent);
        let flags = map! { "onGround" => me.on_ground, "hasHorizontalCollision" => self.body.wall };
        was.idle += 1;
        let far = Vec3::new(me.pos.x - was.pos.x, me.pos.y - was.pos.y, me.pos.z - was.pos.z).len();
        let moved = force || was.idle >= 20 || far > 2e-4;
        let turned = force || me.yaw != was.yaw || me.pitch != was.pitch;
        let ground = me.on_ground != was.ground;
        if moved {
            (was.pos, was.idle) = (me.pos, 0);
        }
        (was.yaw, was.pitch, was.ground) = (me.yaw, me.pitch, me.on_ground);
        let (x, y, z) = (me.pos.x, me.pos.y, me.pos.z);
        match (moved, turned) {
            (true, true) => self.send("position_look", map! { "x" => x, "y" => y, "z" => z, "yaw" => me.yaw, "pitch" => me.pitch, "flags" => flags }),
            (true, false) => self.send("position", map! { "x" => x, "y" => y, "z" => z, "flags" => flags }),
            (false, true) => self.send("look", map! { "yaw" => me.yaw, "pitch" => me.pitch, "flags" => flags }),
            _ if ground => self.send("flying", map! { "flags" => flags }),
            _ => {}
        }
    }

    /// Zasieg swiata, przy ktorym widac graczy tak daleko, jak chce ochrona.
    fn wanted_view(&self) -> i64 {
        let d = &self.cfg.dig;
        // Serwer pokazuje istoty tylko w tym zasiegu, z zapasem na ostrzezenie.
        if d.on && d.leave_player { (d.player_radius + 20).div_ceil(16) as i64 + 1 } else if d.on { 3 } else { 2 }
    }

    /// Klawisze trafiaja na serwer tylko przy zmianie, tak jak w grze.
    fn send_walk(&mut self) {
        let w = self.walk;
        let input = w.forward || w.jump;
        if self.walked == w {
            return;
        }
        let was = std::mem::replace(&mut self.walked, w);
        if input || was.forward || was.jump {
            self.send("player_input", map! { "inputs" => map! { "forward" => w.forward, "jump" => w.jump, "sprint" => w.sprint } });
        }
        if w.sprint != was.sprint {
            self.send("entity_action", map! { "entityId" => self.state.entity_id(), "actionId" => if w.sprint { "start_sprinting" } else { "stop_sprinting" }, "jumpBoost" => 0 });
        }
    }

    // ---- czynnosci, z ktorych korzysta kopanie ----

    pub fn say(&mut self, text: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || !self.ready || self.out_phase != Phase::Play {
            return false;
        }
        if let Some(command) = text.strip_prefix('/') {
            // Haslo z /login i /register nie trafia do dziennika.
            let word = command.split(' ').next().unwrap_or("").to_lowercase();
            let secret = ["l", "login", "reg", "register"].contains(&word.as_str()) || word.starts_with("changepass");
            self.log(Kind::Me, if secret { format!("/{word} ***") } else { text.to_owned() });
            self.send("chat_command", map! { "command" => command });
        } else {
            self.log(Kind::Me, text);
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            self.send("chat_message", map! {
                "message" => text.chars().take(256).collect::<String>(), "timestamp" => now, "salt" => 0, "signature" => Val::Null,
                "offset" => 0, "acknowledged" => vec![0u8; 3], "checksum" => 0
            });
        }
        true
    }

    pub fn select(&mut self, slot: usize) {
        if self.state.held != slot {
            self.state.held = slot;
            self.send("held_item_slot", map! { "slotId" => slot });
        }
    }

    /// Serwer dowie sie o tym razem z ruchem na koncu ticku.
    pub fn look(&mut self, yaw: f64, pitch: f64) {
        // Krotsza droga obrotu, bez skokow o pelne kolo.
        let was = self.state.me.yaw;
        let yaw = was + (yaw - was + 180.0).rem_euclid(360.0) - 180.0;
        (self.state.me.yaw, self.state.me.pitch) = (yaw, pitch.clamp(-90.0, 90.0));
    }

    pub fn target(&self) -> Option<Hit> {
        self.target_at(self.state.me.yaw, self.state.me.pitch)
    }

    /// Blok, na ktory postac patrzylaby pod tym katem.
    pub fn target_at(&self, yaw: f64, pitch: f64) -> Option<Hit> {
        self.state.world.look(self.eye(), yaw, pitch)
    }

    pub fn swing(&self) {
        self.send("arm_animation", map! { "hand" => 0 });
    }

    pub fn use_on(&mut self, hit: &Hit) {
        self.sequence += 1;
        self.send("block_place", map! {
            "hand" => 0, "location" => place(hit.pos), "direction" => hit.face, "cursorX" => hit.cursor.x, "cursorY" => hit.cursor.y,
            "cursorZ" => hit.cursor.z, "insideBlock" => false, "worldBorderHit" => false, "sequence" => self.sequence
        });
        self.swing();
    }

    /// Jaka czesc bloku znika w jednym ticku przy trzymanym przedmiocie. 1 to od razu caly.
    pub fn dig_speed(&self, state: u32) -> f64 {
        let (hard, kind, tier) = GAME.blocks.dig(state);
        if hard < 0.0 {
            return 0.0;
        }
        let item = self.state.item(self.state.held);
        let tool = item.and_then(|i| items::tool(items::name(i)));
        let fits = tool.filter(|t| kind > 0 && t.kind == kind);
        let mut v = fits.as_ref().map_or(1.0, |t| t.speed);
        if v > 1.0
            && let Some(eff) = item.map(|i| self.state.enchant(i, "efficiency")).filter(|e| *e > 0)
        {
            v += (eff * eff + 1) as f64;
        }
        // Id efektow: 2 pospiech, 3 zmeczenie.
        if let Some(a) = self.state.effects.get(&2) {
            v *= 1.0 + 0.2 * (*a as f64 + 1.0);
        }
        if let Some(a) = self.state.effects.get(&3) {
            v *= [0.3, 0.09, 0.0027, 0.00081][(*a).clamp(0, 3) as usize];
        }
        v *= self.state.attribute("player.block_break_speed", 1.0);
        let eye = self.eye().floor();
        if self.state.world.state(eye).is_some_and(|s| GAME.blocks.water[s as usize] >= 0) {
            v *= self.state.attribute("submerged_mining_speed", 0.2);
        }
        if !self.state.me.on_ground {
            v /= 5.0;
        }
        let harvest = tier == 0 || fits.is_some_and(|t| t.tier >= tier);
        if hard == 0.0 { 1.0 } else { v / hard / if harvest { 30.0 } else { 100.0 } }
    }

    /// Jeden tick kopania bloku, na ktory patrzy postac. true, gdy blok wlasnie pekl.
    pub fn dig(&mut self, hit: &Hit) -> bool {
        if self.dig_rest > 0 {
            self.dig_rest -= 1;
            return false;
        }
        let speed = self.dig_speed(hit.state);
        let slot = self.state.held;
        if let Some(d) = self.dig.as_mut().filter(|d| d.pos == hit.pos && d.slot == slot) {
            (d.progress, d.face) = (d.progress + speed, hit.face);
            if d.progress < 1.0 {
                self.swing();
                return false;
            }
            self.dig = None;
            self.dig_rest = 5;
            self.dig_send(2, hit);
            self.state.world.predict(hit.pos, 0, self.sequence);
            self.swing();
            return true;
        }
        self.dig_stop();
        self.dig_send(0, hit);
        self.swing();
        if speed >= 1.0 {
            self.state.world.predict(hit.pos, 0, self.sequence);
            return true;
        }
        self.dig = Some(Dig { pos: hit.pos, face: hit.face, progress: 0.0, slot });
        false
    }

    fn dig_send(&mut self, status: i64, hit: &Hit) {
        self.sequence += 1;
        self.send("block_dig", map! { "status" => status, "location" => place(hit.pos), "face" => hit.face, "sequence" => self.sequence });
    }

    pub fn dig_stop(&mut self) {
        if let Some(d) = self.dig.take() {
            self.send("block_dig", map! { "status" => 1, "location" => place(d.pos), "face" => d.face, "sequence" => 0 });
        }
    }

    pub fn eye(&self) -> Vec3 {
        let p = self.state.me.pos;
        Vec3::new(p.x, p.y + 1.62, p.z)
    }

    pub fn at_wall(&self) -> bool {
        self.body.wall
    }

    pub fn use_item(&mut self, hand: i64) {
        self.sequence += 1;
        let me = &self.state.me;
        self.send("use_item", map! { "hand" => hand, "sequence" => self.sequence, "rotation" => map! { "x" => me.yaw, "y" => me.pitch } });
    }

    pub fn release(&self) {
        self.send("block_dig", map! { "status" => 5, "location" => place((0, 0, 0)), "face" => 0, "sequence" => 0 });
    }

    /// Nie zgadujemy wyniku klikniecia: serwer sam odesle zmienione pola.
    pub fn click(&self, slot: usize, button: i64, mode: i64) {
        let (id, state_id) = self.state.window.as_ref().map_or((0, self.state.inventory.state_id), |w| (w.id, w.bag.state_id));
        self.send("window_click", map! {
            "windowId" => id, "stateId" => state_id, "slot" => slot, "mouseButton" => button, "mode" => mode, "changedSlots" => Vec::<Val>::new()
        });
    }

    pub fn close_window(&mut self) {
        if let Some(w) = self.state.window.take() {
            self.send("close_window", map! { "windowId" => w.id });
            self.refresh_inventory();
        }
    }

    /// Puste klikniecie ze starym numerem stanu: serwer odpowiada pelnym ekwipunkiem.
    fn refresh_inventory(&self) {
        self.send("window_click", map! {
            "windowId" => 0, "stateId" => -1, "slot" => -999, "mouseButton" => 0, "mode" => 0, "changedSlots" => Vec::<Val>::new()
        });
    }

    // ---- otwieranie w Minecrafcie ----

    /// Gra czeka w kolejce, az konto bedzie w stanie, ktory da sie jej pokazac.
    pub fn admit(&mut self) {
        if self.waiting.is_empty() || !self.ready || !self.placed || self.bundle || self.in_phase != Phase::Play || self.out_phase != Phase::Play {
            return;
        }
        if self.waiting.front().and_then(|id| self.sessions.get(id)).is_some_and(|s| Instant::now() < s.calm) {
            return;
        }
        let Some(id) = self.waiting.pop_front() else { return };
        let Some(session) = self.sessions.get(&id) else { return };
        if session.config_version != self.config_version {
            return self.kick(id, "Konto właśnie zmieniło serwer. Wejdź jeszcze raz");
        }
        self.mine.restart = true;
        self.dig_stop();
        self.walk = Walk::default();
        self.send_walk();
        self.flush_signed();
        self.local = Some(id);
        let has_chunks = !self.state.world.chunks.is_empty();
        let Some(session) = self.sessions.get_mut(&id) else { return };
        for raw in self.state.replay(OUR_TELEPORT) {
            session.conn.send(raw);
        }
        session.joined = true;
        session.swallow_batch = has_chunks;
        let settings = session.settings.clone();
        let payloads = std::mem::take(&mut session.payloads);
        let missing: Vec<Val> = self.state.packs.iter().filter(|(u, _)| !session.packs.contains_key(u)).map(|(_, p)| p.clone()).collect();
        for p in &missing {
            self.offer_pack(id, p, false);
        }
        if let Some(raw) = settings {
            self.send_raw(reid(&raw, Phase::Play, Dir::Server, "settings").into());
        }
        for raw in payloads {
            self.send_raw(reid(&raw, Phase::Play, Dir::Server, "custom_payload").into());
        }
        self.log(Kind::Info, "Otwarto konto w Minecrafcie");
    }

    fn detach(&mut self, id: u64, session: &Session) {
        self.waiting.retain(|s| *s != id);
        if self.local != Some(id) {
            return;
        }
        self.local = None;
        if self.conn.is_none() {
            return;
        }
        self.window_closed();
        // Najpierw to, na co serwer czeka, potem puszczenie wszystkich przyciskow.
        for reply in std::mem::take(&mut self.owed) {
            self.reply(reply);
        }
        if self.out_phase == Phase::Play {
            let hands = std::mem::take(&mut self.hands);
            if hands.input {
                self.send("player_input", map! { "inputs" => Val::Map(Vec::new()) });
            }
            if hands.sprint {
                self.send("entity_action", map! { "entityId" => self.state.entity_id(), "actionId" => "stop_sprinting", "jumpBoost" => 0 });
            }
            if hands.using {
                self.release();
            }
            if self.state.window.is_some() { self.close_window() } else { self.refresh_inventory() }
            self.view = self.wanted_view();
            self.look = session.look.clone();
            self.send("settings", quiet_settings(self.look.as_ref(), self.view));
            if self.state.health <= 0.0 {
                self.plan_respawn();
            }
        }
        self.sent.idle = 20;
        self.lobby.reset();
        self.captcha = Captcha::default();
        self.log(Kind::Info, "Zamknięto okno, konto gra dalej w tle");
    }

    /// Pakiet od otwartej gry: zapamietaj, co trzeba, i przekaz serwerowi.
    pub fn from_local(&mut self, id: u64, raw: Raw) -> Result<(), String> {
        let phase = self.out_phase;
        let name = name_of(phase, Dir::Server, &raw);
        let read = || decode(phase, Dir::Server, &raw);
        let Some(session) = self.sessions.get_mut(&id) else { return Ok(()) };
        match name {
            "keep_alive" | "cookie_response" | "chat_session_update" => return Ok(()),
            "resource_pack_receive" => {
                let p = read()?;
                let uuid = p.get("uuid").uuid();
                if session.packs.get(&uuid) == Some(&false) {
                    return Ok(());
                }
                // 3 i 4 to dopiero "przyjeta" i "pobrana", serwer czeka jeszcze na wynik.
                if ![3, 4].contains(&p.get("result").int()) {
                    self.paid(Reply::Pack(uuid));
                }
            }
            "pong" => self.paid(Reply::Pong(read()?.get("id").int())),
            "settings" => session.look = Some(read()?),
            // faza konfiguracji
            "select_known_packs" => {
                // Zawsze prosimy o pelne dane, bo z nich bedzie korzystac nastepne otwarte okno.
                self.paid(Reply::Known);
                self.reply(Reply::Known);
                return Ok(());
            }
            "accept_code_of_conduct" => self.paid(Reply::Conduct),
            "finish_configuration" => {
                self.paid(Reply::Finish);
                self.send_raw(raw);
                self.out_phase = Phase::Play;
                return Ok(());
            }
            "configuration_acknowledged" => {
                self.paid(Reply::Reconfigure);
                self.send_raw(raw);
                self.out_phase = Phase::Config;
                return Ok(());
            }
            // faza gry
            "teleport_confirm" => {
                if read()?.get("teleportId").int() == OUR_TELEPORT {
                    return Ok(());
                }
                self.paid(Reply::Teleport(0));
            }
            "chunk_batch_received" => {
                if std::mem::take(&mut session.swallow_batch) {
                    return Ok(());
                }
                self.paid(Reply::Batch);
            }
            "player_loaded" => {
                if std::mem::replace(&mut self.loaded, true) {
                    return Ok(());
                }
            }
            "position" | "position_look" | "look" | "flying" => {
                let p = read()?;
                let me = &mut self.state.me;
                if name.starts_with("position") {
                    me.pos = Vec3::new(p.get("x").num(), p.get("y").num(), p.get("z").num());
                }
                if name.ends_with("look") {
                    (me.yaw, me.pitch) = (p.get("yaw").num(), p.get("pitch").num());
                }
                me.on_ground = p.get("flags").get("onGround").bool();
                me.vel = Vec3::default();
            }
            "vehicle_move" => {
                let p = read()?;
                if let Some(v) = self.state.vehicle() {
                    self.state.move_entity(v, Vec3::new(p.get("x").num(), p.get("y").num(), p.get("z").num()), None);
                }
            }
            "held_item_slot" => self.state.held = read()?.get("slotId").int().clamp(0, 8) as usize,
            "abilities" => self.state.flying = read()?.get("flags").int() & 2 != 0,
            "player_input" => {
                let p = read()?;
                self.hands.input = matches!(p.get("inputs"), Val::Map(m) if m.iter().any(|(_, v)| v.bool()));
            }
            "entity_action" => match read()?.get("actionId").str() {
                "start_sprinting" => self.hands.sprint = true,
                "stop_sprinting" => self.hands.sprint = false,
                _ => {}
            },
            "use_item" => self.hands.using = true,
            "block_dig" if read()?.get("status").int() == 5 => self.hands.using = false,
            "close_window" => self.state.window = None,
            // Czlowiek (albo mod w grze) odpowiedzial pierwszy.
            "custom_click_action" | "chat_command" | "chat_command_signed" => self.forget_dialog(),
            _ => {}
        }
        self.send_raw(raw);
        Ok(())
    }
}

/// Komunikat o sprawdzaniu, czy gra czlowiek. Blad logowania premium tez mowi o weryfikacji, ale nicku.
fn refuses_bots(text: &str) -> bool {
    has(text, &["weryfik", "verif", "captcha", "antybot", "anty-bot", "antibot", "anti-bot", "not a robot"]) && !has(text, &["username", "session", "sesj"])
}

fn place(p: Pos) -> Val {
    map! { "x" => p.0, "y" => p.1, "z" => p.2 }
}

impl From<Fail> for String {
    fn from(f: Fail) -> String {
        f.msg
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rozpoznaje_wyrzucenie_przez_weryfikacje() {
        let t = |s: &str| refuses_bots(&normalize(s));
        assert!(t("Wyrzucono: Nie udało się zweryfikować połączenia") && t("Wyrzucono: §cWeryfikacja nieudana") && t("Bot verification failed"));
        assert!(!t("Failed to verify username!") && !t("Wyrzucono: Serwer jest pełny") && !t("Serwer przestał odpowiadać"));
    }

    #[test]
    fn konto_wstaje_po_bledzie_programu() {
        let dir = std::env::temp_dir().join(format!("konta-blad-{}", std::process::id()));
        let store = Arc::new(Store::open(&dir, None).unwrap());
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let cfg = AccountCfg { nick: "Proba".into(), server: server.local_addr().unwrap().to_string(), ..Default::default() };
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let h = spawn(cfg, door, store, Arc::new(|| {})).unwrap();
        h.cmd(Cmd::Start);
        server.accept().unwrap();
        h.cmd(Cmd::Crash);
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(h.view().status, Status::Waiting);
        assert!(h.view().detail.contains("Wewnętrzny błąd"));
        h.cmd(Cmd::Stop(String::new()));
        std::thread::sleep(Duration::from_millis(900));
        assert_eq!(h.view().status, Status::Stopped);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
