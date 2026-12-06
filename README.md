# Galactic 4X

MoO2-inspirierter 4X-Weltraumstrategie-Prototyp (Rust + macroquad, WASM-faehig).

## Struktur

```
src/main.rs   – dünner Einstieg (#[macroquad::main]), ruft galactic_4x::run() auf
src/lib.rs    – Spielschleife, Galaxiekarte, Kolonie-Panel, Tech-Baum, Kampf-Screen,
                Sieg-/Niederlage-Logik (GameState)
src/models.rs – Kern-Datenmodelle (Systeme, Planeten, Flotten, Kolonien, Technologie)
src/galaxy.rs – Galaxie-Generierung + Hyperraum-Verbindungen
src/rng.rs    – game-eigener SmallRng-Wrapper (ohne getrandom/wasm-bindgen)
src/ui.rs     – MoO2-artiges UI-Theme (Stahlblau + Gold, Bevel-Panels, Knoepfe)
src/combat.rs – Taktikkampf-Zustand (12x8-Gitter, Initiative, Bewegungs-/Waffen-Regeln)
web/          – Browser-Deployment (index.html + mq_js_bundle.js + galactic-4x.wasm)
scripts/      – build-web.sh (Deployment-Build)
```

## Bauen & Ausführen

```bash
# Native Ausführung (Fenster)
cargo run

# Native Tests (Logik: Galaxie, Kampf, Kolonie, Outcome)
cargo test

# Browser-Build + Deployment-Verzeichnis (web/)
./scripts/build-web.sh
# oder: cargo build --target wasm32-unknown-unknown --release

# Lokal servieren
cd web && python3 -m http.server 8080
# -> http://127.0.0.1:8080/
```

Der Browser-Build nutzt macroquads offizielle Web-Verteilung: der Binary-WASM
(`target/wasm32-unknown-unknown/release/galactic-4x.wasm`) wird von `web/index.html`
über das (vendorierte) `mq_js_bundle.js` geladen. Kein wasm-pack/wasm-bindgen nötig.

## Spielstand

- Galaxiekarte: 16–20 Systeme, Zufallsnamen, Sternfarben (Gelb/Rot/Blau/Weiss), 1–3 Planeten pro System (Biome, Groesse, Mineralienreichtum); Nicht-Startsysteme sind neutral (grauer Ring)
- Hyperraum-Verbindungen (2 naechste Nachbarn pro System)
- System-Klicks -> Detail-Panel; eigene Systeme oeffnen das Kolonie-Panel; Infopanel (Herrscher, Stern, Planeten) bei Auswahl
- Kolonie-Panel: Bevoelkerungsaufteilung (Nahrung/Industrie/Forschung) mit +/- Buttons, Bau-Warteschlange (Max. 5, Fortschrittsbalken), Einkommen (BC/RP)
- Planeten-Verbesserungen: Automatische Fabrik, Forschungslabor, Sensorarray (beleeuchtet das Systemgebiet), Bodenbatterie (+15 Schilde fuer die Verteidigung im Kampf), Handelszentrum (+8 BC/Runde), Geheimdienst (deckt pro Runde ein unbekanntes System auf); jedes Gebaeude nur einmal gebaut
- Planeten-Spezialisierung: Biome (Terranisch/Ozean/Wueste/Vulkanisch), Reichtum (+15/30% Credits) und Groesse (+1/+3 BC) des Heimatplaneten wirken auf das Einkommen
- Bevoelkerungswachstum: Kolonien wachsen, wenn Nahrung >= 2; das Limit haengt von der Planetengroesse ab (Klein 12 / Mittel 16 / Gross 22)
- Drei KI-Fraktionen (KI + KI 2 + KI 3, eigene Farben): Jede hat Kolonie, Credits-/RP-Pool und Sensorwissen; die Galaxie hat 16-20 Systeme; baut Schiffe/Gebaeude nach (Kolonieschiff, Schlachtschiff, Handelszentrum, Bodenbatterie, Kreuzer, Bomber, Zerstoerer, Jaeger, Scout) und forscht selbst (Antrieb, Industrie); die Fraktionen kaempfen auch gegeneinander (KI-vs-KI-Kampf wird automatisch abgewickelt); Eroberung zerstoert die gegnerische Kolonie im System
- Technologiebaum (Top-Bar-Button): 4 Kategorien x 2 Stufen (Antrieb, Waffen, Industrie, Panzerung), RP-basiert; Panzerung gibt +10% Huelle pro Stufe im Taktikkampf
- Flotten-Bewegung: Flotte anklicken -> System anklicken; unterwegs: gestrichelte Route; Ankunft bei gegnerischem System löst Kampf aus
- Fog of War (beide Seiten): Unbekannte Systeme erscheinen als „?“; Startsystem + direkte Nachbarn sind anfangs bekannt. Ankünfte beleuchten das Zielsystem – Scouts mit erhoehter Sensorreichweite (0.32) statt lokal (0.14). Feindflotten werden nur an bekannten Standorten gezeichnet; die KI greift nur uber ihre eigenen Sensoren bekannte Spielersysteme an (kein Cheaten)
- Kolonisation: Ein Kolonieschiff in einem neutralen System lassen -> neue Kolonie (Schiff wird verbraucht); ohne Kolonieschiff bleibt das System frei
- Schiffsklassen: Scout, Kolonieschiff, Zerstoerer, Kreuzer (schnell, Bewegung 2), Schlachtschiff (schwer), Bomber (ignoriert Schilde, kein AOE), Jaeger (billig, schnell, Initiative 9)
- Taktikkampf: 12x8-Gitter, Initiative-Reihenfolge, Bewegung + Feuer pro Zug (Laser: Schilde absorbieren zuerst; Raketen: AOE + durchdringen Schilde; Bomber: immer direktes Hull), Ruezug-Option, prozedurale Schiff-Sprites, Treffer-Blitz, Explosions-Ringe, Sieg -> System erobern + Kolonie anlegen
- Planetenverteidigung: Bewohnte Systeme ohne Verteidigungsflotte stellen eine Garnison (1 Zerstoerer, mit Bodenbatterie 2) - keine kampflose Eroberung
- KI-Zug: Flotten mit Kolonieschiff kolonisieren das naechste neutrale System; andere Flotten greifen das naechste *bekannte* Spielersystem an
- Sieg-/Niederlage-Bedingung: Sieg wenn der Spieler die gesamte Galaxie (inkl. neutraler Systeme) besitzt, Niederlage wenn alle Spielersysteme verloren
- Neustart: "Neues Spiel"-Button im Ergebnis-Screen oder Taste `R`
- Handelsrouten: +2 BC pro Sternbahnverbindung zu einem eigenen System (vernetzte Oekonomie)
- Zufalls-Ereignisse (40% pro Runde): Piratenueberfall (-10 BC), wissenschaftlicher Durchbruch (+15 RP), Handelskarawane (+20 BC), Asteroidenabbau (+10 BC/+5 RP), Monster-Invasion (zerstoert Gebaeude/Bevoelkerung, abgewehrt durch Bodenbatterie oder Flotte im System); Ereignisse werden zusaetzlich als Banner angezeigt (Klick schliesst es)
- Diplomatie (Top-Bar-Button oder `D`): Nichtangriffspakt (80 BC, 20 Runden - die KI greift dann keine Spielersysteme mehr an) und Handelsabkommen (120 BC, +15% Einkommen); die KI lehnt Pakte ab, wenn sie ueberlegen ist
- Hotkeys: `E`/`Leertaste`/`Enter` = Runde beenden, `T` = Technologie, `D` = Diplomatie, `Tab` = naechste eigene Kolonie, `ESC` = Auswahlheben, `F5`/`F9` = Speichern/Laden (nativ)
- UI: MoO2-inspiriertes Theme – Stahlblaue Bevel-Panels, goldene Akzente, erhoehte Knoepfe, Nebelfelder + funkelnde Sterne + Planeten-Lichtreflexe auf der Karte (alles prozedural, keine Assets)

## Tests

`cargo test` prueft Galaxie-Generierung (Anzahlen, eindeutige Namen, Verbindungen),
Kampf-Mechanik (Aktivierung, Ergebnis, Shield-/Hull-Absorption, Bodenbatterie),
Kolonie-Regeln (Balance, Bau-Warteschlange, Technologie-Levels, Handelszentrum),
Flotten-Transit-Positionen, Fog of War (beide Seiten), Sieg-/Niederlage-Bedingungen,
KI-Verhalten (Forschen, Bauprioritaeten, Zielwahl) und den End-Turn-Zyklus.

## Hinweise

- Der Zufalls-Seed variiert pro Session (Wanduhr), sodass jede Partie ein
  neues Galaxie-Layout hat. In Tests wird ein fester Default-Seed verwendet.
- Das Web-Deployment benötigt einen HTTP-Server (z. B. `python3 -m http.server`),
  da der Browser die `.wasm`-Datei laden muss.
