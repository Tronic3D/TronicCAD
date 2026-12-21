# Plan: Bearbeitung der Bibliothek in allen Bereichen

Stand 15.12.2026, Auftrag vom 15.12.2026 („Die Bearbeitung Bibliothek sollte in allen Bereichen noch mal geplant werden, dies aber am Schluss nach den Tests“). Dieses Dokument ist ein **Plan**, nichts davon ist umgesetzt, solange es nicht in [ROADMAP.md](../../ROADMAP.md) abgehakt ist. Offene Fragen stehen am Ende und werden vor der Umsetzung geklärt.

## 1. Ist-Stand

| Bereich | Was es gibt | Quelle |
|---|---|---|
| TronicCAD-Bibliothek | Basisbibliothek 9.0.9 im Setup: 22 544 Symbole, 15 179 Footprints, STEP-Modelle (gepackt). Schreibgeschützt. Bauteilliste nach Kennbuchstaben. | [basisbibliothek.md](basisbibliothek.md) |
| Eigene Bibliotheken | Ordner mit einer Datei je Teil, beliebig viele, Sperrdatei, Import/Export `.troniclib`. | [libraries.md](libraries.md) |
| Quellen | KiCad-Ordner (nur lesen, Index) und TronicCAD-Ordner. | [libraries.md](libraries.md) |
| Symboleditor | Zeichnen, Pin-Tabelle, Kopie aus der Bibliothek, Datenblatt-Import. Keine mehrteiligen Symbole. | [symbol-footprint-editors.md](symbol-footprint-editors.md) |
| Footprinteditor | Zeichnen, Pads Rechteck/Rund/Langloch, 3D-Körper oder Modell, Kopie von jedem Footprint. | [symbol-footprint-editors.md](symbol-footprint-editors.md) |
| Zuweisung | Drei Spalten, Kategorie, SMD/THT, Suche, Automatik auf die Bibliothek, Mehrfachauswahl. | [symbol-footprint-editors.md](symbol-footprint-editors.md) |
| Leiterplatte | „Bauform tauschen“ mit Footprints der Bibliothek; realistische Ansicht mit abgeleiteten Körpern. | [pcb.md](pcb.md) |
| 3D | STEP-Modelle der Bibliothek, ohne Farben; Modelle anderer Teile als Ersatzkörper. | [view3d.md](view3d.md) |
| Teilen | Einreichen einzelner Bauteile, Auslieferung angenommener Teile später mit der Bibliothek. | [sharing.md](sharing.md) |

## 2. Befunde aus den Tests vom 15.12.2026

Gefunden mit einer Kopie von „Lueftersteuerung“ (177 Bauteile) und den mitgelieferten Beispielen:

1. **Ältere Projekte nutzen noch eingebaute Symbole** (`device:resistor` usw.). Die Automatik stellt nur Footprints um (92 von 177), die Symbole bleiben die alten.
2. **Dioden und LEDs** der eingebauten Symbole haben Pin 1 = Anode, die Bibliothek Pad 1 = Kathode. Ein Footprint-Tausch allein dreht die Polarität; deshalb bleiben sie auf chip:0805 (10 Bauteile im Projekt).
3. **Projekteigene Footprints** (`lfs:…`, 75 Bauteile) liegen nur im Projekt. Es gibt keinen Weg, sie in eine eigene Bibliothek zu übernehmen oder gezielt durch Bibliotheksteile zu ersetzen.
4. **3D-Modelle ohne Farben:** Die STEP-Modelle werden einfarbig gezeigt; Teile mit eingebauten oder projekteigenen Footprints erscheinen als Klötze.
5. **Abgerundete Pads** der Bibliothek (roundrect) werden als Rechteck umgewandelt.
6. **Bibliothek und Programm getrennt aktualisieren:** Der Updater tauscht nur das Programm; eine neue Bibliotheksfassung braucht ein neues Setup (600 MB). Linux/macOS haben keine Bibliothek.
7. **Ältere Leiterplatten** mit Bibliotheks-Footprints aus Testversionen behalten ihre Footprints ohne Körper, bis sie neu zugewiesen werden.

## 3. Vorschlag in Etappen

Jede Etappe endet mit Tests, Setup und Prüflauf durch den Nutzer.

### Etappe A – Ältere Projekte vollständig auf die Bibliothek

- **A1 Symbole tauschen:** Eingebautes Symbol → passendes Bibliothekssymbol (R → Device:R, C gepolt → Device:C_Polarized, Diode → Device:D, LED → Device:LED, Transistoren nach Typ …). Verbindungen bleiben über die Pin-**Funktion** erhalten (Anode bleibt Anode), damit sind auch Dioden/LEDs sicher. Vorschau als Liste „alt → neu“, Übernahme als ein Rückgängig-Schritt.
- **A2 Projekt-Footprints:** In der Zuweisung „Ähnliche aus der Bibliothek“ (gleiche Padzahl, Padabstand und Größe) für `lfs:`-Footprints; außerdem „In eigene Bibliothek übernehmen“.
- **A3 Leiterplatte nachziehen:** Beim Abgleich alte Footprint-Kopien ohne Körper/Modell aus der Bibliothek auffrischen.
- **A4 Meldung beim Öffnen:** „Dieses Projekt nutzt n eingebaute Teile – jetzt umstellen?“ (öffnet die Vorschau aus A1, ändert nichts ohne Zustimmung).

**Umgesetzt (15.12.2026):**

- A1: Befehl `ReplaceSymbols` in `tronic-schematic` (`src/replace.rs`), ein Rückgängig-Schritt. Pins werden über einen sprechenden Namen zugeordnet (A/K, G/S/D …), sonst über die Nummer; fehlt einem alten Pin ein neuer, wird nicht getauscht. Das neue Symbol bekommt von den acht Lagen (4 Drehungen × gespiegelt) die, bei der seine Pins den alten am nächsten liegen; wo ein Pin trotzdem woanders liegt, verbindet ein rechtwinkliges Leitungsstück ihn mit der alten Stelle, Nicht-verbunden-Marken wandern mit. Vor dem Übernehmen wird der Tausch Teil für Teil auf einer Kopie geprüft (`changed_connections`, mit demselben Befehl samt Zusammenfassen der Leitungen): Ein Teil, dessen Netze sich ändern würden, behält sein Symbol und steht im Bericht, ohne die Teile in seinen Netzen aufzuhalten. Ein Hinweis „Leitung nahe Pin“ der ERC kann neu entstehen (Spannungswandler: 7805), Verbindungen ändern sich dabei nicht. Projektsymbole mit bekanntem Namen (`lfs:diode` → D, `lfs:nmos` → Q_NMOS_GSD, `lfs:fuse`, `lfs:varistor`) bekommen einen Vorschlag, der nicht vorab angehakt ist. ICs mit ganz anderer Pinanordnung (NE555 → NE555P) bleiben in der Regel beim alten Symbol, weil die Verbindungsstücke sich kreuzen würden. Werden Pins neu nummeriert (Diode, LED), bekommt das Teil das gleiche Gehäuse aus der Bibliothek (`chip:0805` → `D_0805_2012Metric`, `led:5mm` → `LED_D5.0mm`), sonst wird der Footprint geleert und im Bericht genannt. Zuordnungstabelle eingebaut → Bibliothek in `src-tauri/src/migration.rs`; Versorgungs- und Simulationssymbole bleiben.
- A2: Der Index kennt je Footprint das Pad-Muster (Anzahl, kleinster Padabstand, Ausdehnung, größtes Pad, drehungsunabhängig; `PadPattern`). „Ähnlich“ heißt: gleiche Padzahl, Raster höchstens 5 %, Ausdehnung höchstens 15 %, Padgröße höchstens 35 % abweichend; sortiert nach Abstand. „In eigene Bibliothek übernehmen“ kopiert die Projektkopie als `own:<Name>` und stellt alle Teile damit in der Zuweisung um.
- A3: `sync_board` frischt Kopien ohne Körper und Modell auf, wenn die Bibliothek für dieselbe Id gleiche Pads und einen Körper oder ein Modell hat; Pads und Druck bleiben. Der Abgleichbericht nennt die Zahl (`refreshed`).
- A4: Hinweis beim Öffnen mit „Vorschau ansehen“, „Später“ und „Bei diesem Projekt nicht mehr fragen“ (gemerkt je Projektpfad); dieselbe Vorschau unter Werkzeuge.

### Etappe B – 3D

- **B1 Farben aus STEP** lesen (Farbangaben der Flächen), damit Gehäuse, Anschlüsse und Beschriftungsflächen wie am Original aussehen.
- **B2 Modell im Footprinteditor** wählen, verschieben, drehen, Maßstab; Vorschau zusammen mit den Pads.
- **B3 Realistische Draufsicht** aus dem STEP-Umriss statt aus der Bauform-Tabelle ableiten, wo ein Modell da ist.

**Umgesetzt (15.12.2026):**

- B1: `tronic-stepread` liest die Farben der Flächen und Körper (`STYLED_ITEM` und `OVER_RIDING_STYLED_ITEM` über die Darstellungsstile bis `COLOUR_RGB` oder eine vordefinierte Farbe; Kantenfarben zählen nicht). Je Schale werden die Flächen nach Farbe gruppiert und getrennt in Dreiecke zerlegt; das Modell trägt Farbläufe (`colors`: ab Dreieck n die Farbe c). Die 3D-Ansicht zeigt jedes Modell in seinen Farben, Modelle ohne Farbangabe bleiben grau. Ältere Projekte mit grauen Modellkopien bekommen beim Abgleich das farbige Modell aus der Bibliothek, wenn Pads und Modelldatei gleich sind (Bericht: `refreshed`).
- B2: Im Footprinteditor hat das Modell Verschieben (X, Y, Z in mm), Drehen (um X, Y, Z in Grad, wie bei KiCad) und „90° um Z drehen“. Ein Footprint der TronicCAD-Bibliothek behält beim Öffnen als Kopie sein Modell samt Lage; gepackte Modelle (`.step.gz`) bleiben beim Speichern gepackt. Eine 3D-Vorschau zeigt Teil, Modell und Pads auf einer Platte, folgt jeder Änderung und lässt sich drehen, verschieben und zoomen; ein unlesbares Modell wird gemeldet, die Vorschau zeigt dann den Körper.
- B3: Hat ein Footprint ein Modell, zeigt die realistische Draufsicht das Modell von oben: je Farbe die Fläche, die seine Dreiecke über der Platine bedecken (vereinigt mit `i_overlay`, mit Löchern), die niedrigste zuerst. Teile ohne Modell zeigen seit 18.12.2026 nur ihren Footprint. Die Draufsicht wird je Modell einmal berechnet und gemerkt.

### Etappe C – Editoren

- **C1 Mehrteilige Symbole** (Units, z. B. Vierfach-OPV, Gatter) und De-Morgan-Darstellung, im Symboleditor und im Schaltplan. Umgesetzt am 19.12.2026, Einzelheiten in [multi-part-symbols.md](multi-part-symbols.md); offen ist der Prüflauf des Nutzers.
- **C2 Pad-Formen:** abgerundetes Rechteck (roundrect, häufigste Form der Bibliothek), Trapez, beliebige Drehung; Umwandlung der Bibliothek ohne Verlust.
- **C3 Bibliotheksteil bearbeiten:** „Als eigenes Teil bearbeiten“ direkt aus Schaltplan, Zuweisung und Leiterplatte (Kopie in eigene Bibliothek, Projekt zeigt danach auf die Kopie).

**Befund (18.12.2026):** Die Bibliothek hat beim Umwandeln Angaben verloren, die C1 und C2 brauchen. Mehrteilige Symbole (geschätzt 1 700 bis 2 000, z. B. LM324, 74HC00) liegen als ein breites Symbol mit allen Teilen nebeneinander vor, ohne Teil- oder De-Morgan-Angabe. Abgerundete, trapezförmige und zusammengesetzte Pads sind Rechtecke; schräge Pads haben ihren Winkel verloren. Im Programm kennt das Modell weder Teile eines Symbols (`SymbolDef`, `Component`) noch Pad-Ecken oder Pad-Winkel (`PadShape` Rechteck, Rund, Oval; Drehung nur in 90°-Schritten).

**Umgesetzt (18.12.2026):**

- C3: Im Schaltplan bietet ein Rechtsklick auf ein Bauteil **Symbol als eigenes bearbeiten …** und **Footprint als eigenes bearbeiten …**. Den Footprint bieten auch die Eigenschaften eines Bauteils auf der Leiterplatte und die Zuweisung an; die Zuweisung erst, wenn keine Änderung offen ist. Der Editor öffnet das Original als Kopie („… (eigen)“) und zeigt, dass das Projekt danach umgestellt wird. Nach dem Speichern in einer eigenen Bibliothek stellen `adopt_symbol` und `adopt_footprint` alle Teile des Projekts mit dem Original auf die Kopie um, je in einem Rückgängig-Schritt:
  - Symbole über `ReplaceSymbols` wie in Etappe A: Pins über Namen oder Nummer, Teil für Teil auf einer Kopie geprüft. Ein Teil, dessen Pins nicht passen oder dessen Netze sich ändern würden, behält das Original und wird genannt. Der Footprint des Teils bleibt.
  - Footprints über die Zuweisung (`AssignFootprints`), auch dort, wo der Footprint nur über das Symbol kam. Die Leiterplatte übernimmt ihn mit „Aus Schaltplan aktualisieren“.
  - Ist das Teil schon ein eigenes, öffnet der Eintrag „Eigenes Symbol/Footprint bearbeiten“ es direkt; Speichern ersetzt dann wie bisher die Projektkopie.
- C2, Teil 1 (Pad-Formen im Programm): `PadDef` trägt vier zusätzliche Angaben (`PadForm`), die nur gespeichert werden, wenn sie nicht null sind:
  - `corner`: Eckenradius eines rechteckigen Pads in Nanometern, höchstens die halbe kürzere Seite.
  - `taper_x`, `taper_y`: wie viel breiter die untere Seite als die obere und wie viel höher die rechte als die linke ist; `size` ist die Mitte dazwischen.
  - `angle`: Drehung um die Padmitte im Uhrzeigersinn, in Tausendstel Grad.
  - `shape` bleibt `rect`, `round` oder `oblong`. Ältere Dateien ändern sich nicht, ältere Programme lesen die neuen Pads als ihre Grundform.
  - Die Fläche eines Pads kommt überall aus `pad_area`: konvexes Viereck mit Radius (`Shape::Hull`). Abstände, Kupferflächen, Autorouter, Regelprüfung und „bestellbereit“ rechnen damit. Der Restring zählt bis zur nächsten Kante des Pads.
  - Gerber: solche Pads sind Blenden aus einem Makro (Fläche, Striche, Kreise); der Leser für die Gegenprüfung und die Ansicht versteht sie.
  - Der Import von Footprints und Leiterplatten übernimmt Eckenradius, Trapez und Winkel.
- C2, Teil 2 (zusammengesetzte Pads, Format und Wandler):
  - `PadDef.extra`: weitere Kupferflächen als einfache Vielecke um die Padmitte (höchstens 64 mit je 500 Punkten). Abstände, Kupferflächen, Autorouter, Regelprüfung, Gerber und Ansicht rechnen mit Grundform und Flächen zusammen; die Regelprüfung meldet je Pad nur einmal.
  - Mehrere Pads gleicher Nummer sind erlaubt. Sie gehören zu einem Anschluss und brauchen eine Verbindung, wenn sie sich nicht berühren. Durchkontaktierungen in einer Wärmefläche machen aus einem SMD-Teil kein bedrahtetes.
  - `SymbolDef.units`: die Teile eines Symbols einzeln, mit optionaler zweiter Darstellung. Gelesen, geprüft und gespeichert; die Bedienung kam mit C1 ([multi-part-symbols.md](multi-part-symbols.md)).
  - Der Wandler liegt mit Prüfprogramm und Tests in `scripts/bibliothek/`, Aufruf und Regeln in `docs/KI_BAUTEILE_ANLEITUNG.md`. `check_library` (Beispielprogramm von `tronic-project`) liest einen Ordner wie das Programm ein.
  - Umgewandelt am 19.12.2026 aus 9.0.9: 22 544 Symbole (1 324 mit Teilen, 43 mit De-Morgan-Darstellung), 15 179 Footprints, 7 083 Modelle; Namen und Anzahl wie vorher. 2 874 Footprints haben wieder alle Pads, 8 Footprints mit versetzten SMD-Pads sind berichtigt. Geprüft mit `pruefen.py` und `check_library`: keine abgelehnte Datei, alle 373 191 vergleichbaren Pads wie im Original.
  - Die drei Beispielprojekte des Setups sind mit dieser Bibliothek neu erzeugt.

### Etappe D – Verwaltung und Pflege

- **D1 Bibliotheksprüfung:** Symbole ohne Footprint, Footprints ohne Modell, Pins ohne Pad, fehlende Lizenz.
- **D2 Änderungen erkennen:** Anzeigen, wenn sich ein Bibliotheksteil seit dem Einbau ins Projekt geändert hat, mit „aktualisieren“.
- **D3 Bibliothek als eigener Download** (signiert wie das Programm-Update, nur geänderte Dateien), auch für Linux/macOS ([library-download.md](library-download.md)).
- **D4 Geteilte Bauteile** (Teilen) nach Annahme mit diesem Download ausliefern. **Umgesetzt 20.12.2026** (`tronic-accept`, siehe [sharing.md](sharing.md#auslieferung-angenommener-bauteile-d4)).
- **D5 Datenblätter** im Ordner `datasheets` lesen und zuordnen ([datasheets.md](datasheets.md)).

## 4. Entscheidungen (15.12.2026)

1. Ältere Projekte stellen auch ihre **Symbole** um, mit Vorschau „alt → neu“ (A1).
2. **Alle Etappen** A–D, in dieser Reihenfolge; jede endet mit Setup und Prüflauf des Nutzers.
3. Die **Farben** der STEP-Modelle werden gelesen (B1).
4. Neue Fassungen der Bibliothek kommen als **eigener Download** über den Updater (D3).

## 5. Entscheidungen (18.12.2026)

1. Etappe C in der Reihenfolge **C3, C2, C1**, jede mit eigenem PR und Setup zum Prüflauf.
2. Für C1 und C2 wird die Bibliothek **neu umgewandelt**: Format und `docs/KI_BAUTEILE_ANLEITUNG.md` werden um Teile eines Symbols, De-Morgan-Darstellung, Pad-Ecken, Pad-Winkel und Trapez erweitert; der Nutzer lässt den Wandler laufen, das Ergebnis wird geprüft. Das geschieht **einmal für beide** (Entscheidung vom 18.12.2026).
3. **Mehrteilige Symbole:** Teile werden einzeln gesetzt (U1A, U1B …), Versorgungspins als eigenes Teil; Stückliste und Leiterplatte zählen ein Bauteil. Die De-Morgan-Darstellung ist umschaltbar.
4. Ältere Projekte mit dem breiten Sammelsymbol bleiben **unverändert**; umgestellt wird nur freiwillig über Werkzeuge → Symbole umstellen.

## 6. Entscheidungen (20.12.2026)

1. Etappe D in der Reihenfolge **D1 und D2** (zusammen mit der berichtigten Bauteilsuche in einem Setup), dann **D5**, zuletzt **D3 und D4**.
2. **D1** prüft nur die eigenen Bibliotheken, mit Sprung zum passenden Editor.
3. **D3:** eigenes GitHub-Repository für die Bibliothek, sie bleibt zusätzlich im Windows-Setup, gesucht wird mit den Programm-Updates.
4. **D2** ist eine Liste mit Vorschau unter Werkzeuge; nichts ändert sich von selbst, kein Hinweis beim Öffnen. Einzelheiten: [library-care.md](library-care.md).
