//! Logowanie kont premium. Haslo wpisuje sie tylko na stronie Microsoft: aplikacja dostaje
//! klucz, ktory mozna w kazdej chwili odwolac w ustawieniach konta Microsoft.
//! Kolejnosc krokow jak w bibliotece prismarine-auth (MIT).
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::prelude::*;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use rsa::pkcs8::DecodePublicKey;
use serde_json::{Value, json};

use crate::net::{Fail, Net, Proxy, request};

/// Minecraft dla Nintendo Switch: te aplikacje Microsoft pozwala logowac kodem z innego urzadzenia.
const CLIENT: &str = "00000000441cc96b";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
const JAVA: &str = "rp://api.minecraftservices.com/";

/// Sesja gry. Nie trafia na dysk.
#[derive(Clone)]
pub struct Session {
    pub token: String,
    pub uuid: u128,
    pub name: String,
    pub until: Instant,
}

/// Kod do wpisania na stronie Microsoft.
#[derive(Clone, Debug)]
pub struct Code {
    pub url: String,
    pub code: String,
    device: String,
    every: Duration,
    until: Instant,
    cookie: String,
}

pub struct Http<'a> {
    pub proxy: Option<&'a Proxy>,
    /// Zamiana adresow, uzywana tylko w testach.
    pub reroute: Option<&'a dyn Fn(&str) -> String>,
}

struct Answer {
    status: u16,
    cookie: String,
    xerr: String,
    body: Value,
}

impl Http<'_> {
    fn send(&self, method: &str, url: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Net<Answer> {
        let url = self.reroute.map_or_else(|| url.to_owned(), |f| f(url));
        let r = request(self.proxy, method, &url, headers, body)?;
        let cookies = r.head.lines().filter_map(|l| l.split_once(':')).filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"));
        let cookie = cookies.filter_map(|(_, v)| v.split(';').next()).map(str::trim).collect::<Vec<_>>().join("; ");
        let (status, xerr) = (r.status, r.header("x-err").unwrap_or("").to_owned());
        let body = r.body()?;
        Ok(Answer { status, cookie, xerr, body: serde_json::from_slice(&body).unwrap_or(Value::Null) })
    }

    fn form(&self, url: &str, fields: &[(&str, &str)], cookie: &str) -> Net<Answer> {
        let body = fields.iter().map(|(k, v)| format!("{k}={}", escape(v))).collect::<Vec<_>>().join("&");
        let mut headers = vec![("Content-Type", "application/x-www-form-urlencoded")];
        if !cookie.is_empty() {
            headers.push(("Cookie", cookie));
        }
        self.send("POST", url, &headers, Some(body.as_bytes()))
    }
}

fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

fn text<'a>(v: &'a Value, path: &str) -> Net<&'a str> {
    v.pointer(path).and_then(Value::as_str).ok_or_else(|| Fail::new("Microsoft odpowiedział niezrozumiale. Spróbuj za chwilę"))
}

pub fn start(http: &Http) -> Net<Code> {
    let fields = [("scope", SCOPE), ("client_id", CLIENT), ("response_type", "device_code")];
    let a = http.form("https://login.live.com/oauth20_connect.srf", &fields, "")?;
    if a.status != 200 {
        return Err(Fail::new(format!("Microsoft nie pozwala się teraz zalogować ({})", a.status)));
    }
    let seconds = |k: &str, or: u64| Duration::from_secs(a.body[k].as_u64().unwrap_or(or));
    Ok(Code {
        url: text(&a.body, "/verification_uri")?.to_owned(),
        code: text(&a.body, "/user_code")?.to_owned(),
        device: text(&a.body, "/device_code")?.to_owned(),
        every: seconds("interval", 5).max(Duration::from_millis(500)),
        until: Instant::now() + seconds("expires_in", 900),
        cookie: a.cookie,
    })
}

/// Czeka, az czlowiek wpisze kod. Zwraca klucz do odnawiania i gotowa sesje.
pub fn finish(http: &Http, code: &Code, cancelled: impl Fn() -> bool) -> Net<(String, Session)> {
    while Instant::now() < code.until {
        let next = Instant::now() + code.every;
        while Instant::now() < next {
            if cancelled() {
                return Err(Fail::new("Anulowano"));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let url = format!("https://login.live.com/oauth20_token.srf?client_id={CLIENT}");
        let grant = "urn:ietf:params:oauth:grant-type:device_code";
        let fields = [("client_id", CLIENT), ("device_code", &code.device), ("grant_type", grant)];
        // Chwilowy brak sieci nie przerywa czekania.
        let Ok(a) = http.form(&url, &fields, &code.cookie) else { continue };
        match a.body["error"].as_str() {
            None if a.body["access_token"].is_string() => return tokens(http, &a.body),
            None | Some("authorization_pending" | "slow_down") => {}
            Some("authorization_declined" | "access_denied") => return Err(Fail::fatal("Logowanie zostało odrzucone na stronie Microsoft")),
            Some(e) => return Err(Fail::fatal(format!("Logowanie nie udało się ({e}). Zacznij od nowa"))),
        }
    }
    Err(Fail::fatal("Kod stracił ważność. Zacznij logowanie od nowa"))
}

/// Nowa sesja z zapisanego klucza. Zwraca tez nowy klucz, bo Microsoft wymienia go za kazdym razem.
pub fn refresh(http: &Http, key: &str) -> Net<(String, Session)> {
    let fields = [("scope", SCOPE), ("client_id", CLIENT), ("grant_type", "refresh_token"), ("refresh_token", key)];
    let a = http.form("https://login.live.com/oauth20_token.srf", &fields, "")?;
    if a.body["error"].is_string() {
        return Err(Fail::fatal("Logowanie premium wygasło. Zaloguj to konto jeszcze raz w Ustawieniach"));
    }
    if a.status != 200 {
        return Err(Fail::new(format!("Microsoft chwilowo nie działa ({})", a.status)));
    }
    tokens(http, &a.body)
}

/// Klucz, ktorym podpisuje sie zapytania do Xbox Live. Nowy przy kazdym logowaniu.
struct Signer {
    key: EcdsaKeyPair,
    jwk: Value,
    rng: SystemRandom,
}

impl Signer {
    fn new() -> Self {
        let rng = SystemRandom::new();
        let alg = &ECDSA_P256_SHA256_FIXED_SIGNING;
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(alg, &rng).expect("klucz");
        let key = EcdsaKeyPair::from_pkcs8(alg, pkcs8.as_ref(), &rng).expect("klucz");
        let public = key.public_key().as_ref();
        let part = |r: std::ops::Range<usize>| BASE64_URL_SAFE_NO_PAD.encode(&public[r]);
        let jwk = json!({ "kty": "EC", "x": part(1..33), "y": part(33..65), "crv": "P-256", "alg": "ES256", "use": "sig" });
        Signer { key, jwk, rng }
    }

    fn post(&self, http: &Http, url: &str, contract: &str, body: &Value) -> Net<Answer> {
        let body = body.to_string();
        let path = url.splitn(4, '/').nth(3).unwrap_or("");
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let time = ((now + 11_644_473_600) * 10_000_000).to_be_bytes();
        let mut data = vec![0, 0, 0, 1, 0];
        data.extend(time);
        data.push(0);
        data.extend(format!("POST\0/{path}\0\0{body}\0").as_bytes());
        let signature = self.key.sign(&self.rng, &data).map_err(|_| Fail::new("Błąd podpisu"))?;
        let mut head = vec![0, 0, 0, 1];
        head.extend(time);
        head.extend(signature.as_ref());
        let signature = BASE64_STANDARD.encode(head);
        let headers = [
            ("Signature", signature.as_str()),
            ("Content-Type", "application/json"),
            ("Accept", "application/json"),
            ("Cache-Control", "no-store, must-revalidate, no-cache"),
            ("x-xbl-contract-version", contract),
        ];
        http.send("POST", url, &headers, Some(body.as_bytes()))
    }

    fn token(&self, http: &Http, url: &str, contract: &str, body: Value) -> Net<String> {
        let a = self.post(http, url, contract, &body)?;
        if a.status != 200 {
            return Err(Fail::new(format!("Xbox Live odmówił logowania ({}{})", a.status, if a.xerr.is_empty() { String::new() } else { format!(", {}", a.xerr) })));
        }
        Ok(text(&a.body, "/Token")?.to_owned())
    }
}

fn random_uuid() -> String {
    let mut b = [0; 16];
    SystemRandom::new().fill(&mut b).expect("losowe bajty");
    crate::proto::hex(u128::from_be_bytes(b) & !(0xf000 << 64 | 0xc000 << 48) | 0x4000 << 64 | 0x8000 << 48)
}

fn tokens(http: &Http, live: &Value) -> Net<(String, Session)> {
    const AUTH: &str = "http://auth.xboxlive.com";
    let ticket = format!("t={}", text(live, "/access_token")?);
    let key = text(live, "/refresh_token")?.to_owned();
    let s = Signer::new();
    let user = s.token(http, "https://user.auth.xboxlive.com/user/authenticate", "2", json!({
        "RelyingParty": AUTH, "TokenType": "JWT",
        "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": ticket }
    }))?;
    let device = s.token(http, "https://device.auth.xboxlive.com/device/authenticate", "1", json!({
        "RelyingParty": AUTH, "TokenType": "JWT",
        "Properties": {
            "AuthMethod": "ProofOfPossession", "Id": format!("{{{}}}", random_uuid()), "DeviceType": "Nintendo",
            "SerialNumber": format!("{{{}}}", random_uuid()), "Version": "0.0.0", "ProofKey": s.jwk
        }
    }))?;
    let title = s.token(http, "https://title.auth.xboxlive.com/title/authenticate", "1", json!({
        "RelyingParty": AUTH, "TokenType": "JWT",
        "Properties": { "AuthMethod": "RPS", "DeviceToken": device, "RpsTicket": ticket, "SiteName": "user.auth.xboxlive.com", "ProofKey": s.jwk }
    }))?;
    let xsts = s.post(http, "https://xsts.auth.xboxlive.com/xsts/authorize", "1", &json!({
        "RelyingParty": JAVA, "TokenType": "JWT",
        "Properties": { "UserTokens": [user], "DeviceToken": device, "TitleToken": title, "ProofKey": s.jwk, "SandboxId": "RETAIL" }
    }))?;
    if xsts.status != 200 {
        return Err(match xsts.body["XErr"].as_i64().unwrap_or(0) {
            2148916227 => Fail::fatal("To konto jest zbanowane na Xbox Live"),
            2148916229 | 2148916238 => Fail::fatal("To konto dziecka: rodzic musi dodać je do rodziny Microsoft i pozwolić na grę online"),
            2148916233 => Fail::fatal("To konto nie ma jeszcze profilu Xbox. Załóż go na xbox.com i spróbuj ponownie"),
            2148916234 => Fail::fatal("Zaloguj się raz na xbox.com i zaakceptuj regulamin, potem spróbuj ponownie"),
            2148916235 => Fail::fatal("Xbox Live nie działa w kraju tego konta albo tego proxy"),
            2148916236 | 2148916237 => Fail::fatal("Microsoft wymaga potwierdzenia wieku na tym koncie"),
            n => Fail::new(format!("Xbox Live odmówił logowania ({}, {n})", xsts.status)),
        });
    }
    let identity = format!("XBL3.0 x={};{}", text(&xsts.body, "/DisplayClaims/xui/0/uhs")?, text(&xsts.body, "/Token")?);
    let body = json!({ "identityToken": identity }).to_string();
    let json = ("Content-Type", "application/json");
    let mc = http.send("POST", "https://api.minecraftservices.com/authentication/login_with_xbox", &[json], Some(body.as_bytes()))?;
    if mc.status != 200 {
        return Err(Fail::new(format!("Minecraft odmówił logowania ({}). Spróbuj za kilka minut", mc.status)));
    }
    let token = text(&mc.body, "/access_token")?.to_owned();
    let bearer = format!("Bearer {token}");
    let me = http.send("GET", "https://api.minecraftservices.com/minecraft/profile", &[("Authorization", &bearer)], None)?;
    if me.status == 404 {
        return Err(Fail::fatal("To konto Microsoft nie ma kupionego Minecrafta Java albo nie ma jeszcze ustawionego nicku"));
    }
    if me.status != 200 {
        return Err(Fail::new(format!("Nie można odczytać profilu Minecrafta ({})", me.status)));
    }
    let uuid = u128::from_str_radix(text(&me.body, "/id")?, 16).map_err(|_| Fail::new("Zły identyfikator konta"))?;
    let lasts = mc.body["expires_in"].as_u64().unwrap_or(3600).max(600) - 300;
    let until = Instant::now() + Duration::from_secs(lasts);
    Ok((key, Session { token, uuid, name: text(&me.body, "/name")?.to_owned(), until }))
}

/// Minecraft zapisuje skrot SHA-1 jako liczbe ze znakiem.
fn server_hash(parts: &[&[u8]]) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    parts.iter().for_each(|p| ctx.update(p));
    let mut h: [u8; 20] = ctx.finish().as_ref().try_into().expect("sha1");
    let negative = h[0] & 0x80 != 0;
    if negative {
        let mut carry = true;
        for b in h.iter_mut().rev() {
            *b = !*b;
            if carry {
                (*b, carry) = b.overflowing_add(1);
            }
        }
    }
    let hex: String = h.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}{}", if negative { "-" } else { "" }, hex.trim_start_matches('0'))
}

/// Klucz polaczenia i odpowiedzi dla serwera: (klucz, zaszyfrowany klucz, zaszyfrowany znacznik).
pub type Shared = ([u8; 16], Vec<u8>, Vec<u8>);

/// Przygotowuje szyfrowanie, a dla konta premium zglasza wejscie na serwer (tym samym IP, co polaczenie).
pub fn join(http: &Http, session: Option<&Session>, server_id: &str, public: &[u8], verify: &[u8]) -> Net<Shared> {
    let bad = || Fail::new("Serwer przysłał zły klucz");
    let mut key = [0; 16];
    SystemRandom::new().fill(&mut key).map_err(|_| bad())?;
    if let Some(s) = session {
        let id = format!("{:032x}", s.uuid);
        let body = json!({ "accessToken": s.token, "selectedProfile": id, "serverId": server_hash(&[server_id.as_bytes(), &key, public]) });
        let headers = [("Content-Type", "application/json")];
        let url = "https://sessionserver.mojang.com/session/minecraft/join";
        let a = http.send("POST", url, &headers, Some(body.to_string().as_bytes()))?;
        match a.status {
            200 | 204 => {}
            401 | 403 => {
                return Err(match a.body["error"].as_str() {
                    Some("InsufficientPrivilegesException") => Fail::fatal("Konto Microsoft ma wyłączoną grę wieloosobową"),
                    Some("UserBannedException") => Fail::fatal("To konto jest zbanowane w grze wieloosobowej"),
                    _ => Fail::new("Minecraft nie przyjął logowania. Zaloguję się ponownie"),
                });
            }
            n => return Err(Fail::new(format!("Serwery logowania Minecrafta nie działają ({n})"))),
        }
    }
    let rsa = rsa::RsaPublicKey::from_public_key_der(public).map_err(|_| bad())?;
    let hide = |data: &[u8]| rsa.encrypt(&mut rsa::rand_core::OsRng, rsa::Pkcs1v15Encrypt, data).map_err(|_| bad());
    Ok((key, hide(&key)?, hide(verify)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skrot_serwera_jak_w_grze() {
        // Przyklady z opisu protokolu Minecrafta.
        assert_eq!(server_hash(&[b"Notch"]), "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48");
        assert_eq!(server_hash(&[b"jeb_"]), "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1");
        assert_eq!(server_hash(&[b"simon"]), "88e16a1019277b15d58faf0541e11910eb756f6");
    }
}
