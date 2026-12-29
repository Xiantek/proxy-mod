//! Strona „Przeglad” ze statystykami wszystkich kont i wykres.
use eframe::egui::*;
use konta::engine::{Status, View};
use konta::history::{Sum, minute};
use konta::ore::{KINDS, kind_name};
use konta::store::AccountCfg;

use super::pixels::*;
use super::theme::*;
use super::{App, Page, note, state_word, zone_seconds};

/// Kolory linii, sprawdzone pod katem daltonizmu na tle karty. Kolejnosc jest czescia tego sprawdzenia.
const LINES: [Color32; 8] = [
    Color32::from_rgb(0x33, 0x8c, 0xed),
    Color32::from_rgb(0xe7, 0x66, 0x24),
    Color32::from_rgb(0x00, 0xa8, 0x88),
    Color32::from_rgb(0xd2, 0x8e, 0x05),
    Color32::from_rgb(0xe2, 0x4d, 0x8b),
    Color32::from_rgb(0x0a, 0xac, 0x23),
    Color32::from_rgb(0x98, 0x87, 0xef),
    Color32::from_rgb(0xeb, 0x62, 0x63),
];

#[derive(Clone, Copy, PartialEq)]
pub enum Measure {
    Rate,
    Sum,
}

/// Co pokazuje wykres. Konto trzyma swoj kolor, dopoki jest na wykresie.
pub struct Shown {
    pub range: u32,
    pub measure: Measure,
    /// Jeden rodzaj rudy albo wszystkie razem.
    pub kind: Option<usize>,
    lines: [Option<String>; 8],
    hidden: Vec<String>,
}

impl Default for Shown {
    fn default() -> Self {
        Shown { range: 1440, measure: Measure::Rate, kind: None, lines: Default::default(), hidden: Vec::new() }
    }
}

impl Shown {
    fn sync(&mut self, accounts: &[AccountCfg]) {
        let exists = |id: &String| accounts.iter().any(|a| a.id == *id);
        self.lines.iter_mut().for_each(|l| *l = l.take().filter(exists));
        self.hidden.retain(exists);
        for a in accounts {
            if self.place(&a.id).is_none() && !self.hidden.contains(&a.id) && !self.add(&a.id) {
                self.hidden.push(a.id.clone());
            }
        }
    }

    fn place(&self, id: &str) -> Option<usize> {
        self.lines.iter().position(|l| l.as_deref() == Some(id))
    }

    fn add(&mut self, id: &str) -> bool {
        let free = self.lines.iter_mut().find(|l| l.is_none());
        free.map(|l| *l = Some(id.to_owned())).is_some()
    }

    /// false, gdy na wykresie nie ma juz miejsca.
    fn toggle(&mut self, id: &str) -> bool {
        if let Some(i) = self.place(id) {
            self.lines[i] = None;
            self.hidden.push(id.to_owned());
        } else if self.add(id) {
            self.hidden.retain(|h| h != id);
        } else {
            return false;
        }
        true
    }

    fn color(&self, id: &str) -> Option<Color32> {
        self.place(id).map(|i| LINES[i])
    }
}

struct Line {
    name: String,
    color: Color32,
    values: Vec<Option<f64>>,
}

/// Odcinki czasu na wykresie, w minutach UTC.
struct Span {
    from: u32,
    width: u32,
    count: usize,
    now: u32,
}

impl Span {
    /// Gdy historia jest krotsza niz wybrany okres, wykres zaczyna sie tam, gdzie ona.
    fn new(first: Option<u32>, range: u32, now: u32) -> Span {
        let zone = (zone_seconds() / 60) as u32;
        let from = first.unwrap_or(now).max(now.saturating_sub(range)).min(now.saturating_sub(30));
        let width = match now - from {
            0..=60 => 5,
            61..=180 => 10,
            181..=360 => 15,
            361..=720 => 30,
            721..=1440 => 60,
            1441..=4320 => 180,
            _ => 360,
        };
        // Odcinki zaczynaja sie o rownych godzinach zegara na scianie.
        let from = (from + zone) / width * width - zone;
        Span { from, width, count: ((now - from) / width + 1) as usize, now }
    }

    fn end(&self) -> f64 {
        self.now as f64 + 1.0
    }
}

pub fn whole(n: f64) -> String {
    let digits = format!("{n:.0}");
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

fn accounts_word(n: usize) -> String {
    match (n % 10, n % 100) {
        _ if n == 1 => "1 konto".into(),
        (2..=4, h) if !(12..=14).contains(&h) => format!("{n} konta razem"),
        _ => format!("{n} kont razem"),
    }
}

fn rate(s: &Sum, kind: Option<usize>) -> String {
    s.rate(kind).map_or("–".into(), whole)
}

fn time(minutes: u32) -> String {
    match minutes {
        0..60 => format!("{minutes} min"),
        60..600 => format!("{} h {} min", minutes / 60, minutes % 60),
        _ => format!("{} h", minutes / 60),
    }
}

/// Godzina albo data dla minuty w czasie lokalnym.
fn clock(local: u32) -> String {
    format!("{:02}:{:02}", local / 60 % 24, local % 60)
}

fn date(local: u32) -> String {
    // Dzien i miesiac z liczby dni od 1970 roku.
    let z = (local / 1440) as i64 + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    format!("{}.{:02}", doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 })
}

fn round_step(max: f64) -> f64 {
    let rough = max / 4.0;
    let unit = 10f64.powf(rough.log10().floor());
    [1.0, 2.0, if unit >= 10.0 { 2.5 } else { 5.0 }, 5.0, 10.0].into_iter().map(|m| m * unit).find(|s| *s >= rough).unwrap_or(rough).max(1.0)
}

fn chart(ui: &mut Ui, height: f32, span: &Span, lines: &[Line], measure: Measure) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let p = ui.painter().clone();
    let font = FontId::proportional(12.5);
    let all = || lines.iter().flat_map(|l| l.values.iter().flatten().copied());
    if all().next().is_none() {
        let text = if lines.is_empty() { "Zaznacz konta na liście niżej" } else { "Wykres zacznie się rysować, gdy konta będą kopać" };
        let art = Rect::from_center_size(rect.center() - vec2(0.0, 22.0), Vec2::splat(40.0));
        pixels(ui, art, &CHART);
        p.text(rect.center() + vec2(0.0, 22.0), Align2::CENTER_CENTER, text, FontId::proportional(14.5), DIM);
        return;
    }
    let step = round_step(all().fold(8.0, f64::max));
    let top = (all().fold(8.0, f64::max) / step).ceil() * step;
    let plot = Rect::from_min_max(rect.min + vec2(46.0, 10.0), rect.max - vec2(12.0, 26.0));
    let (from, end) = (span.from as f64, span.end());
    let x = |m: f64| lerp(plot.x_range(), ((m - from) / (end - from)) as f32);
    let y = |v: f64| lerp(plot.bottom()..=plot.top(), (v / top) as f32);

    // Kratka przerywana w obie strony, a osie grubsza kreska.
    let grid = Stroke::new(1.0, Color32::from_rgb(0x33, 0x38, 0x43));
    let axis = Stroke::new(2.0, Color32::from_rgb(0x55, 0x5c, 0x6a));
    let mut v = 0.0;
    while v <= top + 0.001 {
        if v > 0.0 {
            p.extend(Shape::dashed_line(&[pos2(plot.left(), y(v)), pos2(plot.right(), y(v))], grid, 5.0, 4.0));
        }
        p.text(pos2(plot.left() - 9.0, y(v)), Align2::RIGHT_CENTER, whole(v), font.clone(), DIM);
        v += step;
    }
    let zone = (zone_seconds() / 60) as u32;
    let most = (plot.width() / 78.0).max(2.0);
    let every = [5, 10, 15, 30, 60, 120, 180, 360, 720, 1440, 2880].into_iter().find(|s| (end - from) as f32 / *s as f32 <= most).unwrap_or(2880);
    let mut at = (span.from + zone).div_ceil(every) * every;
    while ((at - zone) as f64) < end {
        let px = x((at - zone) as f64);
        if px > plot.left() + 4.0 {
            p.extend(Shape::dashed_line(&[pos2(px, plot.top()), pos2(px, plot.bottom())], grid, 5.0, 4.0));
        }
        let label = if every >= 1440 || at.is_multiple_of(1440) { date(at) } else { clock(at) };
        let galley = p.layout_no_wrap(label, font.clone(), DIM);
        let left = (px - galley.size().x / 2.0).clamp(plot.left() - 10.0, rect.right() - galley.size().x);
        p.galley(pos2(left, plot.bottom() + 8.0), galley, DIM);
        at += every;
    }
    p.line_segment([plot.left_top(), plot.left_bottom()], axis);
    p.line_segment([plot.left_bottom(), plot.right_bottom()], axis);

    // Suma jest znana na koncu odcinka, tempo dotyczy jego srodka.
    let place = |i: usize| {
        let start = from + i as f64 * span.width as f64;
        let stop = (start + span.width as f64).min(end);
        x(if measure == Measure::Sum { stop } else { (start + stop) / 2.0 })
    };
    let hover = r.hover_pos().filter(|h| plot.expand(8.0).contains(*h)).map(|h| {
        (0..span.count).min_by(|a, b| (place(*a) - h.x).abs().total_cmp(&(place(*b) - h.x).abs())).unwrap_or(0)
    });
    if let Some(i) = hover {
        p.line_segment([pos2(place(i), plot.top()), pos2(place(i), plot.bottom())], Stroke::new(1.0, DIM));
    }
    for l in lines {
        let mut part: Vec<Pos2> = Vec::new();
        let draw = |part: &mut Vec<Pos2>| {
            let points = std::mem::take(part);
            match points.len() {
                0 => {}
                1 => drop(p.circle_filled(points[0], 3.5, l.color)),
                _ => {
                    // Obwodka w kolorze tla rozdziela linie, ktore sie przecinaja.
                    p.line(points.clone(), Stroke::new(5.5, CARD));
                    p.line(points.clone(), Stroke::new(3.0, l.color));
                    for q in points {
                        p.circle_filled(q, 1.5, l.color);
                    }
                }
            }
        };
        for (i, v) in l.values.iter().enumerate() {
            match v {
                Some(v) => part.push(pos2(place(i), y(*v))),
                None => draw(&mut part),
            }
        }
        draw(&mut part);
    }
    let last = |l: &Line| l.values.iter().rposition(Option::is_some);
    for l in lines {
        if let Some(i) = hover.or(last(l))
            && let Some(v) = l.values[i]
        {
            p.circle(pos2(place(i), y(v)), 4.5, l.color, Stroke::new(2.0, CARD));
        }
    }
    if let Some(i) = hover {
        let start = span.from + zone + i as u32 * span.width;
        let stop = (start + span.width).min(span.now + zone + 1);
        let day = if span.count as u32 * span.width > 1440 { format!("{}, ", date(start)) } else { String::new() };
        let title = if measure == Measure::Sum { format!("{day}do {}", clock(stop)) } else { format!("{day}{}–{}", clock(start), clock(stop)) };
        let mut rows: Vec<(&Line, f64)> = lines.iter().filter_map(|l| Some((l, l.values[i]?))).collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        tooltip(ui, pos2(place(i), r.hover_pos().map_or(plot.top(), |h| h.y)), rect, &title, &rows);
    }
}

fn tooltip(ui: &Ui, at: Pos2, area: Rect, title: &str, rows: &[(&Line, f64)]) {
    let p = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, Id::unique("dymek wykresu")));
    let font = FontId::proportional(13.5);
    let strong = FontId::new(13.5, FontFamily::Name("gruby".into()));
    let head = p.layout_no_wrap(title.to_owned(), FontId::proportional(12.5), DIM);
    let rows: Vec<_> = rows.iter().map(|(l, v)| (l.color, p.layout_no_wrap(whole(*v), strong.clone(), TEXT), p.layout_no_wrap(l.name.clone(), font.clone(), DIM))).collect();
    let empty = rows.is_empty().then(|| p.layout_no_wrap("Żadne konto nie kopało".into(), font.clone(), DIM));
    let number = rows.iter().map(|r| r.1.size().x).fold(0.0, f32::max);
    let name = rows.iter().map(|r| r.2.size().x).fold(0.0, f32::max);
    let width = (22.0 + number + 8.0 + name).max(head.size().x).max(empty.as_ref().map_or(0.0, |g| g.size().x)) + 24.0;
    let height = 38.0 + rows.len().max(1) as f32 * 21.0;
    let left = if at.x + 14.0 + width > area.right() { at.x - 14.0 - width } else { at.x + 14.0 };
    let screen = ui.ctx().content_rect();
    let top = (at.y - height / 2.0).clamp(screen.top() + 6.0, (screen.bottom() - height - 6.0).max(screen.top() + 6.0));
    let rect = Rect::from_min_size(pos2(left, top), vec2(width, height));
    p.rect(rect, 10, HOVER, Stroke::new(1.0, Color32::from_rgb(0x46, 0x4c, 0x5a)), StrokeKind::Inside);
    p.galley(rect.min + vec2(12.0, 9.0), head, DIM);
    if let Some(g) = empty {
        p.galley(rect.min + vec2(12.0, 30.0), g, DIM);
    }
    for (i, (color, value, who)) in rows.into_iter().enumerate() {
        let y = rect.top() + 30.0 + i as f32 * 21.0;
        p.line_segment([pos2(rect.left() + 12.0, y + 9.0), pos2(rect.left() + 26.0, y + 9.0)], Stroke::new(3.0, color));
        p.galley(pos2(rect.left() + 34.0 + number - value.size().x, y), value, TEXT);
        p.galley(pos2(rect.left() + 42.0 + number, y), who, DIM);
    }
}

/// Obrazek na kafelku.
enum Pic {
    Pickaxe,
    Ore(usize),
    Art(&'static [&'static str; 8]),
}

fn tile(ui: &mut Ui, art: Pic, name: &str, value: &str, size: f32, below: &str) {
    card().inner_margin(Margin::symmetric(16, 13)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(82.0);
        ui.spacing_mut().item_spacing = vec2(8.0, 3.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 18.0;
            if let Pic::Art(a) = art {
                pixel_icon(ui, 16.0, a);
            } else {
                let (rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                match art {
                    Pic::Ore(k) => ore_block(ui, rect, k),
                    _ => pickaxe(ui, rect),
                }
            }
            ui.add(Label::new(RichText::new(name).size(13.0).color(DIM)).truncate());
        });
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if !below.is_empty() {
                ui.add(Label::new(dim(below)).truncate());
            }
            ui.add(Label::new(bold(value).size(size)).truncate());
        });
    });
}

/// Maly przycisk z obrazkiem rudy. true po kliknieciu.
fn chip(ui: &mut Ui, kind: Option<usize>, name: &str, on: bool) -> bool {
    let text = ui.painter().layout_no_wrap(name.to_owned(), FontId::proportional(13.5), if on { TEXT } else { DIM });
    let (rect, r) = ui.allocate_exact_size(vec2(text.size().x + if kind.is_some() { 42.0 } else { 22.0 }, 30.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, name));
    let fill = if on { Color32::from_rgb(0x2d, 0x32, 0x3d) } else if r.hovered() { HOVER } else { CARD };
    let line = if on || r.has_focus() { GREEN } else { LINE };
    ui.painter().rect(rect, 9, fill, Stroke::new(1.0, line), StrokeKind::Inside);
    let mut left = rect.left() + 11.0;
    if let Some(k) = kind {
        ore_block(ui, Rect::from_center_size(pos2(left + 7.0, rect.center().y), Vec2::splat(15.0)), k);
        left += 21.0;
    }
    ui.painter().galley(pos2(left, rect.center().y - text.size().y / 2.0), text, TEXT);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl App {
    fn controls(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            choice(ui, &mut self.shown.range, &[(60, "Godzina"), (360, "6 godzin"), (1440, "Doba"), (7 * 1440, "Tydzień")]);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                choice(ui, &mut self.shown.measure, &[(Measure::Sum, "Suma"), (Measure::Rate, "Na godzinę")]);
            });
        });
        // Tylko rudy, ktore ktos kopie albo juz wykopal.
        let mut seen = [0u32; KINDS];
        for a in self.m.store.data().accounts {
            a.dig.ores.iter().for_each(|o| seen[*o as usize] += 1);
            seen[KINDS - 1] += a.dig.blocks.len() as u32;
            let sum = self.m.history.total(&a.id, minute().saturating_sub(7 * 1440));
            (0..KINDS).for_each(|k| seen[k] += sum.items[k]);
        }
        if self.shown.kind.is_some_and(|k| seen[k] == 0) {
            self.shown.kind = None;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for kind in std::iter::once(None).chain((0..KINDS).filter(|k| seen[*k] > 0).map(Some)) {
                if chip(ui, kind, kind.map_or("Wszystkie rudy", kind_name), self.shown.kind == kind) {
                    self.shown.kind = kind;
                }
            }
        });
    }

    fn line(&self, id: &str, name: &str, color: Color32, span: &Span) -> Line {
        let parts = self.m.history.parts(id, span.from, span.width, span.count);
        let values = match self.shown.measure {
            Measure::Rate => parts.iter().map(|s| s.rate(self.shown.kind)).collect(),
            Measure::Sum => {
                let mut sum = 0;
                let mut began = false;
                parts
                    .iter()
                    .map(|s| {
                        sum += s.of(self.shown.kind);
                        began |= s.ticks > 0;
                        began.then_some(sum as f64)
                    })
                    .collect()
            }
        };
        Line { name: name.to_owned(), color, values }
    }

    /// Tempo z ostatniej godziny, jesli konto kopalo w ostatnich minutach.
    pub fn pace(&self, id: &str, kind: Option<usize>) -> Option<f64> {
        let now = minute();
        (self.m.history.total(id, now - 3).ticks > 0).then(|| self.m.history.total(id, now - 59).rate(kind))?
    }

    pub fn overview(&mut self, ui: &mut Ui) {
        let accounts = self.m.store.data().accounts;
        let views: Vec<View> = accounts.iter().map(|a| self.view(&a.id)).collect();
        self.shown.sync(&accounts);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let idle = views.iter().any(|v| v.status == Status::Stopped);
                let busy = views.iter().any(|v| v.status != Status::Stopped);
                if ui.add_enabled_ui(idle, |ui| button(ui, "Uruchom wszystkie", Look::Main)).inner.clicked() {
                    self.m.start_all();
                }
                if ui.add_enabled_ui(busy, |ui| button(ui, "Zatrzymaj wszystkie", Look::Plain)).inner.clicked() {
                    self.m.stop_all();
                }
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.heading("Przegląd");
                    let online = views.iter().filter(|v| v.status == Status::Online).count();
                    ui.label(RichText::new(format!("Na serwerze: {online} z {}", accounts.len())).color(DIM));
                });
            });
        });
        ui.add_space(6.0);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            self.controls(ui);
            ui.add_space(2.0);

            let now = minute();
            let from = now.saturating_sub(self.shown.range - 1);
            let sums: Vec<Sum> = accounts.iter().map(|a| self.m.history.total(&a.id, from)).collect();
            let mut all = Sum::default();
            sums.iter().for_each(|s| all += *s);
            let paces: Vec<f64> = accounts.iter().filter_map(|a| self.pace(&a.id, self.shown.kind)).collect();
            let below = match paces.len() {
                0 => "teraz nikt nie kopie".to_owned(),
                n => format!("teraz, {}", accounts_word(n)),
            };
            let pace = if paces.is_empty() { "–".to_owned() } else { whole(paces.iter().sum()) };
            let gap = 10.0;
            let width = ui.available_width();
            // W malym oknie dwa ostatnie kafelki chowaja sie pod opisem pozostalych.
            let wide = width > 760.0;
            let others = if wide { 4.0 } else { 2.0 };
            let first = (width * if wide { 0.29 } else { 0.38 }).max(190.0);
            let rest = (width - first - others * gap) / others;
            let (stashed, spent) = (whole(all.stashed as f64), time(all.minutes()));
            let (under_items, under_blocks) = if wide { (String::new(), String::new()) } else { (format!("odłożone stosy: {stashed}"), format!("czas kopania: {spent}")) };
            let kind = self.shown.kind;
            let what = kind.map_or("Rudy", kind_name);
            let pic = || kind.map_or(Pic::Pickaxe, Pic::Ore);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                let mut put = |w: f32, f: &mut dyn FnMut(&mut Ui)| drop(ui.allocate_ui_with_layout(vec2(w, 110.0), Layout::top_down(Align::Min), |ui| f(ui)));
                put(first, &mut |ui| tile(ui, pic(), &format!("{what} na godzinę"), &pace, 32.0, &below));
                put(rest, &mut |ui| tile(ui, pic(), &format!("{what}, sztuki"), &whole(all.of(kind) as f64), 24.0, &under_items));
                put(rest, &mut |ui| tile(ui, Pic::Ore(7), "Bloki rud", &whole(all.blocks as f64), 24.0, &under_blocks));
                if wide {
                    put(rest, &mut |ui| tile(ui, Pic::Art(&CHEST), "Odłożone", &stashed, 24.0, "stosy w bazie"));
                    put(rest, &mut |ui| tile(ui, Pic::Art(&CLOCK), "Czas kopania", &spent, 24.0, ""));
                }
            });

            let first = self.m.history.first(accounts.iter().map(|a| a.id.as_str()), from);
            let span = Span::new(first, self.shown.range, now);
            let lines: Vec<Line> = accounts.iter().filter_map(|a| Some(self.line(&a.id, &a.nick, self.shown.color(&a.id)?, &span))).collect();
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                    ui.spacing_mut().interact_size.y = 20.0;
                    for l in &lines {
                        let name = ui.painter().layout_no_wrap(l.name.clone(), FontId::proportional(13.5), TEXT);
                        let (rect, _) = ui.allocate_exact_size(vec2(name.size().x + 32.0, 20.0), Sense::hover());
                        ui.painter().hline(rect.left()..=rect.left() + 16.0, rect.center().y, Stroke::new(3.0, l.color));
                        ui.painter().galley(pos2(rect.left() + 24.0, rect.center().y - name.size().y / 2.0), name, TEXT);
                    }
                    if !self.shown.hidden.is_empty() {
                        ui.label(dim(format!("Na wykresie {} z {} kont. Wybierz je kółkami w tabeli.", lines.len(), accounts.len())));
                    }
                });
                chart(ui, 250.0, &span, &lines, self.shown.measure);
            });
            self.table(ui, &accounts, &views, &sums);
        });
    }

    /// Wiersz na konto: klikniecie otwiera konto, kwadrat je zaznacza, a kolorowe kolko pokazuje je na wykresie.
    fn table(&mut self, ui: &mut Ui, accounts: &[AccountCfg], views: &[View], sums: &[Sum]) {
        const ROW: f32 = 54.0;
        let mut open = None;
        self.picked.retain(|id| accounts.iter().any(|a| a.id == *id));
        let all = self.picked.len() == accounts.len();
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            if button(ui, if all { "Odznacz wszystkie" } else { "Zaznacz wszystkie" }, Look::Plain).clicked() {
                self.picked = if all { Vec::new() } else { accounts.iter().map(|a| a.id.clone()).collect() };
            }
            let some = !self.picked.is_empty();
            if ui.add_enabled_ui(some, |ui| button(ui, "Ustawienia kopania dla zaznaczonych", Look::Soft)).inner.clicked() {
                // W kolejnosci z listy, a nie klikania.
                open = Some(Page::Many(accounts.iter().map(|a| &a.id).filter(|id| self.picked.contains(id)).cloned().collect()));
            }
            ui.label(RichText::new(if some { format!("Zaznaczone: {} z {}", self.picked.len(), accounts.len()) } else { "Zaznacz konta w tabeli".into() }).color(DIM));
        });
        card().inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            let wide = ui.available_width() > 760.0;
            // Prawe krawedzie kolumn, liczone od prawej strony wiersza.
            let columns: Vec<(&str, f32)> = if wide {
                vec![("Na godzinę", 505.0), ("Sztuki", 420.0), ("Bloki", 330.0), ("Stosy", 262.0), ("Czas", 184.0)]
            } else {
                vec![("Na godzinę", 325.0), ("Sztuki", 245.0)]
            };
            let small = FontId::proportional(12.5);
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
            ui.painter().text(pos2(head.left() + 82.0, head.center().y), Align2::LEFT_CENTER, "Konto", small.clone(), DIM);
            for (name, right) in &columns {
                ui.painter().text(pos2(head.right() - right, head.center().y), Align2::RIGHT_CENTER, *name, small.clone(), DIM);
            }
            ui.painter().text(pos2(head.right() - 134.0, head.center().y), Align2::CENTER_CENTER, "Kopanie", small, DIM);
            for ((a, v), s) in accounts.iter().zip(views).zip(sums) {
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &a.nick));
                if r.hovered() || r.has_focus() || r.contains_pointer() {
                    ui.painter().rect_filled(rect, 10, HOVER);
                }
                let r = if v.detail.is_empty() { r } else { r.on_hover_text(&v.detail) };
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    open = Some(Page::Account(a.id.clone()));
                }
                let middle = rect.center().y;
                let color = self.shown.color(&a.id);
                let empty = Stroke::new(1.5, Color32::from_rgb(0x55, 0x5c, 0x6a));
                let pick = Rect::from_center_size(pos2(rect.left() + 20.0, middle), Vec2::splat(18.0));
                let on = self.picked.contains(&a.id);
                let p = ui.interact(pick.expand2(vec2(9.0, 16.0)), ui.scope_id().with(("zaznacz", &a.id)), Sense::click());
                p.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, on, format!("Zaznacz {}", a.nick)));
                if on {
                    ui.painter().rect_filled(pick, 5, GREEN);
                    let c = pick.center();
                    ui.painter().line(vec![c + vec2(-4.5, 0.0), c + vec2(-1.0, 3.5), c + vec2(4.5, -3.5)], Stroke::new(2.0, Color32::from_rgb(0x0c, 0x1f, 0x12)));
                } else {
                    ui.painter().rect_stroke(pick, 5, if p.hovered() { Stroke::new(1.5, GREEN) } else { empty }, StrokeKind::Inside);
                }
                if p.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    if on { self.picked.retain(|id| *id != a.id) } else { self.picked.push(a.id.clone()) }
                }
                let mark = Rect::from_center_size(pos2(rect.left() + 52.0, middle), Vec2::splat(12.0));
                let m = ui.interact(mark.expand2(vec2(8.0, 16.0)), ui.scope_id().with(("na wykresie", &a.id)), Sense::click());
                match color {
                    Some(c) => drop(ui.painter().circle_filled(mark.center(), 6.0, c)),
                    None => drop(ui.painter().circle_stroke(mark.center(), 5.5, empty)),
                }
                m.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, color.is_some(), format!("{} na wykresie", a.nick)));
                if m.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if color.is_some() { "Ukryj na wykresie" } else { "Pokaż na wykresie" }).clicked() && !self.shown.toggle(&a.id) {
                    self.toast("Na wykresie mieści się 8 kont. Ukryj najpierw inne", false);
                }
                face(ui, Rect::from_center_size(pos2(rect.left() + 88.0, middle), Vec2::splat(32.0)), &a.nick);
                let left = rect.left() + 114.0;
                let width = rect.right() - columns[0].1 - 66.0 - left;
                let fit = |text: RichText| WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Truncate), width.max(60.0), TextStyle::Body);
                let (word, tone) = state_word(v);
                let tone = if v.status == Status::Online && !v.open && v.trouble { AMBER } else { tone };
                ui.painter().galley(pos2(left, rect.top() + 8.0), fit(bold(&a.nick)), TEXT);
                ui.painter().galley(pos2(left, rect.top() + 29.0), fit(RichText::new(note(v).unwrap_or(word)).small().color(tone)), tone);
                for (name, right) in &columns {
                    let text = match *name {
                        "Na godzinę" => rate(s, self.shown.kind),
                        "Sztuki" => whole(s.of(self.shown.kind) as f64),
                        "Bloki" => whole(s.blocks as f64),
                        "Stosy" => whole(s.stashed as f64),
                        _ => time(s.minutes()),
                    };
                    let main = *name == "Na godzinę";
                    let font = if main { FontId::new(16.0, FontFamily::Name("gruby".into())) } else { FontId::proportional(14.5) };
                    ui.painter().text(pos2(rect.right() - right, middle), Align2::RIGHT_CENTER, text, font, TEXT);
                }
                let at = Rect::from_center_size(pos2(rect.right() - 134.0, middle), vec2(38.0, 22.0));
                let mut on = a.dig.on;
                // Osobne ui, zeby przyciski nie przesuwaly nastepnych wierszy.
                let mut inside = |name: &str, at: Rect| ui.new_child(UiBuilder::new().id_salt((name, &a.id)).max_rect(at).layout(Layout::centered_and_justified(Direction::LeftToRight)));
                if knob(&mut inside("kopanie", at), at, &mut on, &format!("Kopanie na koncie {}", a.nick)).changed() {
                    self.m.mine(&a.id, on);
                }
                let at = Rect::from_min_max(pos2(rect.right() - 102.0, middle - 17.0), pos2(rect.right() - 8.0, middle + 17.0));
                let ui = &mut inside("przycisk", at);
                if v.status == Status::Stopped {
                    if button(ui, "Uruchom", Look::Soft).clicked() {
                        self.m.start(&a.id);
                    }
                } else if button(ui, "Zatrzymaj", Look::Plain).clicked() {
                    self.m.stop(&a.id);
                }
            }
        });
        if let Some(page) = open {
            self.go(page);
        }
    }

    /// Statystyki jednego konta.
    pub fn account_stats(&mut self, ui: &mut Ui, id: &str) {
        self.controls(ui);
        let now = minute();
        let from = now.saturating_sub(self.shown.range - 1);
        let s = self.m.history.total(id, from);
        let kind = self.shown.kind;
        let pic = || kind.map_or(Pic::Pickaxe, Pic::Ore);
        ui.columns(5, |c| {
            tile(&mut c[0], pic(), "Na godzinę", &rate(&s, kind), 24.0, "");
            tile(&mut c[1], pic(), "Sztuki", &whole(s.of(kind) as f64), 24.0, "");
            tile(&mut c[2], Pic::Ore(7), "Bloki rud", &whole(s.blocks as f64), 24.0, "");
            tile(&mut c[3], Pic::Art(&CHEST), "Odłożone", &whole(s.stashed as f64), 24.0, "");
            tile(&mut c[4], Pic::Art(&CLOCK), "Czas", &time(s.minutes()), 24.0, "");
        });
        let span = Span::new(self.m.history.first(std::iter::once(id), from), self.shown.range, now);
        self.shown.sync(&self.m.store.data().accounts);
        let line = self.line(id, &self.base.nick, self.shown.color(id).unwrap_or(LINES[0]), &span);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            chart(ui, ui.available_height().clamp(200.0, 420.0), &span, &[line], self.shown.measure);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn napisy_na_wykresie() {
        assert_eq!(whole(1234567.4), "1\u{a0}234\u{a0}567");
        assert_eq!(whole(999.0), "999");
        assert_eq!((date(0), date(1440 * 59), date(1440 * 20_000)), ("1.01".into(), "1.03".into(), "4.10".into()));
        assert_eq!((time(59), time(61), time(6000)), ("59 min".into(), "1 h 1 min".into(), "100 h".into()));
        assert_eq!((accounts_word(1), accounts_word(4), accounts_word(12), accounts_word(23)), ("1 konto".into(), "4 konta razem".into(), "12 kont razem".into(), "23 konta razem".into()));
        assert_eq!((round_step(8.0), round_step(400.0), round_step(410.0)), (2.0, 100.0, 200.0));
    }

    #[test]
    fn odcinki_wykresu() {
        let now = 30_000_001;
        let s = Span::new(None, 1440, now);
        assert_eq!((s.width, s.from), (5, 29_999_970));
        let s = Span::new(Some(now - 9000), 7 * 1440, now);
        assert!(s.width == 360 && s.from <= now - 9000 && s.from + s.count as u32 * s.width > now);
    }

    #[test]
    fn kolor_nalezy_do_konta() {
        let all: Vec<AccountCfg> = (0..10).map(|i| AccountCfg { id: format!("k{i}"), ..Default::default() }).collect();
        let mut s = Shown::default();
        s.sync(&all);
        assert!(s.color("k8").is_none());
        assert!(!s.toggle("k8"));
        assert!(s.toggle("k0"));
        s.sync(&all);
        assert_eq!((s.color("k0"), s.color("k1"), s.color("k8")), (None, Some(LINES[1]), None));
        assert!(s.toggle("k8"));
        s.sync(&all[2..]);
        assert_eq!((s.color("k2"), s.color("k8")), (Some(LINES[2]), Some(LINES[0])));
    }
}
