//! Tekst z komponentow czatu i porownywanie napisow z serwerow.
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

use crate::data::GAME;
use crate::nbt;
use crate::proto::Val;

pub fn plain(c: &Value) -> String {
    let mut out = String::new();
    write(c, 0, &mut out);
    out
}

/// Tekst z pola pakietu: NBT albo zwykly napis.
pub fn of(v: &Val) -> String {
    match v {
        Val::Bin(b) => plain(&nbt::simple(b)),
        Val::Str(s) => s.clone(),
        _ => String::new(),
    }
}

fn write(c: &Value, depth: u32, out: &mut String) {
    if depth > 20 {
        return;
    }
    match c {
        Value::Null => {}
        Value::String(s) => out.push_str(s),
        Value::Array(a) => a.iter().for_each(|x| write(x, depth + 1, out)),
        Value::Object(m) => {
            if let Some(t) = m.get("text") {
                write(t, depth + 1, out);
            } else if let Some(t) = m.get("") {
                write(t, depth + 1, out);
            } else if let Some(key) = m.get("translate").and_then(Value::as_str) {
                let args: Vec<String> = m.get("with").and_then(Value::as_array).into_iter().flatten().map(plain).collect();
                let pattern = GAME.language.get(key).map(String::as_str).or_else(|| m.get("fallback")?.as_str()).unwrap_or(key);
                fill(pattern, &args, out);
            } else if let Some(k) = m.get("keybind").and_then(Value::as_str) {
                out.push_str(k);
            }
            if let Some(extra) = m.get("extra") {
                write(extra, depth + 1, out);
            }
        }
        other => out.push_str(&other.to_string()),
    }
}

/// Podstawia %s, %d, %1$s i %%.
fn fill(pattern: &str, args: &[String], out: &mut String) {
    let mut next = 0;
    let mut rest = pattern;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        rest = &rest[i + 1..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (index, tail) = match rest[digits..].strip_prefix('$') {
            Some(tail) if digits > 0 => (rest[..digits].parse::<usize>().ok(), tail),
            _ => (None, rest),
        };
        match tail.chars().next() {
            Some('%') => out.push('%'),
            Some('s' | 'd') => {
                let at = index.map_or(next, |i| i.wrapping_sub(1));
                next += index.is_none() as usize;
                out.push_str(args.get(at).map_or("", String::as_str));
            }
            _ => {
                out.push('%');
                continue;
            }
        }
        rest = &tail[1..];
    }
    out.push_str(rest);
}

/// Usuwa kolory (§a, §l...).
pub fn clean(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

/// Slowa pisane ozdobnymi literami zamienia na zwykle, bo czcionka programu ich nie ma.
pub fn readable(s: &str) -> String {
    let word = |w: &str| {
        let plain = normalize(w);
        let fancy = w.chars().any(|c| c.is_alphanumeric() && c as u32 >= 0x180);
        if fancy && !plain.is_empty() && plain.is_ascii() { plain.to_uppercase() } else { w.to_owned() }
    };
    s.split_whitespace().map(word).collect::<Vec<_>>().join(" ")
}

fn letter(c: char, first: char) -> char {
    (b'a' + (c as u32 - first as u32) as u8) as char
}

/// Ozdobne litery, ktorych serwery uzywaja w napisach. Tabela z Apple Bot (MIT).
fn lookalike(c: char) -> char {
    match c {
        'Ł' | 'ł' | 'ʟ' | 'ᴌ' => 'l',
        'ǫ' | 'ꞯ' => 'q',
        'ɢ' => 'g',
        'ɪ' | 'І' | 'і' => 'i',
        'ɴ' => 'n',
        'ʀ' => 'r',
        'ʏ' | 'У' | 'у' => 'y',
        'ʙ' => 'b',
        'ʜ' | 'Н' | 'н' => 'h',
        'Ѕ' | 'ѕ' | 'ꜱ' => 's',
        'А' | 'а' | 'ᴀ' => 'a',
        'Е' | 'е' | 'ᴇ' => 'e',
        'К' | 'к' | 'ᴋ' => 'k',
        'М' | 'м' | 'ᴍ' => 'm',
        'О' | 'о' | 'ᴏ' => 'o',
        'Р' | 'р' | 'ᴘ' => 'p',
        'С' | 'с' | 'ᴄ' => 'c',
        'Т' | 'т' | 'ᴛ' => 't',
        'Х' | 'х' => 'x',
        'ᴅ' => 'd',
        'ᴊ' => 'j',
        'ᴜ' => 'u',
        'ᴠ' => 'v',
        'ᴡ' => 'w',
        'ᴢ' => 'z',
        'ꜰ' | 'ғ' => 'f',
        'Α' | 'α' | 'ɑ' => 'a',
        'Β' | 'В' | 'в' => 'b',
        'ϲ' => 'c',
        'ԁ' => 'd',
        'Ε' | 'ε' => 'e',
        'ɡ' => 'g',
        'Η' | 'һ' => 'h',
        'Ι' | 'ι' | 'ı' | 'Ɪ' => 'i',
        'Ј' | 'ј' => 'j',
        'Κ' | 'κ' => 'k',
        'Μ' => 'm',
        'Ν' => 'n',
        'Ο' | 'ο' => 'o',
        'Ρ' | 'ρ' => 'p',
        'ԛ' => 'q',
        'ᴦ' => 'r',
        'Τ' | 'τ' => 't',
        'ԝ' => 'w',
        'Χ' | 'χ' => 'x',
        'Υ' => 'y',
        'Ζ' => 'z',
        // Biale litery w kolku, w kwadracie i litery flag.
        '🅐'..='🅩' => letter(c, '🅐'),
        '🅰'..='🆉' => letter(c, '🅰'),
        '🇦'..='🇿' => letter(c, '🇦'),
        c => c,
    }
}

/// Male litery, bez kolorow, polskich znakow i ozdobnych czcionek.
pub fn normalize(s: &str) -> String {
    let s: String = clean(s).chars().map(lookalike).nfkd().filter(|c| !is_combining_mark(*c)).collect();
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}
