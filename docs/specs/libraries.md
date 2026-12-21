# Spezifikation: Bibliotheksordner

Stand 22.11.2026. Code: `crates/tronic-project/src/library_folder.rs` (Ordnerformat), `apps/desktop/src-tauri/src/own_library.rs` (eigene Bibliotheken, Bauteil-Designer, Übernahme), `apps/desktop/src-tauri/src/sources.rs` (Quellen), `apps/desktop/src/settings/SourcesSection.tsx`, `apps/desktop/src/settings/LibrarySetupDialog.tsx`, `apps/desktop/src/designer/SymbolEditorPanel.tsx`, `apps/desktop/src/footprint/FootprintEditorPanel.tsx`.

## Ziel

Eigene Bauteile liegen nicht mehr in einer einzigen Datei im versteckten Datenordner, sondern in einem **Bibliotheksordner** mit einer Datei je Bauteil. Es gibt beliebig viele solcher Ordner. Symboleditor und Footprinteditor speichern in den gewählten, und ein neuer Ordner wird mit seiner Struktur angelegt und gleich in den Einstellungen eingetragen.

## Ordnerstruktur

```
<Bibliothek>/
  tronic-library.json        Kennung: Format, Formatversion, Name, Lizenz, Beschreibung
  symbols/<Teil>.tronicsym   ein Symbol je Datei (JSON)
  footprints/<Teil>.tronicfp ein Footprint je Datei (JSON), verweist auf sein 3D-Modell
  3dmodels/<Teil>.<step|stl|obj|wrl>   Originaldatei, beim Speichern hineinkopiert
  datasheets/                Datenblätter der Bauteile, vom Symboleditor hineinkopiert
```

- Jede Datei trägt `format` und `format_version` (zurzeit 1). Eine neuere Version wird abgelehnt (`library.folderVersion`), eine fremde Datei als nicht lesbar gemeldet.
- Der Dateiname kommt aus dem Bauteilnamen, mit denselben Regeln wie Projektnamen (unter Windows, macOS und Linux gültig). Ergeben zwei Namen denselben Dateinamen, bekommt der zweite `-2`, `-3` usw.
- Der Footprint enthält kein Dreiecksnetz. `model` nennt nur einen Dateinamen in `3dmodels` mit Maßstab und Höhenversatz. Ein Name mit Pfadanteilen (`../`) wird abgelehnt, das Modell kann also nicht auf Dateien außerhalb der Bibliothek zeigen.
- Gelesene Modelle werden im Speicher gehalten, solange sich Datei, Größe, Änderungszeit, Maßstab und Versatz nicht ändern.
- Eine kaputte Datei verhindert nicht das Lesen der anderen. Sie erscheint als „nicht lesbar“ in den Einstellungen. Von zwei Dateien mit demselben Bauteil zählt die erste nach Dateiname.

**Warum eine Datei je Bauteil:** Eine Bibliothek lässt sich so mit Git, auf einem NAS oder in einem Cloud-Ordner teilen. Zwei Personen, die verschiedene Bauteile ändern, schreiben verschiedene Dateien. Der Ordnername `3dmodels` entspricht KiCad.

## Was ein Ordner ist

`library_folder::inspect` unterscheidet vor dem Hinzufügen:

| Art | Erkannt an | Hinzufügen | Neue Bibliothek / eigene Bibliothek |
|---|---|---|---|
| TronicCAD-Bibliothek | `tronic-library.json` | wird eingetragen, fehlende Unterordner werden ergänzt | wird übernommen |
| leer oder neu | nichts außer `desktop.ini`, `Thumbs.db`, `.DS_Store` | Rückfrage, dann eingerichtet | wird eingerichtet |
| KiCad | `.kicad_sym` oder `.pretty` oben, in `symbols/` oder in `footprints/` | wird nur gelesen, wie bisher | abgelehnt (`library.kicadFolder`) |
| anderes | alles sonst | Rückfrage: einrichten oder nur lesen | erst nach Bestätigung (`library.setupNeeded`) |

„Nur lesen“ bleibt für Ordner mit KiCad-Bibliotheken tiefer in Unterordnern, die der Suchindex bis zur dritten Ebene findet. Beim Einrichten nennt der Dialog, was angelegt wird. Vorhandene Dateien werden nie verändert oder gelöscht.

## Eigene Bibliothek

- Standardort ist `Dokumente\TronicCAD\Bibliotheken\Eigene`. Mit gesetztem `TRONICCAD_DATA_DIR`, wie in den Tests, liegt sie in `<Datenordner>\Bibliotheken\Eigene`, damit kein Test in die echten Dokumente schreibt.
- Der Ordner wird beim ersten gespeicherten Bauteil angelegt, oder wenn „Ordner öffnen“ ihn braucht.
- Einstellungen > Bibliotheken zeigt sie oben mit Pfad und Inhalt, mit **Ordner öffnen**, **Ordner ändern …** und **Standardordner verwenden**.
- **Ordner ändern** verschiebt keine Bauteile. Enthält der bisherige Ordner Bauteile, wird er als TronicCAD-Quelle eingetragen, damit sie weiter gefunden werden, und die Einstellungen sagen das. Wird ein eingetragener Quellordner zur eigenen Bibliothek, verschwindet er aus der Quellenliste.

## Quellen

Eine Quelle hat jetzt eine Art: `kicad` (nur lesen, mit Suchindex wie bisher) oder `tronic`. Ältere Einträge ohne Art sind KiCad-Quellen. TronicCAD-Quellen haben keinen Suchindex. Ihre Dateien werden gelesen, wenn sie gebraucht werden, und „Neu lesen“ liest die Liste neu und ergänzt fehlende Unterordner. Die eigene Bibliothek lässt sich nicht zusätzlich als Quelle eintragen (`sources.ownLibrary`).

Bauteile aller TronicCAD-Bibliotheken stehen in allen Projekten unter „Eigene Bauteile“. Die eigene Bibliothek zählt zuerst, dann die Quellen in ihrer Reihenfolge.

## Eingebaute Schaltzeichen

Neben den Bauteilen der eigenen Bibliothek bringt TronicCAD Schaltzeichen nach DIN EN 60617 mit. Die Auswahl folgt der deutschen Wikipedia-Liste „Liste der Schaltzeichen (Elektrik/Elektronik)“, Stand 30.10.2025, und ist auf Elektronik beschränkt. Hausinstallation, Haushaltsgeräte, Fernmeldezentralen, Kabeltrassen und Elektronenröhren fehlen, das hat der Auftraggeber am 29.11.2026 so entschieden.

Code: `crates/tronic-library/src/iec.rs`. Alle 92 Zeichen sind für dieses Projekt gezeichnet, ihre Herkunft steht in `docs/LIBRARY_PROVENANCE.md`.

| Gruppe | Zeichen |
|---|---|
| Versorgung | Erde, Schutzerde, Funktionserde, Masse/Gehäuse, Potentialausgleich (als Netzsymbole) |
| Quellen und Generatoren (neu) | ideale Spannungs- und Stromquelle, Zelle, Batterie, Signal-, Sinus- und Rechteckgenerator |
| Spulen | Transformator, Stromwandler, Spule mit Anzapfung, mit Magnetkern, mit Luftspalt, einstellbar |
| Filter (neu) | Hochpass, Tiefpass, Bandpass, Bandsperre, Allpass |
| Überspannungsschutz (neu) | Überspannungsableiter, Funkenstrecke, Gasableiter |
| Sicherungen | Leitungsschutzschalter |
| Schalter | Öffner, Taster-Öffner, Grenzschalter (Schließer, Öffner), Schließer verzögert, Zweiwegschalter mit Aus-Mittelstellung, Wechsler ohne Unterbrechung, Mehrstellungsschalter |
| Relais | Relaisspule, mit Rückfall- und mit Ansprechverzögerung, Thermorelais, Remanenzrelais |
| Widerstände | mit Anzapfung, Shunt, veränderbar, Kaltleiter (PTC), Heizelement |
| Kondensatoren | Drehkondensator, Trimmer, Durchführungskondensator |
| Lampen (neu) | Leuchte, Glimmlampe, Leuchtstoffröhre |
| Quarze | Quarz mit drei Elektroden |
| Dioden | Tunnel-, Suppressor-, Kapazitäts-, Backward- und Temperaturdiode |
| Thyristoren | Vierschichtdiode, Thyristor mit gesteuerter Anode, GTO, Thyristortetrode |
| Optoelektronik (neu) | Fotowiderstand, Fototransistor, Optokoppler |
| Transistoren | NPN-Darlington, Unijunction, JFET N und P, MOSFET Verarmungstyp N und P, IGBT |
| Logik | XNOR, Treiber, Schmitt-Trigger-Inverter, UND, NAND und ODER mit 3 Eingängen |
| Kippglieder und Zähler (neu) | Monoflop, astabile Kippschaltung, RS-, D- und JK-Flipflop, 4-Bit-Zähler, 4-Bit-Schieberegister |
| Verstärker | Operationsverstärker nach DIN, Verstärker allgemein, Transkonduktanzverstärker |
| Akustik | Mikrofon, Elektretmikrofon, Kopfhörer |
| Antennen (neu) | Antenne, Dipol |

Die Zeichen haben keinen voreingestellten Footprint, der Footprint wird beim Platzieren gewählt. Simuliert werden nur die Bauteile, für die die Simulation ein Modell hat ([simulation.md](simulation.md)). Die neuen Zeichen gehören nicht dazu. Die Namen stehen in allen vier Sprachen, ein Test prüft das.

## Symboleditor und Footprinteditor

Seit dem 10.12.2026 ist der Bauteil-Designer in den **Symboleditor** und den **Footprinteditor** geteilt, Bedienung und Schnittstellen in [symbol-footprint-editors.md](symbol-footprint-editors.md). Die Abschnitte unten beschreiben, was davon bleibt: Prüfung des Symbols, Speicherort, Datenblätter. Die Gehäusevorlagen gibt es in der Oberfläche nicht mehr; das Backend nutzt sie weiter für Footprints aus dem Datenblatt.

### Symbol zeichnen

Das Symbol wird im Symboleditor gezeichnet (`apps/desktop/src/designer/SymbolEditor.tsx`); „Als Kasten anordnen“ stellt die Pins um ein Rechteck.

- **Werkzeuge:** Auswählen und Verschieben, Linie, Rechteck, Kreis, Bogen (Mittelpunkt, Anfang, Ende), Fläche, Text und Pin. Dazu kommen Löschen (Entf), Drehen eines Pins (R), Rückgängig (Strg+Z, 50 Schritte) und Zoom mit dem Mausrad.
- **Raster:** Pins rasten auf 1,27 mm ein, damit Leitungen sie treffen. Grafik rastet auf 0,635 mm ein.
- **Pin-Eigenschaften:** Nummer, Name, Art, Richtung, Länge (2,54, 3,81 oder 5,08 mm), Name und Nummer ausblenden.

Gespeichert wird das gezeichnete Symbol als `symbol` (`graphics`, `pins`) im Bauteil. Das Backend prüft es (`check_drawn` in `crates/tronic-library/src/draw.rs`):

- mindestens 1 und höchstens 400 Pins, höchstens 500 Formen;
- Pinnummern eindeutig und höchstens 16 Zeichen, Namen höchstens 40;
- Pins auf dem Raster von 1,27 mm, Länge höchstens 12,7 mm;
- alles höchstens 127 mm vom Ursprung entfernt, Texte 1 bis 100 Zeichen.

Fehlercodes: `designer.symbolNoPins`, `designer.symbolTooLarge`, `designer.symbolBadPin`, `designer.symbolPinOffGrid`, `designer.symbolBadGraphic`. Wie beim Kasten braucht jeder Pin ein Pad gleicher Nummer (`designer.pinWithoutPad`).

Nicht enthalten: mehrere Einheiten je Bauteil (etwa vier Gatter) und Bézierkurven. Gespeicherte Symbole lassen sich aus der Liste laden und ändern.

### Footprint-Vorlagen (nur noch im Backend)

In der Oberfläche entfallen seit dem 10.12.2026. Früher war die Auswahl zweistufig: zuerst **THT** (bedrahtet) oder **SMD**, dann die Bauteilgruppe, dann das Gehäuse. Ein Gehäuse füllt nur das Vorlagenformular. Jeder Wert lässt sich ändern, bevor die Pads entstehen, und danach in der Pad-Tabelle. Die Maße sind Richtwerte nahe an üblichen Bibliotheken (`apps/desktop/src/designer/presets.ts`) und vor dem Speichern mit dem Datenblatt zu prüfen.

| Montage | Gruppen |
|---|---|
| THT | Axial (7,62 bis 15,24 mm), Radial (2,0 bis 7,5 mm), DIP-8 bis DIP-40, Stiftleisten und SIP, TO-92, TO-220, TO-247, Schraubklemmen |
| SMD | Chip 0402 bis 2512, Dioden SOD-323, SOD-123, SMA, SMB, SMC, SOT-23 mit 3, 5 und 6 Anschlüssen, SC-70, SOT-223, SOIC, MSOP, TSSOP, SSOP, TQFP und LQFP, QFN mit Wärmepad, BGA |

Vorlagenarten im Backend (`FootprintTemplate`, `crates/tronic-library/src/designer.rs`):

- `chip`, `dual`, `quad`, `header` wie bisher. Eine `header`-Reihe dient auch für SIP, TO-Gehäuse, Schraubklemmen sowie axiale und radiale Bauteile.
- `sot`: 3, 5 oder 6 Anschlüsse, gegen den Uhrzeigersinn nummeriert. Bei 3 Anschlüssen sitzt Pin 3 allein oben.
- `tab`: eine Reihe Anschlüsse unten und eine Kühlfahne oben, die die Nummer nach dem letzten Anschluss bekommt (SOT-223: Fahne = 4).
- `qfn`: vier Seiten wie `quad`, dazu ein quadratisches Wärmepad in der Mitte mit der Nummer nach dem letzten Anschluss.
- `bga`: Zeilen A, B, … ohne I, O, Q, S, X und Z, Spalten ab 1, also A1 oben links; ab der 21. Zeile AA, AB, …

Es gelten dieselben Prüfungen wie für jede Pad-Tabelle: Überlappung wird abgelehnt, weniger als 0,2 mm Abstand wird gemeldet, höchstens 400 Pads. Ein Wärmepad, das die Anschlüsse berührt, wird deshalb abgelehnt.

- **Speichern in** listet die eigene Bibliothek und die eingeschalteten TronicCAD-Quellen. KiCad-Quellen fehlen, weil TronicCAD sie nicht beschreibt. Vorgewählt ist die zuletzt benutzte (Einstellung `designer_library`), sonst die eigene.
- **Neue Bibliothek …** fragt nach einem Ordner. Ein leerer oder neuer wird ohne Rückfrage eingerichtet, weil der Wunsch ausdrücklich ist. Bei einem mit anderen Dateien fragt TronicCAD nach, ein KiCad-Ordner wird abgelehnt. Die neue Bibliothek wird als Quelle eingetragen und ausgewählt.
- **Doppelte Namen:** Ein Bauteilname gilt über alle eigenen Bibliotheken nur einmal. Die Kennung bleibt `own:<Name>`, wie in bestehenden Projekten. Gibt es den Namen in einer anderen Bibliothek, wird das Speichern abgelehnt (`designer.nameInOtherLibrary`). In derselben fragt ein Dialog, ob ersetzt werden soll (`designer.partExists`, danach `replace`).
- Beim Ersetzen bleiben die Dateinamen gleich. Das alte 3D-Modell wird gelöscht, wenn das neue anders heißt oder fehlt und kein anderer Footprint der Bibliothek es nutzt.
- Löschen entfernt Symbol, Footprint und, wenn ungenutzt, das Modell. Projekte behalten ihre Kopie.

## Sperrdatei

Während ein Bauteil geschrieben oder gelöscht wird, liegt `tronic-library.lock` in der Bibliothek. Ein zweiter Schreiber bekommt `library.locked`. Eine Sperre, die älter als 60 Sekunden ist, gilt als verwaist, etwa nach einem Absturz, und wird übernommen. Jede Datei wird über eine temporäre Datei und Umbenennen ersetzt, sie ist also nie halb geschrieben.

**Grenzen:** Die Sperre schützt nur vor TronicCAD-Schreibern, nicht vor anderen Programmen. Auf Cloud-Ordnern, die erst später abgleichen, kann sie zu spät sichtbar werden. Dann entstehen Konfliktkopien des Cloud-Dienstes.

## Übernahme der alten Bibliotheksdatei

Ältere Versionen speicherten die eigene Bibliothek als `<Datenordner>/library/own-library.troniclib`. Beim Start wird sie **einmal** in die eigene Bibliothek übernommen:

- Bauteile, die es dort schon gibt, bleiben unverändert.
- Ein eingebettetes 3D-Modell wird als binäre STL-Datei `<Teil>.stl` geschrieben, mit Maßstab und Versatz wie vorher. Die Originaldatei und ihr Name waren nicht gespeichert.
- Die alte Datei bleibt als Sicherung liegen. Die Einstellung `own_library_migrated` hält die Zahl fest, und die Einstellungen nennen sie mit dem Pfad der alten Datei.
- Bis zur Übernahme, etwa wenn sie scheitert, werden die Bauteile der alten Datei weiter gelesen.

## Austausch als Bibliotheksdatei

Seit 14.12.2026 geschieht das im Symboleditor (Bauteileditor), nicht mehr im Schaltplan; dort sind die Knöpfe „Eigenes Bauteil“, „Bibliothek importieren“ und „Eigene Bauteile exportieren“ samt den Befehlen `library_create_part`, `library_import` und `library_export` entfallen. Beide Knöpfe wirken auf die Bibliothek, die rechts unter „Bibliothek“ gewählt ist.

- **Importieren …** (`own_library_import`, `path`, `library`): liest eine `.troniclib` (`tronic_library::decode_full`). Jedes Symbol heißt danach `own:<Name>` wie ein im Editor gespeichertes. Bringt die Datei den Footprint des Symbols mit, wird er unter demselben Namen gespeichert, ein eingebettetes 3D-Modell als STL. Nennt das Symbol nur einen Footprint (eingebaut oder aus einer Quelle), bleibt es bei diesem Verweis. Was es in einer der eigenen Bibliotheken schon gibt, bleibt unverändert (`existing`); unvollständige Teile werden ausgelassen (`invalid`). Die Antwort nennt beide Listen.
- **Exportieren …** (`own_library_export`, `path`, `library`): schreibt alle Bauteile der Bibliothek mit Footprints und 3D-Modellen in eine `.troniclib` und nennt die Zahl. Eine leere Bibliothek ergibt `designer.nothingToExport`.

## Fehlercodes

`library.io`, `library.notALibrary`, `designer.nothingToExport`, `library.notALibraryFolder`, `library.folderVersion`, `library.kicadFolder`, `library.locked`, `library.setupNeeded`, `designer.unknownLibrary`, `designer.partExists`, `designer.nameInOtherLibrary`, `sources.emptyFolder`, `sources.ownLibrary`, alle in vier Sprachen.

## Abnahme und Nachweise

| Kriterium | Nachweis |
|---|---|
| Neue oder leere Ordner bekommen Kennung und alle Unterordner, fremde Dateien bleiben | `library_folder` Tests `a_new_folder_gets_the_whole_structure_and_keeps_foreign_files`, `missing_subfolders_are_added_and_nothing_else_changes` |
| KiCad-Ordner werden erkannt und nicht beschrieben | `kicad_folders_are_recognised_and_left_alone`, `a_kicad_folder_cannot_become_the_own_library` |
| Teil mit Modell als Dateien, wieder lesbar; Ersetzen und Löschen räumen das Modell auf | `a_part_is_saved_as_files_and_read_back_with_its_model`, `saving_again_replaces_the_part_and_its_old_model`, `removing_a_part_removes_its_files` |
| Sperrdatei hält einen zweiten Schreiber ab, eine verwaiste nicht | `a_fresh_lock_keeps_a_second_writer_out_and_an_old_one_does_not` |
| Kaputte oder nach außen zeigende Dateien werden gemeldet, der Rest gelesen | `broken_or_foreign_files_are_reported_and_the_rest_is_read` |
| Alte Datei wird einmal übernommen, Modell bleibt gleich, Datei bleibt | `own_library` Test `the_old_library_file_is_taken_over_once_and_kept` |
| Ersetzen nur nach Rückfrage, Namen über Bibliotheken eindeutig | `saving_the_same_name_again_asks_first`, `a_new_library_is_set_up_added_and_remembered`, `SymbolEditorPanel.test.tsx` |
| Einstellungen: neutraler Text, eigene Bibliothek oben, Rückfrage vor dem Einrichten | `SourcesSection.test.tsx` |
| Bibliotheksdatei: Export mit Footprints, Import auf einem anderen Rechner, nichts wird ersetzt, Verweise bleiben | `own_library` Tests `exported_parts_come_in_on_another_computer_with_their_footprints_once`, `a_file_of_project_symbols_keeps_the_footprints_it_only_names`, `nothing_to_export_and_no_library_file_are_said_as_such`, `SymbolEditorPanel.test.tsx` |
| Im echten Programm: Speichern in den Ordner, Ersetzen, Export und Import, neue Bibliothek, Anzeige in den Einstellungen | `apps/desktop/e2e/designer.mjs` |

## Geplant

- Eine Prüfung der Bibliothek (Symbole ohne Footprint, Footprints ohne Modell, fehlende Lizenz).
- Ein Teil aus einem Projekt oder einer KiCad-Quelle in die eigene Bibliothek übernehmen.
- Export einer TronicCAD-Bibliothek nach KiCad.
- Anzeigen, wenn sich ein Bibliotheksteil seit dem Einbau ins Projekt geändert hat.

## Namen in der Oberfläche und Schreibschutz

- Die mit dem Programm gelieferte Bibliothek heißt in der Oberfläche **TronicCAD-Bibliothek** und ist schreibgeschützt. Sie steckt im Programm; es gibt keinen Befehl, der sie ändert.
- Die Bibliotheken des Benutzers stehen unter **Eigene Bibliotheken**: die eigene Bibliothek (Standardordner `Dokumente\TronicCAD\Bibliotheken\Eigene`, der Ordnername bleibt) und jede als Quelle eingetragene TronicCAD-Bibliothek.
- Ein Bauteil der TronicCAD-Bibliothek lässt sich im Symboleditor unter „Kopie eines Symbols“ als Kopie laden: Symbol und Pins kommen mit, Name „<Name> (eigen)“. Die Kopie wird in einer eigenen Bibliothek gespeichert.

## Datenblätter

Zuordnen vorhandener PDFs: [datasheets.md](datasheets.md).

Code: `tronic_project::library_folder::store_datasheet`, Befehl `datasheet_store` (`apps/desktop/src-tauri/src/own_library.rs`).

- Im Symboleditor gibt es neben dem Datenblattfeld „Durchsuchen …“. Eine Datei auf diesem Rechner wird in den Ordner `datasheets/` der gewählten Bibliothek kopiert. Das geschieht auch beim Speichern eines Bauteils, wenn im Feld ein Dateipfad steht.
- Liegt dort schon eine Datei mit demselben Inhalt (SHA-256), auch unter anderem Namen, wird diese verwendet und nichts kopiert. Ein belegter Name mit anderem Inhalt bekommt eine Nummer (`name-2.pdf`).
- Ein Link (`http://` oder `https://`) wird nur gespeichert, nicht heruntergeladen.
- Grenzen: absolute Pfade, höchstens 200 MB, keine leeren Dateien. Fehlercodes `designer.datasheetPath`, `library.unusableFile`.
