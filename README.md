# Proxy Mod (Fabric, Minecraft 1.21.11)

Łączy się z serwerami Minecraft przez proxy SOCKS5, SOCKS4 lub HTTP, więc serwer widzi IP proxy zamiast Twojego.

## Instalacja

1. Zainstaluj [Fabric Loader](https://fabricmc.net/use/installer/) dla Minecrafta 1.21.11.
2. Pobierz [`proxy-mod-1.2.0+1.21.11.jar`](download/proxy-mod-1.2.0%2B1.21.11.jar) i wrzuć go do folderu `.minecraft/mods`. Fabric API nie jest potrzebne.

## Użycie

1. Wejdź w **Tryb wieloosobowy** i kliknij **Proxy** w lewym górnym rogu.
2. Wpisz proxy i kliknij **Gotowe**. Mod sprawdzi, czy proxy odpowiada, i sam ustawi jego typ. Obsługiwane formaty:
   - `host:port`
   - `host:port:login:hasło`
   - `socks5://login:hasło@host:port` (także `socks4://` i `http://`)
3. **Testuj proxy** łączy się przez proxy z `checkip.amazonaws.com` i pokazuje IP, które widać z zewnątrz,
   oraz czas połączenia.

Zmiana działa od następnego połączenia z serwerem.

## Co warto wiedzieć

- Gdy proxy nie działa, połączenie się nie udaje. Mod nigdy nie łączy się wtedy bezpośrednio,
  a gra pokazuje powód, np. zły login albo zablokowany port.
- Przez proxy idzie gra, lista serwerów i pobieranie paczek zasobów z serwera. Logowanie do Mojanga, skiny,
  Realms i zapytania DNS idą zwykłym łączem.
- Serwery z `prevent-proxy-connections=true` mogą odrzucić takie połączenie.
- Gdy plik ustawień jest uszkodzony, przycisk pokazuje **Proxy: BŁĄD**, a gra nie łączy się z serwerami, dopóki nie
  wpiszesz proxy jeszcze raz.
- Mody, które same łączą się z serwerem (np. Simple Voice Chat), omijają proxy i pokazują serwerowi Twoje IP.
- Na serwerach non-premium (`online-mode=false`) ruch gry nie jest szyfrowany, więc właściciel proxy może zobaczyć
  czat i hasło z `/login`. Używaj proxy, któremu ufasz.
- Serwery w sieci lokalnej są łączone bezpośrednio.
- Hasło jest zapisane zwykłym tekstem w `config/proxymod.json`. Nie udostępniaj tego pliku.

## Budowanie

`./gradlew build` (Java 21), wynik jest w `build/libs`.

## Konta Minecraft (osobna aplikacja)

W folderze [`konta/`](konta) jest osobny program na Windows: kilka kont 1.21.11 naraz bez okna gry, każde z własnym
proxy albo bez, z farmą jabłek według zasad moda Apple Bot (bkubiakdev, MIT). Konto można w każdej chwili otworzyć jako
zwykłego Minecrafta, a po zamknięciu okna gra dalej w tle. Instrukcja: [`konta/windows/CZYTAJ.txt`](konta/windows/CZYTAJ.txt).

```
cd konta
npm ci
npm test
npm run build    # dist/Konta-Minecraft.zip
```
