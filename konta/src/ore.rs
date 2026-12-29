//! Rudy, ktore mozna zaznaczyc, i smieci. Lista jak w modzie AutoMiner 2.7.4.
use serde::{Deserialize, Serialize};

use crate::data::GAME;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Ore {
    Diamond,
    AncientDebris,
    Emerald,
    Gold,
    Iron,
    Redstone,
    Lapis,
    Coal,
    Copper,
    Quartz,
    Amethyst,
    Obsidian,
}

use Ore::*;

pub const ORES: [Ore; 12] = [Diamond, AncientDebris, Emerald, Gold, Iron, Redstone, Lapis, Coal, Copper, Quartz, Amethyst, Obsidian];
/// Rodzaje w statystykach: rudy i jedno miejsce na wlasne bloki.
pub const KINDS: usize = ORES.len() + 1;

/// Od najwazniejszej: wysokosc wybiera pierwsza zaznaczona.
const OVERWORLD: [Ore; 12] = [Diamond, Gold, Emerald, Iron, Lapis, Redstone, Copper, Coal, Amethyst, Obsidian, AncientDebris, Quartz];
const NETHER: [Ore; 12] = [AncientDebris, Gold, Quartz, Diamond, Emerald, Iron, Lapis, Redstone, Copper, Coal, Amethyst, Obsidian];

pub fn kind_name(kind: usize) -> &'static str {
    ORES.get(kind).map_or("Własne bloki", |o| o.name())
}

impl Ore {
    pub fn name(self) -> &'static str {
        match self {
            Diamond => "Diamenty",
            AncientDebris => "Netheryt",
            Emerald => "Szmaragdy",
            Gold => "Złoto",
            Iron => "Żelazo",
            Redstone => "Redstone",
            Lapis => "Lapis",
            Coal => "Węgiel",
            Copper => "Miedź",
            Quartz => "Kwarc",
            Amethyst => "Ametyst",
            Obsidian => "Obsydian",
        }
    }

    pub fn y(self, nether: bool) -> i32 {
        match self {
            Diamond | Redstone | Obsidian => -54,
            AncientDebris => 15,
            Emerald | Coal | Copper => 48,
            Gold if nether => 15,
            Gold => -16,
            Iron => 16,
            Lapis | Amethyst => 0,
            Quartz => 64,
        }
    }

    pub fn of_block(name: &str) -> Option<Ore> {
        Some(match name.strip_prefix("deepslate_").unwrap_or(name) {
            "diamond_ore" => Diamond,
            "ancient_debris" => AncientDebris,
            "emerald_ore" => Emerald,
            "gold_ore" | "nether_gold_ore" => Gold,
            "iron_ore" => Iron,
            "redstone_ore" => Redstone,
            "lapis_ore" => Lapis,
            "coal_ore" => Coal,
            "copper_ore" => Copper,
            "nether_quartz_ore" => Quartz,
            "amethyst_cluster" | "amethyst_block" => Amethyst,
            "obsidian" | "crying_obsidian" => Obsidian,
            _ => return None,
        })
    }

    pub fn of_item(name: &str) -> Option<Ore> {
        Ore::of_block(name).or_else(|| {
            Some(match name {
                "diamond" | "diamond_block" => Diamond,
                "netherite_scrap" | "netherite_ingot" => AncientDebris,
                "emerald" | "emerald_block" => Emerald,
                "raw_gold" | "raw_gold_block" | "gold_block" | "gold_nugget" | "gold_ingot" => Gold,
                "raw_iron" | "raw_iron_block" | "iron_block" | "iron_nugget" | "iron_ingot" => Iron,
                "redstone" | "redstone_block" => Redstone,
                "lapis_lazuli" | "lapis_block" => Lapis,
                "coal" | "coal_block" => Coal,
                "raw_copper" | "raw_copper_block" | "copper_block" | "copper_ingot" => Copper,
                "quartz" | "quartz_block" => Quartz,
                "amethyst_shard" | "budding_amethyst" | "small_amethyst_bud" | "medium_amethyst_bud" | "large_amethyst_bud" => Amethyst,
                _ => return None,
            })
        })
    }
}

/// Na jakiej wysokosci najlepiej szukac zaznaczonych rud.
pub fn best_y(ores: &[Ore], nether: bool) -> Option<i32> {
    let order = if nether { NETHER } else { OVERWORLD };
    order.into_iter().find(|o| ores.contains(o)).map(|o| o.y(nether))
}

const JUNK: [&str; 48] = [
    "cobblestone", "cobbled_deepslate", "stone", "deepslate", "tuff", "granite", "diorite", "andesite", "dirt", "grass_block", "coarse_dirt", "podzol",
    "mycelium", "gravel", "sand", "red_sand", "sandstone", "red_sandstone", "netherrack", "basalt", "smooth_basalt", "blackstone", "calcite",
    "dripstone_block", "flint", "clay_ball", "clay", "soul_sand", "soul_soil", "mossy_cobblestone", "moss_block", "moss_carpet", "glow_lichen",
    "hanging_roots", "big_dripleaf", "small_dripleaf", "vine", "sculk", "sculk_vein", "pointed_dripstone", "rooted_dirt", "mud", "wheat_seeds",
    "rotten_flesh", "bone", "string", "spider_eye", "snowball",
];

pub fn is_junk(name: &str) -> bool {
    JUNK.contains(&name)
}

/// Nazwa bloku tak, jak zna ja gra, np. „Minecraft:Diamond_Ore” to diamond_ore. None, gdy nie ma takiego bloku.
pub fn block_id(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase().replace(' ', "_");
    let t = t.strip_prefix("minecraft:").unwrap_or(&t);
    (GAME.blocks.names.iter().any(|n| n == t) && !["air", "cave_air", "void_air", "water", "lava", "bedrock"].contains(&t)).then(|| t.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rudy_i_wysokosci() {
        assert_eq!(best_y(&[Coal, Gold], false), Some(-16));
        assert_eq!(best_y(&[Coal, Gold], true), Some(15));
        assert_eq!(best_y(&[], false), None);
        assert_eq!(Ore::of_block("deepslate_diamond_ore"), Some(Diamond));
        assert_eq!(Ore::of_item("raw_gold"), Some(Gold));
        assert_eq!(Ore::of_item("cobbled_deepslate"), None);
        assert_eq!(block_id(" minecraft:Ancient Debris"), Some("ancient_debris".into()));
        assert_eq!(block_id("nie_ma"), None);
        // Kazda nazwa musi istniec w danych gry, inaczej literowka po cichu wylaczylaby rude.
        for name in JUNK {
            assert!(GAME.items.values().any(|i| i.name == name), "{name}");
        }
        for o in ORES {
            assert!(GAME.blocks.names.iter().any(|n| Ore::of_block(n) == Some(o)) && GAME.items.values().any(|i| Ore::of_item(&i.name) == Some(o)));
        }
    }
}
