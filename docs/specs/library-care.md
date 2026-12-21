# Pflege der Bibliothek: Prüfung und Änderungen

Etappe D des [Bibliotheksplans](bibliothek-plan.md), Teile D1 und D2. Entscheidungen des Nutzers vom 20.12.2026.

## D1 Bibliotheksprüfung

**Wo:** Werkzeuge → Bibliothek prüfen …, auch ohne geöffnetes Projekt.

**Was:** nur die eigenen Bibliotheken des Nutzers (die eigene und jede als Quelle hinzugefügte TronicCAD-Bibliothek, in die er speichern kann), nicht die mitgelieferte.

| Befund | Art | Bedeutung |
|---|---|---|
| Datei nicht lesbar | Fehler | Datei beschädigt oder Teil doppelt vorhanden |
| Footprint unbekannt | Fehler | Das Symbol nennt einen Footprint, den es in keiner Bibliothek gibt |
| Pins ohne Pad | Fehler | Der Footprint des Symbols hat für diese Pins kein Pad |
| Modelldatei fehlt | Fehler | Der Footprint nennt ein 3D-Modell, dessen Datei fehlt |
| Kein Footprint | Hinweis | Das Symbol hat keinen Footprint; Versorgungssymbole zählen nicht |
| Kein 3D-Modell | Hinweis | Weder Modell noch Körper; Footprints ohne nummeriertes Pad (Bohrungen, Marken) zählen nicht |
| Keine Lizenz | Hinweis | Die Bibliothek nennt in `tronic-library.json` keine Lizenz |

Jede Zeile eines Teils öffnet es im Symbol- oder Footprinteditor; Befunde zu Dateien oder zur Lizenz öffnen den Ordner. Die Prüfung ändert nichts.

## D2 Änderungen im Projekt erkennen

**Wo:** Werkzeuge → Bibliotheksteile aktualisieren …, mit geöffnetem Projekt. Beim Öffnen eines Projekts erscheint kein Hinweis, und nichts ändert sich von selbst.

**Vergleich:** Ein Projekt enthält Kopien seiner Symbole und Footprints. Jede genutzte Kopie wird mit dem Teil gleicher Kennung in der Bibliothek verglichen (eigene, TronicCAD-Bibliothek, eingebaute Teile, weitere Quellen). Herkunftsangaben und Kategorie zählen nicht.

- Symbol: Zeichnung, Pins (Nummer, Name, Art), Teile, Angaben (Name, Beschreibung, Datenblatt, Grenzwerte).
- Footprint auf der Leiterplatte: Pads, Druck (Bestückungsdruck, Umriss, Platzbedarf), 3D. Lässt sich ein Modell gerade nicht lesen, zählt es nicht als Änderung und bleibt im Projekt erhalten.

**Liste:** alt und neu nebeneinander, betroffene Teile, Art der Änderung, Zustand, Haken.

| Zustand | Vorausgewählt | Bedeutung |
|---|---|---|
| Passt | ja | Alle Verbindungen bleiben |
| Pins neu nummeriert | nein | Verbindungen bleiben über die Pinnamen; danach die Leiterplatte aus dem Schaltplan aktualisieren |
| Pads geändert | nein | Leiterbahnen bleiben liegen; danach DRC ausführen |
| Nicht möglich | gesperrt | Ein Pin oder benutztes Pad fehlt, oder eine Verbindung würde sich ändern |

Teile mit Kennung einer Bibliothek, die dort nicht mehr vorkommen, stehen darunter zur Information; das Projekt behält sie.

**Anwenden:** Alle Teile mit demselben Symbol werden gemeinsam aktualisiert, denn das Projekt hat je Symbol eine Kopie. Lage, Referenz, Wert, zugewiesener Footprint und verschobene Beschriftungen bleiben. Der Schaltplan und die Leiterplatte haben je einen eigenen Verlauf: Alle Symbole zusammen sind ein Schritt im Schaltplan, alle Footprints zusammen ein Schritt auf der Leiterplatte.

## Aufbau

- `tronic-project::library_check`: Prüfung eines gelesenen Ordners.
- `tronic-schematic::update`, `tronic-pcb::update`: Vergleich und Übernahme, ohne Dateien und Oberfläche.
- `src-tauri/src/library_care.rs`: Befehle `library_check`, `library_changes`, `library_changes_apply`.
- `src/library/LibraryCheckDialog.tsx`, `src/library/LibraryUpdateDialog.tsx`.

## Abnahme

- Jeder Befund der Tabelle hat einen Test, ebenso eine Bibliothek ohne Befund.
- Ein unverändertes Projekt meldet nichts, auch nach Speichern und Öffnen.
- Nach der Aktualisierung sind alle Netze gleich; ein Symbol, bei dem das nicht geht, bleibt ganz beim alten Stand.
- Rückgängig stellt den alten Stand in einem Schritt her.
