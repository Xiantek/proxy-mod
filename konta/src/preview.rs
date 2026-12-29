//! Obraz tego, co widzi konto bez okna gry. Program sam rysuje swiat przyslany przez serwer, piksel po pikselu.
//! Tekstury bierze z Minecrafta uzytkownika, a gdy go nie znajdzie, z wbudowanych srednich kolorow blokow.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Map, Value};

use crate::data::GAME;
use crate::engine::Core;
use crate::items;
use crate::store::SavedGame;
use crate::world::{Pos, Vec3, plus};

/// Co ile powstaje nowy obraz.
pub const EVERY: Duration = Duration::from_secs(10);
pub const WIDTH: usize = 480;
pub const HEIGHT: usize = 270;
/// Bok pola paska na dole obrazu.
pub const CELL: usize = 24;
const SIDE: i32 = 28;
const DOWN: i32 = 16;
const UP: i32 = 20;
const FAR: f64 = SIDE as f64;

type Rgb = [f32; 3];

// ---- to, co widzi konto ----

#[derive(Clone)]
pub struct Slot {
    pub name: &'static str,
    pub label: String,
    pub count: i64,
}

/// Wycinek swiata wokol postaci w jednej chwili.
pub struct Scene {
    pub at: Instant,
    from: Pos,
    states: Vec<u32>,
    eye: Vec3,
    yaw: f64,
    pitch: f64,
    players: Vec<Vec3>,
    drops: Vec<(Vec3, &'static str)>,
    pub bar: [Option<Slot>; 9],
    pub held: usize,
}

const SIZE: (i32, i32, i32) = (2 * SIDE + 1, DOWN + UP + 1, 2 * SIDE + 1);

impl Scene {
    fn state(&self, p: (i32, i32, i32)) -> Option<u32> {
        let inside = (0..SIZE.0).contains(&p.0) && (0..SIZE.1).contains(&p.1) && (0..SIZE.2).contains(&p.2);
        inside.then(|| self.states[((p.1 * SIZE.2 + p.2) * SIZE.0 + p.0) as usize])
    }
}

impl Core {
    /// Robi nowe zdjecie, gdy ktos patrzy, a stare ma juz swoje lata.
    pub fn watch(&mut self) {
        let wanted = self.shared.watched.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(3));
        if !wanted || !self.in_world() || self.shared.scene.lock().unwrap().as_ref().is_some_and(|s| s.at.elapsed() < EVERY) {
            return;
        }
        let (eye, me, s) = (self.eye(), self.state.me, &self.state);
        let from = plus(eye.floor(), (-SIDE, -DOWN, -SIDE));
        let mut states = Vec::with_capacity((SIZE.0 * SIZE.1 * SIZE.2) as usize);
        for y in 0..SIZE.1 {
            for z in 0..SIZE.2 {
                states.extend((0..SIZE.0).map(|x| s.world.state(plus(from, (x, y, z))).unwrap_or(0)));
            }
        }
        let bar = std::array::from_fn(|i| s.item(i).map(|i| Slot { name: items::name(i), label: items::title(i), count: items::count(i) }));
        let near = |p: &Vec3| Vec3::new(p.x - eye.x, p.y - eye.y, p.z - eye.z).len() < FAR;
        let scene = Scene {
            at: Instant::now(),
            from,
            states,
            eye,
            yaw: me.yaw,
            pitch: me.pitch,
            players: s.neighbors().map(|n| n.pos).filter(near).take(30).collect(),
            drops: s.drops().filter(|(_, p, _)| near(p)).map(|(_, p, i)| (p, items::name(i))).take(60).collect(),
            bar,
            held: s.held,
        };
        *self.shared.scene.lock().unwrap() = Some(Arc::new(scene));
    }
}

// ---- tekstury ----

struct Texture {
    side: usize,
    pixels: Vec<[u8; 4]>,
}

impl Texture {
    fn at(&self, u: f64, v: f64) -> [u8; 4] {
        let c = |a: f64| ((a * self.side as f64) as usize).min(self.side - 1);
        self.pixels[c(v) * self.side + c(u)]
    }
}

#[derive(Default)]
pub struct Skins {
    /// Spod, wierzch i bok kazdego bloku.
    blocks: Vec<[Option<Arc<Texture>>; 3]>,
    items: HashMap<String, Arc<Texture>>,
    /// Udalo sie wziac tekstury z gry.
    pub real: bool,
}

/// Srednie kolory: nazwa, spod, wierzch i bok. Robi je examples/kolory.rs.
static COLORS: LazyLock<Vec<[Rgb; 3]>> = LazyLock::new(|| {
    let hex = |t: &str| u32::from_str_radix(t, 16).map_or([0.5; 3], |c| [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0));
    let all: HashMap<&str, [Rgb; 3]> = include_str!("../data/kolory.txt")
        .lines()
        .filter_map(|l| {
            let mut w = l.split(' ');
            Some((w.next()?, [hex(w.next()?), hex(w.next()?), hex(w.next()?)]))
        })
        .collect();
    GAME.blocks.names.iter().map(|n| all.get(n.as_str()).copied().unwrap_or([[0.5; 3]; 3])).collect()
});

/// Zielen, ktora gra nadaje szarym teksturom zaleznie od okolicy.
fn tinted(name: &str, face: usize) -> bool {
    name == "grass_block" && face == 1
        || ["short_grass", "tall_grass", "fern", "large_fern", "vine", "lily_pad", "sugar_cane", "bush"].contains(&name)
        || name.ends_with("_leaves") && !["cherry_leaves", "azalea_leaves", "flowering_azalea_leaves", "pale_oak_leaves"].contains(&name)
}

/// Pliki z archiwum zip, tylko te, o ktore ktos zapyta.
struct Zip {
    data: Vec<u8>,
    files: HashMap<String, (usize, usize, u16)>,
}

impl Zip {
    fn open(path: &Path) -> Option<Zip> {
        let data = std::fs::read(path).ok()?;
        let u16 = |at: usize| Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?) as usize);
        let u32 = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
        let end = (data.len().saturating_sub(66_000)..data.len().checked_sub(21)?).rev().find(|i| data[*i..].starts_with(b"PK\x05\x06"))?;
        let (count, mut at) = (u16(end + 10)?, u32(end + 16)?);
        let mut files = HashMap::new();
        for _ in 0..count {
            if !data.get(at..)?.starts_with(b"PK\x01\x02") {
                return None;
            }
            let (name, extra, note) = (u16(at + 28)?, u16(at + 30)?, u16(at + 32)?);
            let text = String::from_utf8_lossy(data.get(at + 46..at + 46 + name)?).into_owned();
            if text.starts_with("assets/minecraft/") {
                files.insert(text, (u32(at + 42)?, u32(at + 20)?, u16(at + 10)? as u16));
            }
            at += 46 + name + extra + note;
        }
        Some(Zip { data, files })
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        let (at, size, method) = *self.files.get(name)?;
        let u16 = |at: usize| Some(u16::from_le_bytes(self.data.get(at..at + 2)?.try_into().ok()?) as usize);
        let start = at + 30 + u16(at + 26)? + u16(at + 28)?;
        let raw = self.data.get(start..start + size)?;
        if method == 0 {
            return Some(raw.to_vec());
        }
        let mut out = Vec::new();
        flate2::read::DeflateDecoder::new(raw).take(8 << 20).read_to_end(&mut out).ok()?;
        Some(out)
    }

    fn json(&self, name: &str) -> Option<Value> {
        serde_json::from_slice(&self.read(name)?).ok()
    }

    fn texture(&self, id: &str) -> Option<Texture> {
        let id = id.strip_prefix("minecraft:").unwrap_or(id);
        let mut d = png::Decoder::new(std::io::Cursor::new(self.read(&format!("assets/minecraft/textures/{id}.png"))?));
        d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
        let mut r = d.read_info().ok()?;
        let mut buf = vec![0; r.output_buffer_size().filter(|n| *n < 16 << 20)?];
        let info = r.next_frame(&mut buf).ok()?;
        let step = info.color_type.samples();
        // Animowane tekstury to klatki jedna pod druga: liczy sie pierwsza.
        let side = info.width.min(info.height) as usize;
        let pixel = |p: &[u8]| if step == 2 { [p[0], p[0], p[0], p[1]] } else { [p[0], p[1], p[2], p[3]] };
        let pixels = (0..side).flat_map(|y| (0..side).map(move |x| (y * info.width as usize + x) * step)).map(|i| buf.get(i..i + step).filter(|p| p.len() == 2 || p.len() == 4).map(pixel)).collect::<Option<Vec<_>>>()?;
        (side > 0).then_some(Texture { side, pixels })
    }

    /// Nazwy tekstur modelu razem z odziedziczonymi.
    fn textures(&self, model: &str) -> Map<String, Value> {
        let mut out = Map::new();
        let mut next = Some(model.to_owned());
        for _ in 0..12 {
            let Some(id) = next.take() else { break };
            let Some(v) = self.json(&format!("assets/minecraft/models/{}.json", id.strip_prefix("minecraft:").unwrap_or(&id))) else { break };
            for (k, t) in v["textures"].as_object().into_iter().flatten() {
                out.entry(k.clone()).or_insert_with(|| t.clone());
            }
            next = v["parent"].as_str().map(str::to_owned);
        }
        out
    }

    fn block(&self, name: &str) -> [Option<String>; 3] {
        let Some(v) = self.json(&format!("assets/minecraft/blockstates/{name}.json")) else { return Default::default() };
        let one = |v: &Value| if v.is_array() { v[0].clone() } else { v.clone() };
        let first = v["variants"].as_object().and_then(|m| m.values().next()).map(one).or_else(|| v["multipart"].get(0).map(|p| one(&p["apply"])));
        let Some(model) = first.as_ref().and_then(|f| f["model"].as_str()) else { return Default::default() };
        let all = self.textures(model);
        // Tekstura bywa zapisana wprost, odsylaczem do innej (#all) albo w polu "sprite".
        let find = |key: &str| {
            let mut key = key.to_owned();
            for _ in 0..8 {
                let v = all.get(&key)?;
                let t = v.as_str().or_else(|| v["sprite"].as_str())?;
                match t.strip_prefix('#') {
                    Some(k) => key = k.to_owned(),
                    None => return Some(t.to_owned()),
                }
            }
            None
        };
        const FACES: [&[&str]; 3] = [&["bottom", "down", "end", "all", "texture"], &["top", "up", "end", "all", "texture", "cross"], &["side", "wall", "all", "north", "cross", "texture", "torch", "plant"]];
        FACES.map(|keys| keys.iter().chain(&["particle"]).find_map(|k| find(k)))
    }
}

impl Skins {
    pub fn read(jar: &Path) -> Option<Skins> {
        let zip = Zip::open(jar)?;
        let mut known: HashMap<String, Option<Arc<Texture>>> = HashMap::new();
        let mut load = |id: String| known.entry(id.clone()).or_insert_with(|| zip.texture(&id).map(Arc::new)).clone();
        let blocks: Vec<_> = GAME.blocks.names.iter().map(|n| match n.as_str() {
            // Plyny nie maja zwyklego modelu.
            "lava" => [(); 3].map(|_| load("block/lava_still".into())),
            n => zip.block(n).map(|t| t.and_then(&mut load)),
        }).collect();
        let items = zip.files.keys().filter_map(|f| f.strip_prefix("assets/minecraft/textures/item/")?.strip_suffix(".png")).filter_map(|n| Some((n.to_owned(), Arc::new(zip.texture(&format!("item/{n}"))?)))).collect();
        blocks.iter().any(|b| b[2].is_some()).then_some(Skins { blocks, items, real: true })
    }

    /// Kolor i przezroczystosc w danym miejscu sciany.
    fn block(&self, id: usize, face: usize, u: f64, v: f64) -> (Rgb, f32) {
        let part = face.min(2);
        let Some(t) = self.blocks.get(id).and_then(|b| b[part].as_ref()) else {
            // Lekka ziarnistosc, zeby sasiednie bloki nie zlewaly sie w jedna plame.
            let grain = ((u * 8.0) as u32 * 7 + (v * 8.0) as u32 * 13 + id as u32) % 5;
            return (COLORS[id][part].map(|c| c * (0.92 + grain as f32 * 0.04)), 1.0);
        };
        let p = t.at(u, v);
        let mut c = [p[0], p[1], p[2]].map(|c| c as f32 / 255.0);
        if tinted(&GAME.blocks.names[id], part) {
            c = [c[0] * 0.48, c[1] * 0.74, c[2] * 0.34];
        }
        (c, p[3] as f32 / 255.0)
    }

    /// Obrazek przedmiotu. Bloki pokazuja swoj bok.
    fn item(&self, name: &str, u: f64, v: f64) -> Option<Rgb> {
        if let Some(t) = self.items.get(name) {
            let p = t.at(u, v);
            return (p[3] > 100).then(|| [p[0], p[1], p[2]].map(|c| c as f32 / 255.0));
        }
        if let Some(id) = GAME.blocks.names.iter().position(|n| n == name) {
            let (c, a) = self.block(id, 2, u, v);
            return (a > 0.4).then_some(c);
        }
        // Bez tekstur z gry: kwadrat w kolorze zaleznym od nazwy.
        let h = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
        let inside = (0.2..0.8).contains(&u) && (0.2..0.8).contains(&v);
        inside.then(|| [0, 8, 16].map(|s| 0.35 + (h >> s & 127) as f32 / 255.0))
    }

    /// Srednie kolory blokow, zapisywane w data/kolory.txt.
    pub fn averages(&self) -> String {
        let mean = |id: usize, part: usize| {
            let (mut sum, mut all) = ([0.0f32; 3], 0.0);
            for i in 0..256 {
                let (c, a) = self.block(id, part, (i % 16) as f64 / 16.0, (i / 16) as f64 / 16.0);
                (0..3).for_each(|k| sum[k] += c[k] * a);
                all += a;
            }
            sum.iter().fold(String::new(), |s, c| format!("{s}{:02x}", (c / all.max(0.01) * 255.0) as u8))
        };
        GAME.blocks.names.iter().enumerate().filter(|(i, _)| self.blocks[*i][2].is_some()).map(|(i, n)| format!("{n} {} {} {}\n", mean(i, 0), mean(i, 1), mean(i, 2))).collect()
    }
}

/// Gdzie moze lezec plik gry: w zapamietanym uruchomieniu albo w zwyklym folderze Minecrafta.
pub fn game_jars(game: Option<&SavedGame>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(g) = game {
        let split = if cfg!(windows) { ';' } else { ':' };
        let jar = |p: &&str| p.ends_with(".jar") && Path::new(p).file_name().is_some_and(|n| n.to_string_lossy().contains(&GAME.version));
        out.extend(g.args.iter().flat_map(|a| a.split(split)).map(|p| if p.starts_with('-') { p.split_once('=').map_or(p, |(_, v)| v) } else { p }).filter(jar).map(PathBuf::from));
    }
    let home = std::env::var_os("APPDATA").or_else(|| std::env::var_os("HOME"));
    let v = &GAME.version;
    out.extend(home.map(|h| PathBuf::from(h).join(".minecraft/versions").join(v).join(format!("{v}.jar"))));
    // Mody tez maja w nazwie wersje gry. Sama gra jest najwieksza.
    out.sort_by_key(|p| std::cmp::Reverse(std::fs::metadata(p).map_or(0, |m| m.len())));
    out.dedup();
    out
}

/// Tekstury wspolne dla wszystkich kont, wczytywane przy pierwszym obrazie.
#[derive(Default)]
pub struct Gallery(Mutex<Option<(Vec<PathBuf>, Arc<Skins>)>>);

impl Gallery {
    pub fn get(&self, game: Option<&SavedGame>) -> Arc<Skins> {
        let jars = game_jars(game);
        let mut now = self.0.lock().unwrap();
        if let Some((_, s)) = now.as_ref().filter(|(j, s)| s.real || *j == jars) {
            return s.clone();
        }
        let skins = Arc::new(jars.iter().filter(|j| j.is_file()).find_map(|j| Skins::read(j)).unwrap_or_default());
        *now = Some((jars, skins.clone()));
        skins
    }
}

// ---- rysowanie ----

struct Ray {
    from: [f64; 3],
    dir: [f64; 3],
}

impl Ray {
    /// Odleglosc i sciana pudelka: 0 spod, 1 wierzch, 2-3 polnoc i poludnie, 4-5 zachod i wschod.
    fn hit(&self, min: [f64; 3], max: [f64; 3]) -> Option<(f64, usize)> {
        const SIDES: [[usize; 2]; 3] = [[4, 5], [0, 1], [2, 3]];
        let (mut near, mut far, mut face) = (0.0, f64::MAX, 6);
        for i in 0..3 {
            if self.dir[i] == 0.0 {
                if self.from[i] < min[i] || self.from[i] > max[i] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((min[i] - self.from[i]) / self.dir[i], (max[i] - self.from[i]) / self.dir[i]);
            if a.min(b) > near {
                (near, face) = (a.min(b), SIDES[i][(self.dir[i] < 0.0) as usize]);
            }
            far = f64::min(far, a.max(b));
        }
        (near <= far && face < 6).then_some((near, face))
    }

    fn at(&self, t: f64) -> [f64; 3] {
        std::array::from_fn(|i| self.from[i] + self.dir[i] * t)
    }
}

/// Miejsce na teksturze dla punktu na scianie pudelka.
fn uv(p: [f64; 3], face: usize) -> (f64, f64) {
    let f = |v: f64| v.rem_euclid(1.0);
    match face {
        0 | 1 => (f(p[0]), f(p[2])),
        2 | 3 => (f(p[0]), 1.0 - f(p[1])),
        _ => (f(p[2]), 1.0 - f(p[1])),
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

const SHADE: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.62, 0.62];
const SKY: Rgb = [0.47, 0.66, 1.0];
const CAVE: Rgb = [0.02, 0.02, 0.03];

struct View<'a> {
    scene: &'a Scene,
    skins: &'a Skins,
    eye: [f64; 3],
    /// Nad glowa jest niebo.
    outside: bool,
    lava: usize,
    air: Vec<bool>,
}

impl View<'_> {
    fn light(&self, c: Rgb, face: usize, t: f64) -> Rgb {
        let c = c.map(|v| v * SHADE.get(face).copied().unwrap_or(0.9));
        if self.outside {
            return mix(c, [0.72, 0.82, 1.0], ((t / FAR).powi(3) as f32).min(1.0));
        }
        // W kopalni jest tak, jakby postac miala przy sobie swiatlo.
        mix(c.map(|v| v * (0.18 + 1.0 / (1.0 + (t / 8.0).powi(2))) as f32), CAVE, ((t / FAR).powi(2) as f32).min(1.0))
    }

    /// Gracze i przedmioty na ziemi.
    fn things(&self, ray: &Ray) -> Option<(f64, Rgb)> {
        let local = |p: &Vec3| [p.x - self.scene.from.0 as f64, p.y - self.scene.from.1 as f64, p.z - self.scene.from.2 as f64];
        let mut best: Option<(f64, Rgb)> = None;
        let mut put = |t: f64, c: Rgb| {
            if best.is_none_or(|(b, _)| t < b) {
                best = Some((t, c));
            }
        };
        const BODY: [(f64, f64, f64, Rgb); 3] = [(0.0, 0.72, 0.22, [0.25, 0.25, 0.6]), (0.72, 1.42, 0.27, [0.1, 0.62, 0.62]), (1.42, 1.9, 0.24, [0.78, 0.58, 0.45])];
        for p in &self.scene.players {
            let p = local(p);
            for (low, high, half, color) in BODY {
                if let Some((t, face)) = ray.hit([p[0] - half, p[1] + low, p[2] - half], [p[0] + half, p[1] + high, p[2] + half]) {
                    put(t, self.light(color, face, t));
                }
            }
        }
        const HALF: f64 = 0.16;
        for (p, name) in &self.scene.drops {
            let p = local(p);
            let (min, max) = ([p[0] - HALF, p[1] + 0.05, p[2] - HALF], [p[0] + HALF, p[1] + 0.05 + 2.0 * HALF, p[2] + HALF]);
            if let Some((t, face)) = ray.hit(min, max) {
                let at = ray.at(t);
                let q: [f64; 3] = std::array::from_fn(|i| ((at[i] - min[i]) / (2.0 * HALF)).clamp(0.0, 0.999));
                let (u, v) = uv(q, face);
                if let Some(c) = self.skins.item(name, u, v) {
                    put(t, self.light(c, face, t));
                }
            }
        }
        best
    }

    fn color(&self, dir: [f64; 3]) -> Rgb {
        let ray = Ray { from: self.eye, dir };
        let thing = self.things(&ray);
        let mut at = self.eye.map(|v| v.floor() as i32);
        let mut t = 0.0;
        // Woda przyciemnia wszystko, co lezy za nia.
        let mut water = 0.0f32;
        let done = |c: Rgb, water: f32| if water > 0.0 { mix(c, [0.12, 0.27, 0.72], (0.45 + water * 0.04).min(0.85)) } else { c };
        while let Some(state) = self.scene.state((at[0], at[1], at[2])) {
            let next: [f64; 3] = std::array::from_fn(|i| if dir[i] == 0.0 { f64::MAX } else { ((at[i] + (dir[i] > 0.0) as i32) as f64 - self.eye[i]) / dir[i] });
            let axis = (0..3).min_by(|a, b| next[*a].total_cmp(&next[*b])).unwrap_or(0);
            let id = GAME.blocks.block.get(state as usize).map_or(0, |b| *b as usize);
            if !self.air[id]
                && let Some((d, c)) = self.cell(&ray, at, id, state, t, next[axis])
            {
                return match thing {
                    Some((near, c)) if near < d => done(c, water),
                    _ => done(c, water),
                };
            }
            if let Some((_, c)) = thing.filter(|(d, _)| *d <= next[axis]) {
                return done(c, water);
            }
            if GAME.blocks.water.get(state as usize).is_some_and(|w| *w >= 0) {
                water += (next[axis] - t) as f32;
            }
            t = next[axis];
            at[axis] += dir[axis].signum() as i32;
        }
        if let Some((_, c)) = thing {
            return done(c, water);
        }
        done(if self.outside { mix(SKY, [0.72, 0.82, 1.0], (1.0 - dir[1].max(0.0) as f32 * 2.0).max(0.0)) } else { CAVE }, water)
    }

    /// Trafienie w bloku w jednej kratce, miedzy wejsciem a wyjsciem promienia.
    fn cell(&self, ray: &Ray, at: [i32; 3], id: usize, state: u32, enter: f64, leave: f64) -> Option<(f64, Rgb)> {
        let base = at.map(|v| v as f64);
        let shapes = GAME.blocks.shapes(state);
        if id == self.lava {
            // Lawa swieci, wiec nie gasnie z odlegloscia tak jak skaly.
            let (t, face) = ray.hit(base, base.map(|v| v + 1.0))?;
            let (u, v) = uv(ray.at(t), face);
            let c = self.skins.block(id, 2, u, v).0;
            return Some((t, mix(c, self.light(c, 1, t), 0.4)));
        }
        if shapes.is_empty() {
            if GAME.blocks.water.get(state as usize).is_some_and(|w| *w >= 0) && GAME.blocks.names[id] == "water" {
                return None;
            }
            // Rosliny i pochodnie to dwie skrzyzowane plaszczyzny.
            let f: [f64; 3] = std::array::from_fn(|i| ray.from[i] - base[i]);
            let planes = [(ray.dir[0] - ray.dir[2], f[2] - f[0]), (ray.dir[0] + ray.dir[2], 1.0 - f[0] - f[2])];
            let mut hits = planes.map(|(d, n)| if d.abs() < 1e-9 { f64::MAX } else { n / d });
            hits.sort_by(f64::total_cmp);
            return hits.into_iter().filter(|t| *t > enter && *t < leave).find_map(|t| {
                let p = ray.at(t);
                let (c, a) = self.skins.block(id, 2, p[0] - base[0], 1.0 - (p[1] - base[1]).clamp(0.0, 0.999));
                (a > 0.4).then(|| (t, self.light(c, 6, t)))
            });
        }
        let mut best: Option<(f64, usize)> = None;
        for s in shapes {
            // Ploty maja w danych gry niewidzialna gore ponad blokiem.
            let (min, max) = (std::array::from_fn(|i| base[i] + s[i]), std::array::from_fn(|i| base[i] + s[i + 3].min(1.0)));
            if let Some(h) = ray.hit(min, max).filter(|h| best.is_none_or(|b| h.0 < b.0)) {
                best = Some(h);
            }
        }
        let (t, face) = best?;
        // Tuz przed trafiona sciana, zeby krawedz nie przeskakiwala na nastepny blok.
        let (u, v) = uv(ray.at(t + if face < 6 { 1e-7 } else { 0.0 }), face);
        let (c, a) = self.skins.block(id, face, u, v);
        (a > 0.1).then(|| (t, self.light(c, face, t)))
    }
}

/// Gotowy obraz: trzy bajty na piksel, wiersz po wierszu.
pub fn render(scene: &Scene, skins: &Skins) -> Vec<u8> {
    let eye = [scene.eye.x - scene.from.0 as f64, scene.eye.y - scene.from.1 as f64, scene.eye.z - scene.from.2 as f64];
    let air: Vec<bool> = GAME.blocks.names.iter().map(|n| ["air", "cave_air", "void_air", "light", "barrier", "structure_void"].contains(&n.as_str())).collect();
    let is_air = |s: u32| GAME.blocks.block.get(s as usize).is_none_or(|b| air[*b as usize]);
    let outside = (eye[1] as i32 + 1..SIZE.1).all(|y| scene.state((eye[0] as i32, y, eye[2] as i32)).is_none_or(is_air));
    let lava = GAME.blocks.names.iter().position(|n| n == "lava").unwrap_or(usize::MAX);
    let view = View { scene, skins, eye, outside, lava, air };
    let (yaw, pitch) = (scene.yaw.to_radians(), scene.pitch.to_radians());
    let front = [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()];
    let right = [-yaw.cos(), 0.0, -yaw.sin()];
    let up = [-yaw.sin() * pitch.sin(), pitch.cos(), yaw.cos() * pitch.sin()];
    // Pole widzenia 70 stopni, jak w grze.
    let half = 35f64.to_radians().tan();
    let mut out = vec![0u8; WIDTH * HEIGHT * 3];
    let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 4);
    let rows = HEIGHT.div_ceil(workers);
    std::thread::scope(|s| {
        for (n, part) in out.chunks_mut(rows * WIDTH * 3).enumerate() {
            let view = &view;
            s.spawn(move || {
                for (i, px) in part.chunks_exact_mut(3).enumerate() {
                    let (x, y) = (i % WIDTH, i / WIDTH + n * rows);
                    let sx = (x as f64 + 0.5 - WIDTH as f64 / 2.0) / (HEIGHT as f64 / 2.0) * half;
                    let sy = (HEIGHT as f64 / 2.0 - y as f64 - 0.5) / (HEIGHT as f64 / 2.0) * half;
                    let d: [f64; 3] = std::array::from_fn(|k| front[k] + right[k] * sx + up[k] * sy);
                    let len = d.iter().map(|v| v * v).sum::<f64>().sqrt();
                    set(px, view.color(d.map(|v| v / len)));
                }
            });
        }
    });
    overlay(&mut out, scene, skins);
    out
}

fn set(px: &mut [u8], c: Rgb) {
    (0..3).for_each(|i| px[i] = (c[i].clamp(0.0, 1.0) * 255.0) as u8);
}

/// Przedmiot w rece, celownik i pasek na dole.
fn overlay(out: &mut [u8], scene: &Scene, skins: &Skins) {
    let mut paint = |x: usize, y: usize, f: &dyn Fn(Rgb) -> Rgb| {
        if x < WIDTH && y < HEIGHT {
            let px = &mut out[(y * WIDTH + x) * 3..][..3];
            let old = [px[0], px[1], px[2]].map(|c| c as f32 / 255.0);
            set(px, f(old));
        }
    };
    const HAND: usize = 150;
    if let Some(s) = &scene.bar[scene.held.min(8)] {
        for i in 0..HAND * HAND {
            let (x, y) = (i % HAND, i / HAND);
            // W prawej rece przedmiot jest odwrocony w strone srodka obrazu.
            if let Some(c) = skins.item(s.name, 1.0 - (x as f64 + 0.5) / HAND as f64, (y as f64 + 0.5) / HAND as f64) {
                paint(WIDTH - HAND + 5 + x, HEIGHT - HAND + 25 + y, &|_| c.map(|v| v * 0.85));
            }
        }
    }
    for i in 0..15 {
        for w in 0..2 {
            let invert = |c: Rgb| c.map(|v| 1.0 - v);
            paint(WIDTH / 2 - 7 + i, HEIGHT / 2 - 1 + w, &invert);
            if !(6..8).contains(&i) {
                paint(WIDTH / 2 - 1 + w, HEIGHT / 2 - 7 + i, &invert);
            }
        }
    }
    let (left, top) = ((WIDTH - 9 * CELL) / 2, HEIGHT - CELL - 2);
    for (n, slot) in scene.bar.iter().enumerate() {
        for i in 0..CELL * CELL {
            let (x, y) = (i % CELL, i / CELL);
            let edge = x < 2 || y < 2 || x >= CELL - 2 || y >= CELL - 2;
            let frame = if n == scene.held { [0.95; 3] } else { [0.45; 3] };
            let icon = slot.as_ref().filter(|_| !edge).and_then(|s| skins.item(s.name, (x as f64 - 3.5) / 16.0, (y as f64 - 3.5) / 16.0).filter(|_| (4..20).contains(&x) && (4..20).contains(&y)));
            paint(left + n * CELL + x, top + y, &|old| if edge { frame } else { icon.unwrap_or(mix(old, [0.05; 3], 0.65)) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(block: &str) -> Scene {
        let stone = GAME.blocks.default_state(block).unwrap();
        let mut states = vec![0; (SIZE.0 * SIZE.1 * SIZE.2) as usize];
        // Sciana trzy bloki przed postacia, ktora patrzy na poludnie.
        for y in 0..SIZE.1 {
            for x in 0..SIZE.0 {
                states[((y * SIZE.2 + SIDE + 3) * SIZE.0 + x) as usize] = stone;
            }
        }
        Scene { at: Instant::now(), from: (0, 0, 0), states, eye: Vec3::new(SIDE as f64 + 0.5, DOWN as f64 + 0.5, SIDE as f64 + 0.5), yaw: 0.0, pitch: 0.0, players: Vec::new(), drops: Vec::new(), bar: Default::default(), held: 0 }
    }

    #[test]
    fn rysuje_sciane_i_niebo() {
        let pixel = |img: &[u8], x: usize, y: usize| <[u8; 3]>::try_from(&img[(y * WIDTH + x) * 3..][..3]).unwrap();
        let img = render(&scene("redstone_block"), &Skins::default());
        let [r, g, b] = pixel(&img, WIDTH / 2 + 40, HEIGHT / 2 + 30);
        assert!(r > 90 && g < 60 && b < 60, "{r} {g} {b}");
        // Ze sciana za plecami widac samo niebo.
        let img = render(&Scene { yaw: 180.0, ..scene("stone") }, &Skins::default());
        let [r, g, b] = pixel(&img, WIDTH / 2 + 40, HEIGHT / 4);
        assert!(b > r && b > g, "{r} {g} {b}");
    }

    #[test]
    fn kazdy_zwykly_blok_ma_kolor() {
        let known: Vec<&str> = include_str!("../data/kolory.txt").lines().filter_map(|l| l.split(' ').next()).collect();
        for n in ["stone", "deepslate", "diamond_ore", "grass_block", "oak_log", "lava", "chest", "netherrack", "oak_leaves"] {
            assert!(known.contains(&n), "{n}");
        }
    }
}
