# Mitgelieferte Beispielprojekte

Stand: 18.12.2026. Auftrag vom 15.12.2026: Die bisherigen Beispiele werden durch
drei neu entworfene Projekte ersetzt, die vollständig bis zur Fertigung durchgearbeitet
sind. Ältere Projekte der Nutzer bleiben unverändert.

## Ziel

Wer TronicCAD neu installiert, soll an fertigen Platinen sehen, wie Schaltplan,
Platine, 3D-Ansicht und Fertigungsdaten zusammenhängen, und sie als Startpunkt
für eigene Projekte nutzen können.

## Die drei Projekte

| Id | Name | Inhalt |
|---|---|---|
| `atmega328_isp` | ATmega328 Grundschaltung mit ISP | ATmega328P (DIP-28 im Sockel), 16-MHz-Quarz mit 2 × 22 pF, Reset mit 10 kΩ, Schutzdiode und Taster, Abblockkondensatoren, ISP-Stecker 2 × 3, Betriebs-LED, LED an PB5, alle Ports auf Buchsenleisten, 5 V über Schraubklemme, vier M3-Bohrungen |
| `ne555_wechselblinker` | NE555 Wechselblinker | NE555 als astabile Kippstufe (ca. 1,4 Hz), zwei LEDs blinken abwechselnd am Ausgang, Versorgung 5–15 V über Schraubklemme |
| `uno_kompatibel` | Uno-kompatibles Board (ATmega16U2) | Nachbau der offenen Uno-R3-Referenzschaltung: ATmega328P, ATmega16U2 als USB-Seriell-Wandler, 5-V- und 3,3-V-Regler, automatische Umschaltung USB/Hohlstecker, Polyfuse, Header im Uno-Raster |

Der Name „Arduino“ ist eine Marke und erscheint weder im Projektnamen noch auf der
Platine. Das dritte Projekt folgt der Referenzschaltung „Arduino UNO Rev3“, die unter
CC BY-SA 4.0 steht; Namensnennung und Lizenz stehen in der Projektbeschreibung, im
Hinweis auf der Startseite und in `docs/LIBRARY_PROVENANCE.md`. Das Projekt selbst steht
dadurch ebenfalls unter CC BY-SA 4.0.

## Anforderungen

1. Alle Bauteile stammen aus der TronicCAD-Bibliothek (`lib:`), mit Footprint und,
   wo die Bibliothek eines hat, 3D-Modell. Keine eingebauten Altteile.
2. Jedes Projekt ist durchgearbeitet: Platinenumriss, alle Bauteile platziert, alle
   Verbindungen geroutet, Massefläche auf allen Lagen. NE555 und ATmega328 haben
   zwei Lagen; das Uno-kompatible Board hat vier, die inneren als GND-Flächen, weil
   der Router auf zwei Lagen um den ATmega16U2 (QFN, 0,5 mm Raster) nicht alle
   Verbindungen schließt.
3. ERC und DRC melden keine Fehler; offene Verbindungen gibt es keine.
4. Gerber-, Bohr- und Stücklistendaten lassen sich ohne Rückfrage erzeugen.
5. Die Projekte werden von einem Erzeuger gebaut
   (`apps/desktop/src-tauri/src/shipped_examples/build.rs`), mit denselben Befehlen,
   die ein Nutzer gibt. So lassen sie sich nach Änderungen an der Bibliothek oder am
   Router reproduzierbar neu erzeugen. Das Ergebnis liegt als `.tronic`-Datei in
   `apps/desktop/src-tauri/beispiele/` und wird im Setup als Ordner `Beispiele`
   mitgeliefert.
6. „Neues Projekt → Beispiel“ legt eine Kopie unter dem gewählten Namen und Ort an;
   die mitgelieferte Datei bleibt unverändert.
7. Die bisherigen Beispiele (NE555-Blinker als reiner Schaltplan) entfallen.

## Prüfung

- Test in `shipped_examples.rs`: jede mitgelieferte Datei lässt sich öffnen, ERC und
  DRC ohne Fehler, keine offenen Verbindungen, jedes Bauteil kommt aus der
  Bibliothek, die Fertigungsdaten lassen sich erzeugen.
- e2e: Projekt aus Beispiel anlegen, Platine und 3D-Ansicht öffnen.
