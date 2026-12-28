//! Zapisane konta i ustawienia.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::net::parse_proxy;

const LOST_PROXY: &str = "wpisz proxy jeszcze raz";

pub const FIRST_PORT: u16 = 25601;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FarmMode {
    #[default]
    Farma,
    Sprzedaz,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct FarmCfg {
    pub on: bool,
    pub mode: FarmMode,
    pub turbo: bool,
    pub delay: u32,
    pub eat: bool,
    pub hunger: i64,
    /// 0 nic, 1 komenda, 2 nozyce z zelaza
    pub repair: u8,
    pub repair_command: String,
    pub dump: bool,
    pub dump_cycles: u32,
    pub restock: bool,
    pub apples_right: bool,
    pub sell_along: bool,
    pub sell_command: String,
    pub sell_on_sale: bool,
    pub sell_retry: u32,
    pub merge: bool,
    pub pause_every: u32,
    pub pause_seconds: u32,
    /// Np. /home farma: gdy konto po wejsciu albo smierci stoi gdzie indziej.
    pub home_command: String,
}

impl Default for FarmCfg {
    fn default() -> Self {
        FarmCfg {
            on: false,
            mode: FarmMode::Farma,
            turbo: true,
            delay: 2,
            eat: true,
            hunger: 14,
            repair: 1,
            repair_command: "/repair".into(),
            dump: false,
            dump_cycles: 1000,
            restock: false,
            apples_right: true,
            sell_along: false,
            sell_command: "/ah wystaw 4500".into(),
            sell_on_sale: true,
            sell_retry: 15,
            merge: true,
            pause_every: 0,
            pause_seconds: 0,
            home_command: String::new(),
        }
    }
}

impl FarmCfg {
    /// Ile lisci na sekunde powinno wychodzic przy tych ustawieniach: tyle samo krokow ma mod w grze.
    pub fn leaves_per_second(&self) -> f64 {
        20.0 / (self.delay * if self.turbo { 2 } else { 4 }) as f64
    }

    pub fn fix(&mut self) {
        self.delay = self.delay.clamp(1, 40);
        self.hunger = self.hunger.clamp(1, 19);
        self.repair = self.repair.min(2);
        self.dump_cycles = self.dump_cycles.clamp(10, 100_000);
        self.sell_retry = self.sell_retry.clamp(5, 600);
        self.pause_every = self.pause_every.min(100_000);
        self.pause_seconds = self.pause_seconds.min(3600);
        for c in [&mut self.repair_command, &mut self.sell_command, &mut self.home_command] {
            *c = c.trim().chars().take(100).collect();
        }
    }
}

/// Gdzie stoi postac przy farmieniu i dokad patrzy.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aim {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f64,
    pub pitch: f64,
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
    pub farm: FarmCfg,
    pub aim: Option<Aim>,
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
            farm: FarmCfg::default(),
            aim: None,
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
    data.accounts.iter_mut().for_each(|a| a.farm.fix());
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
        c.farm.fix();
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
                (c.port, c.aim) = (old.port, old.aim);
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
