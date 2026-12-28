//! Otwieranie konta w zwyklym oknie gry. Aplikacja nie zna Twojego launchera, wiec raz
//! podglada, jak uruchomil on Minecrafta, i potem robi to samo z adresem wybranego konta.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::store::{FarmCfg, SavedGame};

struct Java {
    exe: Option<PathBuf>,
    args: Vec<String>,
    cwd: Option<PathBuf>,
}

fn java_processes() -> Vec<Java> {
    let mut s = System::new();
    let want = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always).with_cwd(UpdateKind::Always).without_tasks();
    s.refresh_processes_specifics(ProcessesToUpdate::All, true, want);
    s.processes()
        .values()
        .filter(|p| p.name().to_string_lossy().to_lowercase().starts_with("java"))
        .map(|p| Java {
            exe: p.exe().map(Path::to_owned),
            args: p.cmd().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect(),
            cwd: p.cwd().map(Path::to_owned),
        })
        .collect()
}

/// Niektore launchery przekazuja argumenty w pliku: java @plik.
pub fn expand(args: Vec<String>, cwd: Option<&Path>) -> Vec<String> {
    args.into_iter()
        .flat_map(|arg| {
            let file = arg.strip_prefix('@').filter(|f| !f.is_empty() && !f.starts_with('@'));
            let text = file.and_then(|f| std::fs::read_to_string(cwd.unwrap_or(Path::new(".")).join(f)).ok());
            text.map_or_else(|| vec![arg.clone()], |t| split_file(&t))
        })
        .collect()
}

fn split_file(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let mut arg = String::new();
        let mut quote = None;
        while let Some(&c) = chars.peek() {
            if quote.is_none() && c.is_whitespace() {
                break;
            }
            chars.next();
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some(_), '\\') => arg.extend(chars.next()),
                (None, '"' | '\'') => quote = Some(c),
                _ => arg.push(c),
            }
        }
        out.push(arg);
    }
    out
}

/// Zostawia tylko to, czego trzeba do startu gry. Klucz logowania Microsoft nie jest nigdzie zapisywany.
pub fn sanitize(args: &[String]) -> Vec<String> {
    const DROP: [&str; 11] = [
        "--accessToken", "--xuid", "--clientId", "--userProperties", "--profileProperties", "--server", "--port",
        "--quickPlayPath", "--quickPlaySingleplayer", "--quickPlayMultiplayer", "--quickPlayRealms",
    ];
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if std::mem::take(&mut skip) {
            continue;
        }
        let (name, value) = a.split_once('=').map_or((a.as_str(), None), |(n, v)| (n, Some(v)));
        if DROP.contains(&name) {
            skip = value.is_none();
        } else {
            out.push(a.clone());
        }
    }
    out.extend(["--accessToken".into(), "0".into()]);
    out
}

fn option(args: &[String], name: &str) -> Option<String> {
    let at = args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    at.or_else(|| args.iter().find_map(|a| a.strip_prefix(name)?.strip_prefix('=').map(str::to_owned)))
}

/// Zapamietuje Minecrafta, ktory jest teraz wlaczony.
pub fn capture() -> Result<SavedGame, String> {
    let mut all = java_processes();
    all.iter_mut().for_each(|j| j.args = expand(std::mem::take(&mut j.args), j.cwd.as_deref()));
    let Some(game) = all.iter().find(|j| option(&j.args, "--gameDir").is_some() || option(&j.args, "--accessToken").is_some()) else {
        return Err(if all.is_empty() {
            "Nie widzę włączonego Minecrafta. Włącz go w swoim launcherze i poczekaj na ekran główny"
        } else {
            "Java działa, ale launcher ukrywa sposób uruchomienia gry. Wchodź na konto adresem podanym obok niego"
        }
        .into());
    };
    let exe = game.exe.as_ref().ok_or("Nie mogę odczytać, gdzie jest Java. Uruchom aplikację tak samo jak launcher (nie jako administrator)")?;
    let dir = option(&game.args, "--gameDir").map(PathBuf::from).filter(|d| d.is_absolute()).or_else(|| game.cwd.clone());
    Ok(SavedGame {
        exe: exe.to_string_lossy().into_owned(),
        args: sanitize(&game.args),
        dir: dir.map(|d| d.to_string_lossy().into_owned()),
        version: option(&game.args, "--version").unwrap_or_default(),
    })
}

/// Mod Apple Bot w oknie gry ma wlasny plik ustawien. Dostaje z aplikacji szybkosc farmienia, reszta zostaje, jak byla.
pub fn apple_bot(game: &SavedGame, farm: &FarmCfg) {
    let Some(dir) = game.dir.as_ref().map(Path::new) else { return };
    let file = dir.join("config/BK-Mods/BK-Apple/config.json");
    let installed = || std::fs::read_dir(dir.join("mods")).is_ok_and(|l| l.flatten().any(|f| f.file_name().to_string_lossy().to_lowercase().contains("applebot")));
    let mut all = match std::fs::read_to_string(&file) {
        Ok(text) => match serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text) {
            Ok(all) => all,
            Err(_) => return,
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && installed() => Default::default(),
        Err(_) => return,
    };
    all.insert("tickDelay".into(), farm.delay.min(20).into());
    all.insert("turboMode".into(), farm.turbo.into());
    // Bez tego pliku gra tez dziala, wiec blad zapisu nie moze zatrzymac otwierania.
    let _ = std::fs::create_dir_all(file.parent().unwrap_or(dir));
    let _ = serde_json::to_vec_pretty(&all).map(|text| std::fs::write(&file, text));
}

/// Podmienia ilosc pamieci. Ustawienia Javy musza stac przed nazwa programu.
pub fn with_memory(args: &[String], mb: u32) -> Vec<String> {
    let mut out = vec![format!("-Xmx{mb}M")];
    out.extend(args.iter().filter(|a| !a.starts_with("-Xmx") && !a.starts_with("-Xms") && !a.starts_with("-XX:MaxHeapSize") && !a.starts_with("-XX:MaxRAMPercentage")).cloned());
    out
}

/// Uruchamia gre od razu na wskazanym porcie. Blad, jesli gra zamknie sie w pierwszych sekundach.
pub fn open(game: &SavedGame, port: u16, ram: u32) -> Result<(), String> {
    if !Path::new(&game.exe).exists() {
        return Err("Nie ma już Javy, której używał launcher. Zapamiętaj grę jeszcze raz".into());
    }
    let mut c = Command::new(&game.exe);
    c.args(with_memory(&game.args, ram)).args(["--quickPlayMultiplayer", &format!("127.0.0.1:{port}")]);
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = game.dir.as_ref().filter(|d| Path::new(d).is_dir()) {
        c.current_dir(dir);
    }
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000); // bez okna konsoli
    let mut child = c.spawn().map_err(|e| format!("Gra się nie uruchomiła: {e}"))?;
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        if let Ok(Some(code)) = child.try_wait() {
            return Err(format!("Gra od razu się zamknęła ({code}). Zapamiętaj ją jeszcze raz"));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    // Na Linuksie ktos musi odebrac kod zakonczenia, inaczej zostalby po grze martwy proces.
    std::thread::spawn(move || child.wait());
    Ok(())
}
