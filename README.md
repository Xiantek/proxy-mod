# Proxy Mod (Fabric, Minecraft 1.21.11)

Łączy się z serwerami Minecraft przez proxy SOCKS5, SOCKS4 lub HTTP, więc serwer widzi IP proxy zamiast Twojego.

## Instalacja

1. Zainstaluj [Fabric Loader](https://fabricmc.net/use/installer/) dla Minecrafta 1.21.11.
2. Pobierz [`proxy-mod-1.3.1+1.21.11.jar`](download/proxy-mod-1.3.1%2B1.21.11.jar) i wrzuć go do folderu `.minecraft/mods`. Fabric API nie jest potrzebne.

## Użycie

1. Wejdź w **Tryb wieloosobowy** i kliknij **Proxy** w lewym górnym rogu.
2. Wpisz proxy i kliknij **Gotowe**. Mod sprawdzi, czy proxy odpowiada, i sam ustawi jego typ. Obsługiwane formaty:
   - `host:port`
   - `host:port:login:hasło`
   - `socks5://login:hasło@host:port` (także `socks4://` i `http://`)
3. **Testuj proxy** łączy się przez proxy z `checkip.amazonaws.com` i pokazuje IP, które widać z zewnątrz,
   oraz czas połączenia.

Zmiana działa od następnego połączenia z serwerem.

## Tryb lekki (kilka okien naraz)

**Tryb wieloosobowy**, przycisk **Tryb lekki** w prawym górnym rogu. Włącza się go osobno w każdej instancji gry.

- Obniża grafikę (m.in. zasięg 3, 30 FPS, bez chmur i cieni). Po wyłączeniu trybu wracają poprzednie ustawienia.
- Okno, którego nie używasz, odświeża obraz raz na sekundę, a zminimalizowane raz na 10 sekund. Gra w nim działa dalej
  w normalnym tempie i nie otwiera sama menu.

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

Program na Windows, w którym gra naraz dowolnie dużo kont 1.21.11 bez okna gry. Każde konto może mieć własne proxy
albo żadnego, może być non-premium (sam nick) albo premium (logowanie Microsoft). Konto można w każdej chwili otworzyć
jako zwykłego Minecrafta, a po zamknięciu okna gra dalej w tle. Ma wbudowane kopanie rud według zasad moda AutoMiner
2.7.4.

### Uruchomienie

1. Pobierz [`Konta.exe`](download/Konta.exe) i kliknij go dwa razy. Nic się nie instaluje. Gdy Windows ostrzega przed
   nieznanym programem: **Więcej informacji**, potem **Uruchom mimo to**.
2. **Dodaj konto**: wybierz non-premium albo premium, wpisz serwer i ewentualnie proxy.
3. **Uruchom**. Żeby grać samemu, raz zapamiętaj swoją grę w **Ustawieniach programu**, a potem przy koncie klikaj
   **Otwórz w Minecrafcie**.

Kopanie: daj kontu kilof (najlepiej z Wydajnością) i jedzenie do paska, ustaw postać w miejscu, gdzie ma zacząć, i włącz
**Kopanie** w podglądzie konta. W zakładce **Kopanie** ustawiasz:

- **Co kopać**: kafelki 12 rud i własne bloki. Konto wykopuje całe żyły i zbiera to, co wypadnie.
- **Na jakiej kratce (wysokość Y)**: najlepsza dla zaznaczonych rud, dowolna kliknięta na pasku albo ta, na której stoi
  postać. Na wybraną wysokość konto schodzi lub wchodzi po schodkach.
- **Jedzenie i naprawa**: konto samo je i naprawia kilof komendą `/repair`.
- **Pełny ekwipunek**: śmieci idą do `/sell` i `/kosz`, a zaznaczone rudy do skrzynki w bazie. Konto idzie
  do domu numer 3 z menu `/home`, odkłada rudy i wraca do domu numer 5. Numery można zmienić, a zamiast domu użyć komendy.
- **Powrót do kopalni**: na początku kopania konto zapisuje kopalnię w domu numer 5 (`/sethome`) i wraca tam także po śmierci.
- **Skrzynka na rudy**: otwórz konto w Minecrafcie, wyceluj w skrzynkę i kliknij **Zaznacz skrzynkę, na którą patrzę**.
- **Ochrona**: konto wychodzi z serwera, gdy zbliży się obcy gracz albo ma mało życia. Inne konta z programu się nie liczą.

Konto omija lawę, wodę i przepaście, a przy granicy sektora i na cudzym terenie zawraca. Gdy kopalni nie udało się
zapisać, a konto stoi od niej daleko, czeka na Ciebie.

Te same ustawienia dla wielu kont: w **Przeglądzie** zaznacz konta w tabeli i kliknij **Ustawienia kopania dla
zaznaczonych**.

**Przegląd** pokazuje wszystkie konta naraz: rudy na godzinę, zebrane sztuki, wykopane bloki rud, stosy odłożone w bazie
i czas kopania z ostatniej godziny, 6 godzin, doby albo tygodnia, razem albo dla jednej rudy. Na wykresie każde konto ma
swoją linię (naraz do 8 kont, wybierasz je kolorowymi kółkami w tabeli). To samo dla jednego konta jest w jego zakładce
**Statystyki**. Statystyki zostają po zamknięciu programu, w `%APPDATA%\Konta Minecraft\kopanie.json`.

### Co warto wiedzieć

- Gdy serwer pokaże captchę, konto dostaje pomarańczową kropkę i napis **Wymagana captcha**, a kopanie czeka. Program jej nie
  rozwiązuje: kliknij **Otwórz w Minecrafcie** i przejdź ją, a po zamknięciu gry konto wróci do pracy.
- Gdy serwer wyrzuci konto z powodu weryfikacji, konto nie próbuje w kółko. Przejdź ją sam w zwykłym Minecrafcie i dopiero
  wtedy kliknij **Uruchom**.
- **Obraz z konta** jest w jego podglądzie i odświeża się co 10 sekund. **Otwórz w małym okienku** daje osobne okno na
  wierzchu, także dla kilku kont naraz. Program rysuje go sam z danych serwera, więc nie widać stworków ani efektów gry.
  Tekstury bierze z Twojego Minecrafta 1.21.11, a gdy go nie znajdzie, używa zwykłych kolorów.
- **Kopiuj logi** w podglądzie konta kopiuje dziennik bez hasła i adresu proxy.
- Program sam szuka nowej wersji: przy włączeniu i co godzinę. Pobraną uruchamia od razu, jeśli żadne konto nie działa,
  a w innym razie pokazuje przycisk **Uruchom nową wersję**. Można to wyłączyć w **Ustawieniach programu**.
- Przy pierwszym uruchomieniu na pulpicie pojawia się skrót. Gdy przeniesiesz `Konta.exe`, uruchom go raz z nowego
  miejsca, a skrót sam się poprawi.
- Gdy proxy nie działa, konto się nie łączy. Nigdy nie wchodzi wtedy ze zwykłym IP.
- **Hasło na serwerze** (tylko non-premium): konto samo wpisuje je w okienku „Logowanie” albo komendą `/login`.
- **Tryb do wybrania w lobby**: konto próbuje do skutku, także po wyrzuceniu do lobby. Gdy było już w lobby, pod polem jest lista trybów z menu serwera i wystarczy kliknąć właściwy. Jeśli serwer po wyborze trybu otwiera drugie menu, wybierz pozycję ze strzałką, np. `EARTH SMP → Kanał 1`.
- Przy kilku kontach premium „Kopiuj kod i wybierz konto” otwiera prywatne okno przeglądarki. Zamknij je przed
  dodaniem następnego konta.
- Konto premium loguje się i zgłasza wejście na serwer przez swoje proxy, więc działa też na serwerach
  z `prevent-proxy-connections=true`, o ile proxy ma jedno stałe IP.
- Wiadomości na czacie nie są podpisane. Serwer z `enforce-secure-profile=true` może je odrzucać, komendy działają.
- Hasła, proxy i klucze logowania są w `%APPDATA%\Konta Minecraft\konta.json`, zaszyfrowane przez Windows.
- Serwer może zakazywać kilku kont albo botów i za to banować. Sprawdź regulamin.

### Budowanie

```
cd konta
cargo test
cargo build --release    # target/release/Konta
```

Wersja na Windows z Linuksa: `cargo build --release --target x86_64-pc-windows-gnu` (potrzebny `mingw-w64`).

Wydanie nowej wersji: zmień numer w `Cargo.toml` i uruchom `tools/wydanie.sh`. Skrypt kładzie w `download/` program i
`wersja.json`. Programy użytkowników czytają oba pliki z domyślnej gałęzi, więc repozytorium musi być publiczne.

## AutoMiner (osobny mod, Fabric 1.21.11)

Sam kopie tunele i żyły rud w zwykłym Minecrafcie. Kod jest w folderze `autominer`.

### Instalacja

1. Zainstaluj [Fabric Loader](https://fabricmc.net/use/installer/) i [Fabric API](https://modrinth.com/mod/fabric-api)
   dla Minecrafta 1.21.11.
2. Pobierz [`autominer-3.6.8+1.21.11.jar`](download/autominer-3.6.8%2B1.21.11.jar) do folderu `.minecraft/mods`.
   Starszą wersję AutoMinera usuń z tego folderu. Ustawienia zostaną.

### Użycie

- Z lewej strony okna jest przekrój kopalni. Rudy zaznaczasz kliknięciem w skale, a tunel przeciągasz na wybraną wysokość.
- **M** otwiera okno moda, **K** włącza i wyłącza kopanie. Klawisze zmienisz w sterowaniu gry.
- Gdy uzbiera 15 stosów rud albo skończy się miejsce, mod zapisuje kopalnię jako dom numer 5 przez `/sethome`, idzie na dom numer 3, odkłada
  rudy do skrzynki i wraca na dom numer 5. Numery i liczbę stosów zmienisz
  w zakładce **Baza**.
- Skrzynkę zaznaczysz tak: stań przy niej, patrz na nią, naciśnij **M**, a w zakładce **Baza** kliknij
  **Zaznacz tę, na którą patrzę**. Dom numer 3 zapisz wcześniej sam, stojąc obok niej.
- Mod kopie najpierw rudę, do której ma najbliżej, i zbiera urobek, zanim pójdzie dalej.
- Najlepsze ustawienia pod urobek włączają się same. Gdy coś zmienisz, przywróci je przycisk **Ustaw** w zakładce
  **Praca**. Nie rusza on rud, domów, skrzynki ani zasad wychodzenia z serwera.
- Sposób kopania dobiera się do Efficiency kilofa (progi 6 i 10). Mod kopie tak szybko, jak pozwala gra, i widzi rudy
  do 10 bloków w bok.
- Przez przepaść i nad lawą buduje most z kamienia. Rudę przy wodzie wykopuje i zatyka dziurę, a przy lawie omija.
- Ścianę sektora (bariery, bedrock, szkło, beton, wełna, obsydian) mod rozpoznaje sam: nie kopie w niej i odchodzi.
  Gdy serwer używa innego bloku, popatrz na niego i w zakładce **Ochrona** kliknij **Wskaż ten, na który patrzę**.
- Wszystko, czego nie zaznaczysz, także inne rudy, idzie do `/sell`. To, czego serwer nie kupi, trafia do `/kosz`.
  Jeden stos kamienia zostaje na mosty.
- W kopalni mod broni się przed groźnymi mobami: walczy, ucieka przed wybuchem, a w tunelu zastawia się kamieniem.
  Ścian, za którymi stoi creeper, nie przebija. Gdy nie ma ratunku, wychodzi z serwera. Działa to tylko podczas kopania.
- Po śmierci mod wraca na dom numer 5, czyli w miejsce sprzed ostatniego kursu. Przed pierwszym kursem ten dom nie
  jest zapisany, więc wtedy przestaje kopać. Tak samo, gdy powrót się nie uda.
- Mod nie rozwiązuje captchy.

### Budowanie

`./gradlew build` w folderze `autominer` (Java 21).
