# Spezifikation: Bibliothek als eigener Download (Etappe D3)

Stand 20.12.2026. Code: `crates/tronic-update` (`library.rs`, `library_files.rs`, Werkzeug `tronic-release`), `apps/desktop/src-tauri/src/library_download.rs`, `apps/desktop/src/library/LibraryDownloadCard.tsx`, `scripts/library_release.mjs`.

**In Betrieb seit 20.12.2026.** Repository `Tronic3D/TronicCAD-Bibliothek`, Fassung 1 (Basisbibliothek 9.0.9) veröffentlicht. Live gegen GitHub geprüft am 20.12.2026 (Windows, Debug-Bau): ohne vorhandene Bibliothek 620 MB geladen, geprüft und eingelesen in 98 s; mit der Bibliothek des Setups in 66 s, jeweils 22 544 Symbole und 15 179 Footprints. Die Adresse ist im Workflow „Release packages“ und in der Anleitung für das Windows-Setup eingetragen. Nicht geprüft unter Linux und macOS. Jede weitere Fassung braucht eine eigene Freigabe.

## Entscheidungen (20.12.2026)

1. **Ablage:** ein eigenes GitHub-Repository nur für die Bibliothek, vorgesehen `Tronic3D/TronicCAD-Bibliothek`. So bleibt `releases/latest` des Programms unberührt.
2. **Setup:** Die Bibliothek bleibt im Windows-Setup. Der Download bringt nur Neues. Linux und macOS laden sie einmal ganz.
3. **Suche:** einmal täglich zusammen mit der Update-Suche, derselbe Schalter. Es erscheint nur ein Hinweis, geladen wird auf Klick.

## Bedienung

- Statuszeile: „Neue TronicCAD-Bibliothek verfügbar“, der Klick öffnet **Einstellungen > Bibliotheken**.
- Dort stehen unter der TronicCAD-Bibliothek die verwendete Fassung, die Neuerungen, die Größe des Downloads und der Platzbedarf, dazu **Laden und verwenden** und **Nach neuer Fassung suchen**. „Jetzt suchen“ bei den Updates sucht auch hier.
- Beim Laden stehen Fortschritt und **Anhalten**. Danach wird die neue Fassung sofort verwendet, ohne Neustart.
- Bestehende Projekte ändern sich nicht, sie enthalten eigene Kopien. Wer Teile nachziehen will, nimmt „Bibliotheksteile aktualisieren“ ([library-care.md](library-care.md)).
- Die Größe ist eine Obergrenze: Trägt die vorhandene Bibliothek noch keine Fassungsnummer, zeigt sich erst beim Laden, was schon da ist.

## Aufbau auf dem Server

| Datei | Inhalt | Geschützt durch |
|---|---|---|
| `library.json` | signiertes Manifest: Reihenfolge, Fassung, Name, nötige TronicCAD-Version, Neuerungen in vier Sprachen, Adresse, Größe und SHA-256 des Verzeichnisses | Ed25519 mit den Schlüsseln der Programm-Updates |
| `library-<n>.index.gz` | Verzeichnis aller Dateien mit Pfad, Größe, SHA-256, nach Paketen geordnet | SHA-256 im Manifest |
| `library-<n>-<nnn>.pack` | die Dateien eines Pakets hintereinander, gemeinsam mit gzip gepackt, rund 64 MB | SHA-256 jeder Datei im Verzeichnis |

- Einmal veröffentlichte Pakete bleiben unverändert liegen. Eine neue Fassung bringt Pakete nur mit neuen und geänderten Dateien; das neue Verzeichnis nennt auch die älteren Pakete weiter, aus denen noch etwas gebraucht wird. Überholte Dateien darin sind mit `old` markiert.
- Wird aus einem alten Paket weniger als die Hälfte noch gebraucht, kommen seine restlichen Dateien in ein neues Paket.
- Adresse beim Bauen: `TRONICCAD_LIBRARY_URL`, vorgesehen `https://github.com/Tronic3D/TronicCAD-Bibliothek/releases/latest/download`. Ohne sie sucht das Programm nicht und sagt das. Das Manifest liegt nur am neuesten Release; die Pakete werden mit der festen Adresse ihres Releases genannt.
- Gemessen am 20.12.2026 mit der Bibliothek des Setups: 44 811 Dateien, 15 Pakete, 619 MB, Verzeichnis 2,2 MB. GitHub erlaubt 1000 Dateien je Release und unter 2 GiB je Datei.
- Derselbe Bestand im echten Programm (Debug-Bau, lokaler Server): ohne vorhandene Bibliothek 619 MB geladen, geprüft und eingelesen in 66 s; mit der Bibliothek des Setups 0 MB geladen, alles übernommen in 44 s.

## Regeln

1. Zuerst die Signatur, dann alles andere. Ein Manifest der Programm-Updates gilt nicht als Bibliothek und umgekehrt (Feld `content`).
2. Die Reihenfolge (`sequence`) darf nie kleiner sein als die zuletzt gesehene. Angeboten wird nur eine höhere Fassung.
3. Ein **Ablaufdatum gibt es nicht**, anders als beim Programm: Eine alte Bibliothek ist kein Sicherheitsrisiko, und ohne Frist entsteht keine dauernde Pflicht zum Neusignieren. Folge: Wer den Server beherrscht, kann eine neue Fassung verschweigen, aber keine falsche unterschieben.
4. Braucht eine Fassung ein neueres TronicCAD (`min_app`), wird sie genannt, aber nicht angeboten.
5. Nur https, wie beim Programm-Update; Weiterleitungen nur zu GitHub.
6. Pfade im Verzeichnis: nur `tronic-library.json` und Dateien direkt in `symbols`, `footprints`, `3dmodels`, `datasheets`, `LIZENZEN`. Keine Unterordner, keine Gerätenamen, keine zwei Namen, die sich nur in Groß- und Kleinschreibung unterscheiden. Sonst wird das ganze Verzeichnis abgelehnt.
7. Jede Datei wird beim Schreiben gehasht; eine falsche bleibt nicht liegen.

## Ablauf beim Laden

1. Gearbeitet wird in `library-versions/new` im lokalen Datenordner (Windows: `%LOCALAPPDATA%\com.troniccad.desktop`). Der Programmordner wird nie verändert.
2. Dateien, die schon stimmen, werden übernommen: aus einem angehaltenen Versuch, dann aus der verwendeten Bibliothek. Aus dem Setup werden sie kopiert, aus einer selbst geladenen Fassung verknüpft (kein doppelter Platz).
3. Geladen werden nur Pakete, in denen noch etwas fehlt, und gleich beim Empfang entpackt.
4. Erst wenn alle Dateien stimmen, bekommt der Ordner seine Nummer (`library-versions/<n>`), wird eingelesen und verwendet. Lässt er sich nicht lesen, bleibt die bisherige Bibliothek.
5. Beim nächsten Start werden andere geladene Fassungen entfernt, ein angehaltener Versuch nach 14 Tagen.

Beim Start gilt die höhere Fassung von Setup und Download, bei Gleichstand die des Setups. Ein neueres Setup löst eine ältere geladene Fassung also ab.

## Fassung im Setup

`scripts/setup.mjs --library <Ordner> --library-index <library-n.index.gz>` prüft jede Datei gegen das Verzeichnis und vermerkt die Fassung (`tronic-library-version`, `tronic-library-index.json.gz`). Ohne die Angabe zählt die Bibliothek als Fassung 0: Jede veröffentlichte wird angeboten, geladen wird trotzdem nur, was sich unterscheidet.

## Befehle

| Befehl | Aufgabe |
|---|---|
| `library_download_status` | Fassung, Angebot, letzte Suche, letzter Fehler, ob geladen wird |
| `library_download_check` | jetzt suchen |
| `library_download_install` | laden und verwenden; Ereignis `library-download-progress` mit `done` und `total` |
| `library_download_cancel` | anhalten |

## Grenzen

- Auf der Festplatte liegt die Bibliothek nach dem ersten Download unter Windows zweimal: im Programmordner und im Datenordner, je rund 1 GB.
- Der freie Platz wird nicht vorher geprüft; ist die Platte voll, bricht das Laden mit der Meldung des Systems ab, und die bisherige Bibliothek bleibt.
- „Anhalten“ wirkt beim nächsten empfangenen Stück. Antwortet der Server gar nicht mehr, kann das bis zum Ende der Wartezeit dauern.
- Geteilte Bauteile (D4) kommen mit diesem Download: Angenommene Einreichungen werden mit `tronic-accept` in den Quellordner der Bibliothek übernommen und sind damit in jeder folgenden Fassung und im Setup ([sharing.md](sharing.md#auslieferung-angenommener-bauteile-d4)).
