//! Okno programu.
mod forms;
mod pixels;
mod screen;
mod stats;
mod theme;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use eframe::egui::*;
use konta::auth;
use konta::engine::{Cmd, Kind, Status, View};
use konta::manager::Manager;
use konta::ore::kind_name;
use konta::store::{AccountCfg, Store};
use konta::{net, shortcut, update};

use pixels::*;
use stats::Shown;
pub use theme::icon;
use theme::*;

#[derive(Clone, PartialEq)]
enum Page {
    Stats,
    Account(String),
    /// Ustawienia kopania dla kilku kont naraz.
    Many(Vec<String>),
    New,
    Game,
}

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Live,
    Stats,
    Mine,
    Account,
}

/// Wyniki prac robionych w tle, zeby okno nigdy nie stalo.
enum Done {
    Toast(String, bool),
    Opened(String, Result<(), String>),
    Proxy(u64, Result<String, String>),
    Code(u64, auth::Code),
    Login(u64, Result<(String, String), String>),
    Memory(u64),
    Update(Update),
}

/// Szukanie nowej wersji programu.
enum Update {
    Off,
    Busy,
    Newest,
    Ready(String),
    Failed(String),
}

enum Login {
    Asking,
    Code(auth::Code),
    Failed(String),
}

/// Test proxy: trwa albo ma wynik.
enum Check {
    Running,
    Ready(Result<String, String>),
}

enum Ask {
    Delete(String),
    Close,
    /// Uruchomienie pobranej wersji, gdy konta graja albo cos jest niezapisane.
    Restart,
    /// Wyjscie z formularza, w ktorym sa niezapisane zmiany.
    Leave(Page),
}

enum Answer {
    Yes,
    Drop,
    Stay,
}

pub struct App {
    m: Arc<Manager>,
    page: Page,
    tab: Tab,
    /// Ustawienia w trakcie zmiany i te, od ktorych zaczeto.
    draft: AccountCfg,
    base: AccountCfg,
    show_password: bool,
    proxy: Option<Check>,
    proxy_id: u64,
    login: Option<Login>,
    login_id: u64,
    login_stop: Arc<AtomicBool>,
    say: String,
    /// Wpisywana nazwa wlasnego bloku.
    block: String,
    /// Obrazy z kont i te, ktore maja wlasne okienko.
    screens: std::collections::HashMap<String, screen::Shared>,
    windows: Vec<String>,
    gallery: Arc<konta::preview::Gallery>,
    toast: Option<(String, bool, Instant)>,
    ask: Option<Ask>,
    leaving: bool,
    /// Konta, dla ktorych wlasnie wlacza sie gra.
    opening: Vec<String>,
    shown: Shown,
    /// Konta zaznaczone w tabeli.
    picked: Vec<String>,
    memory: u64,
    total: u64,
    awake: bool,
    /// Konta, o ktorych captchy juz dalismy znac.
    captcha: Vec<String>,
    exe: PathBuf,
    update: Update,
    checked: Instant,
    /// Zaraz po wlaczeniu programu nowa wersja moze uruchomic sie bez pytania.
    fresh: Option<Instant>,
    /// Po zamknieciu wlacza sie nowa wersja.
    restart: bool,
    /// Konta grajace w chwili aktualizacji.
    resume: Vec<String>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
}

pub fn start(cc: &eframe::CreationContext, store: Arc<Store>, door: std::net::TcpListener, resume: Option<Vec<String>>) -> App {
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
    let notice = store.notice.clone().or_else(|| resume.as_ref().map(|_| format!("Program działa już w wersji {}", update::VERSION)));
    let exe = std::env::current_exe().unwrap_or_default();
    let (keep, path) = (store.clone(), exe.clone());
    std::thread::spawn(move || {
        shortcut::keep(&keep, &path);
        update::clean(&path);
    });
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
        proxy_id: 0,
        login: None,
        login_id: 0,
        login_stop: Arc::default(),
        say: String::new(),
        block: String::new(),
        screens: Default::default(),
        windows: Vec::new(),
        gallery: Default::default(),
        toast: notice.map(|n| (n, true, Instant::now() + Duration::from_secs(12))),
        ask: None,
        leaving: false,
        opening: Vec::new(),
        shown: Shown::default(),
        picked: Vec::new(),
        memory: 0,
        total,
        awake: false,
        captcha: Vec::new(),
        exe,
        update: Update::Off,
        checked: Instant::now(),
        // Tuz po aktualizacji program nie uruchamia sie sam jeszcze raz.
        fresh: resume.is_none().then(Instant::now),
        restart: false,
        resume: Vec::new(),
        tx,
        rx,
    };
    if !app.m.store.data().accounts.is_empty() {
        app.go(Page::Stats);
    }
    if let Some(ids) = resume {
        app.m.start_these(|id| ids.iter().any(|i| i == id));
    }
    if app.m.store.data().updates {
        app.check_update(&cc.egui_ctx);
    }
    app
}

impl App {
    fn go(&mut self, page: Page) {
        self.stop_login();
        self.base = match &page {
            Page::Account(id) => self.m.store.account(id).unwrap_or_default(),
            Page::Many(ids) => AccountCfg { dig: ids.iter().find_map(|id| self.m.store.account(id)).unwrap_or_default().dig, ..Default::default() },
            _ => AccountCfg::default(),
        };
        self.draft = self.base.clone();
        if page == Page::New
            && let Some(last) = self.m.store.data().accounts.last()
        {
            // Zwykle wszystkie konta graja na tym samym serwerze.
            self.draft.server = last.server.clone();
            self.draft.mode = last.mode.clone();
            self.base = self.draft.clone();
        }
        self.forget_proxy();
        self.show_password = false;
        self.say.clear();
        self.page = page;
    }

    /// Przejscie na zadanie uzytkownika. Niezapisane zmiany nie moga przepasc bez pytania.
    fn visit(&mut self, page: Page) {
        if page == self.page {
            return;
        }
        if self.draft != self.base {
            self.ask = Some(Ask::Leave(page));
        } else {
            self.go(page);
        }
    }

    /// Wynik starego testu nie moze pokazac sie przy innym proxy.
    fn forget_proxy(&mut self) {
        self.proxy = None;
        self.proxy_id += 1;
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
                Done::Toast(text, good) => self.toast(text, good),
                Done::Opened(id, r) => {
                    self.opening.retain(|o| *o != id);
                    match r {
                        Ok(()) => self.toast("Gra się uruchamia i sama wejdzie na konto", true),
                        Err(e) => self.toast(e, false),
                    }
                }
                Done::Proxy(id, r) if id == self.proxy_id => self.proxy = Some(Check::Ready(r)),
                Done::Code(id, code) if id == self.login_id => self.login = Some(Login::Code(code)),
                Done::Login(id, r) if id == self.login_id => match r {
                    Ok((key, name)) => {
                        (self.draft.token, self.draft.nick, self.draft.premium) = (key, name, true);
                        self.login = None;
                    }
                    Err(e) => self.login = Some(Login::Failed(e)),
                },
                Done::Memory(b) => self.memory = b,
                Done::Update(u) => self.update = u,
                _ => {}
            }
        }
        if let Some(p) = self.m.store.problem() {
            self.toast(p, false);
        }
        // Zmiany zrobione poza formularzem: kopanie wlacza sie w podgladzie, a klucz premium odnawia sie przy kazdym wejsciu.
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
            if d.dig.on == b.dig.on {
                d.dig.on = now.dig.on;
            }
            if d.dig.chest == b.dig.chest {
                d.dig.chest = now.dig.chest;
            }
            (d.port, d.mine) = (now.port, now.mine.clone());
            self.base = now;
        }
    }

    // ---- aktualizacje ----

    fn check_update(&mut self, ctx: &Context) {
        if !update::supported() || matches!(self.update, Update::Busy | Update::Ready(_)) {
            return;
        }
        (self.update, self.checked) = (Update::Busy, Instant::now());
        let exe = self.exe.clone();
        self.background(ctx, move |_| {
            Done::Update(match update::run(&exe) {
                Ok(Some(v)) => Update::Ready(v),
                Ok(None) => Update::Newest,
                Err(e) => Update::Failed(e.msg),
            })
        });
    }

    /// Szuka nowej wersji co godzine, a pobrana uruchamia od razu tylko wtedy, gdy nikomu to nie przeszkodzi.
    fn watch_update(&mut self, ctx: &Context) {
        if self.checked.elapsed() > Duration::from_secs(3600) && self.m.store.data().updates {
            self.check_update(ctx);
        }
        let idle = self.m.running() == 0 && self.draft == self.base && self.ask.is_none() && self.login.is_none() && self.opening.is_empty();
        if matches!(self.update, Update::Ready(_)) && self.fresh.take().is_some_and(|t| t.elapsed() < Duration::from_secs(40)) && idle {
            self.restart(ctx);
        }
    }

    fn ask_restart(&mut self, ctx: &Context) {
        if self.m.running() > 0 || self.draft != self.base {
            self.ask = Some(Ask::Restart);
        } else {
            self.restart(ctx);
        }
    }

    fn restart(&mut self, ctx: &Context) {
        self.resume = self.m.running_ids();
        (self.restart, self.leaving) = (true, true);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    /// Przy nowej captchy: komunikat i migajaca ikona na pasku Windows.
    fn watch_captcha(&mut self, ctx: &Context) {
        let accounts = self.m.store.data().accounts;
        let now: Vec<String> = accounts.iter().filter(|a| self.view(&a.id).captcha).map(|a| a.id.clone()).collect();
        if let Some(new) = accounts.iter().find(|a| now.contains(&a.id) && !self.captcha.contains(&a.id)) {
            self.toast(format!("Konto {}: wymagana captcha", new.nick), false);
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Critical));
        }
        self.captcha = now;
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

    /// false, gdy formularz wymaga poprawki.
    fn save(&mut self) -> bool {
        if let Page::Many(ids) = &self.page {
            self.m.set_mine(ids, &self.draft.dig);
            let text = format!("Zapisano ustawienia kopania. Zmienione konta: {}", ids.len());
            self.picked.clear();
            self.go(Page::Stats);
            self.toast(text, true);
            return true;
        }
        match self.m.put(self.draft.clone()) {
            Ok(id) => {
                let new = self.page == Page::New;
                self.go(Page::Account(id));
                if new {
                    self.tab = Tab::Live;
                }
                self.toast(if new { "Dodano konto. Teraz kliknij Uruchom" } else { "Zapisano" }, true);
                true
            }
            Err(e) => {
                self.toast(e, false);
                false
            }
        }
    }

    // ---- lewa strona ----

    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            pickaxe(ui, rect);
            ui.label(bold("Konta Minecraft").size(18.0));
        });
        ui.add_space(8.0);
        let accounts = self.m.store.data().accounts;
        Panel::bottom("dol").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
            ui.add_space(8.0);
            if let Update::Ready(v) = &self.update {
                let text = format!("Uruchom nową wersję {v}");
                if ui.vertical_centered_justified(|ui| button(ui, &text, Look::Main)).inner.clicked() {
                    self.ask_restart(ui.ctx());
                }
                ui.add_space(2.0);
            }
            if ui.vertical_centered_justified(|ui| button(ui, "+  Dodaj konto", Look::Soft)).inner.clicked() {
                self.visit(Page::New);
            }
            let note = if self.m.store.data().game.is_some() { "Okno gry i aktualizacje" } else { "Zapamiętaj swoją grę" };
            if self.row(ui, Page::Game, "Ustawienia programu", note, Mark::Art(&GRASS), "") {
                self.visit(Page::Game);
            }
        });
        if !accounts.is_empty() {
            if self.row(ui, Page::Stats, "Przegląd", "Statystyki wszystkich kont", Mark::Art(&CHART), "") {
                self.visit(Page::Stats);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = 18.0;
                ui.add_space(12.0);
                ui.label(dim(format!("Konta ({})", accounts.len())));
            });
        }
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            for a in &accounts {
                let v = self.view(&a.id);
                let (word, color) = state_word(&v);
                let word = if v.detail.is_empty() || v.status == Status::Online { note(&v).unwrap_or(word) } else { word };
                let pace = self.pace(&a.id, None).map_or(String::new(), |p| format!("{}/h", stats::whole(p)));
                if self.row(ui, Page::Account(a.id.clone()), &a.nick, word, Mark::Face(color), &pace) {
                    self.visit(Page::Account(a.id.clone()));
                }
            }
        });
    }

    /// Pozycja listy: obrazek, nazwa, opis i po prawej rudy na godzine.
    fn row(&self, ui: &mut Ui, page: Page, name: &str, note: &str, mark: Mark, right: &str) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click());
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let on = self.page == page;
        let fill = if on { HOVER } else if r.hovered() || r.has_focus() { CARD } else { SIDE };
        ui.painter().rect_filled(rect, 12, fill);
        if on {
            let bar = Rect::from_center_size(pos2(rect.left() + 1.5, rect.center().y), vec2(3.0, 24.0));
            ui.painter().rect_filled(bar, 2, GREEN);
        }
        let art = |size: f32| Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), vec2(size, size));
        match mark {
            Mark::Face(state) => {
                face(ui, art(32.0), name);
                ui.painter().circle(pos2(rect.left() + 44.0, rect.center().y + 15.0), 6.0, state, Stroke::new(2.5, fill));
            }
            Mark::Art(a) => pixels(ui, art(24.0), a),
        }
        let left = rect.left() + 56.0;
        let right = ui.painter().layout_no_wrap(right.to_owned(), FontId::new(13.0, FontFamily::Name("gruby".into())), TEXT);
        let gap = if right.is_empty() { 0.0 } else { right.size().x + 8.0 };
        let line = |text: RichText, gap: f32| WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), rect.right() - 10.0 - gap - left, TextStyle::Body);
        let (title, below) = (line(bold(name), gap), line(dim(note), 0.0));
        ui.painter().galley(pos2(left, rect.top() + 8.0), title, TEXT);
        ui.painter().galley(pos2(left, rect.top() + 28.0), below, DIM);
        ui.painter().galley(pos2(rect.right() - 10.0 - right.size().x, rect.top() + 9.0), right, TEXT);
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
                    let through = match net::parse_proxy(&cfg.proxy) {
                        Ok(None) => "bez proxy".into(),
                        Ok(Some(p)) => format!("proxy {}", p.host),
                        Err(_) => "proxy do poprawienia".into(),
                    };
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(RichText::new(word).color(color));
                        ui.add(Label::new(RichText::new(format!("{}, {through}", cfg.server)).color(DIM)).truncate());
                    });
                });
            });
        });
        ui.add_space(6.0);
        let help = "Serwer sprawdza, czy gra człowiek. Kliknij „Otwórz w Minecrafcie” i przejdź captchę. Po zamknięciu gry konto wróci do pracy.";
        let refused = format!("{}. Konto nie będzie próbować w kółko. Wejdź na serwer tym nickiem w zwykłym Minecrafcie, przejdź weryfikację i dopiero wtedy kliknij „Uruchom”.", v.detail);
        let detail = if v.captcha { help } else if v.refused { &refused } else { v.detail.as_str() };
        if !detail.is_empty() {
            let color = if v.captcha || v.refused { ORANGE } else if v.status == Status::Stopped { RED } else { AMBER };
            Frame::new().fill(CARD).corner_radius(10).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(RichText::new(detail).color(color)).wrap().selectable(true));
            });
        }
        ui.horizontal(|ui| {
            choice(ui, &mut self.tab, &[(Tab::Live, "Podgląd"), (Tab::Stats, "Statystyki"), (Tab::Mine, "Kopanie"), (Tab::Account, "Ustawienia")]);
        });
        ui.add_space(2.0);
        // Staly identyfikator: pojawienie sie komunikatu wyzej nie moze przerwac pisania w polu.
        ui.scope_builder(UiBuilder::new().scope_id(Id::unique(("zakladka", id, self.tab as u8))), |ui| match self.tab {
            Tab::Live => self.live(ui, id, &cfg, &v),
            Tab::Stats => self.account_stats(ui, id),
            Tab::Mine => self.with_save(ui, |app, ui| app.mine_form(ui)),
            Tab::Account => self.with_save(ui, |app, ui| app.account_form(ui)),
        });
    }

    fn main_buttons(&mut self, ui: &mut Ui, id: &str, v: &View) {
        if v.status == Status::Stopped {
            if button(ui, "Uruchom", Look::Main).clicked() {
                self.m.start(id);
            }
            return;
        }
        let opening = self.opening.iter().any(|o| o == id);
        let ready = v.status == Status::Online && !v.open && !opening;
        let text = if v.open { "Otwarte w Minecrafcie" } else if opening { "Otwieram grę…" } else { "Otwórz w Minecrafcie" };
        // Najpierw przycisk otwierania: drugie, przypadkowe klikniecie w "Uruchom" nie zatrzyma konta.
        let open = ui.add_enabled_ui(ready, |ui| button(ui, text, Look::Main)).inner.clicked();
        if button(ui, "Zatrzymaj", Look::Plain).clicked() {
            self.m.stop(id);
        }
        if open {
            if self.m.store.data().game.is_none() {
                self.visit(Page::Game);
                return self.toast("Najpierw raz zapamiętaj swoją grę", false);
            }
            self.opening.push(id.to_owned());
            let id = id.to_owned();
            self.background(ui.ctx(), move |m| {
                let r = m.open(&id);
                Done::Opened(id, r)
            });
        }
    }

    fn screen(&mut self, id: &str) -> Option<screen::Shared> {
        let nick = self.m.store.account(id)?.nick;
        let handle = self.m.get(id)?;
        let new = || screen::new(nick.clone(), handle, self.m.store.clone(), self.gallery.clone());
        let s = self.screens.entry(id.to_owned()).or_insert_with(new).clone();
        s.lock().unwrap().nick = nick;
        Some(s)
    }

    /// Male okienka z obrazem. Znikaja razem z kontem.
    fn small_windows(&mut self, ctx: &Context) {
        for id in self.windows.clone() {
            match self.screen(&id) {
                Some(s) if !std::mem::take(&mut s.lock().unwrap().closed) => screen::window(ctx, &id, &s),
                _ => self.windows.retain(|w| *w != id),
            }
        }
        self.screens.retain(|id, _| self.m.get(id).is_some());
    }

    fn live(&mut self, ui: &mut Ui, id: &str, cfg: &AccountCfg, v: &View) {
        let online = v.status == Status::Online;
        let or = |t: String| if online { t } else { "–".into() };
        let tiles = [
            ("Życie", or(format!("{} / 20", v.health)), if online && v.health <= 6 { RED } else { TEXT }, Some((&HEART, v.health))),
            ("Głód", or(format!("{} / 20", v.food)), if online && v.food <= 6 { AMBER } else { TEXT }, Some((&MEAT, v.food))),
            ("Pozycja", v.pos.map_or("–".into(), |p| format!("{} {} {}", p.0, p.1, p.2)), TEXT, None),
            ("Gracze na serwerze", or(v.players.to_string()), TEXT, None),
        ];
        ui.columns(4, |c| {
            for (ui, (name, value, color, art)) in c.iter_mut().zip(tiles) {
                card().inner_margin(Margin::symmetric(14, 11)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(62.0);
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.add(Label::new(dim(name)).truncate());
                    ui.add(Label::new(bold(value).size(18.0).color(color)).truncate());
                    if let Some((art, n)) = art {
                        points(ui, art, if online { n } else { 0 });
                    }
                });
            }
        });
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                pickaxe(ui, rect);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut on = cfg.dig.on;
                    if switch(ui, &mut on, "").changed() {
                        self.m.mine(id, on);
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(bold(v.height.map_or("Kopanie".into(), |y| format!("Kopanie na wysokości Y {y}"))));
                        let note = match (cfg.dig.on, online) {
                            _ if !v.note.is_empty() && (online || !cfg.dig.on) => v.note.clone(),
                            (false, _) => "Wyłączone".into(),
                            (true, false) => "Włączy się, gdy konto wejdzie na serwer".into(),
                            (true, true) if v.open => "Czeka, bo konto jest otwarte w Minecrafcie".into(),
                            (true, true) => "Zaczyna".into(),
                        };
                        ui.add(Label::new(RichText::new(note).color(if v.trouble && online { AMBER } else { DIM })).truncate());
                        let s = &v.stats;
                        if s.ticks > 0 {
                            let mut kinds: Vec<(usize, u32)> = s.items.iter().copied().enumerate().filter(|(_, n)| *n > 0).collect();
                            kinds.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                            let list: Vec<String> = kinds.iter().take(4).map(|(k, n)| format!("{} {}", kind_name(*k).to_lowercase(), stats::whole(*n as f64))).collect();
                            let pace = self.pace(id, None).map_or(String::new(), |p| format!("{} rud na godzinę. ", stats::whole(p)));
                            let list = if list.is_empty() { "jeszcze nic".into() } else { list.join(", ") };
                            ui.add(Label::new(format!("{pace}Od włączenia programu: {list}")).truncate());
                        }
                        if let Some((name, dist)) = &v.near {
                            ui.add(Label::new(RichText::new(format!("W pobliżu: {name}, {dist} m")).color(AMBER)).truncate());
                        }
                    });
                });
            });
        });
        if let Some(s) = self.screen(id) {
            let width = (ui.available_width() * 0.42).clamp(250.0, 420.0);
            Panel::right("obraz").exact_size(width).resizable(false).show_separator_line(false).frame(Frame::new().inner_margin(Margin { left: 10, ..Margin::ZERO })).show(ui, |ui| {
                screen::show(ui, &s);
                let open = self.windows.iter().any(|w| w == id);
                if button(ui, if open { "Zamknij okienko" } else { "Otwórz w małym okienku" }, Look::Plain).clicked() {
                    if open { self.windows.retain(|w| w != id) } else { self.windows.push(id.to_owned()) }
                }
            });
        }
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
            Panel::top("logi").show_separator_line(false).frame(Frame::new()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(dim("Czat i dziennik"));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if button(ui, "Kopiuj logi", Look::Plain).clicked() {
                            let lines = h.shared.lines.lock().unwrap().clone();
                            ui.copy_text(report(cfg, v, lines.iter()));
                            self.toast("Skopiowano logi. Możesz je wkleić w rozmowie", true);
                        }
                    });
                });
            });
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
                        Kind::Mine => AMBER,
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
        let many = matches!(self.page, Page::Many(_));
        if new || many || self.draft != self.base {
            Panel::bottom("zapis").show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 10, ..Margin::ZERO })).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if button(ui, if new { "Dodaj konto" } else if many { "Zapisz na zaznaczonych kontach" } else { "Zapisz" }, Look::Main).clicked() {
                        self.save();
                    }
                    if !new && self.draft != self.base && button(ui, "Cofnij zmiany", Look::Plain).clicked() {
                        self.stop_login();
                        self.draft = self.base.clone();
                        self.forget_proxy();
                    }
                    let (d, b) = (&self.draft, &self.base);
                    let moved = (&d.nick, &d.server, &d.proxy, d.premium) != (&b.nick, &b.server, &b.proxy, b.premium);
                    if !new && !many && moved && self.view(&b.id).status != Status::Stopped {
                        ui.label(RichText::new("Po zapisaniu konto połączy się od nowa").color(AMBER));
                    }
                });
            });
        }
        // Pasek zapisu pojawia sie po pierwszej literze. Bez stalego identyfikatora pole tracilo wtedy kursor.
        let id = ui.scope_id().with("formularz");
        ui.scope_builder(UiBuilder::new().scope_id(id), |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                form(self, ui);
            });
        });
    }

    // ---- okna z pytaniem i komunikaty ----

    fn dialogs(&mut self, ctx: &Context) {
        let Some(ask) = &self.ask else { return };
        let (title, text, yes, look) = match ask {
            Ask::Delete(id) => {
                let nick = self.m.store.account(id).map(|a| a.nick).unwrap_or_default();
                (format!("Usunąć konto {nick}?"), "Zniknie z tej aplikacji razem z ustawieniami i statystykami. Samo konto na serwerze zostaje.".to_owned(), "Usuń", Look::Danger)
            }
            Ask::Close => {
                let mut text = match self.m.running() {
                    0 => String::new(),
                    1 => "1 konto jest teraz włączone. Po zamknięciu wyjdzie z serwera. ".to_owned(),
                    n => format!("Włączonych kont: {n}. Po zamknięciu wyjdą z serwera. "),
                };
                if self.draft != self.base {
                    text += "Niezapisane zmiany przepadną.";
                }
                ("Zamknąć program?".into(), text, "Zamknij", Look::Danger)
            }
            Ask::Restart => {
                let mut text = if self.m.running() > 0 { "Włączone konta wyjdą na chwilę z serwera i same wrócą. ".to_owned() } else { String::new() };
                if self.draft != self.base {
                    text += "Niezapisane zmiany przepadną.";
                }
                ("Uruchomić nową wersję?".into(), text, "Uruchom", Look::Main)
            }
            Ask::Leave(_) => ("Zapisać zmiany?".into(), "W tym formularzu są zmiany, których nie zapisano.".to_owned(), "Zapisz", Look::Main),
        };
        let leave = matches!(ask, Ask::Leave(_));
        let mut answer = None;
        let modal = Modal::new(Id::unique("pytanie")).frame(card().inner_margin(22).stroke(Stroke::new(1.0, LINE))).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.label(bold(title).size(18.0));
            ui.add(Label::new(RichText::new(text).color(DIM)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, yes, look).clicked() {
                    answer = Some(Answer::Yes);
                }
                if leave && button(ui, "Nie zapisuj", Look::Danger).clicked() {
                    answer = Some(Answer::Drop);
                }
                if button(ui, if leave { "Wróć" } else { "Zostaw" }, Look::Plain).clicked() {
                    answer = Some(Answer::Stay);
                }
            });
        });
        if modal.should_close() {
            answer = Some(Answer::Stay);
        }
        let Some(answer) = answer else { return };
        match (self.ask.take(), answer) {
            (Some(Ask::Delete(id)), Answer::Yes) => {
                self.m.remove(&id);
                self.go(if self.m.store.data().accounts.is_empty() { Page::New } else { Page::Stats });
                self.toast("Usunięto konto", true);
            }
            (Some(Ask::Close), Answer::Yes) => {
                self.leaving = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            (Some(Ask::Restart), Answer::Yes) => self.restart(ctx),
            (Some(Ask::Leave(page)), Answer::Yes) => {
                if self.save() {
                    self.go(page);
                }
            }
            (Some(Ask::Leave(page)), Answer::Drop) => self.go(page),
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
        let area = Area::new(Id::unique("komunikat")).anchor(Align2::CENTER_TOP, [132.0, 14.0]).order(Order::Tooltip);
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
        self.watch_captcha(ctx);
        self.watch_update(ctx);
        let running = self.m.running() > 0;
        if running != self.awake {
            self.awake = running;
            keep_awake(running);
        }
        if ctx.input(|i| i.viewport().close_requested()) && (running || self.draft != self.base) && !self.leaving {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.ask = Some(Ask::Close);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        Panel::left("lista").exact_size(264.0).resizable(false).show_separator_line(false).frame(Frame::new().fill(SIDE).inner_margin(14)).show(ui, |ui| self.sidebar(ui));
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::symmetric(24, 20))).show(ui, |ui| match self.page.clone() {
            Page::Stats => self.overview(ui),
            Page::Account(id) => self.account(ui, &id),
            Page::Many(ids) => self.many(ui, &ids),
            Page::New => self.new_account(ui),
            Page::Game => drop(ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(ui.available_width() - 12.0);
                self.game(ui);
            })),
        });
        let ctx = ui.ctx().clone();
        self.small_windows(&ctx);
        self.dialogs(&ctx);
        self.show_toast(&ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        keep_awake(false);
        self.m.quit();
        if self.restart {
            let _ = update::restart(&self.exe, &self.resume);
        }
    }
}

/// Obrazek po lewej stronie wiersza.
enum Mark {
    Art(&'static [&'static str; 8]),
    /// Twarz konta z kropka stanu.
    Face(Color32),
}

/// Dziennik do wklejenia w rozmowie. Bez hasla i bez adresu proxy.
fn report<'a>(cfg: &AccountCfg, v: &View, lines: impl Iterator<Item = &'a konta::engine::Line>) -> String {
    let proxy = net::parse_proxy(&cfg.proxy).ok().flatten();
    let mut out = format!("Konta Minecraft {}, serwer {}, {}\n", update::VERSION, cfg.server, if proxy.is_some() { "z proxy" } else { "bez proxy" });
    out += &format!("Stan: {}. {}\n", state_word(v).0, v.detail);
    out += &format!("Kopanie: {}, {}. Pozycja: {:?}, życie {}, głód {}\n", if cfg.dig.on { "włączone" } else { "wyłączone" }, v.note, v.pos, v.health, v.food);
    let zone = zone_seconds();
    for l in lines {
        let t = l.time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) + zone;
        out += &format!("{:02}:{:02}:{:02} {}\n", t / 3600 % 24, t / 60 % 60, t % 60, l.text);
    }
    let secrets = [proxy.as_ref().map_or("", |p| p.host.as_str()), proxy.as_ref().map_or("", |p| p.user.as_str()), proxy.as_ref().map_or("", |p| p.pass.as_str()), cfg.password.as_str()];
    secrets.into_iter().filter(|s| s.len() > 2).fold(out, |o, s| o.replace(s, "***"))
}

/// Co konto wlasnie robi albo dlaczego nie dziala.
fn note(v: &View) -> Option<&str> {
    if !v.detail.is_empty() {
        return Some(&v.detail);
    }
    (v.status == Status::Online && !v.open && !v.captcha && !v.note.is_empty()).then_some(&v.note)
}

fn state_word(v: &View) -> (&'static str, Color32) {
    match v.status {
        Status::Online if v.captcha => ("Wymagana captcha", ORANGE),
        Status::Online if v.open => ("Otwarte w Minecrafcie", GREEN),
        Status::Online => ("Na serwerze", GREEN),
        Status::Connecting => ("Łączy się", AMBER),
        Status::Waiting => ("Czeka", AMBER),
        Status::Stopped if v.refused => ("Weryfikacja na serwerze", ORANGE),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logi_bez_sekretow() {
        let cfg = AccountCfg { proxy: "10.20.30.40:1080:janek:tajne".into(), password: "haslo123".into(), server: "a.pl".into(), ..Default::default() };
        let line = |t: &str| konta::engine::Line { time: UNIX_EPOCH, kind: Kind::Info, text: t.into() };
        let lines = [line("Łączę z a.pl przez proxy 10.20.30.40:1080"), line("Wpisz /login haslo123")];
        let out = report(&cfg, &View::default(), lines.iter());
        assert!(out.contains("Łączę z a.pl") && out.contains("z proxy"));
        assert!(["10.20.30.40", "janek", "tajne", "haslo123"].iter().all(|s| !out.contains(s)), "{out}");
    }
}
