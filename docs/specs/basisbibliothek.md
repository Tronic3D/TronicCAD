# Basisbibliothek

Stand 14.12.2026. Die mitgelieferte Bibliothek, umgewandelt aus den KiCad-Bibliotheken (CC BY-SA 4.0, KiCad Libraries Team). Freigegeben am 14.12.2026 („Ja, umsetzen“, „Umgewandelte Fassung“); umgesetzt wie unten beschrieben.

## Ausgelieferte Fassung 9.0.9 (Prüfung vom 14.12.2026)

| Prüfung | Ergebnis |
|---|---|
| Umfang | 22 544 Symbole, 15 179 Footprints, 7 083 STEP-Modelle (3,3 GB), zusammen 3,5 GB |
| TronicCAD-Leser | alle Dateien lesbar, 0 Fehler, 6,6 s (Release-Build) |
| Erster Lauf, Vergleich mit TronicCADs eigenem KiCad-Import | Symbole: 21 141 genau gleich, 1 272 abweichend, alle protokolliert; keine Pinkürzung, keine Auslassung wegen Größe. Footprints: **Fehler** – Pads ohne Kupferlage (Paste- und Lötstopp-Öffnungen) waren als Kupfer-Pads übernommen, 6 973 Pads in 966 Footprints. 83 Modelle fehlten wegen Drehung. |
| Korrektur | Anleitung: Pads ohne Kupfer weglassen (`padNoCopper`), Drehung als `rotate` übernehmen; TronicCAD dreht Modelle wie KiCad (Test gegen die Rechnung des KiCad-Imports). |
| Zweiter Lauf | 10 908 Öffnungen ohne Kupfer in 1 417 Footprints ausgefiltert (Stichproben: Hirose DF12 10 statt 20 Pads, IHI B6A 1 statt 49); 7 459 Modellverweise, alle Dateien vorhanden und genutzt, 83 gedreht, 4 verschoben; keine Verweise auf fehlende Footprints. Der vollständige Abgleich mit dem KiCad-Import wurde nur im ersten Lauf gemacht (die Originale waren danach gelöscht); der Wandler prüft Pads, Positionen und Modelle selbst gegen KiCad 9.0.9. |
| Ablage | `TronicCAD-Basisbibliothek` neben dem Repository, bytegleich mit der Ausgabe des Wandlers |

## Befund der Prüfung (Lauf 9.0.0 vom 14.12.2026)

| Prüfung | Ergebnis |
|---|---|
| Umfang | 21 316 Symbole, 13 898 Footprints, 6 899 STL-Modelle, zusammen etwa 1,8 GB |
| TronicCAD-Leser (`library_folder::read`) | alle Dateien lesbar, 0 Fehler, 5,8 s (Release-Build) |
| Vergleich mit TronicCADs eigenem KiCad-Import | alle Teile ohne protokollierten Sonderfall stimmen genau überein: rund 18 700 Symbole (Pinlage, Richtung) und 11 150 Footprints (Padlage, Größe, Bohrung) |
| Abweichungen | nur in protokollierten Sonderfällen: doppelte Padnummern (größtes Pad behalten), schräge oder zusammengesetzte Pads, Langlöcher, mehrteilige Symbole |
| `pinGrid` | 67 733 Pins auf Standardlänge gekürzt, bei 295 Symbolen ist der Anschlusspunkt verschoben. Ursache: Die Anleitung nannte feste Pinlängen; TronicCAD verlangt das nicht. Wird korrigiert. |
| Ausgelassen | 455 Symbole über 127 mm, 102 Footprints über 100 mm, 169 Footprints ohne Pads, 35 Symbole ohne Pins |
| 3D-Stichproben | R_0603, SOIC-8, TO-220-3, DIP-8, LED 5 mm, Stiftleiste: Lage zu den Pads stimmt |

## 3D-Modelle: STEP aus 9.0.9

- KiCad 9.0.9 liefert nur noch STEP (7 237 Dateien, 3,2 GB entpackt, 663 MB gepackt).
- Von 14 805 Footprints mit Modellverweis finden 7 466 ein STEP-Modell. Den übrigen fehlt das Modell schon bei KiCad (bei 9.0.0/WRL: 6 899 von 13 734).
- Nur 16 Footprints verschieben ihr Modell (keine Drehung). Die STEP-Dateien werden deshalb unverändert übernommen. Für die 16 erhält das Footprint-Format ein optionales `offset` (x, y, z in mm) neben `scale` und `z_offset`.

## Auslieferung im Setup (umgesetzt)

- Die Bibliothek liegt **nicht** im Git-Repository (3,5 GB, erzeugt). `node scripts/setup.mjs --library <Ordner>` (oder `TRONICCAD_BASE_LIBRARY_SRC`, sonst der Ordner `TronicCAD-Basisbibliothek` neben dem Repository) prüft den Ordner (`scripts/base_library.mjs`: Manifest mit Name und Lizenz, Ordner `LIZENZEN/`, Teile vorhanden) und gibt ihn dem Build als Ressource `Basisbibliothek/` mit (`--config`, nichts wird ins Projekt kopiert). Ein Setup ohne Bibliothek gibt es nur mit `--without-library`.
- Das Programm sucht sie unter `TRONICCAD_BASE_LIBRARY` (Tests, Entwicklung), sonst im Ressourcenordner `Basisbibliothek/`. Eine neuere geladene Fassung geht vor ([library-download.md](library-download.md)). Fehlt sie, läuft alles wie bisher; die Einstellungen sagen „Diese Installation enthält keine Basisbibliothek“.
- NSIS verarbeitet höchstens etwa 2 GB Daten je Setup; die Fassung 9.0.9 hat 3,5 GB (3,2 GB STEP). Freigegeben am 14.12.2026 („STEP gepackt mitliefern“): `setup.mjs` legt die Bibliothek in `target/base-library` ab und packt dabei die Modelle als `<Datei>.gz` (gzip, etwa Faktor 4); unveränderte Dateien werden beim nächsten Bau nicht neu gepackt, Marker-Dateien (`.tronic-wandler`) bleiben zurück. TronicCAD liest ein Modell, dessen Datei fehlt, aus `<Datei>.gz` (entpackt im Speicher, Grenze 256 MB wie bei ungepackten Dateien). Der Ordner neben dem Repository bleibt ungepackt.
- Der Updater tauscht nur die Programmdatei. Eine neue Bibliotheksversion braucht deshalb ein neues Setup oder später einen eigenen Bibliotheks-Download (geplant).
- Die Release-Builds in GitHub Actions (Linux, macOS) haben die Bibliothek nicht; sie entstehen bis auf Weiteres ohne sie (geplant: Bibliothek als eigenes Release-Paket).

## Umsetzung in TronicCAD

1. **Index statt Gesamtliste** (`src-tauri/src/base_library.rs`): Beim Start liest ein Hintergrund-Thread alle Teildateien auf allen Kernen (echte Bibliothek: 4,8 s im Release-Build) und legt den Index in `<Daten>/library/index-base.json` ab (15 MB, 0,23 s zum Wiederlesen). Er wird neu gebaut, wenn sich Manifest, Anzahl oder Änderungszeit der Teildateien ändern. Fertig meldet das Programm `sources-changed`.
2. **Suche und Durchblättern** laufen über die vorhandenen Quellen-Befehle (`library_search`, `library_source_libraries`, `library_source_browse`, `library_footprint_search`, `library_source_footprints`); die Basisbibliothek kommt dort zuerst. Bibliothek eines Teils ist die KiCad-Bibliothek aus `provenance.source` („Device“, „Regulator_Linear“ …). Suche in der echten Bibliothek: 31 ms.
3. **Teile erst bei Bedarf:** Symbol und Footprint werden erst beim Platzieren, in der Vorschau oder bei der Zuweisung gelesen (Footprint mit Modell: 1,5 ms für SOIC-8).
4. **3D-Modelle erst bei Bedarf:** nur, wenn die 3D-Ansicht oder Vorschau sie verlangt; STEP mit 10 s Zeitgrenze; Zwischenspeicher mit höchstens 256 Modellen.
5. **Zusammenführen** eigener Bibliotheken mit Kennungs-Menge statt `any()`.
6. **Kennungen:** `lib:<Name>` für Symbole und Footprints; die `own:`-Kennungen der Dateien werden beim Lesen umgeschrieben. Fehlt einem Symbol der Footprint, wird der schlichteste passende nach den Footprint-Filtern vorgeschlagen.
7. **Modellversatz und Drehung:** Footprint-Modelle haben ein optionales `offset` (x, y, z in mm, Achsen des Modells) und ein optionales `rotate` (Grad um X, Y, Z, wie KiCad, vor dem Versatz), die beim Laden eingerechnet werden. Ergänzt am 14.12.2026 nach der Prüfung der Fassung 9.0.9, in der 83 Footprints ihr Modell wegen einer Drehung verloren hatten.
8. **Anzeige:** Einstellungen > Bibliotheken zeigt „Basisbibliothek“ mit Name, Zahl der Symbole und Footprints, Lizenz und „nur lesbar“. Die Lizenzübersicht (`sources_licenses`) nennt sie zuerst. Die Lizenztexte und die Herkunft liegen im Bibliotheksordner unter `LIZENZEN/` und werden mit installiert.
9. **Grenzen:** Der Ordnerleser prüft keine Größe (127 mm bzw. 100 mm gelten nur in den Editoren). Große Symbole und Footprints werden deshalb nicht mehr ausgelassen.

## Als TronicCAD-Bibliothek (Auftrag vom 14.12.2026)

Die Basisbibliothek ersetzt die bisher eingebauten Teile und heißt in der Oberfläche überall **TronicCAD-Bibliothek**. Geklärt am 14.12.2026: „Überall“, „Technisches behalten“, „Nach Kennbuchstaben“, „Basisteile zuordnen“, „Aus allen Listen entfernen“.

1. **Bauteilliste:** Gruppen nach Kennbuchstaben aus dem Index (`base_library_groups`, Teile einer Gruppe mit `base_library_group` erst beim Öffnen). Der Kennbuchstabe ist der Referenz-Präfix ohne Ziffern am Ende („U6“ → „U“), „IC“ zählt zu „U“, alle `#…`-Symbole zu den Versorgungssymbolen. Kennbuchstaben ohne eigenen Namen teilen sich die Gruppe „? – Weitere Bauteile“. Gruppen mit mehr als 300 Teilen (U, J, D, Q, PS …) sind zusätzlich nach Herkunftsbibliothek unterteilt. Suchtreffer der TronicCAD-Bibliothek stehen unter „TronicCAD-Bibliothek“, getrennt von den Bibliotheksquellen; „Bibliotheksquellen durchblättern“ zeigt nur noch die Quellen.
2. **Eingebaute Teile:** Aus allen Auswahllisten entfernt. Angeboten werden nur noch Versorgungssymbole und Simulationsquellen (`tronic_library::technical()`), in der Gruppe „Simulation“. Die übrigen eingebauten Teile bleiben im Code für Beispiele, Snippets, KI-Hinweise und ältere Projekte.
3. **Footprints:** „Footprints zuweisen“ listet unter „TronicCAD“ die Footprints der TronicCAD-Bibliothek, mit ihrer Herkunftsbibliothek als Kategorie. Die Eigenschaften im Schaltplan zeigen keine Footprints mehr (Auftrag vom 15.12.2026); gewählt wird nur noch unter „Footprints zuweisen“ und auf der Leiterplatte mit „Bauform tauschen“.
4. **Editoren:** „Kopie eines Symbols“ sucht in der TronicCAD-Bibliothek und den Quellen; der Footprinteditor bietet ihre Footprints als Vorlage an.
5. **Simulation** (`tronic-sim/src/kinds.rs`): Teile der TronicCAD-Bibliothek werden an Herkunft, Name, Beschreibung und Pin-Namen erkannt: Device:R, C, C_Polarized/CP, L, R_Potentiometer (auch _Small, _US), Dioden (Präfix D, zwei Pins A/K; LED, Zener, Schottky nach Name), Transistoren (Präfix Q, NPN/PNP mit B/C/E, N-/P-Kanal-MOSFET mit G/D/S, jeder Pin genau einmal) und einzelne Operationsverstärker (je ein „+“, „−“ und unbenannter Ausgang). Die Pins werden über ihre Namen den Pins des eingebauten Modells zugeordnet (KiCad: Diode Pin 1 = K). Doppelte Transistoren und Mehrfach-Operationsverstärker bleiben „ohne Modell“.
6. **Index:** `SymbolEntry` trägt den Referenz-Präfix; `INDEX_VERSION` 2 baut ältere Zwischenspeicher neu.
7. **Bauform tauschen** (Leiterplatte, `pcb_footprint_alternatives`): eigene Footprints und die der TronicCAD-Bibliothek mit einem Pad für jeden Pin und so vielen Pads wie der jetzige Footprint, aus dem Index ohne Laden der Footprints. Weil ein Zweipoler fast 3000 Footprints der Bibliothek passt, gilt: zuerst die Footprint-Filter des Symbols (R: 140, C: 320, LED: 112); hat das Symbol keine, die Herkunftsbibliothek des jetzigen Footprints (z. B. 37 in Package_TO_SOT_SMD für einen Transistor); erst dann alle. Der jetzige Footprint steht immer in der Liste, auch ein eingebauter aus einem älteren Projekt.
8. **Suche:** TronicCAD-Bibliothek und Bibliotheksquellen haben je eine eigene Trefferobergrenze (100). Vorher füllte die TronicCAD-Bibliothek mit ihren 22 000 Symbolen die Liste, und Treffer aus hinzugefügten Quellen fielen weg (gefunden von `e2e/kicad.mjs`).

## Anleitung und Wandler

- `docs/KI_BAUTEILE_ANLEITUNG.md` ist korrigiert: Pinlage und -länge wie in KiCad (kein Raster, keine feste Länge), keine Auslassung wegen Größe, 3D als unveränderte STEP-Kopie mit `offset`, Tag 9.0.9, Drehung als `rotate`, Pads ohne Kupferlage weglassen (`padNoCopper`).
- Das Setup trägt die Fassung 9.0.9 mit STEP-Modellen (siehe oben).

## Tests

- Rust (`base_library.rs`): Index mit Herkunftsbibliothek und unlesbarer Datei, Suche, Laden bei Bedarf mit `lib:`-Kennungen und Footprint-Vorschlag, Modell nur auf Wunsch und um `offset` verschoben, Index-Zwischenspeicher und Neubau nach Änderung, keine Bibliothek. `library_folder.rs`: `offset` lesen mit und ohne Feld.
- UI (`SourcesSection.test.tsx`): Basisbibliothek mit Zahlen, Lizenz und „nur lesbar“; Hinweis ohne Bibliothek.
- Skripte (`setup.test.mjs`): Prüfung des Bibliotheksordners, Ressourcen-Einstellung, Setup ohne Bibliothek nur auf Wunsch.
- Als TronicCAD-Bibliothek: Rust `parts_are_listed_by_designator`, `only_supply_symbols_and_simulation_sources_are_offered`, `kinds.rs` (Zuordnung und Pins), `parts_of_the_tronic_library_simulate_with_their_own_pin_numbers` (LED mit KiCad-Pinnummern leuchtet); UI `LibraryPanel.test.tsx`, `BaseGroups.test.ts`; e2e `base_library.mjs` (Gruppe R, keine eingebauten Teile, Simulation) und `schematic.mjs` mit Test-Bibliothek (`useTestLibrary`).
- Bauform tauschen: Rust `a_placed_part_can_change_to_base_footprints_with_its_pads` (Filter, Herkunftsbibliothek, alle, Padzahl, Pins), e2e `base_library.mjs` (R1 wechselt auf einen erlaubten Footprint, der Kondensator-Footprint wird nicht angeboten). Fehler beim Wechsel mil/mm: `EditorSection.test.tsx`.
- Messung mit der echten Bibliothek (9.0.0, 21 316 Symbole, 13 898 Footprints) wie oben; nicht als dauerhafter Test, weil die Bibliothek nicht im Repository liegt.
