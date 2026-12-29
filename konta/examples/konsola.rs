//! Narzedzie do testow: te same konta, ale sterowane tekstem. Uzycie: konsola <folder danych>
//! Polecenia: start ID, stop ID, start, stop, say ID TEKST, mine ID on|off, trip ID, chest ID, set ID POLE JSON, capture, open ID, view, log ID [N], quit
use std::io::BufRead;
use std::path::Path;
use std::sync::Arc;

use konta::engine::Cmd;
use konta::manager::{Manager, pack_door};
use konta::store::{AccountCfg, Store};

fn main() {
    let dir = std::env::args().nth(1).expect("folder danych");
    // Zastepcze uslugi logowania do testow kont premium.
    if let Ok(base) = std::env::var("KONTA_ZASTEPCZE") {
        let _ = konta::engine::REROUTE.set(Box::new(move |url: &str| format!("{base}/{}", url.replace("://", "/"))));
    }
    let store = Arc::new(Store::open(Path::new(&dir), None).unwrap());
    let m = Manager::new(store.clone(), pack_door().expect("port zajety"), Arc::new(|| {}), Arc::new(|| {}));
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let mut w = line.splitn(3, ' ');
        let (cmd, id, rest) = (w.next().unwrap_or(""), w.next().unwrap_or(""), w.next().unwrap_or(""));
        match cmd {
            "start" if id.is_empty() => m.start_all(),
            "stop" if id.is_empty() => m.stop_all(),
            "start" => m.start(id),
            "stop" => m.stop(id),
            "say" => m.get(id).unwrap().cmd(Cmd::Say(rest.into())),
            "mine" => m.mine(id, rest == "on"),
            "trip" => m.get(id).unwrap().cmd(Cmd::Trip(konta::mine::Trip::Start)),
            "chest" => m.get(id).unwrap().cmd(Cmd::PickChest),
            "set" => {
                let mut v = serde_json::to_value(store.account(id).unwrap_or_default()).unwrap();
                let (key, value) = rest.split_once(' ').unwrap();
                *v.pointer_mut(&format!("/{}", key.replace('.', "/"))).expect("pole") = serde_json::from_str(value).unwrap();
                println!("{:?}", m.put(serde_json::from_value::<AccountCfg>(v).unwrap()));
            }
            "capture" => println!("{:?}", m.capture()),
            "open" => println!("{:?}", m.open(id)),
            "view" => {
                for a in store.data().accounts {
                    println!("{} {} {:?}", a.id, a.nick, m.get(&a.id).map(|h| h.view()));
                }
            }
            "log" => {
                let lines = m.get(id).unwrap().shared.lines.lock().unwrap().clone();
                let n = rest.parse().unwrap_or(10usize);
                lines.iter().skip(lines.len().saturating_sub(n)).for_each(|l| println!("  {:?}: {}", l.kind, l.text));
            }
            "quit" => break,
            _ => println!("?"),
        }
    }
    m.quit();
}
