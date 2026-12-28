//! Droga z ekranu logowania na wlasciwy tryb: /login, okienko z haslem i wybor trybu w lobby.
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::engine::{Core, Kind};
use crate::items;
use crate::nbt;
use crate::proto::{Dir, Phase, Val, id_of, put_string, put_varint};
use crate::text::{has, normalize, plain};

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
}

impl LobbyData {
    pub fn reset(&mut self) {
        *self = LobbyData::default();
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
        let named = |i: &usize| self.state.item(*i).is_some_and(|it| has(&items::label(it), &SELECTOR));
        let compass = |i: &usize| self.state.item(*i).is_some_and(|it| items::name(it) == "compass");
        (0..9).find(named).or_else(|| (0..9).find(compass))
    }

    /// Probuje do skutku: konto ma trafic na swoj tryb takze wtedy, gdy ten akurat sie restartuje.
    fn choose_mode(&mut self) -> bool {
        let wanted = normalize(&self.cfg.mode);
        // Przed zalogowaniem serwer i tak nie przyjmie klikniec.
        if wanted.is_empty() || self.has_farm_items() || self.asked.is_some() {
            return false;
        }
        let found = self.state.window.as_ref().filter(|w| w.filled).and_then(|w| {
            let menu = w.bag.slots.len().saturating_sub(36);
            // Przy remisie wygrywa pierwszy przedmiot.
            (0..menu).rev().filter_map(|i| Some((fits(w.bag.get(i)?, &wanted)?, i))).max_by_key(|(score, _)| *score).map(|(_, i)| i)
        });
        let selector = self.selector();
        // Niektore serwery same otwieraja menu, bez przedmiotu w pasku.
        if selector.is_none() && found.is_none() {
            return false;
        }
        self.lobby.note = format!("Lobby: wybiera tryb {}", self.cfg.mode);
        let clock = self.lobby.clock;
        if clock < self.lobby.next {
            return true;
        }
        if let Some(slot) = found {
            self.click(slot, 0, 0);
            if self.lobby.picks % 10 == 0 {
                self.log(Kind::Info, format!("Lobby: wybieram {}", self.cfg.mode));
            }
            self.lobby.picks += 1;
            (self.lobby.waits, self.lobby.missed) = (None, 0);
            self.lobby.next = clock + if self.lobby.picks < 6 { 60 } else { 200 };
        } else if self.state.window.is_some() {
            if clock < *self.lobby.waits.get_or_insert(clock) + 40 {
                return true;
            }
            if self.lobby.missed == 0 {
                self.log(Kind::Info, format!("Lobby: w menu nie ma trybu „{}”", self.cfg.mode));
            }
            self.lobby.missed += 1;
            self.lobby.waits = None;
            self.close_window();
            self.lobby.next = clock + if self.lobby.missed < 6 { 20 } else { 200 };
        } else if let Some(selector) = selector {
            self.lobby.opens += 1;
            if self.lobby.opens % 3 == 0 {
                // Serwer mogl przegapic zmiane slotu.
                self.select((selector + 1) % 9);
            }
            self.select(selector);
            self.use_item();
            self.swing();
            self.lobby.waits = None;
            self.lobby.next = clock + 30;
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
    pub fn entry_problem(&self) -> Option<&'static str> {
        if self.asked.is_none() {
            let lobby = self.local.is_none() && !self.has_farm_items() && self.selector().is_some();
            return if lobby && self.cfg.farm.on && self.cfg.mode.is_empty() {
                Some("Konto stoi w lobby. Wpisz tryb do wybrania w Ustawieniach konta")
            } else {
                (lobby && self.lobby.missed >= 3).then_some("W menu lobby nie ma takiego trybu. Popraw jego nazwę w Ustawieniach konta")
            };
        }
        if self.password().is_empty() {
            Some("Serwer prosi o hasło. Wpisz je w Ustawieniach konta")
        } else {
            (self.lobby.logins >= 2).then_some("Serwer nie przyjął hasła. Popraw je w Ustawieniach konta")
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

/// Jak dobrze przedmiot z menu pasuje do szukanego trybu.
fn fits(item: &Val, wanted: &str) -> Option<u8> {
    let tight = |s: &str| s.chars().filter(char::is_ascii_alphanumeric).collect::<String>();
    let label = items::label(item);
    let (short, name) = (tight(wanted), tight(&label));
    if !short.is_empty() && name == short || label == wanted {
        Some(4)
    } else if label.contains(wanted) || !short.is_empty() && name.contains(&short) {
        Some(3)
    } else if wanted.split(' ').all(|w| label.contains(w)) {
        Some(2)
    } else {
        items::lore(item).contains(wanted).then_some(1)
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
        assert_eq!(c.state.held, 4);
        // Menu: 9 pol i ekwipunek pod nimi.
        let menu = |slot: usize, it: Val| {
            let mut w = Window::default();
            w.filled = true;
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
        assert_eq!(log(&c), ["Lobby: w menu nie ma trybu „EARTH SMP”"]);
        c.state.window = menu(2, item("grass_block", "§2ᴇᴀʀᴛʜsᴍᴘ"));
        (0..60).for_each(|_| c.lobby_tick());
        assert_eq!(log(&c)[1], "Lobby: wybieram EARTH SMP");
        c.state.window = None;
        // Nozyce znacza, ze konto jest juz na farmie.
        c.state.inventory.slots[36] = item("shears", "Nożyce");
        c.lobby_tick();
        assert!(!c.lobby.busy);
    }

    #[test]
    fn najlepszy_tryb_z_podobnych() {
        let score = |label: &str| fits(&item("stone", label), "earth smp");
        assert_eq!((score("§aEARTH SMP"), score("EARTH SMP 2"), score("SMP (Earth)"), score("BoxPvP")), (Some(4), Some(3), Some(2), None));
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
        // Napis od serwera znika po udanej weryfikacji, a rozmowa graczy przy farmieniu nic nie znaczy.
        c.captcha_text("Wybierz slot z figurą: koło", false);
        c.captcha_tick();
        assert!(c.captcha.on);
        c.captcha_text("Weryfikacja przebiegła pomyślnie", true);
        c.captcha_tick();
        assert!(!c.captcha.on);
        c.state.inventory.slots[36] = item("shears", "Nożyce");
        c.captcha_text("Ala: miał ktoś captcha?", true);
        c.captcha_tick();
        assert!(!c.captcha.on);
    }

    #[test]
    fn captcha_z_mapami_wokol_postaci() {
        let mut c = core(AccountCfg { password: "d".into(), farm: crate::store::FarmCfg { on: true, ..Default::default() }, ..Default::default() });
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
        c.state.inventory.slots[36] = item("shears", "Nożyce");
        c.captcha_tick();
        assert!(!c.captcha.on);
    }
}
