# Snippets im Schaltplan

**Stand 05.12.2026: umgesetzt (Auftrag vom 05.12.2026).**

Ein Snippet ist ein Stück Schaltplan, das als Datei gespeichert ist: Bauteile, Leitungen, Busse, Labels, Nicht-verbunden-Marken und Verbindungspunkte. Es lässt sich in jedes Projekt wieder einsetzen, ähnlich wie in Altium.

Entscheidungen vom 05.12.2026:
- Snippets gibt es nur für den Schaltplan.
- Die Dateien liegen in `Dokumente\TronicCAD\Snippets`. Der Ordner ist in den Einstellungen (Schaltplan) und in „Snippets verwalten“ änderbar, auch auf ein Netzlaufwerk für ein Team.
- Beim Einfügen bekommen die Bauteile die nächste freie Referenz (R1 vorhanden → das eingefügte R1 wird R2).

## Bedienung

| Wo | Eintrag | Wirkung |
|---|---|---|
| Rechtsklick im Schaltplan (Auswahlwerkzeug) | Markierte Bauteile als Snippet speichern … | Dialog mit Name und Beschreibung. Ohne Markierung ausgegraut. Ein Rechtsklick auf ein nicht markiertes Element markiert es zuerst. |
| Rechtsklick im Schaltplan | Snippet einfügen … | Öffnet die Snippet-Liste am linken Rand. |
| Bearbeiten (nur im Schaltplan) | dieselben zwei Einträge | wie oben |
| Werkzeuge | Snippets verwalten … | Fenster mit Liste, Vorschau, Name und Beschreibung ändern, Löschen (mit Rückfrage), „Neu aus Markierung“, Ordner wählen oder zurück auf den Standard |

Die Liste am linken Rand zeigt je Snippet Name, Vorschaubild, Beschreibung, Erstelldatum, Programm, Inhalt (Bauteile, Leitungen, Labels), Referenzen und Dateinamen. Ein Suchfeld filtert nach allen Wörtern in Name und Beschreibung. Wird ein Snippet gewählt, schließt sich die Liste und das Snippet hängt halbdurchsichtig an der Maus, mit der linken oberen Ecke am Rasterpunkt. Ein Klick setzt es als **ein** Rückgängig-Schritt ab und markiert das Eingesetzte. Esc oder die rechte Maustaste brechen ab.

## Dateiformat

`*.tronicsnippet`, JSON (UTF-8), eine Datei je Snippet. Der Dateiname folgt dem Namen; ist er belegt, wird „Name (2)“ usw. vergeben. Zeichen, die Windows im Dateinamen nicht erlaubt, werden ersetzt.

```json
{
  "format": "tronic-snippet",
  "version": 1,
  "name": "RC-Tiefpass",
  "description": "1 kHz, erster Ordnung",
  "created": "2026-12-05",
  "program": "TronicCAD 0.1.0",
  "clip": { "components": [], "wires": [], "buses": [], "labels": [], "no_connects": [], "junctions": [] },
  "symbols": []
}
```

- `clip` ist dieselbe Form wie die Zwischenablage des Editors (`Clip` in `tronic-schematic`). Beim Speichern wird sie so verschoben, dass die linke obere Ecke im Ursprung auf dem 50-mil-Raster liegt.
- `symbols` enthält die Symbole aller Bauteile, damit das Snippet in einem Projekt ohne diese Symbole funktioniert. Fehlen sie dort, kommen sie beim Einsetzen mit; vorhandene Symbole gleicher ID werden nicht überschrieben.
- `created` ist leer oder `JJJJ-MM-TT`. `program` dient nur der Anzeige.
- Ein Snippet mit höherer `version` wird abgelehnt (`snippet.newerFormat`), statt Teile still zu verlieren.

## Prüfungen (Backend, `crates/tronic-project/src/snippet.rs`)

| Prüfung | Grenze | Fehlercode |
|---|---|---|
| Name | 1 bis 80 Zeichen, ohne Steuerzeichen | `snippet.invalidName` |
| Beschreibung | höchstens 2000 Zeichen | `snippet.invalidDescription` |
| Inhalt | mindestens 1, höchstens 20 000 Elemente | `snippet.empty`, `snippet.tooLarge` |
| Bauteile | jedes Symbol muss im Projekt bzw. in der Datei stehen und gültig sein | `snippet.unknownSymbol` |
| Dateiname aus der Oberfläche | nur ein einfacher Name mit Endung `.tronicsnippet`, kein Pfad | `snippet.notASnippet` |
| Dateiinhalt | lesbares JSON im obigen Format | `snippet.unreadable` |
| Ordner | muss existieren | `snippet.folderMissing`, `snippet.noFolder` |

Dateien im Ordner, die nicht gelesen werden können, verhindern die Liste nicht; sie werden unter der Suche genannt. Geschrieben wird atomar (Ersetzen per Umbenennen), wie bei Projektdateien.

## Schnittstelle (Tauri-Befehle, `src-tauri/src/snippets.rs`)

| Befehl | Parameter | Ergebnis |
|---|---|---|
| `snippets_folder` | – | `{ path, default }` |
| `snippets_set_folder` | `path` oder `null` (Standard) | `{ path, default }`; Einstellung `snippet_folder` |
| `snippets_list` | – | `{ snippets: [{ file, snippet }], unreadable: [file] }` |
| `snippet_save` | `name`, `description`, `created`, `clip` | Dateiname |
| `snippet_rename` | `file`, `name`, `description` | neuer Dateiname |
| `snippet_delete` | `file` | – |
| `snippet_place` | `file`, `sheet`, `delta` | `{ view, created }` wie `schematic_apply` |

`snippet_place` fügt fehlende Symbole hinzu und setzt den Inhalt mit dem bestehenden Befehl `Paste` ein; die Referenzen vergibt dabei der `ReferenceAllocator`.

## Tests

- Rust: Speichern und Laden, eindeutige Dateinamen, Umbenennen, Löschen, abgelehnte Pfade und Formate (`snippet.rs`).
- Oberfläche: `src/schematic/Snippets.test.tsx` (Suche, Datum, Referenzen, Speichern-Dialog, Liste, Verwaltung mit Rückfrage beim Löschen, Ordnerwahl).

## Noch nicht enthalten

- Snippets für die Leiterplatte.
- Drehen oder Spiegeln des Snippets, solange es an der Maus hängt.
- Ordnerstruktur (Kategorien) innerhalb des Snippet-Ordners; es wird nur die oberste Ebene gelesen.
