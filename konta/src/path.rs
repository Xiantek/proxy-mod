//! Ktoredy moze isc konto, ktore kopie: co jest bezpieczne, co mozna rozbic i jak dojsc do rudy, dropu i skrzynki.
//! Zasady z moda AutoMiner 2.7.4.
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use crate::data::GAME;
use crate::mine::is_container;
use crate::text::has;
use crate::world::{FACES, Pos, Vec3, World, plus};

/// Poludnie, zachod, polnoc, wschod: kazdy nastepny jest o cwierc obrotu w prawo.
pub const SIDES: [Pos; 4] = [(0, 0, 1), (-1, 0, 0), (0, 0, -1), (1, 0, 0)];
pub const YAW: [f64; 4] = [0.0, 90.0, 180.0, 270.0];

const DANGER: [&str; 15] = [
    "magma_block", "fire", "soul_fire", "campfire", "soul_campfire", "cactus", "sweet_berry_bush", "wither_rose", "powder_snow", "cobweb",
    "pointed_dripstone", "nether_portal", "end_portal", "spawner", "trial_spawner",
];

pub fn to_side(p: Pos, side: usize, n: i32) -> Pos {
    let d = SIDES[side];
    (p.0 + d.0 * n, p.1, p.2 + d.2 * n)
}

pub fn mid(p: Pos) -> Vec3 {
    Vec3::new(p.0 as f64 + 0.5, p.1 as f64 + 0.5, p.2 as f64 + 0.5)
}

pub fn falling(name: &str) -> bool {
    matches!(name, "sand" | "red_sand" | "gravel" | "suspicious_sand" | "suspicious_gravel" | "dragon_egg") || name.ends_with("_concrete_powder") || name.ends_with("anvil")
}

fn walk(a: Pos, b: Pos) -> i32 {
    (a.0 - b.0).abs() + (a.2 - b.2).abs()
}

fn all(a: Pos, b: Pos) -> i32 {
    walk(a, b) + (a.1 - b.1).abs()
}

pub struct Sense<'a> {
    pub world: &'a World,
    /// Omija takze miejsca obok lawy, wody i spadajacych blokow.
    pub avoid: bool,
    /// Wolno wejsc do wody, bo innej drogi nie ma.
    pub wade: bool,
    pub blocked: &'a HashMap<Pos, u64>,
}

/// Co wolno sciezce i kiedy sie konczy.
struct Plan<'a> {
    nodes: usize,
    cost: f64,
    y: (i32, i32),
    /// Koszt przejscia na to pole, gdy trzeba rozbic tyle blokow.
    step: &'a dyn Fn(Pos, Pos, i32) -> f64,
    guess: &'a dyn Fn(Pos) -> f64,
}

impl Sense<'_> {
    /// Nazwa bloku. Niewczytany swiat jest pustym napisem i nigdzie nie wolno w nim wejsc.
    pub fn name(&self, p: Pos) -> &'static str {
        self.world.state(p).map_or("", |s| GAME.blocks.name(s))
    }

    pub fn wet(&self, p: Pos) -> bool {
        self.lava(p) || self.water(p)
    }

    fn water(&self, p: Pos) -> bool {
        self.world.state(p).is_some_and(|s| GAME.blocks.water[s as usize] >= 0)
    }

    fn lava(&self, p: Pos) -> bool {
        self.name(p) == "lava"
    }

    pub fn dangerous(&self, p: Pos) -> bool {
        let n = self.name(p);
        n.is_empty() || self.wet(p) || DANGER.contains(&n)
    }

    /// Woda, w ktora wolno teraz wejsc.
    fn shallow(&self, p: Pos) -> bool {
        self.wade && self.water(p)
    }

    fn fluid(&self, p: Pos) -> bool {
        self.lava(p) || self.water(p) && !self.wade
    }

    fn empty(&self, p: Pos) -> bool {
        self.world.state(p).is_some_and(|s| GAME.blocks.shapes(s).is_empty())
    }

    pub fn passable(&self, p: Pos) -> bool {
        self.empty(p) && !self.dangerous(p)
    }

    /// Miejsce na cala postac.
    pub fn open(&self, feet: Pos) -> bool {
        self.free(feet) && self.free(plus(feet, (0, 1, 0)))
    }

    /// Nic tu nie trzeba rozbijac.
    pub fn free(&self, p: Pos) -> bool {
        self.passable(p) || self.shallow(p)
    }

    /// Wysokosc bloku, od 0 do 1.5.
    fn top(&self, p: Pos) -> f64 {
        self.world.state(p).map_or(0.0, |s| GAME.blocks.shapes(s).iter().fold(0.0, |m, b| b[4].max(m)))
    }

    pub fn floor(&self, p: Pos) -> bool {
        if self.dangerous(p) || self.top(p) < 0.85 {
            return false;
        }
        let under = plus(p, (0, -1, 0));
        !(self.avoid && falling(self.name(p)) && (self.empty(under) || self.fluid(under)))
    }

    pub fn breakable(&self, p: Pos) -> bool {
        if self.dangerous(p) {
            return false;
        }
        if self.passable(p) {
            return true;
        }
        let state = self.world.state(p).unwrap_or(0);
        if GAME.blocks.dig(state).0 < 0.0 || is_container(self.name(p)) {
            return false;
        }
        if !self.avoid {
            return true;
        }
        if FACES.iter().any(|f| self.fluid(plus(p, *f))) {
            return false;
        }
        // Woda albo lawa nad piaskiem spadnie razem z nim.
        let mut up = plus(p, (0, 1, 0));
        for _ in 0..3 {
            if !falling(self.name(up)) {
                break;
            }
            up = plus(up, (0, 1, 0));
            if self.fluid(up) {
                return false;
            }
        }
        true
    }

    fn enterable(&self, p: Pos) -> bool {
        self.shallow(p) || self.passable(p) || self.breakable(p)
    }

    /// Czy mozna tu bezpiecznie stanac, w razie potrzeby po rozbiciu blokow.
    pub fn stand(&self, feet: Pos) -> bool {
        let head = plus(feet, (0, 1, 0));
        if !self.floor(plus(feet, (0, -1, 0))) || !self.enterable(feet) || !self.enterable(head) {
            return false;
        }
        if !self.avoid {
            return true;
        }
        let above = plus(head, (0, 1, 0));
        let drips = falling(self.name(above)) && self.fluid(plus(above, (0, 1, 0)));
        let near = |p: Pos| self.fluid(p) || ["fire", "soul_fire", "cactus", "sweet_berry_bush"].contains(&self.name(p));
        !(self.fluid(above) || self.name(above) == "pointed_dripstone" || drips) && !SIDES.iter().any(|d| near(plus(feet, *d)) || near(plus(head, *d)))
    }

    /// Przejscie na sasiednie pole: rowno, o jeden w gore albo do trzech w dol.
    pub fn step(&self, from: Pos, to: Pos) -> bool {
        let dy = to.1 - from.1;
        if walk(from, to) != 1 || !(-3..=1).contains(&dy) || self.blocked.contains_key(&to) || !self.stand(to) {
            return false;
        }
        let clear = |p: Pos| self.passable(p) || self.breakable(p);
        match dy {
            1 => clear(plus(from, (0, 2, 0))),
            0 => true,
            -1 => clear(plus(to, (0, 2, 0))),
            _ => (to.1..from.1).all(|y| self.passable((to.0, y, to.2))) && (from.1..=from.1 + 1).all(|y| clear((to.0, y, to.2))),
        }
    }

    /// Bloki do rozbicia przed takim krokiem, w kolejnosci.
    fn obstacles(&self, from: Pos, to: Pos) -> Vec<Pos> {
        let list = match to.1 - from.1 {
            1.. => vec![plus(from, (0, 2, 0)), plus(to, (0, 1, 0)), to],
            0 => vec![plus(to, (0, 1, 0)), to],
            _ => (to.1..=from.1 + 1).rev().map(|y| (to.0, y, to.2)).collect(),
        };
        list.into_iter().filter(|p| !self.empty(*p)).collect()
    }

    pub fn in_the_way(&self, from: Pos, to: Pos) -> Option<Pos> {
        self.obstacles(from, to).first().copied()
    }

    /// A*. `score` ocenia pole jako cel (mniej to lepiej); true obok oceny konczy szukanie.
    fn search(&self, start: Pos, plan: Plan, mut score: impl FnMut(Pos, f64) -> Option<(f64, bool)>) -> Option<VecDeque<Pos>> {
        let key = |f: f64| Reverse((f * 1000.0) as i64);
        let mut open = BinaryHeap::from([(key((plan.guess)(start)), start)]);
        let mut known: HashMap<Pos, (f64, Pos)> = HashMap::from([(start, (0.0, start))]);
        let mut done: HashSet<Pos> = HashSet::new();
        let mut best: Option<(f64, Pos)> = None;
        while let Some((_, at)) = open.pop() {
            if !done.insert(at) {
                continue;
            }
            if done.len() > plan.nodes {
                break;
            }
            let g = known[&at].0;
            if at != start
                && let Some((s, stop)) = score(at, g)
                && best.is_none_or(|(b, _)| s < b)
            {
                best = Some((s, at));
                if stop {
                    break;
                }
            }
            if g >= plan.cost {
                continue;
            }
            for side in 0..4 {
                for dy in -3..=1 {
                    let next = plus(to_side(at, side, 1), (0, dy, 0));
                    if next.1 < plan.y.0 || next.1 > plan.y.1 || !self.step(at, next) {
                        continue;
                    }
                    let cost = g + (plan.step)(at, next, self.obstacles(at, next).len() as i32);
                    if known.get(&next).is_none_or(|(old, _)| cost < *old - 1e-6) {
                        known.insert(next, (cost, at));
                        done.remove(&next);
                        open.push((key(cost + (plan.guess)(next)), next));
                    }
                }
            }
        }
        let mut at = best?.1;
        let mut out = VecDeque::new();
        while at != start {
            out.push_front(at);
            at = known[&at].1;
        }
        Some(out)
    }

    /// Czy z tego pola da sie wrocic na wysokosc tunelu.
    fn returns(&self, from: Pos, y: i32) -> bool {
        let limit = 8.max((y - from.1).abs() + 5);
        let mut queue = VecDeque::from([from]);
        let mut seen = HashSet::from([from]);
        let mut visited = 0;
        while let Some(at) = queue.pop_front().filter(|_| visited < 220) {
            visited += 1;
            if at.1 == y {
                return true;
            }
            if all(at, from) >= limit {
                continue;
            }
            for side in 0..4 {
                for dy in [(y - at.1).signum(), 0] {
                    let next = plus(to_side(at, side, 1), (0, dy, 0));
                    if !seen.contains(&next) && self.step(at, next) {
                        seen.insert(next);
                        queue.push_back(next);
                    }
                }
            }
        }
        false
    }

    /// Miejsce, z ktorego reka siega rudy. `close`: tuz obok niej.
    pub fn to_ore(&self, start: Pos, ore: Pos, base: i32, close: bool) -> Option<VecDeque<Pos>> {
        let anchor = if (start.1 - base).abs() <= 4 { base } else { start.1 };
        let level = if ore.1 >= anchor + 3 {
            (ore.1 - 1).min(anchor + 4)
        } else if ore.1 <= anchor - 2 {
            ore.1.max(anchor - 3)
        } else {
            anchor
        };
        let guess = |p: Pos| walk(p, ore) as f64 * 0.65 + (p.1 - level).abs() as f64 * 0.8;
        let step = |a: Pos, b: Pos, n: i32| 0.65 + n as f64 * 0.55 + if a.1 != b.1 { 0.25 } else { 0.0 };
        let y = (anchor.min(level).min(start.1), anchor.max(level).max(start.1));
        self.search(start, Plan { nodes: 420, cost: 18.0, y, step: &step, guess: &guess }, |at, g| {
            if at == plus(ore, (0, 1, 0)) {
                return None;
            }
            let (c, o) = (mid(at), mid(ore));
            let side = (c.x - o.x).powi(2) + (c.z - o.z).powi(2);
            let reach = side + (at.1 as f64 + 1.62 - o.y).powi(2);
            let near = if close { side <= 3.0625 && reach <= 18.0 && (at.1 - 1..=at.1 + 2).contains(&ore.1) } else { reach <= 13.69 };
            (near && self.returns(at, anchor)).then_some((g + side * 0.9, side <= 1.15 && (at.1 - level).abs() <= 1))
        })
    }

    /// Pole, na ktorym przedmiot sam wpadnie do ekwipunku.
    pub fn to_drop(&self, start: Pos, drop: Vec3, base: i32) -> Option<VecDeque<Pos>> {
        let cell = drop.floor();
        let anchor = if (start.1 - base).abs() <= 4 { base } else { start.1 };
        let guess = |p: Pos| walk(p, cell) as f64 * 0.7 + (p.1 - cell.1).abs() as f64 * 0.5;
        let step = |a: Pos, b: Pos, n: i32| 0.7 + n as f64 * 1.05 + if a.1 != b.1 { 0.55 } else { 0.0 };
        let y = (anchor.min(start.1) - 4, anchor.max(start.1) + 4);
        self.search(start, Plan { nodes: 720, cost: 32.0, y, step: &step, guess: &guess }, |at, g| {
            let c = mid(at);
            let (x, z, up) = ((c.x - drop.x).abs(), (c.z - drop.z).abs(), drop.y - at.1 as f64);
            let near = x <= 1.15 && z <= 1.15 && (-0.5..=2.05).contains(&up) && all(at, start) < 18;
            let exact = (at.0, at.2) == (cell.0, cell.2);
            (near && self.returns(at, anchor)).then(|| (g + (x * x + z * z) * 1.6 + (at.1 - anchor).abs() as f64 * 0.5 - if exact { 1.8 } else { 0.0 }, exact && g <= 3.0))
        })
    }

    /// Obejscie przeszkody: do przodu, a gdy sie nie da, kawalek w bok. `level`: szuka drogi na wysokosc tunelu.
    pub fn detour(&self, start: Pos, way: usize, base: i32, bias: i32, sideways: bool, level: bool) -> Option<VecDeque<Pos>> {
        let along = |p: Pos, w: usize| (p.0 - start.0) * SIDES[w].0 + (p.2 - start.2) * SIDES[w].2;
        let off = |p: Pos| (p.1 - base).abs() as f64;
        let guess = |p: Pos| if level { off(p) * 1.2 } else { (2 - along(p, way)).max(0) as f64 * 0.8 + off(p) * 0.7 };
        let step = |a: Pos, b: Pos, n: i32| 1.0 + n as f64 * 0.35 + if a.1 != b.1 { 0.65 } else { 0.0 } + off(b) * 0.85;
        let y = (base.min(start.1) - 3, base.max(start.1) + 3);
        // Cel zastepczy jest zawsze gorszy od prawdziwego.
        const SPARE: f64 = 1000.0;
        self.search(start, Plan { nodes: 850, cost: 24.0, y, step: &step, guess: &guess }, |at, g| {
            let (ahead, side) = (along(at, way), along(at, (way + 1) % 4) * bias);
            if level {
                if at.1 == base {
                    return Some((g - ahead as f64 * 0.6, ahead >= 1 && g <= 6.0));
                }
                let gain = off(start) - off(at);
                return (gain > 0.0).then_some((SPARE - gain * 20.0 - ahead as f64 * 2.0 + g, false));
            }
            if ahead >= 1 && self.step(at, to_side(at, way, 1)) {
                return Some((g + off(at) * 2.2 + if ahead == 1 { 1.5 } else { 0.0 }, at.1 == base && ahead >= 2 && g <= 7.0));
            }
            (ahead >= 1 || sideways && side >= 2).then(|| (SPARE - ahead as f64 * 14.0 - side as f64 * 2.0 + off(at) * 3.0 + g * 0.4, false))
        })
    }

    // ---- baza ----

    /// Pole, przez ktore przejdzie postac bez kopania: powietrze, woda, klapa albo niski dywan.
    fn hall(&self, p: Pos) -> bool {
        !self.name(p).is_empty() && !self.lava(p) && (self.top(p) <= 0.45 || self.name(p).ends_with("trapdoor"))
    }

    fn walkable(&self, feet: Pos) -> bool {
        let under = plus(feet, (0, -1, 0));
        self.hall(feet) && self.empty(plus(feet, (0, 1, 0))) && !self.lava(under) && (!self.empty(under) || self.water(feet))
    }

    /// Droga do skrzynki albo jak najblizej niej.
    pub fn walk(&self, start: Pos, chest: Pos) -> Option<VecDeque<Pos>> {
        let mut queue = VecDeque::from([start]);
        let mut from: HashMap<Pos, Pos> = HashMap::from([(start, start)]);
        let mut best = (i32::MAX, start);
        let mut visited = 0;
        while let Some(at) = queue.pop_front().filter(|_| visited < 1500) {
            visited += 1;
            let d = (at.0 - chest.0).pow(2) + (at.1 - chest.1).pow(2) + (at.2 - chest.2).pow(2);
            if d < best.0 {
                best = (d, at);
            }
            if walk(at, chest) <= 2 && (at.1 - chest.1).abs() <= 2 {
                best.1 = at;
                break;
            }
            for side in 0..4 {
                for dy in [0, 1, -1] {
                    let next = plus(to_side(at, side, 1), (0, dy, 0));
                    let head = dy != 1 || self.empty(plus(at, (0, 2, 0)));
                    if !from.contains_key(&next) && all(next, start) <= 32 && head && self.walkable(next) {
                        from.insert(next, at);
                        queue.push_back(next);
                    }
                }
            }
        }
        let mut at = best.1;
        let mut out = VecDeque::new();
        while at != start {
            out.push_front(at);
            at = from[&at];
        }
        (!out.is_empty()).then_some(out)
    }

    /// Zapisana skrzynka, a bez niej ta w poblizu, ktora najbardziej wyglada na magazyn (z lejem pod spodem).
    pub fn base_chest(&self, feet: Pos, saved: Option<Pos>) -> Option<Pos> {
        if let Some(s) = saved.filter(|s| all(*s, feet) <= 32 && is_container(self.name(*s))) {
            return Some(s);
        }
        let mut best: Option<(f64, Pos)> = None;
        for (x, y, z) in (-14..=14).flat_map(|x| (-1..=3).flat_map(move |y| (-14..=14).map(move |z| (x, y, z)))) {
            let p = plus(feet, (x, y, z));
            if !is_container(self.name(p)) {
                continue;
            }
            let (one, two) = (plus(p, (0, -1, 0)), plus(p, (0, -2, 0)));
            let trap = self.name(one).ends_with("trapdoor") || SIDES.iter().any(|d| self.name(plus(one, *d)).ends_with("trapdoor"));
            let hopper = self.name(one) == "hopper";
            let store = if (hopper || trap) && has(self.name(two), &["chest"]) { 1000.0 } else if hopper { 450.0 } else { 0.0 };
            let score = store + if y == 2 { 120.0 } else { 0.0 } - ((x * x + z * z) as f64).sqrt() * 10.0;
            if best.is_none_or(|(b, _)| score > b) {
                best = Some((score, p));
            }
        }
        best.map(|(_, p)| p)
    }

    /// Najblizszy szyb w dol z woda albo znosnym dnem. Po drodze moga byc najwyzej trzy bloki z generatora.
    pub fn shaft(&self, feet: Pos) -> Option<Pos> {
        let good = |col: Pos| {
            if !self.hall(col) || !self.hall(plus(col, (0, 1, 0))) {
                return false;
            }
            let (mut drop, mut plugs) = (0, 0);
            for dy in 1..=80 {
                let p = plus(col, (0, -dy, 0));
                let n = self.name(p);
                if n.is_empty() || self.lava(p) {
                    return false;
                }
                if self.water(p) {
                    return drop >= 6;
                }
                if self.empty(p) || n.ends_with("trapdoor") {
                    drop += 1;
                } else if dy <= 12 && plugs < 3 && !is_container(n) && n != "hopper" && !n.contains("obsidian") && self.breakable(p) && (drop > 0 || n == "cobblestone") {
                    plugs += 1;
                } else {
                    return (6..=20).contains(&drop);
                }
            }
            false
        };
        let mut all: Vec<Pos> = (-6..=6).flat_map(|x| (-6..=6).map(move |z| plus(feet, (x, 0, z)))).collect();
        all.sort_by_key(|p| (p.0 - feet.0).pow(2) + (p.2 - feet.2).pow(2));
        all.into_iter().find(|p| good(*p))
    }
}
