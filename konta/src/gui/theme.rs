//! Kolory i male elementy okna.
use eframe::egui::*;
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(0x11, 0x13, 0x18);
pub const SIDE: Color32 = Color32::from_rgb(0x0b, 0x0c, 0x10);
pub const CARD: Color32 = Color32::from_rgb(0x1a, 0x1d, 0x23);
pub const FIELD: Color32 = Color32::from_rgb(0x0e, 0x10, 0x14);
pub const LINE: Color32 = Color32::from_rgb(0x2e, 0x33, 0x3e);
pub const HOVER: Color32 = Color32::from_rgb(0x26, 0x2a, 0x33);
pub const TEXT: Color32 = Color32::from_rgb(0xec, 0xed, 0xf0);
pub const DIM: Color32 = Color32::from_rgb(0x9a, 0xa1, 0xae);
pub const GREEN: Color32 = Color32::from_rgb(0x5f, 0xd0, 0x7f);
pub const AMBER: Color32 = Color32::from_rgb(0xf0, 0xb4, 0x4c);
pub const ORANGE: Color32 = Color32::from_rgb(0xff, 0x8c, 0x2e);
pub const RED: Color32 = Color32::from_rgb(0xf2, 0x6d, 0x6d);

pub fn setup(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| drop(fonts.font_data.insert(name.into(), Arc::new(data)));
    add("inter", FontData::from_static(include_bytes!("../../data/czcionki/Inter-Regular.otf")));
    add("inter-gruby", FontData::from_static(include_bytes!("../../data/czcionki/Inter-SemiBold.otf")));
    // Nietypowe znaki z czatu serwera biora sie z czcionek Windows, jesli sa.
    let mut extra = Vec::new();
    for name in ["segoeui.ttf", "seguisym.ttf"] {
        if let Ok(data) = std::fs::read(format!("C:\\Windows\\Fonts\\{name}")) {
            add(name, FontData::from_owned(data));
            extra.push(name.to_owned());
        }
    }
    let normal = fonts.families.get_mut(&FontFamily::Proportional).unwrap();
    normal.extend(extra);
    let rest = normal.clone();
    normal.insert(0, "inter".into());
    let mut bold = vec!["inter-gruby".to_owned()];
    bold.extend(rest);
    fonts.families.insert(FontFamily::Name("gruby".into()), bold);
    ctx.set_fonts(fonts);

    ctx.set_theme(Theme::Dark);
    ctx.style_mut_of(Theme::Dark, |s| {
        use TextStyle::*;
        s.text_styles = [
            (Small, FontId::proportional(12.5)),
            (Body, FontId::proportional(14.5)),
            (Button, FontId::proportional(14.5)),
            (Heading, FontId::new(26.0, FontFamily::Name("gruby".into()))),
            (Monospace, FontId::monospace(14.0)),
        ]
        .into();
        s.spacing.item_spacing = vec2(10.0, 8.0);
        s.spacing.button_padding = vec2(14.0, 8.0);
        s.spacing.interact_size.y = 34.0;
        s.interaction.selectable_labels = false;
        let v = &mut s.visuals;
        (v.panel_fill, v.window_fill, v.extreme_bg_color) = (BG, CARD, FIELD);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = Color32::from_rgb(0x2f, 0x6b, 0x45);
        v.selection.stroke = Stroke::new(1.0, GREEN);
        v.hyperlink_color = GREEN;
        v.window_stroke = Stroke::new(1.0, LINE);
        v.window_corner_radius = CornerRadius::same(14);
        let w = &mut v.widgets;
        for (w, fill, line) in [
            (&mut w.noninteractive, CARD, LINE),
            (&mut w.inactive, FIELD, LINE),
            (&mut w.hovered, HOVER, Color32::from_rgb(0x4a, 0x50, 0x5e)),
            (&mut w.active, HOVER, GREEN),
            (&mut w.open, HOVER, LINE),
        ] {
            (w.bg_fill, w.weak_bg_fill, w.bg_stroke) = (fill, fill, Stroke::new(1.0, line));
            w.corner_radius = CornerRadius::same(8);
            w.expansion = 0.0;
        }
    });
}

pub fn bold(text: impl Into<String>) -> RichText {
    RichText::new(text).family(FontFamily::Name("gruby".into()))
}

pub fn dim(text: impl Into<String>) -> RichText {
    RichText::new(text).color(DIM).small()
}

pub fn card() -> Frame {
    Frame::new().fill(CARD).stroke(Stroke::new(1.0, Color32::from_rgb(0x24, 0x28, 0x31))).corner_radius(14).inner_margin(16)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// Najwazniejsza czynnosc na ekranie.
    Main,
    /// Ta sama czynnosc powtorzona w kazdym wierszu listy.
    Soft,
    Plain,
    Danger,
}

pub fn button(ui: &mut Ui, text: &str, look: Look) -> Response {
    let (fill, line, color) = match look {
        Look::Main => (GREEN, GREEN, Color32::from_rgb(0x0c, 0x1f, 0x12)),
        Look::Soft => (Color32::from_rgb(0x1b, 0x33, 0x25), Color32::from_rgb(0x2b, 0x50, 0x39), GREEN),
        Look::Plain => (HOVER, Color32::from_rgb(0x38, 0x3e, 0x4a), TEXT),
        Look::Danger => (Color32::from_rgb(0x33, 0x1d, 0x20), Color32::from_rgb(0x55, 0x2e, 0x32), RED),
    };
    let b = Button::new(bold(text).color(color).size(14.0)).fill(fill).stroke(Stroke::new(1.0, line)).corner_radius(9);
    let r = ui.add(b.min_size(vec2(0.0, 36.0)));
    if r.hovered() && ui.is_enabled() {
        ui.painter().rect_filled(r.rect, 9, Color32::from_white_alpha(16));
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Sam przelacznik, w podanym miejscu.
pub fn knob(ui: &mut Ui, rect: Rect, on: &mut bool, text: &str) -> Response {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    let mut r = ui.interact(rect.expand(4.0), id, Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(Role::Switch, ui.is_enabled(), *on, text));
    let t = ui.ctx().animate_bool_responsive(r.id, *on);
    ui.painter().rect_filled(rect, 11, Color32::from_rgb(0x3b, 0x41, 0x4e).lerp_to_gamma(GREEN, t));
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), 13, Stroke::new(1.5, GREEN), StrokeKind::Outside);
    }
    ui.painter().circle_filled(pos2(lerp(rect.left() + 11.0..=rect.right() - 11.0, t), rect.center().y), 8.0, Color32::WHITE);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// Wlacznik z napisem. Caly wiersz jest klikalny.
pub fn switch(ui: &mut Ui, on: &mut bool, text: &str) -> Response {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(38.0, 22.0), Sense::hover());
        let mut r = knob(ui, rect, on, text);
        if ui.add(Label::new(text).sense(Sense::click()).wrap()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *on = !*on;
            r.mark_changed();
        }
        r
    })
    .inner
}

/// Kilka opcji obok siebie, wybrana jest jedna.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str)]) {
    Frame::new().fill(FIELD).corner_radius(10).inner_margin(3).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (v, text) in options {
                let on = value == v;
                let color = if on { TEXT } else { DIM };
                let text = if on { bold(*text) } else { RichText::new(*text) };
                let b = Button::new(text.color(color)).fill(if on { Color32::from_rgb(0x2d, 0x32, 0x3d) } else { FIELD }).stroke(Stroke::NONE).corner_radius(8);
                if ui.add(b.min_size(vec2(0.0, 32.0))).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    *value = *v;
                }
            }
        });
    });
}

pub fn input(ui: &mut Ui, value: &mut String, hint: &str) -> Response {
    let hint = RichText::new(hint).color(Color32::from_rgb(0x6c, 0x73, 0x80));
    edit(ui, TextEdit::singleline(value).hint_text(hint))
}

/// Pole tekstowe z „Wklej” pod prawym przyciskiem myszy.
pub fn edit(ui: &mut Ui, text: TextEdit) -> Response {
    let r = ui.add(text.desired_width(f32::INFINITY).margin(Margin::symmetric(11, 9)));
    r.context_menu(|ui| {
        if ui.button("Wklej").clicked() {
            paste(ui, &r);
            ui.close();
        }
    });
    r
}

/// Wkleja schowek do pola, tak samo jak Ctrl+V.
pub fn paste(ui: &Ui, field: &Response) {
    field.request_focus();
    ui.send_viewport_cmd(ViewportCommand::RequestPaste);
}

pub fn field(ui: &mut Ui, name: &str, hint: &str, content: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 5.0;
        ui.label(name);
        content(ui);
        if !hint.is_empty() {
            ui.label(dim(hint));
        }
    });
    ui.add_space(6.0);
}

/// Twarz z klockow w kolorach zaleznych od nicku.
pub fn face(ui: &Ui, rect: Rect, nick: &str) {
    let h = nick.bytes().fold(0xcbf2_9ce4u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    let skins = [(0xc6, 0x93, 0x70), (0xe5, 0xb8, 0x93), (0x8d, 0x5a, 0x3c), (0xd9, 0xa4, 0x7a)];
    let (r, g, b) = skins[(h >> 3) as usize % 4];
    let skin = Color32::from_rgb(r, g, b);
    let hair: Color32 = ecolor::Hsva::new((h >> 8 & 255) as f32 / 255.0, 0.6, 0.16, 1.0).into();
    let eye: Color32 = ecolor::Hsva::new((h >> 16 & 255) as f32 / 255.0, 0.75, 0.35, 1.0).into();
    const FACE: [&[u8; 8]; 8] = [b"hhhhhhhh", b"hhhhhhhh", b"hsssssgh", b"ssssssss", b"swessews", b"sssnnsss", b"ssmmmmss", b"ssssssss"];
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let size = rect.width() / 8.0;
    for (y, row) in FACE.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            let color = match c {
                b'h' | b'g' => hair,
                b'w' => Color32::WHITE,
                b'e' => eye,
                b'n' => skin.gamma_multiply(0.8),
                b'm' => skin.gamma_multiply(0.6),
                _ => skin,
            };
            let at = rect.min + vec2(x as f32, y as f32) * size;
            p.rect_filled(Rect::from_min_size(at, vec2(size, size)).expand(0.2), 0, color);
        }
    }
}

const APPLE: &str = include_str!("jablko.txt");

fn apple_color(c: u8) -> Color32 {
    match c {
        b'g' => Color32::from_rgb(126, 200, 80),
        b'b' => Color32::from_rgb(110, 74, 46),
        b'r' => Color32::from_rgb(226, 58, 62),
        b'R' => Color32::from_rgb(244, 96, 92),
        b'w' => Color32::from_rgb(255, 214, 206),
        b'd' => Color32::from_rgb(160, 30, 44),
        _ => Color32::TRANSPARENT,
    }
}

pub fn apple(ui: &Ui, rect: Rect) {
    let size = rect.width() / 16.0;
    for (y, row) in APPLE.lines().enumerate() {
        for (x, c) in row.bytes().enumerate().filter(|(_, c)| *c != b'.') {
            let at = rect.min + vec2(x as f32, y as f32) * size;
            ui.painter().rect_filled(Rect::from_min_size(at, vec2(size, size)).expand(0.2), 0, apple_color(c));
        }
    }
}

pub fn icon() -> IconData {
    let row = |r: &str| r.bytes().flat_map(|c| [apple_color(c).to_array(); 4]).flatten().collect::<Vec<u8>>();
    IconData { rgba: APPLE.lines().flat_map(|r| row(r).repeat(4)).collect(), width: 64, height: 64 }
}
