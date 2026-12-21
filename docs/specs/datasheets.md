# Datenblätter zuordnen (Etappe D5)

Entscheidungen vom 20.12.2026: Liste mit Vorschlägen, der Nutzer hakt an. Erkannt wird am Dateinamen und am Text der ersten Seite, ohne KI und ohne Internet. Die eigenen PDFs werden auch für platzierte Teile der TronicCAD-Bibliothek angeboten; diese Bibliothek selbst bleibt unverändert.

## Bedienung

- **Werkzeuge > Datenblätter zuordnen …** zeigt
  - die Symbole der eigenen Bibliotheken ohne Datenblatt oder mit einem Datenblatt, dessen Datei fehlt. Teile mit Vorschlag stehen oben. Versorgungssymbole und Teile mit Weblink stehen nicht in der Liste;
  - je Teil eine Auswahl: Vorschläge zuerst, darunter alle weiteren PDFs der eigenen Bibliotheken. Der beste Vorschlag ist eingestellt, aber nicht angehakt. Wer eine Datei von Hand wählt, hakt das Teil damit an;
  - woran der Vorschlag erkannt wurde und „Ansehen“ zum Öffnen des PDF;
  - die PDFs, die kein Symbol nennt, mit Hinweis, wenn die erste Seite keinen Text hat oder nicht lesbar ist.
- **Eigenschaften eines platzierten Bauteils** (Schaltplan und Leiterplatte): Hat es kein Datenblatt oder nur einen Weblink, stehen unter dem Feld bis zu drei passende PDFs. Ein Klick verknüpft das Bauteil im Projekt, mit Rückgängig.

## Erkennung

Code: `tronic_library::datasheet_match`.

- Verglichen werden Name, Standardwert und Artikelnummer des Symbols, bei platzierten Teilen auch der Wert.
- Als Typ zählt ein Wort ab 4 Zeichen mit Buchstaben und Ziffern. Werte (`100n`, `16MHz`) und Gehäusenamen (`SOIC8`, `TO220`) zählen nicht.
- Aufzählungen werden ergänzt: `ATmega48A/88A/328P` nennt auch den ATmega328P. `LM-358` gilt als `LM358`, `SN74HC595` auch als `74HC595`.
- Eine Variante passt, wenn das kürzere Wort mindestens 5 Zeichen hat und die Endung mit einem Buchstaben beginnt: `LM358` und `LM358DR`, nicht `LM358` und `LM3580`.
- Reihenfolge: Dateiname vor erster Seite, gleicher Typ vor Variante, dann die Bibliothek des Teils.
- Ein PDF über 40 MB oder eines, das länger als 20 Sekunden braucht, wird nur nach dem Dateinamen beurteilt. Gelesene Seiten bleiben bis zum Programmende im Speicher, solange die Datei gleich bleibt.

## Speicherung

- Ein PDF aus einer anderen eigenen Bibliothek wird in die Bibliothek des Teils kopiert. Gleicher Inhalt wird nicht doppelt abgelegt (`store_datasheet`).
- In der Symboldatei steht ein Datenblatt aus dem eigenen Ordner als `datasheets/<Datei>`. So bleibt die Verknüpfung gültig, wenn der Bibliotheksordner umzieht. Ältere Symbole mit vollem Pfad werden beim Lesen über den Dateinamen gefunden, wenn die Datei am alten Ort fehlt.
- Im Projekt steht weiter der volle Pfad. Projekte mit einer Kopie des Symbols ändern sich nicht von selbst; **Bibliotheksteile aktualisieren …** zeigt die Änderung als „Angaben“.

## Schnittstelle

| Befehl | Wirkung |
|---|---|
| `datasheet_overview()` | Bibliotheken, PDFs und Teile ohne Datenblatt mit Vorschlägen; ändert nichts |
| `datasheet_assign(choices)` | Speichert die angehakten Verknüpfungen. Nur PDFs aus den eigenen Ordnern. Fehler: `library.datasheetGone` |
| `datasheet_suggestions(names)` | Passende PDFs für ein platziertes Teil |

## Grenzen

- Eine gescannte erste Seite ohne Text wird nicht gelesen (keine Texterkennung).
- Die Erkennung schlägt nur vor. Ob das Datenblatt zum Teil gehört, entscheidet der Nutzer.
- Eine TronicCAD-Version vor Etappe D5 kann ein Datenblatt, das als `datasheets/<Datei>` gespeichert ist, nicht öffnen; das Symbol selbst liest es.
- Das Zuordnen in der Bibliothek hat kein Rückgängig; im Symboleditor lässt sich das Feld leeren.

## Nachweise

- `crates/tronic-library/src/datasheet_match.rs`: Typen, Aufzählungen, Varianten, Werte und Gehäuse.
- `crates/tronic-project/src/library_folder.rs`: Verknüpfung nach dem Umzug der Bibliothek.
- `apps/desktop/src-tauri/src/datasheet_files.rs`: Vorschläge, Zuordnen, abgelehnte Dateien.
- `apps/desktop/src/library/datasheets.test.tsx`, `apps/desktop/e2e/base_library.mjs`.
