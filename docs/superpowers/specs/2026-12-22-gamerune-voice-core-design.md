# GameRune: návrh a plán první verze

## Context

README popisuje hlasovou aplikaci pro partu kamarádů: lehčí, rychlejší a zábavnější než Discord. Windows s instalátorem, Rust, spojení krátkým kódem `XXX.XX`, šifrování, později telefon. Repo je prázdné (jen README, zatím necommitnutý obsah).

Celek je několik projektů. První verze je **hlasové jádro**, které si parta nainstaluje a vyzkouší. Zbytek přijde po etapách.

**Rozhodl jsi:**
- relay: veřejné iroh
- telefon: webová stránka (až po jádru)
- rozhraní: egui, žádný webview
- vzhled: moderní, přehledný, funkčně jako Discord, jinak uspořádaný, jen s nádechem terminálu
- angličtina výchozí, čeština v nastavení

**Nechceš:** vzhled CMD, generický „AI“ design, těžkou aplikaci.

## Zvolený přístup

| Možnost | Proč ano / ne |
|---|---|
| **egui + Rust jádro** | Vybráno. Bez webview, malá spotřeba. Moderní vzhled vyžaduje vlastní styl a widgety. |
| Tauri | Sdílelo by UI s telefonem, ale je to webview. |
| ratatui | Obrázky a animace jen omezeně. |

Stack: `iroh` 1.7 (P2P, QUIC, relay), `eframe` 0.38, `cpal` (zvuk), Opus, `rubato` (převzorkování), `nnnoiseless` (potlačení šumu).

## Návrhy, které upřesňují README

1. **Kód hostitele najde, ale neověří.** Kombinací je jen 100 000. Při prvním spojení proto obě strany vidí stejné 4 symboly a hostitel člověka v lobby schválí. Potom si zařízení pamatují své klíče a kód už nepotřebují.
2. **Šifruje se vše.** QUIC jinak neumí a náklad je zanedbatelný. **Private** místnost navíc šifruje hlas i text klíčem členů, takže obsah nepřečte ani hostitel, který v místnosti není.
3. **16znakový klíč:** nahradí ho náhodný 256bitový klíč. Kód vstupuje jen do kontextu handshaku, klíč se z něj neodvozuje.
4. **Tajná slova:** ve zdrojáku budou jen hashe přechodů. Skryje je to před čtením zdrojáku i binárky, ne před reverzním inženýrem.
5. **README před prvním commitem:** obsahuje slova čitelně. Zadání přesunu do `docs/brief.md` bez slov, README bude anglický popis aplikace. Slova pro testy budou v souboru mimo git; nesmí být ani v testech, ani v commit zprávách.

## Architektura

```
crates/proto   zprávy, kódy, automat tajných slov, handshake, klíče místností (bez I/O, půjde do WASM)
crates/net     iroh, hledání podle kódu, hostitel, klient, důvěryhodná zařízení
crates/audio   mikrofon, Opus, jitter buffer, mixér, detekce řeči
crates/app     egui okno, EN/CS, nastavení, push-to-talk
```

**Hledání podle kódu**
- Z kódu se odvodí klíč pomocného „vyhledávacího“ iroh endpointu. Hostitel ho spustí vedle svého skutečného endpointu.
- Připojující se zeptá přes všechny nastavené relay najednou. Použije první platnou odpověď a dostane skutečnou adresu hostitele.
- Stejný dotaz zjistí obsazenost. Náhodný kód se při kolizi tiše vygeneruje znovu, vlastní obsazený se odmítne.
- Relay obslouží pro jedno ID jen poslední připojený endpoint. Cizí člověk tak může kód převzít. Hostitel proto pravidelně ověřuje, že na svůj kód odpovídá on. Běžící hovory to nenaruší, protože jedou přes skutečný endpoint.
- Hostitel omezuje počet a tempo žádostí o vstup.

**Relace**
- Hostitel přeposílá hlas a text ostatním; cíl je 10 lidí. Přímé spojení má přednost, relay je záloha.
- Relay určuje hostitel a všichni se drží stejného. Při výpadku hostitel přejde na jiný a klienti se znovu připojí.
- Hlas: 48 kHz mono, rámce 20 ms, Opus s FEC, QUIC datagramy. Text a řízení: spolehlivé streamy.
- Klíč Private místnosti se vymění při každém odchodu člena.

**Data** jsou v `%APPDATA%\GameRune`. Soukromý klíč zařízení chrání Windows DPAPI.

**Překlady** jsou tabulka kontrolovaná kompilátorem: chybějící český text je chyba překladu.

## Vzhled

Proti Discordu: servery jsou karty nahoře, lidé sedí přímo ve svých místnostech (žádný zvláštní seznam členů) a ovládání hlasu je v dolní liště.

```
 GameRune   [Friday squad]  [Movie night]     +            143.54  copy
┌───────────────────────┬──────────────────────────────────────────────┐
│ Lobby               1 │  Squad                                       │
│    eva    wants in    │                                              │
│                       │  dan   20:14   jdem?                         │
│ Squad               2 │  sam   20:15   minutka                       │
│  █ sam                │                                              │
│  ▏ dan                │                                              │
│                       │                                              │
│ Music               0 │                                              │
│ Silent              0 │  Message Squad, or / for commands            │
├───────────────────────┴──────────────────────────────────────────────┤
│ Mute   Deafen   Push to talk: V          Direct, 18 ms        Leave  │
└──────────────────────────────────────────────────────────────────────┘
```

- **Hlavní motiv: blokový kurzor.** Vedle jména se rozsvítí a roste podle hlasitosti řeči. To je nádech terminálu; zbytek je klidné moderní rozhraní.
- **Barvy:** Basalt `#23262E`, Slate `#2D313B`, Chalk `#E6E4DC`, Lichen `#8E9A8B`, Amber `#F2B544` (jen řeč a fokus), Cinnabar `#E0604C` (ztlumení, odchod). Jantar odkazuje na staré monitory; vynechává zelenou na černé i barvu Discordu.
- **Písmo:** Atkinson Hyperlegible Next, její Mono verze jen pro kódy a příkazy. Ověřím českou diakritiku.
- **Pohyb:** jediná výrazná animace je spojení polí u tajného slova (tečka zmizí, pole splynou). Respektuje omezení animací ve Windows.
- Vše jde ovládat klávesnicí, fokus je viditelný.

**Pole kódu:** přijímá číslice a povolené první velké písmeno. Po něm jen správné další písmeno, ostatní klávesy ignoruje. Backspace na začátek pole zase rozdělí. Vložení ze schránky projde jen pro platný tvar `XXX.XX`.

## Etapy

### 0. Pokusy (na zahození)
1. Hledání podle kódu mezi dvěma procesy přes veřejné relay, včetně více relay a dvou hostitelů na stejném kódu. **Když neprojde:** adresa hostitele se zveřejní jako podepsaný pkarr záznam pod klíčem z kódu.
2. Hlas mezi dvěma procesy: změřit zpoždění a vybrat Opus knihovnu. Přednost má čistý Rust kvůli pozdějšímu webu, jinak libopus (CMake je ve Visual Studio Build Tools).
3. Pole kódu s animací a hlavní okno v egui. Pošlu screenshot k posouzení, než postavím zbytek UI.

### 1. Hlasové jádro (první verze)
1. README, `.gitignore`, workspace.
2. `proto`: kódy, automat slov, handshake se 4 symboly, klíče místností.
3. `net`: hostování, obsazenost, připojení, lobby, schválení, uložená zařízení, reconnect a změna relay.
4. `audio`: zařízení, Opus, jitter buffer, mixér, potlačení šumu, detekce řeči.
5. `app`: hlavní okno, místnosti (pojmenování, režimy voice / silent / private), textový chat, výběr zařízení, EN/CS.
6. Globální push-to-talk přes Raw Input, bez hooků do hry. Klávesu dostane i hra.
7. Instalátor NSIS přes `cargo-packager`, pro uživatele bez práv správce, s odinstalací. Podporu instalace bez správce ověřím; záloha je Inno Setup.

Instalátor nebude podepsaný, takže Windows SmartScreen ukáže varování. Podpis vyžaduje placený certifikát.

### Další etapy (každá dostane vlastní krátký návrh)
2. **Zvuky:** soundboard se sdílením a zkratkami, vstupní zvuky, měnič hlasu, obrázky v chatu, detekce hry.
3. **Hudba:** režim music, synchronizovaný playlist, navázání po návratu, poziční zvuk, instant replay (viditelný pro všechny, každý může odmítnout).
4. **Převzetí hostování:** stažená data a dotaz „Chcete tento server spustit?“.
5. **Telefon:** webová stránka s jádrem ve WASM. Jede přes relay i na stejné Wi-Fi a potřebuje HTTPS hosting.
6. **Večer s partou:** ready check, kostky a losování, lokální statistiky večera.

Terminálové minihry jsi nevybral, v plánu nejsou.

## Postup po schválení

1. Návrh uložím do `docs/superpowers/specs/2026-12-22-gamerune-voice-core-design.md`.
2. Provedu pokusy z etapy 0 a ukážu výsledky a screenshot.
3. Skillem `writing-plans` rozepíšu etapu 1 na malé kroky, implementace přes testy (`test-driven-development`).
4. Schválením souhlasíš se stažením Rust crates, písma a nástroje pro instalátor. Commit a push udělám jen na tvůj pokyn.

## Ověření

- **Jednotkové testy:** pole kódu (každá povolená i zakázaná klávesa), handshake včetně podvrženého prostředníka, výměna klíče po odchodu, jitter buffer se ztrátou a přeházenými pakety.
- **Dva a více procesů:** hostitel a klienti bez okna přes skutečné relay: připojení, obsazený kód, odmítnutí v lobby, výpadek relay, uložené zařízení bez kódu.
- **Private:** hostitel mimo místnost nedokáže dešifrovat zachycené rámce.
- **Tajná slova:** hledání v repu i v release `.exe` (UTF-8 i UTF-16) nic nenajde.
- **Kvalita:** `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`.
- **Aplikace:** spustit dvě okna, projít hostování, připojení, chat a přepnutí do češtiny, zkontrolovat screenshoty.
- **Výkon:** změřit RAM, CPU a zpoždění hlasu při hovoru; čísla uvedu tak, jak vyjdou.
- **Instalátor:** instalace, spuštění a odinstalace na tomto PC.
- **Potřebuji tebe:** skutečný hovor s kamarádem na jiné síti a push-to-talk ve hře. To odsud neověřím.
