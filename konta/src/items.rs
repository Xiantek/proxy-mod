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

pub fn is_leaves(item: &Val) -> bool {
    name(item).contains("leaves")
}

pub fn is_apple(item: &Val) -> bool {
    name(item) == "apple"
}

pub fn is_shears(item: &Val) -> bool {
    name(item) == "shears"
}

pub fn is_iron(item: &Val) -> bool {
    name(item) == "iron_ingot"
}

pub fn is_food(item: &Val) -> bool {
    info(item).is_some_and(|i| i.food) || component(item, "food").is_some()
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
