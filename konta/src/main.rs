#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod gui;

use std::path::PathBuf;
use std::sync::Arc;

use konta::manager::{pack_door, show_running};
use konta::store::Store;
use konta::update;

fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("KONTA_DANE") {
        return d.into();
    }
    let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")));
    base.unwrap_or_default().join("Konta Minecraft")
}

fn run() -> Result<(), String> {
    // Tylko w wersji do testow: zastepcze uslugi logowania.
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("KONTA_ZASTEPCZE") {
        let _ = konta::engine::REROUTE.set(Box::new(move |url: &str| format!("{base}/{}", url.replace("://", "/"))));
    }
    let mut args = std::env::args().skip(1);
    let resume: Option<Vec<String>> = (args.next().as_deref() == Some(update::FLAG)).then(|| args.collect());
    let mut door = pack_door();
    // Stara wersja moze sie jeszcze zamykac.
    for _ in 0..if resume.is_some() { 100 } else { 0 } {
        if door.is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        door = pack_door();
    }
    let Some(door) = door else {
        // Program juz dziala: pokazujemy tamto okno zamiast otwierac drugie.
        if show_running() {
            return Ok(());
        }
        return Err("Inny program zajmuje port 25600. Zamknij go i spróbuj ponownie".into());
    };
    // Szczegoly nieprzewidzianych bledow trafiaja do pliku, bo program nie ma konsoli.
    let report = data_dir().join("bledy.txt");
    std::panic::set_hook(Box::new(move |e| {
        let file = std::fs::OpenOptions::new().create(true).append(true).open(&report);
        let _ = file.and_then(|mut f| std::io::Write::write_all(&mut f, format!("{} {e}\n", env!("CARGO_PKG_VERSION")).as_bytes()));
    }));
    let old = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("dane").join("konta.json")));
    let store = Arc::new(Store::open(&data_dir(), old.as_deref())?);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_title("Konta Minecraft").with_inner_size([1180.0, 740.0]).with_min_inner_size([940.0, 600.0]).with_icon(gui::icon()),
        centered: true,
        ..Default::default()
    };
    eframe::run_native("konta-minecraft", options, Box::new(|cc| Ok(Box::new(gui::start(cc, store, door, resume))))).map_err(|e| format!("Nie udało się otworzyć okna: {e}"))
}

fn main() {
    if let Err(e) = run() {
        complain(&e);
        std::process::exit(1);
    }
}

#[cfg(windows)]
fn complain(text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    // SAFETY: oba napisy koncza sie zerem i zyja do konca wywolania.
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(text).as_ptr(), wide("Konta Minecraft").as_ptr(), MB_ICONERROR) };
}

#[cfg(not(windows))]
fn complain(text: &str) {
    eprintln!("{text}");
}
