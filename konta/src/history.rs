//! Ile kazde konto wykopalo i kiedy. Licznik kont co chwile dopisuje sie do minut,
//! a minuty starsze niz doba lacza sie w godziny, wiec plik nie rosnie bez konca.
use std::collections::HashMap;
use std::ops::AddAssign;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::mine::Stats;
use crate::ore::KINDS;

const DAY: u32 = 1440;
/// Troche ponad tydzien, bo tyle najdalej pokazuje wykres.
const KEEP: u32 = 8 * DAY;
const TICKS_PER_HOUR: f64 = 72000.0;
/// Pol minuty kopania. Z krotszego czasu tempo bylo by przypadkowe.
const ENOUGH: u32 = 600;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sum {
    /// Zebrane sztuki kazdego rodzaju.
    pub items: [u32; KINDS],
    pub blocks: u32,
    pub stashed: u32,
    /// Czas kopania w tickach (20 na sekunde).
    pub ticks: u32,
}

impl AddAssign for Sum {
    fn add_assign(&mut self, o: Sum) {
        (0..KINDS).for_each(|k| self.items[k] += o.items[k]);
        self.blocks += o.blocks;
        self.stashed += o.stashed;
        self.ticks += o.ticks;
    }
}

impl Sum {
    /// Sztuki jednego rodzaju albo wszystkich razem.
    pub fn of(&self, kind: Option<usize>) -> u32 {
        kind.map_or_else(|| self.items.iter().sum(), |k| self.items[k])
    }

    /// Sztuki na godzine kopania.
    pub fn rate(&self, kind: Option<usize>) -> Option<f64> {
        (self.ticks >= ENOUGH).then(|| self.of(kind) as f64 * TICKS_PER_HOUR / self.ticks as f64)
    }

    pub fn minutes(&self) -> u32 {
        self.ticks / 1200
    }

    fn since(now: Stats, old: Stats) -> Sum {
        // Mniej niz bylo: konto zaczelo liczyc od nowa.
        let less = now.blocks < old.blocks || now.stashed < old.stashed || now.ticks < old.ticks || (0..KINDS).any(|k| now.items[k] < old.items[k]);
        let old = if less { Stats::default() } else { old };
        Sum { items: std::array::from_fn(|k| now.items[k] - old.items[k]), blocks: now.blocks - old.blocks, stashed: now.stashed - old.stashed, ticks: (now.ticks - old.ticks) as u32 }
    }

    /// Wiersz w pliku: minuta, bloki, odlozone stosy, czas i sztuki kazdego rodzaju.
    fn row(&self, at: u32) -> Vec<u32> {
        [at, self.blocks, self.stashed, self.ticks].into_iter().chain(self.items).collect()
    }

    fn read(row: &[u32]) -> Option<(u32, Sum)> {
        let [at, blocks, stashed, ticks, rest @ ..] = row else { return None };
        Some((*at, Sum { items: std::array::from_fn(|k| rest.get(k).copied().unwrap_or(0)), blocks: *blocks, stashed: *stashed, ticks: *ticks }))
    }
}

type Minutes = Vec<(u32, Sum)>;

#[derive(Default)]
struct Inside {
    past: HashMap<String, Minutes>,
    last: HashMap<String, Stats>,
    dirty: bool,
}

pub struct History {
    file: PathBuf,
    inside: Mutex<Inside>,
}

/// Minuty od 1970 roku, czas UTC.
pub fn minute() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| (d.as_secs() / 60) as u32)
}

fn pack(list: &Minutes, now: u32) -> Minutes {
    let mut out: Minutes = Vec::with_capacity(list.len());
    for &(at, sum) in list.iter().filter(|(at, _)| at + KEEP >= now) {
        let at = if at + DAY < now { at / 60 * 60 } else { at };
        match out.last_mut() {
            Some((a, s)) if *a == at => *s += sum,
            _ => out.push((at, sum)),
        }
    }
    out
}

impl History {
    /// Uszkodzony plik nie moze zatrzymac programu: wtedy liczymy od nowa.
    pub fn open(dir: &Path) -> History {
        let file = dir.join("kopanie.json");
        let read = || serde_json::from_slice::<HashMap<String, Vec<Vec<u32>>>>(&std::fs::read(&file).ok()?).ok();
        let past = read().unwrap_or_default().into_iter().map(|(id, list)| {
            let mut list: Minutes = list.iter().filter_map(|r| Sum::read(r)).collect();
            list.sort_by_key(|(at, _)| *at);
            (id, list)
        });
        let inside = Inside { past: past.collect(), ..Default::default() };
        History { file, inside: Mutex::new(inside) }
    }

    /// Licznik konta od wlaczenia programu.
    pub fn feed(&self, id: &str, stats: Stats, minute: u32) {
        let mut i = self.inside.lock().unwrap();
        let old = i.last.insert(id.to_owned(), stats).unwrap_or_default();
        let new = Sum::since(stats, old);
        if new == Sum::default() {
            return;
        }
        i.dirty = true;
        let list = i.past.entry(id.to_owned()).or_default();
        match list.last_mut() {
            // Takze wtedy, gdy ktos cofnal zegar.
            Some((at, sum)) if *at >= minute => *sum += new,
            _ => list.push((minute, new)),
        }
    }

    pub fn save(&self, now: u32) {
        let mut i = self.inside.lock().unwrap();
        if !std::mem::take(&mut i.dirty) {
            return;
        }
        i.past.values_mut().for_each(|l| *l = pack(l, now));
        let all: HashMap<&String, Vec<Vec<u32>>> = i.past.iter().map(|(id, l)| (id, l.iter().map(|(at, s)| s.row(*at)).collect())).collect();
        let temp = self.file.with_extension("tmp");
        let done = serde_json::to_vec(&all).map_err(std::io::Error::from).and_then(|b| std::fs::write(&temp, b)).and_then(|_| std::fs::rename(&temp, &self.file));
        i.dirty = done.is_err();
    }

    /// Numery kont wracaja do uzycia, wiec nowe konto nie moze dostac cudzej historii.
    pub fn remove(&self, id: &str) {
        let mut i = self.inside.lock().unwrap();
        i.dirty |= i.past.remove(id).is_some();
        i.last.remove(id);
    }

    pub fn total(&self, id: &str, from: u32) -> Sum {
        let mut out = Sum::default();
        self.each(id, from, |_, s| out += s);
        out
    }

    /// Pierwsza minuta, w ktorej ktores z kont cos zrobilo.
    pub fn first<'a>(&self, ids: impl Iterator<Item = &'a str>, from: u32) -> Option<u32> {
        ids.filter_map(|id| {
            let mut first = None;
            self.each(id, from, |at, _| first = first.or(Some(at)));
            first
        })
        .min()
    }

    /// Sumy w `count` rownych odcinkach po `width` minut, od `from`.
    pub fn parts(&self, id: &str, from: u32, width: u32, count: usize) -> Vec<Sum> {
        let mut out = vec![Sum::default(); count];
        self.each(id, from, |at, s| {
            if let Some(o) = out.get_mut(((at - from) / width) as usize) {
                *o += s;
            }
        });
        out
    }

    fn each(&self, id: &str, from: u32, mut f: impl FnMut(u32, Sum)) {
        let i = self.inside.lock().unwrap();
        let Some(list) = i.past.get(id) else { return };
        list[list.partition_point(|(at, _)| *at < from)..].iter().for_each(|(at, s)| f(*at, *s));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items(n: u32) -> [u32; KINDS] {
        std::array::from_fn(|k| if k == 0 { n } else { 0 })
    }

    fn stats(n: u32, blocks: u32, ticks: u64) -> Stats {
        Stats { items: items(n), blocks, ticks, stashed: 0 }
    }

    #[test]
    fn liczy_przyrosty_i_zapisuje() {
        let dir = std::env::temp_dir().join(format!("konta-historia-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = 30_000_000;
        let h = History::open(&dir);
        h.feed("a", stats(5, 1000, 6000), now - 2);
        h.feed("a", stats(8, 1500, 9000), now - 1);
        // Licznik ruszyl od zera, np. po bledzie konta.
        h.feed("a", stats(2, 100, 600), now);
        assert_eq!(h.total("a", now - 10), Sum { items: items(10), blocks: 1600, stashed: 0, ticks: 9600 });
        assert_eq!(h.total("a", now).of(None), 2);
        assert_eq!(h.total("a", now - 10).rate(Some(0)), Some(75.0));
        assert_eq!(h.first(["a", "b"].into_iter(), 0), Some(now - 2));
        let parts = h.parts("a", now - 3, 2, 2);
        assert_eq!((parts[0].of(None), parts[1].of(Some(0))), (5, 5));
        h.save(now);
        let again = History::open(&dir);
        assert_eq!(again.total("a", 0), h.total("a", 0));
        // Zapis nie moze byc wczytany do licznika drugi raz.
        again.feed("a", stats(0, 0, 0), now + 1);
        assert_eq!(again.total("a", 0), h.total("a", 0));
        h.remove("a");
        assert_eq!(h.total("a", 0), Sum::default());
        std::fs::write(dir.join("kopanie.json"), "zepsute").unwrap();
        assert_eq!(History::open(&dir).total("a", 0), Sum::default());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn stare_minuty_lacza_sie_w_godziny() {
        let now = 30_000_000;
        let one = Sum { items: items(1), blocks: 1, stashed: 0, ticks: 1200 };
        let list: Minutes = (0..10 * DAY).rev().map(|ago| (now - ago, one)).collect();
        let out = pack(&list, now);
        assert!(out.len() < 1700, "{}", out.len());
        let kept: u32 = out.iter().map(|(_, s)| s.of(None)).sum();
        assert_eq!(kept, KEEP + 1);
        assert_eq!(pack(&out, now).len(), out.len());
    }
}
