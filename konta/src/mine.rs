//! Kopanie dla konta bez okna. Zasady przeniesione z moda AutoMiner 2.7.4: tunel na wybranej wysokosci,
//! zyly rud, zbieranie, omijanie zagrozen, jedzenie, naprawa, sprzedaz smieci i skrzynka w bazie.
//!
//! Kopanie jest zwykla funkcja `async`, ktora idzie o krok do przodu w kazdym ticku gry. Zatrzymanie to
//! porzucenie jej w polowie: przy nastepnym starcie zaczyna od sprawdzenia, gdzie konto stoi i co ma.
use std::cell::{Ref, RefCell, RefMut};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use crate::data::GAME;
use crate::engine::{Core, Kind};
use crate::items::{self, count, is_pickaxe};
use crate::ore::{KINDS, best_y, is_junk};
use crate::path::{Sense, SIDES, YAW, falling, mid, to_side};
use crate::physics::Walk;
use crate::proto::Val;
use crate::state::Neighbor;
use crate::store::{Height, Mine, MineCfg, Way};
use crate::text::{has, normalize};
use crate::world::{Pos, Vec3, plus};

/// Tak daleko siega reka, liczac od oczu do srodka bloku.
const REACH: f64 = 4.25;
/// Dalej niz tyle blokow od ostatniego miejsca: to juz nie ta kopalnia, tylko np. spawn.
const AWAY: f64 = 64.0;
const BAD_FOOD: [&str; 6] = ["rotten_flesh", "spider_eye", "pufferfish", "poisonous_potato", "chorus_fruit", "suspicious_stew"];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Zebrane sztuki kazdego rodzaju.
    pub items: [u32; KINDS],
    /// Wykopane bloki zaznaczonych rud.
    pub blocks: u32,
    /// Stosy odlozone w bazie.
    pub stashed: u32,
    pub ticks: u64,
}

/// Kurs do skrzynki w bazie. Teleport potrafi przelaczyc konto na inny serwer i zaczac kopanie od nowa,
/// dlatego etap zyje poza nim.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Trip {
    #[default]
    None,
    /// Zapis domu w kopalni, a potem baza.
    Start,
    /// Sam zapis domu (proba z ustawien).
    Save,
    ToBase,
    InBase,
    /// Komenda /home jeszcze nie poszla.
    Home,
    ToMine,
}

/// Czesc kopania, ktora przezywa zatrzymanie.
#[derive(Default)]
pub struct MineData {
    pub note: String,
    pub stats: Stats,
    /// Konto zmienilo swiat albo otwarto je w grze: zaczynamy od nowa.
    pub restart: bool,
    pub trouble: bool,
    pub trip: Trip,
    /// O kurs poprosil czlowiek, wiec ma dzialac takze przy wylaczonym kopaniu.
    pub asked: bool,
    pub height: Option<i32>,
    pub near: Option<(String, u32)>,
    clock: u64,
    settle: u32,
    warned: bool,
    command_at: u64,
    said: (String, u64),
}

pub struct Job(Pin<Box<dyn Future<Output = ()>>>);

pub fn is_container(name: &str) -> bool {
    has(name, &["chest", "barrel", "shulker_box"]) && name != "ender_chest"
}

pub fn tick(core: &Rc<RefCell<Core>>, job: &mut Option<Job>) {
    {
        let mut c = core.borrow_mut();
        let c = &mut *c;
        c.mine.clock += 1;
        let active = c.cfg.dig.on || c.mine.asked;
        if c.guard() {
            *job = None;
            return;
        }
        if std::mem::take(&mut c.mine.restart) || !active || c.lobby.busy || c.captcha.on {
            if job.take().is_some() {
                c.stand();
            }
            c.mine.settle = 0;
        }
        if !active {
            c.mine.height = None;
            return;
        }
        if c.captcha.on {
            c.mine.note = "Czeka, aż przejdziesz captchę".into();
            return;
        }
        if c.lobby.busy {
            c.mine.note = c.lobby.note.clone();
            return;
        }
        if job.is_none() {
            c.mine.trouble = false;
            // Po wejsciu albo zamknieciu okna dajemy swiatu chwile na wczytanie.
            c.mine.settle += 1;
            if c.mine.settle < 40 {
                return;
            }
            c.close_window();
        }
        if c.has_mine_items() && !c.mine.trouble && c.cfg.dig.on {
            c.mine.stats.ticks += 1;
        }
    }
    let j = job.get_or_insert_with(|| Job(Box::pin(Miner::new(core.clone()).run())));
    if j.0.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_ready() {
        *job = None;
        let mut c = core.borrow_mut();
        c.stand();
        if std::mem::take(&mut c.mine.asked) && !c.cfg.dig.on {
            c.mine.note.clear();
        }
    }
}

/// Czeka podana liczbe tickow gry.
struct Ticks(u32);

impl Future for Ticks {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, _: &mut Context) -> Poll<()> {
        if self.0 == 0 {
            return Poll::Ready(());
        }
        self.0 -= 1;
        Poll::Pending
    }
}

fn wait(ticks: u32) -> Ticks {
    Ticks(ticks)
}

fn flat(a: Vec3, b: Vec3) -> f64 {
    (a.x - b.x).hypot(a.z - b.z)
}

fn far(a: Vec3, b: Vec3) -> f64 {
    Vec3::new(a.x - b.x, a.y - b.y, a.z - b.z).len()
}

fn gap(a: Pos, b: Pos) -> f64 {
    far(mid(a), mid(b))
}

/// Kat, pod ktorym z jednego miejsca widac drugie.
fn angles(from: Vec3, to: Vec3) -> (f64, f64) {
    let (x, y, z) = (to.x - from.x, to.y - from.y, to.z - from.z);
    (z.atan2(x).to_degrees() - 90.0, -y.atan2(x.hypot(z)).to_degrees())
}

impl Core {
    /// Puszcza wszystkie klawisze i przestaje kopac.
    fn stand(&mut self) {
        self.walk = Walk::default();
        self.dig_stop();
    }

    /// Pole, w ktorym stoi postac. Odrobina w gore, bo np. piasek dusz jest nizszy niz caly blok.
    pub fn feet(&self) -> Pos {
        let p = self.state.me.pos;
        Vec3::new(p.x, p.y + 0.2, p.z).floor()
    }

    fn find(&self, test: impl Fn(&Val) -> bool, mut range: std::ops::Range<usize>) -> Option<usize> {
        range.find(|i| self.state.item(*i).is_some_and(&test))
    }

    fn sum(&self, test: impl Fn(&Val) -> bool) -> usize {
        (0..36).filter(|i| self.state.item(*i).is_some_and(&test)).count()
    }

    fn empty(&self) -> usize {
        (0..36).filter(|i| self.state.item(*i).is_none()).count()
    }

    /// Kilof albo zaznaczona ruda znaczy, ze konto jest juz na swoim trybie, a nie w lobby.
    pub fn has_mine_items(&self) -> bool {
        self.find(|i| is_pickaxe(i) || self.cfg.dig.wants_item(items::name(i)).is_some(), 0..36).is_some()
    }

    /// Postac stoi przy zapisanej skrzynce, czyli w bazie, a nie w kopalni.
    fn in_base(&self) -> bool {
        self.cfg.dig.chest.is_some_and(|c| gap(c, self.feet()) <= 16.0)
    }

    /// Po zamknieciu okna konto kopie tam, gdzie je zostawiono. Wyjatek to baza: stamtad wraca do swojej kopalni.
    pub fn window_closed(&mut self) {
        if !(self.in_base() && self.cfg.mine.as_ref().is_some_and(|m| m.home)) {
            self.forget_mine();
        }
    }

    /// Czlowiek przestawil konto albo zmienil ustawienia: stare miejsce juz nie obowiazuje.
    pub fn forget_mine(&mut self) {
        (self.mine.trip, self.mine.asked) = (Trip::None, false);
        if self.cfg.mine.take().is_some() {
            self.store.update(&self.cfg.id, |c| c.mine = None);
        }
    }

    fn remember_mine(&mut self, now: Mine) {
        let old = self.cfg.mine.as_ref();
        if old == Some(&now) {
            return;
        }
        // Na dysk trafia rzadko: wystarczy wiedziec, w ktorej okolicy jest kopalnia.
        let saved = self.store.account(&self.cfg.id).and_then(|a| a.mine);
        let stale = saved.is_none_or(|s| s.world != now.world || s.way != now.way || s.home != now.home || s.start_y != now.start_y || gap(s.at, now.at) > 24.0);
        if stale {
            self.store.update(&self.cfg.id, |c| c.mine = Some(now.clone()));
        }
        self.cfg.mine = Some(now);
    }

    fn away(&self) -> bool {
        self.cfg.mine.as_ref().is_some_and(|m| m.world != self.state.world_name() || gap(m.at, self.feet()) > AWAY)
    }

    /// Najblizszy gracz, ktory nie jest innym kontem z tego programu.
    fn stranger(&self) -> Option<(Neighbor, f64)> {
        self.state.neighbors().next()?;
        let own: Vec<String> = self.store.data().accounts.into_iter().map(|a| a.nick).collect();
        let me = self.state.me.pos;
        self.state
            .neighbors()
            .filter(|n| n.listed || !self.cfg.dig.only_listed)
            .filter(|n| !own.iter().any(|o| o.eq_ignore_ascii_case(&n.name)))
            .map(|n| {
                let d = far(n.pos, me);
                (n, d)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Ochrona: malo zycia albo obcy gracz. true, gdy konto wlasnie wyszlo z serwera.
    fn guard(&mut self) -> bool {
        let d = self.cfg.dig.clone();
        let mining = d.on && self.has_mine_items() && !self.lobby.busy;
        if !mining && (d.only_mining || !self.has_mine_items()) {
            self.mine.near = None;
            return false;
        }
        let health = self.state.health;
        if d.leave_health && health > 0.0 && health <= d.hearts * 2.0 + 0.01 {
            self.lost(&format!("Kopanie zatrzymane: mało życia ({:.1} serca, limit {:.1})", health / 2.0, d.hearts).replace('.', ","), true);
            return true;
        }
        // W bazie gracze sa czyms zwyklym.
        let base = matches!(self.mine.trip, Trip::ToBase | Trip::InBase | Trip::Home | Trip::ToMine);
        let near = if d.leave_player && !base { self.stranger() } else { None };
        let Some((n, dist)) = near else {
            (self.mine.near, self.mine.warned) = (None, false);
            return false;
        };
        let (dist, limit) = (dist.round() as u32, d.player_radius);
        if dist <= limit {
            let ghost = if n.invisible { " (niewidzialny)" } else { "" };
            self.lost(&format!("Kopanie zatrzymane: w pobliżu jest gracz {}{ghost}, {dist} m od konta", n.name), true);
            return true;
        }
        if dist <= limit + 20 && !std::mem::replace(&mut self.mine.warned, true) {
            self.log(Kind::Mine, format!("Uwaga: gracz {} jest {dist} m od konta. Przy {limit} m konto wyjdzie z serwera", n.name));
        }
        self.mine.near = Some((n.name, dist));
        false
    }

    /// Kat, pod ktorym widac ten blok. Najpierw srodek, potem miejsca blizej krawedzi.
    fn aim_at(&self, pos: Pos) -> Option<(f64, f64)> {
        const SPOTS: [(f64, f64, f64); 15] = [
            (0.5, 0.5, 0.5), (0.5, 0.78, 0.5), (0.5, 0.22, 0.5), (0.5, 0.95, 0.5), (0.5, 0.05, 0.5), (0.05, 0.5, 0.5), (0.95, 0.5, 0.5), (0.5, 0.5, 0.05), (0.5, 0.5, 0.95),
            (0.15, 0.85, 0.15), (0.85, 0.85, 0.15), (0.15, 0.85, 0.85), (0.85, 0.85, 0.85), (0.15, 0.15, 0.5), (0.85, 0.15, 0.5),
        ];
        let eye = self.eye();
        SPOTS.iter().find_map(|s| {
            let (yaw, pitch) = angles(eye, Vec3::new(pos.0 as f64 + s.0, pos.1 as f64 + s.1, pos.2 as f64 + s.2));
            self.target_at(yaw, pitch).is_some_and(|h| h.pos == pos).then_some((yaw, pitch))
        })
    }

    /// Najlepsze narzedzie z paska. Do rud pierwszenstwo ma szczescie, potem jedwabny dotyk.
    fn best_tool(&self, state: u32, ore: bool) -> usize {
        let (_, kind, tier) = GAME.blocks.dig(state);
        let score = |slot: usize| {
            let Some(item) = self.state.item(slot) else { return 1.0 };
            if items::wear(item).is_some_and(|w| w.left <= 3) {
                return 0.5;
            }
            let Some(t) = items::tool(items::name(item)).filter(|t| kind > 0 && t.kind == kind) else { return if tier == 0 { 7.0 } else { 1.0 } };
            let level = |n: &str| self.state.enchant(item, n) as f64;
            let eff = level("efficiency");
            let mut s = t.speed + if eff > 0.0 { eff * eff + 1.0 } else { 0.0 };
            if t.tier >= tier {
                s += 6.0;
                if ore {
                    s += if level("fortune") > 0.0 { 20.0 + level("fortune") * 5.0 } else if level("silk_touch") > 0.0 { 10.0 } else { 0.0 };
                }
            }
            s
        };
        let mut best = (self.state.held, score(self.state.held));
        for slot in 0..9 {
            let s = score(slot);
            if s > best.1 + 0.1 {
                best = (slot, s);
            }
        }
        best.0
    }
}

/// `items`: pole, rodzaj i nazwa kazdej rzeczy w menu. Numer w nazwie jest pewniejszy niz kolejnosc.
fn pick_home(items: &[(usize, &str, String)], number: usize) -> Option<usize> {
    let real: Vec<_> = items.iter().filter(|(_, kind, _)| !kind.ends_with("glass_pane")).collect();
    let first = |label: &str| label.split(|c: char| !c.is_ascii_digit()).find(|p| !p.is_empty()).and_then(|n| n.parse::<usize>().ok());
    let named: Vec<usize> = real.iter().filter(|(_, _, l)| first(l) == Some(number)).map(|(s, _, _)| *s).collect();
    if let [slot] = named[..] {
        return Some(slot);
    }
    ["_wool", "_bed"].iter().find_map(|end| {
        let homes: Vec<usize> = real.iter().filter(|(_, kind, _)| kind.ends_with(end)).map(|(s, _, _)| *s).collect();
        homes.get(number.checked_sub(1)?).copied()
    })
}

struct Miner {
    core: Rc<RefCell<Core>>,
    /// Kierunek tunelu: miejsce w SIDES.
    way: usize,
    start_y: i32,
    /// Wysokosc, na ktorej ma isc tunel.
    base: i32,
    /// Ktora strone wybiera przy omijaniu: 1 prawa, -1 lewa.
    bias: i32,
    path: VecDeque<Pos>,
    vein: Vec<Pos>,
    /// Ktore rodzaje blokow sa zaznaczone, wedlug numeru bloku. Bez tego szukanie porownywaloby napisy.
    wanted: Vec<bool>,
    wanted_for: MineCfg,
    scanned: (Pos, u64),
    ore: Option<Pos>,
    /// Miejsca, ktorych przez jakis czas nie probuje.
    blocked: HashMap<Pos, u64>,
    /// Ile razy pekl ten sam blok. Serwer, ktory go oddaje, nie pozwala tu kopac.
    broken: HashMap<Pos, (u32, u64)>,
    /// Niedawno wykopane rudy: to, co lezy obok, warto podniesc.
    mined: HashMap<Pos, u64>,
    ignored: HashMap<i64, u64>,
    failed: [u64; 4],
    drop: Option<i64>,
    drop_ticks: u32,
    wait_drop: u32,
    digging: Option<Pos>,
    dig_ticks: u32,
    misses: u32,
    step_ticks: u32,
    /// Do kiedy moze isc na innej wysokosci, bo omija przeszkode.
    hold_y: u32,
    /// Stoi w wodzie i probuje z niej wyjsc.
    water: u32,
    sideways: u32,
    pile: Option<(Pos, u64)>,
    anchor: Vec3,
    anchor_at: u64,
    stuck: u8,
    refused: u32,
    refused_at: u64,
    idle_break: (Pos, u32),
    /// Ucieczka z cudzego terenu albo od granicy: kierunek, z ktorego przyszlo, i postep.
    escape: Option<Escape>,
    barred: Option<(usize, u64)>,
    turn_at: u64,
    rotate_at: u64,
    before: Option<[u32; KINDS]>,
    /// Zapis kopalni na poczatku probuje raz.
    save_tried: bool,
    repair_at: u64,
    repair_wait: u64,
    eat_at: u64,
    sell_at: u64,
    stash_at: u64,
    sold: bool,
    trashed: u32,
    away_at: u64,
    away_wait: u64,
}

struct Escape {
    ticks: u32,
    clear: u32,
    tries: u32,
}

impl Miner {
    fn new(core: Rc<RefCell<Core>>) -> Miner {
        let (way, start_y, now, pos) = {
            let c = core.borrow();
            let look = ((c.state.me.yaw / 90.0).round() as i32).rem_euclid(4) as usize;
            let way = match c.cfg.dig.way {
                Way::Look => look,
                w => w as usize - 1,
            };
            let (way, y) = match &c.cfg.mine {
                Some(m) => (m.way.min(3), m.start_y),
                None => (way, c.feet().1),
            };
            (way, y, c.mine.clock, c.state.me.pos)
        };
        Miner {
            core,
            way,
            start_y,
            base: start_y,
            bias: 1,
            path: VecDeque::new(),
            vein: Vec::new(),
            wanted: Vec::new(),
            wanted_for: MineCfg::default(),
            scanned: (pos.floor(), 0),
            ore: None,
            blocked: HashMap::new(),
            broken: HashMap::new(),
            mined: HashMap::new(),
            ignored: HashMap::new(),
            failed: [0; 4],
            drop: None,
            drop_ticks: 0,
            wait_drop: 0,
            digging: None,
            dig_ticks: 0,
            misses: 0,
            step_ticks: 0,
            hold_y: 0,
            water: 0,
            sideways: 0,
            pile: None,
            anchor: pos,
            anchor_at: now,
            stuck: 0,
            refused: 0,
            refused_at: 0,
            idle_break: (pos.floor(), 0),
            escape: None,
            barred: None,
            turn_at: 0,
            rotate_at: 0,
            before: None,
            save_tried: false,
            repair_at: 0,
            repair_wait: 100,
            eat_at: 0,
            sell_at: 0,
            stash_at: 0,
            sold: false,
            trashed: 0,
            away_at: 0,
            away_wait: 200,
        }
    }

    fn c(&self) -> RefMut<'_, Core> {
        self.core.borrow_mut()
    }

    fn r(&self) -> Ref<'_, Core> {
        self.core.borrow()
    }

    fn cfg(&self) -> MineCfg {
        self.r().cfg.dig.clone()
    }

    fn clock(&self) -> u64 {
        self.r().mine.clock
    }

    fn feet(&self) -> Pos {
        self.r().feet()
    }

    /// Pytanie o swiat: co mozna przejsc, rozbic i na czym stanac.
    fn sense<T>(&self, ask: impl FnOnce(&Sense) -> T) -> T {
        let c = self.r();
        ask(&Sense { world: &c.state.world, avoid: c.cfg.dig.avoid, wade: self.water > 0, blocked: &self.blocked })
    }

    fn note(&self, text: impl Into<String>) {
        let mut c = self.c();
        (c.mine.note, c.mine.trouble) = (text.into(), false);
    }

    /// Nie da sie isc dalej bez czlowieka. Kopanie sie nie wylacza, tylko co chwile sprawdza, czy juz mozna.
    fn trouble(&self, text: &str) {
        let mut c = self.c();
        c.stand();
        // Ten sam klopot wraca co chwile, a w dzienniku wystarczy raz na jakis czas.
        let now = c.mine.clock;
        if c.mine.said.0 != text || now > c.mine.said.1 + 2400 {
            c.log(Kind::Mine, text);
            c.mine.said = (text.into(), now);
        }
        (c.mine.note, c.mine.trouble) = (text.into(), true);
    }

    fn log(&self, text: impl Into<String>) {
        self.c().log(Kind::Mine, text);
    }

    async fn until(&self, test: impl Fn(&Core) -> bool, ticks: u32) -> bool {
        for _ in 0..ticks {
            if test(&self.core.borrow()) {
                return true;
            }
            wait(1).await;
        }
        test(&self.core.borrow())
    }

    async fn click(&self, slot: usize, button: i64, mode: i64) {
        let before = self.r().slot_updates;
        self.c().click(slot, button, mode);
        self.until(|c| c.slot_updates > before, 20).await;
        wait(1).await;
    }

    /// Serwery odrzucaja komendy wyslane jedna po drugiej.
    async fn command(&self, text: &str) {
        self.until(|c| c.mine.clock >= c.mine.command_at, 60).await;
        let mut c = self.c();
        c.say(text);
        c.mine.command_at = c.mine.clock + 45;
    }

    // ---- petla ----

    async fn run(mut self) {
        let trip = self.r().mine.trip;
        if trip != Trip::None {
            self.travel(trip).await;
        }
        if !self.r().cfg.dig.on {
            return;
        }
        loop {
            wait(1).await;
            self.c().walk = Walk::default();
            if self.r().state.inventory.slots.is_empty() {
                self.note("Czekam na ekwipunek");
                continue;
            }
            self.count_items();
            self.forget_old();
            if !self.r().has_mine_items() {
                self.c().stand();
                let known = self.r().cfg.mine.is_some();
                if known { self.trouble("Konto nie ma kilofa, czekam na nowy") } else { self.note("Czekam: konto nie ma kilofa (lobby albo pusty ekwipunek)") }
                wait(20).await;
                continue;
            }
            if self.come_back().await || self.save_mine().await || self.full().await || self.eat().await || self.tools().await {
                self.anchor_at = self.clock();
                continue;
            }
            self.set_height();
            self.border();
            // Z wody najpierw wychodzi, a dopiero potem szuka rud.
            let free = self.escape.is_none() && self.water == 0;
            if free { self.scan() } else { self.vein.clear() }
            self.unstick();
            // To, co juz lezy, zbiera przed wyprawa do dalszej rudy.
            let far_ore = free && self.ore_far();
            if far_ore && self.collect() {
                continue;
            }
            if free && (self.mine_ore() || self.collect()) {
                continue;
            }
            self.tunnel();
        }
    }

    fn set_height(&mut self) {
        let (base, world) = {
            let c = self.r();
            let (d, name) = (&c.cfg.dig, c.state.world_name().to_owned());
            let nether = name.contains("nether");
            let y = match d.height {
                Height::Auto => best_y(&d.ores, nether).unwrap_or(self.start_y),
                Height::Own => d.y,
                Height::Start => self.start_y,
            };
            let w = &c.state.world;
            (y.clamp(w.min_y + 5, if nether { 120 } else { w.min_y + w.height - 6 }), name)
        };
        if base != self.base {
            self.base = base;
            self.path.clear();
        }
        let home = self.r().cfg.mine.as_ref().is_some_and(|m| m.home);
        let now = Mine { world, at: self.feet(), start_y: self.start_y, way: self.way, home };
        let mut c = self.c();
        c.mine.height = Some(base);
        c.remember_mine(now);
    }

    fn forget_old(&mut self) {
        let now = self.clock();
        self.blocked.retain(|_, t| *t > now);
        self.broken.retain(|_, (_, t)| *t > now);
        self.mined.retain(|_, t| *t > now);
        self.ignored.retain(|_, t| *t > now);
        self.hold_y = if self.path.is_empty() { self.hold_y.saturating_sub(1) } else { self.hold_y };
        self.water = self.water.saturating_sub(1);
    }

    fn block(&mut self, pos: Pos, ticks: u64) {
        self.blocked.insert(pos, self.clock() + ticks);
    }

    /// Przyrost rud w ekwipunku. Przy otwartej skrzynce nie wiadomo, skad sie wziely.
    fn count_items(&mut self) {
        let mut c = self.core.borrow_mut();
        if c.state.window.is_some() {
            self.before = None;
            return;
        }
        let mut now = [0u32; KINDS];
        for i in (0..36).filter_map(|i| c.state.item(i)) {
            if let Some(k) = c.cfg.dig.wants_item(items::name(i)) {
                now[k] += count(i) as u32;
            }
        }
        if let Some(before) = self.before {
            (0..KINDS).for_each(|k| c.mine.stats.items[k] += now[k].saturating_sub(before[k]));
        }
        self.before = Some(now);
    }

    /// Po smierci albo wejsciu na spawn konto nie moze zaczac kopac tam, gdzie stoi.
    async fn come_back(&mut self) -> bool {
        let base = self.r().in_base();
        if !self.r().away() && !base {
            self.away_wait = 200;
            return false;
        }
        self.c().stand();
        let command = self.cfg().home_command;
        if command.is_empty() {
            // Kopalnia zapisana na serwerze: tam wraca sam.
            if self.r().cfg.mine.as_ref().is_some_and(|m| m.home) {
                if self.clock() >= self.away_at {
                    if self.go_home().await {
                        self.arrived();
                    }
                    self.away_at = self.clock() + self.away_wait;
                    self.away_wait = (self.away_wait * 2).min(2400);
                }
                wait(10).await;
                return true;
            }
            self.trouble(if base {
                "Konto stoi przy skrzynce w bazie. Otwórz je w Minecrafcie i ustaw w kopalni"
            } else {
                "Konto jest daleko od swojej kopalni. Otwórz je w Minecrafcie i wróć tam albo wpisz komendę powrotu w Kopaniu"
            });
            wait(20).await;
            return true;
        }
        self.note("Wraca do kopalni");
        if self.clock() >= self.away_at {
            self.command(&command).await;
            self.away_at = self.clock() + self.away_wait;
            self.away_wait = (self.away_wait * 2).min(1200);
            // Komenda moze otworzyc menu z domami.
            if self.until(|c| c.state.window.as_ref().is_some_and(|w| w.filled) || !c.away(), 40).await && self.r().state.window.is_some() {
                wait(4).await;
                if let Some(slot) = self.home_slot(self.cfg().mine_home) {
                    self.c().click(slot, 0, 0);
                }
                wait(10).await;
                self.c().close_window();
            }
        }
        wait(10).await;
        true
    }

    /// Dom moze lezec dalej niz ostatnie miejsce kopania, bo tunel od tego czasu urosl.
    fn arrived(&mut self) {
        let (at, world) = (self.feet(), self.r().state.world_name().to_owned());
        self.away_wait = 200;
        let old = self.r().cfg.mine.clone();
        if let Some(m) = old {
            self.c().remember_mine(Mine { at, world, ..m });
        }
    }

    /// Na poczatku kopania zapisuje kopalnie w domu na serwerze.
    async fn save_mine(&mut self) -> bool {
        let cfg = self.cfg();
        let saved = self.r().cfg.mine.as_ref().is_some_and(|m| m.home);
        if !cfg.save_home || saved || self.save_tried || !self.r().state.me.on_ground {
            return false;
        }
        self.save_tried = true;
        self.c().stand();
        self.set_height();
        self.note(format!("Zapisuje kopalnię w domu {} (/sethome)", cfg.mine_home));
        wait(8).await;
        if self.home_menu("/sethome", cfg.mine_home).await {
            self.home_saved();
        }
        true
    }

    fn home_saved(&self) {
        let number = self.cfg().mine_home;
        let old = self.r().cfg.mine.clone();
        if let Some(m) = old {
            self.c().remember_mine(Mine { home: true, ..m });
        }
        self.log(format!("Kopalnia jest zapisana w domu {number}"));
    }

    // ---- kopanie jednego bloku ----

    /// Jeden tick pracy nad tym blokiem. `also`: bloki, ktore wolno rozbic po drodze.
    fn dig(&mut self, pos: Pos, also: &[Pos]) -> bool {
        if !self.sense(|s| s.breakable(pos)) {
            self.c().dig_stop();
            self.block(pos, 80);
            return false;
        }
        if self.digging != Some(pos) {
            (self.digging, self.dig_ticks, self.misses) = (Some(pos), 0, 0);
        }
        self.dig_ticks += 1;
        let state = self.r().state.world.state(pos).unwrap_or(0);
        let ore = self.r().cfg.dig.wants_block(GAME.blocks.name(state)).is_some();
        let tool = self.r().best_tool(state, ore);
        if self.r().state.held != tool {
            let mut c = self.c();
            c.dig_stop();
            c.select(tool);
        }
        let speed = self.r().dig_speed(state);
        let expected = if speed > 1e-4 { (1.0 / speed).ceil() as u32 } else { 60 };
        if self.dig_ticks > (expected * 2 + 25).clamp(45, 360) {
            self.c().dig_stop();
            self.block(pos, 160);
            self.lose(pos);
            self.path.clear();
            self.protected();
            return false;
        }
        let hit = self.r().target().filter(|h| h.pos == pos || also.contains(&h.pos) || self.vein.contains(&h.pos));
        if let Some(hit) = hit.filter(|h| self.sense(|s| s.breakable(h.pos))) {
            self.misses = 0;
            if self.c().dig(&hit) {
                self.on_broken(hit.pos, hit.state);
            }
            return true;
        }
        // Patrzy na blok od razu, a uderza w nastepnym ticku, gdy serwer zna juz ten kierunek.
        let aim = self.r().aim_at(pos);
        match aim {
            Some((yaw, pitch)) => self.c().look(yaw, pitch),
            None => {
                self.misses += 1;
                if self.misses >= 9 {
                    self.c().dig_stop();
                    self.block(pos, if ore { 140 } else { 40 });
                    self.lose(pos);
                    self.path.clear();
                }
            }
        }
        true
    }

    fn lose(&mut self, pos: Pos) {
        self.vein.retain(|p| *p != pos);
        self.ore = self.ore.filter(|o| *o != pos);
        self.digging = None;
    }

    fn on_broken(&mut self, pos: Pos, state: u32) {
        let now = self.clock();
        let up = |n: i32| self.r().state.world.state(plus(pos, (0, n, 0))).is_some_and(|s| falling(GAME.blocks.name(s)));
        let pile = falling(GAME.blocks.name(state)) || up(1) || up(2);
        self.digging = None;
        let kind = self.r().cfg.dig.wants_block(GAME.blocks.name(state));
        if pile {
            self.pile = Some(((pos.0, self.feet().1, pos.2), now + 10));
        } else {
            let times = self.broken.get(&pos).map_or(1, |(n, _)| n + 1);
            self.broken.insert(pos, (times, now + 90));
            if times >= 4 {
                self.block(pos, 180);
                self.lose(pos);
                self.protected();
                return;
            }
            if times > 1 {
                return;
            }
        }
        self.idle_break.1 = 0;
        self.anchor_at = now;
        self.stuck = 0;
        self.scanned.1 = 0;
        self.blocked.retain(|p, _| gap(*p, pos) > 3.5);
        if kind.is_some() {
            self.lose(pos);
            self.mined.insert(pos, now + 200);
            self.wait_drop = 8;
            self.c().mine.stats.blocks += 1;
        }
    }

    // ---- rudy ----

    fn scan(&mut self) {
        let core = self.core.clone();
        let c = core.borrow();
        let (d, now, feet) = (&c.cfg.dig, c.mine.clock, c.feet());
        if self.wanted.is_empty() || (&self.wanted_for.ores, &self.wanted_for.blocks) != (&d.ores, &d.blocks) {
            self.wanted = GAME.blocks.names.iter().map(|n| d.wants_block(n).is_some()).collect();
            self.wanted_for = d.clone();
        } else if self.scanned.0 == feet && now < self.scanned.1 {
            return;
        }
        self.scanned = (feet, now + 5);
        let s = Sense { world: &c.state.world, avoid: c.cfg.dig.avoid, wade: self.water > 0, blocked: &self.blocked };
        let wanted = &self.wanted;
        let wants = |p: Pos| s.world.state(p).is_some_and(|st| st != 0 && GAME.blocks.block.get(st as usize).is_some_and(|b| wanted[*b as usize])) && !s.blocked.contains_key(&p) && s.breakable(p);
        self.vein.retain(|p| wants(*p));
        let r = d.reach as i32;
        let mut queue: Vec<Pos> = Vec::new();
        for y in -r..=r {
            for x in -r..=r {
                for z in -r..=r {
                    let p = plus(feet, (x, y, z));
                    if !self.vein.contains(&p) && wants(p) {
                        self.vein.push(p);
                        queue.push(p);
                    }
                }
            }
        }
        // Zyla siega dalej niz zasieg szukania.
        while let Some(p) = queue.pop().filter(|_| self.vein.len() < 96) {
            for (x, y, z) in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z)))) {
                let next = plus(p, (x, y, z));
                if !self.vein.contains(&next) && wants(next) {
                    self.vein.push(next);
                    queue.push(next);
                }
            }
        }
    }

    fn pick_ore(&self) -> Option<Pos> {
        let c = self.r();
        let (eye, yaw) = (c.eye(), c.state.me.yaw);
        let score = |p: &Pos| {
            let d = far(eye, mid(*p));
            let turn = (angles(eye, mid(*p)).0 - yaw + 180.0).rem_euclid(360.0) - 180.0;
            let seen = d <= REACH && c.aim_at(*p).is_some();
            let name = c.state.world.state(*p).map_or("", |s| GAME.blocks.name(s));
            d - if seen { 8.0 } else { 0.0 } + turn.abs() * 0.018 - if has(name, &["debris", "diamond", "emerald"]) { 0.9 } else { 0.0 }
        };
        self.vein.iter().map(|p| (*p, score(p))).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(p, _)| p)
    }

    fn choose_ore(&mut self) {
        if self.ore.is_none_or(|o| !self.vein.contains(&o)) {
            self.ore = self.pick_ore();
            if self.ore.is_some() {
                self.path.clear();
            }
        }
    }

    fn ore_far(&mut self) -> bool {
        self.choose_ore();
        self.ore.is_some_and(|o| far(self.r().eye(), mid(o)) > REACH)
    }

    fn mine_ore(&mut self) -> bool {
        self.choose_ore();
        let Some(ore) = self.ore else { return false };
        let feet = self.feet();
        let name = self.r().state.world.state(ore).map_or("", |s| GAME.blocks.name(s));
        let label = crate::ore::Ore::of_block(name).map_or("Blok", |o| o.name());
        self.note(format!("Kopie rudę: {label} ({})", self.vein.len()));
        let (pos, eye) = (self.r().state.me.pos, self.r().eye());
        // Pod nogami nie kopie: pod spodem moze byc przepasc albo lawa.
        let below = ore == plus(feet, (0, -1, 0));
        let close = flat(pos, mid(ore)) <= 1.95 && (feet.1 - 1..=feet.1 + 2).contains(&ore.1);
        if !close && !below {
            if !self.path_ok() {
                self.path = self.sense(|s| s.to_ore(feet, ore, self.base, true)).unwrap_or_default();
                self.step_ticks = 0;
            }
            if !self.path.is_empty() {
                self.follow();
                return true;
            }
        }
        if !below && far(eye, mid(ore)) <= REACH {
            let target = if self.r().aim_at(ore).is_some() { Some(ore) } else { self.blocker(ore) };
            if let Some(t) = target.filter(|t| *t != plus(feet, (0, -1, 0))) {
                self.path.clear();
                self.dig(t, &[]);
                return true;
            }
        }
        if !self.path_ok() {
            match self.sense(|s| s.to_ore(feet, ore, self.base, false)).filter(|p| !p.is_empty()) {
                Some(p) => (self.path, self.step_ticks) = (p, 0),
                None => {
                    self.block(ore, 120);
                    self.lose(ore);
                    self.path.clear();
                    return !self.vein.is_empty();
                }
            }
        }
        self.follow();
        true
    }

    /// Pierwszy blok na drodze wzroku do tamtego.
    fn blocker(&self, pos: Pos) -> Option<Pos> {
        let c = self.r();
        let (yaw, pitch) = angles(c.eye(), mid(pos));
        let hit = c.target_at(yaw, pitch)?.pos;
        drop(c);
        self.sense(|s| s.breakable(hit)).then_some(hit)
    }

    // ---- zbieranie ----

    fn worth(&self, c: &Core, at: Vec3, item: &Val) -> bool {
        let name = items::name(item);
        if c.cfg.dig.wants_item(name).is_some() {
            return true;
        }
        // Z wlasnego bloku moze wypasc cos o innej nazwie.
        let custom = !c.cfg.dig.blocks.is_empty() || crate::ore::Ore::of_item(name).is_none();
        custom && !is_junk(name) && self.mined.keys().any(|m| far(mid(*m), at) <= 2.5)
    }

    fn room_for(c: &Core, item: &Val) -> bool {
        c.empty() > 0 || c.find(|i| i.get("itemId") == item.get("itemId") && count(i) < items::stack(i), 0..36).is_some()
    }

    fn collect(&mut self) -> bool {
        if !self.r().cfg.dig.collect {
            return false;
        }
        let (me, feet) = (self.r().state.me.pos, self.feet());
        let mut all: Vec<(i64, Vec3, String)> = {
            let c = self.r();
            let s = Sense { world: &c.state.world, avoid: c.cfg.dig.avoid, wade: false, blocked: &self.blocked };
            c.state
                .drops()
                .filter(|(id, at, item)| {
                    let near = flat(*at, me) <= 10.0 && (at.y - me.y).abs() <= 6.0;
                    near && !self.ignored.contains_key(id) && self.worth(&c, *at, item) && Self::room_for(&c, item) && !s.dangerous(at.floor()) && !s.wet(plus(at.floor(), (0, -1, 0)))
                })
                .map(|(id, at, item)| (id, at, items::title(item)))
                .collect()
        };
        // Zaczetego trzyma sie do konca, potem najblizszy.
        all.sort_by(|a, b| (self.drop != Some(a.0)).cmp(&(self.drop != Some(b.0))).then(far(a.1, me).total_cmp(&far(b.1, me))));
        if all.is_empty() {
            self.drop = None;
            // Przedmiot pojawia sie dopiero po odpowiedzi serwera.
            if self.wait_drop > 0 {
                self.wait_drop -= 1;
                self.c().dig_stop();
                self.note("Czeka, aż ruda wypadnie");
                return true;
            }
            return false;
        }
        self.wait_drop = 0;
        for (id, at, name) in all.into_iter().take(4) {
            if self.drop != Some(id) {
                (self.drop, self.drop_ticks) = (Some(id), 0);
                self.path.clear();
            }
            self.drop_ticks += 1;
            if self.drop_ticks > 180 {
                self.give_up(id, 220);
                continue;
            }
            self.note(format!("Zbiera: {name}"));
            let cell = at.floor();
            let level = (-0.6..=1.45).contains(&(at.y - me.y));
            let side = (cell.0, feet.1, cell.2);
            let beside = (cell.0 - feet.0).abs() + (cell.2 - feet.2).abs() <= 1;
            let clear = side == feet || beside && self.sense(|s| s.open(side) && s.stand(side));
            if level && clear && self.drop_ticks < 40 {
                self.c().dig_stop();
                self.path.clear();
                if flat(at, me) > 0.3 {
                    self.walk_to(at.x, at.z);
                }
                return true;
            }
            if !self.path_ok() {
                self.path = self.sense(|s| s.to_drop(feet, at, self.base)).unwrap_or_default();
                self.step_ticks = 0;
            }
            if self.path.is_empty() {
                if self.drop_ticks < 6 {
                    self.c().dig_stop();
                    return true;
                }
                self.give_up(id, 120);
                continue;
            }
            self.follow();
            return true;
        }
        false
    }

    fn give_up(&mut self, id: i64, ticks: u64) {
        self.ignored.insert(id, self.clock() + ticks);
        self.drop = None;
        self.path.clear();
    }

    // ---- chodzenie ----

    fn walk_to(&self, x: f64, z: f64) {
        let mut c = self.c();
        let (p, v) = (c.state.me.pos, c.state.me.vel);
        let yaw = angles(p, Vec3::new(x, p.y, z)).0;
        let pitch = c.state.me.pitch.clamp(-20.0, 40.0);
        c.look(yaw, pitch);
        // Rozped niesie postac jeszcze kawalek po puszczeniu klawisza.
        c.walk.forward = (x - p.x).hypot(z - p.z) > v.x.hypot(v.z) * 1.2 + 0.04;
    }

    fn path_ok(&self) -> bool {
        let (feet, air) = (self.feet(), !self.r().state.me.on_ground);
        let Some(first) = self.path.front() else { return false };
        if air || feet == *first {
            return true;
        }
        let drop = self.on_edge(feet, *first);
        self.sense(|s| {
            let mut at = if drop { *first } else { feet };
            self.path.iter().skip(drop as usize).all(|p| s.step(std::mem::replace(&mut at, *p), *p))
        })
    }

    /// Postac jest juz nad nizszym polem, ale stoi jeszcze na krawedzi poprzedniego.
    fn on_edge(&self, feet: Pos, next: Pos) -> bool {
        (feet.0, feet.2) == (next.0, next.2) && (1..=3).contains(&(feet.1 - next.1)) && self.sense(|s| (next.1..feet.1).all(|y| s.passable((next.0, y, next.2))))
    }

    /// Idzie do nastepnego pola sciezki i usuwa to, co przeszkadza.
    fn follow(&mut self) {
        let feet = self.feet();
        let (me, ground) = (self.r().state.me.pos, self.r().state.me.on_ground);
        if self.free_self(feet) {
            return;
        }
        while let Some(next) = self.path.front().copied() {
            let straight = self.path.get(1).is_none_or(|n| (n.0 - next.0, n.2 - next.2) == (next.0 - feet.0, next.2 - feet.2));
            if feet != next || !ground || flat(me, mid(next)) > if straight { 0.3 } else { 0.15 } {
                break;
            }
            self.path.pop_front();
            self.step_ticks = 0;
        }
        let Some(next) = self.path.front().copied() else { return };
        self.step_ticks += 1;
        let to = mid(next);
        if feet == next || !ground || self.on_edge(feet, next) {
            self.c().dig_stop();
            if self.step_ticks > 60 {
                self.path.clear();
            }
            return self.walk_to(to.x, to.z);
        }
        if !self.sense(|s| s.step(feet, next)) {
            return self.path.clear();
        }
        if let Some(b) = self.sense(|s| s.in_the_way(feet, next)) {
            self.step_ticks = 0;
            let seen = self.r().aim_at(b).is_some();
            let target = if seen { Some(b) } else { self.blocker(b) };
            match target {
                Some(t) if seen || t != plus(feet, (0, -1, 0)) => drop(self.dig(t, &[])),
                _ => {
                    let here = mid(feet);
                    self.walk_to(here.x, here.z);
                    self.dig(b, &[]);
                }
            }
            return;
        }
        if self.step_ticks > 40 {
            self.block(next, 60);
            return self.path.clear();
        }
        self.c().dig_stop();
        // W waskim tunelu postac zahacza barkiem o rog, dopoki nie stoi na srodku.
        let here = mid(feet);
        let off = if next.0 != feet.0 { (me.z - here.z).abs() } else { (me.x - here.x).abs() };
        if off > 0.18 && self.step_ticks < 15 {
            return self.walk_to(here.x, here.z);
        }
        self.walk_to(to.x, to.z);
        let swim = self.sense(|s| s.wet(feet)) && self.r().at_wall();
        self.c().walk.jump = next.1 > feet.1 || swim;
    }

    /// Piasek potrafi spasc na glowe.
    fn free_self(&mut self, feet: Pos) -> bool {
        for p in [plus(feet, (0, 1, 0)), feet] {
            if self.sense(|s| !s.free(p) && s.breakable(p) && (p != feet || s.floor(plus(feet, (0, -1, 0))))) {
                self.dig(p, &[]);
                return true;
            }
        }
        false
    }

    // ---- tunel ----

    fn tunnel(&mut self) {
        let feet = self.feet();
        if !self.path.is_empty() && !self.path_ok() {
            self.path.clear();
            self.c().dig_stop();
        }
        if !self.r().state.me.on_ground && self.path.is_empty() {
            return self.c().dig_stop();
        }
        if self.path.is_empty() && (feet.1 == self.base || self.hold_y > 0) && self.sense(|s| s.step(feet, to_side(feet, self.way, 1))) {
            self.sideways = 0;
            return self.straight(feet);
        }
        if self.path.is_empty() && feet.1 != self.base && self.hold_y == 0 {
            self.stairs(feet);
        }
        if self.path.is_empty() {
            match self.sense(|s| s.detour(feet, self.way, self.base, self.bias, self.sideways == 0, false)) {
                Some(d) => self.take_detour(feet, d),
                None => return self.rotate(false),
            }
            self.note(format!("Omija zagrożenie, {}", self.side_name()));
        }
        self.follow();
    }

    fn take_detour(&mut self, feet: Pos, path: VecDeque<Pos>) {
        let Some(goal) = path.back().copied() else { return };
        let d = SIDES[self.way];
        let forward = (goal.0 - feet.0) * d.0 + (goal.2 - feet.2) * d.2;
        let r = SIDES[(self.way + 1) % 4];
        let side = (goal.0 - feet.0) * r.0 + (goal.2 - feet.2) * r.2;
        self.sideways = if forward > 0 { 0 } else { self.sideways + 1 };
        if side != 0 {
            self.bias = side.signum();
        }
        if goal.1 != self.base {
            self.hold_y = self.hold_y.max(32);
        }
        (self.path, self.step_ticks) = (path, 0);
    }

    /// Schodki na docelowa wysokosc.
    fn stairs(&mut self, feet: Pos) {
        let dy = (self.base - feet.1).signum();
        let mut at = feet;
        let mut out = VecDeque::new();
        self.sense(|s| {
            while out.len() < 3 && at.1 != self.base {
                let next = plus(to_side(at, self.way, 1), (0, dy, 0));
                if !s.step(at, next) {
                    break;
                }
                out.push_back(next);
                at = next;
            }
            // Na wprost sie nie da: jeden stopien w bok.
            if out.is_empty() {
                let turns = [1, 3, 2].map(|t| plus(to_side(feet, (self.way + t) % 4, 1), (0, dy, 0)));
                out.extend(turns.into_iter().find(|p| s.step(feet, *p)));
            }
        });
        if out.is_empty() {
            let (way, base, bias) = (self.way, self.base, self.bias);
            out = self.sense(|s| s.detour(feet, way, base, bias, true, true)).unwrap_or_default();
        }
        if !out.is_empty() {
            (self.path, self.step_ticks) = (out, 0);
            self.note(format!("Schodki na Y {} (teraz {})", self.base, feet.1));
        }
    }

    fn straight(&mut self, feet: Pos) {
        self.note(format!("Kopie tunel, {}, Y {}", self.side_name(), feet.1));
        if self.free_self(feet) {
            return;
        }
        let up = |p: Pos| plus(p, (0, 1, 0));
        let ahead = to_side(feet, self.way, 1);
        let (cols, clear, clear2) = self.sense(|s| {
            let mut cols = vec![ahead];
            while cols.len() < 3 {
                let last = cols[cols.len() - 1];
                let next = to_side(last, self.way, 1);
                if !s.step(last, next) {
                    break;
                }
                cols.push(next);
            }
            (cols.clone(), s.open(ahead), cols.len() > 1 && s.open(cols[1]))
        });
        let me = self.r().state.me.pos;
        let front = mid(ahead);
        // Sypiacy sie piasek: stoi i wybiera go, az przestanie spadac.
        let loose = self.r().state.falling_at(ahead) || (0..4).any(|i| self.r().state.world.state(plus(ahead, (0, i, 0))).is_some_and(|s| falling(GAME.blocks.name(s))));
        if loose || self.pile.is_some_and(|(p, t)| p == ahead && t >= self.clock()) {
            let target = self.sense(|s| [ahead, up(ahead)].into_iter().find(|p| !s.free(*p)));
            match target {
                Some(t) => drop(self.dig(t, &[ahead, up(ahead)])),
                None => self.c().dig_stop(),
            }
            return;
        }
        let eye = self.r().eye();
        let next = |m: &Miner| m.sense(|s| cols.iter().flat_map(|c| [up(*c), *c]).find(|p| !s.free(*p) && far(eye, mid(*p)) <= REACH));
        let tunnel: Vec<Pos> = cols.iter().flat_map(|c| [up(*c), *c]).collect();
        let target = next(self);
        if let Some(t) = target {
            self.dig(t, &tunnel);
            // Blok pekl: od razu patrzy na nastepny, zeby uderzyc go w kolejnym ticku.
            if self.digging.is_none()
                && let Some(aim) = next(self).and_then(|n| self.r().aim_at(n))
            {
                self.c().look(aim.0, aim.1);
            }
        } else {
            self.c().dig_stop();
            let last = mid(to_side(feet, self.way, 3));
            let yaw = angles(me, last).0;
            self.c().look(yaw, 20.0);
        }
        let mut c = self.c();
        let turned = (c.state.me.yaw - YAW[self.way] + 180.0).rem_euclid(360.0) - 180.0;
        if turned.abs() > 35.0 {
            return;
        }
        // Przed sciana staje tak blisko, jak sie da, a na wolne pole wchodzi.
        let d = SIDES[self.way];
        let left = (front.x - me.x) * d.0 as f64 + (front.z - me.z) * d.2 as f64;
        c.walk.forward = clear || left > 0.9;
        c.walk.sprint = clear && clear2 && c.cfg.dig.sprint && c.state.food > 6 && !c.at_wall();
    }

    fn side_name(&self) -> &'static str {
        ["południe", "zachód", "północ", "wschód"][self.way]
    }

    /// Szuka kierunku, w ktorym da sie isc najdalej.
    fn rotate(&mut self, desperate: bool) {
        let now = self.clock();
        self.c().dig_stop();
        if !desperate && now < self.rotate_at {
            return;
        }
        self.failed[self.way] = now + 80;
        self.sideways = 0;
        let feet = self.feet();
        let dy = (self.base - feet.1).signum();
        let turns = if self.bias >= 0 { [1, 3, 2, 0] } else { [3, 1, 2, 0] };
        let barred = self.barred.map(|(w, _)| w);
        let mut best: Option<(i32, usize, Pos)> = None;
        for t in turns {
            let w = (self.way + t) % 4;
            if Some(w) == barred && !desperate {
                continue;
            }
            let (mut open, mut at, mut first) = (0, feet, None);
            self.sense(|s| {
                for _ in 0..5 {
                    let flat = to_side(at, w, 1);
                    let options = [(plus(flat, (0, dy, 0)), 3), (flat, 2), (plus(flat, (0, 1, 0)), 1), (plus(flat, (0, -1, 0)), 1)];
                    let Some((p, points)) = options.into_iter().find(|(p, _)| s.step(at, *p)) else { break };
                    (open, at) = (open + points, p);
                    first.get_or_insert(p);
                }
            });
            let score = open * 10 - if self.failed[w] > now { 80 } else { 0 } - if t == 0 { 40 } else { 0 };
            if let Some(f) = first.filter(|_| best.is_none_or(|b| score > b.0)) {
                best = Some((score, w, f));
            }
        }
        self.rotate_at = now + 5;
        self.path.clear();
        let Some((_, w, first)) = best else {
            // Zamkniete ze wszystkich stron: moze chodzi tylko o wode, przez ktora da sie przejsc.
            self.blocked.clear();
            if self.water == 0 {
                self.water = 300;
            }
            self.rotate_at = now + 20;
            return self.trouble("Nie ma bezpiecznej drogi. Próbuję dalej");
        };
        if w != self.way {
            self.log(format!("Brak przejścia, skręca: {}", ["południe", "zachód", "północ", "wschód"][w]));
        }
        self.way = w;
        self.path.push_back(first);
        self.step_ticks = 0;
        if first.1 != self.base {
            self.hold_y = self.hold_y.max(35);
        }
    }

    /// Konto od dluzszej chwili stoi w tym samym miejscu.
    fn unstick(&mut self) {
        let (now, me) = (self.clock(), self.r().state.me.pos);
        if flat(me, self.anchor) > 2.0 || (me.y - self.anchor.y).abs() >= 1.5 {
            (self.anchor, self.anchor_at, self.stuck) = (me, now, 0);
            return;
        }
        // Obsydian albo netheryt kopie sie dlugo i to nic zlego.
        if self.r().dig.is_some() {
            self.anchor_at = self.anchor_at.max(now.saturating_sub(20));
            return;
        }
        match now - self.anchor_at {
            40.. if self.stuck == 0 => {
                self.stuck = 1;
                self.path.clear();
            }
            80.. if self.stuck == 1 => {
                self.stuck = 2;
                if let Some(o) = self.ore {
                    self.block(o, 160);
                    self.lose(o);
                }
                if let Some(d) = self.drop {
                    self.give_up(d, 160);
                }
                self.path.clear();
                self.rotate(false);
            }
            130.. => {
                (self.stuck, self.anchor_at) = (0, now);
                self.blocked.clear();
                self.failed = [0; 4];
                self.rotate(true);
            }
            _ => {}
        }
    }

    // ---- cudzy teren i granice ----

    fn protected(&mut self) {
        let now = self.clock();
        self.refused = if now - self.refused_at > 120 { 1 } else { self.refused + 1 };
        self.refused_at = now;
        if self.refused >= 2 || self.bars().is_some() {
            self.turn_back("Tu nie wolno niszczyć bloków");
        }
    }

    /// Pasek na gorze ekranu mowi, ze to granica albo czyjs teren.
    fn bars(&self) -> Option<&'static str> {
        let c = self.r();
        let any = |words: &[&str]| c.state.boss_titles().any(|t| has(&normalize(t), words));
        if any(&["sektor", "granic", "border", "nie mozesz niszczyc", "ochrona stref"]) {
            Some("Granica sektora")
        } else if any(&["teren panstw", "teren klan", "terytorium", "cuboid", "dzialk"]) {
            Some("Cudzy teren")
        } else {
            None
        }
    }

    fn turn_back(&mut self, why: &str) {
        let now = self.clock();
        if self.escape.is_some() || now < self.turn_at {
            return;
        }
        self.barred = Some((self.way, now + 1200));
        self.way = (self.way + 2) % 4;
        self.escape = Some(Escape { ticks: 0, clear: 0, tries: 0 });
        self.turn_at = now + 60;
        (self.refused, self.sideways, self.hold_y, self.wait_drop) = (0, 0, 0, 0);
        self.path.clear();
        self.vein.clear();
        (self.ore, self.drop) = (None, None);
        self.c().dig_stop();
        self.log(format!("{why}. Zawraca: {}", self.side_name()));
    }

    fn border(&mut self) {
        let now = self.clock();
        let feet = self.feet();
        self.barred = self.barred.filter(|(_, t)| *t > now);
        let world = {
            let p = mid(to_side(feet, self.way, 12));
            !self.r().state.inside_border(p.x, p.z)
        };
        let bar = self.bars();
        // 10 sekund pracy bez rozbitego bloku i bez ruchu.
        if gap(feet, self.idle_break.0) >= 3.0 {
            self.idle_break = (feet, 0);
        } else if self.r().dig.is_none() {
            self.idle_break.1 += 1;
        }
        let idle = self.idle_break.1 >= 200;
        if idle {
            self.idle_break = (feet, 0);
        }
        let Some(e) = &mut self.escape else {
            // Na cudzym terenie zawraca dopiero, gdy naprawde nie da sie kopac.
            let why = bar.filter(|b| *b != "Cudzy teren").or(world.then_some("Granica świata"));
            if let Some(why) = why.or(if idle { bar } else { None }) {
                self.turn_back(why);
            }
            return;
        };
        e.ticks += 1;
        e.clear = if bar.is_some() || world { 0 } else { e.clear + 1 };
        if e.clear >= 50 {
            self.escape = None;
            self.turn_at = now + 40;
            self.bias = -self.bias;
            let turn = if self.bias >= 0 { 1 } else { 3 };
            let mut way = (self.way + turn) % 4;
            if self.barred.is_some_and(|(w, _)| w == way) {
                way = (way + 2) % 4;
            }
            self.way = way;
            self.path.clear();
            self.log(format!("Kopie dalej poza tym terenem: {}", self.side_name()));
        } else if idle || e.clear == 0 && e.ticks >= 110 {
            e.ticks = 0;
            e.tries += 1;
            let turn = [3, 1, 2][e.tries as usize % 3];
            self.way = (self.way + turn) % 4;
            self.path.clear();
            self.c().dig_stop();
        }
    }

    // ---- jedzenie i narzedzia ----

    async fn eat(&mut self) -> bool {
        let cfg = self.cfg();
        let food = self.r().state.food;
        if !cfg.eat || food > cfg.hunger || self.clock() < self.eat_at {
            return false;
        }
        let good = |i: &Val| if items::nutrition(i) > 0 { items::nutrition(i) + if BAD_FOOD.contains(&items::name(i)) { 0 } else { 100 } } else { 0 };
        let choice = {
            let c = self.r();
            let off = c.state.inventory.get(45).map_or(0, good) > 100;
            let slot = (0..9).filter_map(|s| c.state.item(s).map(|i| (good(i), s))).filter(|(g, _)| *g > 0).max().map(|(_, s)| s);
            if off { Some(None) } else { slot.map(Some) }
        };
        let Some(slot) = choice else {
            self.log("Konto jest głodne, a w pasku nie ma jedzenia");
            self.eat_at = self.clock() + 6000;
            return false;
        };
        self.c().stand();
        let back = self.r().state.held;
        if let Some(s) = slot {
            self.c().select(s);
        }
        wait(1).await;
        for _ in 0..8 {
            let before = self.r().state.food;
            self.note(format!("Je ({before}/20)"));
            self.c().use_item(slot.is_none() as i64);
            if !self.until(|c| c.state.food > before, 45).await {
                // Serwer nie pozwala tu jesc: kopanie ma isc dalej, a nie probowac bez konca.
                self.eat_at = self.clock() + 600;
                break;
            }
            let more = match slot {
                Some(s) => self.r().state.item(s).is_some_and(|i| good(i) > 0),
                None => self.r().state.inventory.get(45).is_some_and(|i| good(i) > 0),
            };
            if self.r().state.food >= 20 || !more {
                break;
            }
            wait(2).await;
        }
        self.c().release();
        self.c().select(back);
        wait(2).await;
        true
    }

    /// Kilof w pasku i jego naprawa.
    async fn tools(&mut self) -> bool {
        let cfg = self.cfg();
        let healthy = |i: &Val| is_pickaxe(i) && items::wear(i).is_none_or(|w| w.left > 3);
        let (bar, pack) = (self.r().find(healthy, 0..9), self.r().find(healthy, 9..36));
        if let (None, Some(from)) = (bar, pack) {
            self.c().stand();
            self.note("Bierze kilof z plecaka");
            // Miejsce zepsutego kilofa, potem puste pole.
            let to = self.r().find(is_pickaxe, 0..9).or_else(|| (0..9).find(|i| self.r().state.item(*i).is_none())).unwrap_or(0);
            self.click(from, to as i64, 2).await;
            return true;
        }
        let low = |i: &Val| items::tool(items::name(i)).is_some_and(|t| t.kind <= 2) && items::wear(i).is_some_and(|w| w.used > 0 && w.left <= cfg.repair_left.min((w.max / 2).max(5)));
        let held = self.r().state.held;
        let worn = self.r().find(low, held..held + 1).or_else(|| self.r().find(|i| is_pickaxe(i) && low(i), 0..9));
        let Some(slot) = worn.filter(|_| cfg.repair) else {
            self.repair_wait = 100;
            if bar.is_none() {
                self.trouble("Kilof jest prawie zepsuty albo go brak. Czekam na nowy");
                wait(20).await;
                return true;
            }
            return false;
        };
        if self.clock() < self.repair_at {
            if bar.is_none() {
                self.trouble("Kilof jest prawie zepsuty, czekam na naprawę");
                wait(5).await;
                return true;
            }
            return false;
        }
        self.c().stand();
        self.c().select(slot);
        self.note("Naprawia kilof");
        wait(2).await;
        let left = |c: &Core| c.state.item(slot).and_then(items::wear).map_or(i64::MAX, |w| w.left);
        let before = left(&self.r());
        self.command(&cfg.repair_command).await;
        let done = self.until(|c| left(c) > before, 30).await;
        self.repair_at = self.clock() + self.repair_wait;
        // Serwer moze miec limit na te komende. Pelna szybkosc wraca po udanej naprawie.
        self.repair_wait = if done { 100 } else { (self.repair_wait * 2).min(if before <= 25 { 300 } else { 1200 }) };
        true
    }

    // ---- pelny ekwipunek ----

    /// To, co trafia do /sell: smieci i rudy, ktorych nie zaznaczono.
    fn sellable(cfg: &MineCfg, i: &Val) -> bool {
        let n = items::name(i);
        cfg.wants_item(n).is_none() && (crate::ore::Ore::of_item(n).is_some() || is_junk(n))
    }

    fn trash(cfg: &MineCfg, i: &Val) -> bool {
        let n = items::name(i);
        cfg.wants_item(n).is_none() && is_junk(n) && items::nutrition(i) == 0 && items::component(i, "enchantments").is_none()
    }

    async fn full(&mut self) -> bool {
        let empty = self.r().empty();
        if empty > 1 {
            (self.sold, self.trashed) = (false, 0);
            return false;
        }
        let cfg = self.cfg();
        let now = self.clock();
        let (sell, trash) = (self.r().sum(|i| Self::sellable(&cfg, i)) > 0, self.r().sum(|i| Self::trash(&cfg, i)) > 0);
        let ores = self.r().sum(|i| cfg.wants_item(items::name(i)).is_some());
        let sold = !cfg.sell || !sell || self.sold;
        let done = sold && (!cfg.sell || !trash || self.trashed >= 2);
        if !done {
            if now < self.sell_at {
                return empty == 0 && {
                    self.c().stand();
                    self.note("Czeka, żeby sprzedać śmieci");
                    true
                };
            }
            self.c().stand();
            if sold {
                self.trashed += 1;
                self.throw_away(&cfg).await;
            } else {
                self.sold = true;
                self.sell(&cfg).await;
            }
            return true;
        }
        let busy = empty > 0 && (!self.vein.is_empty() || self.drop.is_some());
        if cfg.stash && ores >= cfg.stash_stacks && now >= self.stash_at && !busy {
            self.c().mine.trip = Trip::Start;
            self.travel(Trip::Start).await;
            return true;
        }
        if empty == 0 && cfg.leave_full {
            self.c().lost("Kopanie zatrzymane: pełny ekwipunek, nie ma miejsca na rudy", true);
            wait(1).await;
            return true;
        }
        false
    }

    /// Czeka na okno, ktore ma przynajmniej tyle pol nad ekwipunkiem.
    async fn window(&self, size: usize, ticks: u32) -> bool {
        let open = self.until(|c| c.state.window.as_ref().is_some_and(|w| w.filled && w.size >= size), ticks).await;
        wait(3).await;
        open && self.r().state.window.is_some()
    }

    /// Przenosi z shiftem wszystko, co pasuje, dopoki u gory jest miejsce. `last`: tyle pol na dole okna to przyciski.
    async fn move_up(&self, last: usize, test: impl Fn(&Val) -> bool) -> u32 {
        let mut moved = 0;
        let mut tried: Vec<usize> = Vec::new();
        for _ in 0..36 {
            let slot = {
                let c = self.r();
                let Some(w) = c.state.window.as_ref().filter(|w| w.filled) else { break };
                let top = w.bag.slots.len().saturating_sub(36);
                let fits = |i: &Val| (0..top.saturating_sub(last)).any(|s| w.bag.get(s).is_none_or(|o| o.get("itemId") == i.get("itemId") && count(o) < items::stack(o)));
                (top..w.bag.slots.len()).find(|s| !tried.contains(s) && w.bag.get(*s).is_some_and(|i| test(i) && fits(i)))
            };
            let Some(slot) = slot else { break };
            tried.push(slot);
            self.click(slot, 0, 1).await;
            if self.r().state.window.as_ref().is_some_and(|w| w.bag.get(slot).is_none()) {
                moved += 1;
            }
        }
        moved
    }

    async fn sell(&mut self, cfg: &MineCfg) {
        self.note("Sprzedaje śmieci");
        self.command("/sell").await;
        if self.window(9, 45).await {
            let moved = self.move_up(9, |i| Self::sellable(cfg, i)).await;
            if moved > 0 {
                wait(4).await;
                if let Some(slot) = self.confirm_slot() {
                    self.click(slot, 0, 0).await;
                }
                wait(8).await;
                self.log(format!("Sprzedaje śmieci, stosy: {moved}"));
            }
            self.c().close_window();
        } else {
            self.c().close_window();
            self.log("Komenda /sell nie otworzyła okna sprzedaży");
        }
        self.sell_at = self.clock() + 20;
        self.before = None;
        wait(6).await;
    }

    async fn throw_away(&mut self, cfg: &MineCfg) {
        self.note("Wyrzuca śmieci");
        self.command("/kosz").await;
        if self.window(9, 45).await {
            self.move_up(0, |i| Self::trash(cfg, i)).await;
            wait(4).await;
        }
        self.c().close_window();
        self.sell_at = self.clock() + 20;
        self.before = None;
        wait(6).await;
    }

    /// Przycisk na srodku dolnego rzedu, a gdy tam pusto, pierwszy prawdziwy przedmiot w tym rzedzie.
    fn confirm_slot(&self) -> Option<usize> {
        let c = self.r();
        let w = c.state.window.as_ref()?;
        let top = w.bag.slots.len().checked_sub(36)?;
        let middle = top.checked_sub(5)?;
        let real = |s: &usize| w.bag.get(*s).is_some_and(|i| !items::name(i).ends_with("glass_pane"));
        if w.bag.get(middle).is_some() { Some(middle) } else { (top.saturating_sub(9)..top).find(real).or(Some(middle)) }
    }

    /// Dom o tym numerze w otwartym menu. Gdy nie wiadomo ktory, nie klika zadnego: /sethome nadpisalby zly dom.
    fn home_slot(&self, number: u8) -> Option<usize> {
        let c = self.r();
        let w = c.state.window.as_ref().filter(|w| w.filled)?;
        let top = w.bag.slots.len().checked_sub(36)?;
        let items: Vec<(usize, &str, String)> = (0..top).filter_map(|s| w.bag.get(s).map(|i| (s, items::name(i), items::label(i)))).collect();
        pick_home(&items, number as usize)
    }

    // ---- skrzynka w bazie ----

    async fn travel(&mut self, from: Trip) {
        self.c().stand();
        self.c().close_window();
        self.path.clear();
        let mut trip = from;
        loop {
            self.c().mine.trip = trip;
            trip = match trip {
                Trip::None => break,
                Trip::Start | Trip::Save => {
                    let number = self.cfg().mine_home;
                    self.note(format!("Zapisuje kopalnię w domu {number} (/sethome)"));
                    wait(8).await;
                    if !self.home_menu("/sethome", number).await {
                        self.log("Kopalni nie udało się zapisać. Dla bezpieczeństwa konto w niej zostaje");
                        Trip::None
                    } else {
                        self.home_saved();
                        if trip == Trip::Save { Trip::None } else { Trip::ToBase }
                    }
                }
                Trip::ToBase => {
                    // Po przelaczeniu serwera kopanie rusza od nowa, juz w bazie.
                    if from == Trip::ToBase || self.teleport().await {
                        Trip::InBase
                    } else {
                        self.log("Teleport do bazy się nie udał. Konto kopie dalej");
                        Trip::None
                    }
                }
                Trip::InBase => {
                    self.deposit().await;
                    Trip::Home
                }
                // Kopanie ruszylo od nowa w trakcie powrotu: moze konto juz jest na miejscu.
                Trip::ToMine if !self.r().away() => Trip::None,
                Trip::Home | Trip::ToMine => {
                    self.c().mine.trip = Trip::ToMine;
                    if self.go_home().await {
                        self.arrived();
                    }
                    Trip::None
                }
            };
        }
        self.c().mine.trip = Trip::None;
        self.stash_at = self.clock() + 240;
        (self.sold, self.trashed, self.before) = (false, 0, None);
        self.vein.clear();
        self.path.clear();
        self.blocked.clear();
        (self.anchor, self.anchor_at) = (self.r().state.me.pos, self.clock());
    }

    /// Komenda otwiera menu domow, a konto klika ten o podanym numerze.
    async fn home_menu(&self, command: &str, number: u8) -> bool {
        let mut why = format!("Komenda {command} nie otworzyła menu domów");
        for _ in 0..2 {
            self.command(command).await;
            if self.window(9, 35).await {
                let slot = self.home_slot(number);
                if let Some(slot) = slot {
                    self.c().click(slot, 0, 0);
                    wait(8).await;
                    self.c().close_window();
                    return true;
                }
                why = format!("W menu {command} nie ma domu {number}. Jest w nim: {}", self.menu_names());
            }
            self.c().close_window();
        }
        self.log(why);
        false
    }

    /// Nazwy z otwartego menu do dziennika.
    fn menu_names(&self) -> String {
        let c = self.r();
        let Some(w) = &c.state.window else { return String::new() };
        let top = w.bag.slots.len().saturating_sub(36);
        let list: Vec<String> = (0..top).filter_map(|s| w.bag.get(s)).filter(|i| !items::name(i).ends_with("glass_pane")).map(|i| format!("{} ({})", items::title(i), items::name(i))).take(12).collect();
        if list.is_empty() { "nic".into() } else { list.join(", ") }
    }

    async fn moved(&self, from: Vec3, ticks: u32) -> bool {
        self.until(|c| far(c.state.me.pos, from) > 10.0, ticks).await
    }

    async fn teleport(&self) -> bool {
        let cfg = self.cfg();
        for _ in 0..2 {
            self.note("Teleportuje się do bazy");
            let from = self.r().state.me.pos;
            if cfg.base_home == 0 {
                self.command(&cfg.base_command).await;
            } else if !self.home_menu("/home", cfg.base_home).await {
                return false;
            }
            if self.moved(from, 175).await {
                return true;
            }
        }
        false
    }

    async fn go_home(&self) -> bool {
        let number = self.cfg().mine_home;
        self.note(format!("Wraca do kopalni, dom {number}"));
        for _ in 0..2 {
            wait(6).await;
            let from = self.r().state.me.pos;
            if self.home_menu("/home", number).await && self.moved(from, 180).await {
                wait(10).await;
                self.log("Konto wróciło do kopalni");
                return true;
            }
        }
        self.log("Powrót przez /home się nie udał");
        false
    }

    async fn deposit(&mut self) {
        self.note("Szuka skrzynki w bazie");
        // Swiat wokol bazy musi sie wczytac.
        wait(20).await;
        let near_chest = |m: &Miner| {
            let (c, feet) = (m.r(), m.feet());
            m.sense(|s| s.base_chest(feet, c.cfg.dig.chest))
        };
        let feet = self.feet();
        let chest = near_chest(self).filter(|c| (c.1 - feet.1).abs() <= 3);
        let shaft = {
            let set = self.r().cfg.dig.shaft.map(|(x, z)| (x, feet.1, z)).filter(|p| gap(*p, feet) <= 16.0);
            set.or_else(|| self.sense(|s| s.shaft(feet)))
        };
        // Zapisana skrzynka pietro nizej jest wazniejsza niz przypadkowa obok.
        let lower = self.r().cfg.dig.chest.is_some_and(|c| c.1 < feet.1 - 3);
        if let Some(shaft) = shaft.filter(|_| chest.is_none() || lower) {
            self.descend(shaft).await;
        }
        let Some(chest) = near_chest(self) else {
            return self.log("Nie ma skrzynki w bazie. Ustaw ją w Kopaniu: „Zaznacz skrzynkę, na którą patrzę”");
        };
        self.note("Idzie do skrzynki");
        if !self.stroll(chest).await {
            return self.log("Konto nie doszło do skrzynki w bazie");
        }
        for _ in 0..3 {
            let aim = self.r().aim_at(chest).unwrap_or_else(|| angles(self.r().eye(), mid(chest)));
            self.c().look(aim.0, aim.1);
            wait(2).await;
            let hit = self.r().target().filter(|h| is_container(GAME.blocks.name(h.state)));
            if let Some(hit) = hit {
                self.c().use_on(&hit);
            }
            if self.window(9, 25).await {
                break;
            }
        }
        if self.r().state.window.is_none() {
            return self.log("Skrzynka w bazie się nie otworzyła");
        }
        self.note("Odkłada rudy do skrzynki");
        let cfg = self.cfg();
        let moved = self.move_up(0, |i| cfg.wants_item(items::name(i)).is_some()).await;
        self.c().close_window();
        self.c().mine.stats.stashed += moved;
        self.log(if moved > 0 { format!("Odłożono rudy do skrzynki, stosy: {moved}") } else { "Do skrzynki nic nie weszło (pełna albo brak rud)".into() });
        wait(6).await;
    }

    /// Wchodzi do szybu i zjezdza na dol. Pod nogami moze miec bloki z generatora.
    async fn descend(&mut self, shaft: Pos) {
        self.note("Zjeżdża szybem w bazie");
        let top = self.r().state.me.pos.y;
        let deep = self.r().cfg.dig.chest.map(|c| c.1);
        for _ in 0..300 {
            wait(1).await;
            self.c().walk = Walk::default();
            let (me, ground) = (self.r().state.me.pos, self.r().state.me.on_ground);
            let feet = self.feet();
            let wet = self.sense(|s| s.wet(feet));
            if wet || me.y < top - 25.0 || deep.is_some_and(|y| (y - feet.1).abs() <= 5) && me.y < top - 3.0 {
                break;
            }
            let center = mid(shaft);
            if flat(me, center) > 0.2 {
                self.c().dig_stop();
                self.walk_to(center.x, center.z);
                self.c().walk.jump = ground && self.r().at_wall();
                continue;
            }
            let plug = plus(feet, (0, -1, 0));
            if ground && self.sense(|s| !s.passable(plug) && s.breakable(plug) && !is_container(s.name(plug)) && !s.name(plug).contains("obsidian")) {
                self.dig(plug, &[]);
            }
        }
        self.c().stand();
        let settled = |c: &Core| c.state.me.on_ground || c.state.me.vel.y.abs() < 0.05;
        wait(5).await;
        self.until(settled, 140).await;
        wait(3).await;
    }

    /// Zwykle chodzenie po bazie, bez kopania.
    async fn stroll(&mut self, chest: Pos) -> bool {
        let mut path: VecDeque<Pos> = VecDeque::new();
        for t in 0..300 {
            wait(1).await;
            self.c().walk = Walk::default();
            let (me, eye, feet) = (self.r().state.me.pos, self.r().eye(), self.feet());
            let target = mid(chest);
            if far(eye, target) <= 4.0 && self.r().aim_at(chest).is_some() {
                return true;
            }
            if path.is_empty() || t % 20 == 0 {
                path = self.sense(|s| s.walk(feet, chest)).unwrap_or_default();
            }
            while path.front().is_some_and(|p| flat(me, mid(*p)) < 0.3 && (feet.1 - p.1).abs() <= 1 && feet.1 >= p.1) {
                path.pop_front();
            }
            let to = path.front().map_or(target, |p| mid(*p));
            self.walk_to(to.x, to.z);
            let wet = self.sense(|s| s.wet(feet));
            let up = path.front().is_some_and(|p| p.1 > feet.1);
            let wall = self.r().at_wall();
            self.c().walk.jump = up || wall || wet && target.y > me.y;
        }
        self.c().stand();
        far(self.r().eye(), mid(chest)) <= 4.4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wybiera_dom_po_numerze() {
        let menu = |l: &[(usize, &'static str, &str)]| l.iter().map(|(s, k, n)| (*s, *k, n.to_string())).collect::<Vec<_>>();
        let pane = (0, "gray_stained_glass_pane", "5");
        let plain = menu(&[pane, (11, "white_wool", "dom"), (12, "lime_wool", "dom"), (13, "red_wool", "dom"), (14, "white_wool", "dom"), (15, "white_wool", "dom"), (22, "barrier", "zamknij")]);
        assert_eq!((pick_home(&plain, 3), pick_home(&plain, 5), pick_home(&plain, 6)), (Some(13), Some(15), None));
        // Numer w nazwie wygrywa z kolejnoscia.
        let named = menu(&[pane, (10, "red_bed", "dom #5 (kliknij 1 raz)"), (11, "white_bed", "dom #3")]);
        assert_eq!((pick_home(&named, 3), pick_home(&named, 5), pick_home(&named, 4)), (Some(11), Some(10), None));
        // Bez pewnosci nie klika niczego.
        assert_eq!(pick_home(&menu(&[(4, "book", "pomoc"), (8, "barrier", "wyjdz")]), 1), None);
    }
}
