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
}

#[derive(Deserialize)]
struct RawGame {
    version: String,
    protocol: i64,
    types: Value,
    states: Value,
    blocks: Blocks,
    items: Vec<(i64, String, String, i64)>,
    foods: Vec<i64>,
    language: HashMap<String, String>,
}

pub struct Item {
    pub name: String,
    pub label: String,
    pub durability: i64,
    pub food: bool,
}

pub struct Game {
    pub version: String,
    pub protocol: i64,
    pub types: Value,
    pub states: Value,
    pub blocks: Blocks,
    pub items: HashMap<i64, Item>,
    pub language: HashMap<String, String>,
}

pub static GAME: LazyLock<Game> = LazyLock::new(|| {
    let mut text = String::new();
    flate2::read::GzDecoder::new(&include_bytes!("../data/gra.json.gz")[..])
        .read_to_string(&mut text)
        .expect("dane gry");
    let raw: RawGame = serde_json::from_str(&text).expect("dane gry");
    let items = raw
        .items
        .into_iter()
        .map(|(id, name, label, durability)| (id, Item { name, label, durability, food: raw.foods.contains(&id) }))
        .collect();
    Game {
        version: raw.version,
        protocol: raw.protocol,
        types: raw.types,
        states: raw.states,
        blocks: raw.blocks,
        items,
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

    /// Domyslny stan bloku o tej nazwie (np. bloku, ktory postawi przedmiot).
    pub fn default_state(&self, name: &str) -> Option<u32> {
        self.names.iter().position(|n| n == name).map(|i| self.defaults[i])
    }
}
