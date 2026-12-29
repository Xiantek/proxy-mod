//! Dane gry 1.21.11 wbudowane w program (robi je tools/dane.js).
use std::collections::HashMap;
use std::io::Read;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub struct Blocks {
    pub names: Vec<String>,
    pub defaults: Vec<u32>,
    pub block: Vec<u16>,
    pub shape: Vec<u16>,
    pub water: Vec<i8>,
    pub solid: Vec<u8>,
    pub shapes: Vec<Vec<[f64; 6]>>,
    pub down: Vec<u32>,
    /// Twardosc, rodzaj narzedzia i najslabszy material kazdego bloku. Opis w tools/dane.js.
    pub dig: Vec<(f64, u8, u8)>,
}

/// Numery rodzajow istot.
#[derive(Deserialize)]
pub struct Entities {
    pub item: i64,
    pub player: i64,
    pub falling_block: i64,
}

#[derive(Deserialize)]
struct RawGame {
    version: String,
    protocol: i64,
    types: Value,
    states: Value,
    blocks: Blocks,
    items: Vec<(i64, String, String, i64, i64)>,
    foods: Vec<(i64, i64)>,
    entities: Entities,
    language: HashMap<String, String>,
}

pub struct Item {
    pub name: String,
    pub label: String,
    pub durability: i64,
    pub stack: i64,
    /// Ile glodu zaspokaja. 0: tego sie nie je.
    pub food: i64,
}

pub struct Game {
    pub version: String,
    pub protocol: i64,
    pub types: Value,
    pub states: Value,
    pub blocks: Blocks,
    pub items: HashMap<i64, Item>,
    pub entities: Entities,
    pub language: HashMap<String, String>,
}

pub static GAME: LazyLock<Game> = LazyLock::new(|| {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("../data/gra.json.gz")[..])
        .read_to_string(&mut text)
        .expect("dane gry");
    let raw: RawGame = serde_json::from_str(&text).expect("dane gry");
    let foods: HashMap<i64, i64> = raw.foods.into_iter().collect();
    let items = raw
        .items
        .into_iter()
        .map(|(id, name, label, durability, stack)| (id, Item { name, label, durability, stack, food: foods.get(&id).copied().unwrap_or(0) }))
        .collect();
    Game {
        version: raw.version,
        protocol: raw.protocol,
        types: raw.types,
        states: raw.states,
        blocks: raw.blocks,
        items,
        entities: raw.entities,
        language: raw.language,
    }
});

impl Blocks {
    pub fn name(&self, state: u32) -> &str {
        self.block.get(state as usize).map_or("", |&b| &self.names[b as usize])
    }

    pub fn shapes(&self, state: u32) -> &[[f64; 6]] {
        self.shape.get(state as usize).map_or(&[], |&s| &self.shapes[s as usize])
    }

    pub fn dig(&self, state: u32) -> (f64, u8, u8) {
        self.block.get(state as usize).map_or((-1.0, 0, 0), |&b| self.dig[b as usize])
    }

    /// Domyslny stan bloku o tej nazwie (np. bloku, ktory postawi przedmiot).
    pub fn default_state(&self, name: &str) -> Option<u32> {
        self.names.iter().position(|n| n == name).map(|i| self.defaults[i])
    }
}
