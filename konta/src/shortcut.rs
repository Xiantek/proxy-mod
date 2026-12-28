//! Skrot do programu na pulpicie.
use std::path::Path;

use crate::store::Store;

/// Przy pierwszym uruchomieniu tworzy skrot. Pozniej tylko poprawia go, gdy plik programu zmienil miejsce,
/// a usunietego przez uzytkownika juz nie przywraca.
pub fn keep(store: &Store, exe: &Path) {
    let (here, known) = (exe.to_string_lossy().into_owned(), store.data().shortcut);
    if here != known && (known.is_empty() || exists()) && create(exe).is_ok() {
        store.change(|d| d.shortcut = here);
    }
}

#[cfg(windows)]
pub fn create(exe: &Path) -> Result<(), String> {
    let exe = exe.to_owned();
    // Osobny watek, zeby nie mieszac sie do ustawien COM watku okna.
    let work = std::thread::spawn(move || win::create(&exe).map_err(|e| format!("Nie udało się utworzyć skrótu: {}", e.message())));
    work.join().unwrap_or_else(|_| Err("Nie udało się utworzyć skrótu".into()))
}

#[cfg(windows)]
fn exists() -> bool {
    win::file().is_ok_and(|f| f.exists())
}

#[cfg(not(windows))]
pub fn create(_: &Path) -> Result<(), String> {
    Err("Skrót działa tylko w Windows".into())
}

#[cfg(not(windows))]
fn exists() -> bool {
    false
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};

    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile};
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
    use windows::core::{HSTRING, Interface, Result};

    /// Pulpit bywa przeniesiony, np. do OneDrive, dlatego pytamy o niego system.
    pub fn file() -> Result<PathBuf> {
        // SAFETY: system oddaje napis zakonczony zerem, ktory zwalniamy po skopiowaniu.
        unsafe {
            let path = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None)?;
            let text = path.to_hstring();
            CoTaskMemFree(Some(path.0 as _));
            Ok(PathBuf::from(text.to_os_string()).join("Konta Minecraft.lnk"))
        }
    }

    pub fn create(exe: &Path) -> Result<()> {
        // SAFETY: COM jest wlaczony na czas zycia wszystkich jego obiektow w `write`.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = write(exe);
            CoUninitialize();
            result
        }
    }

    unsafe fn write(exe: &Path) -> Result<()> {
        // SAFETY: napisy zyja do konca wywolan.
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe))?;
            link.SetWorkingDirectory(&HSTRING::from(exe.parent().unwrap_or(exe)))?;
            link.SetDescription(&HSTRING::from("Konta Minecraft"))?;
            link.cast::<IPersistFile>()?.Save(&HSTRING::from(file()?.as_path()), true)
        }
    }
}
