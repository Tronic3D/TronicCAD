# Spezifikation: Fehler melden

Stand 14.12.2026.

## Ziel

Wer einen Fehler findet, einen Wunsch oder eine Frage hat, soll das aus dem Programm heraus melden können, mit den Angaben, die beim Nachstellen helfen, und ohne dass etwas ungefragt das Programm verlässt.

## Entscheidungen

- Der Knopf **Fehler melden** steht oben zwischen Versionsanzeige und Handbuch (Auftrag vom 14.12.2026).
- Das Formular folgt dem von SolidCraft: Art, Titel, Beschreibung, Anhänge als Häkchen, Vorschau.
- Bis troniccad.de einen eigenen Bug-Tracker hat, öffnet es einen **öffentlichen Issue-Entwurf auf GitHub** in `Tronic3D/TronicCAD` im Browser. Das Programm sendet selbst nichts; die Person sieht den Entwurf, meldet sich bei GitHub an und reicht ihn ein.

## Formular

| Feld | Inhalt |
|---|---|
| Art | Fehler, Verbesserungsvorschlag, Frage. Wird als GitHub-Label `bug`, `enhancement` oder `question` vorgeschlagen; GitHub setzt Labels nur für Personen mit Schreibrecht und lässt sie sonst stillschweigend weg. |
| Titel | Höchstens 200 Zeichen, keine Steuerzeichen. Leer: die erste Zeile der Beschreibung. |
| Beschreibung | Freitext; der Platzhalter fragt je Art nach dem Nötigen. |
| Systemangaben | Häkchen, vorgewählt: Version, System (`tronic_update::this_platform`), Sprache. |
| Fehlermeldungen | Häkchen, vorgewählt, wenn es welche gibt: die letzten fünf Fehlermeldungen dieser Sitzung, die als Fehlerdialog erschienen sind, mit Code und übersetztem Text. Sie liegen nur im Speicher. Meldungen, die ein Editor nur in seiner Leiste zeigt, sind nicht dabei. |

Projektdateien, Pfade außerhalb von Fehlermeldungen und Kontodaten hängt TronicCAD nicht an. Bildschirmfotos oder Dateien zieht die Person bei Bedarf selbst in den Entwurf auf GitHub. **Text kopieren** legt Titel und Text in die Zwischenablage, etwa für eine E-Mail.

## Ablauf

1. Die Oberfläche setzt den Text zusammen (`reportBody`) und zeigt ihn in der Vorschau.
2. `report_open(kind, title, body)` prüft Titel und Länge und baut die Adresse `https://github.com/Tronic3D/TronicCAD/issues/new?labels=…&title=…&body=…`. Die Adresse steht fest im Backend; die Oberfläche kann keine andere öffnen.
3. Der Browser des Systems öffnet den Entwurf. Das Formular dankt und sagt, dass der Entwurf dort geprüft und eingereicht wird.

Längere Adressen als 8000 Zeichen lehnt GitHub ab. Die Oberfläche rechnet die Länge vorher wie das Backend und sperrt **Auf GitHub öffnen** mit einem Hinweis; das Backend prüft noch einmal (`report.tooLong`).

## Fehlercodes

`report.empty`, `report.badTitle` (`max`), `report.tooLong`, dazu `app.openLink`, alle in vier Sprachen.

## Abnahme und Nachweise

| Kriterium | Nachweis |
|---|---|
| Feste Adresse, alles kodiert, Label je Art, Titel aus der ersten Zeile | `report` Tests `the_draft_goes_to_the_fixed_address_with_everything_encoded`, `each_kind_gets_its_label_and_a_missing_title_takes_the_first_line` |
| Leere, zu lange und seltsame Meldungen werden abgelehnt | `empty_overlong_and_odd_reports_are_refused`, `ReportDialog.test.tsx` |
| Anhänge nur mit Häkchen, Vorschau zeigt den ganzen Text, vier Sprachen | `ReportDialog.test.tsx` |
| Knopf zwischen Version und Handbuch, Fehlermeldungen der Sitzung kommen mit | `App.test.tsx` „offers the error messages of the session to a report …“ |
| Im echten Programm | `apps/desktop/e2e/smoke.mjs` (öffnet das Formular, prüft Vorschau und Sperre; der Browser wird dabei nicht geöffnet) |

## Geplant

- Ein eigener Bug-Tracker auf troniccad.de; Plan mit Voransicht folgt gesondert. Dann wechselt nur das Ziel in `report_open`.
