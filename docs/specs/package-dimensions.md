# Gehäusemaße aus dem Datenblatt: 3D-Modell und Footprint

**Stand 30.11.2026: umgesetzt (Teil 1 von Etappe 2, Auftrag vom 30.11.2026).** Was offen ist, steht am Ende.

## Ziel

Aus der Maßtabelle eines Datenblatts („Package Outline“, „Packaging Information“) entstehen

1. ein **3D-Modell** mit Maßen und Form nach Herstellerangabe: Körper mit Fase, Anschlüsse, Pin-1-Markierung;
2. ein **Footprint**, dessen Pads aus Maßen und Toleranzen berechnet sind (Verfahren nach IPC-7351B), statt aus Richtwerten einer Vorlage.

Beides läuft durch die Prüfliste des Bauteil-Designers. Nichts geht ungeprüft in eine Bibliothek.

## Machbarkeit: realistische 3D-Modelle nach Herstellermaßen

**Für genormte Bauformen: ja.** Die Maßtabellen nutzen fast immer die JEDEC-Zeichen; damit ist ein Gehäuse eindeutig beschrieben.

| Zeichen | Bedeutung |
|---|---|
| A, A1 | Gesamthöhe, Abstand Unterseite–Platine (bei BGA: Kugelhöhe) |
| D | Körperlänge, entlang der Anschlussreihen |
| E1 | Körperbreite (bei QFN, DFN und BGA heißt sie E) |
| E (ältere Tabellen: HE) | Spannweite über die Anschlussspitzen |
| eA | DIP: Abstand der Reihen |
| e | Raster |
| b, c | Breite und Dicke eines Anschlusses (bei BGA: b = Kugeldurchmesser) |
| L | Fußlänge (bei DIP: Stift unter der Auflage) |
| D2, E2 | freiliegendes Pad |

Daraus entstehen je Familie:

| Familie | Körper | Anschlüsse |
|---|---|---|
| SOIC, SSOP, TSSOP, MSOP, QFP, SOT-23 | Körper mit Fase oben, ab A1 | Gull-Wing aus b, c, L, E: Schulter, Schräge, Fuß |
| DIP | Körper mit Fase | Arm aus dem Körper, Stift durch die Platine (Länge L) |
| QFN, DFN | flacher Körper ohne Fase | Anschlussflächen bündig an Unterseite und Kante, freiliegendes Pad |
| BGA | Körper mit Fase über den Kugeln | Kugeln b × A1 |

Jede Bauform bekommt eine Pin-1-Markierung als flachen Punkt an der Ecke von Pin 1.

**Grenzen:** Die Form ist parametrisch. Aufdruck, Logo und gerundete Kanten fehlen. Gehäuse ohne Norm, etwa Steckverbinder, Relais und Module, bleiben beim STEP-Import (`view3d.md`). Hersteller bieten dafür oft eigene STEP-Dateien an.

## Ablauf

1. **Maßtabelle lesen** (`crates/tronic-ai/src/dimensions.rs`, ohne KI, auf diesem Rechner):
   - Die Wortpositionen kommen wie bei den Pinbildern aus `pinout.rs`.
   - Eine Kopfzeile enthält MIN und MAX, dazu meist NOM oder TYP. Steht MIN nach NOM oder MAX noch einmal, beginnt eine neue Spaltengruppe; oft ist eine für mm und eine für inch.
   - Die Einheit kommt aus den Wörtern über der Kopfzeile („MILLIMETERS“, „INCHES“) oder aus der einzigen Einheit der Seite. Bevorzugt wird mm. Inch wird mit 25,4 umgerechnet. Ohne Einheit wird mm angenommen; die Prüfliste sagt das.
   - Eine Zeile gilt als Maß, wenn das letzte Wort vor den Wertspalten ein bekanntes Zeichen ist. Davor darf ein Beschreibungstext stehen, etwa „Terminal Width b“ bei Microchip.
   - Jeder Wert gehört zur nächstgelegenen Spalte. Werte mit BSC, REF oder TYP, mit Punkt oder Komma, werden gelesen. „-“ bleibt leer.
   - Eine einzelne Zeile ohne Zeichen wird übergangen („Number of Terminals N 32“). Ein großer Abstand, „Notes“ oder eine zweite Zeile ohne Zeichen beendet die Tabelle. Unter drei Maßen ist es keine Tabelle; so wird der Lötflächenvorschlag des Herstellers (C1, X1, Y1 …) nicht als Gehäuse gelesen.
   - Gelesen werden die Gehäuseseiten des Textindex und Seiten mit MIN, MAX und einem Gehäusenamen. Hat das PDF mehr Seiten, als der Textindex liest (400), kommen die letzten 30 dazu; höchstens 40 Seiten insgesamt. Der Fortschritt läuft als Stufe `tables`.
   - Der Titel ist die nächste Zeile über der Tabelle, die eine Gehäusefamilie nennt.
2. **Zuordnung zur Zeichnung** (`apps/desktop/src/designer/dimensions.ts`):
   - Eine Tabelle gehört zu einem Pinbild derselben Familiengruppe (DIP, SO, QFP, QFN, DFN, BGA).
   - Nennt ihr Titel eine Anschlusszahl („8-Lead“, auch getrennt gedruckt wie „3 2-Lead“), muss sie stimmen.
   - Nennt das Pinbild keine Familie, wird eine Tabelle nur genommen, wenn genau eine passt.
3. **Maße je Familie** (`dimensions_from_rows`, `crates/tronic-library/src/land_pattern.rs`):
   - Fehlt NOM, gilt die Mitte von MIN und MAX. Ein einzelner Wert gilt für alle drei.
   - Pflicht sind A, D, b, e und die Körperbreite. Gull-Wing und DIP brauchen zusätzlich Spannweite bzw. Reihenabstand; Gull-Wing und QFN/DFN brauchen L.
   - A1, c, D2 und E2 sind freiwillig. Ohne A1 und c gelten typische Werte: Gull-Wing 0,1 und 0,15 mm, DIP 0,5 und 0,25 mm.
4. **Prüfung**:
   - Fehler werden mit Zeichen benannt (`package.*`): MIN ≤ NOM ≤ MAX und positiv (A1 darf 0 sein), Spannweite größer als Körper, Anschlusszahl passend zur Familie, Anschlüsse passen mit dem Raster an den Körper, Anschluss schmaler als das Raster, keine überlappenden Pads.
   - Die Oberfläche markiert fehlende oder ungeordnete Werte rot und sperrt dann das Abhaken.
5. **Footprint** (`land_pattern`):
   - **SMD (Gull-Wing, QFN/DFN), IPC-7351B:**
     - Zmax = Lmin + 2·Jt + √(CL² + F² + P²)
     - Gmin = Smax − 2·Jh − √(CS² + F² + P²)
     - Xmax = Wmin + 2·Js + √(CW² + F² + P²)
     - Dabei ist Smin = Lmin − 2·Tmax, CS = √(CL² + 2·CT²) und Smax = Smin + CS.
     - F = 0,1 mm (Fertigung), P = 0,05 mm (Bestückung).
     - Z wird auf 0,01 mm aufgerundet, G und Pads des freiliegenden Pads abgerundet, X aufgerundet.
     - Für QFN/DFN ist L die Körperbreite E (die Anschlüsse enden an der Kante).
   - **Zuschläge** (mm, Dichte A/B/C):

     | Familie | Zehe Jt | Ferse Jh | Seite Js | Courtyard |
     |---|---|---|---|---|
     | Gull-Wing, Raster > 0,625 | 0,55 / 0,35 / 0,15 | 0,45 / 0,35 / 0,25 | 0,05 / 0,03 / 0,01 | 0,5 / 0,25 / 0,1 |
     | Gull-Wing, Raster ≤ 0,625 | 0,55 / 0,35 / 0,15 | 0,45 / 0,35 / 0,25 | 0,01 / −0,02 / −0,04 | 0,5 / 0,25 / 0,1 |
     | QFN, DFN | 0,4 / 0,3 / 0,2 | 0 | −0,04 | 0,5 / 0,25 / 0,1 |

     Quelle: die Werte aus IPC-7351B, wie sie der KiCad-Footprint-Generator überträgt (`scripts/Packages/ipc_definitions.yaml` in `github.com/pointhi/kicad-footprint-generator`, GPL-3.0). Übernommen sind nur die Zahlen, kein Code und kein Normtext. Abgeglichen am 30.11.2026 gegen die Rohdatei.
   - **Freiliegendes Pad**: D2 × E2 nominal, verkleinert auf mindestens 0,2 mm Abstand zu den Anschlusspads; es bekommt die Nummer nach dem letzten Anschluss.
   - **DIP** (Faustregel, nicht IPC-7351): Bohrung = Diagonale des Anschlusses √(bmax² + cmax²) + 0,2 mm; Pad = Bohrung + 0,6 mm, höchstens Raster − 0,2 mm.
   - **BGA**: Lötflächen für zusammenfallende Kugeln nach IPC-7351B, nominal: 0,3 → 0,25, 0,5 → 0,4, 0,75 → 0,55 mm. Dazwischen wird linear gerechnet, außerhalb im Verhältnis.
   - Die Nummerierung kommt von den Vorlagen des Designers (`template_pads`), ein Bauteil aus der Tabelle und eines aus der Vorlage stimmen also überein. Der Courtyard-Abstand folgt der Dichte.
6. **3D-Modell**:
   - Jedes Körperteil (`BodyPart`) hat das neue optionale Feld `shape`: `chamfered` (Fase in nm), `gull_wing` (Richtung, Dicke, Fußlänge) oder `ball`. `kind` bleibt `box`.
   - `crates/tronic-3d/src/shapes.rs` macht daraus geschlossene Polyeder mit ebenen Flächen. Die 3D-Ansicht trianguliert sie; der STEP-Export (`tronic-step`, `Solid::Polyhedron`) schreibt jede Fläche als Ebene.
   - Eine Kugel ist facettiert (6 Ringe, 12 Segmente).
7. **Prüfliste**:
   - Jeder Eintrag zeigt die Maße mit Seite und Titel der Tabelle, als änderbare Tabelle in mm, mit Bedeutung jedes Zeichens als Hinweis.
   - Die Dichte (A, B, C) ist wählbar. Daraus berechnet der Befehl `package_preview` Footprint und Körper, ohne etwas zu speichern.
   - Das 3D-Bild zeigt das Modell aus dem Backend und dreht sich mit der Maus.
   - Ohne Tabelle bleibt es bei der Vorlage; „Maße eintragen“ legt eine leere Tabelle an.
   - Beim Übernehmen speichert der Designer Pads, Körpergröße und `package` (Maße und Dichte) mit. `build_footprint` rechnet Körper und Courtyard daraus noch einmal und verlässt sich nicht auf die Oberfläche.

## Dateiformat

Neu ist nur das optionale Feld `shape` je Körperteil, in der Projektdatei wie in der Footprint-Datei einer Bibliothek. Es erhöht die Formatversion nicht. Eine ältere Version übergeht es und zeigt den umschließenden Quader. Speichert sie die Datei, geht die Form verloren, der Körper bleibt. Eine Datenmigration ist nicht nötig.

Die Maße selbst werden nicht im Footprint gespeichert (siehe „Offen“).

## Tests

- Rust, `tronic-ai`:
  - Tabellen in mm und inch, nur inch, ohne Einheit.
  - Beschreibung vor dem Zeichen.
  - Zeile ohne Kopf ist keine Tabelle.
  - Werte wie gedruckt.
  - Selbst erzeugtes PDF `tests/fixtures/package-tables.pdf` (`make_package_pdf.py`, beschreibt kein echtes Produkt) mit PDIP-8 in mm und inch und QFN-16 mit MIN/TYP/MAX.
- Lokal, nicht im Repository: Datenblatt ATmega48A/…/328P (Microchip DS40002061B) mit `TRONICCAD_PINOUT_PDF=<Pfad> cargo test -p tronic-ai -- --ignored`.
  - Die VQFN-32-Tabelle auf Seite 642 wird vollständig gelesen und gibt 33 Pads.
  - Die TQFP-32-Seite nutzt eine Schrift ohne Zeichenzuordnung. Die Seiten zu 28M1 sind Bilder. Beide geben, wie gewollt, nichts.
- Rust, `tronic-library`:
  - SOIC-8 gegen von Hand gerechnete Pads.
  - Dichte.
  - Lage der Gull-Wing-Beinchen.
  - QFN mit freiliegendem Pad.
  - DIP-Bohrung.
  - BGA-Lötflächen.
  - SOT-23 liegt quer.
  - Fehler je Art.
  - Zeichen je Familie (auch HE/E älterer Tabellen).
  - `build_footprint` mit Tabelle.
- Rust, `tronic-3d`:
  - Fase, Gull-Wing und Kugel sind geschlossen, haben das richtige Volumen und zeigen nach außen, in jeder Drehung und auf beiden Seiten.
  - Das Netz hat dasselbe Volumen.
- Rust, `tronic-step`:
  - Polyeder sind geschlossene Hüllen.
  - Ein SOIC-8 aus der Tabelle wird geschrieben und mit truck zurückgelesen: 6,0 mm über die Beinchen, 4,9 mm lang, 1,77 mm hoch (Markierung eingerechnet).
- Befehl `package_preview`: Erfolg, fehlendes Zeichen, unzulässige Eingabe.
- Oberfläche (Vitest):
  - Familie, Zuordnung, mm-Eingabe, Vollständigkeit.
  - Projektion des 3D-Bilds.
  - Prüfliste mit Tabelle: Sperre bei falscher Reihenfolge und bei Fehlern des Backends; Speichern mit `package`.
- Ende-zu-Ende `datasheet.mjs`:
  - Das Test-PDF wird gelesen, beide Einträge finden ihre Tabelle und zeigen ein 3D-Bild; das Bild lässt sich drehen.
  - Ein fehlender Wert sperrt das Abhaken.
  - Die gespeicherten Footprints haben die berechnete DIP-Bohrung, den Reihenabstand, den Körper mit Fase und das freiliegende QFN-Pad.

## Offen (geplant)

- Maße im Footprint speichern, damit er später mit anderer Dichte neu berechnet werden kann.
- J-Lead (PLCC, SOJ), Gehäuse ohne Norm, Maße aus Zeichnungen ohne Tabelle.
- Rechteckige QFP: die Vorlage kennt nur eine Spannweite für beide Richtungen.
- SOT, DFN und BGA entstehen in der Prüfliste nicht, weil der Pinbild-Leser nur zwei- und vierseitige Zeichnungen erkennt. Die Berechnung kann sie (`package_preview`).
- „Im Designer bearbeiten“ übernimmt Pins und Vorlage, nicht die Maßtabelle.
