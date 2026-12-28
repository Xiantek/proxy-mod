//! Formularze: nowe konto, ustawienia konta i farmy, okno Minecrafta.
use eframe::egui::*;
use konta::store::FarmMode;
use konta::{net, shortcut, update};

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
                field(ui, "Nick", "", |ui| drop(input(ui, &mut self.draft.nick, "np. Jablkowy123")));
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

    pub fn farm_form(&mut self, ui: &mut Ui) {
        let f = &mut self.draft.farm;
        section(ui, "Co robi konto", |ui| {
            choice(ui, &mut f.mode, &[(FarmMode::Farma, "Farmi jabłka"), (FarmMode::Sprzedaz, "Sprzedaje jabłka ze skrzynki")]);
            let how = if f.mode == FarmMode::Farma {
                "Otwórz konto w Minecrafcie, stań na farmie, wyceluj w miejsce na liście i zamknij okno. W pasku: slot 1 nożyce, slot 2 jedzenie, dalej liście."
            } else {
                "Otwórz konto w Minecrafcie, wyceluj w skrzynkę z jabłkami i zamknij okno. Konto bierze pełne staki i wystawia je komendą."
            };
            ui.add(Label::new(RichText::new(how).color(DIM)).wrap());
        });
        if f.mode == FarmMode::Farma {
            section(ui, "Farmienie", |ui| {
                field(ui, "Szybkość", "", |ui| choice(ui, &mut f.turbo, &[(true, "Szybko (turbo)"), (false, "Spokojnie")]));
                field(ui, "Odstęp między ruchami", "1 to najszybciej, 20 to jedna sekunda. Gdy serwer nie nadąża, zwiększ.", |ui| number(ui, &mut f.delay, 1..=40, ""));
                field(ui, "Naprawa nożyc", "", |ui| choice(ui, &mut f.repair, &[(0, "Nie naprawiaj"), (1, "Komendą"), (2, "Rób nowe z żelaza")]));
                when(ui, f.repair == 1, |ui| field(ui, "Komenda naprawy", "", |ui| drop(input(ui, &mut f.repair_command, "/repair"))));
                field(ui, "Komenda powrotu na farmę", "Np. /home farma. Konto użyje jej, gdy po wejściu albo śmierci stoi gdzie indziej. Puste pole: bez komendy.", |ui| drop(input(ui, &mut f.home_command, "/home farma")));
                switch(ui, &mut f.eat, "Jedz, gdy konto jest głodne (jedzenie w pasku)");
                switch(ui, &mut f.sell_along, "Sprzedawaj jabłka w trakcie farmienia");
            });
            section(ui, "Skrzynki obok konta", |ui| {
                switch(ui, &mut f.restock, "Bierz liście i nożyce ze skrzynki");
                switch(ui, &mut f.dump, "Odkładaj jabłka do skrzynki");
                when(ui, f.dump, |ui| field(ui, "Odkładaj co tyle liści", "", |ui| number(ui, &mut f.dump_cycles, 10..=100_000, "")));
                if f.dump || f.restock {
                    field(ui, "Skrzynka na jabłka", "Skrzynka z liśćmi stoi po drugiej stronie.", |ui| choice(ui, &mut f.apples_right, &[(true, "Po prawej"), (false, "Po lewej")]));
                }
            });
            section(ui, "Przerwy", |ui| {
                field(ui, "Przerwa co tyle liści", "0 oznacza bez przerw.", |ui| number(ui, &mut f.pause_every, 0..=100_000, ""));
                when(ui, f.pause_every > 0, |ui| field(ui, "Długość przerwy", "", |ui| number(ui, &mut f.pause_seconds, 0..=3600, " s")));
            });
        }
        if f.mode == FarmMode::Sprzedaz || f.sell_along {
            section(ui, "Sprzedaż", |ui| {
                field(ui, "Komenda sprzedaży pełnego staka (64)", "Wpisz ją dokładnie tak, jak na swoim serwerze.", |ui| drop(input(ui, &mut f.sell_command, "/ah wystaw 4500")));
                switch(ui, &mut f.sell_on_sale, "Gdy rynek jest pełny, czekaj aż ktoś kupi");
                when(ui, !f.sell_on_sale, |ui| field(ui, "Próbuj ponownie co", "", |ui| number(ui, &mut f.sell_retry, 5..=600, " s")));
                if f.mode == FarmMode::Sprzedaz {
                    switch(ui, &mut f.merge, "Łącz niepełne staki ze skrzynki");
                }
            });
        }
    }

    /// Jedne ustawienia farmy dla wszystkich zaznaczonych kont.
    pub fn many(&mut self, ui: &mut Ui, ids: &[String]) {
        let names: Vec<String> = self.m.store.data().accounts.into_iter().filter(|a| ids.contains(&a.id)).map(|a| a.nick).collect();
        ui.heading("Ustawienia jabłek");
        ui.add(Label::new(RichText::new(format!("Zaznaczone konta ({}): {}", names.len(), names.join(", "))).color(DIM)).truncate());
        if let Some(first) = names.first().filter(|_| names.len() > 1) {
            ui.add(Label::new(dim(format!("Na początku widać ustawienia konta {first}. Po zapisaniu dostaną je wszystkie zaznaczone."))).wrap());
        }
        ui.add_space(6.0);
        self.with_save(ui, |app, ui| app.farm_form(ui));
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
