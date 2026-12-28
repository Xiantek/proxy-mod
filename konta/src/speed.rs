//! Mierzy, ile lisci na sekunde konto naprawde stawia. Licza sie tylko liscie potwierdzone przez serwer,
//! takze wtedy, gdy farmi mod w otwartym Minecrafcie.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

const SAMPLES: usize = 100;
/// Po tym czasie serwer juz nie potwierdzi postawienia.
const LOST: Duration = Duration::from_secs(2);

#[derive(Default)]
pub struct Speed {
    sent: VecDeque<Instant>,
    seen: VecDeque<Instant>,
}

impl Speed {
    pub fn placed(&mut self, now: Instant) {
        self.sent.retain(|t| now - *t < LOST);
        self.sent.push_back(now);
    }

    /// Serwer pokazal liscie. false, gdy to nie po naszym ruchu.
    pub fn confirmed(&mut self, now: Instant) -> bool {
        self.sent.retain(|t| now - *t < LOST);
        if self.sent.pop_front().is_none() {
            return false;
        }
        self.seen.push_back(now);
        if self.seen.len() > SAMPLES {
            self.seen.pop_front();
        }
        true
    }

    /// Liscie na sekunde. Przerwy na skrzynki i jedzenie sie nie licza.
    pub fn rate(&self, now: Instant, expected: f64) -> Option<f64> {
        let gap = Duration::from_secs_f64((4.0 / expected).max(1.0));
        if now - *self.seen.back()? > gap * 2 {
            return None;
        }
        let steps = self.seen.iter().zip(self.seen.iter().skip(1)).map(|(a, b)| *b - *a).filter(|d| *d <= gap);
        let (n, time) = steps.fold((0, 0.0), |(n, t), d| (n + 1, t + d.as_secs_f64()));
        (n >= 8 && time >= 3.0).then(|| n as f64 / time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn liczy_tylko_potwierdzone_liscie() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut s = Speed::default();
        assert!(!s.confirmed(start));
        for i in 0..60 {
            // W polowie przerwa na skrzynke.
            let t = i * 100 + if i >= 30 { 3000 } else { 0 };
            s.placed(at(t));
            assert!(s.confirmed(at(t + 40)));
            // Serwer potrafi pokazac ten sam blok dwa razy.
            assert!(!s.confirmed(at(t + 50)));
        }
        let rate = s.rate(at(9000), 10.0).unwrap();
        assert!((rate - 10.0).abs() < 0.1, "{rate}");
        assert_eq!(s.rate(at(12_000), 10.0), None);
        // Serwer odrzuca kazde postawienie.
        let mut s = Speed::default();
        (0..60).for_each(|i| s.placed(at(i * 100)));
        assert_eq!(s.rate(at(6000), 10.0), None);
    }
}
