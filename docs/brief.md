Vytvoř pro mě hlasovou a komunikační aplikaci pro hraní s kamarády (něco jako lehčí, rychlejší a zábavnější alternativa k Discordu). Aplikace musí být primárně pro Windows včetně **funkčního instalátoru**, ideálně napsaná v **Rustu** (nebo v jiném stacku, pokud vyhodnotíš, že bude pro tento účel nejefektivnější). Zároveň přidej podporu **připojení z telefonu**, pokud jsou zařízení na stejné síti (LAN), i přes **síť veřejných relay uzlů**.

### Jazyk a lokalizace
- Primární jazyk celé aplikace i výchozího rozhraní je **angličtina**.
- V nastavení musí být přepínač jazyka, kde lze zvolit **češtinu** (včetně překladu hlášek, nabídek a stavů).

### 1. Připojení, kódy, relay síť a šifrování
- Spojení funguje P2P / hostovaným modelem: uživatel, který vygeneruje a předá kód, hostuje spojení.
- **Public relay síť a automatický failover:**
  - Komunikace má fungovat přes sadu veřejných relay serverů (s podporou lokálního LAN spojení pro telefony na stejné síti).
  - Relay uzlů bude více pro případ, že některý vypadne.
  - Při hledání/připojování aplikace vyšle dotaz do všech dostupných relay najednou a naváže spojení na tu nejrychlejší, která se ozve s daným klíčem.
  - Jakmile je server/konverzace otevřená, zprávy a provoz pro danou relaci zůstávají vázané na aktuálně aktivní (živé) relay, aby se všichni drželi na stejném uzlu.
- **Formát kódu pro pozvání/spojení:**
  - Standardně je to 5místný náhodný kód ve formátu `XXX.XX` (např. `143.54`, `254.75`), který si můžeme poslat přes jinou aplikaci nebo nadiktovat po telefonu.
  - V UI budou **dva textové boxy** – první pro `XXX` a druhý pro `XX`, oddělené permanentní tečkou (`.`).
  - **Omezení klávesnice:** V základu do polí fungují pouze číslice `0–9`. Žádné jiné klávesy se nepřijímají – jedinou výjimkou jsou tajné hostovací kódy popsané níže.
- **Zahájení hostování a kontrola obsazenosti:**
  - Při kliknutí na **„Zahájit konverzaci“** (resp. anglický ekvivalent v UI) si hostitel může vygenerovat náhodné číslo, nebo zadat vlastní.
  - Při automatickém generování aplikace ověří, zda už daný kód někde neběží (není *up*). Pokud ano, uživateli nic nehlásí a tiše vygeneruje jiný.
  - Při zadání vlastního kódu aplikace také ověří, zda je volný – pokud už je obsazený, nedovolí ho použít.
- **Skryté „secret host“ kódy (Easter egg / obfuskace):**
  - Kromě číselného formátu budou fungovat i 3 tajné klíče (jejich znění je záměrně jen mimo repozitář).
  - **Kritický požadavek na bezpečnost/čitelnost kódu:** Tato slova **nesmí** být v programu nikde uložená v čitelné podobě (žádný plaintext string). Rozkouskuj je, zakóduj nebo je kontroluj po jednotlivých znacích (např. přes hashe/bajty/stavový automat), aby je nikdo na první pohled neviděl při prohlížení zdrojového kódu nebo binárky.
  - **Mechanika zadávání (jak při připojování, tak při hostování):**
    - Do prvního pole (`XXX`) smí uživatel kromě číslic zmáčknout pouze počáteční **velké písmeno** jednoho z těchto tří slov.
    - Jakmile stiskne správné první písmeno, permanentní tečka zmizí a oba textové boxy se pomocí plynulé efektní animace propojí v jedno pole.
    - Poté vstup přijímá vždy **jen jedno jediné správné následující písmeno** pro rozpracované slovo. Všechny ostatní klávesy jsou v tu chvíli ignorovány.
    - Stejná mechanika platí i pro hostování, pokud chce uživatel založit roomku pod některým z těchto tajných slov.
- Při navázání spojení proběhne handshake a výměna šifrovacích klíčů: hostitel zašifruje delší (např. 16znakový) klíč tak, aby se v rámci protokolu/prezentace vázal na číselný formát `XXX.XX` (skutečná kryptografie musí být bezpečná a moderní, ne jen „bezpečnost skrze zaclonění“).
- Uložený handshake / důvěryhodné spojení zůstane v aplikaci uložené, takže když budou oba později online, mohou komunikaci zahájit rovnou.
- **Výkon vs. šifrování:** Celý návrh musí být bezpečný, ale zároveň maximálně optimalizovaný. U běžných hlasových kanálů nemusí být voice provoz šifrovaný (kvůli latenci/výkonu), pokud není kanál označený nebo nastavený jako **Private** – u privátních kanálů musí být provoz šifrovaný.

### 2. Offline záloha a převzetí hostování (failover)
- Klienti si stahují data/konfiguraci kanálu a sdílené soubory (včetně potřebných klíčů pro daný kanál).
- Pokud je původní hostitel offline, aplikace těm, kteří mají stažená data, zobrazí dotaz: **„Chcete tento server spustit? [Ano] [Ne]“** (v anglickém režimu odpovídající překlad).
- Pokud uživatel potvrdí, jeho klient převezme vysílání daného kanálu (včetně příslušného šifrovacího klíče) pro ostatní, kteří se chtějí připojit.

### 3. Rozhraní a místnosti
- Styl rozhraní: **CMD / terminálový / TUI-GUI** (rychlé, efektivní, přehledné – zohledni dostupné UI/GUI přístupy a zkratky).
- Správa hlasu a místností:
  - zahájení hovoru,
  - čekárna (lobby),
  - pojmenovatelné místnosti (rooms) s nastavením režimu: např. *silent* (žádný mikrofon) nebo *music*,
  - nastavení push-to-talk / tlačítek,
  - indikace, kdo právě mluví.
- Detekce her: automatické rozpoznání spuštěné hry (např. podle `.exe` / aktivního procesu) pro kontext ve voice místnosti.

### 4. Soundboard a sdílení
- Samostatný panel pro soundboardy: přidávání vlastních zvuků, sdílení/posílání soundboardů mezi uživateli, plně nastavitelné klávesové zkratky (keybinds) pro přehrávání.

### 5. Synchronizovaná hudba v místnosti
- Při zapnutí hudby se všem zúčastněným počítačům vytvoří lokální složka/soubor se skladbami.
- Když se někdo připojí dodatečně, ten, kdo je v místnosti nejdéle / jako první, mu streamuje/posílá aktuální pozici, aby byli všichni v synchronu.
- Když místnost úplně osiří, musí jít nastavit, zda se po návratu hudba spustí od začátku playlistu, nebo naváže na skladbu, která hrála naposledy před vypnutím.

### 6. Zprávy a multimédia
- Veřejné / skupinové textové zprávy pro více lidí.
- Možnost posílat ostatním obrázky.

### 7. Nápady navíc (pro výběr do plánu)
- Navrhni seznam „víc fun“ funkcí (nad rámec Discordu), ze kterých si vyberu do finálního plánu (např. herní eventy, reakce, mini-nástroje, audio efekty).
