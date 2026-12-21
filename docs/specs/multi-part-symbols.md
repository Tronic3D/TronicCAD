# Mehrteilige Symbole (Etappe C1)

Stand: 21.12.2026. Gehört zu [schematic.md](schematic.md), [symbol-footprint-editors.md](symbol-footprint-editors.md) und [bibliothek-plan.md](bibliothek-plan.md).

Ein LM324 hat vier Verstärker und eine Versorgung. Im Schaltplan wird jedes Teil einzeln gesetzt (U1A, U1B … U1E). Auf Platine, Stückliste und in der Footprint-Zuweisung bleibt es ein Bauteil, U1.

## Entscheidungen des Nutzers

- 18.12.2026: Teile einzeln, Versorgung als eigenes Teil, Platine und Stückliste zählen ein Bauteil, De-Morgan-Darstellung umschaltbar, beides auch im Symboleditor. Ältere Projekte behalten das breite Symbol; umgestellt wird nur auf Wunsch über „Werkzeuge → Symbole umstellen“.
- 19.12.2026, Setzen: Teile nacheinander. Nach U1A hängt U1B am Zeiger, Esc beendet.
- 19.12.2026, freie Teile: Wer dasselbe Bauteil noch einmal setzt, bekommt zuerst die freien Teile von U1, danach beginnt U2.
- 19.12.2026, Prüfung: Fehlt das Teil mit den Versorgungspins, ist das ein Fehler. Andere fehlende Teile sind ein Hinweis.

## Datenmodell

- `SymbolDef.units` (seit Etappe C2) beschreibt die Teile. `graphics` und `pins` des Symbols bleiben die breite Zeichnung mit allen Teilen.
- `Component.unit` (Name des Teils, optional) und `Component.alternate` (De-Morgan-Darstellung). Beide stehen nur in der Datei, wenn sie gesetzt sind. Ohne `unit` ist das ganze breite Symbol gemeint: So bleiben ältere Projekte, wie sie sind. Die Formatversion steigt nicht.
- Teile mit derselben Referenz und demselben Symbol sind **ein Bauteil**. `reference` enthält nur „U1“; angezeigt wird „U1A“, bei Teilnamen mit Ziffer am Anfang „U1.1“.
- Wert, Footprint, Datenblatt, Hersteller und Bestellnummer gelten für das ganze Bauteil. Jeder Befehl, der sie an einem Teil ändert, ändert sie an allen. Ebenso die Referenz.
- Kennt das Symbol den Teilnamen nicht mehr, wird das ganze Symbol gezeichnet und die Prüfung meldet `unit_unknown`.

## Verbindungen und Netzliste

- Ein Pin, den mehrere Teile zeigen (gemeinsame Versorgung), ist ein einziger Anschluss. Seine Stellen gehören deshalb immer zum selben Netz, auch ohne Leitung dazwischen. Legt jemand zwei Versorgungen an, meldet die vorhandene Regel den Widerspruch.
- Die Netzliste nennt jedes Bauteil und jeden Pin je Netz einmal.

## Befehle

| Befehl | Wirkung |
| --- | --- |
| `place_component` mit `slot` | setzt dieses Teil; ist es belegt oder fehlt die Angabe, das nächste freie; ohne Referenz beginnt ein neues Bauteil |
| `set_unit` | macht aus dem Teil ein anderes gleichartiges, auch an einem anderen Bauteil; ist der Platz belegt, tauschen beide. Die Leitungen bleiben liegen, die Pinnummern wechseln |
| `set_alternate` | schaltet die Darstellung um; verschobene Pins behalten ihre Verbindung über neue Leitungen |
| Symbole umstellen | teilt breite Symbole auf; jeder Pin bleibt an seiner Stelle. Bauteile, deren Verbindungen sich dabei ändern würden, bleiben breit |
| Einfügen | Teile, die zusammen kopiert wurden, bleiben ein Bauteil. Ist ihr Platz im Ursprungsbauteil frei (Ausschneiden und Einfügen), kehren sie dorthin zurück |
| Nummerieren | alle Teile eines Bauteils bekommen dieselbe Nummer |

Gleichartig sind Teile mit derselben `swap_group` oder mit gleichen Pinarten an gleichen Stellen.

## Prüfung

| Regel | Schwere | Bedeutung |
| --- | --- | --- |
| `unit_supply_missing` | Fehler | Versorgungspins des Bauteils sind in keinem gesetzten Teil |
| `units_unplaced` | Hinweis | weitere Teile fehlen im Schaltplan |
| `unit_unknown` | Fehler | das Symbol hat kein Teil dieses Namens |
| `duplicate_reference` | Fehler | wie bisher; verschiedene Teile eines Bauteils zählen nicht als doppelt |

## Symboleditor

Die Teile stehen als Reiter über der Zeichenfläche. Teile lassen sich anlegen, kopieren, umbenennen und löschen, je Teil auch die De-Morgan-Darstellung. Die breite Zeichnung entsteht beim Speichern aus den Teilen, nebeneinander wie beim Wandler.

## Import fremder Schaltpläne (21.12.2026)

- **KiCad:** Jede Einheit wird an ihrem Platz als eigenes Teil gesetzt, auch in der De-Morgan-Darstellung (`body_style` bzw. `convert` 2). Die Namen sind A, B … in der Reihenfolge der Einheiten. Gleiche Einheiten bekommen eine gemeinsame `swap_group`, außer das Symbol ist mit `ki_locked` gesperrt. Unsichtbare Versorgungspins werden wie sonst über globale Labels verbunden.
- Passen die Einheiten eines Bauteils nicht zusammen (eine steht doppelt, oder eine ist mit einer geänderten Kopie des Symbols gezeichnet), steht das ganze Symbol neben dem Blatt und ist über Labels verbunden. Der Bericht nennt das (`unitsParked`).
- **EasyEDA:** `U1.1` und `U1.2` werden die Teile „1“ und „2“ von U1. Kommt ein Teil doppelt vor oder gibt es zusätzlich ein `U1`, bleiben es eigene Bauteile (`schematicSubPart`).
- Geprüft: Alle Beispielprojekte von KiCad 10 verbinden danach wie in KiCad selbst (`crates/tronic-kicad/tests/fixtures_and_real.rs`).

## Nicht enthalten

- Automatischer Tausch von Teilen beim Entflechten (geplant).
- Die Simulation kennt weiterhin nur einzelne Verstärker.
