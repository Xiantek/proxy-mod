//! Ikony z klockow, narysowane jak w Minecrafcie.
use eframe::egui::*;

type Art = [&'static str; 8];

pub const HEART: Art = [
    "........",
    ".rr.rr..",
    "rRrrrrr.",
    "rrrrrrr.",
    "rrrrrrr.",
    ".rrrrr..",
    "..rrr...",
    "...r....",
];
pub const MEAT: Art = [
    "....mmm.",
    "...mMMmm",
    "...mMmmm",
    "...mmmmm",
    "...mmmm.",
    "..wmm...",
    "ww......",
    ".w......",
];
pub const CHEST: Art = [
    "........",
    "BBBBBBBB",
    "BbbbbbbB",
    "BBBwwBBB",
    "bbbwwbbb",
    "bBBBBBBb",
    "bBBBBBBb",
    "bbbbbbbb",
];
/// Blok rudy: `o` i `O` to kolor rudy.
const ORE: Art = [
    "ssSsssSs",
    "sOosssss",
    "soosSOos",
    "sssssoos",
    "SsOossss",
    "ssooosOo",
    "sSsoosoo",
    "ssssSsss",
];
pub const CLOCK: Art = [
    "..yyyy..",
    ".ykkkky.",
    "ykkwkkky",
    "ykkwkkky",
    "ykkwwwky",
    "ykkkkkky",
    ".ykkkky.",
    "..yyyy..",
];
pub const GRASS: Art = [
    "GgGGgGgG",
    "gGggGgGg",
    "glbggblg",
    "bbbbbbbb",
    "bBbbbBbb",
    "bbbBbbbb",
    "bBbbbbBb",
    "bbbbBbbb",
];
pub const CHART: Art = [
    "......gg",
    "......gg",
    "...yy.gg",
    "...yy.gg",
    "rr.yy.gg",
    "rr.yy.gg",
    "rr.yy.gg",
    "rr.yy.gg",
];

fn color(c: u8) -> Color32 {
    let (r, g, b) = match c {
        b'r' => (226, 58, 62),
        b'R' => (255, 170, 164),
        b'm' => (176, 104, 58),
        b'M' => (214, 146, 92),
        b'w' => (236, 230, 216),
        b'g' => (76, 166, 72),
        b'G' => (126, 208, 98),
        b'l' => (44, 112, 52),
        b'y' => (240, 188, 72),
        b'k' => (38, 44, 58),
        b'b' => (122, 84, 54),
        b'B' => (150, 108, 72),
        b's' => (92, 96, 106),
        b'S' => (112, 117, 128),
        _ => return Color32::TRANSPARENT,
    };
    Color32::from_rgb(r, g, b)
}

fn draw(ui: &Ui, rect: Rect, art: &Art, paint: impl Fn(usize, u8) -> Color32) {
    let size = rect.width() / 8.0;
    for (y, row) in art.iter().enumerate() {
        for (x, c) in row.bytes().enumerate().filter(|(_, c)| *c != b'.') {
            let at = rect.min + vec2(x as f32, y as f32) * size;
            ui.painter().rect_filled(Rect::from_min_size(at, vec2(size, size)).expand(0.15), 0, paint(x, c));
        }
    }
}

pub fn pixels(ui: &Ui, rect: Rect, art: &Art) {
    draw(ui, rect, art, |_, c| color(c));
}

/// Kolory rud, na koncu wlasne bloki.
pub fn ore_color(kind: usize) -> Color32 {
    const COLORS: [u32; 13] = [0x5ce1ff, 0xc084fc, 0x34d399, 0xfacc15, 0xe2e8f0, 0xf87171, 0x60a5fa, 0x94a3b8, 0xfb923c, 0xf8fafc, 0xa78bfa, 0x818cf8, 0xf472b6];
    let c = COLORS[kind.min(12)];
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn ore_block(ui: &Ui, rect: Rect, kind: usize) {
    let main = ore_color(kind);
    draw(ui, rect, &ORE, |_, c| match c {
        b'o' => main,
        b'O' => main.lerp_to_gamma(Color32::WHITE, 0.45),
        _ => color(c),
    });
}

pub fn pixel_icon(ui: &mut Ui, size: f32, art: &Art) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    pixels(ui, rect, art);
}

/// Dziesiec serc albo udek, tak jak pasek zycia w grze: 20 punktow, w kazdym obrazku dwa.
pub fn points(ui: &mut Ui, art: &Art, value: i64) {
    let step = (ui.available_width() / 10.0).min(18.0);
    let (row, _) = ui.allocate_exact_size(vec2(step * 10.0, 16.0), Sense::hover());
    for i in 0..10 {
        let rect = Rect::from_min_size(pos2(row.left() + i as f32 * step, row.top()), Vec2::splat((step - 2.0).min(16.0)));
        let full = value - i * 2;
        draw(ui, rect, art, |x, c| if full >= 2 || full == 1 && x < 4 { color(c) } else { Color32::from_rgb(0x34, 0x39, 0x45) });
    }
}
