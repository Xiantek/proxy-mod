//! Robi data/kolory.txt: srednie kolory blokow z pliku gry. Uzycie: cargo run --example kolory -- 1.21.11.jar
fn main() {
    let jar = std::env::args().nth(1).expect("plik gry");
    let skins = konta::preview::Skins::read(std::path::Path::new(&jar)).expect("w pliku nie ma tekstur");
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/data/kolory.txt"), skins.averages()).unwrap();
}
