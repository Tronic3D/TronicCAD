# Spezifikation: 3D-Ansicht und mechanische Prüfung

Stand 04.11.2026, Phase 4. Code: `crates/tronic-3d`, `apps/desktop/src/view3d`. Technikentscheidung in [ADR 0002](../adr/0002-3d-rendering.md).

## Ansicht

- Plattenkörper aus dem Umriss, Oberseite und Unterseite zeigen Lötstopplack, Kupfer unter dem Lack, Pads, Vias, Bestückungsdruck und Bohrungen der jeweiligen Seite.
- Bauteile aus einfachen Körpern oder aus einem importierten Modell, auf beiden Seiten und in allen Drehungen.
- Gehäuse aus der Maßtabelle eines Datenblatts mit Fase, Gull-Wing-Beinchen, Kugeln und Pin-1-Markierung ([package-dimensions.md](package-dimensions.md)). Der STEP-Export schreibt sie als Körper mit ebenen Flächen.
- Drehen, Verschieben und Zoomen mit Maus und Tastatur. Ansichten oben, unten, vorne, Seite, isometrisch, Einpassen. Perspektive und Parallelprojektion, Bauteile ausblendbar.
- Kollidierende Bauteile sind rot, das gewählte Bauteil ist weiß.

Die Ansicht ist nicht fotorealistisch: keine Schatten, keine Spiegelungen, keine Lötstellen.

## Bauteilkörper

Die eingebauten Footprints haben Körper mit typischen Maßen, keine Herstellerkonturen. KiCad-Footprints bekommen Körper nach Bibliothek und Name: Chip-Bauteile mit Metallkappen, Gehäuse wie SO, QFP, QFN, DIP, SOT und TO mit typischer Höhe, Drähte durch durchkontaktierte Bohrungen, Stiftleisten mit Stiften. Eine Höhe im Namen („_H7mm“) hat Vorrang, sonst gilt ein grauer Quader von 1 mm über der Fertigungskontur.

Bedrahtete Widerstände gibt es in zwei Bauformen mit liegendem, rundem Körper und Farbringen nach IEC 60062:

| Footprint | Art | Körper | Draht | Raster | Ringe |
|---|---|---|---|---|---|
| `axial:r_carbon_0.5w_p12.70` | Kohleschicht 0,5 W, beige | Ø 3,2 × 9 mm | Ø 0,6 mm | 12,70 mm | 4 (2 Ziffern) |
| `axial:r_metal_0207_p10.16` | Metallschicht 0207, blau | Ø 2,5 × 6,3 mm | Ø 0,6 mm | 10,16 mm | 5 (3 Ziffern) |

Die Maße des Kohleschichtwiderstands stammen von der Händlerseite eines 2,2-MΩ-Teils (SR Passives CF1/2W, luedeke-elektronic.de), die der Metallschicht-Bauform sind übliche Höchstmaße der Größe 0207, nicht gegen ein Datenblatt geprüft. Bedrahtete Widerstände werden beim Platzieren als Metallschicht angelegt.

Die Ringe berechnet die Szene bei jedem Aufbau aus dem Feld „Wert“ in den Eigenschaften des Schaltplans, auch wenn die Leiterplatte noch nicht aktualisiert wurde („10k“, „4k7“, „2,2M“, „0R22“, „470 Ω“, optional mit Toleranz wie „10k 1%“). Ohne Toleranz gelten 5 % bei 4 Ringen und 1 % bei 5 Ringen. Werte, die die Ringe nicht darstellen können (zu viele Stellen, unbekannte Toleranz, sehr kleine Werte wie 0R01), lassen den Körper ohne Ringe. Die Liste „Bauteile“ zeigt den Farbcode des gewählten Widerstands auch als Text. Das gewählte Bauteil bekommt einen hellen Umriss um seinen sichtbaren Teil und behält seine Farben; Bauteile mit Kollision sind rot gefüllt. Der STEP-Export schreibt liegende Körper als Quader und ohne Ringe.

Hat die Leiterplatte noch keinen Umriss, zeigt die Ansicht eine vorläufige Platte 3 mm um die Bauteile, mit Hinweis. Bedrahtete Bauteile haben Anschlüsse, die 3 mm unter die Montagefläche reichen (1,6 mm Platte und 1,4 mm gekürzter Draht). Bei anderer Plattendicke ändert sich dieser Wert nicht.

## Modellimport

| Format | Umfang |
|---|---|
| STL | Binär und Text |
| OBJ | Flächen beliebiger Eckenzahl, alle Indexformen, ohne Materialien |
| WRL (VRML 2) | `IndexedFaceSet`. **Transformationen und andere Geometrieknoten werden nicht ausgewertet**, Modelle aus mehreren versetzten Teilen erscheinen daher falsch |
| STEP, STP | Lesen über `tronic-stepread` (truck, ADR 0002): ohne Farben, Einheit aus der Datei, Zeitgrenze 30 s, Warnung bei einem Modell weit außerhalb des Footprints. KiCad-Footprints aus einer Bibliotheksquelle bringen ihr Modell beim Abgleich mit; „3D-Modelle der Bibliothek laden“ holt es für Bauteile nach, die schon auf der Platine liegen. Schreiben der ganzen Platine: `tronic-step`, siehe `docs/specs/next-version.md`, N6 |

Ein Modell gilt für alle Bauteile mit demselben Footprint und liegt in der Projektdatei. Grenzen: 200 000 Dreiecke, Datei höchstens 256 MB. Maßstab und Höhe gibt der Benutzer an, die Lage in der Platte folgt dem Ursprung des Modells. Farben und Texturen werden nicht übernommen. Die Rechte an importierten Modellen liegen beim Benutzer, die Oberfläche weist darauf hin.

Beschädigte Dateien, falsche Zahlen, Indizes außerhalb des Bereichs, NaN und eine falsche Dreieckszahl im STL-Kopf werden abgelehnt, ohne dass Speicher nach Angabe aus der Datei reserviert wird.

## Mechanische Prüfung

Regeln je Platine (Reiter „Mechanik“): Plattendicke, Mindestabstand zwischen Bauteilen (Voreinstellung 0,25 mm), Höhengrenzen je Seite (optional).

| Code | Bedeutung |
|---|---|
| `collision` | Zwei Bauteile durchdringen oder berühren sich |
| `too_close` | Abstand kleiner als gefordert, mit Ist- und Sollwert |
| `too_high` | Höher als die Grenze der Seite |
| `no_model` | Kein 3D-Modell: Höhe und Abstand werden nicht geprüft. Bohrungen und Testpunkte (nur eine Padnummer) werden nicht gemeldet |

**Ohne 3D-Modell erscheint nichts** (seit 18.12.2026): kein Block, kein aus der Bauform abgeleiteter Körper, weder in der 3D-Ansicht noch in der realistischen Ansicht, der Footprint-Zuweisung oder der STEP-Ausgabe. Abgeleitete Körper, die ältere Projekte für Footprints der Bibliothek und aus Importen gespeichert haben, werden übergangen (`FootprintDef::solids`). Eigene Körper haben nur die eingebauten Footprints, Footprints aus einer Maßtabelle und solche, für die im Footprinteditor „Einfachen 3D-Körper anlegen“ gewählt ist.

**Verglichen werden achsparallele Quader.** Für eingebaute Körper in 90-Grad-Schritten ist das exakt, nur Zylinder zählen mit ihrem umschließenden Quader. Importierte Modelle zählen mit dem umschließenden Quader, was eine Kollision melden kann, die es nicht gibt. Echte Kollisionen werden dadurch nicht übersehen, solange das Modell korrekt skaliert ist.

Nicht geprüft werden Gehäuse, Abstände zum Plattenrand in 3D, Bohrungen gegen Körper, Stecker im gesteckten Zustand und Montageschrauben.

## Dateiformat

Formatversion 4: `board.mechanics`, `body` und `model` je Footprint. Ältere Dateien laden mit Voreinstellungen, siehe [project-file-format.md](project-file-format.md).

## Abnahme und Nachweise

- Kollisionsfälle: `crates/tronic-3d/tests/mechanics.rs` (getrennt, überlappend, Gegenseite, unter Überhang, Abstand genau an der Grenze, Drehung, Höhen, Modell, Anschlüsse durch die Platte)
- Import: Tests in `crates/tronic-3d/src/import.rs`, auch für beschädigte Dateien
- Kamera: `apps/desktop/src/view3d/camera.test.ts`
- Echte Pixel und Bedienung: `apps/desktop/e2e/sim3d.mjs`
