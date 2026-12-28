//! Kodowanie pakietow Minecrafta. Uklad kazdego pakietu jest w danych (opis z minecraft-data),
//! a tu jest tylko czytnik tego opisu. Pakiety zostaja w surowych bajtach tak dlugo, jak sie da:
//! blad w opisie jednego przedmiotu nie moze zerwac gry.
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

use serde_json::Value;

use crate::data::GAME;

pub type Raw = Arc<Vec<u8>>;
pub type Res<T> = Result<T, String>;

// ---- wartosci ----

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Val {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Uuid(u128),
    Str(String),
    /// Zwykle bajty albo NBT, ktorego nie trzeba rozumiec.
    Bin(Vec<u8>),
    List(Vec<Val>),
    Map(Vec<(&'static str, Val)>),
}

static NULL: Val = Val::Null;

impl Val {
    pub fn get(&self, key: &str) -> &Val {
        match self {
            Val::Map(m) => m.iter().find(|(k, _)| *k == key).map_or(&NULL, |(_, v)| v),
            _ => &NULL,
        }
    }

    pub fn set(&mut self, key: &'static str, value: Val) {
        if let Val::Map(m) = self {
            match m.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => m.push((key, value)),
            }
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Val::Null)
    }

    pub fn int(&self) -> i64 {
        match self {
            Val::Int(i) => *i,
            Val::Num(n) => *n as i64,
            Val::Bool(b) => *b as i64,
            _ => 0,
        }
    }

    pub fn num(&self) -> f64 {
        match self {
            Val::Num(n) => *n,
            Val::Int(i) => *i as f64,
            _ => 0.0,
        }
    }

    pub fn bool(&self) -> bool {
        matches!(self, Val::Bool(true)) || matches!(self, Val::Int(i) if *i != 0)
    }

    pub fn str(&self) -> &str {
        match self {
            Val::Str(s) => s,
            _ => "",
        }
    }

    pub fn uuid(&self) -> u128 {
        match self {
            Val::Uuid(u) => *u,
            _ => 0,
        }
    }

    pub fn bin(&self) -> &[u8] {
        match self {
            Val::Bin(b) => b,
            _ => &[],
        }
    }

    pub fn list(&self) -> &[Val] {
        match self {
            Val::List(l) => l,
            _ => &[],
        }
    }
}

impl From<bool> for Val {
    fn from(v: bool) -> Self {
        Val::Bool(v)
    }
}
impl From<i64> for Val {
    fn from(v: i64) -> Self {
        Val::Int(v)
    }
}
impl From<i32> for Val {
    fn from(v: i32) -> Self {
        Val::Int(v as i64)
    }
}
impl From<usize> for Val {
    fn from(v: usize) -> Self {
        Val::Int(v as i64)
    }
}
impl From<f64> for Val {
    fn from(v: f64) -> Self {
        Val::Num(v)
    }
}
impl From<u128> for Val {
    fn from(v: u128) -> Self {
        Val::Uuid(v)
    }
}
impl From<&str> for Val {
    fn from(v: &str) -> Self {
        Val::Str(v.to_owned())
    }
}
impl From<String> for Val {
    fn from(v: String) -> Self {
        Val::Str(v)
    }
}
impl From<Vec<u8>> for Val {
    fn from(v: Vec<u8>) -> Self {
        Val::Bin(v)
    }
}
impl From<Vec<Val>> for Val {
    fn from(v: Vec<Val>) -> Self {
        Val::List(v)
    }
}

/// `map! { "x" => 1, "y" => 2.0 }`
#[macro_export]
macro_rules! map {
    ($($k:expr => $v:expr),* $(,)?) => { $crate::proto::Val::Map(vec![$(($k, $crate::proto::Val::from($v))),*]) };
}

// ---- opis typow ----

#[derive(Clone, Copy, Debug)]
enum Prim {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
}

#[derive(Debug)]
enum Count {
    Type(Box<Type>),
    Field(Vec<&'static str>),
    Fixed(usize),
}

#[derive(Debug)]
enum Type {
    Void,
    VarInt,
    VarLong,
    Prim(Prim),
    F32,
    F64,
    Bool,
    Uuid,
    Rest,
    Nbt,
    LpVec3,
    Str(Box<Type>),
    Buffer(Count),
    Container(Vec<(Option<&'static str>, Type)>),
    Switch { on: Vec<&'static str>, fields: HashMap<String, Type>, default: Option<Box<Type>> },
    Array(Count, Box<Type>),
    Mapper(Box<Type>, Vec<(i64, &'static str)>),
    Bits(Vec<(&'static str, u32, bool)>),
    Flags(Box<Type>, Vec<&'static str>),
    Option(Box<Type>),
    Until(u8, Box<Type>),
    TopBit(Box<Type>),
    Holder { base: &'static str, name: &'static str, of: Box<Type> },
    HolderSet { base: (&'static str, Box<Type>), other: (&'static str, Box<Type>) },
    Ref(usize),
}

struct Codec {
    types: Vec<Type>,
    names: Vec<Option<&'static str>>,
    packets: Vec<Option<usize>>,
    ids: HashMap<&'static str, usize>,
    slot: Option<usize>,
}

struct Builder<'a> {
    global: &'a serde_json::Map<String, Value>,
    local: &'a serde_json::Map<String, Value>,
    known: HashMap<String, usize>,
    types: Vec<Type>,
}

fn leak(s: &str) -> &'static str {
    Box::leak(s.to_owned().into_boxed_str())
}

fn path(s: &str) -> Vec<&'static str> {
    s.split('/').map(leak).collect()
}

impl Builder<'_> {
    fn named(&mut self, name: &str) -> Type {
        use Prim::*;
        match name {
            "void" => return Type::Void,
            "varint" => return Type::VarInt,
            "varlong" => return Type::VarLong,
            "i8" => return Type::Prim(I8),
            "u8" => return Type::Prim(U8),
            "i16" => return Type::Prim(I16),
            "u16" => return Type::Prim(U16),
            "i32" => return Type::Prim(I32),
            "u32" => return Type::Prim(U32),
            "i64" | "u64" => return Type::Prim(I64),
            "f32" => return Type::F32,
            "f64" => return Type::F64,
            "bool" => return Type::Bool,
            "UUID" => return Type::Uuid,
            "restBuffer" => return Type::Rest,
            "anonymousNbt" | "anonOptionalNbt" => return Type::Nbt,
            "lpVec3" => return Type::LpVec3,
            _ => {}
        }
        if let Some(&i) = self.known.get(name) {
            return Type::Ref(i);
        }
        let def = self.local.get(name).or_else(|| self.global.get(name)).unwrap_or_else(|| panic!("typ {name}")).clone();
        let i = self.types.len();
        self.types.push(Type::Void);
        self.known.insert(name.to_owned(), i);
        self.types[i] = self.build(&def);
        Type::Ref(i)
    }

    fn count(&mut self, a: &Value) -> Count {
        match (&a["countType"], &a["count"]) {
            (Value::Null, Value::String(s)) => Count::Field(path(s)),
            (Value::Null, n) => Count::Fixed(n.as_u64().expect("count") as usize),
            (t, _) => Count::Type(Box::new(self.build(t))),
        }
    }

    fn build(&mut self, def: &Value) -> Type {
        if let Value::String(name) = def {
            return self.named(name);
        }
        let kind = def[0].as_str().expect("typ");
        let a = &def[1];
        let text = |v: &Value| leak(v.as_str().unwrap_or_default());
        match kind {
            "pstring" => Type::Str(Box::new(self.build(&a["countType"]))),
            "buffer" => Type::Buffer(self.count(a)),
            "container" => {
                let fields = a.as_array().expect("pola");
                Type::Container(fields.iter().map(|f| (f["name"].as_str().map(leak), self.build(&f["type"]))).collect())
            }
            "switch" => Type::Switch {
                on: path(a["compareTo"].as_str().expect("compareTo")),
                fields: a["fields"].as_object().expect("fields").iter().map(|(k, t)| (k.clone(), self.build(t))).collect(),
                default: (!a["default"].is_null()).then(|| Box::new(self.build(&a["default"]))),
            },
            // Tablice bajtow (swiatlo) trzymamy jako bajty, a nie jako tysiace osobnych liczb.
            "array" if a["type"] == "u8" => Type::Buffer(self.count(a)),
            "array" => Type::Array(self.count(a), Box::new(self.build(&a["type"]))),
            "mapper" => Type::Mapper(
                Box::new(self.build(&a["type"])),
                a["mappings"].as_object().expect("mappings").iter().map(|(k, v)| (number(k), text(v))).collect(),
            ),
            "bitfield" => Type::Bits(
                a.as_array()
                    .expect("bity")
                    .iter()
                    .map(|b| (text(&b["name"]), b["size"].as_u64().unwrap() as u32, b["signed"].as_bool().unwrap()))
                    .collect(),
            ),
            "bitflags" => {
                Type::Flags(Box::new(self.build(&a["type"])), a["flags"].as_array().expect("flagi").iter().map(text).collect())
            }
            "option" => Type::Option(Box::new(self.build(a))),
            "entityMetadataLoop" => Type::Until(a["endVal"].as_u64().unwrap() as u8, Box::new(self.build(&a["type"]))),
            "topBitSetTerminatedArray" => Type::TopBit(Box::new(self.build(&a["type"]))),
            "registryEntryHolder" => Type::Holder {
                base: text(&a["baseName"]),
                name: text(&a["otherwise"]["name"]),
                of: Box::new(self.build(&a["otherwise"]["type"])),
            },
            "registryEntryHolderSet" => Type::HolderSet {
                base: (text(&a["base"]["name"]), Box::new(self.build(&a["base"]["type"]))),
                other: (text(&a["otherwise"]["name"]), Box::new(self.build(&a["otherwise"]["type"]))),
            },
            other => panic!("nieznany rodzaj typu {other}"),
        }
    }
}

fn number(s: &str) -> i64 {
    match s.strip_prefix("0x") {
        Some(hex) => i64::from_str_radix(hex, 16).unwrap(),
        None => s.parse().unwrap(),
    }
}

// ---- czytanie ----

pub struct Reader<'a> {
    pub buf: &'a [u8],
    pub at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Reader { buf, at: 0 }
    }

    pub fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let end = self.at.checked_add(n).filter(|&e| e <= self.buf.len()).ok_or("pakiet jest za krótki")?;
        let out = &self.buf[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn bytes<const N: usize>(&mut self) -> Res<[u8; N]> {
        Ok(self.take(N)?.try_into().unwrap())
    }

    pub fn u8(&mut self) -> Res<u8> {
        Ok(self.bytes::<1>()?[0])
    }

    pub fn i16(&mut self) -> Res<i16> {
        Ok(i16::from_be_bytes(self.bytes()?))
    }

    pub fn i32(&mut self) -> Res<i32> {
        Ok(i32::from_be_bytes(self.bytes()?))
    }

    pub fn i64(&mut self) -> Res<i64> {
        Ok(i64::from_be_bytes(self.bytes()?))
    }

    pub fn varint(&mut self) -> Res<i32> {
        Ok(self.varlong(35)? as i32)
    }

    fn varlong(&mut self, max: u32) -> Res<i64> {
        let mut value = 0u64;
        let mut shift = 0;
        loop {
            let b = self.u8()?;
            value |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(value as i64);
            }
            shift += 7;
            if shift >= max {
                return Err("zbyt długa liczba w pakiecie".into());
            }
        }
    }

    /// Dlugosc listy. Kazdy element ma zwykle co najmniej bajt, wiec wieksza liczba to blad.
    fn len(&mut self) -> Res<usize> {
        let n = self.varint()?;
        if n < 0 || n as usize > self.buf.len().saturating_sub(self.at) + 65536 { Err("zła długość listy".into()) } else { Ok(n as usize) }
    }
}

type Scope = Vec<(&'static str, Val)>;

fn find<'v>(scopes: &'v [Scope], path: &[&'static str]) -> &'v Val {
    let up = path.iter().take_while(|p| **p == "..").count();
    let Some(level) = scopes.len().checked_sub(1 + up) else { return &NULL };
    let mut rest = path[up..].iter();
    let Some(first) = rest.next() else { return &NULL };
    let mut v = scopes[level].iter().find(|(k, _)| k == first).map_or(&NULL, |(_, v)| v);
    for key in rest {
        v = v.get(key);
    }
    v
}

fn with_key<T>(v: &Val, f: impl FnOnce(&str) -> T) -> T {
    match v {
        Val::Str(s) => f(s),
        Val::Bool(true) => f("true"),
        Val::Bool(false) => f("false"),
        Val::Int(i) => f(&i.to_string()),
        _ => f("undefined"),
    }
}

impl Codec {
    fn read(&self, t: &Type, r: &mut Reader, scopes: &mut Vec<Scope>) -> Res<Val> {
        Ok(match t {
            Type::Void => Val::Null,
            Type::VarInt => Val::Int(r.varint()? as i64),
            Type::VarLong => Val::Int(r.varlong(70)?),
            Type::Prim(p) => Val::Int(match p {
                Prim::I8 => r.u8()? as i8 as i64,
                Prim::U8 => r.u8()? as i64,
                Prim::I16 => r.i16()? as i64,
                Prim::U16 => r.i16()? as u16 as i64,
                Prim::I32 => r.i32()? as i64,
                Prim::U32 => r.i32()? as u32 as i64,
                Prim::I64 => r.i64()?,
            }),
            Type::F32 => Val::Num(f32::from_be_bytes(r.bytes()?) as f64),
            Type::F64 => Val::Num(f64::from_be_bytes(r.bytes()?)),
            Type::Bool => Val::Bool(r.u8()? != 0),
            Type::Uuid => Val::Uuid(u128::from_be_bytes(r.bytes()?)),
            Type::Rest => Val::Bin(r.take(r.buf.len() - r.at)?.to_vec()),
            Type::Nbt => {
                let from = r.at;
                crate::nbt::skip(r)?;
                Val::Bin(r.buf[from..r.at].to_vec())
            }
            Type::LpVec3 => read_lp(r)?,
            Type::Str(count) => {
                let n = self.read(count, r, scopes)?.int();
                let b = r.take(usize::try_from(n).map_err(|_| "zła długość tekstu")?)?;
                Val::Str(String::from_utf8_lossy(b).into_owned())
            }
            Type::Buffer(count) => {
                let n = self.count(count, r, scopes)?;
                Val::Bin(r.take(n)?.to_vec())
            }
            Type::Container(fields) => {
                scopes.push(Vec::with_capacity(fields.len()));
                for (name, ft) in fields {
                    let v = self.read(ft, r, scopes)?;
                    let scope = scopes.last_mut().unwrap();
                    match (name, v) {
                        (Some(n), v) => scope.push((n, v)),
                        (None, Val::Map(m)) => scope.extend(m),
                        _ => {}
                    }
                }
                Val::Map(scopes.pop().unwrap())
            }
            Type::Switch { on, fields, default } => {
                let chosen = with_key(find(scopes, on), |k| fields.get(k)).or(default.as_deref());
                // Brak pasujacej odmiany znaczy, ze tego pola nie ma.
                match chosen {
                    Some(t) => self.read(t, r, scopes)?,
                    None => Val::Null,
                }
            }
            Type::Array(count, of) => {
                let n = self.count(count, r, scopes)?;
                let mut out = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    out.push(self.read(of, r, scopes)?);
                }
                Val::List(out)
            }
            Type::Mapper(of, names) => {
                let v = self.read(of, r, scopes)?.int();
                Val::Str(names.iter().find(|(k, _)| *k == v).ok_or("nieznana wartość w pakiecie")?.1.to_owned())
            }
            Type::Bits(parts) => {
                let total: u32 = parts.iter().map(|p| p.1).sum();
                let mut all = 0u128;
                for &b in r.take(total.div_ceil(8) as usize)? {
                    all = all << 8 | b as u128;
                }
                let mut left = total;
                Val::Map(
                    parts
                        .iter()
                        .map(|&(name, size, signed)| {
                            left -= size;
                            let v = (all >> left & ((1 << size) - 1)) as i64;
                            (name, Val::Int(if signed && v >> (size - 1) != 0 { v - (1 << size) } else { v }))
                        })
                        .collect(),
                )
            }
            Type::Flags(of, names) => {
                let v = self.read(of, r, scopes)?.int();
                Val::Map(names.iter().enumerate().map(|(i, n)| (*n, Val::Bool(v >> i & 1 != 0))).collect())
            }
            Type::Option(of) => match r.u8()? {
                0 => Val::Null,
                _ => self.read(of, r, scopes)?,
            },
            Type::Until(end, of) => {
                let mut out = Vec::new();
                while *r.buf.get(r.at).ok_or("pakiet jest za krótki")? != *end {
                    out.push(self.read(of, r, scopes)?);
                }
                r.at += 1;
                Val::List(out)
            }
            Type::TopBit(of) => {
                let mut out = Vec::new();
                loop {
                    // Najwyzszy bit pierwszego pola mowi, czy bedzie nastepny element. Zostaje w wartosci.
                    let more = *r.buf.get(r.at).ok_or("pakiet jest za krótki")? & 0x80 != 0;
                    out.push(self.read(of, r, scopes)?);
                    if !more {
                        return Ok(Val::List(out));
                    }
                }
            }
            Type::Holder { base, name, of } => match r.varint()? {
                0 => Val::Map(vec![(name, self.read(of, r, scopes)?)]),
                n => Val::Map(vec![(base, Val::Int(n as i64 - 1))]),
            },
            Type::HolderSet { base, other } => match r.len()? {
                0 => Val::Map(vec![(base.0, self.read(&base.1, r, scopes)?)]),
                n => {
                    let list = (1..n).map(|_| self.read(&other.1, r, scopes)).collect::<Res<Vec<_>>>()?;
                    Val::Map(vec![(other.0, Val::List(list))])
                }
            },
            Type::Ref(i) => self.read(&self.types[*i], r, scopes)?,
        })
    }

    fn count(&self, c: &Count, r: &mut Reader, scopes: &mut Vec<Scope>) -> Res<usize> {
        let n = match c {
            Count::Fixed(n) => return Ok(*n),
            Count::Type(t) if matches!(**t, Type::VarInt) => return r.len(),
            Count::Type(t) => self.read(t, r, scopes)?.int(),
            Count::Field(p) => find(scopes, p).int(),
        };
        if n < 0 || n > 1 << 21 { Err("zła długość listy".into()) } else { Ok(n as usize) }
    }

    fn write<'v>(&self, t: &Type, v: &'v Val, out: &mut Vec<u8>, scopes: &mut Vec<&'v Val>) -> Res<()> {
        match t {
            Type::Void => {}
            Type::VarInt => put_varint(out, v.int() as i32),
            Type::VarLong => put_varlong(out, v.int() as u64),
            Type::Prim(p) => {
                let i = v.int();
                match p {
                    Prim::I8 | Prim::U8 => out.push(i as u8),
                    Prim::I16 | Prim::U16 => out.extend((i as i16).to_be_bytes()),
                    Prim::I32 | Prim::U32 => out.extend((i as i32).to_be_bytes()),
                    Prim::I64 => out.extend(i.to_be_bytes()),
                }
            }
            Type::F32 => out.extend((v.num() as f32).to_be_bytes()),
            Type::F64 => out.extend(v.num().to_be_bytes()),
            Type::Bool => out.push(v.bool() as u8),
            Type::Uuid => out.extend(v.uuid().to_be_bytes()),
            Type::Rest => out.extend(v.bin()),
            Type::Nbt => match v.bin() {
                [] => out.push(0),
                b => out.extend(b),
            },
            Type::LpVec3 => write_lp(v, out),
            Type::Str(count) => {
                let s = v.str();
                self.write(count, &Val::Int(s.len() as i64), out, &mut Vec::new())?;
                out.extend(s.as_bytes());
            }
            Type::Buffer(count) => {
                let b = v.bin();
                self.put_count(count, b.len(), out)?;
                out.extend(b);
            }
            Type::Container(fields) => {
                scopes.push(v);
                for (name, ft) in fields {
                    let fv = name.map_or(v, |n| v.get(n));
                    self.write(ft, fv, out, scopes)?;
                }
                scopes.pop();
            }
            Type::Switch { on, fields, default } => {
                let up = on.iter().take_while(|p| **p == "..").count();
                let mut key: &Val = scopes.len().checked_sub(1 + up).map_or(&NULL, |i| scopes[i]);
                for k in &on[up..] {
                    key = key.get(k);
                }
                let chosen = with_key(key, |k| fields.get(k)).or(default.as_deref());
                if let Some(t) = chosen {
                    self.write(t, v, out, scopes)?;
                }
            }
            Type::Array(count, of) => {
                let l = v.list();
                self.put_count(count, l.len(), out)?;
                for x in l {
                    self.write(of, x, out, scopes)?;
                }
            }
            Type::Mapper(of, names) => {
                let i = match v {
                    Val::Str(s) => names.iter().find(|(_, n)| n == s).ok_or_else(|| format!("nieznana wartość {s}"))?.0,
                    other => other.int(),
                };
                self.write(of, &Val::Int(i), out, &mut Vec::new())?;
            }
            Type::Bits(parts) => {
                let total: u32 = parts.iter().map(|p| p.1).sum();
                let all = parts.iter().fold(0u128, |a, &(n, size, _)| a << size | (v.get(n).int() as u128 & ((1 << size) - 1)));
                out.extend(&all.to_be_bytes()[16 - total.div_ceil(8) as usize..]);
            }
            Type::Flags(of, names) => {
                let i = names.iter().enumerate().fold(0i64, |a, (i, n)| a | (v.get(n).bool() as i64) << i);
                self.write(of, &Val::Int(i), out, &mut Vec::new())?;
            }
            Type::Option(of) => {
                out.push(!v.is_null() as u8);
                if !v.is_null() {
                    self.write(of, v, out, scopes)?;
                }
            }
            Type::Until(end, of) => {
                for x in v.list() {
                    self.write(of, x, out, scopes)?;
                }
                out.push(*end);
            }
            Type::TopBit(of) => {
                let l = v.list();
                for (i, x) in l.iter().enumerate() {
                    let at = out.len();
                    self.write(of, x, out, scopes)?;
                    out[at] = out[at] & 0x7f | if i + 1 < l.len() { 0x80 } else { 0 };
                }
            }
            Type::Holder { base, name, of } => match v.get(base) {
                Val::Null => {
                    out.push(0);
                    self.write(of, v.get(name), out, scopes)?;
                }
                id => put_varint(out, id.int() as i32 + 1),
            },
            Type::HolderSet { base, other } => match v.get(base.0) {
                Val::Null => {
                    let l = v.get(other.0).list();
                    put_varint(out, l.len() as i32 + 1);
                    for x in l {
                        self.write(&other.1, x, out, scopes)?;
                    }
                }
                b => {
                    out.push(0);
                    self.write(&base.1, b, out, scopes)?;
                }
            },
            Type::Ref(i) => self.write(&self.types[*i], v, out, scopes)?,
        }
        Ok(())
    }

    fn put_count(&self, c: &Count, n: usize, out: &mut Vec<u8>) -> Res<()> {
        match c {
            Count::Type(t) => self.write(t, &Val::Int(n as i64), out, &mut Vec::new()),
            _ => Ok(()),
        }
    }
}

const LP_MAX: f64 = 32766.0;

fn read_lp(r: &mut Reader) -> Res<Val> {
    let a = r.u8()?;
    if a == 0 {
        return Ok(map! { "x" => 0.0, "y" => 0.0, "z" => 0.0 });
    }
    let b = r.u8()? as u64;
    let c = r.i32()? as u32 as u64;
    let packed = c << 16 | b << 8 | a as u64;
    let mut scale = (a & 3) as u64;
    if a & 4 != 0 {
        scale |= (r.varint()? as u32 as u64) << 2;
    }
    let part = |shift: u32| (((packed >> shift & 0x7fff) as f64).min(LP_MAX) * 2.0 / LP_MAX - 1.0) * scale as f64;
    Ok(map! { "x" => part(3), "y" => part(18), "z" => part(33) })
}

fn write_lp(v: &Val, out: &mut Vec<u8>) {
    let clean = |k: &str| {
        let n = v.get(k).num();
        if n.is_nan() { 0.0 } else { n.clamp(-1.7179869183e10, 1.7179869183e10) }
    };
    let (x, y, z) = (clean("x"), clean("y"), clean("z"));
    let max = x.abs().max(y.abs()).max(z.abs());
    if max < 3.051944088384301e-5 {
        return out.push(0);
    }
    let scale = max.ceil() as u64;
    let more = scale > 3;
    let pack = |n: f64| ((n / scale as f64 * 0.5 + 0.5) * LP_MAX).round() as u64;
    let packed = scale & 3 | (more as u64) << 2 | pack(x) << 3 | pack(y) << 18 | pack(z) << 33;
    out.push(packed as u8);
    out.push((packed >> 8) as u8);
    out.extend(((packed >> 16) as u32).to_be_bytes());
    if more {
        put_varint(out, (scale >> 2) as i32);
    }
}

pub fn put_varint(out: &mut Vec<u8>, v: i32) {
    put_varlong(out, v as u32 as u64)
}

fn put_varlong(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

pub fn put_string(out: &mut Vec<u8>, s: &str) {
    put_varint(out, s.len() as i32);
    out.extend(s.as_bytes());
}

// ---- stany polaczenia ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Handshaking,
    Status,
    Login,
    Config,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    /// Od serwera do gry.
    Client,
    /// Od gry do serwera.
    Server,
}

fn codec(phase: Phase, dir: Dir) -> &'static Codec {
    static ALL: LazyLock<Vec<Codec>> = LazyLock::new(|| {
        let mut all = Vec::new();
        for phase in ["handshaking", "status", "login", "configuration", "play"] {
            for dir in ["toClient", "toServer"] {
                let local = GAME.states[phase][dir]["types"].as_object().expect("typy");
                let mut b = Builder { global: GAME.types.as_object().unwrap(), local, known: HashMap::new(), types: Vec::new() };
                let packet = &local["packet"][1];
                let (mut names, mut packets, mut ids) = (Vec::new(), Vec::new(), HashMap::new());
                let fields = &packet[1]["type"][1]["fields"];
                for (id, name) in packet[0]["type"][1]["mappings"].as_object().into_iter().flatten() {
                    let id = number(id) as usize;
                    let name = leak(name.as_str().unwrap());
                    if names.len() <= id {
                        names.resize(id + 1, None);
                        packets.resize(id + 1, None);
                    }
                    names[id] = Some(name);
                    ids.insert(name, id);
                    let t = b.build(&fields[name]);
                    b.types.push(t);
                    packets[id] = Some(b.types.len() - 1);
                }
                let slot = b.known.get("Slot").copied();
                all.push(Codec { types: b.types, names, packets, ids, slot });
            }
        }
        all
    });
    &ALL[phase as usize * 2 + dir as usize]
}

/// Przygotowuje opisy zawczasu, zeby pierwsze konto nie czekalo.
pub fn warm_up() {
    codec(Phase::Play, Dir::Client);
}

pub fn name_of(phase: Phase, dir: Dir, raw: &[u8]) -> &'static str {
    let id = Reader::new(raw).varint().unwrap_or(-1);
    usize::try_from(id).ok().and_then(|i| codec(phase, dir).names.get(i).copied().flatten()).unwrap_or("")
}

pub fn decode(phase: Phase, dir: Dir, raw: &[u8]) -> Res<Val> {
    let c = codec(phase, dir);
    let mut r = Reader::new(raw);
    let id = r.varint()? as usize;
    let t = c.packets.get(id).copied().flatten().ok_or("nieznany pakiet")?;
    c.read(&c.types[t], &mut r, &mut Vec::new())
}

/// Tyle przedmiotow z okna, ile da sie odczytac przed pierwszym niezrozumialym. Reszta pol jest pusta.
pub fn some_items(raw: &[u8]) -> Res<Vec<Val>> {
    let c = codec(Phase::Play, Dir::Client);
    let slot = &c.types[c.slot.ok_or("brak opisu przedmiotu")?];
    let mut r = Reader::new(raw);
    // Numer pakietu, okna i stanu.
    for _ in 0..3 {
        r.varint()?;
    }
    let mut left = r.varint()?.clamp(0, 512);
    let mut out = Vec::new();
    while left > 0 {
        let Ok(item) = c.read(slot, &mut r, &mut Vec::new()) else { break };
        out.push(item);
        left -= 1;
    }
    out.resize(out.len() + left as usize, Val::Null);
    Ok(out)
}

pub fn encode(phase: Phase, dir: Dir, name: &str, params: &Val) -> Vec<u8> {
    let c = codec(phase, dir);
    let id = *c.ids.get(name).unwrap_or_else(|| panic!("pakiet {name} nie istnieje w {phase:?}"));
    let mut out = Vec::with_capacity(32);
    put_varint(&mut out, id as i32);
    if let Err(e) = c.write(&c.types[c.packets[id].unwrap()], params, &mut out, &mut Vec::new()) {
        panic!("pakiet {name}: {e}");
    }
    out
}

/// Ten sam pakiet z innym numerem: tam, gdzie uklad w obu fazach jest identyczny.
pub fn reid(raw: &[u8], phase: Phase, dir: Dir, name: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 1);
    put_varint(&mut out, codec(phase, dir).ids[name] as i32);
    out.extend(body(raw));
    out
}

pub fn id_of(phase: Phase, dir: Dir, name: &str) -> i32 {
    codec(phase, dir).ids[name] as i32
}

pub fn body(raw: &[u8]) -> &[u8] {
    let mut r = Reader::new(raw);
    let _ = r.varint();
    &raw[r.at..]
}

pub fn hex(uuid: u128) -> String {
    let h = format!("{uuid:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
