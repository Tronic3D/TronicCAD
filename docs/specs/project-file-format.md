# Spezifikation: Projektdatei `.tronic`, Format 2

Implementierung: `crates/tronic-project/src/format.rs`. Status: **implementiert und getestet.**

## Aufbau

UTF-8-JSON. Die Prüfsumme gilt für die exakten Bytes des Werts `project`, wie sie in der Datei stehen.

```json
{
  "format": "tronicproject",
  "format_version": 4,
  "checksum": { "algorithm": "sha-256", "value": "<64 Hex-Zeichen>" },
  "project": {
    "id": "<UUID v4>",
    "name": "Netzteil",
    "description": "",
    "created_at": "2026-11-04T10:00:00Z",
    "modified_at": "2026-11-04T10:00:00Z",
    "schematic": { }
  }
}
```

| Feld | Regel |
|---|---|
| `name` | Nach Trimmen 1 bis 120 Unicode-Zeichen, keine Steuerzeichen |
| `description` | Höchstens 4000 Unicode-Zeichen |
| Zeitstempel | RFC 3339 |

## Laden

1. Größe höchstens 512 MiB, sonst `TooLarge`.
2. JSON und `format` prüfen, sonst `NotAProject`.
3. `format_version` höher als unterstützt: `UnsupportedVersion`. Datei wird nicht verändert.
4. Prüfsumme vergleichen, sonst `ChecksumMismatch`.
5. Inhalt validieren.
6. **Anpassen an die neue Version** (beschlossen am 10.12.2026): Ist die Datei in einem älteren Format geschrieben, oder hat das Laden fehlende Angaben mit Voreinstellungen ergänzt, speichert TronicCAD sie beim Öffnen sofort im neuesten Format (`format::upgrade_needed`, `ProjectSession::open_checked` und `upgrade_file`). Die alte Datei bleibt als `.bak` daneben, die Statuszeile sagt es. Bei gleichem Format wird nur gespeichert, wenn dabei nichts aus der Datei verloren geht: Felder einer neueren Version bleiben so unberührt. Hat die Datei sich inzwischen geändert, wird nicht überschrieben; das Projekt gilt dann als ungespeichert. Liegt für die Datei eine Wiederherstellung vor, wird nicht angepasst, bis darüber entschieden ist. Eine ältere TronicCAD-Version kann eine so angepasste Datei womöglich nicht mehr öffnen; die `.bak` bleibt für sie lesbar.

## Speichern

1. Bytes in temporäre Datei im Zielordner schreiben und auf die Platte zwingen.
2. Vorhandene Datei nach `<name>.bak` kopieren. Es gibt genau eine Generation.
3. Temporäre Datei über das Ziel umbenennen.

Absturzfolge: Es bleibt immer eine vollständige Fassung erhalten.

## Konflikterkennung

Die Sitzung merkt sich den SHA-256 der gesamten Datei. Vor dem Speichern wird er mit der Platte verglichen. Bei Abweichung gibt es `Conflict`, bis der Benutzer ausdrücklich überschreibt. Das ist optimistisch: Zwischen Vergleich und Umbenennen bleibt ein sehr kleines Zeitfenster. Für echte gleichzeitige Bearbeitung sind Sperren und Bearbeitungsbereiche in Phase 7 vorgesehen.

## Weiterentwicklung

Jede inhaltliche Änderung erhöht `format_version` und bekommt eine Migration, ältere Dateien müssen lesbar bleiben. Format 2 ergänzt `schematic` ([docs/specs/schematic.md](schematic.md)). Dateien in Format 1 werden gelesen, gespeichert wird in Format 2, die alte Fassung bleibt als `.bak` erhalten. Format 3 ergänzt `board` ([pcb.md](pcb.md)). Format 4 ergänzt `board.mechanics` sowie `body` und `model` je Footprint ([view3d.md](view3d.md)). Fehlende Angaben laden mit Voreinstellungen, gespeichert wird immer im neuesten Format. Optionale Felder mit Voreinstellung erhöhen die Version nicht. Ein Beispiel ist `locked` je Bauteil der Leiterplatte, das nur geschrieben wird, wenn es gesetzt ist. Eine ältere Programmversion übergeht es beim Lesen und verliert die Sperre beim Speichern. Ebenso optional sind `board.profile` (das angewendete Fertigerprofil mit Quelle, Datum, Revision und den damals gesetzten Werten) und in `board.rules` die Felder `min_via_drill` und `min_via_annular_ring`. Eine ältere Version übergeht sie; die Via-Regeln fallen dann auf die allgemeinen zurück. Ebenso optional sind `manufacturer` und `part_number` je Bauteil im Schaltplan. Ebenso optional ist `board.drawings`: Linien, Flächen und Text auf Bestückungsdruck, Lötstopp, Paste, Mechanik, Dokumentation und Sperrflächen ([pcb.md](pcb.md)). Eine ältere Version übergeht sie und verliert sie beim Speichern. Ebenso optional sind `reference_at` und `value_at` je Bauteil im Schaltplan sowie `reference_at` je Bauteil der Leiterplatte: die Lage von Referenz und Wert, wenn der Benutzer sie verschoben hat ([schematic.md](schematic.md), [pcb.md](pcb.md)). Eine ältere Version setzt die Texte wieder an ihren Standardplatz. Ebenso optional ist `shape` je Körperteil eines Footprints (`chamfered`, `gull_wing`, `ball`): die Form aus einer Maßtabelle ([package-dimensions.md](package-dimensions.md)). Eine ältere Version zeigt den umschließenden Quader und verliert die Form beim Speichern. Ebenso optional sind `schematic.frame` (Zeichnungsrahmen: Format, Schriftfeld-Vorlage, Werte, Logo als base64) und `format` je Blatt ([drawing-frame.md](drawing-frame.md)). Eine ältere Version zeigt keinen Rahmen und verliert ihn beim Speichern. Neu in `board.drawings` ist die Form `graphic` (SVG-Grafik als Flächen mit Löchern, 05.12.2026). **Eine Version vor dem 05.12.2026 kann ein Projekt, das eine solche Grafik enthält, nicht öffnen** (unbekannte Form); Projekte ohne Grafik bleiben für sie lesbar. Die Formatversion wurde dafür nicht erhöht. Ebenso neu sind die Zeichnungslagen `copper_top` und `copper_bottom` (Text und Grafik im Kupfer) und das Feld `mask_open` je Zeichnung, das nur geschrieben wird, wenn es gesetzt ist. Auch ein Projekt mit Kupfer-Zeichnungen kann eine ältere Version nicht öffnen.

**Offene Entscheidung vor Phase 6:** „Speichern unter“ behält heute die Projekt-ID, zwei Kopien sind also nicht unterscheidbar. Für die Synchronisierung muss eine Kopie eine neue Identität erhalten.
