//! Farma jablek dla konta bez okna. Zasady dzialania przeniesione z moda Apple Bot 4.2
//! (autor: bkubiakdev, licencja MIT). Roznica: klikniecia w ekwipunku czekaja na odpowiedz serwera.
//!
//! Farma jest zwykla funkcja `async`, ktora idzie o krok do przodu w kazdym ticku gry.
//! Zatrzymanie to porzucenie jej w polowie: przy nastepnym starcie zaczyna od sprawdzenia ekwipunku.
use std::cell::{Ref, RefCell, RefMut};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use crate::data::GAME;
use crate::engine::{Core, Kind};
use crate::items::{self, count, is_apple, is_food, is_iron, is_leaves, is_shears};
use crate::proto::Val;
use crate::store::{FarmCfg, FarmMode};
use crate::text::{has, normalize};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    pub cycles: u32,
    pub apples: i64,
    pub sold: u32,
    pub ticks: u64,
}

#[derive(Default)]
struct Market {
    full: bool,
    waiting: bool,
    free: u32,
    ready_at: u64,
    title_at: Option<Instant>,
    sale_at: Option<Instant>,
}

/// Czesc farmy, ktora przezywa zatrzymanie.
#[derive(Default)]
pub struct FarmData {
    pub note: String,
    pub stats: Stats,
    /// Konto zmienilo swiat albo otwarto je w grze: zaczynamy od nowa.
    pub restart: bool,
    /// Postac jest odwrocona do skrzynki: dokad ma patrzec potem i dokad patrzy teraz.
    turned: Option<Turned>,
    clock: u64,
    settle: u32,
    market: Market,
}

#[derive(Clone, Copy)]
struct Turned {
    home: (f64, f64),
    now: f64,
}

pub struct Job {
    mode: FarmMode,
    work: Pin<Box<dyn Future<Output = Result<(), Stop>>>>,
}

/// Farma zatrzymala sie na dobre.
struct Stop;
type Go<T> = Result<T, Stop>;

pub fn tick(core: &Rc<RefCell<Core>>, job: &mut Option<Job>) {
    {
        let mut c = core.borrow_mut();
        let c = &mut *c;
        c.farm.clock += 1;
        if std::mem::take(&mut c.farm.restart) || !c.cfg.farm.on || c.lobby.busy || c.captcha.on || job.as_ref().is_some_and(|j| j.mode != c.cfg.farm.mode) {
            *job = None;
            c.farm.settle = 0;
        }
        if !c.cfg.farm.on {
            return;
        }
        if c.captcha.on {
            c.farm.note = "Czeka, aż przejdziesz captchę".into();
            return;
        }
        if c.lobby.busy {
            c.farm.note = c.lobby.note.clone();
            return;
        }
        if job.is_none() {
            c.farm_look_back();
            // Po wejsciu albo zamknieciu okna dajemy swiatu chwile na wczytanie.
            c.farm.settle += 1;
            if c.farm.settle < 40 {
                return;
            }
            c.close_window();
        }
        // Czas sprzedawania i czekania w lobby nie moze zanizac jablek na godzine.
        if c.cfg.farm.mode == FarmMode::Farma && c.has_farm_items() {
            c.farm.stats.ticks += 1;
        }
    }
    let j = job.get_or_insert_with(|| {
        let c = core.borrow();
        let farmer = Farmer {
            core: core.clone(),
            apples_before: None,
            fails: 0,
            empty_chest: false,
            next_dump: 0,
            next_restock: 0,
            repair_at: 0,
            eat_at: 0,
            since_dump: 0,
            leaf_slot: 1,
        };
        let mode = c.cfg.farm.mode;
        Job { mode, work: Box::pin(farmer.run(mode)) }
    });
    if j.work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_ready() {
        *job = None;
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

type Test = fn(&Val) -> bool;

impl Core {
    fn sum(&self, test: Test) -> (i64, i64) {
        (0..36).filter_map(|i| self.state.item(i)).filter(|i| test(i)).fold((0, 0), |(n, c), i| (n + 1, c + count(i)))
    }

    fn find(&self, test: impl Fn(&Val) -> bool, range: std::ops::Range<usize>) -> Option<usize> {
        range.into_iter().find(|i| self.state.item(*i).is_some_and(&test))
    }

    fn empty(&self) -> usize {
        (0..36).filter(|i| self.state.item(*i).is_none()).count()
    }

    pub fn has_farm_items(&self) -> bool {
        self.find(|i| is_shears(i) || is_apple(i) || is_leaves(i), 0..36).is_some()
    }

    /// Numer pola w oknie ekwipunku.
    fn slot(i: usize) -> usize {
        if i < 9 { 36 + i } else { i }
    }

    /// Wraca do miejsca na liscie po odwroceniu do skrzynki.
    pub fn farm_look_back(&mut self) {
        if let Some(t) = self.farm.turned.take() {
            self.look(t.home.0, t.home.1);
        }
    }

    /// Serwer ustawil postac. Po rozlaczeniu oddaje kierunek na skrzynke, wtedy pamietamy, gdzie wrocic.
    pub fn farm_moved(&mut self) {
        let yaw = self.state.me.yaw;
        let same = |t: &Turned| ((yaw - t.now + 180.0).rem_euclid(360.0) - 180.0).abs() < 1.0;
        self.farm.turned = self.farm.turned.filter(same);
    }

    fn container_ahead(&self) -> bool {
        self.target().is_some_and(|h| is_container(GAME.blocks.name(h.state)))
    }
}

fn is_container(name: &str) -> bool {
    has(name, &["chest", "barrel", "shulker"])
}

struct Farmer {
    core: Rc<RefCell<Core>>,
    apples_before: Option<i64>,
    fails: u32,
    empty_chest: bool,
    next_dump: u64,
    next_restock: u64,
    repair_at: u64,
    eat_at: u64,
    since_dump: u32,
    leaf_slot: usize,
}

enum Shears {
    Ready,
    Wait,
    Missing,
}

impl Farmer {
    fn c(&self) -> RefMut<'_, Core> {
        self.core.borrow_mut()
    }

    fn r(&self) -> Ref<'_, Core> {
        self.core.borrow()
    }

    fn cfg(&self) -> FarmCfg {
        self.r().cfg.farm.clone()
    }

    fn clock(&self) -> u64 {
        self.r().farm.clock
    }

    fn note(&self, text: impl Into<String>) {
        self.c().farm.note = text.into();
    }

    async fn run(mut self, mode: FarmMode) -> Go<()> {
        match mode {
            FarmMode::Farma => self.farming().await,
            FarmMode::Sprzedaz => self.selling().await,
        }
    }

    /// Wylacza farme na dobre: czeka na ponowne wlaczenie w aplikacji.
    fn halt<T>(&self, why: &str) -> Go<T> {
        let mut c = self.c();
        c.farm.note = format!("Zatrzymana: {why}");
        c.save_farm(|f| f.on = false);
        c.log(Kind::Farm, format!("Farma zatrzymana: {why}"));
        Err(Stop)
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

    /// Pierwszy slot paska na liscie: slot 0 to nozyce, slot 1 jedzenie.
    fn first_leaf(&self) -> usize {
        if self.r().cfg.farm.eat { 2 } else { 1 }
    }

    fn count_apples(&mut self) {
        let mut c = self.core.borrow_mut();
        if c.state.window.is_some() {
            self.apples_before = None;
            return;
        }
        let now = c.sum(is_apple).1;
        if let Some(before) = self.apples_before.filter(|b| now > *b) {
            c.farm.stats.apples += now - before;
        }
        self.apples_before = Some(now);
    }

    // ---- farma ----

    async fn farming(&mut self) -> Go<()> {
        let mut no_shears = 0;
        loop {
            wait(1).await;
            self.count_apples();
            if self.r().state.inventory.slots.is_empty() {
                self.note("Czekam na ekwipunek");
                continue;
            }
            // Puste konto to zwykle lobby albo kolejka: farma ma poczekac, a nie wylaczyc sie na dobre.
            let idle = !self.r().has_farm_items() && self.r().sum(is_iron).1 < 2;
            if idle {
                self.note("Czekam: konto nie ma nożyc ani liści (lobby albo pusty ekwipunek)");
                wait(20).await;
                continue;
            }
            if self.eat().await {
                continue;
            }
            match self.shears().await {
                Shears::Missing => {
                    self.note("Brak nożyc w slocie 1");
                    no_shears += 1;
                    if no_shears >= 10 && self.cfg().auto_stop {
                        return self.halt("brak nożyc");
                    }
                    wait(10).await;
                    continue;
                }
                Shears::Wait => {
                    no_shears = 0;
                    continue;
                }
                Shears::Ready => no_shears = 0,
            }
            if !self.supply().await? {
                self.cycle().await;
            }
        }
    }

    async fn eat(&mut self) -> bool {
        let before = self.r().state.food;
        if !self.cfg().eat || before > self.cfg().hunger || self.clock() < self.eat_at {
            return false;
        }
        let Some(slot) = self.r().find(is_food, 0..9) else { return false };
        self.note("Je");
        self.c().select(slot);
        wait(1).await;
        self.c().use_item();
        if !self.until(|c| c.state.food > before, 45).await {
            // Serwer nie pozwala tu jesc: farma ma isc dalej, a nie probowac bez konca.
            self.eat_at = self.clock() + 600;
        }
        self.c().release();
        self.c().select(0);
        wait(2).await;
        true
    }

    async fn shears(&mut self) -> Shears {
        let cfg = self.cfg();
        let held = self.r().find(is_shears, 0..1).is_some();
        if !held {
            let other = self.r().find(is_shears, 1..36);
            if let Some(at) = other {
                self.click(Core::slot(at), 0, 2).await;
                return Shears::Wait;
            }
            if cfg.repair == 2 {
                let iron = self.r().sum(is_iron).1;
                if iron >= 2 {
                    self.craft().await;
                    return Shears::Wait;
                }
                if cfg.restock && self.clock() >= self.next_restock {
                    self.restock().await;
                    return Shears::Wait;
                }
            }
            return Shears::Missing;
        }
        let wear = self.r().state.item(0).and_then(items::wear);
        if let Some(w) = wear.filter(|w| cfg.repair == 1 && (w.used > w.max / 2 || w.left <= 25)) {
            if self.clock() >= self.repair_at {
                self.c().select(0);
                wait(1).await;
                self.c().say(&format!("/{}", cfg.repair_command.trim_start_matches('/')));
                self.repair_at = self.clock() + 60;
                wait(3).await;
                return Shears::Wait;
            }
            if w.left <= 3 {
                self.note("Nożyce prawie zepsute, czekam na naprawę");
                return Shears::Wait;
            }
        }
        Shears::Ready
    }

    /// Dwa zelaza po skosie w siatce 2x2 daja nozyce.
    async fn craft(&self) {
        let found = self.r().find(|i| is_iron(i) && count(i) >= 2, 0..36);
        let Some(i) = found else { return };
        self.note("Robi nożyce");
        let iron = Core::slot(i);
        self.click(iron, 0, 0).await;
        self.click(2, 1, 0).await;
        self.click(3, 1, 0).await;
        if self.holding() {
            self.click(iron, 0, 0).await;
        }
        self.click(0, 0, 0).await;
        if self.holding() {
            self.click(36, 0, 0).await;
        }
        if self.holding() {
            let free = (9..36).chain(1..9).find(|i| self.r().state.item(*i).is_none());
            self.click(free.map_or(9, Core::slot), 0, 0).await;
        }
        // Gdyby cos zostalo w siatce, wraca do plecaka.
        for slot in 1..5 {
            let left = self.r().state.inventory.get(slot).is_some();
            if left {
                self.click(slot, 0, 1).await;
            }
        }
    }

    fn holding(&self) -> bool {
        count(&self.r().state.cursor) > 0
    }

    /// Sprzedaz, skrzynki i liscie w pasku. Zwraca true, gdy cos zrobiono i trzeba sprawdzic wszystko od nowa.
    async fn supply(&mut self) -> Go<bool> {
        let cfg = self.cfg();
        if cfg.sell_along && self.can_list() && self.sell_from_inventory().await {
            return Ok(true);
        }
        let apples = self.r().sum(is_apple).1;
        if cfg.dump {
            let crowded = self.clock() >= self.next_dump && self.r().empty() <= 2 && apples >= 32;
            if crowded || self.since_dump >= cfg.dump_cycles && apples > 0 {
                self.dump().await;
                return Ok(true);
            }
        }
        self.refill().await;
        let leaves = self.r().sum(is_leaves).1;
        if cfg.restock && !self.empty_chest && self.clock() >= self.next_restock {
            let iron = cfg.repair == 2 && self.r().sum(is_iron).1 < 2;
            if leaves <= 64 || iron {
                self.restock().await;
                return Ok(true);
            }
        }
        if leaves == 0 {
            if cfg.auto_stop && (!cfg.restock || self.empty_chest) {
                return self.halt("brak liści");
            }
            self.note("Brak liści");
            self.empty_chest = false;
            wait(40).await;
            return Ok(true);
        }
        self.empty_chest = false;
        Ok(false)
    }

    async fn refill(&self) {
        for slot in self.first_leaf()..9 {
            if self.r().state.item(slot).is_some() {
                continue;
            }
            let found = self.r().find(is_leaves, 9..36);
            let Some(from) = found else { return };
            self.click(from, slot as i64, 2).await;
        }
    }

    fn next_leaf_slot(&mut self) -> Option<usize> {
        let first = self.first_leaf();
        let n = 9 - first;
        for i in 1..=n {
            let slot = first + (self.leaf_slot.max(first) - first + i) % n;
            if self.r().find(is_leaves, slot..slot + 1).is_some() {
                self.leaf_slot = slot;
                return Some(slot);
            }
        }
        self.r().find(is_leaves, 1..9)
    }

    async fn cycle(&mut self) {
        let cfg = self.cfg();
        if !self.r().state.me.on_ground {
            self.note("Postać nie stoi na ziemi");
            return wait(5).await;
        }
        let slot = self.next_leaf_slot();
        let aim = self.r().target();
        let Some(mut hit) = aim else {
            self.note("Postać nie patrzy na żaden blok. Otwórz konto i wyceluj");
            return wait(20).await;
        };
        let name = GAME.blocks.name(hit.state);
        if is_container(name) {
            self.note("Postać patrzy na skrzynkę. Otwórz konto i wyceluj w miejsce na liście");
            return wait(20).await;
        }
        if !name.contains("leaves") {
            let Some(slot) = slot else { return };
            self.c().select(slot);
            if !cfg.turbo {
                wait(cfg.delay).await;
            }
            let block = self.r().state.item(slot).and_then(|i| GAME.blocks.default_state(items::name(i)));
            let Some(block) = block else { return };
            self.c().place(&hit, block);
            wait(cfg.delay).await;
            self.c().select(0);
            if !cfg.turbo {
                wait(cfg.delay).await;
            }
            let after = self.r().target().filter(|h| GAME.blocks.name(h.state).contains("leaves"));
            let Some(after) = after else {
                self.fails += 1;
                if self.fails >= 20 {
                    self.note("Serwer nie pozwala tu stawiać liści");
                }
                return;
            };
            hit = after;
        }
        let cycles = {
            let mut c = self.c();
            c.select(0);
            c.punch(&hit);
            // Bez miejsca jablka zostaja na ziemi i statystyka stoi.
            let room = c.empty() > 0 || c.find(|i| is_apple(i) && count(i) < 64, 0..36).is_some();
            c.farm.note = if room { "Farmi" } else { "Farmi, ale ekwipunek jest pełny i jabłka zostają na ziemi" }.into();
            c.farm.stats.cycles += 1;
            c.farm.stats.cycles
        };
        self.fails = 0;
        self.since_dump += 1;
        wait(cfg.delay - 1).await;
        if cycles % 200 == 0 {
            wait(8).await;
        }
        if cfg.pause_every > 0 && cfg.pause_seconds > 0 && cycles % cfg.pause_every == 0 {
            self.note(format!("Przerwa {} s", cfg.pause_seconds));
            wait(cfg.pause_seconds * 20).await;
        }
    }

    // ---- skrzynki ----

    /// Obraca postac i otwiera skrzynke. Po uzyciu trzeba wywolac `leave_chest`.
    async fn enter_chest(&self, turn: f64) -> bool {
        if turn != 0.0 {
            {
                let mut c = self.c();
                let (yaw, pitch) = (c.state.me.yaw, c.state.me.pitch);
                c.farm.turned = Some(Turned { home: (yaw, pitch), now: yaw + turn });
                c.look(yaw + turn, pitch);
            }
            wait(3).await;
        }
        let hit = self.r().target().filter(|h| is_container(GAME.blocks.name(h.state)));
        let Some(hit) = hit else {
            self.c().log(Kind::Farm, "Nie ma skrzynki tam, gdzie powinna być");
            return false;
        };
        self.c().use_on(&hit);
        if !self.until(|c| c.state.window.as_ref().is_some_and(|w| w.filled), 60).await {
            return false;
        }
        wait(2).await;
        true
    }

    /// Kat farmienia wraca zawsze, takze gdy skrzynki nie bylo.
    async fn leave_chest(&self) {
        self.c().close_window();
        self.c().farm_look_back();
        wait(6).await;
    }

    /// Pola skrzynki, a potem pola ekwipunku pod nia: (pole, przedmiot, ile sztuk).
    fn fields(&self) -> Option<(Vec<Option<Val>>, usize)> {
        let c = self.r();
        let w = c.state.window.as_ref().filter(|w| w.filled)?;
        let all: Vec<Option<Val>> = (0..w.bag.slots.len()).map(|i| w.bag.get(i).cloned()).collect();
        let start = all.len().checked_sub(36)?;
        Some((all, start))
    }

    /// Przenosi z shiftem do 6 pol naraz i czeka, az serwer pokaze skutek.
    async fn shift(&self, slots: &[usize]) {
        let before = self.r().slot_updates;
        slots.iter().take(6).for_each(|s| self.c().click(*s, 0, 1));
        self.until(|c| c.slot_updates > before, 20).await;
        wait(2).await;
    }

    async fn dump(&mut self) {
        self.note("Odkłada jabłka do skrzynki");
        self.since_dump = 0;
        self.next_dump = self.clock() + 360;
        if self.enter_chest(if self.cfg().apples_right { 90.0 } else { -90.0 }).await {
            for _ in 0..10 {
                let Some((all, start)) = self.fields() else { break };
                if !all[..start].iter().any(|i| i.as_ref().is_none_or(|i| is_apple(i) && count(i) < 64)) {
                    self.next_dump = self.clock() + 600;
                    self.c().log(Kind::Farm, "Skrzynka na jabłka jest pełna");
                    break;
                }
                let apples: Vec<usize> = (start..all.len()).filter(|i| all[*i].as_ref().is_some_and(is_apple)).collect();
                if apples.is_empty() {
                    break;
                }
                self.shift(&apples).await;
            }
        }
        self.leave_chest().await;
        self.apples_before = None;
    }

    async fn restock(&mut self) {
        self.note("Bierze liście ze skrzynki");
        self.next_restock = self.clock() + 240;
        let repair = self.cfg().repair;
        if self.enter_chest(if self.cfg().apples_right { -90.0 } else { 90.0 }).await {
            for _ in 0..12 {
                let Some((all, start)) = self.fields() else { break };
                let (stacks, empty) = (self.r().sum(is_leaves).0, self.r().empty() as i64);
                let want = (16 - stacks).min(empty - 2).max(0) as usize;
                let iron = repair == 2 && self.r().sum(is_iron).1 < 64 && empty > 0;
                let of = |test: Test| (0..start).filter(move |i| all[*i].as_ref().is_some_and(test)).collect::<Vec<_>>();
                let mut pick = Vec::new();
                let leaves = of.clone()(is_leaves);
                if iron {
                    pick.extend(of(is_iron).first());
                }
                pick.extend(leaves.iter().take(want));
                if pick.is_empty() {
                    break;
                }
                self.shift(&pick).await;
            }
        }
        self.leave_chest().await;
        let left = self.r().sum(is_leaves).1;
        self.empty_chest = left == 0;
    }

    // ---- rynek ----

    fn can_list(&self) -> bool {
        let c = self.r();
        c.farm.clock >= c.farm.market.ready_at && !(c.cfg.farm.sell_on_sale && c.farm.market.waiting)
    }

    async fn list(&self, slot: usize) {
        self.c().select(slot);
        wait(2).await;
        {
            let mut c = self.c();
            let cfg = c.cfg.farm.clone();
            c.say(&format!("/{}", cfg.sell_command.trim_start_matches('/')));
            let clock = c.farm.clock;
            let m = &mut c.farm.market;
            if cfg.sell_on_sale && m.full {
                m.free = m.free.saturating_sub(1);
                m.waiting |= m.free == 0;
            }
            m.ready_at = clock + 55;
        }
        wait(5).await;
        self.c().select(0);
    }

    async fn sell_from_inventory(&self) -> bool {
        let full = |i: &Val| is_apple(i) && count(i) == 64;
        let ready = self.r().find(full, 0..9);
        if let Some(slot) = ready {
            self.note("Wystawia jabłka");
            self.list(slot).await;
            return true;
        }
        let pack = self.r().find(full, 9..36);
        let Some(pack) = pack else { return false };
        let from = if self.cfg().mode == FarmMode::Sprzedaz { 0 } else { self.first_leaf() };
        let to = (from..9).find(|i| self.r().state.item(*i).is_none()).unwrap_or(8);
        self.click(pack, to as i64, 2).await;
        true
    }

    async fn selling(&mut self) -> Go<()> {
        loop {
            wait(1).await;
            {
                let mut c = self.c();
                let (waiting, full) = (c.cfg.farm.sell_on_sale && c.farm.market.waiting, c.farm.market.full);
                if waiting {
                    c.farm.note = "Rynek pełny, czeka aż ktoś kupi".into();
                    continue;
                }
                if c.farm.clock < c.farm.market.ready_at {
                    if full {
                        c.farm.note = "Rynek pełny, spróbuje za chwilę".into();
                    }
                    continue;
                }
            }
            if self.sell_from_inventory().await {
                continue;
            }
            let ahead = self.r().container_ahead();
            if !ahead {
                self.note("Otwórz konto i wyceluj w skrzynkę z jabłkami");
                wait(40).await;
                continue;
            }
            self.note("Bierze jabłka ze skrzynki");
            let mut moved = 0;
            if self.enter_chest(0.0).await {
                while moved < 9 {
                    let empty = self.r().empty();
                    let Some((all, start)) = self.fields().filter(|_| empty > 0) else { break };
                    let size = |i: usize| all[i].as_ref().filter(|v| is_apple(v)).map_or(0, count);
                    let mut slots: Vec<usize> = (0..start).filter(|i| size(*i) == 64).collect();
                    if slots.is_empty() && self.cfg().merge && moved == 0 {
                        let partial: Vec<usize> = (0..start).filter(|i| (1..64).contains(&size(*i))).collect();
                        let have = self.r().sum(|i| is_apple(i) && count(i) < 64).1;
                        if have + partial.iter().map(|i| size(*i)).sum::<i64>() >= 64 {
                            slots = partial;
                        }
                    }
                    slots.truncate(6.min(9 - moved).min(empty));
                    if slots.is_empty() {
                        break;
                    }
                    moved += slots.len();
                    self.shift(&slots).await;
                }
            }
            self.leave_chest().await;
            if moved == 0 {
                self.note("W skrzynce nie ma pełnego staka jabłek, sprawdzi za 15 s");
                wait(300).await;
            }
        }
    }
}

impl FarmData {
    /// Komunikaty serwera o rynku.
    pub fn message(&mut self, cfg: &FarmCfg, text: &str, kind: &str) {
        if !cfg.on || cfg.mode != FarmMode::Sprzedaz && !cfg.sell_along || kind == "player_chat" || kind == "profileless_chat" {
            return;
        }
        let t = normalize(text);
        let any = |words: &[&str]| has(&t, words);
        let market = any(&["market", "aukcj", "rynk", "rynek"]);
        let clock = self.clock;
        let m = &mut self.market;
        if kind == "set_title_text" || kind == "set_title_subtitle" {
            if market {
                m.title_at = Some(Instant::now());
            }
            let fresh = m.title_at.is_some_and(|t| t.elapsed() < Duration::from_secs(4));
            if any(&["przedmiot"]) && any(&["kupiony", "sprzedany", "kupil"]) || fresh && any(&["kupion", "sprzedan", "kupil", "sold", "bought"]) {
                self.sale();
            }
        } else if any(&["limit"]) && market {
            m.full = true;
            if cfg.sell_on_sale {
                (m.waiting, m.free) = (true, 0);
            } else {
                m.ready_at = clock + cfg.sell_retry as u64 * 20;
            }
        } else if any(&["wystawil", "wystawiono"]) && market {
            self.stats.sold += 1;
        } else if any(&["odczekaj"]) && any(&["komend"]) {
            m.ready_at = m.ready_at.max(clock + 40);
            if cfg.sell_on_sale && m.full && m.waiting {
                (m.free, m.waiting) = (m.free.max(1), false);
            }
        } else if any(&["przedmiot"]) && any(&["kupiony", "sprzedany"])
            || any(&["kupil", "sprzedal", "sprzedano"]) && (market || any(&["jablk", "apple"]) || text.contains('$'))
        {
            self.sale();
        }
    }

    fn sale(&mut self) {
        let m = &mut self.market;
        if m.sale_at.is_some_and(|t| t.elapsed() < Duration::from_millis(250)) {
            return;
        }
        m.sale_at = Some(Instant::now());
        m.free = (m.free + 1).min(16);
        m.waiting = false;
        m.ready_at = m.ready_at.max(self.clock + 12).min(self.clock + 55);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kierunek_po_skrzynce() {
        let dir = std::env::temp_dir().join(format!("konta-farma-{}", std::process::id()));
        let store = std::sync::Arc::new(crate::store::Store::open(&dir, None).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
        let mut c = Core::new(Default::default(), store, Default::default(), std::sync::mpsc::channel().0, std::sync::Arc::new(|| {}));
        let turned = Some(Turned { home: (170.0, 60.0), now: 260.0 });
        // Po rozlaczeniu serwer oddaje kierunek na skrzynke (inaczej zapisany kat).
        (c.farm.turned, c.state.me.yaw) = (turned, -100.0);
        c.farm_moved();
        c.farm_look_back();
        assert_eq!((c.state.me.yaw, c.state.me.pitch), (170.0, 60.0));
        // Przeniesienie w inne miejsce uniewaznia stary kierunek.
        (c.farm.turned, c.state.me.yaw) = (turned, 0.0);
        c.farm_moved();
        c.farm_look_back();
        assert_eq!(c.state.me.yaw, 0.0);
    }

    #[test]
    fn komunikaty_rynku() {
        let cfg = FarmCfg { on: true, mode: FarmMode::Sprzedaz, ..Default::default() };
        let mut f = FarmData::default();
        f.message(&cfg, "§aWystawiono przedmiot na rynku", "system_chat");
        assert_eq!(f.stats.sold, 1);
        f.message(&cfg, "<Gracz> limit na rynku", "player_chat");
        assert!(!f.market.full);
        f.message(&cfg, "Osiągnięto limit przedmiotów na rynku", "system_chat");
        assert!(f.market.full && f.market.waiting);
        f.message(&cfg, "Gracz X kupił Twój przedmiot za $4500", "system_chat");
        assert!(!f.market.waiting && f.market.free == 1);
        let off = FarmCfg { on: false, ..cfg };
        f.message(&off, "Osiągnięto limit przedmiotów na rynku", "system_chat");
        assert!(!f.market.waiting);
    }
}
