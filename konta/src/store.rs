//! Zapisane konta i ustawienia.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::net::parse_proxy;
use crate::ore::{KINDS, Ore, block_id};

const LOST_PROXY: &str = "wpisz proxy jeszcze raz";

pub const FIRST_PORT: u16 = 25601;

/// Skad brac wysokosc tunelu.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Height {
    /// Najlepsza dla zaznaczonych rud.
    #[default]
    Auto,
    Own,
    /// Ta, na ktorej konto zaczelo kopac.
    Start,
}

/// W ktora strone zaczac tunel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    /// Tam, gdzie patrzy postac.
    #[default]
    Look,
    South,
    West,
    North,
    East,
}

pub type Spot = (i32, i32, i32);

/// Te same ustawienia i wartosci poczatkowe co w modzie AutoMiner 2.7.4.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct MineCfg {
    pub on: bool,
    pub ores: Vec<Ore>,
    /// Dowolne inne bloki, np. ancient_debris.
    pub blocks: Vec<String>,
    /// Z ilu blokow konto podchodzi do rudy.
    pub reach: u32,
    pub height: Height,
    pub y: i32,
    pub way: Way,
    pub avoid: bool,
    pub sprint: bool,
    pub collect: bool,
    pub eat: bool,
    pub hunger: i64,
    pub repair: bool,
    /// Naprawia, gdy kilofowi zostalo tyle wytrzymalosci.
    pub repair_left: i64,
    pub repair_command: String,
    pub sell: bool,
    pub stash: bool,
    pub stash_stacks: usize,
    /// Numer domu z menu /home, przy ktorym stoi skrzynka. 0: zamiast domu jest komenda.
    pub base_home: u8,
    pub base_command: String,
    /// Numer domu, w ktorym konto zapisuje kopalnie.
    pub mine_home: u8,
    /// Zapisuje kopalnie od razu po wlaczeniu kopania, a nie dopiero przed kursem do bazy.
    pub save_home: bool,
    pub chest: Option<Spot>,
    /// Szyb, ktorym w bazie zjezdza sie do skrzynki: x i z.
    pub shaft: Option<(i32, i32)>,
    pub leave_full: bool,
    pub leave_player: bool,
    pub player_radius: u32,
    /// Pomija postacie, ktorych nie ma na liscie graczy.
    pub only_listed: bool,
    pub leave_health: bool,
    pub hearts: f64,
    /// Ochrona dziala tylko przy kopaniu.
    pub only_mining: bool,
    /// Np. /home kopalnia: gdy konto po smierci albo wejsciu stoi gdzie indziej.
    pub home_command: String,
}

impl Default for MineCfg {
    fn default() -> Self {
        MineCfg {
            on: false,
            ores: vec![Ore::Diamond],
            blocks: Vec::new(),
            reach: 5,
            height: Height::Auto,
            y: -54,
            way: Way::Look,
            avoid: true,
            sprint: true,
            collect: true,
            eat: true,
            hunger: 14,
            repair: true,
            repair_left: 50,
            repair_command: "/repair".into(),
            sell: true,
            stash: true,
            stash_stacks: 8,
            base_home: 3,
            base_command: "/p dom".into(),
            mine_home: 5,
            save_home: true,
            chest: None,
            shaft: None,
            leave_full: true,
            leave_player: true,
            player_radius: 50,
            only_listed: false,
            leave_health: true,
            hearts: 4.0,
            only_mining: true,
            home_command: String::new(),
        }
    }
}

impl MineCfg {
    pub fn fix(&mut self) {
        let mut seen = Vec::new();
        self.ores.retain(|o| !seen.contains(o) && { seen.push(*o); true });
        self.blocks = self.blocks.iter().filter_map(|b| block_id(b)).collect();
        self.blocks.sort();
        self.blocks.dedup();
        self.reach = self.reach.clamp(1, 8);
        self.y = self.y.clamp(-59, 250);
        self.hunger = self.hunger.clamp(2, 19);
        self.repair_left = self.repair_left.clamp(5, 300);
        self.stash_stacks = self.stash_stacks.clamp(1, 27);
        self.base_home = self.base_home.min(27);
        self.mine_home = self.mine_home.clamp(1, 27);
        // Zapis kopalni nie moze nadpisac domu przy skrzynce.
        if self.mine_home == self.base_home {
            self.mine_home = if self.base_home == 5 { 4 } else { 5 };
        }
        self.player_radius = self.player_radius.clamp(10, 128);
        self.hearts = if self.hearts.is_finite() { ((self.hearts * 2.0).round() / 2.0).clamp(1.0, 10.0) } else { 4.0 };
        for (c, empty) in [(&mut self.repair_command, "/repair"), (&mut self.base_command, "/p dom"), (&mut self.home_command, "")] {
            let t: String = c.trim().trim_start_matches('/').trim().chars().take(100).collect();
            *c = if t.is_empty() { empty.into() } else { format!("/{t}") };
        }
    }

    /// Rodzaj w statystykach, jesli ten blok jest zaznaczony.
    pub fn wants_block(&self, name: &str) -> Option<usize> {
        let ore = Ore::of_block(name).filter(|o| self.ores.contains(o));
        ore.map(|o| o as usize).or_else(|| self.blocks.iter().any(|b| b == name).then_some(KINDS - 1))
    }

    pub fn wants_item(&self, name: &str) -> Option<usize> {
        let ore = Ore::of_item(name).filter(|o| self.ores.contains(o));
        ore.map(|o| o as usize).or_else(|| self.blocks.iter().any(|b| b == name).then_some(KINDS - 1))
    }
}

/// Gdzie konto ostatnio kopalo. Ma przezyc lobby, rozlaczenie i zamkniecie programu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mine {
    pub world: String,
    pub at: Spot,
    /// Wysokosc, na ktorej zaczelo.
    pub start_y: i32,
    pub way: usize,
    /// Kopalnia jest zapisana w domu na serwerze.
    #[serde(default)]
    pub home: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountCfg {
    pub id: String,
    pub port: u16,
    /// Konto premium loguje sie przez Microsoft, zwykle ma tylko nick.
    pub premium: bool,
    pub nick: String,
    pub server: String,
    pub proxy: String,
    pub password: String,
    pub mode: String,
    pub respawn: bool,
    pub reconnect: bool,
    /// Klucz do odnawiania logowania Microsoft.
    pub token: String,
    pub dig: MineCfg,
    pub mine: Option<Mine>,
}

impl Default for AccountCfg {
    fn default() -> Self {
        AccountCfg {
            id: String::new(),
            port: 0,
            premium: false,
            nick: String::new(),
            server: String::new(),
            proxy: String::new(),
            password: String::new(),
            mode: String::new(),
            respawn: true,
            reconnect: true,
            token: String::new(),
            dig: MineCfg::default(),
            mine: None,
        }
    }
}

/// Zapamietany sposob uruchomienia Minecrafta.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SavedGame {
    pub exe: String,
    pub args: Vec<String>,
    pub dir: Option<String>,
    #[serde(default)]
    pub version: String,
}

/// Oddziela kolejne menu w nazwie trybu, np. "EARTH SMP → Kanal 1".
pub const STEP: &str = " → ";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub accounts: Vec<AccountCfg>,
    pub game: Option<SavedGame>,
    /// Pamiec dla okna Minecrafta w MB.
    pub ram: u32,
    pub updates: bool,
    /// Co dalo sie wybrac w lobby danego serwera.
    pub menus: BTreeMap<String, Vec<String>>,
    /// Plik programu, do ktorego prowadzi skrot na pulpicie. Pusty: skrotu jeszcze nie bylo.
    pub shortcut: String,
}

impl Default for Data {
    fn default() -> Self {
        Data { accounts: Vec::new(), game: None, ram: 2048, updates: true, menus: BTreeMap::new(), shortcut: String::new() }
    }
}

pub struct Store {
    file: PathBuf,
    data: Mutex<Data>,
    problem: Mutex<Option<String>>,
    pub notice: Option<String>,
}

fn read(file: &Path) -> Result<Data, String> {
    let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
    let mut data: Data = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    data.accounts.retain(|a| !a.id.is_empty());
    data.accounts.iter_mut().for_each(|a| a.dig.fix());
    data.ram = data.ram.max(2048);
    Ok(data)
}

impl Store {
    /// `old`: plik z kontami z poprzedniej wersji, wczytywany tylko przy pierwszym uruchomieniu.
    pub fn open(dir: &Path, old: Option<&Path>) -> Result<Store, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("Nie można utworzyć folderu {}: {e}", dir.display()))?;
        let file = dir.join("konta.json");
        let mut notice = None;
        let mut data = Data::default();
        if file.exists() {
            match read(&file) {
                Ok(d) => data = d,
                Err(e) => {
                    let copy = dir.join("konta.json.uszkodzony");
                    std::fs::rename(&file, &copy).map_err(|e| format!("Nie można odczytać {}: {e}", file.display()))?;
                    notice = Some(format!("Plik z kontami był uszkodzony ({e}). Stara wersja leży w {}", copy.display()));
                }
            }
        } else if let Some(d) = old.and_then(|o| read(o).ok()) {
            notice = Some(format!("Wczytano konta z poprzedniej wersji: {}", d.accounts.len()));
            data = d;
        }
        let mut lost = false;
        for a in &mut data.accounts {
            // Bez proxy konto pokazaloby serwerowi prawdziwe IP, dlatego zamiast pustego pola
            // zostaje tekst, z ktorym polaczenie sie nie uda.
            for (s, instead) in [(&mut a.password, ""), (&mut a.proxy, LOST_PROXY), (&mut a.token, "")] {
                *s = secret::show(s).unwrap_or_else(|| {
                    lost = true;
                    instead.to_owned()
                });
            }
        }
        if lost {
            notice = Some("Hasła i proxy zapisano na innym komputerze lub koncie Windows. Wpisz je jeszcze raz w Ustawieniach".into());
        }
        let store = Store { file, data: Mutex::new(data), problem: Mutex::default(), notice };
        // Konta z poprzedniej wersji od razu trafiaja na nowe miejsce, a sekrety pod szyfr.
        store.change(|_| ());
        Ok(store)
    }

    pub fn data(&self) -> Data {
        self.data.lock().unwrap().clone()
    }

    pub fn change<T>(&self, f: impl FnOnce(&mut Data) -> T) -> T {
        let mut data = self.data.lock().unwrap();
        let out = f(&mut data);
        *self.problem.lock().unwrap() = self.save(&data).err().map(|e| format!("Nie udało się zapisać ustawień: {e}. Sprawdź wolne miejsce na dysku i folder {}", self.dir().display()));
        out
    }

    /// Powod, dla ktorego ostatni zapis sie nie udal. Kazdy oddaje tylko raz.
    pub fn problem(&self) -> Option<String> {
        self.problem.lock().unwrap().take()
    }

    pub fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    fn save(&self, data: &Data) -> std::io::Result<()> {
        let mut data = data.clone();
        for a in &mut data.accounts {
            for s in [&mut a.password, &mut a.proxy, &mut a.token] {
                *s = secret::hide(s);
            }
        }
        let temp = self.file.with_extension("tmp");
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        let mut f = open.open(&temp)?;
        std::io::Write::write_all(&mut f, &serde_json::to_vec_pretty(&data)?)?;
        f.sync_all()?;
        std::fs::rename(temp, &self.file)
    }

    pub fn account(&self, id: &str) -> Option<AccountCfg> {
        self.data.lock().unwrap().accounts.iter().find(|a| a.id == id).cloned()
    }

    pub fn update(&self, id: &str, f: impl FnOnce(&mut AccountCfg)) {
        self.change(|d| d.accounts.iter_mut().find(|a| a.id == id).map(f));
    }

    /// Tryby widziane w lobby serwera. Wspolne dla wszystkich kont, ktore na nim graja.
    pub fn menu(&self, server: &str) -> Vec<String> {
        self.data.lock().unwrap().menus.get(&server.trim().to_lowercase()).cloned().unwrap_or_default()
    }

    /// Dopisuje menu, a dawne wpisy z tego samego menu zastepuje.
    pub fn learn(&self, server: &str, before: &str, names: &[String]) {
        let old = self.menu(server);
        let deep = |m: &str| m.rsplit_once(STEP).map_or("", |(b, _)| b).to_owned();
        let new: Vec<String> = names.iter().map(|n| if before.is_empty() { n.clone() } else { format!("{before}{STEP}{n}") }).collect();
        let mut all: Vec<String> = old.iter().filter(|m| deep(m) != before).cloned().chain(new).take(80).collect();
        all.sort_by_key(|m| m.contains(STEP));
        if all != old {
            self.change(|d| d.menus.insert(server.trim().to_lowercase(), all));
        }
    }

    /// Sprawdza dane z formularza i zapisuje konto. Puste id znaczy nowe konto.
    pub fn put(&self, mut c: AccountCfg) -> Result<AccountCfg, String> {
        for s in [&mut c.nick, &mut c.server, &mut c.proxy, &mut c.mode] {
            *s = s.trim().to_owned();
        }
        if c.premium && c.token.is_empty() {
            return Err("Najpierw zaloguj konto premium przez Microsoft".into());
        }
        if !(3..=16).contains(&c.nick.len()) || !c.nick.chars().all(|x| x.is_ascii_alphanumeric() || x == '_') {
            return Err("Nick ma od 3 do 16 znaków: litery bez polskich znaków, cyfry i _".into());
        }
        let (host, port) = c.server.split_once(':').unwrap_or((&c.server, "25565"));
        let bad = |x: char| x.is_whitespace() || "/:@".contains(x);
        if host.is_empty() || host.contains(bad) || !port.parse::<u16>().is_ok_and(|p| p > 0) {
            return Err("Wpisz adres serwera, np. serwer.pl albo serwer.pl:25565".into());
        }
        parse_proxy(&c.proxy).map_err(|e| e.msg)?;
        if c.password.contains(char::is_whitespace) {
            return Err("Hasło nie może mieć spacji".into());
        }
        c.dig.fix();
        let same = |a: &AccountCfg| a.id != c.id && a.nick.eq_ignore_ascii_case(&c.nick) && a.server == c.server;
        if self.data.lock().unwrap().accounts.iter().any(same) {
            return Err("To konto jest już na liście".into());
        }
        self.change(|d| {
            if c.id.is_empty() {
                c.id = (1..).map(|i| format!("k{i}")).find(|id| d.accounts.iter().all(|a| a.id != *id)).unwrap();
                c.port = (FIRST_PORT..).find(|p| d.accounts.iter().all(|a| a.port != *p)).unwrap_or(FIRST_PORT);
                d.accounts.push(c.clone());
            } else {
                let old = d.accounts.iter_mut().find(|a| a.id == c.id).ok_or("Nie ma już takiego konta")?;
                (c.port, c.mine) = (old.port, old.mine.take());
                *old = c.clone();
            }
            Ok(c)
        })
    }
}

/// Hasla, proxy i klucze logowania szyfruje Windows: odczyta je tylko ten sam uzytkownik na tym komputerze.
#[cfg(windows)]
mod secret {
    use base64::prelude::*;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::*;

    fn run(data: &[u8], hide: bool) -> Option<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: wejscie zyje do konca wywolania, a wynik kopiujemy przed zwolnieniem.
        unsafe {
            let ok = if hide {
                CryptProtectData(&input, null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            };
            if ok == 0 {
                return None;
            }
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(out.pbData as _);
            Some(v)
        }
    }

    pub fn hide(s: &str) -> String {
        if s.is_empty() {
            return String::new();
        }
        run(s.as_bytes(), true).map_or_else(|| s.to_owned(), |v| format!("dpapi:{}", BASE64_STANDARD.encode(v)))
    }

    pub fn show(s: &str) -> Option<String> {
        match s.strip_prefix("dpapi:") {
            Some(b) => String::from_utf8(run(&BASE64_STANDARD.decode(b).ok()?, false)?).ok(),
            None => Some(s.to_owned()),
        }
    }
}

#[cfg(not(windows))]
mod secret {
    pub fn hide(s: &str) -> String {
        s.to_owned()
    }

    pub fn show(s: &str) -> Option<String> {
        (!s.starts_with("dpapi:")).then(|| s.to_owned())
    }
}
