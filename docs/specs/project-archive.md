# Projektarchiv

Stand: 15.11.2026. Anforderung G1 „Projektarchivierung“ (ROADMAP, Phase 1).

Ein Projektarchiv ist eine einzelne ZIP-Datei, die ein Projekt mit allem enthält, was es außerhalb seiner Projektdatei braucht. Damit lässt sich ein Projekt sichern, weitergeben oder auf einem anderen Rechner wiederherstellen. Die Datei lässt sich auch mit jedem ZIP-Programm öffnen.

Code: `crates/tronic-project/src/archive.rs` (Archiv) und `zip.rs` (Lesen und Schreiben des ZIP-Formats). Befehle `project_archive` und `project_restore_archive` in `apps/desktop/src-tauri/src/lib.rs`. Menü **Datei → Projekt archivieren …** und **Datei → Archiv wiederherstellen …**.

## Inhalt

| Eintrag | Inhalt |
|---|---|
| `tronic-archive.json` | Verzeichnis des Archivs |
| `<Name>.tronic` | das Projekt, wie es gerade im Editor steht, auch mit ungespeicherten Änderungen |
| `files/datasheets/<n>-<Datei>` | jedes lokale Datenblatt, auf das ein Bauteil oder Symbol verweist |
| `files/models/<n>-<Datei>` | jede lokale 3D-Modelldatei, auf die ein Symbol verweist |

3D-Modelle, die in Footprints importiert wurden, stehen schon in der Projektdatei. Verweise auf Webadressen bleiben Verweise. Lokale Dateien, die nicht mehr da sind, werden im Verzeichnis als fehlend aufgeführt und nach dem Archivieren gemeldet. Das Archiv entsteht trotzdem.

Das Verzeichnis (`format: "tronicarchive"`, `format_version: 1`) nennt:

- die Zeit der Erstellung in UTC und die Programmversion;
- Name und ID des Projekts sowie den Namen der Projektdatei;
- je Eintrag den Pfad im Archiv, die Größe, die SHA-256-Prüfsumme, die Art (`project`, `datasheet`, `model`) und den ursprünglichen Verweis;
- die fehlenden Verweise mit ihrer Art.

Die Einträge werden mit Deflate gepackt. Dateinamen sind UTF-8. Jede Datei darf höchstens 1 GiB groß sein, das Archiv insgesamt höchstens 2 GiB, damit kein ZIP64 nötig ist. Geschrieben wird atomar: Erst wenn das Archiv vollständig ist, ersetzt es die Zieldatei.

Die Projektdatei auf der Festplatte wird beim Archivieren nicht verändert und nicht gespeichert.

## Wiederherstellen

Der Benutzer wählt ein Archiv. Das Projekt entsteht im Projektordner in einem eigenen Unterordner mit dem Namen des Projekts. Gibt es den Ordner schon, wird abgelehnt; es wird nichts überschrieben.

Vor dem Entpacken prüft TronicCAD:

1. Das Archiv ist eine ZIP-Datei mit `tronic-archive.json` in einer bekannten Formatversion.
2. Jeder Pfad im Verzeichnis ist ein einfacher relativer Pfad: kein `..`, kein Laufwerk, kein absoluter Pfad, keine Steuerzeichen.
3. Das Archiv enthält genau die Einträge des Verzeichnisses, keine weiteren.
4. Jeder Eintrag hat beim Entpacken genau die angegebene Größe und Prüfsumme. Entpackt wird höchstens die angegebene Größe; ein Eintrag, der mehr liefert, wird abgelehnt (Schutz vor „ZIP-Bomben“).
5. Die Projektdatei besteht ihre eigene Integritätsprüfung.

Entpackt wird zuerst in einen temporären Ordner im Projektordner. Erst wenn alles geprüft und geschrieben ist, wird er in den endgültigen Namen umbenannt. Ein Fehler lässt deshalb nichts Halbes zurück.

Die Verweise der Bauteile und Symbole auf mitgelieferte Dateien zeigen danach auf die entpackten Dateien im neuen Ordner. Das Projekt behält seine ID und wird anschließend geöffnet.

## Fehler

Fehler kommen als Code mit Parametern und werden in vier Sprachen angezeigt:

- `project.invalidArchive` mit einer technischen Angabe, was nicht stimmt;
- `project.alreadyExists`, wenn der Zielordner schon da ist;
- `project.io` bei Lese- und Schreibfehlern;
- `project.tooLarge`, wenn eine Datei oder das Archiv die Grenzen überschreitet.

## Nicht umgesetzt

- Archive mit ZIP64, also über 2 GiB.
- Verschlüsselte Archive.
- Automatisches, regelmäßiges Archivieren. Dafür gibt es die automatischen Sicherungen ([autosave.md](autosave.md)).

## Nachweise

- Unit-Tests in `crates/tronic-project/tests/archive.rs`:
  - Hin und zurück mit Datenblatt und 3D-Verweis.
  - Fehlende Dateien und Webadressen.
  - Ablehnung von Pfaden mit `..`, fremden Einträgen, falschen Prüfsummen und zu großen Einträgen.
  - Kein Überschreiben eines vorhandenen Ordners, nichts Halbes nach einem Fehler.
- Ein Test liest ein Archiv mit der ZIP-Bibliothek von Python (`TRONICCAD_VERIFY_PYTHON`), damit es auch für andere Programme lesbar ist.
- E2E-Test `e2e/archive.mjs`: Archivieren und Wiederherstellen über das Menü, Bericht in vier Sprachen.
