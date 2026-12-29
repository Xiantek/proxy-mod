//! Formularze: nowe konto, ustawienia konta i kopania, okno Minecrafta.
use eframe::egui::*;
use konta::engine::Cmd;
use konta::mine::Trip;
use konta::ore::{ORES, Ore, best_y, block_id};
use konta::store::{Height, Way};
use konta::{net, shortcut, update};

use super::pixels::ore_block;
use super::theme::*;
use super::{App, Ask, Check, Done, Login, Page, Update};

fn number(ui: &mut Ui, value: &mut u32, range: std::ops::RangeInclusive<u32>, suffix: &str) {
    ui.add(DragValue::new(value).range(range).suffix(suffix).speed(0.3));
}

/// Pole, ktore cos znaczy tylko przy wlaczonej opcji.
fn when(ui: &mut Ui, on: bool, content: impl FnOnce(&mut Ui)) {
    if on {
        ui.indent("dalej", content);
        ui.add_space(4.0);
    }
}

fn section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(bold(title).size(16.0));
        ui.add_space(4.0);
        content(ui);
    });
    ui.add_space(4.0);
}

/// Kafelki rud. Klikniecie zaznacza albo odznacza.
fn ore_grid(ui: &mut Ui, ores: &mut Vec<Ore>) {
    let gap = 8.0;
    // Dwanascie rud w rownych rzedach.
    let columns = [6.0, 4.0, 3.0].into_iter().find(|c| ui.available_width() / c >= 132.0).unwrap_or(2.0);
    let size = vec2((ui.available_width() - gap * (columns - 1.0)) / columns, 54.0);
    for row in ORES.chunks(columns as usize) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for ore in row {
                let on = ores.contains(ore);
                let (rect, r) = ui.allocate_exact_size(size, Sense::click());
                r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, ore.name()));
                let fill = if on { Color32::from_rgb(0x1b, 0x33, 0x25) } else if r.hovered() { HOVER } else { FIELD };
                ui.painter().rect(rect, 10, fill, Stroke::new(if on { 1.5 } else { 1.0 }, if on || r.has_focus() { GREEN } else { LINE }), StrokeKind::Inside);
                ore_block(ui, Rect::from_center_size(pos2(rect.left() + 27.0, rect.center().y), Vec2::splat(30.0)), *ore as usize);
                ui.painter().text(pos2(rect.left() + 52.0, rect.center().y - 8.0), Align2::LEFT_CENTER, ore.name(), FontId::proportional(14.0), if on { TEXT } else { DIM });
                ui.painter().text(pos2(rect.left() + 52.0, rect.center().y + 10.0), Align2::LEFT_CENTER, format!("Y {}", ore.y(false)), FontId::proportional(12.0), DIM);
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if on { ores.retain(|o| o != ore) } else { ores.push(*ore) }
                }
            }
        });
    }
}

/// Przekroj swiata: kazda kolumna to jedna kratka wysokosci. Zwraca kliknieta wysokosc.
fn levels(ui: &mut Ui, now: Option<i32>, ores: &[Ore]) -> Option<i32> {
    const LOW: i32 = -59;
    const HIGH: i32 = 100;
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click_and_drag());
    let bar = Rect::from_min_max(pos2(rect.left(), rect.top() + 26.0), pos2(rect.right(), rect.bottom() - 20.0));
    let step = bar.width() / (HIGH - LOW + 1) as f32;
    let x = |y: i32| bar.left() + (y - LOW) as f32 * step;
    let p = ui.painter();
    for y in LOW..=HIGH {
        // Od lupkow przez kamien do ziemi.
        let base = if y < 0 { Color32::from_rgb(0x34, 0x36, 0x40) } else if y < 60 { Color32::from_rgb(0x4d, 0x51, 0x5b) } else { Color32::from_rgb(0x5a, 0x46, 0x33) };
        let shade = if y.rem_euclid(2) == 0 { base } else { base.gamma_multiply(0.86) };
        p.rect_filled(Rect::from_min_max(pos2(x(y), bar.top()), pos2(x(y) + step, bar.bottom())), 0, shade);
    }
    let small = FontId::proportional(12.0);
    for y in [-59, -40, -20, 0, 20, 40, 60, 80, 100] {
        let align = if y == LOW { Align2::LEFT_TOP } else if y == HIGH { Align2::RIGHT_TOP } else { Align2::CENTER_TOP };
        p.text(pos2(if y == HIGH { bar.right() } else { x(y) }, bar.bottom() + 4.0), align, y.to_string(), small.clone(), DIM);
    }
    // Zaznaczone rudy leza na swoich wysokosciach, jedna nad druga.
    let mut used: Vec<i32> = Vec::new();
    for o in ores {
        let y = o.y(false);
        let row = used.iter().filter(|u| (**u - y).abs() < 3).count().min(2);
        used.push(y);
        ore_block(ui, Rect::from_center_size(pos2(x(y) + step / 2.0, bar.bottom() - 9.0 - row as f32 * 14.0), Vec2::splat(12.0)), *o as usize);
    }
    let at = |px: f32| (LOW + ((px - bar.left()) / step).floor() as i32).clamp(LOW, HIGH);
    let hover = r.hover_pos().map(|h| at(h.x));
    for (y, color, strong) in [(hover, DIM, false), (now, GREEN, true)] {
        let Some(y) = y else { continue };
        let px = x(y.clamp(LOW, HIGH)) + step / 2.0;
        p.vline(px, bar.top() - 3.0..=bar.bottom(), Stroke::new(if strong { 3.0 } else { 1.5 }, color));
        if strong || now != Some(y) && now.is_none_or(|n| (x(n) - x(y)).abs() > 50.0) {
            let g = p.layout_no_wrap(format!("Y {y}"), FontId::new(14.0, FontFamily::Name("gruby".into())), color);
            p.galley(pos2((px - g.size().x / 2.0).clamp(rect.left(), rect.right() - g.size().x), rect.top()), g, color);
        }
    }
    r.widget_info(|| WidgetInfo::labeled(Role::Slider, true, "Wysokość tunelu"));
    let click = r.is_pointer_button_down_on() || r.clicked();
    let pos = r.interact_pointer_pos();
    r.on_hover_cursor(CursorIcon::PointingHand);
    pos.filter(|_| click).map(|p| at(p.x))
}

impl App {
    pub fn new_account(&mut self, ui: &mut Ui) {
        ui.heading("Nowe konto");
        ui.label(RichText::new("Możesz dodać tyle kont, ile chcesz.").color(DIM));
        ui.add_space(6.0);
        self.with_save(ui, |app, ui| app.account_form(ui));
    }

    pub fn account_form(&mut self, ui: &mut Ui) {
        section(ui, "Konto", |ui| {
            let mut premium = self.draft.premium;
            choice(ui, &mut premium, &[(false, "Non-premium (sam nick)"), (true, "Premium (Microsoft)")]);
            if premium != self.draft.premium {
                self.draft.premium = premium;
                self.stop_login();
            }
            ui.add_space(6.0);
            if premium {
                self.microsoft(ui);
            } else {
                field(ui, "Nick", "", |ui| drop(input(ui, &mut self.draft.nick, "np. Kopacz123")));
            }
            field(ui, "Serwer", "", |ui| drop(input(ui, &mut self.draft.server, "serwer.pl")));
        });
        section(ui, "Proxy", |ui| {
            field(ui, "Proxy tego konta", "Puste pole: konto łączy się bez proxy, z Twoim zwykłym IP.", |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let click = button(ui, "Wklej", Look::Plain).clicked();
                        let r = input(ui, &mut self.draft.proxy, "ip:port:login:hasło");
                        if click {
                            // Nowe proxy zastepuje stare. Przy pustym schowku stare zostaje.
                            let mut state = text_edit::TextEditState::load(ui.ctx(), r.id).unwrap_or_default();
                            state.cursor.set_char_range(Some(text::CCursorRange::select_all_str(&self.draft.proxy)));
                            state.store(ui.ctx(), r.id);
                            paste(ui, &r);
                        }
                        if click || r.changed() {
                            self.forget_proxy();
                        }
                    });
                });
            });
            ui.horizontal_wrapped(|ui| {
                let on = !self.draft.proxy.trim().is_empty();
                if ui.add_enabled_ui(on, |ui| button(ui, "Sprawdź proxy", Look::Plain)).inner.clicked() {
                    let proxy = self.draft.proxy.clone();
                    self.forget_proxy();
                    self.proxy = Some(Check::Running);
                    let id = self.proxy_id;
                    self.background(ui.ctx(), move |_| {
                        Done::Proxy(id, net::test_proxy(&proxy).map(|(ip, ms)| format!("Działa. Serwer zobaczy IP {ip} ({ms} ms)")).map_err(|e| e.msg))
                    });
                }
                match &self.proxy {
                    Some(Check::Running) => {
                        ui.add(Spinner::new().size(18.0));
                        ui.label(RichText::new("Sprawdzam…").color(DIM));
                    }
                    Some(Check::Ready(Ok(t))) => drop(ui.label(RichText::new(t).color(GREEN))),
                    Some(Check::Ready(Err(t))) => drop(ui.label(RichText::new(t).color(RED))),
                    None => {}
                }
            });
        });
        section(ui, "Wchodzenie na serwer", |ui| {
            // Konto premium wpuszcza Microsoft, haslo jest tylko dla kont z samym nickiem.
            if !self.draft.premium {
                field(ui, "Hasło na serwerze", "Konto wpisze je samo w okienku „Logowanie” albo komendą /login. Zostaw puste, jeśli serwer nie wymaga hasła.", |ui| {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if button(ui, if self.show_password { "Ukryj" } else { "Pokaż" }, Look::Plain).clicked() {
                                self.show_password = !self.show_password;
                            }
                            edit(ui, TextEdit::singleline(&mut self.draft.password).password(!self.show_password));
                        });
                    });
                });
            }
            let menu = self.m.store.menu(&self.draft.server);
            let hint = if menu.is_empty() { "Nazwa z menu w lobby. Zostaw puste, jeśli serwer nie ma lobby. Gdy konto wejdzie do lobby, pokaże się tu lista trybów." } else { "Kliknij tryb na liście albo wpisz jego nazwę. Lista pochodzi z menu w lobby tego serwera." };
            field(ui, "Tryb do wybrania w lobby", hint, |ui| {
                input(ui, &mut self.draft.mode, "np. EARTH SMP");
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    for m in &menu {
                        if button(ui, m, if *m == self.draft.mode { Look::Soft } else { Look::Plain }).clicked() {
                            self.draft.mode = m.clone();
                        }
                    }
                });
            });
            switch(ui, &mut self.draft.reconnect, "Wracaj na serwer po rozłączeniu");
            switch(ui, &mut self.draft.respawn, "Odradzaj się po śmierci");
        });
        if self.page != Page::New {
            section(ui, "Inne", |ui| {
                let address = format!("127.0.0.1:{}", self.base.port);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Adres tego konta w Minecrafcie:");
                    ui.label(bold(&address));
                    if button(ui, "Kopiuj", Look::Plain).clicked() {
                        ui.copy_text(address.clone());
                        self.toast("Skopiowano adres", true);
                    }
                });
                ui.add(Label::new(dim("Gdyby przycisk „Otwórz w Minecrafcie” nie działał z Twoim launcherem, włącz grę normalnie i wejdź na ten adres przez „Bezpośrednie połączenie”.")).wrap());
                ui.add_space(8.0);
                if button(ui, "Usuń konto", Look::Danger).clicked() {
                    self.ask = Some(Ask::Delete(self.base.id.clone()));
                }
            });
        }
    }

    fn microsoft(&mut self, ui: &mut Ui) {
        let mut start = false;
        match &self.login {
            None if self.draft.token.is_empty() => {
                ui.add(Label::new(RichText::new("Zalogujesz się na stronie Microsoft w przeglądarce. Aplikacja nie widzi Twojego hasła.").color(DIM)).wrap());
                ui.add(Label::new(dim("Jeśli to konto ma mieć proxy, wpisz je niżej przed logowaniem.")).wrap());
                start = button(ui, "Zaloguj przez Microsoft", Look::Main).clicked();
            }
            None => {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                    face(ui, rect, &self.draft.nick);
                    ui.label(RichText::new("Zalogowano jako").color(DIM));
                    ui.label(bold(&self.draft.nick));
                    start = button(ui, "Zaloguj ponownie", Look::Plain).clicked();
                });
            }
            Some(Login::Asking) => {
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(18.0));
                    ui.label("Łączę z Microsoft…");
                });
            }
            Some(Login::Failed(why)) => {
                ui.add(Label::new(RichText::new(why).color(RED)).wrap());
                start = button(ui, "Spróbuj jeszcze raz", Look::Main).clicked();
            }
            Some(Login::Code(code)) => {
                let code = code.clone();
                ui.label("Wpisz ten kod na stronie Microsoft:");
                ui.horizontal(|ui| {
                    Frame::new().fill(FIELD).corner_radius(10).inner_margin(Margin::symmetric(18, 10)).show(ui, |ui| {
                        ui.add(Label::new(bold(&code.code).size(26.0)).selectable(true));
                    });
                    let choose = button(ui, "Kopiuj kod i wybierz konto", Look::Main).clicked();
                    let same = button(ui, "Użyj konta z przeglądarki", Look::Plain).clicked();
                    if choose || same {
                        ui.copy_text(code.code.clone());
                    }
                    if choose && !konta::browser::open_private(&code.url) {
                        self.toast("Nie znam Twojej przeglądarki. Otwórz w niej sam prywatne okno (incognito) i wejdź na microsoft.com/link", false);
                    }
                    if same {
                        ui.ctx().open_url(OpenUrl::new_tab(&code.url));
                    }
                });
                ui.add(Label::new(dim("„Wybierz konto” otwiera prywatne okno przeglądarki. Microsoft pyta w nim o e-mail, więc sam decydujesz, na które konto wchodzisz. Przed dodaniem następnego konta zamknij to okno.")).wrap());
                ui.horizontal(|ui| {
                    ui.add(Spinner::new().size(18.0));
                    ui.label(RichText::new(format!("Czekam na logowanie na {}", code.url)).color(DIM));
                    if button(ui, "Anuluj", Look::Plain).clicked() {
                        self.stop_login();
                    }
                });
                ui.add(Label::new(dim("Microsoft pokaże nazwę „Minecraft for Nintendo Switch”. Tak ma być: to zwykłe logowanie Minecrafta kodem.")).wrap());
            }
        }
        ui.add_space(6.0);
        if start {
            self.start_login(ui.ctx());
        }
    }

    pub fn mine_form(&mut self, ui: &mut Ui) {
        let many = matches!(self.page, Page::Many(_));
        let id = self.base.id.clone();
        section(ui, "Co kopać", |ui| {
            let d = &mut self.draft.dig;
            ui.add(Label::new(RichText::new("Kliknij rudy, których konto ma szukać. Po drodze wykopie całe żyły.").color(DIM)).wrap());
            ui.add_space(4.0);
            ore_grid(ui, &mut d.ores);
            ui.horizontal(|ui| {
                if button(ui, "Wszystkie", Look::Plain).clicked() {
                    d.ores = ORES.to_vec();
                }
                if button(ui, "Wyczyść", Look::Plain).clicked() {
                    d.ores.clear();
                }
            });
            ui.add_space(4.0);
            let mut add = false;
            field(ui, "Własne bloki", "Nazwa z gry po angielsku, np. ancient_debris albo glowstone.", |ui| {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        add = button(ui, "Dodaj", Look::Plain).clicked();
                        let r = input(ui, &mut self.block, "ancient_debris");
                        add |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    });
                });
            });
            if add && !self.block.trim().is_empty() {
                match block_id(&self.block) {
                    Some(b) => {
                        if !d.blocks.contains(&b) {
                            d.blocks.push(b);
                        }
                        self.block.clear();
                    }
                    None => self.toast = Some((format!("Nie ma bloku „{}”", self.block.trim()), false, std::time::Instant::now() + std::time::Duration::from_secs(5))),
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                let mut gone = None;
                for (i, b) in d.blocks.iter().enumerate() {
                    if button(ui, &format!("{b}  ×"), Look::Soft).on_hover_text("Usuń z listy").clicked() {
                        gone = Some(i);
                    }
                }
                gone.map(|i| d.blocks.remove(i));
            });
        });
        let d = &mut self.draft.dig;
        section(ui, "Na jakiej kratce (wysokość Y)", |ui| {
            choice(ui, &mut d.height, &[(Height::Auto, "Najlepsza dla rud"), (Height::Own, "Moja wysokość"), (Height::Start, "Tam, gdzie stoi")]);
            ui.add_space(4.0);
            let best = best_y(&d.ores, false);
            let shown = match d.height {
                Height::Auto => best,
                Height::Own => Some(d.y),
                Height::Start => None,
            };
            if let Some(y) = levels(ui, shown, &d.ores) {
                (d.height, d.y) = (Height::Own, y);
            }
            let text = match (d.height, shown) {
                (Height::Start, _) => "Tunel pójdzie na tej wysokości, na której stoi konto w chwili włączenia kopania.".to_owned(),
                (Height::Auto, None) => "Zaznacz rudę, żeby program sam wybrał wysokość.".into(),
                (Height::Auto, Some(y)) => format!("Tunel pójdzie na Y {y}, a w Netherze na Y {}. Konto samo zejdzie tam po schodkach.", best_y(&d.ores, true).unwrap_or(y)),
                (Height::Own, _) => "Konto samo zejdzie albo wejdzie na tę wysokość po schodkach.".into(),
            };
            ui.add(Label::new(dim(text)).wrap());
            if d.height == Height::Own {
                ui.horizontal(|ui| {
                    ui.label("Dokładnie Y");
                    ui.add(DragValue::new(&mut d.y).range(-59..=250).speed(0.2));
                });
            }
            ui.add_space(6.0);
            field(ui, "W którą stronę", "Przy przeszkodach, granicy i cudzym terenie konto samo zmienia kierunek.", |ui| {
                choice(ui, &mut d.way, &[(Way::Look, "Tam, gdzie patrzy"), (Way::North, "Północ"), (Way::East, "Wschód"), (Way::South, "Południe"), (Way::West, "Zachód")]);
            });
        });
        section(ui, "Kopanie", |ui| {
            field(ui, "Zasięg szukania rud", "Z tylu bloków od tunelu konto podchodzi do rudy.", |ui| number(ui, &mut d.reach, 1..=8, ""));
            switch(ui, &mut d.avoid, "Omijaj lawę, wodę i przepaście");
            switch(ui, &mut d.collect, "Zbieraj to, co wypadnie z rud");
            switch(ui, &mut d.sprint, "Biegnij, gdy droga jest wolna");
        });
        section(ui, "Jedzenie i naprawa", |ui| {
            switch(ui, &mut d.eat, "Jedz, gdy konto jest głodne (jedzenie w pasku)");
            when(ui, d.eat, |ui| {
                field(ui, "Jedz, gdy głód spadnie do", "Pełny pasek to 20.", |ui| drop(ui.add(DragValue::new(&mut d.hunger).range(2..=19).speed(0.1))));
            });
            switch(ui, &mut d.repair, "Naprawiaj kilof komendą");
            when(ui, d.repair, |ui| {
                field(ui, "Naprawiaj, gdy zostanie tyle wytrzymałości", "", |ui| drop(ui.add(DragValue::new(&mut d.repair_left).range(5..=300).speed(0.5))));
                field(ui, "Komenda naprawy", "", |ui| drop(input(ui, &mut d.repair_command, "/repair")));
            });
        });
        let mut command = None;
        section(ui, "Powrót do kopalni", |ui| {
            switch(ui, &mut d.save_home, "Na początku kopania zapisz kopalnię (/sethome)");
            field(ui, "Numer domu kopalni", "Ten dom będzie nadpisywany. Konto wraca do niego z bazy, a także po śmierci.", |ui| drop(ui.add(DragValue::new(&mut d.mine_home).range(1..=27).speed(0.05))));
        });
        section(ui, "Pełny ekwipunek", |ui| {
            switch(ui, &mut d.sell, "Sprzedawaj śmieci i niezaznaczone rudy (/sell, potem /kosz)");
            switch(ui, &mut d.stash, "Zanoś rudy do skrzynki w bazie");
            when(ui, d.stash, |ui| {
                ui.add(Label::new(dim(format!("Konto zapisuje kopalnię w domu {}, idzie do skrzynki, odkłada rudy i wraca.", d.mine_home))).wrap());
                field(ui, "Od ilu stosów rud", "", |ui| drop(ui.add(DragValue::new(&mut d.stash_stacks).range(1..=27).speed(0.1))));
                let mut by_home = d.base_home > 0;
                field(ui, "Jak dojść do skrzynki", "", |ui| choice(ui, &mut by_home, &[(true, "Dom z menu /home"), (false, "Komenda")]));
                if by_home != (d.base_home > 0) {
                    d.base_home = if by_home { 3 } else { 0 };
                }
                if by_home {
                    field(ui, "Numer domu przy skrzynce", "Zapisz go sam: stań przy skrzynce i użyj /sethome.", |ui| drop(ui.add(DragValue::new(&mut d.base_home).range(1..=27).speed(0.05))));
                } else {
                    field(ui, "Komenda do bazy", "", |ui| drop(input(ui, &mut d.base_command, "/p dom")));
                }
                ui.add_space(4.0);
                ui.label(bold("Skrzynka na rudy"));
                match &mut d.chest {
                    Some(c) => {
                        ui.horizontal(|ui| {
                            for (name, v) in [("x", &mut c.0), ("y", &mut c.1), ("z", &mut c.2)] {
                                ui.label(RichText::new(name).color(DIM));
                                ui.add(DragValue::new(v).speed(0.5));
                            }
                        });
                        if button(ui, "Zapomnij skrzynkę", Look::Plain).clicked() {
                            d.chest = None;
                        }
                    }
                    None => drop(ui.add(Label::new(RichText::new("Nie zaznaczono. Konto samo szuka skrzynki koło domu.").color(AMBER)).wrap())),
                }
                if !many {
                    for step in ["1.  Otwórz konto w Minecrafcie i idź do skrzynki.", "2.  Wyceluj w nią krzyżykiem z bliska i zostaw grę włączoną.", "3.  Wróć tutaj (Alt+Tab) i kliknij przycisk."] {
                        ui.add(Label::new(dim(step)).wrap());
                    }
                    if button(ui, "Zaznacz skrzynkę, na którą patrzę", Look::Soft).clicked() {
                        command = Some((Cmd::PickChest, "Sprawdzam skrzynkę. Gdy się uda, pojawią się tu jej współrzędne"));
                    }
                }
                let mut shaft = d.shaft.is_some();
                if switch(ui, &mut shaft, "Do skrzynki zjeżdża się szybem").changed() {
                    d.shaft = shaft.then_some((0, 0));
                }
                if let Some(s) = &mut d.shaft {
                    ui.horizontal(|ui| {
                        for (name, v) in [("x", &mut s.0), ("z", &mut s.1)] {
                            ui.label(RichText::new(name).color(DIM));
                            ui.add(DragValue::new(v).speed(0.5));
                        }
                    });
                    ui.add(Label::new(dim("Wpisz współrzędne szybu. Bez nich konto samo szuka szybu koło miejsca teleportu.")).wrap());
                }
                if !many {
                    ui.add_space(4.0);
                    ui.label("Wypróbuj:");
                    ui.horizontal_wrapped(|ui| {
                        for (name, trip) in [("Odłóż i wróć", Trip::Start), ("Zapisz kopalnię", Trip::Save), ("Wróć do kopalni", Trip::Home)] {
                            if button(ui, name, Look::Plain).clicked() {
                                command = Some((Cmd::Trip(trip), "Konto zaczyna. Przebieg widać w Podglądzie"));
                            }
                        }
                    });
                }
            });
            switch(ui, &mut d.leave_full, "Wyjdź z serwera, gdy nie ma już miejsca");
        });
        section(ui, "Ochrona", |ui| {
            switch(ui, &mut d.leave_player, "Wyjdź z serwera, gdy zbliży się gracz");
            when(ui, d.leave_player, |ui| {
                field(ui, "Z tylu bloków", "Twoje konta z tego programu się nie liczą.", |ui| number(ui, &mut d.player_radius, 10..=128, ""));
                switch(ui, &mut d.only_listed, "Pomijaj postacie, których nie ma na liście graczy (Tab)");
            });
            switch(ui, &mut d.leave_health, "Wyjdź z serwera, gdy konto ma mało życia");
            when(ui, d.leave_health, |ui| field(ui, "Od tylu serc", "", |ui| drop(ui.add(DragValue::new(&mut d.hearts).range(1.0..=10.0).speed(0.05).custom_formatter(|v, _| format!("{:.1}", (v * 2.0).round() / 2.0).replace('.', ","))))));
            switch(ui, &mut d.only_mining, "Pilnuj tylko wtedy, gdy konto kopie");
            ui.add(Label::new(dim("Po takim wyjściu konto nie wraca samo. Kliknij „Uruchom”, gdy będzie bezpiecznie.")).wrap());
            ui.add_space(6.0);
            field(ui, "Własna komenda powrotu do kopalni", "Puste pole: konto wraca do domu kopalni z menu /home.", |ui| drop(input(ui, &mut d.home_command, "/home")));
        });
        if let Some((cmd, text)) = command {
            if self.draft != self.base {
                self.toast("Najpierw zapisz zmiany", false);
            } else if let Some(h) = self.m.get(&id) {
                h.cmd(cmd);
                self.toast(text, true);
            }
        }
    }

    /// Jedne ustawienia kopania dla wszystkich zaznaczonych kont.
    pub fn many(&mut self, ui: &mut Ui, ids: &[String]) {
        let names: Vec<String> = self.m.store.data().accounts.into_iter().filter(|a| ids.contains(&a.id)).map(|a| a.nick).collect();
        ui.heading("Ustawienia kopania");
        ui.add(Label::new(RichText::new(format!("Zaznaczone konta ({}): {}", names.len(), names.join(", "))).color(DIM)).truncate());
        if let Some(first) = names.first().filter(|_| names.len() > 1) {
            ui.add(Label::new(dim(format!("Na początku widać ustawienia konta {first}. Po zapisaniu dostaną je wszystkie zaznaczone."))).wrap());
        }
        ui.add_space(6.0);
        self.with_save(ui, |app, ui| app.mine_form(ui));
    }

    pub fn game(&mut self, ui: &mut Ui) {
        let data = self.m.store.data();
        ui.heading("Ustawienia programu");
        ui.add(Label::new(RichText::new("Konta grają w tle bez okna. Tu ustawiasz normalne okno gry, gdy chcesz pograć samemu, i sam program.").color(DIM)).wrap());
        ui.add_space(6.0);
        section(ui, if data.game.is_some() { "Gra jest zapamiętana" } else { "Zapamiętaj swoją grę (tylko raz)" }, |ui| {
            if let Some(g) = &data.game {
                let version = if g.version.is_empty() { "Minecraft" } else { &g.version };
                ui.label(RichText::new(version).color(GREEN));
                if let Some(d) = &g.dir {
                    ui.add(Label::new(dim(d)).truncate());
                }
                ui.add(Label::new(RichText::new("Zapamiętaj ponownie, gdy zmienisz mody albo wersję w launcherze.").color(DIM)).wrap());
            } else {
                for step in ["1.  Włącz Minecrafta 1.21.11 w swoim launcherze, tak jak zawsze.", "2.  Poczekaj na ekran główny i wróć tutaj.", "3.  Kliknij przycisk. Potem możesz zamknąć grę."] {
                    ui.add(Label::new(step).wrap());
                }
            }
            ui.add_space(4.0);
            if button(ui, "Zapamiętaj włączoną grę", if data.game.is_some() { Look::Plain } else { Look::Main }).clicked() {
                self.background(ui.ctx(), |m| match m.capture() {
                    Ok(()) => Done::Toast("Zapamiętano. Teraz przy koncie działa „Otwórz w Minecrafcie”".into(), true),
                    Err(e) => Done::Toast(e, false),
                });
            }
        });
        section(ui, "Pamięć RAM", |ui| {
            let most = ((self.total >> 30) as f32).max(2.0);
            let mut gb = data.ram as f32 / 1024.0;
            field(ui, "Dla okna Minecrafta", "2 GB zwykle wystarczy. Daj więcej, jeśli masz dużo modów.", |ui| {
                ui.spacing_mut().slider_width = (ui.available_width() - 110.0).min(420.0);
                let s = Slider::new(&mut gb, 2.0..=most.max(2.5)).step_by(0.5).trailing_fill(true).custom_formatter(|v, _| format!("{v:.1} GB").replace(".0", "").replace('.', ","));
                if ui.add(s).changed() {
                    self.m.store.change(|d| d.ram = (gb * 1024.0) as u32);
                }
            });
            let used = format!("Konta w tle nie mają limitu pamięci i biorą tylko tyle, ile potrzebują. Cała ta aplikacja zajmuje teraz {} MB z {} GB laptopa.", self.memory >> 20, (self.total as f64 / (1u64 << 30) as f64).round());
            ui.add(Label::new(RichText::new(used).color(DIM)).wrap());
        });
        section(ui, "Program", |ui| {
            ui.label(format!("Wersja {}", update::VERSION));
            let (text, color) = match &self.update {
                Update::Off => ("Program nie sprawdza nowych wersji".to_owned(), DIM),
                Update::Busy => ("Sprawdzam, czy jest nowa wersja…".to_owned(), DIM),
                Update::Newest => ("To jest najnowsza wersja".to_owned(), GREEN),
                Update::Ready(v) => (format!("Wersja {v} jest pobrana. Włączy się po ponownym uruchomieniu programu"), GREEN),
                Update::Failed(e) => (e.clone(), AMBER),
            };
            ui.add(Label::new(RichText::new(text).color(color)).wrap());
            let mut on = data.updates;
            if switch(ui, &mut on, "Aktualizuj program automatycznie").changed() {
                self.m.store.change(|d| d.updates = on);
                if on {
                    self.check_update(ui.ctx());
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if let Update::Ready(_) = self.update {
                    if button(ui, "Uruchom nową wersję", Look::Main).clicked() {
                        self.ask_restart(ui.ctx());
                    }
                } else if button(ui, "Sprawdź teraz", Look::Plain).clicked() {
                    self.check_update(ui.ctx());
                }
                if button(ui, "Dodaj skrót na pulpicie", Look::Plain).clicked() {
                    match shortcut::create(&self.exe) {
                        Ok(()) => {
                            self.m.store.change(|d| d.shortcut = self.exe.to_string_lossy().into_owned());
                            self.toast("Skrót jest na pulpicie", true);
                        }
                        Err(e) => self.toast(e, false),
                    }
                }
            });
        });
    }
}
