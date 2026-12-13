# Symboleditor, Footprinteditor und Footprint-Zuweisung

**Stand 10.12.2026: umgesetzt (Auftrag vom 10.12.2026).** Offene Punkte stehen in `reports/KNOWN_ISSUES.md`.

Der bisherige „Bauteil-Designer“ wird in zwei Editoren geteilt, dazu kommt die Footprint-Zuweisung. Der Arbeitsablauf:

1. Schaltplan zeichnen.
2. Footprints zuweisen.
3. Leiterplatte entflechten.

Entscheidungen vom 10.12.2026:
- „Bauteil-Designer“ heißt überall **Symboleditor**.
- Der **Footprinteditor** ist ein eigenes Werkzeug.
- Ein Footprint ist nur **SMD** oder **THT**. Die Bauteilgruppe ergibt sich aus der Anordnung der Pads.
- Die Gehäusevorlagen (Chip, SOIC, QFN …) entfallen in der Oberfläche. Footprints entstehen durch Zeichnen oder aus dem Datenblatt.
- Die **Footprint-Zuweisung** hat drei Spalten. Sie ist ein eigener Menüpunkt direkt unter „Schaltplan“.
- Mehrteilige Symbole (Units, De Morgan) sind **geplant** und noch nicht Teil dieses Auftrags.

## Datenmodell (Erweiterungen, ohne Datenmigration)

Alle neuen Felder haben einen Standardwert und werden nur geschrieben, wenn sie gesetzt sind. Alte Projekte und Bibliotheken lesen sich unverändert. Eine Datei, in der die neuen Felder fehlen, ist byte-gleich mit der alten Form.

| Typ | Feld | Bedeutung |
|---|---|---|
| `PinDef` | `style` | Grafikstil des Pins: `line` (Standard), `inverted`, `clock`, `inverted_clock`, `input_low`, `output_low`, `falling_edge`, `non_logic` |
| `PartInfo` | `keywords` | Stichwörter für die Suche, höchstens 200 Zeichen |
| `PartInfo` | `footprint_filters` | Footprint-Filter mit `*` und `?`, z. B. `SOIC-*`. Höchstens 16 Filter zu je 64 Zeichen |
| `FootprintDef` | `graphics` | Zeichenelemente des Footprints, siehe unten |

`FootprintGraphic { layer, shape, width }`:
- `layer`: `silk` (Bestückungsdruck), `fab` (Fertigung) oder `courtyard` (Sperrfläche).
- `shape`: `line` (Polylinie), `rect`, `circle`, `arc`, `polygon` oder `text`.
- Hat ein Footprint Zeichenelemente, gilt Folgendes:
  - Der Bestückungsdruck (`silk`) wird aus den `silk`-Elementen erzeugt. Bögen und Kreise werden in Strecken zerlegt, Text mit der Strichschrift der Leiterplatte.
  - Die Sperrfläche ist das umschließende Rechteck der `courtyard`-Elemente. Ohne solche Elemente gilt das Rechteck um Pads und Zeichnung plus 0,25 mm.
  - Leiterplatte, Gerber, 3D-Ansicht und DRC lesen weiter nur `silk` und `courtyard` und bleiben unverändert.
- Footprints ohne `graphics` (ältere Designer-Teile, TronicCAD- und KiCad-Bibliothek) öffnet der Footprinteditor so:
  - Die Strecken des Bestückungsdrucks werden zu `silk`-Linien.
  - Die Sperrfläche wird zu einem `courtyard`-Rechteck.

## Symboleditor (Werkzeuge > Symboleditor)

Aufbau:
- **Links** die Symbole der eigenen Bibliotheken, dazu:
  - „Neues Symbol“,
  - „Kopie aus der TronicCAD-Bibliothek“,
  - „Aus Datenblatt (KI)“ und „Pinbelegung aus Datenblatt (ohne KI)“.
- **In der Mitte** die Zeichenfläche über die ganze Höhe. Darüber stehen die Werkzeuge:
  - Auswählen, Pin, Linie, Rechteck, Kreis, Bogen, Fläche, Text, Ursprung.
  - Dazu Rückgängig, Wiederholen, Drehen (R), Spiegeln (X), Löschen und Pin-Tabelle.
- **Rechts** die Eigenschaften:
  - Name, Referenzpräfix, Wert, Beschreibung, Stichwörter und Footprint-Filter.
  - Das Datenblatt.
  - Der Footprint mit seinem Pfad. „Ändern …“ öffnet die Footprint-Auswahl.
  - Das 3D-Modell mit seinem Pfad.
  - Darunter die Vorschau: Symbol, Footprint und 3D.
- **Pin-Eigenschaften** (Doppelklick auf einen Pin oder Eigenschaften rechts): Nummer, Name, Art, Grafikstil, Richtung, Länge, X, Y, Name und Nummer sichtbar.
- **Pin-Tabelle** (Fenster) mit allen Pins:
  - Spalten Nummer, Name, Art, Grafikstil, Richtung, Länge, X, Y, Name sichtbar, Nummer sichtbar.
  - Zeilen hinzufügen und löschen.
  - Nach Name gruppieren: eine Änderung in der Gruppenzeile gilt für alle Pins dieses Namens.
  - Die Tabelle prüft doppelte Nummern und Pins außerhalb des Rasters, wie die Symbolprüfung.
- **Kopien**: Ein Symbol der TronicCAD-Bibliothek oder ein eigenes Symbol lässt sich als Kopie laden und unter neuem Namen speichern.
- **Datenblatt-Import** (bleibt wie bisher):
  - Nach dem Import zeigt die Vorschau rechts Symbol, Footprint und 3D-Modell.
  - Footprint und Modell bekommen als Pfad die Dateien, die beim Speichern in der Zielbibliothek entstehen (`footprints/<Name>.tronicfp`, `3dmodels/<Name>.<ext>`). Beide Pfade lassen sich vor dem Speichern ändern, also einen vorhandenen Footprint wählen oder eine andere Modelldatei.
  - „In Bibliothek übernehmen“ speichert nach der Bestätigung „mit dem Datenblatt verglichen“ Symbol, Footprint und Modell in einem Schritt.
- Der Pin-Grafikstil erscheint im Schaltplan:
  - Kreis für invertiert.
  - Dreieck innen für Takt.
  - Fähnchen für aktiv-low.
  - Kreuz für nicht-logisch.

## Footprinteditor (Werkzeuge > Footprinteditor)

- **Links** die Footprints der eigenen Bibliotheken, nach Bauteilgruppe geordnet. Dazu:
  - „Neuer Footprint“ und „Kopie von …“ (jeder Footprint der TronicCAD-Bibliothek, der eigenen Bibliotheken oder der KiCad-Quellen).
- **In der Mitte** die Zeichenfläche in Millimetern.
  - Raster wählbar: 0,05 / 0,1 / 0,25 / 0,5 / 1,0 / 1,27 / 2,54 mm.
  - Werkzeuge: Auswählen, Pad, Linie, Rechteck, Kreis, Bogen, Fläche, Text, Ursprung.
  - Lagenwahl: Bestückungsdruck, Fertigung, Sperrfläche.
  - Dazu Rückgängig, Wiederholen, Drehen, Löschen, Messen (Abstand zweier Punkte).
- **Rechts**:
  - Footprint-Eigenschaften: Name, Montage SMD/THT, erkannte Bauteilgruppe (nur Anzeige).
  - Eigenschaften der Auswahl:
    - Pad: Nummer, Art SMD/THT/Bohrung ohne Kupfer, Form Rechteck/Rund/Langloch, X, Y, Breite, Höhe, Bohrung.
    - Zeichnung: Lage, Strichbreite, gefüllt, Text und Texthöhe.
  - Die Pad-Tabelle.
  - Der 3D-Körper (Breite, Länge, Höhe, Farbe) oder ein 3D-Modell mit Pfad, Maßstab und Höhenversatz.
  - Darunter die 3D-Vorschau.
- **Montage**: Die Wahl SMD/THT bestimmt die Art neuer Pads. Beim Umschalten fragt der Editor, ob vorhandene Pads umgestellt werden.
- **Bauteilgruppe** (automatisch, `footprint_group`):
  - Chip (2 Pads in einer Reihe, SMD).
  - SOD/SMA (2 ungleiche Pads).
  - SOT (3–6 Pads, zwei Seiten, Raster ≥ 0,65 mm).
  - SOIC/SSOP (zwei Reihen, SMD).
  - QFP (vier Seiten, ohne Mittelpad).
  - QFN (vier Seiten mit Mittelpad).
  - BGA (Raster aus runden SMD-Pads).
  - Axial (THT, 2 Pads, Abstand ≥ 5 mm).
  - Radial (THT, 2–3 Pads, Abstand < 5 mm).
  - DIP (THT, zwei Reihen mit 7,62/15,24 mm).
  - Stiftleiste (THT, Raster 2,54/2,0/1,27 mm in einer oder zwei Reihen).
  - TO (THT, 3 Pads in einer Reihe, Raster 2,54 mm mit großem Pad, oder TO-92).
  - Sonstige.
- **Prüfung beim Speichern** (Backend, `build_footprint`):
  - Name, mindestens ein Pad, Pads mit Größe und eindeutiger Nummer.
  - Bohrung kleiner als das Pad, keine überlappenden Pads.
  - Zeichnungen in Reichweite (±100 mm), höchstens 2000 Elemente, Text höchstens 100 Zeichen.
  - Enge Pads (< 0,2 mm) werden angezeigt.
- Speichern geht nur in eigene Bibliotheken. Ein Footprint, den ein Symbol derselben Bibliothek benutzt, lässt sich nicht löschen.

Geplant und nicht Teil dieses Auftrags: Pad-Drehung um beliebige Winkel, abgerundete und trapezförmige Pads, Textrahmen, Bézierkurven, Maßlinien und Sperrzonen.

## Footprint-Zuweisung (Menüpunkt unter „Schaltplan“)

Drei Spalten:
- **Links** die Footprint-Bibliotheken: TronicCAD, die eigenen Bibliotheken und die KiCad-Quellen, jeweils mit Anzahl.
- **In der Mitte** alle Bauteile des Schaltplans: Referenz, Wert, Symbol, zugewiesener Footprint.
  - Bauteile ohne Footprint sind markiert.
  - Versorgungssymbole fehlen, sie bekommen keinen Footprint.
- **Rechts** die passenden Footprints. Filter, einzeln an- und abschaltbar und kombinierbar:
  - Footprint-Filter des Symbols.
  - Pinzahl = Padzahl.
  - Nur gewählte Bibliothek.
  - Text.
- **Unten** zwei Vorschauen nebeneinander, je in 2D und 3D, damit der Unterschied sichtbar ist:
  - links der Footprint, den das Bauteil schon hat (eigener oder der des Symbols),
  - rechts der zuletzt angeklickte passende Footprint, auch wenn es derselbe ist (dann mit „schon zugewiesen“ und ohne Zuweisen-Knopf).
  - Gesucht wird erst in den Bibliotheken, dann in den Footprints, die nur im geöffneten Projekt liegen (z. B. aus einem Import). Diese werden nur gelesen. Gibt es keinen, steht „Für diesen Footprint gibt es keine Vorschau.“
  - Daneben Bibliothek, Padzahl, Montage und Bauteilgruppe, für den angeklickten Footprint, sonst für den zugewiesenen.

Bedienung:
- Doppelklick auf einen Footprint weist ihn dem gewählten Bauteil zu. Danach springt die Auswahl zum nächsten Bauteil ohne Footprint.
- „Automatisch zuweisen“ füllt nur Bauteile ohne Footprint, und zwar mit dem Footprint, den das Symbol vorgibt, sonst mit dem einzigen passenden Treffer der Filter. Vorhandene Zuweisungen bleiben.
- „Zuweisung entfernen“ nimmt die Zuweisung eines Bauteils zurück.
- Die Änderungen sammeln sich, bis „Übernehmen“ sie als **ein** Rückgängig-Schritt in den Schaltplan schreibt. „Verwerfen“ lässt alles, wie es war.
- Beim Verlassen mit offenen Änderungen fragt das Programm nach.
- Die Leiterplatte übernimmt die Footprints beim nächsten Abgleich wie bisher.

## Schnittstellen (Tauri-Befehle)

| Befehl | Zweck |
|---|---|
| `symbol_editor_list` | Symbole der eigenen Bibliotheken (Kennung, Name, Bibliothek, Pins, Footprint) |
| `symbol_editor_load(id)` | Ein Symbol zum Bearbeiten: eigenes, TronicCAD oder KiCad-Quelle (als Kopie) |
| `symbol_editor_save(symbol, library, replace)` | Speichert nur das Symbol. Prüft Felder, Pins, Footprint-Kennung und Pin/Pad-Nummern |
| `symbol_editor_delete(id, library)` | Löscht nur das Symbol |
| `footprint_editor_list` | Footprints der eigenen Bibliotheken mit Gruppe, Montage, Padzahl, Modellpfad |
| `footprint_editor_load(id)` | Ein Footprint mit Zeichenelementen, alte Form umgewandelt |
| `footprint_editor_save(footprint, library, replace)` | Prüft und speichert Footprint und Modell (`footprint.model`). `footprint.package` behält den 3D-Körper aus einer Maßtabelle des Datenblatts, `keepBodyOf` den geformten Körper eines kopierten Footprints |
| `footprint_editor_group(pads)` | Bauteilgruppe und Montage, die die Pads ergeben, für die Anzeige beim Zeichnen (höchstens 5000 Pads, sonst `designer.tooManyPads`) |
| `footprint_editor_delete(id, library)` | Löscht einen Footprint, wenn kein Symbol ihn benutzt |
| `assign_libraries` | Footprint-Bibliotheken mit Anzahl |
| `assign_footprints(library)` | Footprints einer Bibliothek mit Padzahl, Montage, Gruppe |
| `assign_parts` | Bauteile des Schaltplans mit Symbol, Pinzahl, Filtern und Footprint |
| `assign_apply(assignments)` | Schreibt alle Zuweisungen als ein Rückgängig-Schritt (`EditCommand::AssignFootprints`) |

Neue Fehlercodes:
- `designer.footprintInUse` (Parameter `symbols`).
- `designer.unknownFootprint` (Parameter `id`).
- `designer.badKeywords`.
- `designer.badFilter`.
- `designer.graphicTooFar`.
- `designer.tooManyGraphics`.
- `designer.badGraphic`.
- `designer.footprintExists` (Parameter `name`).
- `designer.modelPath` (Pfad des 3D-Modells nicht absolut).

Eine Zuweisung an ein Bauteil, das es nicht mehr gibt, lehnt `assign_apply` mit dem vorhandenen Code `schematic.unknownElement` ab, eine unbekannte Footprint-Kennung mit `designer.unknownFootprint`. Mehr als 10 000 Zuweisungen auf einmal werden abgelehnt.

## Tests

- Rust:
  - Pin-Grafikstil und Felder rund um Lesen/Schreiben, alte Dateien unverändert.
  - Bestückungsdruck aus Zeichenelementen (Kreis, Bogen, Text).
  - Sperrfläche aus Elementen.
  - Erkennung der Bauteilgruppe für jede Gruppe.
  - Symbol und Footprint getrennt speichern und löschen.
  - Löschen eines benutzten Footprints wird verweigert.
  - Zuweisung als ein Rückgängig-Schritt.
  - Unbekannte Referenz wird verweigert.
- Oberfläche (vitest):
  - Pin-Tabelle mit Gruppieren und Prüfung.
  - Filter der Zuweisung (Wildcards, Pinzahl, Bibliothek, Text).
  - Sprung zum nächsten Bauteil ohne Footprint.
  - Automatisch zuweisen.
  - Footprinteditor: Werkzeuge und Pad-Eigenschaften.
- e2e:
  - `apps/desktop/e2e/designer.mjs`: Footprint zeichnen und mit 3D-Modell speichern, Symbol mit Pin-Tabelle zeichnen und speichern, Ersetzen nach Rückfrage, neue Bibliothek, Einsatz im Projekt, Zuweisung entfernen und automatisch wieder zuweisen, Übernahme auf die Leiterplatte, benutzter Footprint lässt sich nicht löschen.
  - `apps/desktop/e2e/datasheet.mjs`: Datenblatt-Import im Symboleditor, Pins in der Pin-Tabelle, Footprint mit Pfad, gemeinsames Speichern.
