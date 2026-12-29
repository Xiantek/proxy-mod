use crate::data::{GAME, Item};
use crate::proto::Val;
use crate::text::{clean, normalize, of};

pub fn component<'a>(item: &'a Val, kind: &str) -> Option<&'a Val> {
    item.get("components").list().iter().find(|c| c.get("type").str() == kind).map(|c| c.get("data"))
}

fn info(item: &Val) -> Option<&'static Item> {
    GAME.items.get(&item.get("itemId").int())
}

pub fn count(item: &Val) -> i64 {
    item.get("itemCount").int()
}

pub fn name(item: &Val) -> &'static str {
    info(item).map_or("", |i| &i.name)
}

/// Nazwa tak, jak widzi ja gracz, bez kolorow.
pub fn title(item: &Val) -> String {
    let custom = component(item, "custom_name").or_else(|| component(item, "item_name")).map(of);
    clean(&custom.unwrap_or_else(|| info(item).map_or("", |i| &i.label).to_owned()))
}

pub fn label(item: &Val) -> String {
    normalize(&title(item))
}

/// Opis pod nazwa przedmiotu.
pub fn lore(item: &Val) -> String {
    let lines = component(item, "lore").map_or(&[][..], Val::list);
    normalize(&lines.iter().map(of).collect::<Vec<_>>().join(" "))
}

/// Ile glodu zaspokaja. 0, gdy tego sie nie je.
pub fn nutrition(item: &Val) -> i64 {
    match component(item, "food") {
        Some(f) => f.get("nutrition").int().max(1),
        None => info(item).map_or(0, |i| i.food),
    }
}

/// Ile sztuk miesci jeden stos.
pub fn stack(item: &Val) -> i64 {
    component(item, "max_stack_size").map(Val::int).or_else(|| info(item).map(|i| i.stack)).unwrap_or(64)
}

pub struct Tool {
    /// 1 kilof, 2 lopata, 3 siekiera, 4 motyka
    pub kind: u8,
    /// 1 drewno i zloto, 2 kamien i miedz, 3 zelazo, 4 diament i netheryt
    pub tier: u8,
    pub speed: f64,
}

pub fn tool(name: &str) -> Option<Tool> {
    let (material, kind) = name.rsplit_once('_')?;
    let kind = ["pickaxe", "shovel", "axe", "hoe"].iter().position(|k| *k == kind)? as u8 + 1;
    let (tier, speed) = match material {
        "wooden" => (1, 2.0),
        "golden" => (1, 12.0),
        "stone" => (2, 4.0),
        "copper" => (2, 5.0),
        "iron" => (3, 6.0),
        "diamond" => (4, 8.0),
        "netherite" => (4, 9.0),
        _ => return None,
    };
    Some(Tool { kind, tier, speed })
}

pub fn is_pickaxe(item: &Val) -> bool {
    name(item).ends_with("_pickaxe")
}

pub struct Wear {
    pub max: i64,
    pub used: i64,
    pub left: i64,
}

pub fn wear(item: &Val) -> Option<Wear> {
    let max = component(item, "max_damage").map(Val::int).or_else(|| info(item).map(|i| i.durability)).filter(|m| *m > 0)?;
    let used = component(item, "damage").map_or(0, Val::int);
    component(item, "unbreakable").is_none().then_some(Wear { max, used, left: max - used })
}
