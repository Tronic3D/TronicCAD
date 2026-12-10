# Nächste Version: Funktionen, die TronicCAD abheben

Stand: 20.11.2026. **Alles in diesem Dokument ist geplant, nichts davon ist gebaut.** Die Punkte stammen aus der Durchsicht vom 19.11.2026. Der Auftraggeber hat am 20.11.2026 entschieden, sie in die Planung zu übernehmen. Die Roadmap führt sie im Abschnitt „Nächste Version“.

Ziel ist ein kurzer Weg vom Schaltplan zur bestellten Platine. Jeder Schritt soll im Programm prüfbar sein, ohne fremde Werkzeuge.

## Reihenfolge

Die Reihenfolge folgt dem Nutzen für den Weg zur Bestellung und den Abhängigkeiten:

| Nr. | Funktion | Hängt ab von | Offene Entscheidung |
|---|---|---|---|
| N1 | Prüfliste „bestellbereit“ | – | keine |
| N2 | Fertigerprofile | N1 (zeigt das Profil an) | welche Fertiger zuerst |
| N3 | Gerber-Ansicht vor dem Export | – | keine |
| N4 | Vorlagen mit Umriss, Bohrungen und Steckerleisten | – | keine |
| N5 | Stückliste mit Preisen und Verfügbarkeit | N1 (zeigt fehlende Teilenummern) | Händler, Zugangsdaten, Nutzungsbedingungen |
| N6 | STEP lesen und schreiben | – | Bibliothek und Lizenz |

N1, N3 und N4 können ohne weitere Entscheidung beginnen. N2, N5 und N6 brauchen vorher eine Entscheidung des Auftraggebers, die bei jedem Punkt steht.

Für jeden Punkt gilt die Definition of Done aus CONTRIBUTING.md: eigener Spezifikationsabschnitt, keine Platzhalterfunktionen, Tests mit Fehlerfällen, Handbuch und Texte in vier Sprachen. Neue Abhängigkeiten werden nach IP_COMPLIANCE.md geprüft.

## N1: Prüfliste „bestellbereit“

**Stand 20.11.2026: umgesetzt.** Code: Crate `tronic-readiness`, Befehl `pcb_readiness`, Oberfläche `apps/desktop/src/readiness/`. Punkt 9 prüft vorerst nur den Wert; die Teilenummer kommt mit N5. Der Export schreibt die Notiz als `<Name>-readiness.json` ins Paket, nur wenn Punkte offen waren. Die Prüfliste erscheint vor dem Export, sobald eine Zeile nicht grün ist, also auch bei Warnungen. Die Zuordnung der DRC-Befunde: `outline_missing` und `outline_invalid` zu Punkt 6, `unconnected` zu Punkt 5, Bohr- und Restringregeln zu Punkt 7, alle übrigen zu Punkt 2. Eine Abweichung „Bauteil ohne Footprint“ (kein oder leerer Name) gehört zu Punkt 4, die übrigen Abweichungen zu Punkt 3.

Ein Bildschirm vor dem Fertigungsexport. Jede Zeile ist grün, gelb (Warnung) oder rot (Fehler). Ein Klick auf eine Zeile springt zur Stelle im Schaltplan oder auf der Platine.

Prüfungen, alle aus vorhandenen Daten:

1. ERC ohne Fehler (vorhandene Prüfung in `tronic-erc`).
2. DRC ohne Fehler (`tronic-drc`).
3. Schaltplan und Leiterplatte ohne Abweichung (`tronic-pcb::sync`, einschließlich `MissingFootprint`).
4. Kein Bauteil ohne Footprint.
5. Keine offenen Verbindungen (Luftlinien) auf der Platine.
6. Ein geschlossener Umriss.
7. Bohrdurchmesser innerhalb der Designregeln, später innerhalb des Fertigerprofils (N2).
8. Bestückungsdruck nicht über Pads (Warnung).
9. Stückliste vollständig: jedes Bauteil hat einen Wert und, wenn N5 da ist, eine Teilenummer (Warnung).

Verhalten:

- Die Prüfliste wird im Backend berechnet (neuer Befehl, Ergebnis als Liste von `{ code, severity, params, target }`). Die Oberfläche zeigt nur an und übersetzt die Codes.
- Der Export bleibt möglich, auch wenn rote Zeilen da sind. TronicCAD verlangt dann eine ausdrückliche Bestätigung und vermerkt im Fertigungspaket, welche Punkte offen waren.
- Die Prüfliste verändert nichts am Projekt.

Abnahme:

- Ein Test je Prüfung mit einem Projekt, das genau diesen Fehler hat, und mit dem NE555-Beispiel, das vollständig grün ist, sobald es geroutet ist.
- Der Sprung zur Stelle ist im e2e-Test belegt.

## N2: Fertigerprofile

**Stand 20.11.2026: umgesetzt.** Code: `crates/tronic-profiles` (Format, Prüfung, Vorschau, Status), Befehl `ApplyProfile` in `tronic-pcb`, Dialog in `apps/desktop/src/profiles`. Mitgeliefert: JLCPCB 2 und 4 Lagen, PCBWay Standard, AISLER 2 und 4 Lagen (35 µm, ENIG). Werte, Wortlaut und Ableitungen stehen in `docs/MANUFACTURER_PROFILES.md`; **eine Person muss sie noch gegen die Quellen prüfen**, alle Profile tragen `reviewed: false`.

Dazu kam: Die Designregeln kennen jetzt eigene Mindestwerte für Via-Bohrung und Via-Restring (`min_via_drill`, `min_via_annular_ring`, leer = wie allgemein). Ohne sie hätte ein Profil Vias so groß wie Pads verlangen müssen, etwa 0,5 statt 0,25 mm bei AISLER. Den Lochabstand gibt es weiter nur einmal; das Profil setzt dort den strengeren Wert für Pads.

Nicht umgesetzt: Exportoptionen hängen nicht vom Profil ab, weil der Export keine fertigerabhängigen Optionen hat. Die größte Plattengröße, Lötstoppsteg und Schlitze bildet das Modell nicht ab.

Ein Profil setzt die Designregeln (`DesignRules` in `tronic-pcb/src/model.rs`) und die Exportoptionen auf die veröffentlichten Grenzen eines Fertigers: Mindestabstand, Mindestbahnbreite, Bohrdurchmesser, Restring, Lochabstand, Abstand zum Rand, Lötstopprand, Lagenzahl und Plattendicke.

Verhalten:

- Profile sind Daten, kein Code: eine JSON-Datei je Profil mit Quelle (Webadresse), Abrufdatum und Gültigkeit je Wert. Mitgeliefert werden nur Profile, deren Werte aus einer öffentlichen Quelle stammen und belegt sind. Der Benutzer kann eigene Profile anlegen, ändern und als Datei weitergeben.
- Ein Profil wird mit einer Vorschau angewendet. Die Vorschau zeigt jede geänderte Regel mit altem und neuem Wert, und der Schritt ist rückgängig zu machen.
- Das Projekt speichert, welches Profil gilt, und den Stand der Werte. Ändern sich die mitgelieferten Werte mit einem Update, meldet TronicCAD das und übernimmt nichts ohne Zustimmung.
- Die Prüfliste (N1) und der Export nennen das Profil.
- Jedes Profil trägt den Hinweis, dass die Werte des Fertigers maßgeblich sind und sich ändern können. Das passt zur Haftungsbeschränkung.

Offene Entscheidung: Welche Fertiger zuerst? Vorschlag: zwei bis drei, die ihre Grenzen öffentlich und vollständig angeben. Die Werte müssen von einer Person gegen die Quelle geprüft werden, bevor das Profil mitgeliefert wird.

Abnahme:

- Test: Ein Profil anwenden ändert genau die genannten Regeln, und das Rückgängigmachen stellt den alten Stand her.
- Test: Eine Profildatei mit fehlender Quelle, unbekanntem Feld oder unsinnigen Werten (negativ, Bohrung größer als Pad) wird abgelehnt.
- DRC-Test: Eine Platine, die mit den Standardregeln sauber ist, meldet unter einem strengeren Profil genau die erwarteten Verstöße.

## N3: Gerber-Ansicht vor dem Export

**Stand 20.11.2026: umgesetzt.** Code: Crate `tronic-gerber` (Leser und Abgleich), Befehl `pcb_gerber_preview`, Oberfläche `apps/desktop/src/gerber/`. Der Leser versteht alles, was TronicCAD schreibt, dazu Bögen im Mehrquadranten-Modus, Polygon-Blenden, Zoll und Excellon mit ganzzahligen Koordinaten. Er lehnt mit einem übersetzten Fehler ab: Blenden-Makros, Schritt und Wiederholung, Bildtransformationen, den Einquadranten-Modus, Langlöcher und Fräswege. Die Ansicht liest die Dateien im Speicher, sie schreibt nichts. Der Abgleich prüft Pads, Vias, Bohrungen und Umrissecken. Bestückungsdruck und Lötstopp vergleicht er nicht. Fremde Dateien öffnen kann sie noch nicht; das bleibt der spätere Schritt. Der Vergleich mit gerbonara läuft über `scripts/gerber_crosscheck.py` in `scripts/quality.mjs` und im e2e-Test, jeweils nur mit `TRONICCAD_VERIFY_PYTHON`.

Die erzeugten Fertigungsdateien im Programm ansehen, bevor sie den Rechner verlassen. Angezeigt wird, was in den Dateien steht, nicht das Modell der Platine. Nur so zeigt die Ansicht Fehler im Export selbst.

Umfang:

- Ein eigener Leser für Gerber X2 (RS-274X) und Excellon in Rust, als Teil von `tronic-fab` oder als eigener Crate. Er muss mindestens alles lesen, was TronicCAD schreibt. Fremde Gerber-Dateien sind ein späterer Schritt.
- Ansicht mit Canvas 2D wie die Platine: Lagen einzeln ein- und ausschalten, Farbe je Lage, Ansicht von oben und von unten, Messwerkzeug.
- Vergleich: Abweichungen zwischen Gerber-Inhalt und Platinenmodell werden markiert (zum Beispiel ein Pad, das in der Datei fehlt).
- Erreichbar aus dem Exportdialog und aus der Prüfliste (N1).

Abnahme:

- Der eigene Leser liest alle Dateien der bekannten Testplatine bei 1, 2, 4, 6 und 8 Lagen. Das Ergebnis stimmt mit dem unabhängigen Parser überein, der schon in der Qualitätsprüfung läuft (gerbonara, `TRONICCAD_VERIFY_PYTHON`).
- Fehlerfälle: abgeschnittene Datei, unbekannter Befehl, fehlende Blende. Jeder ergibt einen übersetzten Fehler, keinen Absturz.

## N4: Vorlagen mit Umriss, Bohrungen und Steckerleisten

**Stand 20.11.2026: umgesetzt, mit zwei Abweichungen.** Code: `crates/tronic-library/src/templates.rs`, Sperre in `tronic-pcb` (`FootprintInstance::locked`, Befehl `SetLocked`). Vier Vorlagen: Arduino-Uno-Shield, Raspberry-Pi-HAT, Pico-Träger (40 × 64 mm, eigene Festlegung), Europakarte mit M3-Bohrungen 5 mm vom Rand (eigene Festlegung). Die Maßquellen stehen in `docs/LIBRARY_PROVENANCE.md`; eine Person muss sie noch gegen die Zeichnungen prüfen.

Abweichungen vom Plan: **Sperrflächen** gibt es nicht, weil das Leiterplattenmodell keine kennt. Ebenso fehlt der **Kameraschlitz** des HAT, weil der Umriss nur ein Polygon ohne innere Ausschnitte ist. Beides braucht eine Erweiterung des Modells und ist ein eigener Schritt.

Neu dazu: Footprints ohne nummerierte Pads (Befestigungsbohrungen) gehören nur zur Leiterplatte. Der Abgleich mit dem Schaltplan lässt sie stehen und meldet sie nicht. Der DRC misst sie am Loch statt am Sperrbereich und zählt sie nicht als Überlappung von Bauteilen.

Heute gibt es Umrissvorlagen (Rechteck, Europakarte, halbe Europakarte, Raspberry-Pi-HAT in `pcb/outlines.ts`) und das NE555-Beispiel. Eine Vorlage soll künftig zusätzlich enthalten:

- Befestigungsbohrungen an der richtigen Stelle;
- die Steckerleiste als Bauteil im Schaltplan und als fest platzierten, gesperrten Footprint auf der Platine, mit Netznamen nach der Belegung des Boards;
- Sperrflächen, wo das Board es verlangt (zum Beispiel unter dem Raspberry-Pi-Kamerastecker).

Erste Vorlagen: Arduino-Uno-Shield, Raspberry-Pi-HAT, Raspberry-Pi-Pico-Träger, Europakarte mit Befestigungslöchern.

Verhalten:

- Vorlagen liegen wie die Beispiele in `tronic-library` und werden mit Bearbeitungsbefehlen aufgebaut, also mit denselben Prüfungen wie eine Handeingabe.
- Die Maße stammen aus den veröffentlichten mechanischen Zeichnungen der Boards. Die Quelle steht in `docs/LIBRARY_PROVENANCE.md`, und eine Person prüft die Maße gegen die Zeichnung.
- Die Startseite zeigt die Vorlagen bei „Neu aus Vorlage“, dort wo heute das NE555-Beispiel und die Umrisse stehen.
- Eine Leiste der Arduino-Uno-Reihe liegt außerhalb des 2,54-mm-Rasters. Dafür braucht die Bibliothek einen eigenen Footprint mit freier Pad-Lage. Er fehlt heute, deshalb ist der Arduino Uno bisher nicht in der Bibliothek.

Abnahme:

- Test je Vorlage: Netze der Steckerleiste, Lage der Bohrungen auf 0,01 mm, DRC ohne Fehler.
- e2e: Projekt aus Vorlage anlegen, die Platine zeigt Umriss, Bohrungen und die gesperrte Leiste.

## N5: Stückliste mit Preisen und Verfügbarkeit

**Stand 21.11.2026: umgesetzt, gegen echte Händler nicht geprüft.** Mouser, Digi-Key, TME und eigene Quellen; Bedingungen, Formate und Abnahme in [prices.md](prices.md). Dazu kam die Teilenummer je Bauteil im Schaltplan (`Component.part_number`, `manufacturer`).

Die Stückliste fragt bei Händlern Preis, Lagerbestand und Lieferzeit je Teilenummer ab und zeigt die Summe für eine gewählte Stückzahl.

Datenschutz und Zustimmung:

- Dafür gehen Teilenummern und Mengen an einen fremden Dienst. Das geschieht nur nach ausdrücklicher Zustimmung, wie bei der KI: Vor der ersten Abfrage zeigt TronicCAD, welche Daten an welchen Anbieter gehen. Die Zustimmung gilt je Anbieter und lässt sich widerrufen.
- Namen von Projekt und Benutzer, Netze und Schaltplan gehen nie hinaus.
- API-Schlüssel liegen im Schlüsselspeicher des Betriebssystems, wie die Schlüssel der KI.
- Ohne Netz oder ohne Zustimmung funktioniert die Stückliste wie heute.

Umsetzung: Ein Adapter `PriceProvider` nach dem Muster von `AiProvider` und `StorageProvider`. Er hängt vom Kern ab, nie umgekehrt. Antworten werden mit Abrufzeit zwischengespeichert. Die Anzeige sagt immer, wie alt ein Preis ist.

Offene Entscheidung: Welche Händler oder Preisdienste? Jeder hat eigene Nutzungsbedingungen, Abfragegrenzen und Zugangsdaten. Die Bedingungen müssen vorher geprüft werden, insbesondere ob Preise in einer freien Software angezeigt werden dürfen. Ohne diese Entscheidung wird nur der Adapter mit einem nachgebildeten Server für Tests gebaut.

Abnahme:

- Test mit nachgebildetem Server: Zustimmung fehlt, also keine Anfrage. Zustimmung widerrufen, also keine weitere Anfrage. Zeitüberschreitung, Fehlerantwort und Abfragegrenze ergeben übersetzte Meldungen.
- Test: Die ausgehende Anfrage enthält nur Teilenummern und Mengen.
- Gegen einen echten Anbieter erst nach der Entscheidung. Bis dahin steht in Handbuch und Bericht, dass das nicht geprüft ist.

## N6: STEP lesen und schreiben

**Stand 20.11.2026: Stufe 1 umgesetzt, Stufen 2 und 3 offen.** Code: `crates/tronic-step`. Die Datei ist AP214 mit exakter Geometrie, ganz ohne CAD-Kern und ohne neue Abhängigkeit: Die Platine ist ein Prisma mit zylindrischen Bohrungen, jedes Bauteil ein Quader oder Zylinder aus seinen Körpern, mit Namen und Farbe. Abweichend vom Plan sind importierte Dreiecksmodelle nicht als Netz enthalten, sondern als Hüllquader. Für ein Gehäuse ist das die sichere Seite; Netze kommen mit Stufe 2.

Prüfung: `scripts/step_crosscheck.py` liest die Dateien der Testplatine, des HAT und des Uno-Shields mit Open CASCADE in FreeCAD 1.1 zurück. Es prüft gültige, geschlossene Körper, Umriss, Dicke, Volumen und jede Bohrung auf 0,01 mm. In `quality.mjs` läuft das mit `TRONICCAD_FREECAD`. Manuell geprüft am 20.11.2026: FreeCAD 1.1.4 und SolidCraft öffnen die Datei ohne Fehler und Warnung. SolidCraft misst am HAT 65 × 56,5 × 1,6 mm, die vier Bohrungen mit 2,75 mm bei 3,5 mm vom Rand und die 40 Leistenbohrungen mit 1 mm im Raster 2,54 mm.

STEP öffnet zwei Wege: Die 3D-Modelle der KiCad-Bibliothek kommen in die 3D-Ansicht, und die bestückte Platine geht in ein Gehäuse-CAD. Das ist der größte Schritt für die 3D-Ansicht und der aufwendigste Punkt dieser Liste.

Lage heute: [ADR 0002](../adr/0002-3d-rendering.md) lehnt STEP ab. Der Grund: STEP-Modelle beschreiben Flächen exakt (B-Rep, NURBS), und eine Bibliothek, die das zuverlässig in Dreiecke umsetzt, ist nicht freigegeben. Open CASCADE steht unter LGPL-2.1 mit Ausnahme und ist nach IP_COMPLIANCE.md nicht freigegeben.

Weg in Stufen:

1. **Schreiben zuerst.** Die Platine als STEP auszugeben ist ohne CAD-Kern machbar: Platte, Bohrungen und Bauteile als einfache Körper oder als Dreiecksnetze (STEP AP242 mit tessellierter Geometrie). Das reicht für die Gehäusekonstruktion. Erfolgreich ist es, wenn mindestens zwei verbreitete CAD-Programme die Datei öffnen und die Maße stimmen.
2. **Lesen prüfen (bewertet am 20.11.2026, Ergebnis in ADR 0002):** 587 von 622 Modellen fehlerfrei und maßhaltig, 23 deutlich falsch, Farben und Einheiten fehlen. Freigegeben am 20.11.2026; STEP-Modelle lassen sich in der 3D-Ansicht importieren (`tronic-stepread`). KiCad-Footprints bringen ihr Modell seit dem 20.11.2026 mit (`tronic-kicad/src/model3d.rs`). Die Platzierung mit Versatz und Drehung ist gegen den STEP-Export von KiCad 10 (`kicad-cli pcb export step`) geprüft, gemessen mit FreeCAD. Sechs Footprints stimmen auf 0,01 mm überein, darunter Drehungen um 90° und Versätze. Nur sichtbare Modelle zählen; von mehreren sichtbaren nimmt TronicCAD das erste. Ursprünglicher Plan: Die Rust-Bibliothek truck (`truck-stepio`, Apache-2.0) auf Lizenz, Reife und Ergebnis an einer Auswahl der KiCad-Modelle prüfen. Messlatte: Anteil der Modelle, die ohne Fehler und maßhaltig in Dreiecke umgesetzt werden. Erst danach fällt die Entscheidung, und ADR 0002 wird ergänzt.
3. **Übergang (gezählt am 20.11.2026, nicht gebaut):** Die installierte KiCad-10-Bibliothek hat 15472 Footprints. 14860 davon verweisen auf ein 3D-Modell, und 7521 dieser Verweise führen zu einer vorhandenen Datei. Alle 7256 Modelldateien sind STEP; eine WRL-Datei liefert KiCad 10 nicht mehr mit. Die Zuordnung zu WRL brächte damit kein Modell, und die KiCad-Modelle kommen nur über Stufe 2 in die 3D-Ansicht. Ursprünglicher Plan: TronicCAD liest WRL schon (`tronic-3d/src/import.rs`). Wo die KiCad-Bibliothek neben dem STEP-Modell eine WRL-Datei mitliefert, kann die Zuordnung sie automatisch nehmen. Heute zeichnet der KiCad-Import stattdessen einen angenäherten Körper (`tronic-kicad/src/footprints.rs`). Wie viele Modelle eine WRL-Datei haben, wird an der eingelesenen Bibliothek gezählt, bevor das gebaut wird.

Offene Entscheidung: Ob die Bewertung in Stufe 2 eine Bibliothek freigibt oder ob ein eigener STEP-Leser für einen begrenzten Umfang gebaut wird. Beides braucht vorher eine Lizenzprüfung.

Abnahme Stufe 1: Ein Test schreibt die STEP-Datei der Testplatine und liest sie mit einem unabhängigen Leser zurück. Maße und Bohrungen stimmen auf 0,01 mm. Die Prüfung in fremden CAD-Programmen ist eine manuelle Prüfung und wird als solche vermerkt.
