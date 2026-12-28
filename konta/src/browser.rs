//! Prywatne okno przegladarki. W zwyklym Microsoft od razu bierze konto, na ktorym przegladarka jest
//! zalogowana, a w prywatnym zawsze pyta, na ktore konto wejsc.

/// Program z wpisu w rejestrze, np. `"C:\Chrome\chrome.exe" --single-argument %1`.
pub fn program(command: &str) -> Option<&str> {
    match command.trim().strip_prefix('"') {
        Some(rest) => rest.split('"').next(),
        None => command.to_ascii_lowercase().find(".exe").map(|end| command[..end + 4].trim()),
    }
}

/// Czym dana przegladarka otwiera prywatne okno.
pub fn private_flag(program: &str) -> Option<&'static str> {
    let file = program.rsplit(['\\', '/']).next()?.to_ascii_lowercase();
    match file.strip_suffix(".exe")? {
        "msedge" => Some("--inprivate"),
        "chrome" | "brave" | "vivaldi" | "chromium" => Some("--incognito"),
        "opera" => Some("--private"),
        "firefox" | "librewolf" | "waterfox" | "zen" => Some("-private-window"),
        _ => None,
    }
}

/// Otwiera strone w prywatnym oknie domyslnej przegladarki, a gdy jej nie znamy, w Edge. false, gdy sie nie udalo.
#[cfg(windows)]
pub fn open_private(url: &str) -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    let default = read(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId")
        .and_then(|id| read(HKEY_CLASSES_ROOT, &format!(r"{id}\shell\open\command"), ""));
    let edge = read(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe", "");
    [default, edge].iter().flatten().any(|command| {
        let Some(program) = program(command) else { return false };
        private_flag(program).is_some_and(|flag| std::process::Command::new(program).args([flag, url]).spawn().is_ok())
    })
}

#[cfg(not(windows))]
pub fn open_private(_: &str) -> bool {
    false
}

#[cfg(windows)]
fn read(root: windows_sys::Win32::System::Registry::HKEY, path: &str, name: &str) -> Option<String> {
    use windows_sys::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (path, name) = (wide(path), wide(name));
    let mut text = [0u16; 1024];
    let mut size = std::mem::size_of_val(&text) as u32;
    // SAFETY: napisy koncza sie zerem, a `size` to rozmiar bufora w bajtach.
    let result = unsafe { RegGetValueW(root, path.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), text.as_mut_ptr().cast(), &mut size) };
    let end = text.iter().position(|c| *c == 0)?;
    (result == 0 && end > 0).then(|| String::from_utf16_lossy(&text[..end]))
}
