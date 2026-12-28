//! Okno programu.
mod forms;
mod theme;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use eframe::egui::*;
use konta::auth;
use konta::engine::{Cmd, Kind, Status, View};
use konta::manager::Manager;
use konta::net;
use konta::store::{AccountCfg, FarmMode, Store};

pub use theme::icon;
use theme::*;

#[derive(Clone, PartialEq)]
enum Page {
    Account(String),
    New,
    Game,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Live,
    Farm,
    Account,
}

/// Wyniki prac robionych w tle, zeby okno nigdy nie stalo.
enum Done {
    Toast(String, bool),
    Proxy(Result<String, String>),
    Code(u64, auth::Code),
    Login(u64, Result<(String, String), String>),
    Memory(u64),
}

enum Login {
    Asking,
    Code(auth::Code),
    Failed(String),
}

enum Ask {
    Delete(String),
    Close,
}

pub struct App {
    m: Arc<Manager>,
    page: Page,
    tab: Tab,
    /// Ustawienia w trakcie zmiany i te, od ktorych zaczeto.
    draft: AccountCfg,
    base: AccountCfg,
    show_password: bool,
    proxy: Option<Result<String, String>>,
    login: Option<Login>,
    login_id: u64,
    login_stop: Arc<AtomicBool>,
    say: String,
    toast: Option<(String, bool, Instant)>,
    ask: Option<Ask>,
    leaving: bool,
    opening: Option<(String, Instant)>,
    memory: u64,
    total: u64,
    awake: bool,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

pub fn start(cc: &eframe::CreationContext, store: Arc<Store>, door: std::net::TcpListener) -> App {
    theme::setup(&cc.egui_ctx);
    let (tx, rx) = channel();
    let total = memory_total();
    // Pamiec, ktora program naprawde zajmuje.
    let (ctx, t) = (cc.egui_ctx.clone(), tx.clone());
    std::thread::spawn(move || {
        while t.send(Done::Memory(memory_used())).is_ok() {
            ctx.request_repaint();
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    let notice = store.notice.clone();
    let (a, b) = (cc.egui_ctx.clone(), cc.egui_ctx.clone());
    let show = move || {
        b.send_viewport_cmd(ViewportCommand::Minimized(false));
        b.send_viewport_cmd(ViewportCommand::Focus);
        b.request_repaint();
    };
    let m = Manager::new(store, door, Arc::new(move || a.request_repaint()), Arc::new(show));
    let mut app = App {
        m,
        page: Page::New,
        tab: Tab::Live,
        draft: AccountCfg::default(),
        base: AccountCfg::default(),
        show_password: false,
        proxy: None,
        login: None,
        login_id: 0,
        login_stop: Arc::default(),
        say: String::new(),
        toast: notice.map(|n| (n, true, Instant::now() + Duration::from_secs(12))),
        ask: None,
        leaving: false,
        opening: None,
        memory: 0,
        total,
        awake: false,
        tx,
        rx,
    };
    if let Some(first) = app.m.store.data().accounts.first() {
        app.go(Page::Account(first.id.clone()));
    }
    app
}

impl App {
    fn go(&mut self, page: Page) {
        self.stop_login();
        self.base = match &page {
            Page::Account(id) => self.m.store.account(id).unwrap_or_default(),
            _ => AccountCfg::default(),
        };
        self.draft = self.base.clone();
        if page == Page::New
            && let Some(last) = self.m.store.data().accounts.last()
        {
            // Zwykle wszystkie konta graja na tym samym serwerze.
            self.draft.server = last.server.clone();
            self.draft.mode = last.mode.clone();
        }
        (self.proxy, self.show_password) = (None, false);
        self.say.clear();
        self.page = page;
    }

    fn toast(&mut self, text: impl Into<String>, good: bool) {
        self.toast = Some((text.into(), good, Instant::now() + Duration::from_secs(if good { 4 } else { 9 })));
    }

    fn background(&self, ctx: &Context, work: impl FnOnce(&Manager) -> Done + Send + 'static) {
        let (tx, ctx, m) = (self.tx.clone(), ctx.clone(), self.m.clone());
        std::thread::spawn(move || {
            let _ = tx.send(work(&m));
            ctx.request_repaint();
        });
    }

    fn receive(&mut self) {
        while let Ok(done) = self.rx.try_recv() {
            match done {
                Done::Toast(text, good) => {
                    self.opening = None;
                    self.toast(text, good);
                }
                Done::Proxy(r) => self.proxy = Some(r),
                Done::Code(id, code) if id == self.login_id => self.login = Some(Login::Code(code)),
                Done::Login(id, r) if id == self.login_id => match r {
                    Ok((key, name)) => {
                        (self.draft.token, self.draft.nick, self.draft.premium) = (key, name, true);
                        self.login = None;
                    }
                    Err(e) => self.login = Some(Login::Failed(e)),
                },
                Done::Memory(b) => self.memory = b,
                _ => {}
            }
        }
        // Zmiany zrobione poza formularzem: farma sama sie zatrzymuje, a klucz premium odnawia sie przy kazdym wejsciu.
        if let Page::Account(id) = &self.page
            && let Some(now) = self.m.store.account(id)
            && now != self.base
        {
            let (d, b) = (&mut self.draft, &self.base);
            if d.token == b.token {
                d.token = now.token.clone();
            }
            if d.nick == b.nick {
                d.nick = now.nick.clone();
            }
            if d.farm.on == b.farm.on {
                d.farm.on = now.farm.on;
            }
            d.port = now.port;
            self.base = now;
        }
    }

    fn stop_login(&mut self) {
        self.login_stop.store(true, Ordering::Relaxed);
        self.login_id += 1;
        self.login = None;
    }

    fn start_login(&mut self, ctx: &Context) {
        self.stop_login();
        self.login_stop = Arc::default();
        self.login = Some(Login::Asking);
        let (id, stop, tx, proxy) = (self.login_id, self.login_stop.clone(), self.tx.clone(), self.draft.proxy.clone());
        let c = ctx.clone();
        self.background(ctx, move |_| {
            let work = || {
                let proxy = net::parse_proxy(&proxy)?;
                let http = auth::Http { proxy: proxy.as_ref(), reroute: konta::engine::reroute() };
                let code = auth::start(&http)?;
                let _ = tx.send(Done::Code(id, code.clone()));
                c.request_repaint();
                auth::finish(&http, &code, || stop.load(Ordering::Relaxed))
            };
            Done::Login(id, work().map(|(key, s)| (key, s.name)).map_err(|e| e.msg))
        });
    }

    fn save(&mut self) {
        match self.m.put(self.draft.clone()) {
            Ok(id) => {
                let new = self.page == Page::New;
                self.go(Page::Account(id));
                if new {
                    self.tab = Tab::Live;
                }
                self.toast(if new { "Dodano konto. Teraz kliknij Uruchom" } else { "Zapisano" }, true);
            }
            Err(e) => self.toast(e, false),
        }
    }

    // ---- lewa strona ----

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            apple(ui, rect);
            ui.label(bold("Konta Minecraft").size(18.0));
        });
        ui.add_space(8.0);
        let accounts = self.m.store.data().accounts;
        let views: Vec<View> = accounts.iter().map(|a| self.view(&a.id)).collect();
        Panel::bottom("dol").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
            ui.add_space(8.0);
            let idle = views.iter().any(|v| v.status == Status::Stopped);
            let busy = views.iter().any(|v| v.status != Status::Stopped);
            let wide = |ui: &mut Ui, text, look| ui.vertical_centered_justified(|ui| button(ui, text, look)).inner;
            if accounts.len() > 1 {
                if ui.add_enabled_ui(idle, |ui| wide(ui, "Uruchom wszystkie", Look::Main)).inner.clicked() {
                    self.m.start_all();
                }
                if ui.add_enabled_ui(busy, |ui| wide(ui, "Zatrzymaj wszystkie", Look::Plain)).inner.clicked() {
                    self.m.stop_all();
                }
            }
            if self.row(ui, Page::Game, "Okno Minecrafta", if self.m.store.data().game.is_some() { "Gotowe do otwierania" } else { "Zapamiętaj swoją grę" }, None) {
                self.go(Page::Game);
            }
        });
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for (a, v) in accounts.iter().zip(&views) {
                let (word, color) = state_word(v);
                let word = if v.status == Status::Online && a.farm.on && !v.open { v.farm_note.as_str() } else { word };
                if self.row(ui, Page::Account(a.id.clone()), &a.nick, word, Some(color)) {
                    self.go(Page::Account(a.id.clone()));
                }
            }
            ui.add_space(6.0);
            if ui.vertical_centered_justified(|ui| button(ui, "+  Dodaj konto", Look::Plain)).inner.clicked() {
                self.go(Page::New);
            }
        });
    }

    fn row(&self, ui: &mut Ui, page: Page, name: &str, note: &str, dot: Option<Color32>) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let on = self.page == page;
        if on || r.hovered() || r.has_focus() {
            ui.painter().rect_filled(rect, 10, if on { HOVER } else { CARD });
        }
        let left = if dot.is_some() {
            face(ui, Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), vec2(32.0, 32.0)), name);
            54.0
        } else {
            14.0
        };
        if let Some(c) = dot {
            ui.painter().circle(pos2(rect.left() + 42.0, rect.center().y + 15.0), 6.0, c, Stroke::new(2.5, if on { HOVER } else { SIDE }));
        }
        let width = rect.width() - left - 10.0;
        let line = |text: RichText| {
            WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), width, TextStyle::Body)
        };
        ui.painter().galley(pos2(rect.left() + left, rect.top() + 7.0), line(bold(name)), TEXT);
        ui.painter().galley(pos2(rect.left() + left, rect.top() + 28.0), line(dim(note)), DIM);
        r.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }

    fn view(&self, id: &str) -> View {
        self.m.get(id).map(|h| h.view()).unwrap_or_default()
    }

    // ---- konto ----

    fn account(&mut self, ui: &mut Ui, id: &str) {
        let v = self.view(id);
        let cfg = self.base.clone();
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            face(ui, rect, &cfg.nick);
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.main_buttons(ui, id, &v);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.add(Label::new(bold(&cfg.nick).size(22.0)).truncate());
                        if cfg.premium {
                            Frame::new().fill(Color32::from_rgb(0x4a, 0x3a, 0x17)).corner_radius(6).inner_margin(Margin::symmetric(7, 3)).show(ui, |ui| ui.label(RichText::new("Premium").small().color(AMBER)));
                        }
                    });
                    let (word, color) = state_word(&v);
                    let through = net::parse_proxy(&cfg.proxy).ok().flatten().map_or("bez proxy".into(), |p| format!("proxy {}", p.host));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(word).color(color));
                        ui.add(Label::new(RichText::new(format!("{}, {through}", cfg.server)).color(DIM)).truncate());
                    });
                });
            });
        });
        ui.add_space(6.0);
        if !v.detail.is_empty() {
            let color = if v.status == Status::Stopped { RED } else { AMBER };
            Frame::new().fill(CARD).corner_radius(10).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(RichText::new(&v.detail).color(color)).wrap().selectable(true));
            });
        }
        ui.horizontal(|ui| {
            choice(ui, &mut self.tab, &[(Tab::Live, "Podgląd"), (Tab::Farm, "Farma jabłek"), (Tab::Account, "Ustawienia konta")]);
        });
        ui.add_space(2.0);
        match self.tab {
            Tab::Live => self.live(ui, id, &cfg, &v),
            Tab::Farm => self.with_save(ui, |app, ui| app.farm_form(ui)),
            Tab::Account => self.with_save(ui, |app, ui| app.account_form(ui)),
        }
    }

    fn main_buttons(&mut self, ui: &mut Ui, id: &str, v: &View) {
        if v.status == Status::Stopped {
            if button(ui, "Uruchom", Look::Main).clicked() {
                self.m.start(id);
            }
            return;
        }
        let opening = self.opening.as_ref().is_some_and(|(i, _)| i == id);
        let ready = v.status == Status::Online && !v.open && !opening;
        let text = if v.open { "Otwarte w Minecrafcie" } else if opening { "Otwieram grę…" } else { "Otwórz w Minecrafcie" };
        // Najpierw przycisk otwierania: drugie, przypadkowe klikniecie w "Uruchom" nie zatrzyma konta.
        let open = ui.add_enabled_ui(ready, |ui| button(ui, text, Look::Main)).inner.clicked();
        if button(ui, "Zatrzymaj", Look::Plain).clicked() {
            self.m.stop(id);
        }
        if open {
            if self.m.store.data().game.is_none() {
                self.go(Page::Game);
                return self.toast("Najpierw raz zapamiętaj swoją grę", false);
            }
            self.opening = Some((id.to_owned(), Instant::now()));
            let id = id.to_owned();
            self.background(ui.ctx(), move |m| match m.open(&id) {
                Ok(()) => Done::Toast("Gra się uruchamia i sama wejdzie na konto".into(), true),
                Err(e) => Done::Toast(e, false),
            });
        }
    }

    fn live(&mut self, ui: &mut Ui, id: &str, cfg: &AccountCfg, v: &View) {
        let online = v.status == Status::Online;
        let or = |t: String| if online { t } else { "–".into() };
        let tiles = [
            ("Życie", or(format!("{} / 20", v.health)), if online && v.health <= 6 { RED } else { TEXT }),
            ("Głód", or(format!("{} / 20", v.food)), if online && v.food <= 6 { AMBER } else { TEXT }),
            ("Pozycja", v.pos.map_or("–".into(), |p| format!("{} {} {}", p.0, p.1, p.2)), TEXT),
            ("Gracze na serwerze", or(v.players.to_string()), TEXT),
        ];
        ui.columns(4, |c| {
            for (ui, (name, value, color)) in c.iter_mut().zip(tiles) {
                card().inner_margin(Margin::symmetric(14, 11)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(Label::new(dim(name)).truncate());
                    ui.add(Label::new(bold(value).size(17.0).color(color)).truncate());
                });
            }
        });
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                apple(ui, rect);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut on = cfg.farm.on;
                    if switch(ui, &mut on, "").changed() {
                        self.m.farm(id, on);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(bold(if cfg.farm.mode == FarmMode::Farma { "Farma jabłek" } else { "Sprzedawanie jabłek" }));
                        let note = match (cfg.farm.on, online) {
                            _ if !v.farm_note.is_empty() && (online || !cfg.farm.on) => v.farm_note.clone(),
                            (false, _) => "Wyłączona".into(),
                            (true, false) => "Włączy się, gdy konto wejdzie na serwer".into(),
                            (true, true) if v.open => "Czeka, bo konto jest otwarte w Minecrafcie".into(),
                            (true, true) => "Zaczyna".into(),
                        };
                        let s = &v.stats;
                        let hours = s.ticks as f64 / 72000.0;
                        let mut line = note;
                        if s.ticks > 0 {
                            line += &format!("  •  liście {}  •  jabłka {}", s.cycles, s.apples);
                            if hours > 0.02 && s.apples > 0 {
                                line += &format!(" ({:.0} na godzinę)", s.apples as f64 / hours);
                            }
                            if s.sold > 0 {
                                line += &format!("  •  wystawione staki {}", s.sold);
                            }
                        }
                        ui.add(Label::new(RichText::new(line).color(DIM)).truncate());
                    });
                });
            });
        });
        Frame::new().fill(FIELD).corner_radius(12).inner_margin(14).show(ui, |ui| {
            Panel::bottom("pisanie").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let send = ui.add_enabled_ui(online, |ui| button(ui, "Wyślij", Look::Plain)).inner.clicked();
                        let r = ui.add_enabled_ui(online, |ui| input(ui, &mut self.say, "Napisz na czacie albo /komenda")).inner;
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        if (send || enter) && !self.say.trim().is_empty() {
                            if let Some(h) = self.m.get(id) {
                                h.cmd(Cmd::Say(std::mem::take(&mut self.say)));
                            }
                            r.request_focus();
                        }
                    });
                });
            });
            let Some(h) = self.m.get(id) else { return };
            let lines = h.shared.lines.lock().unwrap();
            if lines.is_empty() {
                ui.centered_and_justified(|ui| ui.label(RichText::new("Tu pojawi się czat i to, co robi konto").color(DIM)));
                return;
            }
            let zone = zone_seconds();
            ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).stick_to_bottom(true).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for l in lines.iter() {
                    let t = l.time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + zone;
                    let color = match l.kind {
                        Kind::Info => DIM,
                        Kind::Chat => TEXT,
                        Kind::Me => GREEN,
                        Kind::Error => RED,
                        Kind::Farm => AMBER,
                    };
                    let mut job = text::LayoutJob::default();
                    let font = FontId::proportional(13.5);
                    job.append(&format!("{:02}:{:02}   ", t / 3600 % 24, t / 60 % 60), 0.0, TextFormat::simple(font.clone(), Color32::from_rgb(0x62, 0x69, 0x76)));
                    job.append(&l.text, 0.0, TextFormat::simple(font, color));
                    ui.add(Label::new(job).wrap().selectable(true));
                }
            });
        });
    }

    /// Formularz z paskiem zapisu na dole, ktory pokazuje sie dopiero po zmianie.
    fn with_save(&mut self, ui: &mut Ui, form: impl FnOnce(&mut App, &mut Ui)) {
        let new = self.page == Page::New;
        if new || self.draft != self.base {
            Panel::bottom("zapis").show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 10, ..Margin::ZERO })).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, if new { "Dodaj konto" } else { "Zapisz" }, Look::Main).clicked() {
                        self.save();
                    }
                    if !new && button(ui, "Cofnij zmiany", Look::Plain).clicked() {
                        self.stop_login();
                        self.draft = self.base.clone();
                    }
                    let (d, b) = (&self.draft, &self.base);
                    let moved = (&d.nick, &d.server, &d.proxy, d.premium) != (&b.nick, &b.server, &b.proxy, b.premium);
                    if !new && moved && self.view(&b.id).status != Status::Stopped {
                        ui.label(RichText::new("Po zapisaniu konto połączy się od nowa").color(AMBER));
                    }
                });
            });
        }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            form(self, ui);
        });
    }

    // ---- okna z pytaniem i komunikaty ----

    fn dialogs(&mut self, ctx: &Context) {
        let Some(ask) = &self.ask else { return };
        let (title, text, yes) = match ask {
            Ask::Delete(id) => {
                let nick = self.m.store.account(id).map(|a| a.nick).unwrap_or_default();
                (format!("Usunąć konto {nick}?"), "Zniknie z tej aplikacji razem z ustawieniami. Samo konto na serwerze zostaje.".to_owned(), "Usuń")
            }
            Ask::Close => {
                let n = self.m.running();
                let who = if n == 1 { "1 konto jest teraz włączone".to_owned() } else { format!("Włączonych kont: {n}") };
                ("Zamknąć program?".into(), format!("{who}. Po zamknięciu wyjdą z serwera."), "Zamknij i rozłącz")
            }
        };
        let mut answer = None;
        let modal = Modal::new(Id::unique("pytanie")).frame(card().inner_margin(22).stroke(Stroke::new(1.0, LINE))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(bold(title).size(18.0));
            ui.add(Label::new(RichText::new(text).color(DIM)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, yes, Look::Danger).clicked() {
                    answer = Some(true);
                }
                if button(ui, "Zostaw", Look::Plain).clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() {
            answer = Some(false);
        }
        let Some(answer) = answer else { return };
        match self.ask.take() {
            Some(Ask::Delete(id)) if answer => {
                self.m.remove(&id);
                let next = self.m.store.data().accounts.first().map_or(Page::New, |a| Page::Account(a.id.clone()));
                self.go(next);
                self.toast("Usunięto konto", true);
            }
            Some(Ask::Close) if answer => {
                self.leaving = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            _ => {}
        }
    }

    fn show_toast(&mut self, ctx: &Context) {
        let Some((text, good, until)) = &self.toast else { return };
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(left);
        let color = if *good { GREEN } else { RED };
        let area = Area::new(Id::unique("komunikat")).anchor(Align2::CENTER_TOP, [129.0, 14.0]).order(Order::Tooltip);
        let r = area.show(ctx, |ui| {
            Frame::new().fill(HOVER).stroke(Stroke::new(1.0, color)).corner_radius(10).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
                ui.set_max_width(420.0);
                ui.add(Label::new(text).wrap());
            });
        });
        if r.response.interact(Sense::click()).clicked() {
            self.toast = None;
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.receive();
        let running = self.m.running() > 0;
        if running != self.awake {
            self.awake = running;
            keep_awake(running);
        }
        if ctx.input(|i| i.viewport().close_requested()) && running && !self.leaving {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.ask = Some(Ask::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        Panel::left("lista").exact_size(258.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(SIDE).inner_margin(14)).show(ui, |ui| self.sidebar(ui));
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(24, 20))).show(ui, |ui| match self.page.clone() {
            Page::Account(id) => self.account(ui, &id),
            Page::New => self.new_account(ui),
            Page::Game => self.game(ui),
        });
        let ctx = ui.ctx().clone();
        self.dialogs(&ctx);
        self.show_toast(&ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        keep_awake(false);
        self.m.quit();
    }
}

fn state_word(v: &View) -> (&'static str, Color32) {
    match v.status {
        Status::Online if v.open => ("Otwarte w Minecrafcie", GREEN),
        Status::Online => ("Na serwerze", GREEN),
        Status::Connecting => ("Łączy się", AMBER),
        Status::Waiting => ("Czeka", AMBER),
        Status::Stopped if !v.detail.is_empty() => ("Wyłączone z powodu błędu", RED),
        Status::Stopped => ("Wyłączone", Color32::from_rgb(0x6c, 0x73, 0x80)),
    }
}

fn memory_total() -> u64 {
    let mut s = sysinfo::System::new();
    s.refresh_memory();
    s.total_memory()
}

fn memory_used() -> u64 {
    static SYSTEM: Mutex<Option<sysinfo::System>> = Mutex::new(None);
    let mut s = SYSTEM.lock().unwrap();
    let s = s.get_or_insert_with(sysinfo::System::new);
    let Ok(me) = sysinfo::get_current_pid() else { return 0 };
    s.refresh_processes_specifics(sysinfo::ProcessesToUpdate::Some(&[me]), true, sysinfo::ProcessRefreshKind::nothing().with_memory());
    s.process(me).map_or(0, |p| p.memory())
}

/// O ile sekund zegar na scianie rozni sie od UTC.
#[cfg(windows)]
fn zone_seconds() -> i64 {
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};
    // SAFETY: obie funkcje tylko wypelniaja podana strukture.
    let (local, utc) = unsafe {
        let (mut l, mut u) = (std::mem::zeroed(), std::mem::zeroed());
        GetLocalTime(&mut l);
        GetSystemTime(&mut u);
        (l, u)
    };
    let minutes = (local.wHour as i64 - utc.wHour as i64) * 60 + local.wMinute as i64 - utc.wMinute as i64;
    ((minutes + 5).div_euclid(15) * 15 + 1440) % 1440 * 60
}

#[cfg(not(windows))]
fn zone_seconds() -> i64 {
    0
}

/// Uspiony laptop rozlaczylby wszystkie konta.
#[cfg(windows)]
fn keep_awake(on: bool) {
    use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
    // SAFETY: zwykle wywolanie systemu bez wskaznikow.
    unsafe { SetThreadExecutionState(if on { ES_CONTINUOUS | ES_SYSTEM_REQUIRED } else { ES_CONTINUOUS }) };
}

#[cfg(not(windows))]
fn keep_awake(_: bool) {}
