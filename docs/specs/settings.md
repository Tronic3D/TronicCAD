# Spezifikation: Einstellungen

Stand 04.12.2026.

Die Einstellungen öffnen sich über **Werkzeuge > Einstellungen** und brauchen kein geöffnetes Projekt. Alles, was hier steht, gilt für alle Projekte auf diesem Rechner und liegt in den App-Daten (`tronic-appdata`), nicht in der Projektdatei.

## Bereiche

| Bereich | Inhalt |
|---|---|
| Allgemein | Sprache, Erscheinungsbild, Werkzeugbeschriftung, Übersetzung fremder Meldungen |
| Benutzerdaten | Firma, Abteilung, Vorname, Name, Straße, Postleitzahl, Ort, Land, E-Mail, Telefon. Alle Felder sind freiwillig |
| Schaltplaneditor | Zeichnungsrahmen für neue Projekte, Raster (Einheit und Größe), Fadenkreuz |
| Leiterplatteneditor | Raster (Einheit und Größe), Fadenkreuz |
| Projekte | Standardordner, eigener Ordner je Projekt, Speichern beim Wechseln |
| Bibliotheken | Eigene Bibliothek und Bibliotheksquellen ([libraries.md](libraries.md)) |
| KI-Anbieter | Anbieter, Adresse, Modell, Antwortlänge und API-Schlüssel ([ai.md](ai.md)). Gilt für Assistent, Datenblatt und Übersetzung |
| Cloud-Speicher | Speicherziele Ordner, WebDAV und S3 sowie der Gerätename ([cloud.md](cloud.md)) |
| Team | Anmeldung oder Registrierung bei einer TronicCAD-Cloud oder einem Teamserver ([team.md](team.md)) |
| Updates | Kanal, automatische Suche, Installation ([updates.md](updates.md)) |

Die Module KI, Cloud und Team zeigen den eingestellten Stand und führen mit einer Schaltfläche in den passenden Bereich. Verknüpfen, Synchronisieren und die Teamverwaltung bleiben im Projekt, weil sie ein geöffnetes Projekt brauchen.

## Benutzerdaten

Die Benutzerdaten füllen das Schriftfeld des Zeichnungsrahmens, wenn ein Rahmen angelegt wird ([drawing-frame.md](drawing-frame.md)). Sie bleiben auf diesem Rechner und werden an keinen Dienst gesendet.

Schnittstelle (Tauri-Befehle):

- `profile_get` → `UserProfile`. Fehlt der Eintrag oder ist er beschädigt, kommen leere Felder zurück.
- `profile_set(profile: UserProfile)` → `UserProfile`, so wie gespeichert. Jedes Feld wird an den Rändern gekürzt. Mehr als 200 Zeichen oder Steuerzeichen werden mit `settings.invalidValue` und dem Feldnamen in `key` abgelehnt.

`UserProfile` hat die Felder `company`, `department` (seit 04.12.2026), `firstName`, `lastName`, `street`, `postalCode`, `city`, `country`, `email` und `phone`, alle Text. Ein fehlendes Feld gilt beim Lesen als leer. Gespeichert wird als JSON unter dem Schlüssel `user_profile` in den App-Daten.

## Schaltplan- und Leiterplatteneditor

Seit 04.12.2026. Je Editor gibt es vier Schlüssel mit dem Vorsatz `schematic_` oder `pcb_`. `settings_set` nimmt nur diese Werte an, sonst `settings.invalidValue`:

| Schlüssel | Werte | Ab Werk |
|---|---|---|
| `…_grid_unit` | `mil`, `mm` | Schaltplan `mil`, Leiterplatte `mm` |
| `…_grid` | Rastergröße in nm aus der Liste des Editors | Schaltplan 1 270 000 (50 mil), Leiterplatte 500 000 (0,5 mm) |
| `…_crosshair` | `small` (kleines Kreuz), `full` (über die ganze Zeichenfläche) | `small` |
| `…_crosshair_always` | `true`, `false` | `true` |

- Rastergrößen Schaltplan: 100, 50, 25, 10, 5 mil sowie 2,5; 2; 1; 0,5; 0,25; 0,1 mm. Leiterplatte: 100, 50, 25, 10, 5 mil sowie 1; 0,5; 0,25; 0,1; 0,05 mm. Die Liste zeigt die Größen der gewählten Einheit; beim Wechsel der Einheit nimmt das Programm die nächstliegende.
- Die Pins aller Symbole liegen auf 50 mil. Bei einem Raster, auf dem 50 mil nicht liegt (z. B. 100 mil oder 1 mm), warnt die Seite, dass Pins neben dem Raster liegen können.
- Der Schaltplan rastet beim Zeichnen und Verschieben auf das Raster ein und zeigt unten rechts Raster und Position in der gewählten Einheit. Die Auswahl der Rastergröße in der Leiterplatte ist dieselbe Einstellung: Eine Änderung dort wird gespeichert.
- Fadenkreuz: Mit „immer anzeigen“ folgt es dem Zeiger auch beim Auswählen; sonst nur beim Zeichnen. Das kleine Fadenkreuz hat Arme von 32 Bildpunkten; ist kein Fadenkreuz zu sehen, markiert ein kleines Zeigerkreuz (8 Bildpunkte) den Rasterpunkt. Farbe Gelb wie auf troniccad.de.
- Pin-Fang im Schaltplan: Leitung, Netzlabel, „Nicht verbunden“ und Verbindungsstelle rasten innerhalb einer halben Rasterweite (mindestens 25 mil) auf Pins und Leitungsenden ein, sonst auf das Raster. So enden Leitungen auch auf einem Millimeter-Raster genau auf den Pins (50 mil).
- `settings_get` liefert dazu `schematic` und `pcb` als `EditorView` (`gridUnit`, `grid`, `crosshair`, `crosshairAlways`).

Zeichnungsrahmen für neue Projekte: Auswahl „Kein Rahmen“, „ISO 7200“ oder „ANSI“; „Bearbeiten …“ öffnet den Rahmendialog für diesen Rahmen (Format, Vorlage, Logo, feste Werte). Befehle `frame_default_get` und `frame_default_set`, siehe [drawing-frame.md](drawing-frame.md).

## Zuletzt geöffnete Projekte

- Dieselbe Datei erscheint nur einmal. Unter Windows zählen Groß- und Kleinschreibung und die Art des Schrägstrichs dabei nicht. Die zuletzt benutzte Schreibweise bleibt.
- Projekte, deren Datei nicht mehr da ist, zeigt die Startseite nicht. Sie bleiben aber in der Liste, damit ein gerade nicht erreichbares Netzlaufwerk beim nächsten Mal wieder erscheint.
