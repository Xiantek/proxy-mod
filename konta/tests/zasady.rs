use konta::engine::offline_uuid;
use konta::launch::{expand, sanitize, with_memory};
use konta::lobby::{Answer, answer_dialog};
use konta::net::{Kind, Proxy, parse_proxy};
use konta::proto::{Dir, Phase, Raw, Val, decode, encode};
use konta::state::Latest;
use konta::store::{AccountCfg, Store};
use konta::text::{normalize, plain};
use konta::{map, nbt};
use serde_json::json;

fn strings(l: &[&str]) -> Vec<String> {
    l.iter().map(|s| s.to_string()).collect()
}

#[test]
fn proxy_wszystkie_zapisy() {
    let full = Proxy { kind: None, host: "1.2.3.4".into(), port: 1080, user: "u".into(), pass: "p:x".into() };
    assert_eq!(parse_proxy("1.2.3.4:1080:u:p:x"), Ok(Some(full.clone())));
    assert_eq!(parse_proxy("u:p:x@1.2.3.4:1080"), Ok(Some(full.clone())));
    assert_eq!(parse_proxy("socks5://u:p%3Ax@1.2.3.4:1080"), Ok(Some(Proxy { kind: Some(Kind::Socks5), ..full })));
    assert_eq!(parse_proxy("http://a.pl:80").unwrap().unwrap().kind, Some(Kind::Http));
    assert_eq!(parse_proxy("  "), Ok(None));
    for bad in ["1.2.3.4", "1.2.3.4:99999", "ftp://1.2.3.4:1", "a b:1", "1.2.3.4:1:u"] {
        assert!(parse_proxy(bad).is_err(), "{bad}");
    }
}

#[test]
fn klucz_logowania_nie_zostaje_w_zapisie() {
    let out = sanitize(&strings(&["-cp", "x", "Main", "--username", "Ja", "--accessToken", "TAJNE", "--clientId=TAJNE2", "--server", "a.pl", "--gameDir", "d"]));
    assert_eq!(out, strings(&["-cp", "x", "Main", "--username", "Ja", "--gameDir", "d", "--accessToken", "0"]));
}

#[test]
fn pamiec_dla_okna_gry() {
    let args = strings(&["-Xmx1G", "-Xms512m", "-cp", "x", "Main"]);
    assert_eq!(with_memory(&args, 3072), strings(&["-Xmx3072M", "-cp", "x", "Main"]));
}

#[test]
fn argumenty_launchera_w_pliku() {
    let file = std::env::temp_dir().join(format!("konta-test-{}.txt", std::process::id()));
    std::fs::write(&file, "-Xmx2G\n-cp \"C:\\\\a b\\\\c.jar\"\nMain --gameDir \"C:\\\\g\"").unwrap();
    let out = expand(vec![format!("@{}", file.display()), "--username".into()], None);
    std::fs::remove_file(file).unwrap();
    assert_eq!(out, strings(&["-Xmx2G", "-cp", "C:\\a b\\c.jar", "Main", "--gameDir", "C:\\g", "--username"]));
    assert_eq!(expand(strings(&["@/nie/ma"]), None), strings(&["@/nie/ma"]));
}

#[test]
fn napisy_z_serwerow() {
    assert_eq!(normalize("§aᴇᴀʀᴛʜ  SMP Żółć"), "earth smp zolc");
    assert_eq!(plain(&json!({ "text": "a", "extra": ["b", { "text": "c" }] })), "abc");
    let list = json!({ "translate": "commands.list.players", "with": ["1", "20", "X"] });
    assert_eq!(plain(&list), "There are 1 of a max of 20 players online: X");
}

#[test]
fn latest_trzyma_tylko_potrzebne_pakiety() {
    let raw = |b: u8| Raw::new(vec![b]);
    let left = |l: &Latest<i32>| l.raws().map(|r| r[0]).collect::<Vec<_>>();
    let mut l = Latest::default();
    l.add(&raw(1), vec![1, 2]);
    l.add(&raw(2), vec![2]);
    l.add(&raw(3), vec![1]);
    assert_eq!(left(&l), [2, 3]);
    l.drop(&[2]);
    assert_eq!(left(&l), [3]);
}

#[test]
fn okienko_logowania() {
    let ask = |title: &str, label: &str, actions: serde_json::Value| {
        json!({ "type": "minecraft:multi_action", "title": title, "inputs": [{ "type": "minecraft:text", "key": "haslo", "label": label }], "actions": actions })
    };
    let cancel = json!({ "label": "Rozłącz", "action": { "type": "minecraft:dynamic/custom", "id": "x:nie" } });
    let run = json!({ "type": "minecraft:dynamic/run_command", "template": "/login $(haslo)" });
    let go = json!({ "label": "Zaloguj", "action": run });
    let custom = json!({ "label": "Zaloguj", "action": { "type": "minecraft:dynamic/custom", "id": "x:tak", "additions": { "n": 1 } } });
    let d = ask("Zaloguj się", "Hasło", json!([cancel, go]));
    assert_eq!(answer_dialog(&d, "abc"), Some(Answer::Command("login abc".into())));
    assert_eq!(answer_dialog(&d, ""), None);
    let d = ask("Zaloguj się", "Hasło", json!([cancel, custom]));
    assert_eq!(answer_dialog(&d, "abc"), Some(Answer::Custom("x:tak".into(), json!({ "n": 1, "haslo": "abc" }))));
    assert_eq!(answer_dialog(&ask("Zaloguj się", "Hasło", json!([cancel])), "abc"), None);
    assert_eq!(answer_dialog(&ask("Sklep", "Ile", json!([{ "label": "OK", "action": { "type": "minecraft:dynamic/custom", "id": "x" } }])), "abc"), None);
}

#[test]
fn uuid_jak_na_serwerze_offline() {
    assert_eq!(offline_uuid("Notch"), 0xb50ad385_829d_3141_a216_7e7d7539ba7f);
}

#[test]
fn nbt_tam_i_z_powrotem() {
    let v = json!({ "a": "zażółć", "b": 5, "c": { "d": true } });
    assert_eq!(nbt::simple(&nbt::network(&v)), json!({ "a": "zażółć", "b": 5, "c": { "d": 1 } }));
}

#[test]
fn pakiety_tam_i_z_powrotem() {
    let same = |name, v: Val| {
        let raw = encode(Phase::Play, Dir::Client, name, &v);
        let back = decode(Phase::Play, Dir::Client, &raw).unwrap();
        assert_eq!(encode(Phase::Play, Dir::Client, name, &back), raw, "{name}");
        back
    };
    let p = same("entity_velocity", map! { "entityId" => 5, "velocity" => map! { "x" => 0.5, "y" => -3.9, "z" => 12.0 } });
    let v = p.get("velocity");
    assert!((v.get("y").num() + 3.9).abs() < 0.01 && (v.get("z").num() - 12.0).abs() < 0.01, "{v:?}");
    let p = same("block_change", map! { "location" => map! { "x" => -30000000, "y" => -64, "z" => 77 }, "type" => 9 });
    assert_eq!(p.get("location").get("x").int(), -30000000);
    assert_eq!(p.get("location").get("y").int(), -64);
}

#[test]
fn zapis_kont() {
    let dir = std::env::temp_dir().join(format!("konta-zapis-{}", std::process::id()));
    let s = Store::open(&dir, None).unwrap();
    let new = |nick: &str| AccountCfg { nick: nick.into(), server: "serwer.pl".into(), ..Default::default() };
    // Kont moze byc dowolnie duzo, kazde na innym porcie.
    for i in 0..60 {
        s.put(new(&format!("Konto_{i}"))).unwrap();
    }
    let mut ports: Vec<u16> = s.data().accounts.iter().map(|a| a.port).collect();
    ports.dedup();
    assert_eq!(ports.len(), 60);
    assert!(s.put(new("konto_3")).unwrap_err().contains("już na liście"));
    assert!(s.put(new("ab")).is_err());
    assert!(s.put(AccountCfg { premium: true, ..new("Premium") }).unwrap_err().contains("Microsoft"));
    assert!(s.put(AccountCfg { proxy: "zle".into(), ..new("Proxy1") }).is_err());
    let again = Store::open(&dir, None).unwrap();
    assert_eq!(again.data().accounts, s.data().accounts);
    // Plik z poprzedniej wersji.
    let old = dir.join("stare.json");
    std::fs::write(&old, r#"{"accounts":[{"id":"ab12","port":25603,"nick":"Stary","server":"a.pl","proxy":"","password":"x","mode":"","respawn":true,"reconnect":false,"farm":{"on":true,"mode":"sprzedaz","repairCommand":"/napraw","delay":99}}],"game":null}"#).unwrap();
    let from_old = Store::open(&dir.join("nowe"), Some(&old)).unwrap().data();
    let a = &from_old.accounts[0];
    assert_eq!((a.nick.as_str(), a.farm.delay, a.farm.repair_command.as_str(), a.reconnect, a.farm.eat), ("Stary", 40, "/napraw", false, true));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn nieczytelne_proxy_nie_wlacza_polaczenia_bez_proxy() {
    let dir = std::env::temp_dir().join(format!("konta-proxy-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("konta.json"), r#"{"accounts":[{"id":"k1","nick":"Ala123","server":"a.pl","proxy":"dpapi:zle"}]}"#).unwrap();
    let store = Store::open(&dir, None).unwrap();
    assert!(konta::net::parse_proxy(&store.account("k1").unwrap().proxy).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn apple_bot_w_grze_dostaje_szybkosc_z_aplikacji() {
    let dir = std::env::temp_dir().join(format!("konta-gra-{}", std::process::id()));
    let file = dir.join("config/BK-Mods/BK-Apple/config.json");
    let game = konta::store::SavedGame { exe: String::new(), args: Vec::new(), dir: Some(dir.to_string_lossy().into()), version: String::new() };
    let farm = konta::store::FarmCfg { delay: 1, ..Default::default() };
    // Bez moda nic nie powstaje.
    std::fs::create_dir_all(dir.join("mods")).unwrap();
    konta::launch::apple_bot(&game, &farm);
    assert!(!file.exists());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"tickDelay":2,"turboMode":false,"sellCommand":"ah wystaw 9000"}"#).unwrap();
    konta::launch::apple_bot(&game, &farm);
    let now: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(now, serde_json::json!({"tickDelay": 1, "turboMode": true, "sellCommand": "ah wystaw 9000"}));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn prywatne_okno_przegladarki() {
    use konta::browser::{private_flag, program};
    let flag = |command: &str| program(command).and_then(private_flag);
    assert_eq!(program(r#""C:\Program Files\Google\Chrome\Application\chrome.exe" --single-argument %1"#), Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
    assert_eq!(flag(r#""C:\Program Files\Google\Chrome\Application\chrome.exe" --single-argument %1"#), Some("--incognito"));
    assert_eq!(flag(r"C:\Edge\msedge.exe --single-argument %1"), Some("--inprivate"));
    assert_eq!(flag(r#""C:\Users\Ja\AppData\Local\Programs\Opera GX\opera.exe" -noautoupdate -- "%1""#), Some("--private"));
    assert_eq!(flag(r#""C:\Program Files\Mozilla Firefox\firefox.exe" -osint -url "%1""#), Some("-private-window"));
    assert_eq!(flag(r#""C:\Inne\inna.exe" "%1""#), None);
}

#[test]
fn aktualizacja_programu() {
    use konta::update::{Latest, clean, hash, newer, swap};
    assert!(newer("2.10.0", "2.9.3") && newer("3.0.0", "2.9.9"));
    assert!(!newer("2.4.0", "2.4.0") && !newer("2.3.9", "2.4.0") && !newer("dziwna", "2.4.0"));

    let dir = std::env::temp_dir().join(format!("konta-aktualizacja-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("Konta.exe");
    std::fs::write(&exe, "stara wersja").unwrap();
    swap(&exe, b"nowa wersja").unwrap();
    swap(&exe, b"najnowsza wersja").unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), b"najnowsza wersja");
    clean(&exe);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(dir).unwrap();

    let l = Latest { version: "9.0.0".into(), size: 3, sha256: hash(b"abc").to_uppercase() };
    assert!(l.matches(b"abc") && !l.matches(b"abd"));
}

/// Program pobierze tylko plik zgodny z opisem, wiec wydanie bez nowego opisu nie dotarloby do nikogo.
#[test]
fn opis_wydania_pasuje_do_pliku() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../download");
    let latest: konta::update::Latest = serde_json::from_slice(&std::fs::read(dir.join("wersja.json")).unwrap()).unwrap();
    assert!(latest.matches(&std::fs::read(dir.join("Konta.exe")).unwrap()), "uruchom tools/wydanie.sh");
}

/// Ul i warunek na dane bloku mialy zly opis, przez co znikalo cale menu albo nazwa przedmiotu.
#[test]
fn dziwny_przedmiot_nie_chowa_menu() {
    use konta::proto::{Dir, Phase, Val, decode, encode, some_items};
    let nbt = || Val::Bin(vec![10, 0]);
    let stone = |components: Vec<Val>| map! { "itemCount" => 1, "itemId" => 1, "addedComponentCount" => components.len() as i64, "removedComponentCount" => 0, "components" => components, "removeComponents" => Vec::<Val>::new() };
    let bee = map! { "type" => 7, "nbtData" => nbt(), "ticksInHive" => 1, "minTicksInHive" => 2 };
    let hive = map! { "type" => "bees", "data" => map! { "bees" => vec![bee] } };
    let items = vec![stone(vec![hive]), stone(Vec::new()), stone(Vec::new())];
    let raw = encode(Phase::Play, Dir::Client, "window_items", &map! { "windowId" => 1, "stateId" => 1, "items" => items, "carriedItem" => map! { "itemCount" => 0 } });
    let all = decode(Phase::Play, Dir::Client, &raw).unwrap();
    assert_eq!(all.get("items").list().len(), 3);
    // Uciety pakiet udaje przedmiot, ktorego nie da sie odczytac.
    let some = some_items(&raw[..raw.len() - 4]).unwrap();
    assert_eq!((some.len(), some[1].get("itemId").int(), some[2].is_null()), (3, 1, true));
}
