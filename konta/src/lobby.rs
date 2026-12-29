//! Droga z ekranu logowania na wlasciwy tryb: /login, okienko z haslem i wybor trybu w lobby.
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::engine::{Core, Kind};
use crate::items;
use crate::nbt;
use crate::state::Bag;
use crate::store::STEP;
use crate::proto::{Dir, Phase, Val, id_of, put_string, put_varint};
use crate::text::{clean, has, normalize, of, plain, readable};

const LOGIN_WORDS: [&str; 8] = ["logow", "zaloguj", "login", "log in", "hasl", "password", "autoryz", "auth"];
const SELECTOR: [&str; 14] = [
    "wybor tryb", "wybierz tryb", "zmien tryb", "lista trybow", "tryby", "wybor serwer", "wybierz serwer", "lista serwerow", "serwery", "server selector",
    "game selector", "nawigator", "navigator", "menu gier",
];
const PASSWORD_FIELD: [&str; 2] = ["hasl", "pass"];
const REFUSE: [&str; 10] = ["rozlacz", "disconnect", "anuluj", "cancel", "wstecz", "back", "wyjdz", "exit", "ostrzez", "warning"];
const SUBMIT: [&str; 10] = ["zaloguj", "zarejestruj", "login", "log in", "sign in", "potwierdz", "zatwierdz", "wejdz", "wyslij", "submit"];

#[derive(Default)]
pub struct LobbyData {
    pub busy: bool,
    pub note: String,
    clock: u64,
    login_at: u64,
    pub logins: u32,
    next: u64,
    /// Od kiedy otwarte menu nie ma szukanego trybu. Serwery wypelniaja je z opoznieniem.
    waits: Option<u64>,
    opens: u32,
    picks: u32,
    missed: u32,
    /// Okno, w ktorym ostatnio klikniety zostal tryb, i ktory to byl krok.
    clicked: Option<(i64, usize)>,
    /// Kroki przed menu, w ktorym zabraklo trybu. Puste przy pierwszym menu.
    before: String,
    /// Ostatni opis menu w dzienniku. Ten sam nie wraca przy kazdej probie.
    said: String,
    /// Kiedy w pasku pojawil sie przedmiot do wyboru trybu.
    seen: Option<u64>,
    /// Menu bylo puste, wiec nie wiadomo, czy jest w nim tryb.
    empty: bool,
    /// Menu obejrzane tylko po to, zeby pokazac tryby w ustawieniach.
    learned: bool,
}

impl LobbyData {
    pub fn reset(&mut self) {
        *self = LobbyData::default();
    }

    /// Nowy tryb probujemy od razu, bez pamietania niepowodzen starego.
    pub fn new_mode(&mut self) {
        *self = LobbyData { clock: self.clock, login_at: self.login_at, logins: self.logins, ..Default::default() };
    }
}

impl Core {
    /// Konto premium wchodzi przez Microsoft, wiec serwer nie chce od niego hasla.
    fn password(&self) -> &str {
        if self.cfg.premium { "" } else { &self.cfg.password }
    }

    pub fn lobby_message(&mut self, text: &str) {
        let l = &self.lobby;
        if self.password().is_empty() || self.local.is_some() || l.logins >= 2 || l.login_at > 0 {
            return;
        }
        if normalize(text).contains("/login") {
            self.lobby.login_at = self.lobby.clock + 30;
        }
    }

    pub fn lobby_tick(&mut self) {
        self.lobby.clock += 1;
        if self.lobby.login_at > 0 && self.lobby.clock >= self.lobby.login_at {
            self.lobby.login_at = 0;
            self.lobby.logins += 1;
            let command = format!("/login {}", self.password());
            self.say(&command);
        }
        self.lobby.busy = !self.captcha.on && self.choose_mode();
    }

    /// Kompas lub "wybor trybu" w pasku znaczy, ze jestesmy w lobby.
    pub fn selector(&self) -> Option<usize> {
        let mut all: Vec<usize> = Vec::new();
        let labels: Vec<String> = (0..9).map(|i| self.state.item(i).map(items::label).unwrap_or_default()).collect();
        // Najpierw "wybor trybu", a dopiero potem np. "wybor serwera".
        all.extend(SELECTOR.iter().flat_map(|word| labels.iter().enumerate().filter(move |(_, l)| l.contains(word)).map(|(i, _)| i)));
        all.extend((0..9).filter(|i| self.state.item(*i).is_some_and(|it| items::name(it) == "compass")));
        let mut seen = std::collections::HashSet::new();
        all.retain(|i| seen.insert(*i));
        // Gdy w menu dwa razy nie bylo trybu, sprawdzamy nastepny przedmiot.
        let turn = if self.lobby.before.is_empty() { self.lobby.missed as usize / 2 } else { 0 };
        (!all.is_empty()).then(|| all[turn % all.len()])
    }

    /// Probuje do skutku: konto ma trafic na swoj tryb takze wtedy, gdy ten akurat sie restartuje.
    fn choose_mode(&mut self) -> bool {
        // Przed zalogowaniem serwer i tak nie przyjmie klikniec.
        if self.has_mine_items() || self.asked.is_some() {
            return false;
        }
        let steps: Vec<String> = self.cfg.mode.split(STEP.trim()).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();
        if steps.is_empty() {
            return self.learn_menu();
        }
        // Najpierw najdalszy krok: drugie menu moze powtarzac nazwe z pierwszego.
        let window = self.state.window.as_ref().filter(|w| w.filled);
        let found = window.and_then(|w| {
            // Sam numer pola nic nie mowi o tym, ktore to menu, wiec liczy sie tylko we wlasciwym.
            let here = self.lobby.clicked.map_or(0, |(id, n)| if id == w.id { n } else { n + 1 });
            let fit = |(n, s): (usize, &String)| (place(s).is_none() || n == here).then(|| find(&w.bag, s)).flatten().map(|slot| (n, slot));
            steps.iter().enumerate().rev().find_map(fit)
        });
        let id = self.state.window.as_ref().map(|w| w.id);
        let selector = self.selector();
        // Niektore serwery same otwieraja menu, bez przedmiotu w pasku.
        if selector.is_none() && found.is_none() && self.lobby.clicked.is_none() {
            return false;
        }
        self.lobby.note = format!("Lobby: wybiera tryb {}", self.cfg.mode);
        let clock = self.lobby.clock;
        // Tuz po wejsciu lobby bywa jeszcze niegotowe i otwiera puste menu.
        if self.lobby.seen.is_none() && selector.is_some() {
            self.lobby.seen = Some(clock);
            self.lobby.next = self.lobby.next.max(clock + 30);
        }
        // Klikniecie otworzylo nastepne menu.
        let deeper = self.lobby.clicked.filter(|(w, _)| id.is_some_and(|i| i != *w)).map(|(_, n)| n);
        if deeper.is_some_and(|n| found.is_none_or(|(f, _)| f > n)) && self.lobby.waits.is_none() {
            self.lobby.next = clock.min(self.lobby.next) + if found.is_some() { 5 } else { 0 };
            self.lobby.waits = Some(clock);
        }
        if clock < self.lobby.next {
            return true;
        }
        if let Some((step, slot)) = found {
            self.see_menu(&steps[..step].join(STEP));
            self.click(slot, 0, 0);
            if self.lobby.picks % 10 == 0 || step > 0 {
                self.log(Kind::Info, format!("Lobby: wybieram {}", steps[step]));
            }
            self.lobby.picks += 1;
            self.lobby.clicked = id.map(|i| (i, step));
            self.lobby.waits = None;
            // Ponowne klikniecie pierwszego kroku nie znaczy, ze dalszy juz sie znalazl.
            if self.lobby.before.is_empty() || step >= self.lobby.before.split(STEP).count() {
                self.lobby.missed = 0;
            }
            self.lobby.next = clock + if self.lobby.picks < 6 { 60 } else { 200 };
        } else if self.state.window.is_some() {
            let patience = if self.menu_empty() { 100 } else { 40 };
            if clock < *self.lobby.waits.get_or_insert(clock) + patience {
                return true;
            }
            self.lobby.before = deeper.map_or(String::new(), |n| steps[..=n].join(STEP));
            let names = self.see_menu(&self.lobby.before.clone());
            self.lobby.empty = names.is_empty();
            let text = match (names.is_empty(), self.lobby.before.is_empty()) {
                (true, _) => self.about_empty(selector),
                (_, true) => format!("Lobby: w menu nie ma trybu „{}”. Jest w nim: {}", self.cfg.mode, names.join(", ")),
                _ => format!("Lobby: po wybraniu „{}” serwer otworzył drugie menu. Jest w nim: {}", self.lobby.before, names.join(", ")),
            };
            if self.lobby.said != text {
                self.log(Kind::Info, text.clone());
                self.lobby.said = text;
            }
            self.lobby.missed += 1;
            (self.lobby.waits, self.lobby.clicked) = (None, None);
            self.close_window();
            self.lobby.next = clock + if self.lobby.missed < 6 { 20 } else { 200 };
        } else if let Some(selector) = selector {
            self.lobby.clicked = None;
            self.open_menu(selector);
        } else {
            self.lobby.clicked = None;
        }
        true
    }

    fn open_menu(&mut self, selector: usize) {
        self.lobby.opens += 1;
        if self.lobby.opens % 3 == 0 {
            // Serwer mogl przegapic zmiane slotu.
            self.select((selector + 1) % 9);
        }
        self.select(selector);
        self.use_item(0);
        self.swing();
        self.lobby.waits = None;
        self.lobby.next = self.lobby.clock + 30;
    }

    fn menu_empty(&self) -> bool {
        self.state.window.as_ref().is_none_or(|w| !w.filled || (0..w.size).all(|i| w.bag.get(i).is_none()))
    }

    /// Szczegoly, po ktorych widac, co serwer przyslal zamiast menu.
    fn about_empty(&self, selector: Option<usize>) -> String {
        let Some(w) = &self.state.window else { return String::new() };
        let item = selector.and_then(|i| self.state.item(i)).map_or(String::new(), |i| readable(&items::title(i)));
        let state = if w.filled { "jest puste" } else { "nie wczytało się" };
        format!("Lobby: menu „{}” {state}. Pola: {}, otwarte przedmiotem „{item}”", readable(&clean(&of(&w.title))), w.size)
    }

    /// Zapamietuje, co jest w otwartym menu, zeby mozna bylo to wybrac w ustawieniach.
    fn see_menu(&self, before: &str) -> Vec<String> {
        let names = self.state.window.as_ref().filter(|w| w.filled).map_or(Vec::new(), |w| choices(&w.bag));
        if !names.is_empty() {
            self.store.learn(&self.cfg.server, before, &names);
        }
        names
    }

    /// Konto bez wpisanego trybu raz zaglada do menu i je zamyka.
    fn learn_menu(&mut self) -> bool {
        let clock = self.lobby.clock;
        let Some(selector) = self.selector().filter(|_| !self.lobby.learned) else { return false };
        if clock < self.lobby.next.max(40) {
            return true;
        }
        if self.state.window.is_some() {
            if clock >= *self.lobby.waits.get_or_insert(clock) + 40 {
                self.see_menu("");
                self.close_window();
                self.lobby.learned = true;
            }
        } else if self.lobby.opens < 3 {
            self.open_menu(selector);
        } else {
            self.lobby.learned = true;
        }
        true
    }

    /// Okienko logowania (dialog z 1.21.6+).
    pub fn on_dialog(&mut self, holder: &Val) {
        if self.cfg.premium {
            return;
        }
        let d = match holder {
            Val::Bin(b) => Some(nbt::simple(b)),
            _ => match holder.get("data") {
                Val::Null => self.state.registry_entry("minecraft:dialog", holder.get("dialog").int()),
                data => Some(nbt::simple(data.bin())),
            },
        };
        // Samo rozpoznanie okienka nie zalezy od hasla: moze go jeszcze nie byc w ustawieniach.
        self.asked = d.filter(|d| answer_dialog(d, "x").is_some()).map(|d| (Instant::now() + Duration::from_millis(800), self.out_phase, d));
    }

    pub fn forget_dialog(&mut self) {
        (self.asked, self.state.dialog) = (None, None);
    }

    /// Czego brakuje, zeby konto weszlo dalej.
    pub fn entry_problem(&self) -> Option<String> {
        if self.asked.is_none() {
            let lobby = self.local.is_none() && !self.has_mine_items() && self.selector().is_some();
            let text = if !lobby {
                return None;
            } else if self.cfg.mode.is_empty() {
                return self.cfg.dig.on.then(|| "Konto stoi w lobby. Wybierz tryb w Ustawieniach konta".into());
            } else if self.lobby.missed == 0 {
                return None;
            } else if self.lobby.empty {
                "Menu w lobby się nie wczytało. Konto próbuje dalej".into()
            } else if self.lobby.before.is_empty() {
                format!("W menu lobby nie ma „{}”. Kliknij właściwy tryb na liście w Ustawieniach konta", self.cfg.mode)
            } else {
                format!("Po wybraniu „{}” serwer otwiera drugie menu. Kliknij dalszy krok na liście w Ustawieniach konta", self.lobby.before)
            };
            return Some(text);
        }
        if self.password().is_empty() {
            Some("Serwer prosi o hasło. Wpisz je w Ustawieniach konta".into())
        } else {
            (self.lobby.logins >= 2).then(|| "Serwer nie przyjął hasła. Popraw je w Ustawieniach konta".into())
        }
    }

    /// Wpisuje haslo takze wtedy, gdy konto jest otwarte w Minecrafcie albo haslo podano dopiero teraz.
    pub fn finish_dialog(&mut self, now: Instant) {
        let Some((at, phase, d)) = &self.asked else { return };
        if now < *at || *phase != self.out_phase || self.lobby.logins >= 2 || self.conn.is_none() {
            return;
        }
        let Some(reply) = answer_dialog(d, self.password()) else { return };
        match reply {
            Answer::Command(c) if self.out_phase == Phase::Play => self.send("chat_command", map! { "command" => c }),
            Answer::Command(_) => return,
            Answer::Custom(id, payload) => {
                let raw = custom_click(self.out_phase, &id, &payload);
                self.conn.iter().for_each(|c| c.send(raw.clone()));
            }
        }
        self.log(Kind::Info, "Wpisuję hasło w okienku logowania");
        self.lobby.logins += 1;
        self.forget_dialog();
        self.hide_dialog();
    }
}

/// Same litery i cyfry.
fn tight(s: &str) -> String {
    s.chars().filter(char::is_ascii_alphanumeric).collect()
}

/// Numer pola z nazwy na liscie, np. "pole 15" albo "EARTH (pole 15)".
fn place(step: &str) -> Option<(&str, usize)> {
    let (name, n) = step.rsplit_once("pole ")?;
    Some((name.trim_end_matches('(').trim(), n.trim_end_matches(')').parse::<usize>().ok()?.checked_sub(1)?))
}

/// Pole z trybem. Przy remisie wygrywa pierwsze.
fn find(bag: &Bag, step: &str) -> Option<usize> {
    let menu = bag.slots.len().saturating_sub(36);
    if let Some((name, i)) = place(step) {
        let right = |item: &Val| name.is_empty() || fits(item, &normalize(name)).is_some();
        return (i < menu && bag.get(i).is_some_and(right)).then_some(i);
    }
    let wanted = normalize(step);
    (0..menu).rev().filter_map(|i| Some((fits(bag.get(i)?, &wanted)?, i))).max_by_key(|(score, _)| *score).map(|(_, i)| i)
}

/// Pozycje menu do pokazania w ustawieniach. Szyby i inne ozdoby bez nazwy pomijamy.
fn choices(bag: &Bag) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in 0..bag.slots.len().saturating_sub(36) {
        let Some(item) = bag.get(i) else { continue };
        let title = items::title(item);
        let title = title.trim_matches(|c: char| !c.is_alphanumeric() && !"()[]#!?".contains(c));
        let title = readable(title).replace('→', "-").chars().take(50).collect::<String>();
        let name = if !tight(&normalize(&title)).is_empty() {
            if out.contains(&title) { format!("{title} (pole {})", i + 1) } else { title }
        } else if items::name(item).contains("glass_pane") && items::lore(item).is_empty() {
            continue;
        } else {
            // Nazwa jest obrazkiem z paczki zasobow.
            format!("pole {}", i + 1)
        };
        out.push(name);
    }
    out
}

/// Najwyzej tyle liter roznicy, ile wyglada na literowke. Cyfry musza sie zgadzac: BoxPvP 1 to nie BoxPvP 2.
fn typo(a: &str, b: &str) -> bool {
    let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
    let (a, b, same) = (a.as_bytes(), b.as_bytes(), digits(a) == digits(b));
    if !same || a.len() < 5 || a.len().abs_diff(b.len()) > 2 {
        return false;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let change = corner + (x != y) as usize;
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()] <= if a.len() >= 8 { 2 } else { 1 }
}

/// Jak dobrze przedmiot z menu pasuje do szukanego trybu.
fn fits(item: &Val, wanted: &str) -> Option<u8> {
    let label = items::label(item);
    let (short, name) = (tight(wanted), tight(&label));
    let words = |text: &str| wanted.split(' ').all(|w| text.contains(w));
    if !short.is_empty() && name == short || label == wanted {
        Some(6)
    } else if label.contains(wanted) || !short.is_empty() && name.contains(&short) {
        Some(5)
    } else if words(&label) {
        Some(4)
    } else if typo(&short, &name) {
        Some(3)
    } else if words(&format!("{label} {}", items::lore(item))) {
        Some(2)
    } else {
        (name.len() >= 4 && short.contains(&name)).then_some(1)
    }
}

#[derive(Debug, PartialEq)]
pub enum Answer {
    Command(String),
    Custom(String, Value),
}

/// Co wyslac po wpisaniu hasla i kliknieciu przycisku. None, gdy to nie jest okienko logowania.
pub fn answer_dialog(d: &Value, password: &str) -> Option<Answer> {
    if password.is_empty() {
        return None;
    }
    let all: Vec<&Value> = d["inputs"].as_array().into_iter().flatten().collect();
    let inputs: Vec<&Value> = all.iter().copied().filter(|i| i["type"].as_str().is_some_and(|t| t.ends_with("text"))).collect();
    let list = d["actions"].as_array().into_iter().flatten();
    let buttons: Vec<&Value> = [&d["yes"], &d["action"]].into_iter().chain(list).chain([&d["no"]]).filter(|b| !b["label"].is_null()).collect();
    let body: Vec<&Value> = match &d["body"] {
        Value::Array(a) => a.iter().collect(),
        b => vec![b],
    };
    let mut words = plain(&d["title"]);
    for v in body.iter().map(|b| &b["contents"]).chain(inputs.iter().chain(&buttons).map(|i| &i["label"])) {
        words += " ";
        words += &plain(v);
    }
    if inputs.is_empty() || !has(&normalize(&words), &LOGIN_WORDS) {
        return None;
    }
    let button = buttons.iter().find(|b| {
        let t = normalize(&plain(&b["label"]));
        (t == "ok" || has(&t, &SUBMIT)) && !has(&t, &REFUSE)
    })?;
    let secret = |i: &Value| has(&normalize(&format!("{} {}", i["key"].as_str().unwrap_or(""), plain(&i["label"]))), &PASSWORD_FIELD);
    let any = inputs.iter().any(|i| secret(i));
    let mut values = Map::new();
    for i in &all {
        let initial = match &i["initial"] {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            v => v.to_string(),
        };
        values.insert(i["key"].as_str()?.to_owned(), initial.into());
    }
    for (n, i) in inputs.iter().enumerate() {
        if if any { secret(i) } else { n == 0 } {
            values.insert(i["key"].as_str()?.to_owned(), password.into());
        }
    }
    let action = &button["action"];
    let kind = action["type"].as_str()?;
    if kind.ends_with("dynamic/run_command") {
        let mut command = action["template"].as_str()?.to_owned();
        while let Some(from) = command.find("$(") {
            let to = from + command[from..].find(')')?;
            let value = values.get(&command[from + 2..to]).and_then(Value::as_str).unwrap_or("").replace("$(", "");
            command.replace_range(from..=to, &value);
        }
        Some(Answer::Command(command.trim_start_matches('/').to_owned()))
    } else if kind.ends_with("dynamic/custom") {
        let mut payload = action["additions"].as_object().cloned().unwrap_or_default();
        payload.extend(values);
        Some(Answer::Custom(action["id"].as_str()?.to_owned(), payload.into()))
    } else {
        None
    }
}

fn custom_click(phase: Phase, id: &str, payload: &Value) -> Vec<u8> {
    let data = nbt::network(payload);
    let mut out = Vec::new();
    put_varint(&mut out, id_of(phase, Dir::Server, "custom_click_action"));
    put_string(&mut out, id);
    put_varint(&mut out, data.len() as i32);
    out.extend(data);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GAME;
    use crate::state::Window;
    use crate::store::{AccountCfg, Store};
    use std::sync::{Arc, mpsc::channel};

    fn item(name: &str, label: &str) -> Val {
        let id = *GAME.items.iter().find(|(_, i)| i.name == name).unwrap().0;
        let name = map! { "type" => "custom_name", "data" => nbt::network(&Value::String(label.into())) };
        map! { "itemCount" => 1, "itemId" => id, "addedComponentCount" => 1, "removedComponentCount" => 0, "components" => vec![name] }
    }

    fn core(cfg: AccountCfg) -> Core {
        let dir = std::env::temp_dir().join(format!("konta-lobby-{}-{}", std::process::id(), cfg.password));
        let store = Arc::new(Store::open(&dir, None).unwrap());
        std::fs::remove_dir_all(dir).unwrap();
        let mut c = Core::new(cfg, store, Arc::default(), channel().0, Arc::new(|| {}));
        c.state.inventory.slots = vec![Val::Null; 46];
        c
    }

    fn log(c: &Core) -> Vec<String> {
        c.shared.lines.lock().unwrap().iter().map(|l| l.text.clone()).collect()
    }

    #[test]
    fn wybiera_wlasciwy_tryb() {
        let mut c = core(AccountCfg { password: "a".into(), mode: "EARTH SMP".into(), ..Default::default() });
        c.state.inventory.slots[40] = item("compass", "§aWybór trybu");
        c.lobby_tick();
        assert!(c.lobby.busy);
        // Swieze lobby dostaje chwile na wczytanie.
        assert_eq!(c.state.held, 0);
        (0..30).for_each(|_| c.lobby_tick());
        assert_eq!(c.state.held, 4);
        // Menu: 9 pol i ekwipunek pod nimi.
        let menu = |slot: usize, it: Val| {
            let mut w = Window::default();
            (w.filled, w.size) = (true, 9);
            w.bag.slots = vec![Val::Null; 45];
            w.bag.slots[40] = item("compass", "§aWybór trybu");
            w.bag.slots[slot] = it;
            Some(w)
        };
        c.state.window = menu(1, item("stone", "ʙᴏxᴘᴠᴘ"));
        // Menu moze sie jeszcze wczytywac.
        (0..60).for_each(|_| c.lobby_tick());
        assert!(log(&c).is_empty() && c.state.window.is_some());
        (0..40).for_each(|_| c.lobby_tick());
        assert_eq!(log(&c), ["Lobby: w menu nie ma trybu „EARTH SMP”. Jest w nim: BOXPVP"]);
        assert_eq!(c.store.menu(&c.cfg.server), ["BOXPVP"]);
        c.state.window = menu(2, item("grass_block", "§2ᴇᴀʀᴛʜsᴍᴘ"));
        (0..60).for_each(|_| c.lobby_tick());
        assert_eq!(log(&c)[1], "Lobby: wybieram EARTH SMP");
        c.state.window = None;
        // Kilof znaczy, ze konto jest juz na wlasciwym trybie.
        c.state.inventory.slots[36] = item("iron_pickaxe", "Kilof");
        c.lobby_tick();
        assert!(!c.lobby.busy);
    }

    #[test]
    fn najlepszy_tryb_z_podobnych() {
        let score = |label: &str| fits(&item("stone", label), "earth smp");
        assert_eq!((score("§aEARTH SMP"), score("EARTH SMP 2"), score("SMP (Earth)"), score("BoxPvP")), (Some(6), Some(5), Some(4), None));
    }

    #[test]
    fn literowki_i_ozdobne_litery() {
        let score = |label: &str, wanted: &str| fits(&item("stone", label), &normalize(wanted));
        assert_eq!(score("EARTH SMP", "earht smp"), Some(3));
        assert_eq!(score("BoxPvP 2", "BoxPvP 1"), None);
        assert_eq!(normalize("🅴🅰🆁🆃🅷 🇸🇲🇵"), "earth smp");
        assert_eq!(score("ғᴀᴋᴄᴊᴇ", "Frakcje"), Some(3));
        assert_eq!(score("EARTH", "Earth SMP"), Some(1));
        assert_eq!(score("SkyBlock", "Earth SMP"), None);
    }

    #[test]
    fn drugie_menu_i_nazwy_obrazki() {
        let mut c = core(AccountCfg { password: "e".into(), mode: "EARTH SMP".into(), server: "Serwer.pl".into(), ..Default::default() });
        c.state.inventory.slots[40] = item("compass", "§aWybór trybu");
        let menu = |id: i64, list: &[(usize, &str)]| {
            let mut w = Window::default();
            (w.id, w.filled, w.size) = (id, true, 9);
            w.bag.slots = vec![Val::Null; 45];
            w.bag.slots[40] = item("compass", "§aWybór trybu");
            list.iter().for_each(|(i, n)| w.bag.slots[*i] = item("stone", n));
            Some(w)
        };
        let first = [(1, "» BoxPvP «"), (2, "» EARTH SMP «"), (3, "\u{e001}")];
        let second = [(1, "Kanał 1"), (2, "Kanał 1"), (3, "Kanał 2")];
        (0..62).for_each(|_| c.lobby_tick());
        c.state.window = menu(1, &first);
        (0..31).for_each(|_| c.lobby_tick());
        assert_eq!(log(&c), ["Lobby: wybieram EARTH SMP"]);
        c.state.window = menu(2, &second);
        (0..45).for_each(|_| c.lobby_tick());
        assert!(log(&c)[1].starts_with("Lobby: po wybraniu „EARTH SMP” serwer otworzył drugie menu"));
        assert!(c.entry_problem().unwrap().contains("drugie menu"));
        let seen = ["BoxPvP", "EARTH SMP", "pole 4", "EARTH SMP → Kanał 1", "EARTH SMP → Kanał 1 (pole 3)", "EARTH SMP → Kanał 2"];
        assert_eq!(c.store.menu("serwer.pl"), seen);
        // Wybor z listy prowadzi przez oba menu.
        c.cfg.mode = seen[4].into();
        c.lobby.reset();
        (0..31).for_each(|_| c.lobby_tick());
        c.state.window = menu(3, &first);
        (0..35).for_each(|_| c.lobby_tick());
        assert_eq!(c.lobby.clicked, Some((3, 0)));
        c.state.window = menu(4, &second);
        (0..8).for_each(|_| c.lobby_tick());
        assert_eq!(c.lobby.clicked, Some((4, 1)));
        assert_eq!(find(&c.state.window.as_ref().unwrap().bag, "Kanał 1 (pole 3)"), Some(2));
        assert_eq!(find(&menu(5, &first).unwrap().bag, "pole 4"), Some(3));
    }

    /// Lobby z filmu: menu bez ekwipunku gracza albo przyslane po jednym polu, a obok przedmiot do innego menu.
    #[test]
    fn menu_przyslane_nietypowo() {
        let none = || map! { "itemCount" => 0 };
        let tile = |n: &str| map! { "itemCount" => 1, "itemId" => 1, "addedComponentCount" => 1, "removedComponentCount" => 0, "components" => item("stone", n).get("components").clone(), "removeComponents" => Vec::<Val>::new() };
        for whole in [true, false] {
            let mut c = core(AccountCfg { password: format!("m{whole}"), mode: "EARTH SMP".into(), ..Default::default() });
            c.state.inventory.slots[36] = item("compass", "§bWybór serwera");
            c.state.inventory.slots[40] = item("paper", "§eWybór Trybu");
            (0..31).for_each(|_| c.lobby_tick());
            assert_eq!(c.state.held, 4);
            let mut get = |name: &'static str, p: Val| {
                let raw = std::sync::Arc::new(crate::proto::encode(Phase::Play, Dir::Client, name, &p));
                c.state.observe(name, &raw).unwrap();
            };
            get("open_window", map! { "windowId" => 1, "inventoryType" => 2, "windowTitle" => nbt::network(&Value::String("WYBÓR TRYBU".into())) });
            if whole {
                let mut items: Vec<Val> = (0..27).map(|_| none()).collect();
                (items[12], items[14]) = (tile("ʙᴏxᴘᴠᴘ"), tile("ᴇᴀʀᴛʜ ꜱᴍᴘ"));
                get("window_items", map! { "windowId" => 1, "stateId" => 1, "items" => items, "carriedItem" => none() });
            } else {
                get("set_slot", map! { "windowId" => 1, "stateId" => 1, "slot" => 12, "item" => tile("ʙᴏxᴘᴠᴘ") });
                get("set_slot", map! { "windowId" => 1, "stateId" => 1, "slot" => 14, "item" => tile("ᴇᴀʀᴛʜ ꜱᴍᴘ") });
            }
            assert_eq!(find(&c.state.window.as_ref().unwrap().bag, "EARTH SMP"), Some(14));
            assert_eq!(c.selector(), Some(4));
            (0..31).for_each(|_| c.lobby_tick());
            assert_eq!(log(&c), ["Lobby: wybieram EARTH SMP"]);
            assert_eq!(c.store.menu(&c.cfg.server), ["BOXPVP", "EARTH SMP"]);
        }
    }

    #[test]
    fn login_tylko_na_prosbe_i_najwyzej_dwa_razy() {
        let mut c = core(AccountCfg { password: "tajne".into(), ..Default::default() });
        c.ready = true;
        c.out_phase = Phase::Play;
        c.lobby_message("Witaj na serwerze");
        (0..50).for_each(|_| c.lobby_tick());
        assert!(log(&c).is_empty());
        for _ in 0..4 {
            c.lobby_message("Zaloguj się: /login <hasło>");
            (0..50).for_each(|_| c.lobby_tick());
        }
        // Hasla nie ma w dzienniku.
        assert_eq!(log(&c), ["/login ***", "/login ***"]);
        // Konto premium nie loguje sie haslem, nawet gdy zostalo w ustawieniach.
        let mut c = core(AccountCfg { password: "stare".into(), premium: true, ..Default::default() });
        (c.ready, c.out_phase) = (true, Phase::Play);
        c.lobby_message("Zaloguj się: /login <hasło>");
        (0..50).for_each(|_| c.lobby_tick());
        assert!(log(&c).is_empty() && c.password().is_empty());
    }

    #[test]
    fn captcha_zatrzymuje_wszystko_i_niczego_nie_klika() {
        let mut c = core(AccountCfg { password: "c".into(), mode: "EARTH SMP".into(), ..Default::default() });
        c.state.inventory.slots[40] = item("compass", "§aWybór trybu");
        let title = Val::Bin(nbt::network(&Value::String("Kliknij niebieską wełnę".into())));
        let mut w = Window::default();
        (w.title, w.filled) = (title, true);
        c.state.window = Some(w);
        c.captcha_tick();
        c.lobby_tick();
        assert!(c.captcha.on && !c.lobby.busy && c.state.window.is_some());
        c.state.window = None;
        c.captcha_tick();
        c.lobby_tick();
        assert!(!c.captcha.on && c.lobby.busy);
        // Napis od serwera znika po udanej weryfikacji, a rozmowa graczy przy kopaniu nic nie znaczy.
        c.captcha_text("Wybierz slot z figurą: koło", false);
        c.captcha_tick();
        assert!(c.captcha.on);
        c.captcha_text("Weryfikacja przebiegła pomyślnie", true);
        c.captcha_tick();
        assert!(!c.captcha.on);
        c.state.inventory.slots[36] = item("iron_pickaxe", "Kilof");
        c.captcha_text("Ala: miał ktoś captcha?", true);
        c.captcha_tick();
        assert!(!c.captcha.on);
    }

    #[test]
    fn captcha_z_mapami_wokol_postaci() {
        let mut c = core(AccountCfg { password: "d".into(), dig: crate::store::MineCfg { on: true, ..Default::default() }, ..Default::default() });
        let packet = |name: &str, p: Val| Arc::new(crate::proto::encode(Phase::Play, Dir::Client, name, &p));
        let frame = |id: i64, x: f64| {
            packet("spawn_entity", map! {
                "entityId" => id, "objectUUID" => id as u128, "type" => 73, "x" => x, "y" => 0.0, "z" => 0.0,
                "velocity" => map! { "x" => 0.0, "y" => 0.0, "z" => 0.0 }, "pitch" => 0, "yaw" => 0, "headPitch" => 0, "objectData" => 0
            })
        };
        // Numer pakietu i numer mapy, reszta tresci jest dla nas niewazna.
        let mut map = Vec::new();
        put_varint(&mut map, id_of(Phase::Play, Dir::Client, "map"));
        put_varint(&mut map, 7);
        c.state.observe("map", &Arc::new(map)).unwrap();
        // Logo serwera z map daleko od postaci to nie captcha.
        c.state.observe("spawn_entity", &frame(5, 30.0)).unwrap();
        (0..60).for_each(|_| c.captcha_tick());
        assert!(!c.captcha.on);
        c.state.observe("spawn_entity", &frame(6, 2.0)).unwrap();
        (0..60).for_each(|_| c.captcha_tick());
        assert!(c.captcha.on);
        c.state.inventory.slots[36] = item("iron_pickaxe", "Kilof");
        c.captcha_tick();
        assert!(!c.captcha.on);
    }
}
