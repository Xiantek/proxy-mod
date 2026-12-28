//! Aktualizacje programu: opis najnowszej wersji i sam plik leza w folderze `download` repozytorium.
use std::path::{Path, PathBuf};

use ring::digest::{SHA256, digest};
use serde::Deserialize;

use crate::engine::reroute;
use crate::net::{Fail, Net, request};

const SOURCE: &str = "https://raw.githubusercontent.com/Xiantek/proxy-mod/HEAD/download/";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Tak nowa wersja jest uruchamiana przez stara. Dalej ida konta do wlaczenia.
pub const FLAG: &str = "--po-aktualizacji";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Latest {
    pub version: String,
    pub size: usize,
    pub sha256: String,
}

impl Latest {
    pub fn matches(&self, file: &[u8]) -> bool {
        file.len() == self.size && hash(file).eq_ignore_ascii_case(&self.sha256)
    }
}

pub fn hash(file: &[u8]) -> String {
    digest(&SHA256, file).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

/// Aktualizuje sie tylko program dla Windows, bo tylko taki jest wydawany.
pub fn supported() -> bool {
    cfg!(windows) || reroute().is_some()
}

pub fn newer(there: &str, here: &str) -> bool {
    let parts = |v: &str| v.split('.').map(|n| n.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    matches!((parts(there), parts(here)), (Some(a), Some(b)) if a > b)
}

fn get(name: &str) -> Net<Vec<u8>> {
    let url = format!("{SOURCE}{name}");
    let r = request(None, "GET", &reroute().map_or(url.clone(), |f| f(&url)), &[("User-Agent", "Konta-Minecraft")], None)?;
    match r.status {
        200 => r.body(),
        404 => Err(Fail::new("Strona z aktualizacjami jest niedostępna")),
        s => Err(Fail::new(format!("Strona z aktualizacjami odpowiada błędem {s}"))),
    }
}

/// Pobiera nowsza wersje i kladzie ja na miejscu tej. None, gdy ta jest najnowsza.
pub fn run(exe: &Path) -> Net<Option<String>> {
    let latest: Latest = serde_json::from_slice(&get("wersja.json")?).map_err(|_| Fail::new("Strona z aktualizacjami odpowiada niezrozumiale"))?;
    if !newer(&latest.version, VERSION) {
        return Ok(None);
    }
    // Nowa wersja moze juz lezec na miejscu i czekac na ponowne uruchomienie.
    if !std::fs::read(exe).is_ok_and(|now| latest.matches(&now)) {
        let file = get("Konta.exe")?;
        if !latest.matches(&file) {
            return Err(Fail::new("Nowa wersja pobrała się z błędem. Program spróbuje jeszcze raz"));
        }
        swap(exe, &file).map_err(|e| Fail::new(format!("Nie można podmienić pliku programu: {e}")))?;
    }
    Ok(Some(latest.version))
}

fn beside(exe: &Path, end: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(end);
    name.into()
}

/// Windows nie pozwala nadpisac dzialajacego programu, ale pozwala zmienic mu nazwe.
pub fn swap(exe: &Path, file: &[u8]) -> std::io::Result<()> {
    let (new, old) = (beside(exe, ".nowa"), beside(exe, ".stara"));
    let mut f = std::fs::File::create(&new)?;
    std::io::Write::write_all(&mut f, file)?;
    f.sync_all()?;
    drop(f);
    #[cfg(unix)]
    std::fs::set_permissions(&new, std::fs::metadata(exe)?.permissions())?;
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old)?;
    std::fs::rename(&new, exe).inspect_err(|_| drop(std::fs::rename(&old, exe)))
}

/// Usuwa poprzednia wersje. Zaraz po aktualizacji moze byc jeszcze zajeta.
pub fn clean(exe: &Path) {
    let old = beside(exe, ".stara");
    for _ in 0..10 {
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

pub fn restart(exe: &Path, accounts: &[String]) -> std::io::Result<()> {
    std::process::Command::new(exe).arg(FLAG).args(accounts).spawn().map(drop)
}
