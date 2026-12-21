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
- Mehrteilige Symbole (Units, De Morgan) kamen später dazu: [multi-part-symbols.md](multi-part-symbols.md).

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
- **Als eigenes bearbeiten** (Etappe C3, [bibliothek-plan.md](bibliothek-plan.md)): Aus dem Schaltplan (Rechtsklick auf ein Bauteil), den Eigenschaften eines Bauteils auf der Leiterplatte und der Zuweisung öffnet sich das Symbol oder der Footprint eines Projektteils als Kopie. Nach dem Speichern in einer eigenen Bibliothek nutzen alle Teile mit dem Original die Kopie, in einem Rückgängig-Schritt; Teile, deren Pins oder Verbindungen nicht passen, behalten das Original.
- **Datenblatt-Import** (bleibt wie bisher):
  - Nach dem Import zeigt die Vorschau rechts Symbol, Footprint und 3D-Modell.
  - Footprint und Modell bekommen als Pfad die Dateien, die beim Speichern in der Zielbibliothek entstehen (`footprints/<Name>.tronicfp`, `3dmodels/<Name>.<ext>`). Beide Pfade lassen sich vor dem Speichern ändern, also einen vorhandenen Footprint wählen oder eine andere Modelldatei.
  - „In Bibliothek übernehmen“ speichert nach der Bestätigung „mit dem Datenblatt verglichen“ Symbol, Footprint und Modell in einem Schritt.
- Der Pin-Grafikstil erscheint im Schaltplan:
  - Kreis für invertiert.
  - Dreieck innen für Takt.
  - Fähnchen für aktiv-low.
  - Kreuz für nicht-logisch.

**Teile eines Symbols:** Über der Zeichenfläche steht die Leiste der Teile. **In Teile aufteilen** macht aus der Zeichnung Teil A und legt Teil B an. Teile lassen sich hinzufügen, kopieren (mit den nächsten freien Pinnummern), umbenennen und entfernen; bleibt eines ohne zweite Form übrig, ist es wieder ein einfaches Symbol. **Zweite Form anlegen** kopiert die Zeichnung als De-Morgan-Form; sie braucht dieselben Pinnummern. Rückgängig gilt je Teil und beginnt nach einem Wechsel neu. `symbol_editor_save` nimmt `units` entgegen und erzeugt daraus die breite Zeichnung ([multi-part-symbols.md](multi-part-symbols.md)).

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
    - Pad: Nummer, Art SMD/THT/Bohrung ohne Kupfer, Form Rechteck/Rund/Langloch, X, Y, Breite, Höhe, Bohrung und bei Bohrungen die Länge eines Langlochs (0 oder kleiner als die Bohrung: rund).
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

Pad-Formen mit Eckenradius, Trapez und beliebigem Winkel kamen mit Etappe C2 dazu ([bibliothek-plan.md](bibliothek-plan.md)).

Geplant und nicht Teil dieses Auftrags: zusammengesetzte Pads, Textrahmen, Bézierkurven, Maßlinien und Sperrzonen.

## Footprint-Zuweisung (Menüpunkt unter „Schaltplan“)

Drei Spalten:
- **Links** die Footprint-Bibliotheken: TronicCAD, die eigenen Bibliotheken und die KiCad-Quellen, jeweils mit Anzahl.
- **In der Mitte** alle Bauteile des Schaltplans: Referenz, Wert, Symbol, zugewiesener Footprint.
  - Bauteile ohne Footprint sind markiert.
  - Versorgungssymbole fehlen, sie bekommen keinen Footprint.
- **Rechts** die passenden Footprints. Filter, einzeln an- und abschaltbar und kombinierbar:
  - Footprint-Filter des Symbols.
  - Kategorie des Kennbuchstabens (Auftrag vom 15.12.2026): gilt, wenn das Symbol keine eigenen Filter nennt (etwa die eingebauten Symbole älterer Projekte). Der Kennbuchstabe der Referenz (C1 → C, IC → U, unbekannte Kombination → erster Buchstabe, etwa JV → J) wählt die Herkunftsbibliotheken der TronicCAD-Bibliothek: C → Capacitor_*, R → Resistor_*, D → Diode_*, LED_*, Package_TO_SOT_*, Q → Transistorgehäuse, J/P/X → Connector*, TerminalBlock* usw. (`assign/logic.ts`, `CATEGORY_LIBRARIES`). Eigene Footprints haben keine Kategorie und bleiben sichtbar. Vorher sah ein C1 ohne Filter alle 2 799 Footprints mit zwei Pads, alphabetisch ab Steckverbindern.
  - Pinzahl = Padzahl.
  - Nur gewählte Bibliothek.
  - Montage (Auftrag vom 15.12.2026, zweiter Teil): SMD und THT, nur SMD oder nur THT. THT heißt: ein nummeriertes Pad ist eine durchkontaktierte Bohrung; der Index der Bibliothek speichert das beim Lesen (`FootprintEntry::through_hole`, Indexversion 4 bzw. 3 für die TronicCAD-Bibliothek). Ältere Indizes ohne die Angabe fallen auf den Namen zurück (`_SMD`, `_THT`).
  - Text: jedes Wort muss im Namen, in der Kennung, in der Herkunftsbibliothek (etwa „THT“, „Capacitor_SMD“) oder – bei Footprints der Kategorie – im Kategorienamen (Deutsch, Englisch und Oberflächensprache, etwa „Kondensator“) vorkommen.
  - Sortierung: eigene Footprints zuerst, dann nach Namen, Zahlen nach ihrem Wert (C_Disc_D3 vor C_Disc_D10).
  - Die Liste lädt neu, wenn die TronicCAD-Bibliothek nach dem Start fertig gelesen ist (`sources-changed`); vorher war sie leer, bis man das Modul neu öffnete.
- **Unten** zwei Vorschauen nebeneinander, je in 2D und 3D, damit der Unterschied sichtbar ist:
  - links der Footprint, den das Bauteil schon hat (eigener oder der des Symbols),
  - rechts der zuletzt angeklickte passende Footprint, auch wenn es derselbe ist (dann mit „schon zugewiesen“ und ohne Zuweisen-Knopf).
  - Gesucht wird erst in den Bibliotheken, dann in den Footprints, die nur im geöffneten Projekt liegen (z. B. aus einem Import). Diese werden nur gelesen. Gibt es keinen, steht „Für diesen Footprint gibt es keine Vorschau.“
  - Daneben Bibliothek, Padzahl, Montage und Bauteilgruppe, für den angeklickten Footprint, sonst für den zugewiesenen.

Bedienung:
- Doppelklick auf einen Footprint weist ihn dem gewählten Bauteil zu. Danach springt die Auswahl zum nächsten Bauteil ohne Footprint.
- „Automatisch zuweisen“:
  - ersetzt eingebaute Footprints (eigene oder vom Symbol: chip, axial, radial, soic, dip, sot, to, header, hole …) durch dieselbe Bauform der TronicCAD-Bibliothek (`libraryEquivalent`): chip:0805 eines C → C_0805_2012Metric, eines R → R_0805_2012Metric; soic:8 → SOIC-8_3.9x4.9mm_P1.27mm; sot:23 → SOT-23; to:220_vertical → TO-220-3_Vertical; header:1x03 → PinHeader_1x03_P2.54mm_Vertical. Padzahl muss der Pinzahl entsprechen.
  - Dioden und LEDs der eingebauten Symbole (Pin 1 = Anode) bleiben unverändert, weil die Bibliothek die Kathode auf Pad 1 hat; ein Tausch würde die Polarität drehen.
  - Bauteile ohne Footprint bekommen den des Symbols, wenn es ihn gibt, sonst den einzigen passenden Treffer der Filter. Ein Symbol-Footprint, den keine Bibliothek kennt (etwa „smd:sma“ eines Symbols aus einem anderen Projekt), wird nicht zugewiesen; vorher brach „Übernehmen“ daran ab.
  - Eigene Footprints, solche nur im Projekt und Footprints der Bibliothek bleiben.
  - Geprüft mit einer Kopie des Projekts „Lueftersteuerung“: 92 von 177 Bauteilen gehen auf die Bibliothek, alle 92 mit 3D-Modell; 10 Dioden/LEDs bleiben auf chip:0805, 75 projekteigene Footprints bleiben.
- Mehrfachauswahl: Kästchen vor jedem Bauteil, im Tabellenkopf eines für alle. „Zuweisungen entfernen (n)“ nimmt die Zuweisungen aller angekreuzten Bauteile zurück, ohne Kreuz die des gewählten Bauteils. Ein zugewiesener Footprint gilt ebenso für alle angekreuzten Bauteile.
- Auswahl wie in einer Dateiliste: Strg+Klick nimmt ein Bauteil dazu oder heraus, Umschalt+Klick alle bis dorthin, ein einfacher Klick beginnt neu. Haben die Bauteile verschiedene Pinzahlen, steht das über der rechten Liste; sie richtet sich dann nach einem davon.
- Tastatur in der Bauteilliste: Pfeile, Bild auf/ab, Pos1 und Ende bewegen (Kreuze bleiben), mit Umschalt wird erweitert, Leertaste kreuzt an, Strg+A alle, Esc keines, Entf entfernt die Zuweisungen, Enter oder Pfeil rechts geht zu den Footprints.
- Tastatur in der Footprint-Liste: dieselben Tasten wählen einen Footprint und halten ihn im Blick, Enter weist zu, Pfeil links oder Esc geht zurück. Aus dem Suchfeld führt Pfeil ab in die Liste. Die Liste rollt für sich, die Filter bleiben stehen.
- Die Footprint-Spalte zeigt Footprints der Bibliothek ohne „lib:“ und bricht lange Namen um; der Tabellenkopf deckt beim Blättern keine Zeilen mehr halb ab.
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
| `adopt_symbol(from, to)` | Stellt alle Teile des offenen Projekts mit Symbol `from` auf die eigene Kopie `to` um (`EditCommand::ReplaceSymbols`, ein Rückgängig-Schritt); Bericht `replaced`, `kept` (Grund `pins` oder `connections`) |
| `adopt_footprint(from, to)` | Stellt alle Teile mit Footprint `from` (gewählt oder vom Symbol) auf die eigene Kopie `to` um (`EditCommand::AssignFootprints`) |

Neue Fehlercodes:
- `adopt.notOwn` (Parameter `id`): Die Kopie ist kein eigenes Teil oder gleich dem Original.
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
  - Filter der Zuweisung (Wildcards, Pinzahl, Bibliothek, Text, Kategorie des Kennbuchstabens, Sortierung); Panel: Kondensator eines älteren Projekts sieht nur Kondensatoren, Suche nach „0805“ und „kondensator tht“, Nachladen nach dem Lesen der Bibliothek.
  - Sprung zum nächsten Bauteil ohne Footprint.
  - Automatisch zuweisen.
  - Footprinteditor: Werkzeuge und Pad-Eigenschaften.
- e2e:
  - `apps/desktop/e2e/designer.mjs`: Footprint zeichnen und mit 3D-Modell speichern, Symbol mit Pin-Tabelle zeichnen und speichern, Ersetzen nach Rückfrage, neue Bibliothek, Einsatz im Projekt, Zuweisung entfernen und automatisch wieder zuweisen, Übernahme auf die Leiterplatte, benutzter Footprint lässt sich nicht löschen.
  - `apps/desktop/e2e/datasheet.mjs`: Datenblatt-Import im Symboleditor, Pins in der Pin-Tabelle, Footprint mit Pfad, gemeinsames Speichern.
