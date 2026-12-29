//! Pamieta wszystko, co serwer powiedzial o swiecie, tak zeby w kazdej chwili
//! mozna bylo pokazac to zwyklemu Minecraftowi, jakby byl tu od poczatku.
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use serde_json::Value;

use crate::data::GAME;
use crate::nbt;
use crate::proto::{Dir, Phase, Raw, Reader, Res, Val, decode, encode, some_items};
use crate::text::of;
use crate::world::{Pos, Vec3, World};

/// Zbior pakietow, z ktorych kazdy nadpisuje jakies klucze. Zbedne znikaja, wiec nie rosnie bez konca.
pub struct Latest<K>(Vec<(Raw, Vec<K>)>);

impl<K> Default for Latest<K> {
    fn default() -> Self {
        Latest(Vec::new())
    }
}

impl<K: PartialEq> Latest<K> {
    pub fn add(&mut self, raw: &Raw, keys: Vec<K>) {
        self.drop(&keys);
        if !keys.is_empty() {
            self.0.push((raw.clone(), keys));
        }
    }

    pub fn drop(&mut self, keys: &[K]) {
        self.0.retain_mut(|(_, k)| {
            k.retain(|x| !keys.contains(x));
            !k.is_empty()
        });
    }

    pub fn raws(&self) -> impl Iterator<Item = &Raw> {
        self.0.iter().map(|(r, _)| r)
    }
}

// Klucze pol ekwipunku, ktore nie sa numerem slotu.
const ALL: i64 = -3;
const TRADES: i64 = -2;
const CURSOR: i64 = -1;
const PROPERTY: i64 = 1000;

/// Pakiety, z ktorych liczy sie tylko ostatni.
const SINGLE: [&str; 25] = [
    "difficulty", "declare_recipes", "recipe_book_settings", "declare_commands", "server_data", "playerlist_header",
    "initialize_world_border", "world_border_center", "world_border_lerp_size", "world_border_size",
    "world_border_warning_delay", "world_border_warning_reach", "update_time", "spawn_position",
    "set_ticking_state", "update_view_position", "simulation_distance", "tags", "custom_report_details",
    "server_links", "abilities", "experience", "update_health", "select_advancement_tab", "camera",
];

#[derive(Default)]
pub struct Entity {
    spawn: Val,
    meta: Latest<i64>,
    attributes: Latest<String>,
    equipment: Latest<i64>,
    effects: Latest<i64>,
    leash: Option<Raw>,
    /// Przedmiot lezacy na ziemi.
    item: Val,
    invisible: bool,
}

/// Inny gracz w poblizu.
pub struct Neighbor {
    pub name: String,
    pub pos: Vec3,
    pub invisible: bool,
    /// Jest na liscie graczy (Tab). Postacie sterowane przez serwer zwykle na niej nie sa.
    pub listed: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Me {
    pub pos: Vec3,
    pub yaw: f64,
    pub pitch: f64,
    pub on_ground: bool,
    pub vel: Vec3,
}

#[derive(Default)]
pub struct Bag {
    pub raws: Latest<i64>,
    pub slots: Vec<Val>,
    pub state_id: i64,
}

#[derive(Default)]
pub struct Window {
    pub id: i64,
    pub title: Val,
    open: Raw,
    pub bag: Bag,
    /// Serwer przyslal juz zawartosc.
    pub filled: bool,
    /// Ile pol ma samo menu, bez ekwipunku gracza pod nim.
    pub size: usize,
}

/// Pola okna wedlug jego rodzaju. Kolejnosc z rejestru minecraft:menu w 1.21.11.
fn menu_size(kind: i64) -> usize {
    match kind {
        0..=5 => (kind as usize + 1) * 9,
        6 => 9,
        7 => 10,
        9 | 17 => 1,
        11 | 16 => 5,
        12 => 10,
        13 | 24 => 2,
        18 | 21 => 4,
        20 => 27,
        _ => 3,
    }
}

#[derive(Default)]
struct Config {
    round: Vec<(&'static str, Raw)>,
    raws: Vec<(&'static str, Raw)>,
    registries: HashMap<String, Vec<(String, Val)>>,
}

struct Team {
    look: Val,
    players: Vec<String>,
}

struct Score {
    objective: String,
    owner: String,
    raw: Raw,
}

struct Boss {
    add: Raw,
    updates: Latest<i64>,
    title: String,
}

struct Riders {
    raw: Raw,
    list: Vec<i64>,
}

/// To, co serwer kasuje przy ponownym wejsciu do gry.
#[derive(Default)]
pub struct State {
    config: Config,
    pub cookies: HashMap<String, Val>,
    pub packs: Vec<(u128, Val)>,
    failed: HashSet<&'static str>,

    login: Val,
    pub world: World,
    single: HashMap<&'static str, Raw>,
    view_distance: i64,
    weather: Latest<&'static str>,
    op_level: Option<Raw>,
    recipes: Vec<Raw>,
    advancements: Vec<Raw>,
    pub players: BTreeMap<u128, Val>,
    teams: BTreeMap<String, Team>,
    objectives: BTreeMap<String, Val>,
    scores: Vec<Score>,
    displays: BTreeMap<i64, Raw>,
    bosses: Vec<(u128, Boss)>,
    biomes: Latest<(i64, i64)>,
    waypoints: HashMap<String, Vec<Raw>>,
    maps: BTreeMap<i32, Vec<Raw>>,
    pub dialog: Option<Raw>,
    pub me: Me,
    pub health: f64,
    pub food: i64,
    pub flying: bool,
    pub held: usize,
    /// Efekty gracza: id i sila.
    pub effects: HashMap<i64, i64>,
    /// Cechy gracza policzone razem z dodatkami, np. generic.movement_speed. Bez dodatku za sprint.
    attributes: HashMap<String, f64>,
    pub inventory: Bag,
    pub window: Option<Window>,
    pub cursor: Val,
    entities: BTreeMap<i64, Entity>,
    riders: BTreeMap<i64, Riders>,
    myself: Entity,
}

fn to_byte(degrees: f64) -> Val {
    Val::Int((degrees * 256.0 / 360.0).floor() as i64 as i8 as i64)
}

fn vec(v: &Val) -> Vec3 {
    Vec3::new(v.get("x").num(), v.get("y").num(), v.get("z").num())
}

fn read(raw: &Raw) -> Res<Val> {
    decode(Phase::Play, Dir::Client, raw)
}

fn real(item: &Val) -> Option<&Val> {
    (item.get("itemCount").int() > 0).then_some(item)
}

impl Bag {
    fn put(&mut self, slot: usize, item: Val) {
        if self.slots.len() <= slot {
            self.slots.resize(slot + 1, Val::Null);
        }
        self.slots[slot] = item;
    }

    pub fn get(&self, slot: usize) -> Option<&Val> {
        self.slots.get(slot).and_then(real)
    }
}

impl State {
    fn reset(&mut self) {
        *self = State {
            config: std::mem::take(&mut self.config),
            cookies: std::mem::take(&mut self.cookies),
            packs: std::mem::take(&mut self.packs),
            failed: std::mem::take(&mut self.failed),
            health: 20.0,
            food: 20,
            ..Default::default()
        };
    }

    /// Ramki z mapami tuz przy postaci.
    pub fn maps_near(&self) -> bool {
        // Id ramki i swiecacej ramki w 1.21.11.
        let frame = |e: &Entity| [60, 73].contains(&e.spawn.get("type").int());
        let me = &self.me.pos;
        let near = |e: &Entity| Vec3::new(e.spawn.get("x").num() - me.x, e.spawn.get("y").num() - me.y, e.spawn.get("z").num() - me.z).len() < 8.0;
        !self.maps.is_empty() && self.entities.values().any(|e| frame(e) && near(e))
    }

    /// Cecha gracza albo podana wartosc, gdy serwer jej nie przyslal.
    pub fn attribute(&self, name: &str, default: f64) -> f64 {
        self.attributes.get(name).copied().unwrap_or(default)
    }

    fn near<'a>(&'a self, kind: i64) -> impl Iterator<Item = (i64, &'a Entity, Vec3)> {
        self.entities.iter().filter(move |(_, e)| e.spawn.get("type").int() == kind).map(|(id, e)| (*id, e, vec(&e.spawn)))
    }

    /// Przedmioty na ziemi: numer, miejsce i zawartosc.
    pub fn drops(&self) -> impl Iterator<Item = (i64, Vec3, &Val)> {
        self.near(GAME.entities.item).filter(|(_, e, _)| real(&e.item).is_some()).map(|(id, e, at)| (id, at, &e.item))
    }

    pub fn neighbors(&self) -> impl Iterator<Item = Neighbor> {
        self.near(GAME.entities.player).map(|(_, e, pos)| {
            let known = self.players.get(&e.spawn.get("objectUUID").uuid());
            let name = known.map_or("", |p| p.get("player").get("name").str());
            Neighbor { name: if name.is_empty() { "?".into() } else { name.into() }, pos, invisible: e.invisible, listed: known.is_some() }
        })
    }

    /// Cos spada w tej kolumnie, np. piasek.
    pub fn falling_at(&self, at: Pos) -> bool {
        self.near(GAME.entities.falling_block).any(|(_, _, p)| {
            let p = p.floor();
            (p.0, p.2) == (at.0, at.2) && (at.1 - 1..at.1 + 5).contains(&p.1)
        })
    }

    /// Napisy z paskow na gorze ekranu.
    pub fn boss_titles(&self) -> impl Iterator<Item = &str> {
        self.bosses.iter().map(|(_, b)| b.title.as_str())
    }

    /// Czy to miejsce lezy w granicach swiata.
    pub fn inside_border(&self, x: f64, z: f64) -> bool {
        let get = |name: &str| self.single.get(name).and_then(|r| read(r).ok());
        let Some(b) = get("initialize_world_border") else { return true };
        let center = get("world_border_center").unwrap_or_else(|| b.clone());
        let size = get("world_border_size").map(|s| s.get("diameter").num()).or_else(|| get("world_border_lerp_size").map(|s| s.get("newDiameter").num()));
        let half = size.unwrap_or(b.get("newDiameter").num()) / 2.0;
        half <= 0.0 || (x - center.get("x").num()).abs() < half && (z - center.get("z").num()).abs() < half
    }

    pub fn world_name(&self) -> &str {
        self.login.get("worldState").get("name").str()
    }

    /// Poziom zaklecia na przedmiocie. Numery zaklec ustala serwer.
    pub fn enchant(&self, item: &Val, name: &str) -> i64 {
        let list = crate::items::component(item, "enchantments").map_or(&[][..], |c| c.get("enchantments").list());
        let is = |id: i64| self.registry_name("minecraft:enchantment", id).is_some_and(|n| n.trim_start_matches("minecraft:") == name);
        list.iter().find(|e| is(e.get("id").int())).map_or(0, |e| e.get("level").int())
    }

    pub fn entity_id(&self) -> i64 {
        if self.login.is_null() { -1 } else { self.login.get("entityId").int() }
    }

    pub fn gamemode(&self) -> &str {
        self.login.get("worldState").get("gamemode").str()
    }

    /// Pojazd, w ktorym siedzi gracz.
    pub fn vehicle(&self) -> Option<i64> {
        let me = self.entity_id();
        self.riders.iter().find(|(_, r)| r.list.contains(&me)).map(|(id, _)| *id)
    }

    fn entity(&mut self, id: i64) -> Option<&mut Entity> {
        if id == self.entity_id() { Some(&mut self.myself) } else { self.entities.get_mut(&id) }
    }

    // ---- faza konfiguracji ----

    pub fn start_config(&mut self) {
        self.config.round.clear();
    }

    pub fn observe_config(&mut self, name: &'static str, raw: &Raw) -> Res<()> {
        if ["registry_data", "tags", "feature_flags", "custom_payload", "custom_report_details", "server_links"].contains(&name) {
            self.config.round.push((name, raw.clone()));
        }
        if name == "registry_data" {
            let p = decode(Phase::Config, Dir::Client, raw)?;
            let entries = p.get("entries").list().iter().map(|e| (e.get("key").str().to_owned(), e.get("value").clone())).collect();
            self.config.registries.insert(p.get("id").str().to_owned(), entries);
        } else if name == "reset_chat" {
            self.packs.clear();
        }
        Ok(())
    }

    pub fn finish_config(&mut self) {
        // Serwer, ktory przerzuca miedzy trybami, moze nie powtorzyc rejestrow. Gra zostaje wtedy przy starych.
        let round = std::mem::take(&mut self.config.round);
        self.config.raws.retain(|(n, _)| !round.iter().any(|(m, _)| m == n));
        self.config.raws.extend(round);
        self.config.raws.sort_by_key(|(n, _)| *n == "tags");
    }

    pub fn config_raws(&self) -> impl Iterator<Item = &Raw> {
        self.config.raws.iter().map(|(_, r)| r)
    }

    pub fn registry_entry(&self, registry: &str, index: i64) -> Option<Value> {
        let (_, value) = self.config.registries.get(registry)?.get(usize::try_from(index).ok()?)?;
        (!value.is_null()).then(|| nbt::simple(value.bin()))
    }

    fn registry_name(&self, registry: &str, index: i64) -> Option<&str> {
        self.config.registries.get(registry)?.get(usize::try_from(index).ok()?).map(|(n, _)| n.as_str())
    }

    fn set_dimension(&mut self) {
        let index = self.login.get("worldState").get("dimension").int();
        if let Some(t) = self.registry_entry("minecraft:dimension_type", index)
            && let (Some(min), Some(height)) = (t["min_y"].as_i64(), t["height"].as_i64())
        {
            (self.world.min_y, self.world.height) = (min as i32, height as i32);
        }
    }

    // ---- faza gry ----

    /// Zapisuje pakiet i zwraca jego tresc, jesli trzeba bylo ja odczytac.
    /// Blad zglaszamy tylko raz dla kazdego rodzaju pakietu.
    pub fn observe(&mut self, name: &'static str, raw: &Raw) -> Result<Val, Option<String>> {
        if SINGLE.contains(&name) {
            self.single.insert(name, raw.clone());
        }
        self.take_in(name, raw).map_err(|e| self.failed.insert(name).then_some(e))
    }

    fn take_in(&mut self, name: &'static str, raw: &Raw) -> Res<Val> {
        // Tych pakietow nie trzeba czytac w calosci.
        let mut r = Reader::new(raw);
        r.varint()?;
        match name {
            "map_chunk" => {
                let at = (r.i32()?, r.i32()?);
                self.world.load(at, raw.clone());
                self.biomes.drop(&[(at.0 as i64, at.1 as i64)]);
                return Ok(Val::Null);
            }
            "map" => {
                let list = self.maps.entry(r.varint()?).or_default();
                list.push(raw.clone());
                if list.len() > 64 {
                    list.remove(0);
                }
                return Ok(Val::Null);
            }
            "recipe_book_add" | "recipe_book_remove" => {
                // Ostatni bajt mowi, czy to nowa ksiega, czy dopisek do starej.
                if name == "recipe_book_add" && raw.last() != Some(&0) {
                    self.recipes.clear();
                }
                self.recipes.push(raw.clone());
                return Ok(Val::Null);
            }
            "advancements" => {
                if r.u8()? != 0 {
                    self.advancements.clear();
                }
                self.advancements.push(raw.clone());
                if self.advancements.len() > 200 {
                    self.advancements.remove(1);
                }
                return Ok(Val::Null);
            }
            "show_dialog" => {
                self.dialog = Some(raw.clone());
                return Ok(Val::Null);
            }
            "clear_dialog" => {
                self.dialog = None;
                return Ok(Val::Null);
            }
            "trade_list" => {
                if let Some(w) = &mut self.window {
                    w.bag.raws.add(raw, vec![TRADES]);
                }
                return Ok(Val::Null);
            }
            "window_items" | "set_slot" => {
                let id = r.varint()? as i64;
                let state_id = r.varint()? as i64;
                let Some(bag) = self.bag(id) else { return Ok(Val::Null) };
                bag.state_id = state_id;
                if name == "set_slot" {
                    let slot = r.i16()?;
                    bag.raws.add(raw, vec![slot as i64]);
                    let item = read(raw)?;
                    if let (Ok(slot), Some(bag)) = (usize::try_from(slot), self.bag(id))
                        && slot < bag.slots.len()
                    {
                        bag.put(slot, item.get("item").clone());
                    }
                    // Niektore serwery przysylaja menu po jednym polu.
                    if let Some(w) = self.window.as_mut().filter(|w| w.id == id && (0..w.size as i64).contains(&(slot as i64))) {
                        w.filled = true;
                    }
                    return Ok(Val::Null);
                }
                bag.raws = Latest::default();
                bag.raws.add(raw, vec![ALL]);
                let p = read(raw);
                // Jeden dziwny przedmiot nie moze schowac calego menu.
                let items = p.as_ref().map_or_else(|_| some_items(raw), |p| Ok(p.get("items").list().to_vec()))?;
                if let Some(w) = self.window.as_mut().filter(|w| w.id == id && id != 0) {
                    // Czesc serwerow przysyla same pola menu, bez ekwipunku gracza.
                    if items.len() >= w.bag.slots.len() {
                        w.bag.slots = items;
                    } else {
                        w.bag.slots.splice(..items.len(), items);
                    }
                    w.filled = true;
                } else if let Some(bag) = self.bag(id) {
                    bag.slots = items;
                }
                self.cursor = p?.get("carriedItem").clone();
                return Ok(Val::Null);
            }
            "login" | "respawn" | "update_view_distance" | "update_health" | "abilities" | "held_item_slot" | "game_state_change"
            | "position" | "player_rotation" | "unload_chunk" | "block_change" | "multi_block_change"
            | "acknowledge_player_digging" | "tile_entity_data" | "update_light" | "chunk_biomes" | "spawn_entity"
            | "entity_destroy" | "rel_entity_move" | "entity_move_look" | "entity_look" | "entity_head_rotation"
            | "sync_entity_position" | "entity_teleport" | "move_minecart" | "vehicle_move" | "entity_velocity" | "explosion"
            | "entity_metadata" | "entity_update_attributes" | "entity_equipment" | "entity_effect" | "remove_entity_effect"
            | "attach_entity" | "set_passengers" | "entity_status" | "player_info" | "player_remove" | "teams"
            | "scoreboard_objective" | "scoreboard_score" | "reset_score" | "scoreboard_display_objective" | "boss_bar"
            | "tracked_waypoint" | "open_window" | "close_window" | "set_player_inventory" | "set_cursor_item"
            | "craft_progress_bar" => {}
            _ => return Ok(Val::Null),
        }
        let p = read(raw)?;
        let id = p.get("entityId").int();
        match name {
            "login" => {
                self.reset();
                self.view_distance = p.get("viewDistance").int();
                self.login = p.clone();
                self.set_dimension();
            }
            "respawn" => {
                let next = p.get("worldState");
                let changed = next.get("name") != self.login.get("worldState").get("name");
                self.login.set("worldState", next.clone());
                if changed {
                    self.world = World::default();
                    self.biomes = Latest::default();
                    self.weather = Latest::default();
                    self.entities.clear();
                }
                self.set_dimension();
                let old = std::mem::take(&mut self.myself);
                let keep = p.get("copyMetadata").int();
                if keep & 1 != 0 {
                    self.myself.attributes = old.attributes;
                }
                if keep & 2 != 0 {
                    self.myself.meta = old.meta;
                }
                self.effects.clear();
                if keep & 1 == 0 {
                    self.attributes.clear();
                }
                self.riders.clear();
                self.window = None;
                self.single.remove("camera");
                self.me.vel = Vec3::default();
            }
            "update_view_distance" => self.view_distance = p.get("viewDistance").int(),
            "update_health" => {
                self.health = p.get("health").num();
                self.food = p.get("food").int();
            }
            "abilities" => self.flying = p.get("flags").int() & 2 != 0,
            "held_item_slot" => self.held = p.get("slot").int().clamp(0, 8) as usize,
            "game_state_change" => match p.get("reason").str() {
                "start_raining" | "stop_raining" => self.weather.add(raw, vec!["rain"]),
                "rain_level_change" => self.weather.add(raw, vec!["rainLevel"]),
                "thunder_level_change" => self.weather.add(raw, vec!["thunder"]),
                "change_game_mode" => {
                    let mode = ["survival", "creative", "adventure", "spectator"][(p.get("gameMode").num() as usize).min(3)];
                    if let Val::Map(m) = &mut self.login
                        && let Some((_, w)) = m.iter_mut().find(|(k, _)| *k == "worldState")
                    {
                        w.set("gamemode", mode.into());
                    }
                }
                _ => {}
            },
            "position" => {
                let f = p.get("flags");
                let pick = |key: &str, old: f64| if f.get(key).bool() { old + p.get(key).num() } else { p.get(key).num() };
                let me = &mut self.me;
                me.pos = Vec3::new(pick("x", me.pos.x), pick("y", me.pos.y), pick("z", me.pos.z));
                me.vel = Vec3::new(pick("dx", me.vel.x), pick("dy", me.vel.y), pick("dz", me.vel.z));
                me.yaw = pick("yaw", me.yaw);
                me.pitch = pick("pitch", me.pitch).clamp(-90.0, 90.0);
            }
            "player_rotation" => {
                let me = &mut self.me;
                me.yaw = p.get("yaw").num() + if p.get("relativeYaw").bool() { me.yaw } else { 0.0 };
                me.pitch = p.get("pitch").num() + if p.get("relativePitch").bool() { me.pitch } else { 0.0 };
            }
            // swiat
            "unload_chunk" => {
                let at = (p.get("chunkX").int(), p.get("chunkZ").int());
                self.world.chunks.remove(&(at.0 as i32, at.1 as i32));
                self.biomes.drop(&[at]);
            }
            "block_change" => {
                let l = p.get("location");
                self.world.set(block_pos(l), p.get("type").int() as u32);
            }
            "multi_block_change" => {
                let at = block_pos(p.get("chunkCoordinates"));
                for r in p.get("records").list() {
                    let r = r.int() as i32 as u32;
                    let inside = ((r >> 8 & 15) as i32, (r & 15) as i32, (r >> 4 & 15) as i32);
                    self.world.set(((at.0 << 4) + inside.0, (at.1 << 4) + inside.1, (at.2 << 4) + inside.2), r >> 12);
                }
            }
            "acknowledge_player_digging" => self.world.acknowledge(p.get("sequenceId").int()),
            "tile_entity_data" => {
                let at = block_pos(p.get("location"));
                if let Some(c) = self.world.chunks.get_mut(&(at.0 >> 4, at.2 >> 4)) {
                    c.tiles.insert(at, raw.clone());
                }
            }
            "update_light" => {
                let mut keys = Vec::new();
                for (mask, kind) in [("skyLightMask", 0), ("emptySkyLightMask", 0), ("blockLightMask", 1000), ("emptyBlockLightMask", 1000)] {
                    for (i, word) in p.get(mask).list().iter().enumerate() {
                        keys.extend((0..64).filter(|b| word.int() as u64 >> b & 1 != 0).map(|b| kind + i as i64 * 64 + b));
                    }
                }
                if let Some(c) = self.world.chunks.get_mut(&(p.get("chunkX").int() as i32, p.get("chunkZ").int() as i32)) {
                    c.light.add(raw, keys);
                }
            }
            "chunk_biomes" => {
                let at = |b: &Val| (b.get("position").get("x").int(), b.get("position").get("z").int());
                self.biomes.add(raw, p.get("biomes").list().iter().map(at).collect());
            }
            // istoty
            "spawn_entity" => {
                self.entities.insert(id, Entity { spawn: p.clone(), ..Default::default() });
                self.riders.remove(&id);
            }
            "entity_destroy" => {
                for id in p.get("entityIds").list() {
                    self.entities.remove(&id.int());
                    self.riders.remove(&id.int());
                }
            }
            "rel_entity_move" | "entity_move_look" => {
                if let Some(e) = self.entities.get_mut(&id) {
                    for (key, by) in [("x", "dX"), ("y", "dY"), ("z", "dZ")] {
                        let v = ((e.spawn.get(key).num() * 4096.0).round() + p.get(by).num()) / 4096.0;
                        e.spawn.set(key, v.into());
                    }
                    if name == "entity_move_look" {
                        turn(e, p.get("yaw").clone(), p.get("pitch").clone());
                    }
                }
            }
            "entity_look" => {
                if let Some(e) = self.entities.get_mut(&id) {
                    turn(e, p.get("yaw").clone(), p.get("pitch").clone());
                }
            }
            "entity_head_rotation" => {
                if let Some(e) = self.entities.get_mut(&id) {
                    e.spawn.set("headPitch", p.get("headYaw").clone());
                }
            }
            "sync_entity_position" => self.move_entity(id, vec(&p), Some((p.get("yaw").num(), p.get("pitch").num()))),
            "entity_teleport" => {
                let f = p.get("flags");
                if let Some(e) = self.entities.get(&id) {
                    let pick = |k: &str| p.get(k).num() + if f.get(k).bool() { e.spawn.get(k).num() } else { 0.0 };
                    let angle = |k: &str| p.get(k).num() + if f.get(k).bool() { e.spawn.get(k).num() * 360.0 / 256.0 } else { 0.0 };
                    let (to, look) = (Vec3::new(pick("x"), pick("y"), pick("z")), (angle("yaw"), angle("pitch")));
                    self.move_entity(id, to, Some(look));
                }
            }
            "move_minecart" => {
                if let Some(s) = p.get("steps").list().last() {
                    self.move_entity(id, vec(s.get("position")), Some((s.get("yaw").num(), s.get("pitch").num())));
                }
            }
            "vehicle_move" => {
                if let Some(v) = self.vehicle() {
                    self.move_entity(v, vec(&p), Some((p.get("yaw").num(), p.get("pitch").num())));
                }
            }
            "entity_velocity" => {
                if id == self.entity_id() {
                    self.me.vel = vec(p.get("velocity"));
                } else if let Some(e) = self.entities.get_mut(&id) {
                    e.spawn.set("velocity", p.get("velocity").clone());
                }
            }
            "explosion" => {
                let k = vec(p.get("playerKnockback"));
                let v = self.me.vel;
                self.me.vel = Vec3::new(v.x + k.x, v.y + k.y, v.z + k.z);
            }
            "entity_metadata" => {
                if let Some(e) = self.entity(id) {
                    for m in p.get("metadata").list() {
                        match m.get("type").str() {
                            "item_stack" if e.spawn.get("type").int() == GAME.entities.item => e.item = m.get("value").clone(),
                            "byte" if m.get("key").int() == 0 => e.invisible = m.get("value").int() & 0x20 != 0,
                            _ => {}
                        }
                    }
                    e.meta.add(raw, p.get("metadata").list().iter().map(|m| m.get("key").int()).collect());
                }
            }
            "entity_update_attributes" => {
                if id == self.entity_id() {
                    for a in p.get("properties").list() {
                        let mods = || a.get("modifiers").list().iter().filter(|m| m.get("uuid").str() != "minecraft:sprinting");
                        let part = |op: i64| mods().filter(move |m| m.get("operation").int() == op).map(|m| m.get("amount").num());
                        let base = a.get("value").num() + part(0).sum::<f64>();
                        let all = part(2).fold(base * (1.0 + part(1).sum::<f64>()), |v, m| v * (1.0 + m));
                        self.attributes.insert(a.get("key").str().to_owned(), all);
                    }
                }
                if let Some(e) = self.entity(id) {
                    e.attributes.add(raw, p.get("properties").list().iter().map(|a| format!("{:?}", a.get("key"))).collect());
                }
            }
            "entity_equipment" => {
                if let Some(e) = self.entity(id) {
                    e.equipment.add(raw, p.get("equipments").list().iter().map(|q| q.get("slot").int() & 0x7f).collect());
                }
            }
            "entity_effect" => {
                let effect = p.get("effectId").int();
                if let Some(e) = self.entity(id) {
                    e.effects.add(raw, vec![effect]);
                }
                if id == self.entity_id() {
                    self.effects.insert(effect, p.get("amplifier").int());
                }
            }
            "remove_entity_effect" => {
                let effect = p.get("effectId").int();
                if let Some(e) = self.entity(id) {
                    e.effects.drop(&[effect]);
                }
                if id == self.entity_id() {
                    self.effects.remove(&effect);
                }
            }
            "attach_entity" => {
                if let Some(e) = self.entities.get_mut(&id) {
                    e.leash = (p.get("vehicleId").int() > 0).then(|| raw.clone());
                }
            }
            "set_passengers" => {
                let list: Vec<i64> = p.get("passengers").list().iter().map(Val::int).collect();
                if list.is_empty() {
                    self.riders.remove(&id);
                } else {
                    self.riders.insert(id, Riders { raw: raw.clone(), list });
                }
            }
            "entity_status" => {
                if id == self.entity_id() && (24..=28).contains(&p.get("entityStatus").int()) {
                    self.op_level = Some(raw.clone());
                }
            }
            // lista graczy, druzyny, tablice
            "player_info" => self.player_info(&p),
            "player_remove" => p.get("players").list().iter().for_each(|u| drop(self.players.remove(&u.uuid()))),
            "teams" => self.team(p.clone()),
            "scoreboard_objective" => {
                let name = p.get("name").str().to_owned();
                if p.get("action").int() == 1 {
                    self.objectives.remove(&name);
                    self.scores.retain(|s| s.objective != name);
                } else {
                    let mut o = p;
                    o.set("action", 0.into());
                    self.objectives.insert(name, o);
                }
                return Ok(Val::Null);
            }
            "scoreboard_score" => {
                let score = Score { objective: p.get("scoreName").str().into(), owner: p.get("itemName").str().into(), raw: raw.clone() };
                self.scores.retain(|s| s.objective != score.objective || s.owner != score.owner);
                self.scores.push(score);
            }
            "reset_score" => {
                let (owner, objective) = (p.get("entity_name").str(), p.get("objective_name"));
                self.scores.retain(|s| s.owner != owner || !(objective.is_null() || s.objective == objective.str()));
            }
            "scoreboard_display_objective" => drop(self.displays.insert(p.get("position").int(), raw.clone())),
            "boss_bar" => {
                let uuid = p.get("entityUUID").uuid();
                match p.get("action").int() {
                    0 => {
                        self.bosses.retain(|(u, _)| *u != uuid);
                        self.bosses.push((uuid, Boss { add: raw.clone(), updates: Latest::default(), title: of(p.get("title")) }));
                    }
                    1 => self.bosses.retain(|(u, _)| *u != uuid),
                    n => self.bosses.iter_mut().filter(|(u, _)| *u == uuid).for_each(|(_, b)| {
                        if n == 3 {
                            b.title = of(p.get("title"));
                        }
                        b.updates.add(raw, vec![n]);
                    }),
                }
            }
            "tracked_waypoint" => {
                let w = p.get("waypoint");
                let key = format!("{:?}{:?}", w.get("uuid"), w.get("id"));
                match p.get("operation").str() {
                    "track" => drop(self.waypoints.insert(key, vec![raw.clone()])),
                    "untrack" => drop(self.waypoints.remove(&key)),
                    _ => {
                        if let Some(list) = self.waypoints.get_mut(&key) {
                            list.truncate(1);
                            list.push(raw.clone());
                        }
                    }
                }
            }
            // ekwipunek i skrzynki
            "open_window" => {
                let size = menu_size(p.get("inventoryType").int());
                // Pod menu widac ekwipunek, takze zanim serwer przysle go jeszcze raz.
                let own = (9..45).map(|i| self.inventory.slots.get(i).cloned().unwrap_or_default());
                let slots = std::iter::repeat_n(Val::Null, size).chain(own).collect();
                let bag = Bag { slots, ..Default::default() };
                self.window = Some(Window { id: p.get("windowId").int(), title: p.get("windowTitle").clone(), open: raw.clone(), bag, filled: false, size });
            }
            "close_window" => {
                if self.window.as_ref().is_some_and(|w| w.id == p.get("windowId").int()) {
                    self.window = None;
                }
            }
            "set_player_inventory" => {
                let i = p.get("slotId").int();
                let slot = match i {
                    0..9 => 36 + i,
                    9..36 => i,
                    36..40 => 44 - i,
                    _ => 45,
                };
                self.inventory.raws.add(raw, vec![slot]);
                self.inventory.put(slot as usize, p.get("contents").clone());
            }
            "set_cursor_item" => {
                self.inventory.raws.add(raw, vec![CURSOR]);
                self.cursor = p.get("contents").clone();
            }
            "craft_progress_bar" => {
                if let Some(w) = self.window.as_mut().filter(|w| w.id == p.get("windowId").int()) {
                    w.bag.raws.add(raw, vec![PROPERTY + p.get("property").int()]);
                }
            }
            _ => {}
        }
        Ok(p)
    }

    fn bag(&mut self, id: i64) -> Option<&mut Bag> {
        if id == 0 { Some(&mut self.inventory) } else { self.window.as_mut().filter(|w| w.id == id).map(|w| &mut w.bag) }
    }

    pub fn move_entity(&mut self, id: i64, to: Vec3, look: Option<(f64, f64)>) {
        let Some(e) = self.entities.get_mut(&id) else { return };
        for (k, v) in [("x", to.x), ("y", to.y), ("z", to.z)] {
            e.spawn.set(k, v.into());
        }
        if let Some((yaw, pitch)) = look {
            turn(e, to_byte(yaw), to_byte(pitch));
        }
    }

    fn player_info(&mut self, p: &Val) {
        const FIELDS: [(&str, &str); 7] = [
            ("initialize_chat", "chatSession"),
            ("update_game_mode", "gamemode"),
            ("update_listed", "listed"),
            ("update_latency", "latency"),
            ("update_display_name", "displayName"),
            ("update_list_order", "listPriority"),
            ("update_hat", "showHat"),
        ];
        let action = p.get("action");
        for row in p.get("data").list() {
            let uuid = row.get("uuid").uuid();
            if action.get("add_player").bool() {
                self.players.entry(uuid).or_insert_with(|| map! { "uuid" => uuid, "player" => row.get("player").clone() });
            }
            let Some(known) = self.players.get_mut(&uuid) else { continue };
            for (flag, key) in FIELDS {
                if action.get(flag).bool() {
                    known.set(key, row.get(key).clone());
                }
            }
        }
    }

    fn team(&mut self, p: Val) {
        let team = p.get("team").str().to_owned();
        let mode = p.get("mode").str().to_owned();
        let players: Vec<String> = p.get("players").list().iter().map(|v| v.str().to_owned()).collect();
        match mode.as_str() {
            "add" => drop(self.teams.insert(team, Team { look: p, players })),
            "remove" => drop(self.teams.remove(&team)),
            _ => {
                let Some(t) = self.teams.get_mut(&team) else { return };
                match mode.as_str() {
                    "change" => t.look = p,
                    "join" => {
                        t.players.retain(|n| !players.contains(n));
                        t.players.extend(players);
                    }
                    _ => t.players.retain(|n| !players.contains(n)),
                }
            }
        }
    }

    /// Przedmiot w ekwipunku gracza: 0-8 pasek, 9-35 plecak. Dziala takze przy otwartej skrzynce.
    pub fn item(&self, index: usize) -> Option<&Val> {
        match &self.window {
            Some(w) if w.filled && w.bag.slots.len() >= 36 => {
                w.bag.get(w.bag.slots.len() - 36 + if index < 9 { index + 27 } else { index - 9 })
            }
            _ => self.inventory.get(if index < 9 { 36 + index } else { index }),
        }
    }

    // ---- odtworzenie dla prawdziwej gry ----

    pub fn replay(&self, teleport: i64) -> Vec<Raw> {
        let mut out: Vec<Raw> = Vec::new();
        let send = |out: &mut Vec<Raw>, name: &str, params: Val| out.push(Arc::new(encode(Phase::Play, Dir::Client, name, &params)));
        let last = |out: &mut Vec<Raw>, names: &[&str]| out.extend(names.iter().filter_map(|n| self.single.get(n).cloned()));

        let mut login = self.login.clone();
        login.set("viewDistance", self.view_distance.into());
        send(&mut out, "login", login);
        last(&mut out, &["difficulty", "abilities"]);
        send(&mut out, "held_item_slot", map! { "slot" => self.held });
        last(&mut out, &["tags", "declare_recipes"]);
        out.extend(self.op_level.clone());
        last(&mut out, &["declare_commands", "recipe_book_settings"]);
        out.extend(self.recipes.iter().cloned());
        let me = &self.me;
        send(&mut out, "position", map! {
            "teleportId" => teleport, "x" => me.pos.x, "y" => me.pos.y, "z" => me.pos.z,
            "dx" => 0.0, "dy" => 0.0, "dz" => 0.0, "yaw" => me.yaw, "pitch" => me.pitch
        });
        last(&mut out, &["server_data", "custom_report_details", "server_links", "playerlist_header"]);
        if !self.players.is_empty() {
            let action = map! {
                "add_player" => true, "initialize_chat" => true, "update_game_mode" => true, "update_listed" => true,
                "update_latency" => true, "update_display_name" => true, "update_hat" => true, "update_list_order" => true
            };
            send(&mut out, "player_info", map! { "action" => action, "data" => self.players.values().cloned().collect::<Vec<_>>() });
        }
        last(&mut out, &[
            "initialize_world_border", "world_border_center", "world_border_size", "world_border_lerp_size",
            "world_border_warning_delay", "world_border_warning_reach", "update_time", "spawn_position",
        ]);
        out.extend(self.weather.raws().cloned());
        last(&mut out, &["set_ticking_state"]);
        send(&mut out, "game_state_change", map! { "reason" => "level_chunks_load_start", "gameMode" => 0.0 });
        last(&mut out, &["update_view_position", "simulation_distance"]);

        let mut chunks: Vec<_> = self.world.chunks.iter().collect();
        if !chunks.is_empty() {
            // Najpierw te najblizej gracza.
            let (cx, cz) = (me.pos.x as i32 >> 4, me.pos.z as i32 >> 4);
            chunks.sort_by_key(|((x, z), _)| (x - cx).pow(2) + (z - cz).pow(2));
            send(&mut out, "chunk_batch_start", Val::Null);
            out.extend(chunks.iter().map(|(_, c)| c.raw.clone()));
            send(&mut out, "chunk_batch_finished", map! { "batchSize" => chunks.len() });
            for (_, c) in &chunks {
                for ((x, y, z), state) in &c.blocks {
                    send(&mut out, "block_change", map! { "location" => map! { "x" => *x, "y" => *y, "z" => *z }, "type" => *state as i64 });
                }
                out.extend(c.tiles.values().cloned());
                out.extend(c.light.raws().cloned());
            }
            out.extend(self.biomes.raws().cloned());
        }
        for e in std::iter::once(&self.myself).chain(self.entities.values()) {
            if !e.spawn.is_null() {
                send(&mut out, "spawn_entity", e.spawn.clone());
            }
            out.extend(e.meta.raws().chain(e.attributes.raws()).chain(e.equipment.raws()).chain(e.effects.raws()).cloned());
        }
        out.extend(self.riders.values().map(|r| r.raw.clone()));
        out.extend(self.entities.values().filter_map(|e| e.leash.clone()));
        for t in self.teams.values() {
            let mut p = t.look.clone();
            p.set("mode", "add".into());
            p.set("players", t.players.iter().map(|n| Val::from(n.as_str())).collect::<Vec<_>>().into());
            send(&mut out, "teams", p);
        }
        for o in self.objectives.values() {
            send(&mut out, "scoreboard_objective", o.clone());
        }
        out.extend(self.scores.iter().map(|s| s.raw.clone()));
        out.extend(self.displays.values().cloned());
        for (_, b) in &self.bosses {
            out.push(b.add.clone());
            out.extend(b.updates.raws().cloned());
        }
        out.extend(self.waypoints.values().flatten().cloned());
        out.extend(self.maps.values().flatten().cloned());
        out.extend(self.inventory.raws.raws().cloned());
        last(&mut out, &["experience", "update_health"]);
        out.extend(self.advancements.iter().cloned());
        last(&mut out, &["camera"]);
        if let Some(w) = &self.window {
            out.push(w.open.clone());
            out.extend(w.bag.raws.raws().cloned());
        }
        out.extend(self.dialog.clone());
        out
    }
}

fn block_pos(v: &Val) -> crate::world::Pos {
    (v.get("x").int() as i32, v.get("y").int() as i32, v.get("z").int() as i32)
}

fn turn(e: &mut Entity, yaw: Val, pitch: Val) {
    e.spawn.set("yaw", yaw);
    e.spawn.set("pitch", pitch);
}
