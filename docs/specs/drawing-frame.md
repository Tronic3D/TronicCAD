# Zeichnungsrahmen, Schriftfeld, PDF und Druck

**Stand 04.12.2026: umgesetzt (Teil 2 von Etappe 2, Auftrag vom 30.11.2026; Automatik nach Auftrag vom 04.12.2026).**

Entscheidungen vom 30.11.2026:
- Der Editor bekommt Stufe A (Dialog) und Stufe B (grafischer Vorlagen-Editor).
- Noto-Schriften werden mitgeliefert.
- Rahmen, PDF und Druck gibt es vorerst nur für den Schaltplan; die Leiterplatte folgt später.

## Blattformate und Rahmen

`crates/tronic-schematic/src/frame.rs`. Das Papier liegt mit der linken oberen Ecke im Ursprung des Blatts (nm, Y nach unten).

| Reihe | Formate | Rahmen |
|---|---|---|
| ISO 216 | A4 bis A0, quer oder hoch | ISO 5457, siehe unten |
| ANSI | A (8,5 × 11 in) bis E (34 × 44 in) | Rand 0,5 in auf allen Seiten, Felder wie bei ISO. **Nicht gegen ASME Y14.1 geprüft.** |
| ARCH | A (9 × 12 in) bis E (36 × 48 in), E1 (30 × 42 in) | wie ANSI |

ISO-Rahmen nach ISO 5457:
- Ränder: links 20 mm (Heftrand), sonst 10 mm.
- Linien: Rahmen 0,7 mm, Feldstriche 0,35 mm.
- Mittenmarken vom Papierrand bis 5 mm in den Rahmen.
- Felder zu 50 mm, gezählt ab der Mitte; das äußerste Feld nimmt den Rest.
  - Anzahl je Seite: 2 · rund(Papierseite / 100 mm). Das ergibt die belegten Werte A0 24 × 16 bis A4 6 × 4; ein Test prüft alle.
  - Buchstaben senkrecht von oben, ohne I und O (danach AA, BB …); Ziffern waagerecht von links.
  - Schrifthöhe 3,5 mm, mittig im Rand.

Quellen:
- cadsetterout.com (EN ISO 5457:1999)
- Leseprobe ISO 5457:1980 (iteh)
- NPTEL-Kursunterlagen

Die Normtexte selbst lagen nicht vor.

## Schriftfeld

- Eine Vorlage (`TitleBlockTemplate`) besteht aus Größe, Linien, Texten und einer Logo-Fläche. Sie sitzt in der rechten unteren Ecke des Rahmens.
- Texte enthalten Platzhalter:
  - `{title}` und die anderen Werte, die der Benutzer einträgt;
  - `{sheet}`, `{sheets}`, `{sheet_name}`, die das Programm einsetzt;
  - `{label.title}` für den Feldnamen in der Sprache der Oberfläche. Die Namen übergibt die Oberfläche; das Backend erzeugt keinen Anzeigetext.
- Mitgeliefert sind zwei Vorlagen:
  - **ISO 7200**, 180 × 32 mm, damit sie auf A4 hoch passt. ISO 7200 selbst nennt keine Breite.
    - Seit 06.12.2026 kompakter (vorher 180 × 40 mm): Feldnamen 1,8 mm, Werte 2,5 mm, Sachnummer und Titel 3,5 mm fett, die Schrifthöhen nach ISO 3098. Das Datumsfeld ist 35 mm breit, damit „JJJJ-MM-TT“ hineinpasst.
    - Ein Test prüft, dass typische Werte (Datum, lange Sachnummer, Revision, Status) in ihre Zellen passen.
    - Projekte, die die alte Vorlage schon enthalten, behalten sie: Die Vorlage ist im Projekt gespeichert und wird nicht still geändert. Wer die neue will, wählt im Dialog „Zeichnungsrahmen“ die Vorlage „ISO 7200“ erneut. Eigene Vorlagen bleiben unverändert.
  - **ANSI**, 6,25 × 1,75 in.
- Felder der ISO-Vorlage:
  - Pflicht nach ISO 7200 (Leseprobe ISO 7200:2004): Rechtlicher Eigentümer, Sachnummer, Ausgabedatum, Blatt.
  - Üblich: Titel, Ersteller, Freigabe, Dokumentart.
  - Freiwillig: Revision, Ergänzender Titel, Abteilung, Dokumentstatus, Sprache, Blattname.
- Datum: Ein neuer Rahmen bekommt das heutige Datum im Format JJJJ-MM-TT.
- Logo: PNG oder JPEG bis 200 KiB, als base64 in der Projektdatei. Es wird in seine Fläche eingepasst, das Seitenverhältnis bleibt.

Grenzen beim Speichern (`FrameError`, Codes `frame.*`):
- höchstens 40 Werte zu je 200 Zeichen;
- höchstens 400 Linien und Texte;
- Schrifthöhe über 0 und bis 50 mm;
- alles innerhalb der Vorlage, und die Vorlage passt in den Rahmen des Formats, auch bei einem eigenen Format eines Blatts.

## Bedienung

- **Werkzeuge > Zeichnungsrahmen …** (Stufe A; bis 04.12.2026 im Menü Datei):
  - Format, Ausrichtung, Vorlage, Werte des Schriftfelds, Logo, Vorschau.
  - „Blatt … bekommt ein eigenes Format“ setzt das Format nur für das aktuelle Blatt.
  - „Rahmen entfernen“ nimmt ihn wieder weg.
  - Pflichtfelder sind mit * markiert. Ein leeres Pflichtfeld wird genannt, hält aber nicht auf.
  - Jede Übernahme ist ein Bearbeitungsschritt mit Rückgängig (`SetFrame`, `SetSheetFormat`).
- **Vorlage bearbeiten …** (Stufe B):
  - Werkzeuge: Auswählen, Linie, Text, Logo-Fläche. Punkte rasten auf 0,5 mm ein, fast waagerechte oder senkrechte Linien werden gerade.
  - Ein Text hat Inhalt, Platzhalter zur Auswahl, Schrifthöhe nach ISO 3098 (1,8 bis 7 mm), Ausrichtung und Fett.
  - Entf löscht das Gewählte; Breite und Höhe der Vorlage sind änderbar.
  - „Als Datei speichern“ und „Aus Datei laden“ arbeiten mit `.tronicframe` (JSON, `format: "tronic-title-block"`, höchstens 1 MiB, wird beim Laden geprüft).
- Der Schaltplan zeigt Rahmen und Schriftfeld. „Einpassen“ und das erste Laden zeigen das ganze Blatt.
- **Datei > Schaltplan als PDF exportieren …:**
  - Alle Blätter in der Reihenfolge der Blattliste, ein Blatt je Seite, mit einem Lesezeichen je Blatt.
  - Ein Blatt mit Rahmen kommt in Originalgröße auf sein Papier. Ein Blatt ohne Rahmen kommt auf das kleinste ISO-Blatt (quer), auf das es mit 10 mm Rand passt; ist es größer als A0, wird es verkleinert.
  - Reicht die Zeichnung über das Papier, nennt der Hinweis die Blätter.
- **Datei > Schaltplan drucken …** (Strg+P): dieselben Seiten über den Druckdialog des Systems, mit dem Papierformat jeder Seite.

## Automatik (Auftrag vom 04.12.2026)

Entscheidungen des Nutzers vom 04.12.2026:
- Die Werte aus den Benutzerdaten werden **einmal beim Anlegen** übernommen und stehen dann im Projekt. Ein Knopf „Aus Benutzerdaten neu füllen“ übernimmt spätere Änderungen.
- Der Vermerk „Erstellt mit TronicCAD V…“ ist **nie entfernbar**, auch nicht in eigenen Vorlagen.

Umsetzung:
- **Rahmen für neue Projekte** (Einstellungen > Schaltplaneditor): ab Werk ISO 7200 auf A4 quer, wählbar auch ANSI oder kein Rahmen. Gespeichert als JSON eines `DrawingFrame` (oder `none`) unter `schematic_frame` in den App-Daten. Befehle `frame_default_get` → `DrawingFrame | null`, `frame_default_set(frame | null)`. Beim Speichern prüft `check()` den Rahmen; die Werte aus den Benutzerdaten und das Datum werden nicht mitgespeichert.
- **Neues Projekt** (`project_create`, neuer Parameter `today` = lokales Datum JJJJ-MM-TT der Oberfläche): Hat das Projekt noch keinen Rahmen (auch bei Beispielen und Vorlagen), bekommt es den Rahmen der Einstellungen mit Datum und Benutzerdaten. Ein ungültiges `today` wird durch das Datum in UTC ersetzt. Der Schaltplan zeigt das Blatt beim ersten Öffnen ganz; jedes weitere Blatt hat denselben Rahmen, solange es kein eigenes Format bekommt.
- **Werte aus den Benutzerdaten** (`frame_new`, `frame_profile_values`): Ersteller = Vorname Name, Abteilung = Abteilung, Rechtlicher Eigentümer = Firma, ohne Firma Vorname Name, Titel = `{project}`. Leere Angaben bleiben weg.
- **Variablen** in Werten: `{project}` (Projektname), `{program}` (z. B. „TronicCAD V0.1.0“), `{sheet}`, `{sheets}`, `{sheet_name}`. Sie werden beim Zeichnen eingesetzt, also immer aktuell. Ein Wert kann keinen anderen Wert einsetzen (keine Schleifen).
- **Vermerk:** `frame_drawing` setzt „{label.created_with} TronicCAD V<Version>“ (1,8 mm) an den unteren Rand der linken unteren Zelle des Schriftfelds, in der ISO- und ANSI-Vorlage die Zelle „Rechtlicher Eigentümer“. Er gehört zu keiner Vorlage und lässt sich deshalb nicht löschen. Die Logo-Flächen beider Vorlagen enden darüber.
- **Datei > Projektdetails** öffnet die Seite „Projekte“ mit Name, Beschreibung, Datei, Datum, Formatversion, Kennung und den Daten des Rahmens (Format, Vorlage, Logo, alle Werte). „Zeichnungsrahmen bearbeiten …“ öffnet den Rahmendialog.

## Technik

- PDF und Druck nutzen denselben Zeichencode wie der Bildschirm (`render.ts`, Papiermodus: weißes Papier, dunkle Farben, kein Raster, keine Mindestschriftgröße).
- Gezeichnet wird in einen mitschreibenden Kontext (`printout.ts`, `RecordingContext`). Er hält Linien, Flächen, Texte und Bilder in Millimetern fest; Bögen werden zu Linienzügen mit 32 Teilen je Vollkreis.
- PDF:
  - `crates/tronic-pdf` schreibt Vektorseiten mit `pdf-writer` (MIT/Apache-2.0).
  - Texte stehen in Noto Sans, Zeichen ohne Glyphe dort (Chinesisch) in Noto Sans SC. Eingebettet ist nur die Teilmenge (`subsetter`, MIT/Apache-2.0), mit Tabelle zurück zu Unicode; Text ist durchsuchbar und kopierbar.
  - Logos: PNG wird dekodiert (`png`), JPEG unverändert übernommen.
  - Ströme werden mit `miniz_oxide` gepackt.
  - Grenzen: 500 Seiten, 2 Millionen Elemente, 2000 Zeichen je Text, 20 Bilder zu je 1 MiB, Koordinaten bis 5 m.
- Druck: Jede Seite wird als SVG in einen nur beim Drucken sichtbaren Bereich gelegt. CSS gibt jeder Seite ihr Papierformat (`@page` mit Namen); nach dem Drucken wird der Bereich entfernt.
- Schriften: Noto Sans und Noto Sans SC, Regular und Bold, SIL Open Font License 1.1, unverändert in `crates/tronic-pdf/fonts`. Geladen am 30.11.2026 von github.com/notofonts mit Zustimmung des Nutzers.

## Dateiformat

- Neue optionale Felder `schematic.frame` (Format, Vorlage, Werte, Logo) und `sheet.format`. Ohne sie bleibt das Projekt wie bisher, ohne Rahmen; eine Migration ist nicht nötig.
- Eine ältere Version übergeht die Felder und verliert sie beim Speichern.

## Tests

- Rust, `tronic-schematic`:
  - Formate in nm.
  - Feldzahlen A0 bis A4.
  - Heftrand und Felder ab der Mitte, Feldbuchstaben ohne I und O.
  - Schriftfeld mit Namen, Werten und Blatt.
  - Beide Vorlagen passen in jedes Format.
  - Fehlerfälle: zu langer Wert, falsches oder zu großes Logo, Vorlage zu groß oder mit Punkten außerhalb.
  - Platzhalter; Variablen in Werten ohne Schleifen; Vermerk in jeder Vorlage, unter dem Logo.
- Rust, `tronic-pdf`:
  - Seite mit Linien und Text in zwei Schriften: A4-Seitengröße, beide Teilschriften, Lesezeichen, unter 200 KB.
  - Ein unabhängiger Leser (`pdf-extract`) findet „Netzteil 5 V“, „电源“, „Ω“ und gedrehten Fetttext wieder.
  - Ungültige Werte, ein kaputtes Bild und base64.
- Rust, Befehle:
  - Vorlagendatei speichern und laden, fremdes Format, zu große Vorlage.
  - Logo als base64, andere Dateien und zu große werden abgelehnt.
  - PDF schreiben und leeres Dokument.
  - Werte aus den Benutzerdaten (mit und ohne Firma), Rahmen für neue Projekte (ab Werk, gespeichert, keiner, beschädigt), Datum aus der Oberfläche.
- Oberfläche:
  - Mitschreibender Kontext: Transformation, Farben auf Papier, Bögen.
  - Blatt mit Rahmen in mm.
  - Seite ohne Rahmen.
  - SVG und Druckbereich.
  - Vorlagen-Editor: Einrasten, Treffen, Verschieben, Löschen, Größe.
  - Felder einer Vorlage.
  - Dialog: neuer Rahmen mit Datum, Benutzerdaten und eigenem Blattformat, abgelehnter Rahmen, Text im Editor setzen, neu füllen, Rahmen für neue Projekte.
  - Einstellungen: Raster, Einheit, Fadenkreuz, Rahmen für neue Projekte.
- Ende-zu-Ende `e2e/frame.mjs`:
  - Neues Projekt im Rahmen der Einstellungen mit Benutzerdaten, Titel aus dem Projektnamen und Vermerk.
  - Raster 25 mil und fensterfüllendes Fadenkreuz aus den Einstellungen im Schaltplan, Einstellungsseite in vier Sprachen.
  - Projektdetails zeigen den Rahmen.
  - Rahmen über das Menü setzen, Dialog in vier Sprachen ohne Überlauf, Rückgängig und Wiederholen.
  - Im Vorlagen-Editor eine Linie ziehen, einen Text mit Platzhalter setzen und die Vorlage als Datei speichern.
  - PDF exportieren: A4-Seite, eingebettete Schrift, Lesezeichen.
  - Strg+P: eine Seite im Druckbereich, danach entfernt. Den Systemdialog ersetzt der Test; echtes Drucken prüft er nicht.

## Offen (geplant)

- Rahmen für die Leiterplatte (Bestückungs- und Fertigungszeichnung).
- Lesezeichen je Bauteil und Links zwischen Blättern im PDF.
- Prüfung der ANSI- und ARCH-Rahmen gegen ASME Y14.1.
