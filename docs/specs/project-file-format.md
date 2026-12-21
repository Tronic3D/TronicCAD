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
6. **Anpassen an die neue Version** (beschlossen am 10.12.2026, Rückfrage seit 14.12.2026): Ist die Datei in einem älteren Format geschrieben, oder hat das Laden fehlende Angaben mit Voreinstellungen ergänzt (`format::upgrade_needed`, `ProjectSession::open_checked`), öffnet `project_open` sie nicht sofort, sondern antwortet mit `project.upgradeNeeded` (`from`, `to`); geöffnete Projekte bleiben dabei unberührt. Die Oberfläche fragt mit „Abbrechen“ oder „OK, speichern“. Abbrechen öffnet nichts und lässt die Datei unverändert, beim nächsten Öffnen kommt die Frage wieder. OK öffnet erneut mit `upgrade: true` und speichert im neuesten Format (`upgrade_file`); die Datei wird überschrieben, wie bei jedem Speichern bleibt der Stand davor als `.bak` daneben. Die Statuszeile sagt es. Bei gleichem Format wird nur gefragt, wenn beim Speichern nichts aus der Datei verloren geht: Felder einer neueren Version bleiben so unberührt. Hat die Datei sich inzwischen geändert, wird nicht überschrieben; das Projekt gilt dann als ungespeichert. Liegt für die Datei eine Wiederherstellung vor, wird nicht gefragt, bis darüber entschieden ist. Eine ältere TronicCAD-Version kann eine so angepasste Datei womöglich nicht mehr öffnen; die `.bak` bleibt für sie lesbar.

## Speichern

1. Bytes in temporäre Datei im Zielordner schreiben und auf die Platte zwingen.
2. Vorhandene Datei nach `<name>.bak` kopieren. Es gibt genau eine Generation.
3. Temporäre Datei über das Ziel umbenennen.

Absturzfolge: Es bleibt immer eine vollständige Fassung erhalten.

## Konflikterkennung

Die Sitzung merkt sich den SHA-256 der gesamten Datei. Vor dem Speichern wird er mit der Platte verglichen. Bei Abweichung gibt es `Conflict`, bis der Benutzer ausdrücklich überschreibt. Das ist optimistisch: Zwischen Vergleich und Umbenennen bleibt ein sehr kleines Zeitfenster. Für echte gleichzeitige Bearbeitung sind Sperren und Bearbeitungsbereiche in Phase 7 vorgesehen.

## Weiterentwicklung

Seit 21.12.2026 (0.4.0) können auf der Leiterplatte zusätzlich stehen, ohne neue Formatversion: `source` an einem Bauteil (Kennung im Schaltplan), `slot` an einem Pad und `openings` an einem Footprint ([pcb.md](pcb.md)). Sie fehlen, wenn sie nicht gebraucht werden.

Jede inhaltliche Änderung erhöht `format_version` und bekommt eine Migration, ältere Dateien müssen lesbar bleiben. Format 2 ergänzt `schematic` ([docs/specs/schematic.md](schematic.md)). Dateien in Format 1 werden gelesen, gespeichert wird in Format 2, die alte Fassung bleibt als `.bak` erhalten. Format 3 ergänzt `board` ([pcb.md](pcb.md)). Format 4 ergänzt `board.mechanics` sowie `body` und `model` je Footprint ([view3d.md](view3d.md)). Fehlende Angaben laden mit Voreinstellungen, gespeichert wird immer im neuesten Format. Optionale Felder mit Voreinstellung erhöhen die Version nicht. Ein Beispiel ist `locked` je Bauteil der Leiterplatte, das nur geschrieben wird, wenn es gesetzt ist. Eine ältere Programmversion übergeht es beim Lesen und verliert die Sperre beim Speichern. Ebenso optional sind `board.profile` (das angewendete Fertigerprofil mit Quelle, Datum, Revision und den damals gesetzten Werten) und in `board.rules` die Felder `min_via_drill` und `min_via_annular_ring`. Eine ältere Version übergeht sie; die Via-Regeln fallen dann auf die allgemeinen zurück. Ebenso optional sind `manufacturer` und `part_number` je Bauteil im Schaltplan. Ebenso optional ist `board.drawings`: Linien, Flächen und Text auf Bestückungsdruck, Lötstopp, Paste, Mechanik, Dokumentation und Sperrflächen ([pcb.md](pcb.md)). Eine ältere Version übergeht sie und verliert sie beim Speichern. Ebenso optional sind `reference_at` und `value_at` je Bauteil im Schaltplan sowie `reference_at` je Bauteil der Leiterplatte: die Lage von Referenz und Wert, wenn der Benutzer sie verschoben hat ([schematic.md](schematic.md), [pcb.md](pcb.md)). Eine ältere Version setzt die Texte wieder an ihren Standardplatz. Ebenso optional ist `shape` je Körperteil eines Footprints (`chamfered`, `gull_wing`, `ball`): die Form aus einer Maßtabelle ([package-dimensions.md](package-dimensions.md)). Eine ältere Version zeigt den umschließenden Quader und verliert die Form beim Speichern. Ebenso optional sind `schematic.frame` (Zeichnungsrahmen: Format, Schriftfeld-Vorlage, Werte, Logo als base64) und `format` je Blatt ([drawing-frame.md](drawing-frame.md)). Eine ältere Version zeigt keinen Rahmen und verliert ihn beim Speichern. Neu in `board.drawings` ist die Form `graphic` (SVG-Grafik als Flächen mit Löchern, 05.12.2026). **Eine Version vor dem 05.12.2026 kann ein Projekt, das eine solche Grafik enthält, nicht öffnen** (unbekannte Form); Projekte ohne Grafik bleiben für sie lesbar. Die Formatversion wurde dafür nicht erhöht. Ebenso neu sind die Zeichnungslagen `copper_top` und `copper_bottom` (Text und Grafik im Kupfer) und das Feld `mask_open` je Zeichnung, das nur geschrieben wird, wenn es gesetzt ist. Auch ein Projekt mit Kupfer-Zeichnungen kann eine ältere Version nicht öffnen. Ebenso optional ist `colors` je Modell eines Footprints (15.12.2026): Farbläufe `{first, color}` aus der STEP-Datei. Eine ältere Version zeigt das Modell grau und verliert die Farben beim Speichern. Ebenso optional sind `unit` und `alternate` je Bauteil im Schaltplan (19.12.2026): das gezeichnete Teil eines mehrteiligen Symbols und seine zweite Form ([multi-part-symbols.md](multi-part-symbols.md)). Teile mit derselben Referenz und demselben Symbol sind ein Bauteil. Eine ältere Version zeichnet an jeder dieser Stellen das ganze Symbol, meldet doppelte Referenzen und verliert die Angabe beim Speichern; Projekte mit mehrteiligen Symbolen deshalb nicht mit älteren Versionen bearbeiten.

**Offene Entscheidung vor Phase 6:** „Speichern unter“ behält heute die Projekt-ID, zwei Kopien sind also nicht unterscheidbar. Für die Synchronisierung muss eine Kopie eine neue Identität erhalten.
