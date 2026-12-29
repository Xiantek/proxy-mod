//! Maly obraz z konta, odswiezany co 10 sekund: w podgladzie konta albo w osobnym okienku.
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::*;
use konta::engine::{Handle, Status};
use konta::preview::{CELL, EVERY, Gallery, HEIGHT, Scene, WIDTH, render};
use konta::store::Store;

use super::state_word;
use super::theme::*;

pub struct Screen {
    pub nick: String,
    handle: Arc<Handle>,
    store: Arc<Store>,
    gallery: Arc<Gallery>,
    picture: Option<(TextureHandle, Arc<Scene>)>,
    /// Zdjecie, ktore sie teraz rysuje albo juz narysowalo.
    taken: Option<Instant>,
    /// Zwykle kolory zamiast tekstur z gry.
    plain: bool,
    pub closed: bool,
}

pub type Shared = Arc<Mutex<Screen>>;

pub fn new(nick: String, handle: Arc<Handle>, store: Arc<Store>, gallery: Arc<Gallery>) -> Shared {
    Arc::new(Mutex::new(Screen { nick, handle, store, gallery, picture: None, taken: None, plain: false, closed: false }))
}

/// Prosi konto o obraz i rysuje go w tle, zeby okno nie stalo.
fn refresh(shared: &Shared, ctx: &Context) {
    let mut s = shared.lock().unwrap();
    *s.handle.shared.watched.lock().unwrap() = Some(Instant::now());
    ctx.request_repaint_after(Duration::from_millis(500));
    let Some(scene) = s.handle.shared.scene.lock().unwrap().clone().filter(|n| s.taken != Some(n.at)) else { return };
    s.taken = Some(scene.at);
    let (shared, ctx, store, gallery) = (shared.clone(), ctx.clone(), s.store.clone(), s.gallery.clone());
    std::thread::spawn(move || {
        let skins = gallery.get(store.data().game.as_ref());
        let image = ColorImage::from_rgb([WIDTH, HEIGHT], &render(&scene, &skins));
        let texture = ctx.load_texture("obraz z konta", image, TextureOptions::LINEAR);
        let mut s = shared.lock().unwrap();
        (s.picture, s.plain) = (Some((texture, scene)), !skins.real);
        drop(s);
        ctx.request_repaint();
    });
}

/// Obraz na cala podana szerokosc. Pod spodem mowi, z kiedy jest.
pub fn show(ui: &mut Ui, shared: &Shared) {
    refresh(shared, ui.ctx());
    let s = shared.lock().unwrap();
    let v = s.handle.view();
    let ratio = WIDTH as f32 / HEIGHT as f32;
    let width = ui.available_width().min((ui.available_height() - 24.0).max(60.0) * ratio);
    let (rect, _) = ui.allocate_exact_size(vec2(width, width / ratio), Sense::hover());
    let p = ui.painter().with_clip_rect(rect);
    p.rect_filled(rect, 8, FIELD);
    let online = v.status == Status::Online;
    let Some((texture, scene)) = s.picture.as_ref().filter(|_| online) else {
        let text = if online { "Robię pierwszy obraz…" } else { "Uruchom konto, żeby zobaczyć obraz" };
        p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.5), DIM);
        return;
    };
    Image::new((texture.id(), rect.size())).corner_radius(8).paint_at(ui, rect);
    let k = width / WIDTH as f32;
    let corner = rect.left_top() + vec2((WIDTH - 9 * CELL) as f32 / 2.0, (HEIGHT - 2) as f32) * k;
    for (i, slot) in scene.bar.iter().enumerate() {
        if let Some(slot) = slot.as_ref().filter(|s| s.count > 1) {
            let at = corner + vec2((i + 1) as f32 * CELL as f32 - 2.0, -1.0) * k;
            let font = FontId::new((11.0 * k).max(8.0), FontFamily::Name("gruby".into()));
            p.text(at + vec2(1.0, 1.0), Align2::RIGHT_BOTTOM, slot.count, font.clone(), Color32::BLACK);
            p.text(at, Align2::RIGHT_BOTTOM, slot.count, font, Color32::WHITE);
        }
    }
    let age = scene.at.elapsed().as_secs();
    let mut text = format!("{}, obraz sprzed {age} s, nowy co {} s", state_word(&v).0, EVERY.as_secs());
    if s.plain {
        text += ". Tekstury będą, gdy zapamiętasz grę w Ustawieniach programu";
    }
    ui.add(Label::new(dim(text)).truncate()).on_hover_text("Obraz rysuje ten program z danych serwera, więc nie widać w nim stworków ani efektów gry");
}

/// Osobne okienko na wierzchu. Dziala dalej, gdy glowne okno jest zakryte.
pub fn window(ctx: &Context, id: &str, shared: &Shared) {
    let title = shared.lock().unwrap().nick.clone();
    let builder = ViewportBuilder::default().with_title(title).with_inner_size([400.0, 254.0]).with_min_inner_size([240.0, 164.0]).with_always_on_top().with_icon(icon());
    let shared = shared.clone();
    ctx.show_viewport_deferred(ViewportId::from_hash_of(("obraz", id)), builder, move |ui, _| {
        if ui.input(|i| i.viewport().close_requested()) {
            shared.lock().unwrap().closed = true;
            ui.ctx().request_repaint_of(ViewportId::ROOT);
        }
        CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.vertical_centered(|ui| show(ui, &shared));
        });
    });
}
