# Roadmap

Eine Phase gilt erst als abgeschlossen, wenn alle Abnahmekriterien erfüllt und belegt sind. Alle Funktionen außerhalb des Abschnitts „Stand“ sind **geplant**, nicht vorhanden.

## Stand

| Phase | Inhalt | Status |
|---|---|---|
| 0 | Vorbereitung | Technisch erledigt, juristische Prüfung offen |
| 1 | CAD-Grundsystem | In Arbeit |
| 2 | Schaltplan | Technisch erreicht, manuelle Prüfungen offen |
| 3 | PCB | Grundfunktion und Autorouter erreicht, Fertigerprüfung und Teile von J3 offen |
| 4 | 3D und Simulation | Umgesetzt |
| 5 | KI | Umgesetzt, nicht vollständig abgenommen |
| 6 | Cloud | Umgesetzt, nicht vollständig abgenommen |
| 7 | Team | Umgesetzt, mit Grenzen |
| 8 | Kommerzielles System | Entfallen (ADR 0004) |
| 9 | Updates und Sicherheit | Technisch umgesetzt, nicht abgenommen |
| 10 | Veröffentlichung | Nicht abgenommen, Beta-Test läuft |

## Änderungswünsche vom 14.11.2026

Die Liste des Auftraggebers in vier Etappen. Entscheidungen: KiCad-Bibliotheken werden aus einem Ordner eingelesen, nicht mitgeliefert. Der Import von EasyEDA ist auf eine nächste Version verschoben (Abschnitt unten). Punkt 11 heißt 3D-Modelle zuordnen. Datenblätter gehen nur nach Zustimmung an den KI-Anbieter, das Ergebnis ist ein Vorschlag.

- [x] **Etappe A, Bedienung:** Fehler beim Umriss (1), Umriss als Rechteck und nach Maß (2), Speichern beim Wechsel (3), Menüleiste (6), Einstellungen (7), eigener Projektordner (8)
- [x] **Etappe B, Teil 1:** Kategorien nach SMD-Größe, THT, aktiv und passiv (9), Datenblatt-Link (12), Footprint tauschen (14), realistischere Darstellung (13)
- [x] **Etappe B, Teil 2:** Bauteil-Designer (10), 3D-Modelle zuordnen (11), eigene Bibliothek (4.3 vorgezogen)
- [x] **Etappe C, Teil 1:** KiCad-Bibliotheken als getrennte Datenquelle, Änderungsprotokoll, Lizenzen, Menü „Lizenzen und Open-Source-Komponenten“ (4, 4.1 bis 4.6)
- [x] **Etappe C, Teil 3a:** KiCad-Schaltpläne importieren (5)
- [x] **Etappe C, Teil 3b:** KiCad-Leiterplatten importieren (5)
- [x] **Etappe C, Nachtrag:** Lücken im Schaltplan-Import geschlossen; alle 16 Beispielprojekte von KiCad 10 verbinden wie KiCad (5)
- [x] **Etappe D, KI:** Bauteil und Footprint aus dem Datenblatt als Vorschlag (15); erprobt mit einem nachgebildeten Server und mit `qwen2.5:7b` über Ollama, das Pinbelegungen unzuverlässig liest

### Verschoben auf eine nächste Version

Entschieden am 14.11.2026: Diese Punkte gehören nicht zur laufenden Version. Wenn sie kommen, werden nur selbst exportierte EasyEDA-Dateien importiert, und dafür werden Beispieldateien gebraucht. Am 15.11.2026 kamen ein Leiterplatten- und ein Schaltplan-Export als Beispiel; damit ist der Projekt-Import vorgezogen ([Spezifikation](docs/specs/easyeda-import.md)).

- [x] EasyEDA-Leiterplatten importieren (5, Teil von 3c): EasyEDA Standard, Bauteile mit Footprints, Kupfer, Umriss und Netze
- [x] EasyEDA-Schaltpläne importieren und mit der Leiterplatte verbinden (5, Rest von 3c): EasyEDA Standard, alle Blätter, Symbole aus der Datei, Netzlabels und Netzsymbole; Footprints und Netznamen werden zwischen Schaltplan und Leiterplatte abgeglichen
- [x] Footprints und Symbole aus eigenen EasyEDA-Exporten in die eigene Bibliothek (4, bisher Etappe C, Teil 2): Teil für Teil über „Footprint als eigenen bearbeiten“ und „Symbol als eigenes bearbeiten“ im importierten Projekt (21.12.2026). *Geplant: eine ganze Bibliothek auf einmal*
- [ ] Dateien aus EasyEDA Pro

## Bibliotheksordner (22.11.2026)

Eigene Bauteile liegen in Bibliotheksordnern mit einer Datei je Bauteil. Freigegeben am 22.11.2026 nach Vorlage der Ordnerstruktur. [Spezifikation](docs/specs/libraries.md).

- [x] Pfad der eigenen TronicCAD-Bibliothek in Einstellungen > Bibliotheken, änderbar, mit „Ordner öffnen“
- [x] Ein neuer oder leerer Ordner bekommt nach Rückfrage die Struktur: tronic-library.json, symbols, footprints, 3dmodels, datasheets; fehlende Unterordner einer Bibliothek werden ergänzt
- [x] Einleitungstext der Bibliotheken neutral, KiCad als Beispiel
- [x] Bauteil-Designer: Bibliothek wählbar, „Neue Bibliothek …“ legt Ordner und Dateien an und trägt sie in den Einstellungen ein
- [x] Zuletzt gewählte Bibliothek vorgeschlagen, Rückfrage vor dem Ersetzen, Namen über alle Bibliotheken eindeutig, Sperrdatei beim Schreiben
- [x] Bisherige Bibliotheksdatei wird einmal übernommen und bleibt als Sicherung
- [x] Bibliotheksprüfung der eigenen Bibliotheken (Etappe D1)
- [x] Ordner datasheets auswerten (Etappe D5) und Teil aus Projekt übernehmen („als eigenes bearbeiten“, auch für Teile, die nur im Projekt liegen)
- [ ] Export nach KiCad (geplant)

## Auftrag vom 30.11.2026

In zwei Etappen, entschieden am 30.11.2026.

- [x] **Etappe 1:** Zoom im Symboleditor, Symbole statt Text an den Zeichenwerkzeugen, Datenblatt per Durchsuchen in den Ordner datasheets (ohne Duplikate), Prüfliste mit Fortschritt und kleinen Bildern, Referenz und Wert mit der Maus verschieben, mitgelieferte Bibliothek als „TronicCAD“ schreibgeschützt angezeigt
- [x] Prüfliste zeigt nur noch zu prüfende Bauteile: übernommene, entfernte und in den Designer geladene verschwinden
- [x] **Etappe 2, Teil 1:** 3D-Modell und Footprint aus der Maßtabelle des Datenblatts ([Spezifikation](docs/specs/package-dimensions.md)). *Offen: Maße im Footprint speichern, J-Lead, rechteckige QFP, SOT/DFN/BGA über die Prüfliste*
- [x] **Etappe 2, Teil 2:** Zeichnungsrahmen-Editor mit PDF und Druck (ISO 5457/7200, A/ANSI/ARCH), Dialog und grafischer Vorlagen-Editor, Noto-Schriften im PDF ([Spezifikation](docs/specs/drawing-frame.md)). *Offen: Leiterplatte, Lesezeichen je Bauteil, ANSI/ARCH gegen ASME Y14.1 prüfen*
- [x] **Etappe 2, Teil 3:** Bauteile für alle teilen: Seite im Programm, dokumentierte Schnittstelle ([SHARING_API.md](docs/SHARING_API.md)), CC BY-SA 4.0, anonym oder mit Nennung ([Spezifikation](docs/specs/sharing.md)). *Offen: Prüf- und Freigabeseite in der PHP-App auf der TronicCAD-Webseite troniccad.de; angenommene Teile per Update in die TronicCAD-Bibliothek übernehmen*

## Auftrag vom 04.12.2026

Fragen geklärt und Design freigegeben am 04.12.2026.

- [x] Einstellungen Schaltplan- und Leiterplatteneditor: Raster in mil oder mm mit Rastergröße, kleines oder fensterfüllendes Fadenkreuz, Fadenkreuz immer anzeigen ([Spezifikation](docs/specs/settings.md))
- [x] Zeichnungsrahmen für neue Projekte in den Einstellungen wählen und bearbeiten; neue Projekte beginnen darin, weitere Blätter bekommen ihn mit
- [x] Benutzerdaten um Abteilung erweitert; Schriftfeld beim Anlegen aus den Benutzerdaten gefüllt, Variablen {project}, {program}, {sheet}, {sheets}, {sheet_name}, Knopf „Aus Benutzerdaten neu füllen“
- [x] Fester Vermerk „Erstellt mit TronicCAD V…“ in jedem Schriftfeld, nicht entfernbar ([Spezifikation](docs/specs/drawing-frame.md))
- [x] Zeichnungsrahmen im Menü Werkzeuge unter dem Bauteil-Designer; Datei > Projektdetails
- [x] Modul „Projekte“ mit Haus-Symbol; Tronic3D durch TronicCAD und troniccad.de ersetzt, auch beim Rechteinhaber
- [x] Farben nach troniccad.de (Navy, Blau, Gelb; am 05.12.2026 durch Grautöne ersetzt, siehe unten), Zeichenflächen neutral dunkelgrau. *Offen: Schrift Inter (nicht mitgeliefert, Segoe UI bleibt), Programmsymbol der Installation in alten Farben*

## Auftrag vom 04.12.2026, zweiter Teil

Fragen geklärt am 04.12.2026.

- [x] Fehler: Wechsel Schaltplan → Leiterplatte → Schaltplan öffnete den Zeichnungsrahmen erneut (Menüauftrag wurde beim Neuaufbau noch einmal ausgeführt)
- [x] Fehler: Rechtsklick → „Aktualisieren“ (Menü der Webansicht) lud die Oberfläche neu und führte zum Startbildschirm; ebenso F5 und Strg+R. Das Menü der Webansicht gibt es nur noch in Textfeldern
- [x] Fehler: ERC meldete offene Leitungsenden, die verbunden aussahen. Ursache: Millimeter-Raster, Pins im 50-mil-Raster. Leitungsenden rasten jetzt auf nahe Pins und Leitungsenden ein; der ERC nennt Abstand und Bauteil („Leitungsende liegt 0,08 mm neben einem Pin von C1“)
- [x] Fehler (gefunden bei den Handbuchbildern): Beispiele und Vorlagen lagen beim Anlegen mit Rahmen außerhalb des Rahmens. Der Inhalt wird jetzt mittig über das Schriftfeld gelegt, im 50-mil-Raster
- [x] Kleines Fadenkreuz viermal so groß; ist kein Fadenkreuz zu sehen, zeigt ein kleines Zeigerkreuz den Rasterpunkt
- [x] Ko-fi-Knopf: war bereits in Werkzeugleiste und Info-Fenster, bleibt so
- [x] Downloads und Updates über troniccad.de vorbereitet: offline signierte Manifest-Datei und Setup auf der Webseite, GitHub als Spiegel ([RELEASE.md](docs/RELEASE.md#verteilung-über-troniccadde)); Fassungen ohne Update-Server führen zur Downloadseite. *Offen: Release-Schlüssel erzeugen, erste Fassung mit Update-Adresse*
- [x] Handbuch: Kapitel „Erste Schritte“ in neun Schritten mit Bildern aus dem Programm, in vier Sprachen. *Offen: Videos (noch keine aufgenommen), weitere Kapitel als Schrittfolge*
- [x] Release-Seite für `Tronic3D/TronicCAD`: Vorlage und `scripts/release_notes.mjs` (Größe und SHA-256 aus der Datei). *Veröffentlicht wird erst nach Freigabe*
- [x] Nachtrag 05.12.2026: https auf troniccad.de ist aktiv (Weiterleitung und HSTS). Design neu: neutrale Grautöne mit blauer Auswahl statt Navy, im Dunkel- und Hellmodus; Werkzeug- und Modulleiste folgen dem Modus; Gelb nur noch im Namen. Handbuchbilder neu. *Geplant nach dem Test: Updates und Downloads über GitHub Releases statt über die Webseite*

## Auftrag vom 05.12.2026

Fragen geklärt am 05.12.2026.

- [x] Programm- und Setup-Symbol ist das Logo von troniccad.de; das Setup heißt `TronicCAD-Setup-<Version>.exe` (`scripts/setup.mjs`, prüft, dass ein Release-Bau ohne Konsolenfenster vorliegt)
- [x] Snippets im Schaltplan: Rechtsklick und Bearbeiten → „Markierte Bauteile als Snippet speichern“ (ohne Markierung ausgegraut) und „Snippet einfügen“; Liste am linken Rand mit Name, Beschreibung, Angaben und Vorschaubild; das gewählte Snippet hängt bis zum Absetzen an der Maus; Werkzeuge → „Snippets verwalten“; Ordner `Dokumente\TronicCAD\Snippets`, änderbar; Referenzen nächste freie Nummer ([Spezifikation](docs/specs/snippets.md))
- [x] Leiterplatte: Text-Werkzeug in der Werkzeugleiste (Taste T), Texte verschiebbar
- [x] Leiterplatte: Bearbeiten → „Grafik einfügen“ (nur im Leiterplatteneditor) für SVG-Grafiken auf dem Bestückungsdruck oben und unten, im Gerber als Fläche, unten gespiegelt ([pcb.md](docs/specs/pcb.md))
- [x] Nachtrag 05.12.2026: Text und SVG-Grafiken im Kupfer oben und unten, ohne Netz, mit DRC (Kurzschluss, Abstand, Rand, Sperrflächen); Kupferflächen und Autorouter halten Abstand; Lötstopp per Häkchen offen oder bedeckt. *Offen: STEP-Export, Innenlagen (3D-Ansicht seit 06.12.2026)*
- [x] Ausgeblendete Lagen: was darauf liegt, ist weder sichtbar noch markierbar; Bauteile folgen dem Bestückungsdruck ihrer Seite

## Rückmeldung zum Prüflauf (18.12.2026)

- [x] Ohne 3D-Modell erscheint kein Ersatzkörper mehr: Leiterplatte, Footprint-Zuweisung, 3D-Ansicht, Editoren und STEP-Ausgabe ([view3d.md](docs/specs/view3d.md))
- [x] Fehler: „Pin MP hat kein Pad“ bei Bohrungen; ein Bauteil mit nur einem Pin wird mit der einzigen Padnummer des Footprints verbunden
- [x] Farbige Symbole in den Werkzeugleisten; Speicherzustand oben mit Text, Zeichen und Farbe
- [x] Ältere Beispieldateien mit falschen Symbolen überarbeiten, etwa „Lueftersteuerung“ (als Kopien, Originale unverändert)

## Beispielprojekte (15.12.2026)

Fragen geklärt am 15.12.2026: Beispiele im Setup, vollständig bis zur Fertigung, ATmega16U2 wie im Original, kein „Arduino“ im Projektnamen. [Spezifikation](docs/specs/beispielprojekte.md).

- [x] Fehler: Leiterbahnen verschwanden unter der Kupferfläche derselben Farbe; Flächen werden jetzt blass und unter allen Bahnen gezeichnet
- [x] Fehler: SMD-Pads der Bibliothek galten als „nicht durchkontaktiert“ und damit als kein Kupfer; ohne Luftlinien, nicht geroutet und in Gerber fehlend
- [x] Fehler: Versorgungssymbole der Bibliothek meldeten im ERC eine fehlende Versorgung
- [x] Fehler: Bestückungsdruck von Bibliotheks-Footprints fehlte in Gerber, Ansicht und Bestellprüfung
- [x] Drei Beispiele mit Bauteilen nur aus der TronicCAD-Bibliothek: NE555-Wechselblinker, ATmega328 mit ISP, Uno-kompatible Platine mit ATmega16U2
- [x] Alle drei mit Umriss, Bohrungen, geroutet, GND-Flächen, ERC und DRC ohne Fehler, keine offenen Verbindungen
- [x] Beispiele im Setup als fertige Projektdateien; „Neues Projekt“ kopiert sie unter dem gewählten Namen
- [x] Altes Beispiel NE555-Blinker (nur Schaltplan, eingebaute Bauteile) entfernt

## Auftrag vom 10.12.2026, zweiter Teil: Release 0.2.0

Fragen geklärt am 10.12.2026.

- [x] Fehler: Menü **Datei → Beenden** ohne Funktion. Ursache: Die Berechtigung `core:window:allow-close` fehlte; E2E-Schritt in `e2e/smoke.mjs`
- [x] Startseite zeigt die fünf neuesten Projekte aus „Zuletzt geöffnet“ und aus dem Projektordner der Einstellungen, auch nach einer neuen Version ohne Liste
- [x] Projekte einer älteren Version werden beim Öffnen ergänzt und sofort im neuesten Format gespeichert, die alte Datei bleibt als `.bak` ([project-file-format.md](docs/specs/project-file-format.md))
- [x] Download und Updates über GitHub Releases; Update-Prüfung folgt den Weiterleitungen von GitHub nur über https; Release-Schlüssel angelegt
- [x] Pakete für Windows (Setup), macOS (universelle `.dmg`, unsigniert) und Linux (`.deb`); AppImage weiter zurückgestellt (LGPL)
- [x] Version 0.2.0, Release-Seite auf Englisch

## Basisbibliothek (14.12.2026)

Mitgelieferte Bibliothek, umgewandelt aus den KiCad-Bibliotheken (CC BY-SA 4.0). Freigegeben am 14.12.2026: umgewandelte Fassung, alles ins Setup, 3D-Modelle als STEP aus 9.0.9. [Spezifikation](docs/specs/basisbibliothek.md).

- [x] Umgewandelte Bibliothek 9.0.0 geprüft: alle Dateien lesbar, Abgleich mit dem eigenen KiCad-Import
- [x] Suchindex im Hintergrund, zwischengespeichert; Teile und 3D-Modelle erst bei Bedarf; Kennungen `lib:`
- [x] Suche, Durchblättern, Footprint-Vorschläge und Zuweisung mit der Basisbibliothek; Anzeige mit Lizenz in Einstellungen > Bibliotheken
- [x] Optionaler Modellversatz `offset` und Drehung `rotate` im Footprint-Format
- [x] Setup trägt die Bibliothek (`scripts/setup.mjs --library`), geprüft auf Manifest, Lizenztexte und Teile; 3D-Modelle im Setup gepackt (`.step.gz`), TronicCAD liest sie direkt
- [x] Anleitung für den Wandler korrigiert: Pins wie in KiCad, keine Auslassung wegen Größe, STEP-Kopien mit `offset`, Tag 9.0.9
- [x] Bibliothek mit 9.0.9 und STEP-Modellen neu erzeugt und geprüft; Pads ohne Kupfer ausgefiltert, gedrehte Modelle übernommen
- [x] Basisbibliothek ist die TronicCAD-Bibliothek: Bauteilliste nach Kennbuchstaben, Footprints unter „TronicCAD“, eingebaute Teile aus allen Listen entfernt (Versorgung und Simulationsquellen bleiben unter „Simulation“)
- [x] Simulation erkennt Widerstände, Kondensatoren, Spulen, Potentiometer, Dioden, LEDs, Transistoren und einzelne Operationsverstärker der TronicCAD-Bibliothek an Name und Pin-Namen
- [x] Footprints nur noch unter „Footprints zuweisen“ (und „Bauform tauschen“): Eigenschaften im Schaltplan ohne Footprint-Auswahl; Zuweisung zeigt die Kategorie des Kennbuchstabens (C1 → Kondensatoren), sucht in Name, Herkunftsbibliothek und Kategorie, sortiert Zahlen nach Wert und lädt nach, sobald die Bibliothek gelesen ist ([symbol-footprint-editors.md](docs/specs/symbol-footprint-editors.md))
- [x] Zuweisung: Filter SMD/THT (aus den Pads), „Automatisch zuweisen“ ersetzt eingebaute Footprints durch dieselbe Bauform der Bibliothek (außer Dioden/LEDs wegen der Pinfolge), Mehrfachauswahl zum Entfernen; realistische Ansicht mit Körpern für Bibliotheks-Footprints
- [x] Bearbeitung der Bibliothek in allen Bereichen geplant ([bibliothek-plan.md](docs/specs/bibliothek-plan.md)), Entscheidungen vom 15.12.2026
- [x] Etappe A: ältere Projekte vollständig auf die Bibliothek (Symbole mit Vorschau, Projekt-Footprints, Leiterplatte auffrischen, Hinweis beim Öffnen)
- [x] Etappe B: 3D (Farben aus STEP, Modell im Footprinteditor ausrichten, Draufsicht aus dem Modell)
- [x] Etappe C: Editoren (mehrteilige Symbole, abgerundete Pads und Drehung, Bibliotheksteil als eigenes bearbeiten); Reihenfolge C3, C2, C1 (Entscheidung vom 18.12.2026)
  - [x] C3: Symbol oder Footprint eines Projektteils als eigenes bearbeiten (Schaltplan, Leiterplatte, Zuweisung); das Projekt nutzt danach die Kopie
  - [x] C2: Pad-Formen. Im Programm umgesetzt: abgerundet, Trapez, beliebiger Winkel, zusammengesetzte Pads, mehrere Pads gleicher Nummer; Wandler und Anleitung erweitert. Bibliothek neu umgewandelt (einmal für C2 und C1) und geprüft
  - [x] C1: mehrteilige Symbole (U1A, U1B …) und De-Morgan-Darstellung im Schaltplan und im Symboleditor umgesetzt ([multi-part-symbols.md](docs/specs/multi-part-symbols.md)); Teile beim Import fremder Schaltpläne seit 21.12.2026. Geplant: automatischer Tausch beim Entflechten
- [x] Etappe D: Verwaltung; Reihenfolge D1 und D2, D5, D3 und D4 (Entscheidung vom 20.12.2026)
  - [x] D1 und D2: Bibliotheksprüfung der eigenen Bibliotheken und „Bibliotheksteile aktualisieren“ umgesetzt ([library-care.md](docs/specs/library-care.md))
  - [x] D5: Datenblätter im Ordner `datasheets` lesen und zuordnen ([datasheets.md](docs/specs/datasheets.md))
  - [x] D3: Bibliothek als eigener, signierter Download, auch für Linux und macOS, im Programm und mit Packwerkzeug umgesetzt ([library-download.md](docs/specs/library-download.md)), geprüft gegen einen lokalen Testserver und live gegen GitHub; Repository `Tronic3D/TronicCAD-Bibliothek` angelegt, Fassung 1 veröffentlicht (20.12.2026). Linux und macOS nicht geprüft
  - [x] D4: geteilte Bauteile nach Annahme mit diesem Download ausliefern (Werkzeug `tronic-accept`, Nennung und Lizenz je Bauteil; noch keine Einreichung angenommen, die Annahmeseite der Webseite fehlt)

## Auftrag vom 14.12.2026

Fragen geklärt am 14.12.2026: Abbrechen bei einem älteren Projekt öffnet es nicht; Import und Export eigener Bauteile in den Bauteileditor; „Fehler melden“ vorerst als GitHub-Entwurf; Kupferfläche nur am Rand greifbar, mit Typ-Häkchen.

- [x] Nach einem erfolgreichen Update wird die alte Fassung `troniccad.previous` gelöscht; „Vorherige Version“ (Zurück) und „Sicherungen vor Updates“ sind samt Code entfernt ([updates.md](docs/specs/updates.md))
- [x] Projekt einer älteren Version: Hinweis mit „Abbrechen“ oder „OK, speichern“; erst OK schreibt die Datei im neuen Format, Abbrechen öffnet nichts ([project-file-format.md](docs/specs/project-file-format.md))
- [x] Modulleiste: **Projekte** führt auch mit offenem Projekt zur Startseite, darunter **Projektdaten** (ohne Projekt ausgegraut); Neu und Öffnen fragen bei ungespeicherten Änderungen
- [x] Schaltplan ohne die Knöpfe „Eigenes Bauteil“, „Bibliothek importieren“, „Eigene Bauteile exportieren“; Import und Export als `.troniclib` im Symboleditor ([libraries.md](docs/specs/libraries.md))
- [x] Knopf **Fehler melden** zwischen Version und Handbuch: Art, Titel, Beschreibung, Systemangaben und Fehlermeldungen per Häkchen, Vorschau; öffnet einen öffentlichen GitHub-Entwurf ([problem-reports.md](docs/specs/problem-reports.md))
- [x] Leiterplatte: Kupferfläche nur am Rand greifbar, Klick ins Innere zieht ein Auswahlrechteck auf; das Rechteck lässt Kupferflächen aus; Häkchen je Art unter „n Elemente ausgewählt“; nach dem Löschen von Leiterbahnen füllt die Fläche sofort nach ([pcb.md](docs/specs/pcb.md))
- [x] Eigener Bug-Tracker auf troniccad.de: Plan mit Voransicht und Entscheidungen erstellt und im Projekt „TronicCAD Webseite“ abgelegt (`Planung_BugTracker.md`). Umsetzung (Phasen T1–T5, Senden aus TronicCAD in T4) ist geplant, noch nicht begonnen
- [x] Anleitung als `.md` ([KI_BAUTEILE_ANLEITUNG.md](docs/KI_BAUTEILE_ANLEITUNG.md)) für eigene Bauteile, Footprints und 3D-Modelle nach KiCad-Angaben (ohne Kopien), mit Dateiendungen und Ordnerstruktur

## Auftrag vom 13.12.2026

Fragen geklärt am 13.12.2026: Design nur Titelleiste, Startseite und Knopfform (keine Menüband-Leiste), Updates auch unter macOS und Linux, Version 0.3.0, kein Release vor dem Test durch den Rechteinhaber.

- [x] Footprint-Zuweisung: Ein Bauteil mit Footprint zeigt ihn unten als Vorschau; ein Klick rechts zeigt einen anderen, erst dann erscheint „Zuweisen“
- [x] Footprint-Zuweisung: Zugewiesener und angeklickter Footprint stehen unten nebeneinander, je in 2D und 3D, zum Vergleich
- [x] Bauteilsuche: Kennbuchstabe (z. B. „D“) oder Gruppenname auf Deutsch oder Englisch (ab drei Zeichen) zeigt die ganze Gruppe
- [x] Knopf oben rechts: `v<version>` öffnet die Release-Seite; mit Update „Update v…“ (Sicherheitsupdate orange), unter Windows zur Installation, unter macOS und Linux zur Release-Seite ([updates.md](docs/specs/updates.md))
- [x] macOS und Linux suchen nach Updates (Adresse und öffentliche Schlüssel im Workflow „Release packages“); neue Version ohne Datei für das System als Hinweis `notice`
- [x] Update-Einstellungen am Ende von Einstellungen › Allgemein
- [x] Design: dunkle Titelleiste mit Projekt-Reiter und Knöpfen „Unterstützen“, Version/Update, Handbuch, Einstellungen; Startseite mit blauer Seitenleiste, Karten „Neu“, Liste „Zuletzt verwendet“, Beispiele mit Bild; abgerundete Knöpfe
- [x] Keine Vergleiche mit anderer Software in Oberfläche, Handbuch und Dokumentation; Namen bleiben nur, wo Import, Bibliotheksquellen oder Lizenzen sie brauchen
- [x] Version 0.3.0, Setup `TronicCAD-Setup-0.3.0.exe` mit dem Programmsymbol

## Auftrag vom 10.12.2026

Fragen geklärt am 10.12.2026: Gehäusevorlagen entfallen in der Oberfläche, die Zuweisung hat drei Spalten, mehrteilige Symbole sind geplant ([symbol-footprint-editors.md](docs/specs/symbol-footprint-editors.md)).

- [x] „Bauteil-Designer“ heißt überall **Symboleditor**: Menü, Modulleiste, Texte in vier Sprachen, Handbuch
- [x] Symboleditor: Liste links, große Zeichenfläche, Eigenschaften rechts; Ursprung, Drehen, Spiegeln, Wiederholen, Als Kasten anordnen, Koordinaten
- [x] Einzelne Pins bearbeitbar, mit Grafikstil (invertiert, Takt, aktiv-low, fallende Flanke, nicht-logisch), auch im Schaltplan gezeichnet
- [x] Pin-Tabelle mit Gruppieren nach Name und Prüfung auf doppelte Nummern
- [x] Datenblatt-Import und Kopien von Symbolen (TronicCAD, eigene, KiCad) bleiben
- [x] „Montage“ und „Bauteilgruppe“ unter Footprint im Symboleditor entfernt
- [x] Nach dem Datenblatt-Import rechts unter der Vorschau Symbol, Footprint und 3D; Pfade von Footprint und 3D-Modell ausgefüllt und änderbar; „Symbol und Footprint speichern“ legt beides ab
- [x] Eigener Footprinteditor für neue und vorhandene Footprints: Pads, Linie, Rechteck, Kreis, Bogen, Fläche, Text, Ursprung, Messen, Raster, Lagen, Pad-Tabelle, 3D-Körper und Modell
- [x] Nur SMD oder THT; die Bauteilgruppe ergibt sich aus den Pads
- [x] Footprint-Zuweisung mit drei Spalten (Bibliotheken, Bauteile, Footprints) und Vorschau, Menüpunkt direkt unter „Schaltplan“, Übernehmen als ein Rückgängig-Schritt
- [x] Setup mit dem Programmsymbol von TronicCAD


Fragen geklärt am 06.12.2026.

- [x] Fehler: Text auf der Leiterplatte ließ sich nach einem Wechsel Schaltplan ↔ Leiterplatte erst nach Wahl des Text-Werkzeugs verschieben. Ursache: Die Kupferfläche darunter ging beim Klick vor. Jetzt geht Kleines vor Großem ([pcb.md](docs/specs/pcb.md))
- [x] Fehler: Eine zweite Kupferfläche über einer ersten ließ sich nicht markieren und damit nicht löschen. Jetzt kommt die Fläche der aktiven Lage, dann die kleinste, dann die neueste
- [x] Text erscheint in der 3D-Ansicht, ebenso Grafiken und Kupfer-Zeichnungen; Doppelklick auf einen Text bearbeitet ihn
- [x] Desktop-Symbol: Das Setup legt eine vorhandene Verknüpfung neu an und frischt den Symbol-Zwischenspeicher von Windows auf *(nicht auf einem zweiten Rechner geprüft)*
- [x] Bibliothek nach Kennbuchstaben (A – Baugruppen … Z), zugeklappt, Bauteile je Gruppe sortiert ([schematic.md](docs/specs/schematic.md))
- [x] Auswahlfeld „Bauform beim Platzieren“ im Schaltplan entfernt
- [x] Autorouter: bis zu fünf Vorschläge verschiedener Strategien in einem Fenster rechts; Klick zeigt, Doppelklick oder „Übernehmen“ setzt ([autorouter.md](docs/specs/autorouter.md))
- [x] Schriftfeld ISO 7200 kompakter (180 × 32 statt 180 × 40 mm), Schrifthöhen nach ISO 3098, Datum passt; Mittenmarke läuft nicht mehr durch das Schriftfeld ([drawing-frame.md](docs/specs/drawing-frame.md))
- [x] Eigenschaften im Leiterplatteneditor wie im Schaltplan, bearbeitbar; eine neue Referenz behält den Platz auf der Platine

## Nächste Version: Funktionen, die TronicCAD abheben

Entschieden am 20.11.2026: Die Ideen aus der Durchsicht vom 19.11.2026 werden in die Planung übernommen. Ziel ist ein kurzer, im Programm prüfbarer Weg vom Schaltplan zur bestellten Platine. N1 bis N6 sind umgesetzt, was je Punkt offen ist, steht kursiv dabei. Die Reihenfolge, der Umfang und die Abnahmekriterien stehen in der [Spezifikation](docs/specs/next-version.md).

- [x] **N1, Prüfliste „bestellbereit“:** ein Bildschirm vor dem Export mit ERC, DRC, Abweichungen, Teilen ohne Footprint, offenen Verbindungen, Umriss, Bohrungen und Stückliste; jede Zeile springt zur Stelle
- [x] **N2, Fertigerprofile:** Designregeln mit Vorschau auf die veröffentlichten Grenzen eines Fertigers setzen, mit Quelle und Datum je Wert. JLCPCB, PCBWay und AISLER mitgeliefert, eigene Profile als Datei. *Offen: Werte von einer Person gegen die Quellen prüfen (`docs/MANUFACTURER_PROFILES.md`)*
- [x] **N3, Gerber-Ansicht vor dem Export:** die erzeugten Dateien mit einem eigenen Leser anzeigen und mit der Platine vergleichen
- [x] **N4, Vorlagen mit Umriss, Bohrungen und Steckerleisten:** Arduino-Uno-Shield, Raspberry-Pi-HAT, Pico-Träger, Europakarte. *Offen: Sperrflächen und innere Ausschnitte (Kameraschlitz) brauchen eine Erweiterung des Modells*
- [x] **N5, Stückliste mit Preisen und Verfügbarkeit:** nur nach Zustimmung je Anbieter, es gehen nur Teilenummern und Mengen hinaus. Mouser, Digi-Key, TME und eigene Quellen ([prices.md](docs/specs/prices.md)). *Offen: Prüfung gegen die echten Händler; schriftliche Bestätigung von Digi-Key zum Zugang mit Client-ID und Secret*
- [x] **N6, STEP:** zuerst die Platine als STEP schreiben, dann einen Leser bewerten; bis dahin WRL-Modelle der KiCad-Bibliothek nutzen. **Stufe 1 erledigt:** Platine mit Bohrungen und Bauteilen als STEP, geprüft mit FreeCAD und SolidCraft. **Stufe 2 erledigt:** STEP-Modelle lassen sich importieren (truck-stepio, ADR 0002). KiCad-Footprints bringen ihr STEP-Modell mit, Lage gegen KiCads eigenen Export geprüft. *Offen: Farben aus STEP; rund 4 % der KiCad-Modelle liest truck falsch (ADR 0002).* Stufe 3 entfällt: KiCad 10 liefert keine WRL-Modelle mehr, nur 7256 STEP-Dateien.

## Phase 0: Vorbereitung

- [x] Anforderungen analysiert, Architektur und Technologiestack festgelegt ([ARCHITECTURE.md](ARCHITECTURE.md))
- [x] Technologien und Lizenzen technisch geprüft ([IP_COMPLIANCE.md](IP_COMPLIANCE.md))
- [x] Risikobewertung ([docs/RISKS.md](docs/RISKS.md))
- [x] Projektstruktur, Testkonzept ([TESTPLAN.md](TESTPLAN.md)), Sicherheitskonzept ([SECURITY.md](SECURITY.md))
- [x] CI/CD-Konzept und Workflow-Datei
- [x] CI läuft nachweislich grün: GitHub Actions, zuletzt der volle Lauf auf `main` am 22.11.2026 (Linux, Windows, End-to-End)
- [ ] Fachjuristische Prüfung von Lizenzstrategie und Marke. Das kann nur extern erfolgen.
- [x] Rechtsträger und Urheber festgelegt: Veröffentlichung als Privatperson, Rechteinhaber ist „TronicCAD“ (bis 04.12.2026 unter anderem Namen) ([ADR 0004](docs/adr/0004-open-source.md), [COPYRIGHT.md](COPYRIGHT.md))

## Phase 1: CAD-Grundsystem

- [x] Tauri-, Rust- und React-Grundgerüst startet (Windows)
- [x] Projekte anlegen, speichern, öffnen, inklusive Integritätsprüfung und Konflikterkennung
- [x] Vier Sprachen, zur Laufzeit umschaltbar, Vollständigkeit automatisch geprüft
- [x] Professionelle Grundoberfläche ohne Layoutüberlauf in allen vier Sprachen bei Standardgröße
- [x] Automatische Tests auf Rust-, UI- und Anwendungsebene
- [x] Automatische Sicherung alle 30 Sekunden und Wiederherstellung nach Absturz ([docs/specs/autosave.md](docs/specs/autosave.md))
- [x] Projektarchivierung: Archiv mit verknüpften Dateien und Prüfsummen, geprüfte Wiederherstellung ([Spezifikation](docs/specs/project-archive.md))
- [ ] Getestet auf macOS und Linux. Teilstand: Rust-Tests auf beiden in der CI, unter Linux ein Bedientest des Debian-Pakets; der macOS-Starttest `e2e/macos.mjs` ist eingerichtet, lief aber noch nie ([KNOWN_ISSUES](reports/KNOWN_ISSUES.md))
- [ ] Übersetzungen von Muttersprachlern geprüft (zh-CN, fr-FR)
- [ ] Barrierefreiheit geprüft

## Phase 2: Schaltplan

Editor, Bauteile, Leitungen, Bibliothek, Netze, ERC. Spezifikation: [docs/specs/schematic.md](docs/specs/schematic.md).

- [x] Datenmodell mit Formatversion 2 und Migration von Version 1 (Test mit echter Format-1-Datei)
- [x] Platzieren, Verbinden, Drehen, Spiegeln, Kopieren, Rückgängig, Raster, Zoom, mehrere Seiten, Hierarchie, Busse, Netznamen, Referenznummerierung, Querverweise. Bis auf Busse und Blockverbindungen, die das Testskript über das Backend anlegt, im End-to-End-Test mit Maus und Tastatur bedient
- [x] Eigene Grundbibliothek mit Herkunft jedes Symbols ([docs/LIBRARY_PROVENANCE.md](docs/LIBRARY_PROVENANCE.md)), alle 16 geforderten Kategorien
- [x] Eigene Bauteile, Bibliotheksdatei für Import und Export
- [x] Netzliste aus definierten Testschaltungen entspricht der Erwartung, auch über Seiten und Blöcke
- [x] ERC erkennt jede Regel in einem eigenen Testfall, drei saubere Referenzschaltungen ohne Fehlalarm, Fehler in der Grafik markiert
- [x] Rendering entschieden ([docs/adr/0001-schematic-rendering.md](docs/adr/0001-schematic-rendering.md)), Messwerte für 10 000 Objekte in [reports/PERFORMANCE.md](reports/PERFORMANCE.md)
- [ ] Pinbelegung der Bibliothek von einer Person gegen Datenblätter geprüft. Das kann ich nicht ersetzen
- [ ] Praxistest durch Elektronikentwickler mit einer echten Schaltung
- [ ] Getestet auf macOS und Linux. Teilstand: Rust-Tests auf beiden in der CI, unter Linux ein Bedientest des Debian-Pakets; der macOS-Starttest `e2e/macos.mjs` ist eingerichtet, lief aber noch nie ([KNOWN_ISSUES](reports/KNOWN_ISSUES.md))

**Bewusste Einschränkungen in dieser Phase**, siehe [reports/KNOWN_ISSUES.md](reports/KNOWN_ISSUES.md): keine Mehrfachverwendung eines Blocks, keine mehrteiligen Bauteile, kein grafischer Symboleditor, kein Footprint oder 3D-Modell an den Bauteilen. Footprints und 3D-Modelle an den Bauteilen und den Bauteil-Designer gibt es inzwischen (Etappe B).

## Phase 3: PCB

PCB-Datenmodell, Platzierung, Leiterbahnen, Kupferlagen, DRC. Spezifikation: [docs/specs/pcb.md](docs/specs/pcb.md).

- [x] Rückführung der Schaltplan-Netzliste ohne Abweichung, mit Vergleichsfunktion und Tests
- [x] 1, 2, 4, 6 und 8 Lagen
- [x] Umriss, Platzieren, Leiterbahnen, Vias, Kupferflächen, Bestückungsdruck, Lötstopp, Lotpaste, Bohrungen, Längenanzeige je Netz
- [x] Eigene Footprints mit Herkunftsangabe ([docs/LIBRARY_PROVENANCE.md](docs/LIBRARY_PROVENANCE.md))
- [x] DRC mit einem Testfall je Regel, saubere Platinen ohne Fehlalarm, Fehler in der Grafik markiert
- [x] Gerber und Excellon von einem unabhängigen Parser gelesen und bei allen fünf Lagenzahlen mit der bekannten Platine verglichen
- [ ] **Fertigungsdaten von mindestens einem Fertiger geprüft und eine Testplatine gefertigt.** Kann nur extern erfolgen
- [ ] Maße der Footprints von einer Person gegen Herstellerzeichnungen geprüft
- [ ] Praxistest mit einer echten Platine
- [ ] Getestet auf macOS und Linux. Teilstand: Rust-Tests auf beiden in der CI, unter Linux ein Bedientest des Debian-Pakets; der macOS-Starttest `e2e/macos.mjs` ist eingerichtet, lief aber noch nie ([KNOWN_ISSUES](reports/KNOWN_ISSUES.md))

- [x] Automatisches Routing mit Vorschau ([autorouter.md](docs/specs/autorouter.md))

**Aus J3 noch nicht gebaut**, nur spezifiziert: differenzielle Leitungen und Impedanzkontrolle ([high-speed.md](docs/specs/high-speed.md)). Weitere Einschränkungen in [reports/KNOWN_ISSUES.md](reports/KNOWN_ISSUES.md).

## Phase 4: 3D und Simulation

3D-Engine, 3D-Bibliothek, Kollisionsprüfung, Simulation.

Abnahme: DC, AC, Transient und Arbeitspunkt stimmen an Referenzschaltungen mit berechneten Werten überein, Kollisionsprüfung an definierten Testfällen.

**Stand 04.11.2026:** Umgesetzt und getestet. Zwei Abweichungen vom ursprünglichen Plan, begründet in [ADR 0002](docs/adr/0002-3d-rendering.md): Eine eigene Engine ersetzt ngspice, womit die ngspice-Lizenzfreigabe als Kriterium entfällt. **STEP ist nicht umgesetzt**, weil keine Bibliothek lizenzrechtlich freigegeben ist. Der Auftrag fordert STEP nur soweit lizenzrechtlich möglich. **Nachtrag 20.11.2026:** STEP-Modelle werden inzwischen gelesen, mit truck-stepio (Apache-2.0), siehe N6 und ADR 0002.

## Phase 5: KI

Lokale KI, Cloud-KI, Provider-Schnittstellen, Schaltungsanalyse, Assistent.

Abnahme: Betrieb ohne Netz nachgewiesen, keine Projektdaten ohne Zustimmung an externe Anbieter (per Test belegt), API-Schlüssel im Schlüsselspeicher des Betriebssystems, jede KI-Änderung mit Vorschau und Freigabe, die KI kann ERC-, DRC- und Simulationsergebnisse nicht setzen.

**Stand 04.11.2026:** Umgesetzt, Nachweise in [docs/specs/ai.md](docs/specs/ai.md). **Nicht vollständig abgenommen:** Der Betrieb ohne Netz ist für die Regelanalyse und den lokalen Weg gezeigt, aber nicht mit getrenntem Netzwerk geprüft. Ein kleines echtes Modell lief lokal über Ollama, hat aber keinen brauchbaren Änderungsvorschlag geliefert. Ein Cloud-Anbieter wurde nie angesprochen. TronicCAD liefert kein Modell aus, die lokale KI braucht einen Server des Benutzers.

## Phase 6: Cloud

Benutzerkonten, Cloudspeicherung, Synchronisierung, externe Anbieter, Backup.

Abnahme: Synchronisierung übersteht Abbruch und Offlinebetrieb, gleichzeitige Änderungen führen nie zu stillem Datenverlust (Tests mit Fehlerinjektion), S3- und WebDAV-Adapter gegen echte Testserver, Lastnachweis für horizontale Skalierung, Sicherheitsprüfung des Backends.

**Stand 04.11.2026:** Umgesetzt, Nachweise in [docs/specs/cloud.md](docs/specs/cloud.md). **Nicht vollständig abgenommen:** Der Lastnachweis für horizontale Skalierung fehlt, auf einem Rechner stieg der Durchsatz mit mehr Instanzen nicht. Die Sicherheitsprüfung ist nur eine Eigenprüfung. Ein laufender Clouddienst existiert nicht, das Betriebsmodell ist offen.

## Phase 7: Team

Teamverwaltung, Rechte, gemeinsame Projekte, Konfliktmanagement, Selbsthosting.

Abnahme: Alle fünf Rollen durch Berechtigungstests abgedeckt, Bearbeitungsbereiche und Sperren halten elektrische und mechanische Daten konsistent, Selbsthosting nach Anleitung auf sauberem System installierbar, Audit-Protokoll vollständig.

**Stand 04.11.2026:** Umgesetzt, Nachweise in [docs/specs/team.md](docs/specs/team.md) und [docs/SELF_HOSTING.md](docs/SELF_HOSTING.md). Zu den Grenzen: „Konsistent“ heißt, Abweichungen zwischen Schaltplan und Leiterplatte werden gemeldet, nicht behoben. Das saubere System ist ein frisches Ubuntu in WSL, kein eigener Server. Echtzeit-Zusammenarbeit im selben Bereich gibt es nicht. Die unabhängige Sicherheitsprüfung aus Phase 6 steht weiter aus.

## Phase 8: Kommerzielles System

**Entfallen.** TronicCAD ist freie Software unter Apache-2.0, ohne Editionen, Aktivierung und Bezahlsystem, siehe [ADR 0004](docs/adr/0004-open-source.md). Die frühere Umsetzung liegt in der Git-Geschichte.

## Phase 9: Updates und Sicherheit

Signierte Updates, Sicherheitsprüfungen, Releasekanäle, Wiederherstellung, Compliance.

Abnahme: Manipulierte, falsch signierte und ältere Updates werden abgelehnt (Tests, siehe Advisory in [SECURITY.md](SECURITY.md)), Backup vor größeren Updates (am 14.12.2026 ersetzt durch die Rückfrage vor dem Umstellen älterer Projekte), Schlüsselverwaltung dokumentiert, externer Penetrationstest, CRA-Anwendbarkeit fachlich geprüft.

**Stand 05.11.2026:** Technisch umgesetzt, Nachweise in [docs/specs/updates.md](docs/specs/updates.md) und [docs/RELEASE.md](docs/RELEASE.md). **Zwei Abnahmekriterien sind nicht erfüllt und können es nur extern werden:** der Penetrationstest ([Auftragsbeschreibung](docs/PENTEST_SCOPE.md)) und die fachliche Prüfung des CRA ([Vorarbeit](docs/CRA_ASSESSMENT.md)). **Phase 9 ist deshalb nicht abgenommen.**

## Phase 10: Veröffentlichung

Installer, Dokumentation, Support, Website, Testversion, kommerzielle Freigabe.

Abnahme: Die 16 Kriterien aus Abschnitt Q des Produktauftrags sind einzeln belegt, inklusive signierter Installer auf allen Plattformen und fachlich-rechtlicher Freigabe.

**Stand 05.11.2026: Nicht abgenommen, und die kommerzielle Freigabe ist nicht erteilt.** Die Kriterien sind einzeln bewertet in [docs/RELEASE_READINESS.md](docs/RELEASE_READINESS.md): 3 belegt, 7 belegt mit wesentlichen Einschränkungen, 3 teilweise, 3 nicht erfüllt. Gebaut sind Windows-Installer, Debian-Paket, Handbuch, Support-Ablauf und Website. Es fehlen macOS, jede Signatur, Support mit Kontaktadresse, externe Prüfungen und die Rechtsprüfung. Ein großer Teil davon kann nur außerhalb der Entwicklung entschieden werden.
