//! Wszystkie konta razem.
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::engine::{self, Cmd, Handle, Notify, PACK_PORT, Status};
use crate::history::{History, minute};
use crate::launch;
use crate::net::{self, Fail, Net};
use crate::store::{AccountCfg, FIRST_PORT, FarmCfg, Store};

/// Serwery ograniczaja wejscia z jednego adresu do jednego na kilka sekund.
const STAGGER: Duration = Duration::from_secs(5);

pub struct Manager {
    pub store: Arc<Store>,
    pub history: History,
    notify: Notify,
    /// Ktos uruchomil program drugi raz: trzeba pokazac to okno.
    show: Notify,
    accounts: Mutex<Vec<(String, Arc<Handle>)>>,
    queue: Mutex<VecDeque<String>>,
}

impl Manager {
    /// `door` pilnuje tez, zeby program dzialal tylko raz.
    pub fn new(store: Arc<Store>, door: TcpListener, notify: Notify, show: Notify) -> Arc<Manager> {
        let m = Arc::new(Manager { history: History::open(store.dir()), store, notify, show, accounts: Mutex::default(), queue: Mutex::default() });
        for cfg in m.store.data().accounts {
            m.add(cfg);
        }
        let packs = m.clone();
        std::thread::spawn(move || {
            for s in door.incoming().flatten() {
                let m = packs.clone();
                std::thread::spawn(move || drop(m.serve_pack(s)));
            }
        });
        let counter = m.clone();
        std::thread::spawn(move || {
            for n in 1u64.. {
                std::thread::sleep(Duration::from_secs(2));
                counter.count();
                if n.is_multiple_of(60) {
                    counter.history.save(minute());
                }
            }
        });
        let starter = m.clone();
        std::thread::spawn(move || {
            loop {
                let next = starter.queue.lock().unwrap().pop_front();
                match next.and_then(|id| starter.get(&id)) {
                    Some(h) => {
                        h.cmd(Cmd::Start);
                        std::thread::sleep(STAGGER);
                    }
                    None => std::thread::sleep(Duration::from_millis(200)),
                }
            }
        });
        m
    }

    /// Dopisuje do historii to, co konta zrobily od ostatniego razu.
    fn count(&self) {
        // Blokada na caly czas: usuniete wlasnie konto nie moze wrocic do historii.
        let all = self.accounts.lock().unwrap();
        let now = minute();
        all.iter().for_each(|(id, h)| self.history.feed(id, h.view().stats, now));
    }

    pub fn get(&self, id: &str) -> Option<Arc<Handle>> {
        self.accounts.lock().unwrap().iter().find(|(i, _)| i == id).map(|(_, h)| h.clone())
    }

    /// Port bywa zajety przez inny program: wtedy bierzemy nastepny wolny.
    fn add(&self, mut cfg: AccountCfg) -> bool {
        let taken: Vec<u16> = self.store.data().accounts.iter().filter(|a| a.id != cfg.id).map(|a| a.port).collect();
        let first = cfg.port.max(FIRST_PORT);
        let door = (first..=u16::MAX).chain(FIRST_PORT..first).filter(|p| !taken.contains(p)).find_map(|p| Some((p, TcpListener::bind(net::local(p)).ok()?)));
        let Some((port, door)) = door else { return false };
        if port != cfg.port {
            cfg.port = port;
            self.store.update(&cfg.id, |c| c.port = port);
        }
        let id = cfg.id.clone();
        let Ok(h) = engine::spawn(cfg, door, self.store.clone(), self.notify.clone()) else { return false };
        self.accounts.lock().unwrap().push((id, Arc::new(h)));
        true
    }

    pub fn put(&self, cfg: AccountCfg) -> Result<String, String> {
        let cfg = self.store.put(cfg)?;
        let id = cfg.id.clone();
        match self.get(&id) {
            Some(h) => h.cmd(Cmd::Config(Box::new(cfg))),
            None if !self.add(cfg) => return Err("Konto jest zapisane, ale system nie pozwolił go włączyć. Uruchom program ponownie".into()),
            None => {}
        }
        Ok(id)
    }

    pub fn remove(&self, id: &str) {
        self.dequeue(id);
        let mut all = self.accounts.lock().unwrap();
        if let Some(i) = all.iter().position(|(a, _)| a == id) {
            all.remove(i).1.cmd(Cmd::Quit);
        }
        self.history.remove(id);
        self.store.change(|d| d.accounts.retain(|a| a.id != id));
    }

    fn dequeue(&self, id: &str) {
        self.queue.lock().unwrap().retain(|q| q != id);
    }

    pub fn start(&self, id: &str) {
        self.dequeue(id);
        self.get(id).iter().for_each(|h| h.cmd(Cmd::Start));
    }

    pub fn stop(&self, id: &str) {
        self.dequeue(id);
        self.get(id).iter().for_each(|h| h.cmd(Cmd::Stop(String::new())));
    }

    pub fn start_all(&self) {
        self.start_these(|_| true);
    }

    /// Wlacza konta po kolei, z odstepem.
    pub fn start_these(&self, wanted: impl Fn(&str) -> bool) {
        let mut queue = self.queue.lock().unwrap();
        for a in self.store.data().accounts.into_iter().filter(|a| wanted(&a.id)) {
            if let Some(h) = self.get(&a.id)
                && h.view().status == Status::Stopped
                && !queue.contains(&a.id)
            {
                h.cmd(Cmd::Queue);
                queue.push_back(a.id);
            }
        }
    }

    pub fn stop_all(&self) {
        self.queue.lock().unwrap().clear();
        self.accounts.lock().unwrap().iter().for_each(|(_, h)| h.cmd(Cmd::Stop(String::new())));
    }

    /// Zamyka wszystko przed wyjsciem z programu.
    pub fn quit(&self) {
        self.count();
        self.history.save(minute());
        self.queue.lock().unwrap().clear();
        self.accounts.lock().unwrap().iter().for_each(|(_, h)| h.cmd(Cmd::Quit));
        std::thread::sleep(Duration::from_millis(300));
    }

    pub fn running(&self) -> usize {
        self.running_ids().len()
    }

    pub fn running_ids(&self) -> Vec<String> {
        self.accounts.lock().unwrap().iter().filter(|(_, h)| h.view().status != Status::Stopped).map(|(id, _)| id.clone()).collect()
    }

    pub fn farm(&self, id: &str, on: bool) {
        self.store.update(id, |c| c.farm.on = on);
        self.push(id);
    }

    fn push(&self, id: &str) {
        if let (Some(h), Some(c)) = (self.get(id), self.store.account(id)) {
            h.cmd(Cmd::Config(Box::new(c)));
        }
    }

    /// Te same ustawienia farmy na podanych kontach. Wlaczenie farmy zostaje, jak bylo.
    pub fn set_farm(&self, ids: &[String], farm: &FarmCfg) {
        let mut farm = farm.clone();
        farm.fix();
        self.store.change(|d| {
            for a in d.accounts.iter_mut().filter(|a| ids.contains(&a.id)) {
                a.farm = FarmCfg { on: a.farm.on, ..farm.clone() };
            }
        });
        ids.iter().for_each(|id| self.push(id));
    }

    pub fn capture(&self) -> Result<(), String> {
        let game = launch::capture()?;
        self.store.change(|d| d.game = Some(game));
        Ok(())
    }

    /// Otwiera konto w oknie gry. Czeka kilka sekund, czy gra sie nie zamknie.
    pub fn open(&self, id: &str) -> Result<(), String> {
        let cfg = self.store.account(id).ok_or("Nie ma takiego konta")?;
        let view = self.get(id).ok_or("Nie ma takiego konta")?.view();
        if view.open {
            return Err("To konto jest już otwarte".into());
        }
        if view.status != Status::Online {
            return Err("Najpierw uruchom konto i poczekaj, aż będzie na serwerze".into());
        }
        let data = self.store.data();
        let game = data.game.ok_or("Najpierw zapamiętaj grę w Ustawieniach programu")?;
        launch::apple_bot(&game, &cfg.farm);
        launch::open(&game, cfg.port, data.ram)
    }

    /// Paczka zasobow konta pobrana przez jego proxy.
    fn serve_pack(&self, mut s: TcpStream) -> std::io::Result<()> {
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") && head.len() < 8192 {
            let mut b = [0];
            s.read_exact(&mut b)?;
            head.push(b[0]);
        }
        let head = String::from_utf8_lossy(&head);
        if head.starts_with("GET /pokaz ") {
            (self.show)();
            return s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nKonta");
        }
        let mut path = head.split(' ').nth(1).unwrap_or("").strip_prefix("/paczka/").unwrap_or("").split('/');
        match self.fetch_pack(path.next().unwrap_or(""), path.next().unwrap_or("")) {
            Ok(mut r) => {
                s.write_all(r.head.as_bytes())?;
                std::io::copy(&mut r.stream, &mut s).map(drop)
            }
            Err(e) => write!(s, "HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", e.msg.len(), e.msg),
        }
    }

    fn fetch_pack(&self, id: &str, uuid: &str) -> Net<net::Reply> {
        let none = || Fail::new("Nie ma takiej paczki");
        let uuid = u128::from_str_radix(&uuid.replace('-', ""), 16).map_err(|_| none())?;
        let mut url = self.get(id).and_then(|h| h.shared.packs.lock().unwrap().get(&uuid).cloned()).ok_or_else(none)?;
        let proxy = net::parse_proxy(&self.store.account(id).ok_or_else(none)?.proxy)?;
        for _ in 0..6 {
            let agent = format!("Minecraft Java/{}", crate::data::GAME.version);
            let r = net::request(proxy.as_ref(), "GET", &url, &[("User-Agent", &agent)], None)?;
            match r.header("location").filter(|_| (300..400).contains(&r.status)) {
                Some(to) if to.contains("://") => url = to.to_owned(),
                Some(to) => {
                    let u = net::parse_url(&url)?;
                    url = format!("{}://{}:{}/{}", if u.secure { "https" } else { "http" }, u.host, u.port, to.trim_start_matches('/'));
                }
                None => return Ok(r),
            }
        }
        Err(Fail::new("Za dużo przekierowań"))
    }
}

/// Prosi juz dzialajacy program, zeby pokazal swoje okno. false, gdy port zajmuje cos innego.
pub fn show_running() -> bool {
    let url = format!("http://127.0.0.1:{PACK_PORT}/pokaz");
    net::request(None, "GET", &url, &[], None).is_ok_and(|r| r.body().is_ok_and(|b| b == b"Konta"))
}

pub fn pack_door() -> Option<TcpListener> {
    TcpListener::bind(net::local(PACK_PORT)).ok()
}
