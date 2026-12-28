//! NBT: przeskakiwanie, zamiana na zwykle wartosci i zapis tego, co potrzebne.
use serde_json::{Map, Value, json};

use crate::proto::{Reader, Res};

const DEEP: &str = "zbyt głębokie NBT";

/// Przeskakuje NBT w postaci sieciowej (typ bez nazwy). Samo 0 znaczy "nic".
pub fn skip(r: &mut Reader) -> Res<()> {
    let tag = r.u8()?;
    payload(r, tag, 0).map(|_| ())
}

fn size(r: &mut Reader, width: usize) -> Res<()> {
    let n = r.i32()?.max(0) as usize;
    r.take(n.checked_mul(width).ok_or("złe NBT")?).map(|_| ())
}

fn payload(r: &mut Reader, tag: u8, depth: u32) -> Res<()> {
    if depth > 512 {
        return Err(DEEP.into());
    }
    match tag {
        0 => {}
        1 => drop(r.take(1)?),
        2 => drop(r.take(2)?),
        3 | 5 => drop(r.take(4)?),
        4 | 6 => drop(r.take(8)?),
        7 => size(r, 1)?,
        8 => {
            let n = r.i16()? as u16;
            r.take(n as usize)?;
        }
        9 => {
            let of = r.u8()?;
            let n = r.i32()?;
            if of == 0 && n > 0 {
                return Err("złe NBT".into());
            }
            for _ in 0..n {
                payload(r, of, depth + 1)?;
            }
        }
        10 => loop {
            let of = r.u8()?;
            if of == 0 {
                break;
            }
            let n = r.i16()? as u16;
            r.take(n as usize)?;
            payload(r, of, depth + 1)?;
        },
        11 => size(r, 4)?,
        12 => size(r, 8)?,
        _ => return Err("złe NBT".into()),
    }
    Ok(())
}

/// Zamienia NBT sieciowe na zwykle wartosci. Bledne NBT daje null.
pub fn simple(raw: &[u8]) -> Value {
    let mut r = Reader::new(raw);
    r.u8().and_then(|tag| value(&mut r, tag, 0)).unwrap_or(Value::Null)
}

fn text(r: &mut Reader) -> Res<String> {
    let n = r.i16()? as u16;
    let b = r.take(n as usize)?;
    Ok(match std::str::from_utf8(b) {
        Ok(s) => s.to_owned(),
        Err(_) => java_text(b),
    })
}

/// Java zapisuje znaki spoza podstawowego zestawu (np. emoji) jako dwie trojki bajtow.
fn java_text(b: &[u8]) -> String {
    let mut units = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let at = |k: usize| *b.get(i + k).unwrap_or(&0) as u16 & 0x3f;
        let (unit, n) = match b[i] {
            c if c < 0x80 => (c as u16, 1),
            c if c & 0xe0 == 0xc0 => ((c as u16 & 0x1f) << 6 | at(1), 2),
            c => ((c as u16 & 0x0f) << 12 | at(1) << 6 | at(2), 3),
        };
        units.push(unit);
        i += n;
    }
    String::from_utf16_lossy(&units)
}

fn value(r: &mut Reader, tag: u8, depth: u32) -> Res<Value> {
    if depth > 512 {
        return Err(DEEP.into());
    }
    Ok(match tag {
        0 => Value::Null,
        1 => json!(r.u8()? as i8),
        2 => json!(r.i16()?),
        3 => json!(r.i32()?),
        4 => json!(r.i64()?),
        5 => json!(f32::from_bits(r.i32()? as u32)),
        6 => json!(f64::from_bits(r.i64()? as u64)),
        7 => {
            let n = r.i32()?.max(0) as usize;
            json!(r.take(n)?.iter().map(|b| *b as i8).collect::<Vec<_>>())
        }
        8 => Value::String(text(r)?),
        9 => {
            let of = r.u8()?;
            let n = r.i32()?;
            if of == 0 && n > 0 {
                return Err("złe NBT".into());
            }
            Value::Array((0..n).map(|_| value(r, of, depth + 1)).collect::<Res<_>>()?)
        }
        10 => {
            let mut out = Map::new();
            loop {
                let of = r.u8()?;
                if of == 0 {
                    break Value::Object(out);
                }
                let key = text(r)?;
                out.insert(key, value(r, of, depth + 1)?);
            }
        }
        11 => Value::Array((0..r.i32()?).map(|_| Ok(json!(r.i32()?))).collect::<Res<_>>()?),
        12 => Value::Array((0..r.i32()?).map(|_| Ok(json!(r.i64()?))).collect::<Res<_>>()?),
        _ => return Err("złe NBT".into()),
    })
}

fn put_text(out: &mut Vec<u8>, s: &str) {
    // Znaki spoza podstawowego zestawu pomijamy: Java zapisuje je inaczej niz UTF-8.
    let s: String = s.chars().filter(|c| (*c as u32) < 0x10000 && *c != '\0').collect();
    out.extend((s.len() as u16).to_be_bytes());
    out.extend(s.as_bytes());
}

/// Zapis wartosci jako NBT (bez typu na poczatku). Zwraca numer typu.
fn put(out: &mut Vec<u8>, v: &Value) -> u8 {
    match v {
        Value::Bool(b) => {
            out.push(*b as u8);
            1
        }
        Value::Number(n) if n.is_f64() => {
            out.extend(n.as_f64().unwrap().to_be_bytes());
            6
        }
        Value::Number(n) => {
            out.extend((n.as_i64().unwrap_or(0) as i32).to_be_bytes());
            3
        }
        Value::String(s) => {
            put_text(out, s);
            8
        }
        Value::Object(m) => {
            for (k, v) in m.iter().filter(|(_, v)| !v.is_null() && !v.is_array()) {
                let mut inner = Vec::new();
                let tag = put(&mut inner, v);
                out.push(tag);
                put_text(out, k);
                out.extend(inner);
            }
            out.push(0);
            10
        }
        _ => 1,
    }
}

/// NBT sieciowe z wartosci prostych.
pub fn network(v: &Value) -> Vec<u8> {
    let mut body = Vec::new();
    let tag = put(&mut body, v);
    body.insert(0, tag);
    body
}
