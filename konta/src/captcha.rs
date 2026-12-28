//! Rozpoznaje, ze serwer sprawdza, czy gra czlowiek. Konto niczego wtedy nie klika:
//! farma czeka, okno captchy zostaje otwarte, a przejsc ja musi czlowiek w Minecrafcie.
use crate::engine::{Core, Kind};
use crate::items;
use crate::text::{has, normalize, of};

/// Tyle tickow napis o captchy jest wazny, jesli serwer go nie powtarza.
const TEXT_LASTS: u64 = 3600;
/// Mapy musza byc widoczne przez chwile, bo zaraz po wejsciu ekwipunek dopiero sie wczytuje.
const MAPS_AFTER: u32 = 20;

const NAMES: [&str; 11] =
    ["captcha", "antybot", "anty bot", "anty-bot", "antibot", "anti-bot", "anti bot", "jestes botem", "jestes robotem", "not a robot", "jestes czlowiekiem"];
const ORDERS: [&str; 10] = ["kliknij", "wybierz", "zaznacz", "nacisnij", "przejdz na", "kucnij", "stan na", "click", "select", "sneak"];
const THINGS: [&str; 9] = ["welne", "welna", "welny", "wool", "figur", "ksztalt", "obraz", "shape", "picture"];
const COLORS: [&str; 20] = [
    "niebiesk", "czerwon", "zielon", "zolt", "bial", "czarn", "rozow", "fiolet", "pomaranczow", "szar", "brazow", "blekit", "blue", "red ", "green", "yellow", "white", "purple", "pink", "orange",
];
const PASSED: [&str; 9] = ["pomysln", "poprawn", "zaliczon", "przeszedles", "ukonczon", "zakonczon", "passed", "success", "zweryfikowano"];
const FAILED: [&str; 5] = ["niepoprawn", "niepomysln", "nie zaliczon", "bledn", "failed"];

#[derive(Default)]
pub struct Captcha {
    /// Do ktorego ticku wierzymy napisowi.
    text_until: u64,
    clock: u64,
    maps: u32,
    pub on: bool,
}

/// Napis kaze zrobic cos, co robi sie tylko w captchy.
fn asks(text: &str) -> bool {
    has(text, &NAMES) || has(text, &ORDERS) && has(text, &THINGS)
}

/// Nazwa skrzynki, np. „Kliknij niebieska welne”.
fn title(text: &str) -> bool {
    asks(text) || has(text, &["kliknij", "click"]) && has(text, &COLORS)
}

impl Core {
    /// `chat`: zwykla linia czatu. Na wielu serwerach tak wygladaja tez wiadomosci innych graczy.
    pub fn captcha_text(&mut self, text: &str, chat: bool) {
        let text = normalize(text);
        if has(&text, &PASSED) && !has(&text, &FAILED) {
            self.captcha.text_until = 0;
        } else if asks(&text) && !(chat && self.has_farm_items()) {
            self.captcha.text_until = self.captcha.clock + TEXT_LASTS;
        }
    }

    pub fn captcha_tick(&mut self) {
        self.captcha.clock += 1;
        // Mapy blisko postaci albo w rece, a rzeczy z farmy brak: tak wyglada pokoj z obrazkami.
        let in_hand = |s: &usize| self.state.inventory.get(*s).is_some_and(|i| items::name(i) == "filled_map");
        // Przedmiot do wyboru trybu to juz lobby, a tam mapy na scianach sa ozdoba.
        let maps = self.cfg.farm.on && !self.has_farm_items() && self.selector().is_none() && (self.state.maps_near() || (36..46).any(|s| in_hand(&s)));
        self.captcha.maps = if maps { self.captcha.maps + 1 } else { 0 };
        let window = self.state.window.as_ref().is_some_and(|w| title(&normalize(&of(&w.title))));
        let now = window || self.captcha.clock < self.captcha.text_until || self.captcha.maps >= MAPS_AFTER;
        if now && !self.captcha.on && self.local.is_none() {
            self.log(Kind::Farm, "Wymagana captcha. Kliknij „Otwórz w Minecrafcie” i przejdź ją");
        }
        self.captcha.on = now;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rozpoznaje_captche() {
        let t = |s: &str| title(&normalize(s));
        let a = |s: &str| asks(&normalize(s));
        assert!(t("§8Kliknij §9niebieską wełnę"));
        assert!(t("ᴋʟɪᴋɴɪᴊ ᴄᴢᴇʀᴡᴏɴʏ"));
        assert!(t("Click the blue wool"));
        assert!(a("Wybierz slot z figurą: trójkąt"));
        assert!(a("Kucnij przy obrazku, na którym jest koło"));
        assert!(a("§cWeryfikacja AntyBot"));
        for s in ["Large Chest", "Skrzynia", "Wybierz tryb", "Kliknij, aby kupić", "Zaloguj się: /login <hasło>", "Farmi", "Rynek (1/20)"] {
            assert!(!t(s) && !a(s), "{s}");
        }
    }
}
