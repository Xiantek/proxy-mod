//! Spadanie, woda i odrzut dla konta bez okna. Bez tego postac wisialaby w powietrzu
//! i serwer wyrzucalby ja za latanie. Zasady jak w prismarine-physics (MIT). Chodzi tylko przy kopaniu.
use std::sync::LazyLock;

use crate::data::GAME;
use crate::state::State;
use crate::world::{Pos, Vec3, World, plus};

const HALF: f64 = 0.3;
const HEIGHT: f64 = 1.8;
const STEP: f64 = 0.6;
const GRAVITY: f64 = 0.08;

struct Ids {
    slime: u16,
    ice: [u16; 3],
    blue_ice: u16,
    web: u16,
    lava: u16,
    climb: [u16; 3],
    bubbles: u16,
}

static IDS: LazyLock<Ids> = LazyLock::new(|| {
    let id = |name: &str| GAME.blocks.names.iter().position(|n| n == name).map_or(u16::MAX, |i| i as u16);
    Ids {
        slime: id("slime_block"),
        ice: [id("ice"), id("packed_ice"), id("frosted_ice")],
        blue_ice: id("blue_ice"),
        web: id("cobweb"),
        lava: id("lava"),
        climb: [id("ladder"), id("vine"), id("scaffolding")],
        bubbles: id("bubble_column"),
    }
});

fn block(w: &World, pos: Pos) -> Option<(u16, u32)> {
    let state = w.state(pos)?;
    GAME.blocks.block.get(state as usize).map(|b| (*b, state))
}

#[derive(Clone, Copy)]
struct Aabb {
    min: [f64; 3],
    max: [f64; 3],
}

impl Aabb {
    fn player(p: Vec3) -> Self {
        Aabb { min: [p.x - HALF, p.y, p.z - HALF], max: [p.x + HALF, p.y + HEIGHT, p.z + HALF] }
    }

    fn extend(mut self, d: [f64; 3]) -> Self {
        for i in 0..3 {
            if d[i] < 0.0 { self.min[i] += d[i] } else { self.max[i] += d[i] }
        }
        self
    }

    fn contract(mut self, d: [f64; 3]) -> Self {
        for i in 0..3 {
            self.min[i] += d[i];
            self.max[i] -= d[i];
        }
        self
    }

    fn shift(&mut self, axis: usize, d: f64) {
        self.min[axis] += d;
        self.max[axis] += d;
    }

    /// O ile `other` moze przesunac sie wzdluz osi, zanim uderzy w ten blok.
    fn limit(&self, other: &Aabb, axis: usize, d: f64) -> f64 {
        let beside = |i: usize| other.max[i] > self.min[i] && other.min[i] < self.max[i];
        if !beside((axis + 1) % 3) || !beside((axis + 2) % 3) {
            d
        } else if d > 0.0 && other.max[axis] <= self.min[axis] {
            d.min(self.min[axis] - other.max[axis])
        } else if d < 0.0 && other.min[axis] >= self.max[axis] {
            d.max(self.max[axis] - other.min[axis])
        } else {
            d
        }
    }

    fn hits(&self, o: &Aabb) -> bool {
        (0..3).all(|i| self.min[i] < o.max[i] && self.max[i] > o.min[i])
    }

    /// Bloki, w ktorych lezy to pudelko.
    fn cells(self) -> impl Iterator<Item = Pos> {
        let lo = self.min.map(|v| v.floor() as i32);
        let hi = self.max.map(|v| v.floor() as i32);
        (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).flat_map(move |z| (lo[0]..=hi[0]).map(move |x| (x, y, z))))
    }
}

fn solids(w: &World, mut q: Aabb) -> Vec<Aabb> {
    // Ploty i murki sa wyzsze niz jeden blok, wiec patrzymy tez pietro nizej.
    q.min[1] = q.min[1].floor() - 1.0;
    let mut out = Vec::new();
    for p in q.cells() {
        for s in w.state(p).map_or(&[][..], |s| GAME.blocks.shapes(s)) {
            let at = [p.0 as f64, p.1 as f64, p.2 as f64];
            out.push(Aabb { min: std::array::from_fn(|i| s[i] + at[i]), max: std::array::from_fn(|i| s[i + 3] + at[i]) });
        }
    }
    out
}

fn slide(near: &[Aabb], bb: &mut Aabb, axis: usize, d: f64) -> f64 {
    let d = near.iter().fold(d, |d, b| b.limit(bb, axis, d));
    bb.shift(axis, d);
    d
}

/// Glebokosc wody jak w grze: -1 brak, 0 pelna.
fn depth(state: Option<u32>) -> i32 {
    match state.and_then(|s| GAME.blocks.water.get(s as usize)) {
        Some(8) => 0,
        Some(d) => *d as i32,
        None => -1,
    }
}

fn solid(state: Option<u32>) -> bool {
    state.is_some_and(|s| GAME.blocks.solid.get(s as usize) == Some(&1))
}

fn water(w: &World, bb: Aabb) -> impl Iterator<Item = Pos> {
    bb.cells().filter(move |p| {
        let d = depth(w.state(*p));
        d >= 0 && bb.max[1].ceil() >= p.1 as f64 + 1.0 - (d + 1) as f64 / 9.0
    })
}

fn flow(w: &World, p: Pos) -> Vec3 {
    const SIDES: [Pos; 4] = [(0, 0, 1), (-1, 0, 0), (0, 0, -1), (1, 0, 0)];
    let here = depth(w.state(p));
    let mut f = Vec3::default();
    let mut add = |d: Pos, by: i32| {
        f.x += (d.0 * by) as f64;
        f.z += (d.2 * by) as f64;
    };
    for d in SIDES {
        let side = plus(p, d);
        let level = depth(w.state(side));
        if level >= 0 {
            add(d, level - here);
        } else if solid(w.state(side)) {
            let below = depth(w.state(plus(side, (0, -1, 0))));
            if below >= 0 {
                add(d, below - here + 8);
            }
        }
    }
    let unit = |v: Vec3| match v.len() {
        0.0 => v,
        n => Vec3::new(v.x / n, v.y / n, v.z / n),
    };
    if w.state(p).is_some_and(|s| GAME.blocks.water[s as usize] == 8) {
        for d in SIDES {
            let side = plus(p, d);
            if solid(w.state(side)) || solid(w.state(plus(side, (0, 1, 0)))) {
                f = unit(f);
                f.y -= 6.0;
            }
        }
    }
    unit(f)
}

/// Wcisniete klawisze. Kierunek chodzenia to kierunek patrzenia.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walk {
    pub forward: bool,
    pub jump: bool,
    pub sprint: bool,
}

#[derive(Default)]
pub struct Body {
    in_web: bool,
    /// Postac uderzyla w sciane.
    pub wall: bool,
}

impl Body {
    pub fn tick(&mut self, s: &mut State, walk: Walk) {
        if s.health <= 0.0 || s.flying || s.gamemode() == "spectator" || !s.world.has(s.me.pos.x, s.me.pos.z) {
            return;
        }
        // Id efektow w 1.21.11: lewitacja, powolne opadanie, laska delfina.
        let level = |id: i64| s.effects.get(&id).map_or(0.0, |a| *a as f64 + 1.0);
        let (levitation, slow, dolphin) = (level(24), level(27), level(29));
        let mut m = Move { w: &s.world, pos: s.me.pos, vel: s.me.vel, ground: s.me.on_ground, web: self.in_web, wall: false };
        let yaw = s.me.yaw.to_radians();
        let keys = Keys { walk, dir: (-yaw.sin(), yaw.cos()), speed: s.attribute("generic.movement_speed", 0.1), boost: level(7) * 0.1 };
        m.simulate(&keys, levitation, slow > 0.0, dolphin > 0.0);
        let (pos, vel, ground, web) = (m.pos, m.vel, m.ground, m.web);
        self.wall = m.wall;
        if [pos.x, pos.y, pos.z].iter().all(|v| v.is_finite()) {
            (s.me.pos, s.me.vel, s.me.on_ground) = (pos, vel, ground);
            self.in_web = web;
        }
    }
}

struct Keys {
    walk: Walk,
    dir: (f64, f64),
    speed: f64,
    /// Wyzszy skok z efektu.
    boost: f64,
}

struct Move<'a> {
    w: &'a World,
    pos: Vec3,
    vel: Vec3,
    ground: bool,
    web: bool,
    wall: bool,
}

impl Move<'_> {
    /// Rozpedza postac tam, gdzie patrzy.
    fn push(&mut self, k: &Keys, by: f64) {
        if k.walk.forward {
            self.vel.x += k.dir.0 * by * 0.98;
            self.vel.z += k.dir.1 * by * 0.98;
        }
    }

    fn simulate(&mut self, k: &Keys, levitation: f64, slow: bool, dolphin: bool) {
        let here = Aabb::player(self.pos);
        let mut push = Vec3::default();
        let mut wet = false;
        for p in water(self.w, here.contract([0.001, 0.401, 0.001])) {
            let f = flow(self.w, p);
            push = Vec3::new(push.x + f.x, push.y + f.y, push.z + f.z);
            wet = true;
        }
        let len = push.len();
        if len > 0.0 {
            self.vel.x += push.x / len * 0.014;
            self.vel.y += push.y / len * 0.014;
            self.vel.z += push.z / len * 0.014;
        }
        let lava = here.contract([0.1, 0.4, 0.1]).cells().any(|p| block(self.w, p).is_some_and(|(b, _)| b == IDS.lava));
        for v in [&mut self.vel.x, &mut self.vel.y, &mut self.vel.z] {
            if v.abs() < 0.003 {
                *v = 0.0;
            }
        }
        let gravity = GRAVITY * if self.vel.y <= 0.0 && slow { 0.125 } else { 1.0 };
        if wet || lava {
            let from = self.pos.y;
            if k.walk.jump {
                self.vel.y += 0.04;
            }
            self.push(k, 0.02);
            let inertia = if wet { 0.8 } else { 0.5 };
            let sideways = if wet && dolphin { 0.96 } else { inertia };
            self.step(self.vel);
            self.vel.y = self.vel.y * inertia - gravity / if wet { 16.0 } else { 4.0 };
            self.vel.x *= sideways;
            self.vel.z *= sideways;
            if self.wall {
                let to = Vec3::new(self.pos.x + self.vel.x, self.vel.y + 0.6 + from, self.pos.z + self.vel.z);
                let bb = Aabb::player(to);
                if !solids(self.w, bb).iter().any(|b| b.hits(&bb)) && water(self.w, bb).next().is_none() {
                    self.vel.y = 0.3;
                }
            }
        } else {
            let under = block(self.w, Vec3::new(self.pos.x, self.pos.y - 1.0, self.pos.z).floor());
            let inertia: f64 = match under {
                Some((b, _)) if self.ground => {
                    0.91 * match b {
                        b if b == IDS.slime => 0.8,
                        b if b == IDS.blue_ice => 0.989,
                        b if IDS.ice.contains(&b) => 0.98,
                        _ => 0.6,
                    }
                }
                _ => 0.91,
            };
            if k.walk.jump && self.ground {
                self.vel.y = 0.42 + k.boost;
                if k.walk.sprint {
                    self.vel.x += k.dir.0 * 0.2;
                    self.vel.z += k.dir.1 * 0.2;
                }
            }
            let sprint = if k.walk.sprint { 1.3 } else { 1.0 };
            let slip: f64 = inertia / 0.91;
            self.push(k, if self.ground { k.speed * sprint * 0.216_000_02 / slip.powi(3) } else { 0.02 * sprint });
            if self.on_ladder() {
                self.vel.x = self.vel.x.clamp(-0.15, 0.15);
                self.vel.z = self.vel.z.clamp(-0.15, 0.15);
                self.vel.y = self.vel.y.max(-0.15);
            }
            self.step(self.vel);
            if self.on_ladder() && self.wall {
                self.vel.y = 0.2;
            }
            if levitation > 0.0 {
                self.vel.y += (0.05 * levitation - self.vel.y) * 0.2;
            } else {
                self.vel.y -= gravity;
            }
            self.vel.y *= 0.98f32 as f64;
            self.vel.x *= inertia;
            self.vel.z *= inertia;
        }
    }

    fn on_ladder(&self) -> bool {
        block(self.w, self.pos.floor()).is_some_and(|(b, _)| IDS.climb.contains(&b))
    }

    fn step(&mut self, vel: Vec3) {
        let mut want = [vel.x, vel.y, vel.z];
        if self.web {
            want = [want[0] * 0.25, want[1] * 0.05, want[2] * 0.25];
            self.vel = Vec3::default();
            self.web = false;
        }
        let old = Aabb::player(self.pos);
        let near = solids(self.w, old.extend(want));
        let mut bb = old;
        let mut d = want;
        for axis in [1, 0, 2] {
            d[axis] = slide(&near, &mut bb, axis, d[axis]);
        }
        let blocked = |d: &[f64; 3]| d[0] != want[0] || d[2] != want[2];
        if (self.ground || (d[1] != want[1] && want[1] < 0.0)) && blocked(&d) {
            // Wejscie na niski prog.
            let near = solids(self.w, old.extend([want[0], STEP, want[2]]));
            let wide = old.extend([d[0], 0.0, d[2]]);
            let mut best: Option<([f64; 3], Aabb)> = None;
            let mut up1 = STEP;
            for b in &near {
                up1 = b.limit(&wide, 1, up1);
            }
            let up2 = near.iter().fold(STEP, |d, b| b.limit(&old, 1, d));
            for up in [up2, up1] {
                let mut b = old;
                b.shift(1, up);
                let x = slide(&near, &mut b, 0, want[0]);
                let z = slide(&near, &mut b, 2, want[2]);
                if best.is_none_or(|(o, _)| x * x + z * z > o[0] * o[0] + o[2] * o[2]) {
                    best = Some(([x, -up, z], b));
                }
            }
            let (mut s, mut b) = best.unwrap();
            s[1] = slide(&near, &mut b, 1, s[1]);
            if s[0] * s[0] + s[2] * s[2] > d[0] * d[0] + d[2] * d[2] {
                (d, bb) = (s, b);
            }
        }
        self.pos = Vec3::new(bb.min[0] + HALF, bb.min[1], bb.min[2] + HALF);
        self.wall = blocked(&d);
        let flat = d[1] != want[1];
        self.ground = flat && want[1] < 0.0;
        if d[0] != want[0] {
            self.vel.x = 0.0;
        }
        if d[2] != want[2] {
            self.vel.z = 0.0;
        }
        if flat {
            let feet = block(self.w, Vec3::new(self.pos.x, self.pos.y - 0.2, self.pos.z).floor());
            self.vel.y = if feet.is_some_and(|(b, _)| b == IDS.slime) { -self.vel.y } else { 0.0 };
        }
        for p in bb.contract([0.001; 3]).cells() {
            let Some((b, state)) = block(self.w, p) else { continue };
            if b == IDS.web {
                self.web = true;
            } else if b == IDS.bubbles {
                let top = self.w.state(plus(p, (0, 1, 0))) == Some(0);
                self.vel.y = if GAME.blocks.down.contains(&state) {
                    (self.vel.y - 0.03).max(if top { -0.9 } else { -0.3 })
                } else if top {
                    (self.vel.y + 0.1).min(1.8)
                } else {
                    (self.vel.y + 0.06).min(0.7)
                };
            }
        }
    }
}
