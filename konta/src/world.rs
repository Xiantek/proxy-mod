//! Bloki wokol gracza. Kolumny czytamy dopiero wtedy, gdy ktos o nie zapyta:
//! konto, ktore tylko stoi, dotyka jednej lub dwoch z nich.
use std::cell::OnceCell;
use std::collections::HashMap;

use crate::data::GAME;
use crate::proto::{Raw, Reader, Res};
use crate::state::Latest;

pub type Pos = (i32, i32, i32);

pub const FACES: [Pos; 6] = [(0, -1, 0), (0, 1, 0), (0, 0, -1), (0, 0, 1), (-1, 0, 0), (1, 0, 0)];

pub fn plus(a: Pos, b: Pos) -> Pos {
    (a.0 + b.0, a.1 + b.1, a.2 + b.2)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Vec3 { x, y, z }
    }

    pub fn floor(self) -> Pos {
        (self.x.floor() as i32, self.y.floor() as i32, self.z.floor() as i32)
    }

    pub fn len(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }
}

struct Section {
    bits: usize,
    palette: Vec<u32>,
    longs: Vec<u64>,
}

impl Section {
    fn get(&self, i: usize) -> u32 {
        if self.bits == 0 {
            return self.palette[0];
        }
        let per = 64 / self.bits;
        let v = (self.longs[i / per] >> (i % per * self.bits) & ((1 << self.bits) - 1)) as u32;
        if self.palette.is_empty() { v } else { self.palette.get(v as usize).copied().unwrap_or(0) }
    }
}

fn container(r: &mut Reader, size: usize, max_indirect: usize) -> Res<Section> {
    let bits = r.u8()? as usize;
    if bits == 0 {
        return Ok(Section { bits, palette: vec![r.varint()? as u32], longs: Vec::new() });
    }
    if bits > 32 {
        return Err("zły kawałek świata".into());
    }
    let mut palette = Vec::new();
    if bits <= max_indirect {
        for _ in 0..r.varint()?.clamp(0, 4096) {
            palette.push(r.varint()? as u32);
        }
    }
    let longs = r.take(size.div_ceil(64 / bits) * 8)?.chunks_exact(8).map(|b| u64::from_be_bytes(b.try_into().unwrap())).collect();
    Ok(Section { bits, palette, longs })
}

fn column(raw: &[u8], height: i32) -> Res<Vec<Section>> {
    let mut r = Reader::new(raw);
    r.varint()?;
    r.take(8)?;
    for _ in 0..r.varint()? {
        r.varint()?;
        let n = r.varint()?.max(0) as usize;
        r.take(n * 8)?;
    }
    r.varint()?;
    (0..height / 16)
        .map(|_| {
            r.take(2)?;
            let blocks = container(&mut r, 4096, 8)?;
            container(&mut r, 64, 3)?;
            Ok(blocks)
        })
        .collect()
}

pub struct Chunk {
    pub raw: Raw,
    pub blocks: HashMap<Pos, u32>,
    pub tiles: HashMap<Pos, Raw>,
    pub light: Latest<i64>,
    column: OnceCell<Option<Vec<Section>>>,
}

pub struct Hit {
    pub pos: Pos,
    pub state: u32,
    pub face: usize,
    pub cursor: Vec3,
}

pub struct World {
    pub min_y: i32,
    pub height: i32,
    pub chunks: HashMap<(i32, i32), Chunk>,
    predicted: HashMap<Pos, (u32, i64)>,
}

impl Default for World {
    fn default() -> Self {
        World { min_y: -64, height: 384, chunks: HashMap::new(), predicted: HashMap::new() }
    }
}

impl World {
    pub fn load(&mut self, at: (i32, i32), raw: Raw) {
        let chunk = Chunk { raw, blocks: HashMap::new(), tiles: HashMap::new(), light: Latest::default(), column: OnceCell::new() };
        self.chunks.insert(at, chunk);
    }

    pub fn has(&self, x: f64, z: f64) -> bool {
        self.chunks.contains_key(&(x.floor() as i32 >> 4, z.floor() as i32 >> 4))
    }

    pub fn set(&mut self, pos: Pos, state: u32) {
        if let Some(c) = self.chunks.get_mut(&(pos.0 >> 4, pos.2 >> 4)) {
            c.blocks.insert(pos, state);
        }
    }

    /// Stan bloku albo None, gdy kawalek swiata nie jest wczytany.
    pub fn state(&self, pos: Pos) -> Option<u32> {
        if let Some((state, _)) = self.predicted.get(&pos) {
            return Some(*state);
        }
        let c = self.chunks.get(&(pos.0 >> 4, pos.2 >> 4))?;
        let y = pos.1 - self.min_y;
        if y < 0 || y >= self.height {
            return Some(0);
        }
        if let Some(s) = c.blocks.get(&pos) {
            return Some(*s);
        }
        let column = c.column.get_or_init(|| column(&c.raw, self.height).ok()).as_ref()?;
        Some(column[y as usize >> 4].get(((y & 15) << 8 | (pos.2 & 15) << 4 | (pos.0 & 15)) as usize))
    }

    /// Zgadujemy wynik wlasnego klikniecia, dopoki serwer go nie potwierdzi (tak robi tez gra).
    pub fn predict(&mut self, pos: Pos, state: u32, sequence: i64) {
        self.predicted.insert(pos, (state, sequence));
    }

    pub fn acknowledge(&mut self, sequence: i64) {
        self.predicted.retain(|_, (_, s)| *s > sequence);
    }

    /// Blok, na ktory patrzy gracz, w zasiegu reki.
    pub fn look(&self, eye: Vec3, yaw: f64, pitch: f64) -> Option<Hit> {
        const RANGE: f64 = 4.5;
        let (ry, rp) = (yaw.to_radians(), pitch.to_radians());
        let dir = [-ry.sin() * rp.cos(), -rp.sin(), ry.cos() * rp.cos()];
        let from = [eye.x, eye.y, eye.z];
        let mut at = [eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32];
        let next = |i: usize| if dir[i] == 0.0 { f64::MAX } else { ((at[i] + (dir[i] > 0.0) as i32) as f64 - from[i]) / dir[i] };
        let mut t = [next(0), next(1), next(2)];
        loop {
            let pos = (at[0], at[1], at[2]);
            if let Some(state) = self.state(pos)
                && let Some((d, face)) = intersect(GAME.blocks.shapes(state), from, dir, at)
                && d <= RANGE
            {
                let cursor = Vec3::new(
                    from[0] + dir[0] * d - at[0] as f64,
                    from[1] + dir[1] * d - at[1] as f64,
                    from[2] + dir[2] * d - at[2] as f64,
                );
                return Some(Hit { pos, state, face, cursor });
            }
            let axis = if t[0] < t[1] { if t[0] < t[2] { 0 } else { 2 } } else if t[1] < t[2] { 1 } else { 2 };
            if t[axis] > RANGE {
                return None;
            }
            at[axis] += dir[axis].signum() as i32;
            t[axis] += (1.0 / dir[axis]).abs();
        }
    }
}

/// Odleglosc i sciana, w ktora trafia promien.
fn intersect(shapes: &[[f64; 6]], from: [f64; 3], dir: [f64; 3], at: [i32; 3]) -> Option<(f64, usize)> {
    // Dla kazdej osi: sciana trafiona przy ruchu w plus i w minus.
    const SIDES: [(usize, usize); 3] = [(4, 5), (0, 1), (2, 3)];
    let mut best: Option<(f64, usize)> = None;
    'shapes: for s in shapes {
        let (mut enter, mut leave, mut face) = (f64::MIN, f64::MAX, 0);
        for i in 0..3 {
            let p = from[i] - at[i] as f64;
            if dir[i] == 0.0 {
                if p < s[i] || p > s[i + 3] {
                    continue 'shapes;
                }
                continue;
            }
            let (a, b) = if dir[i] > 0.0 { (s[i], s[i + 3]) } else { (s[i + 3], s[i]) };
            let (a, b) = ((a - p) / dir[i], (b - p) / dir[i]);
            if a > enter {
                (enter, face) = (a, if dir[i] > 0.0 { SIDES[i].0 } else { SIDES[i].1 });
            }
            leave = leave.min(b);
        }
        if enter <= leave && leave >= 0.0 && best.is_none_or(|(t, _)| enter < t) {
            best = Some((enter, face));
        }
    }
    best
}
