# Entwicklungsbericht

## 21.11.2026: N5, Stückliste mit Preisen und Verfügbarkeit

- **Stückliste und Preise:** neuer Dialog unter Werkzeuge. Die Zeilen kommen aus dem Schaltplan, Teilenummern lassen sich je Zeile setzen (neu: Teilenummer und Hersteller je Bauteil). Je Händler gibt es eine Spalte mit Summe, Stückpreis, Lager, Lieferzeit und Alter der Angabe, dazu eine Summe für die gewählte Anzahl Platinen und die Quellenangabe, die die Bedingungen verlangen.
- **Anbieter:** Mouser, Digi-Key, TME und eigene Quellen mit einer kleinen, dokumentierten JSON-Schnittstelle. Bedingungen am 21.11.2026 geprüft (Digi-Key und TME im Wortlaut, Mouser über eine Suche, weil die Seite automatische Abrufe sperrt).
- **Datenschutz:** Abfrage nur nach Zustimmung je Anbieter, mit Anzeige der gesendeten Teilenummern und Mengen. Zurückziehen löscht die gespeicherten Antworten, Schlüssel liegen im Schlüsselspeicher.

**Geprüft:** `cargo test -p tronic-prices`:
- 7 Tests gegen einen nachgebildeten Server: Formate von Mouser, Digi-Key und TME, ausgehende Daten, Bündelung, Fehlercodes, Zustimmung und Speicher.
- Stücklisten-Gruppierung und Kostenrechnung.

Dazu die Tauri-Tests (nur Teilenummern und Mengen, Summen), vitest (Dialog: Zustimmung vor der Abfrage, Anzeige des Gesendeten, Zurückziehen, Teilenummer für alle Bauteile der Zeile) und Übersetzungen.

**Nicht geprüft:** keine Abfrage gegen die echten Händler, dafür fehlen Zugänge. Digi-Keys Zustimmung zum Zugang mit Client-ID und Secret steht aus.

## 20.11.2026: KiCad-Footprints bringen ihr 3D-Modell mit

- **Automatisch:** Kommt ein KiCad-Footprint auf die Platine, liest TronicCAD sein STEP-Modell aus `3dmodels` und setzt es mit Versatz, Drehung und Maßstab wie KiCad. Ein genanntes WRL, das es nicht gibt, wird durch das STEP gleichen Namens ersetzt. Versteckte Varianten (`(hide yes)`) werden übergangen. Nach 10 s ohne Ergebnis behält das Teil seinen angenäherten Körper.
- **Nachladen:** In der 3D-Ansicht unter „Bauteile“ lädt „3D-Modelle aus KiCad laden“ die Modelle für Teile, die schon auf der Platine liegen. Selbst importierte Modelle bleiben.
- **Geprüft gegen KiCad:** Sechs Footprints der KiCad-10-Bibliothek, darunter asymmetrische DIP-Schalter mit 90°-Drehung, der Pico mit Versatz und mehreren Varianten sowie Relais und LGA mit kleinem Versatz. TronicCAD hat sie gesetzt, `kicad-cli pcb export step` ebenso, und FreeCAD hat beides gemessen. Die Hüllboxen stimmen auf 0,01 mm, bis auf die Plattendicke von KiCad in Z. Ein erster Lauf zeigte beim Pico einen Fehler: `(hide yes)` wurde nicht erkannt.

**Geprüft:** `cargo test -p tronic-kicad` (Modellverweis, versteckte Varianten, Pfad neben den Footprints, Platzierung; Fixture mit WRL→STEP-Tausch). e2e `kicad.mjs` mit neuem Schritt (Modell automatisch, 1,25 × 2 × 0,5 mm nach Drehung, Nachladen per Knopf).

## 20.11.2026: N6 Stufe 2, STEP-Modelle lesen

- **Bewertung:** truck-stepio an 622 KiCad-Modellen gegen Open CASCADE gemessen. 587 sind fehlerfrei und maßhaltig, 23 deutlich falsch, 12 brauchten über 60 s. Ergebnis in ADR 0002; der Projektinhaber hat die Bibliothek freigegeben.
- **Import:** In der 3D-Ansicht lassen sich STEP-Modelle importieren, ohne Farben. Die Einheit kommt aus der Datei (mm, cm, m, Zoll, Fuß), die Zeitgrenze liegt bei 30 s. Steht ein Modell weit über seinen Footprint hinaus, warnt TronicCAD.
- **Abhängigkeiten:** neue Crate `tronic-stepread` kapselt truck; VTK-Ausgabe abgeschaltet (107 Pakete im Baum, alle Lizenzen erlaubt). Die truck-Pakete werden auch im Debug-Build optimiert übersetzt.

**Geprüft:** `cargo test -p tronic-stepread` (Einheiten, Ablehnungen, eigene STEP-Dateien der Testplatine und des HAT maßgenau zurückgelesen, Zoll-Datei skaliert; mit `--include-ignored` zwei KiCad-Modelle mit ihren Maßen), `tronic-3d` (Überstand gegen den Footprint).

## 20.11.2026: N6 Stufe 1, STEP-Export

- **STEP für das Gehäuse:** Die Platine geht als STEP (AP214) hinaus. Die Platte hat alle Bohrungen als echte Zylinder, Bauteile sind Quader oder Zylinder aus ihren Körpern, mit Namen und Farbe; Teile mit importiertem Modell stehen als Hüllquader darin. Eigener Schreiber in `tronic-step`, ohne CAD-Kern und ohne neue Abhängigkeit.
- **Aufruf:** 3D-Ansicht › „Als STEP exportieren …“ oder Werkzeuge › „STEP exportieren …“.
- **Abgelehnt:** Platinen ohne Umriss, und Bohrungen, die einander oder den Rand berühren, weil daraus kein gültiger Körper wird.

**Geprüft:** `cargo test -p tronic-step` (10 Tests: jede Kante zweimal in beiden Richtungen, Testplatine mit Maßen und Bohrungen, Körper und Farben, HAT mit 44 Bohrungen, Ablehnungen, Zeichen außerhalb von ASCII). Unabhängiger Leser: `scripts/step_crosscheck.py` mit FreeCAD 1.1.4 (Open CASCADE) für Testplatine, HAT und Uno-Shield, gültige Körper, Volumen, alle Bohrungen auf 0,01 mm. Manuell in SolidCraft geöffnet, ohne Fehler und Warnung, Maße nachgemessen. Eine erste Fassung mit sechs Nachkommastellen ergab dort eine Toleranzwarnung an den gerundeten Ecken. Jetzt sind es zehn Stellen. **Offen:** Stufe 2 (STEP lesen) und Stufe 3 (WRL-Modelle der KiCad-Bibliothek).

## 20.11.2026: N2, Fertigerprofile

- **Fünf Profile** mitgeliefert: JLCPCB 2 und 4 Lagen, PCBWay Standard, AISLER 2 und 4 Lagen (35 µm, ENIG). Jeder Wert trägt den Wortlaut der Seite, von der er stammt; Quelle und Abrufdatum stehen im Profil. Liste mit Ableitungen: `docs/MANUFACTURER_PROFILES.md`, erzeugt aus den Profildateien.
- **Vorschau und ein Schritt:** Der Dialog zeigt jede Regel mit altem und neuem Wert. Standardwerte für neue Bahnen und Vias werden angehoben, wenn sie sonst unter einem Mindestwert lägen. Werte, die der Fertiger nicht nennt, bleiben und werden aufgeführt. Anwenden ist ein Befehl mit Rückgängig.
- **Stand im Projekt:** Die Platine merkt sich Profil, Revision und die gesetzten Werte. Die Seitenleiste meldet Änderungen von Hand und neuere Werte eines mitgelieferten Profils; übernommen wird nichts ohne erneutes Anwenden. Prüfliste und Fertigungspaket (`…-profile.json`) nennen das Profil.
- **Eigene Profile:** aus den aktuellen Regeln speichern, als Datei exportieren und importieren, löschen. Dateien mit fehlender Quelle, unbekanntem Feld oder unsinnigen Werten werden abgelehnt.
- **Via-Regeln:** eigene Mindestwerte für Via-Bohrung und Via-Restring, weil alle drei Fertiger sie getrennt angeben.

**Geprüft:** `cargo test` für tronic-profiles (8 Tests: mitgelieferte Profile gültig und mit Wortlaut, Anwenden ändert genau die genannten Regeln und Rückgängig stellt her, Lagen und Dicke, Via-Werte fallen weg, 14 kaputte Dateien abgelehnt, strengeres Profil meldet genau die erwarteten DRC-Verstöße, Status, eigenes Profil liest sich gleich zurück), tronic-pcb, tronic-drc, tronic-readiness; clippy, fmt, vitest (Dialog: Vorschau mit Wortlaut, Anwenden, Löschen nur nach Nachfrage, Speichern), tsc. **Offen:** Die Werte prüft noch eine Person gegen die Quellen.

## 20.11.2026: N4, Vorlagen mit Bohrungen und Steckerleisten

- **Vier Vorlagen** auf der Startseite: Arduino-Uno-Shield, Raspberry-Pi-HAT, Pico-Träger, Europakarte. Sie bringen Umriss, Befestigungsbohrungen und die Steckerleiste mit, im Schaltplan mit einem Label je Pin. Die Maße stammen aus Quellen:
  - HAT: aus der Zeichnung von Raspberry Pi, die nur als Vektorgrafik vorliegt und dafür gerendert wurde.
  - Uno: aus der Zeichnung von Wayne and Layne in mil, abgeglichen mit dem KiCad-Footprint. Der Versatz von 160 mil zwischen D7 und D8 ist exakt, nicht auf 0,01 mm gerundet.
- **Sperre:** Bauteile lassen sich sperren; Vorlagenteile sind es von Anfang an. Kästchen „Gesperrt“ in den Eigenschaften, gesperrte Teile lassen sich nicht ziehen.
- **Bohrungen ohne Schaltplan:** Footprints ohne nummerierte Pads gehören nur zur Leiterplatte. Der DRC misst sie am Loch und zählt sie nicht als Überlappung.
- **Neu in der Bibliothek:** `hole:m2_5` (HAT-Bohrung), `board:arduino_uno` und das Symbol `devboard:arduino_uno`.
- **Nicht umgesetzt:** Sperrflächen und der Kameraschlitz des HAT, weil das Modell keine Sperrflächen und keine inneren Ausschnitte kennt.

**Geprüft:** `cargo test` für tronic-library (Vorlagen: Lage von Pin 1, Bohrungen, Netze, 160-mil-Versatz, Abgleich ohne Abweichung), tronic-pcb (Sperre, Rückgängig, Speichern nur wenn gesetzt, Bohrungen beim Abgleich und beim Löschen), tronic-drc (Bohrung am Rand, keine Überlappung), tronic-readiness (jede Vorlage ohne DRC-, Bohr- und Abgleichsfehler); clippy, fmt, vitest, tsc. e2e lokal: `ui.mjs` 14/14 mit neuem Schritt für die HAT-Vorlage (fünf gesperrte Teile, Abgleich ohne Änderung, Verschieben abgelehnt, nach dem Entsperren möglich), `pcb.mjs` 27/27. **Offen:** Die Maße prüft noch eine Person gegen die Zeichnungen.

## 20.11.2026: N3, Gerber-Ansicht vor dem Export

- **Eigener Leser:** Neuer Crate `tronic-gerber` liest Gerber X2 und Excellon. Was er nicht versteht (Makros, Schritt und Wiederholung, Transformationen, Langlöcher), lehnt er mit Code und Zeile ab, statt falsch zu zeichnen.
- **Ansicht:** **Werkzeuge > Gerber-Ansicht …**, außerdem aus der Formatwahl des Exports und aus der Prüfliste. Gezeigt wird, was der Leser aus den gerade erzeugten Dateien liest: Lagen einzeln schaltbar, von oben oder gespiegelt von unten, Messen, Einpassen. Jede Lage wird auf einer eigenen Fläche gezeichnet, damit freigestellte Flächen (LPC) nur ihre eigene Lage betreffen.
- **Abgleich:** Pads, Vias, Bohrungen und Umrissecken der Leiterplatte müssen in den Dateien stehen; was fehlt, wird gelistet und angesprungen.

**Geprüft:** `cargo test -p tronic-gerber` (9 Tests: alle Dateien der Testplatine bei 1, 2, 4, 6 und 8 Lagen gelesen und ohne Abweichung abgeglichen, bekannte Positionen und Breiten, entfernter Pad-Blitz und fehlende Bohrung gefunden, Fehlerfälle mit Zeile, Bogenrichtung, Zoll, Polygon, Excellon-Formate), vitest 194 (neu: Zeichenreihenfolge, Spiegelung, Ansicht, Abdeckung aller Fehlercodes durch Übersetzungen), tsc, clippy, fmt. e2e lokal: `pcb.mjs` 27/27 mit neuem Schritt für Menü, Lagen, Seitenwechsel, Messen gegen den Maßstab und Rückkehr in die Formatwahl. **Nicht gelaufen:** der Vergleich mit gerbonara (`scripts/gerber_crosscheck.py`), weil gerbonara hier nicht installiert ist. Der eigene Leser hat die Dateien der Testplatine bei allen fünf Lagenzahlen ohne Fehler gelesen.

## 20.11.2026: N1, Prüfliste „bestellbereit“

Erster Punkt der nächsten Version ([Spezifikation](../docs/specs/next-version.md)).

- **Prüfliste:** Neuer Crate `tronic-readiness` fasst ERC, DRC und den Abgleich von Schaltplan und Leiterplatte in neun Zeilen zusammen. Neu geprüft werden Bestückungsdruck auf freiliegenden Pads (einschließlich Lötstopprand, nur auf derselben Seite) und Bauteile ohne Wert. Jede Fundstelle nennt ihren Ort, im Schaltplan oder auf der Leiterplatte.
- **Export:** Statt der bisherigen DRC-Warnung erscheint die Prüfliste, sobald eine Zeile nicht grün ist. Wer trotzdem exportiert, bekommt die offenen Zeilen als `…-readiness.json` ins Paket. Über **Werkzeuge > Prüfliste „bestellbereit“ …** öffnet sie sich jederzeit. Ein Klick auf eine Fundstelle wechselt bei Bedarf ins andere Modul und zeigt die Stelle.
- **Fehler im NE555-Beispiel gefunden:** Die Versorgungsnetze hatten zusätzlich lokale Labels „GND“ und „+5V“. Der ERC meldete dafür zwei Namen je Netz. Diese Netze bekommen jetzt globale Labels; der Test mit dem gerouteten Beispiel ist durchgehend grün.

**Geprüft:** `cargo test -p tronic-readiness` (13 Tests: grüner Durchlauf am gerouteten NE555, ein Fall je Zeile, Serialisierung), `cargo test -p tronic-library`, Test der Paketnotiz in `pcb.rs`, vitest 186 (neu: Dialog), tsc, clippy, fmt. e2e lokal: `pcb.mjs` 26/26 mit neuem Schritt für Prüfliste, Sprung auf der Platine, Abbrechen, Export trotz Fehler mit Notiz sowie Menü und Sprung in den Schaltplan.

## 20.11.2026: Beispielprojekt und Vorlagen auf der Startseite

**Aus der Bedienprüfung (gering):** Neue Nutzer hatten nichts, woran sie TronicCAD ausprobieren konnten.

- **NE555-Blinker:** Ein Beispiel mit fertigem Schaltplan (NE555 als astabiler Multivibrator, LED blinkt mit etwa 1,5 Hz). Es wird in `tronic-library` mit denselben Editierbefehlen gebaut wie von Hand, jeder Pin bekommt eine kurze Leitung mit Netzlabel. Ein Test prüft alle sieben Netze. `project_create` nimmt dafür eine Beispiel-Id; Schaltplan und Umriss gehören zur ersten gespeicherten Fassung.
- **Vorlagen:** Raspberry-Pi-HAT und Europakarte öffnen den Dialog „Neues Projekt“ mit dem passenden Umriss.

**Geprüft:** `cargo test -p tronic-library examples`, vitest mit Test für die Beispielkarte, neuer e2e-Schritt in `e2e/ui.mjs` (Beispiel anlegen, Platine übernehmen: 7 Bauteile).

## 20.11.2026: Befunde „Mittel“ und Designpunkte der Bedienprüfung

- **Footprint-Wahl (M1):** Statt einer langen Auswahlliste öffnet sich ein Feld mit Suche, Filtern (SMD, THT, nur passende Padanzahl) und Vorschau beim Darüberfahren. Ab zwei Zeichen durchsucht es auch die Footprints der Bibliotheksquellen (neuer Befehl `library_footprint_search`). Die Bestückungsart von KiCad-Footprints wird aus den Namen ihrer Bibliotheken abgeleitet („_SMD“, „_THT“); wo die Namen nichts sagen, bleibt sie offen und der Footprint unter jedem Filter sichtbar.
- **Bibliothek (M2):** Gruppen klappen auf und zu, der Zustand bleibt erhalten. Favoriten (Stern) und zuletzt verwendete Bauteile stehen oben. Die Bibliotheken der Quellen lassen sich als Baum durchblättern (`library_source_libraries`, `library_source_browse`); Teile einer Bibliothek werden erst beim Öffnen geladen. Gemerkt wird im Speicher der Oberfläche, nicht im Projekt.
- **Leere Flächen (M3):** Leerer Schaltplan und Platine ohne Bauteile zeigen in der Mitte, wie es weitergeht. Name und Taste standen schon in den Tooltips der Werkzeuge.
- **Designpunkte:** „Einstellungen“ steht nur noch unter Werkzeuge, nicht mehr doppelt unter Hilfe. Ausgegraute Module sagen im Tooltip, dass erst ein Projekt nötig ist. Referenz, Wert und Netzlabel im Schaltplan werden auch stark verkleinert mindestens 8 Pixel groß gezeichnet.

**Geprüft:** vitest (181, neue Tests für Wähler, Bibliothek und Schriftgröße), tsc, clippy, `cargo test -p tronic-kicad` mit Test für Footprint-Suche und Bestückungsart; e2e lokal auf dem Endstand aller drei Einträge: smoke 17/17, ui 13/13, schematic 24/24, pcb 25/25, kicad 12/12, parts 8/8, designer 7/7, datasheet 7/7, ai 25/25, archive 4/4, recovery 13/13, router 12/12, sim3d 30/30, extensions 10/10, easyeda 6/6. Nicht lokal gelaufen: cloud, team, update, ai-real, linux (brauchen Dienste oder ein anderes System); sie laufen in der CI. `e2e/pcb.mjs` liest die Kamera jetzt aus der Zeichenfläche, weil die Ansicht nach der Übernahme eingepasst wird.

## 20.11.2026: Befunde „Hoch“ der Bedienprüfung

**Aus der Bedienprüfung** (`reports/review/`, nicht im Repository): Drei Punkte erschweren den Einstieg am stärksten.

- **Abweichungen ohne Einzelheiten:** Die Leiterplatte meldete nur eine Anzahl. Jetzt klappt die Meldung auf und nennt jede Abweichung, etwa ein Bauteil ohne Footprint, mit dem gesuchten Namen. Nach einer Übernahme mit neuen Bauteilen rückt die Ansicht sie ins Bild; bisher lagen sie außerhalb.
- **Platine ohne Größe:** Neue Projekte bekommen im Dialog eine Leiterplatte: Rechteck nach Maß (vorgegeben 100 × 80 mm), Europakarte, halbe Europakarte, Raspberry-Pi-HAT oder „Später zeichnen“. Der Umriss wird mit dem Projekt angelegt und ist kein rückgängig zu machender Schritt. Fehlt der Umriss, bietet die Übernahme einen mit 3 mm Rand um die Bauteile an.
- **Pinnamen nur bei starkem Zoom:** Ein Feld am Mauszeiger nennt Bauteil, Pinnummer und Pinname. In den Eigenschaften lässt sich die Pinliste aufklappen.

**Geprüft:** vitest, tsc, `cargo test -p tronic-project` mit neuem Test für das Anlegen mit Umriss, clippy. Die e2e-Skripte wählen „Später zeichnen“, wo sie eine leere Platine erwarten; `e2e/pcb.mjs` prüft den vorgegebenen Umriss.

## 19.11.2026: 3D-Ansicht zeigt nur graue Klötze

**Gemeldet beim Praxistest:** Bauteile mit zugewiesenem Footprint erscheinen in der 3D-Ansicht nur als grau-schwarze Klötze, die Footprints sind nicht zu sehen.

**Ursache:**
- Ohne Platinenumriss zeichnete die 3D-Ansicht keine Platte. Pads, Kupfer und Bestückungsdruck liegen als Bild auf der Platte, also fehlten sie ganz. Ein neues Projekt hat zunächst keinen Umriss.
- Jeder KiCad-Footprint bekam denselben dunkelgrauen Quader von 1 mm Höhe über der Fertigungskontur. KiCads eigene 3D-Modelle sind STEP-Dateien, die TronicCAD nicht lesen kann.

**Korrektur:**
- Ohne Umriss steht eine vorläufige Platte 3 mm um die Bauteile, mit Pads, Kupfer und Druck. Ein Hinweis sagt, dass der Umriss fehlt.
- KiCad-Footprints bekommen Körper nach Bauform, wie die eingebauten Teile:
  - Chip-Bauteile mit Metallkappen und der Höhe ihrer Baugröße.
  - Gehäuse wie SO, TSSOP, QFP, QFN, DIP, SOT und TO in Schwarz und mit typischer Höhe, Flügelanschlüsse als Metall.
  - Drähte durch jede durchkontaktierte Bohrung.
  - Stiftleisten mit Stiften, runde Körper für TO-92, LEDs und Elkos.
- Eine Höhe im Namen („_H7mm“) hat Vorrang. Das gilt auch für Footprints aus importierten KiCad-Platinen.

**Geprüft:**
- Neue Tests für die vorläufige Platte und für die Körper (Chip, DIP, Höhe im Namen) schlugen vor der Korrektur fehl und bestehen jetzt. Der alte Test „ohne Umriss keine Platte“ hielt das gemeldete Verhalten fest und prüft jetzt den Fall ohne Bauteile.
- Nachgestellt mit R, C, LED, LM358, 7400, Stiftleiste und BC547 aus KiCad 10: vorher sieben gleiche Quader ohne Platte, jetzt Platte mit Pads und passenden Körpern.
- `e2e/kicad.mjs` 12/12 mit neuem 3D-Schritt, `e2e/sim3d.mjs` 30/30, `cargo test -p tronic-3d -p tronic-kicad`, clippy, tsc, vitest.

**Nicht umgesetzt:** STEP-Modelle von KiCad, siehe Known Issues.

## 19.11.2026: Cloud- und Team-Symbol gleich

**Gemeldet beim Praxistest:** Die Symbole für Cloud und Team sind gleich.

**Ursache:** Das Team-Symbol war eine Kopie der Wolke.

**Korrektur:** Ein eigenes Team-Symbol mit zwei Personen.

**Geprüft:** Ein neuer Test verlangt, dass keine zwei Symbole gleich gezeichnet sind. Er schlug vorher fehl („team looks like cloud“) und besteht jetzt. Außerdem vitest (155) und tsc.

## 19.11.2026: Fertigungsdaten gepackt und im Menü Werkzeuge

**Gewünscht beim Praxistest:**
- „Fertigungsdaten exportieren“ soll auch im Menü Werkzeuge stehen.
- Die Daten sollen als gepackte Datei herauskommen, je nach Auswahl und Betriebssystem im üblichen Format.

**Umsetzung:**
- Ein Dialog fragt nach dem Format: ZIP-Archiv (Voreinstellung, überall), tar.gz (nur macOS und Linux) oder einzelne Dateien wie bisher. Die letzte Wahl wird gemerkt.
- Das Archiv heißt `<Projekt>-gerber.zip` bzw. `.tar.gz`.
- ZIP schreibt der vorhandene Packer der Projektarchive. Für tar.gz gibt es einen kleinen eigenen ustar-Schreiber, keine neue Abhängigkeit.
- Neuer Menüeintrag **Werkzeuge > Fertigungsdaten exportieren …**. Texte in vier Sprachen, Handbuch und Spezifikation ergänzt.

**Geprüft:**
- Rust: Aufbau, Prüfsumme und Namensgrenzen des tar.gz. Das System-`tar` liest das Archiv. Alle drei Formate schreibt der Befehl, und das ZIP liest TronicCAD wieder.
- vitest: Formatangebot je System.
- `e2e/pcb.mjs` 25/25: Export über das Menü als ZIP, das Windows-`tar.exe` listet die Gerber-Dateien darin. Danach einzelne Dateien, gemerkte Wahl, Warnung bei DRC-Fehlern. `e2e/router.mjs` 12/12.

**Nicht geprüft:** Die tar.gz-Auswahl in der Oberfläche unter macOS und Linux. Die CI prüft dort nur den Start beziehungsweise Teile der Bedienung.

## 19.11.2026: Fremde Fehlermeldungen in der eingestellten Sprache

**Gewünscht beim Praxistest:** Fehlermeldungen anderer Programme oder der KI sollen automatisch in die eingestellte Sprache übersetzt werden.

**Umsetzung (nach Rückfrage: KI-Anbieter, mit Zustimmung):**
- Enthält eine Fehlermeldung Text eines anderen Programms und ist die Oberfläche nicht englisch, fragt der Fehlerdialog einmal: Immer übersetzen oder nicht übersetzen. Genannt wird dabei der Anbieter.
- Nach der Zustimmung erscheinen solche Meldungen übersetzt, mit dem Hinweis „Automatisch übersetzt“ und dem Original auf Klick.
- Die Wahl steht unter Einstellungen > Allgemein. Das Backend sendet ohne „yes“ nichts.
- Gesendet wird nur der Meldungstext, höchstens 4.000 Zeichen. Neuer Baustein `tronic_ai::translate`. Texte in vier Sprachen, Handbuch und KI-Spezifikation ergänzt.
- Die Antworten des KI-Assistenten waren schon vorher in der eingestellten Sprache.

**Geprüft:**
- Rust: Anfrage, Bereinigung der Antwort, Längengrenze; im Backend kein Senden ohne Zustimmung oder ohne Anbieter.
- vitest (158): Erkennen fremder Texte, keine Übersetzung vor der Zustimmung, sofort nach der Zustimmung, Original einblendbar, nichts bei „nein“ oder englischer Oberfläche.

**Nicht geprüft:** Eine Übersetzung mit einem echten Anbieter und ein End-to-End-Test in der gebauten App. Fehlermeldungen, die nicht im Fehlerdialog, sondern direkt in einem Bereich stehen, etwa im KI-Assistenten, werden noch nicht übersetzt.

## 19.11.2026: Haftungsbeschränkung mit Bestätigung beim ersten Start

**Gewünscht beim Praxistest:** Eine Haftungsbeschränkung im Menü Hilfe, die bei der ersten Installation bestätigt werden muss, verfasst auf Deutsch und Englisch.

**Umsetzung:**
- Text in sechs Abschnitten:
  - Freie Software ohne Gewährleistung.
  - Ergebnisse selbst prüfen.
  - Sicherheitskritische Anwendungen.
  - Haftung nur bei Vorsatz und grober Fahrlässigkeit, mit den zwingenden Ausnahmen.
  - Daten und Dienste Dritter.
  - Geltende Fassung.
- Fassungen auf Deutsch und Englisch, dazu Übersetzungen ins Französische und Chinesische, die nur dem Verständnis dienen; es gilt die deutsche Fassung.
- Quelle ist `apps/desktop/src/help/disclaimer.json`. `DISCLAIMER.md` gibt die deutsche und englische Fassung wieder.
- Beim ersten Start und nach einer neuen Fassung muss bestätigt werden: Häkchen „gelesen“, dann „Bestätigen und fortfahren“. „Ablehnen und beenden“ schließt das Programm.
- Gespeichert wird die bestätigte Fassung in den App-Daten (`disclaimer_accepted`).
- Neuer Eintrag unter Hilfe > Haftungsbeschränkung.

**Wichtig:** Der Text wurde **ohne Rechtsberatung** entworfen. Er steht als offener Punkt in [LEGAL_REVIEW.md](../docs/LEGAL_REVIEW.md) und sollte vor einer Veröffentlichung geprüft werden.

**Geprüft:**
- vitest (159): alle Abschnitte in vier Sprachen, Übereinstimmung mit `DISCLAIMER.md`, Bestätigung erst nach dem Häkchen, Abfrage beim ersten Start, Speichern, Beenden bei Ablehnung.
- `e2e/ui.mjs` 11/11 mit neuem Schritt zur Hilfeseite, `e2e/smoke.mjs` 17/17, `e2e/recovery.mjs` 13/13.
- Die End-to-End-Hilfen bestätigen den Text bei frischen Daten, auch unter Linux.

## 19.11.2026: Vorschau bei der Bauteilauswahl und beim Footprint

**Gewünscht beim Praxistest:**
- Bei der Auswahl eines Bauteils soll eine kleine Vorschau zeigen, wie es aussieht.
- In den Eigenschaften soll unter dem Footprint eine Vorschau des Footprints stehen.

**Umsetzung:**
- Unten in der Bibliothek zeigt ein Vorschaufeld das Symbol des Bauteils, auf das die Maus zeigt oder das den Tastaturfokus hat; sonst das gewählte. Das gilt auch für Teile aus Bibliotheksquellen, deren Form einmal geladen und gemerkt wird.
- Unter der Footprint-Auswahl in den Eigenschaften steht eine Zeichnung des Footprints mit Pads, Bohrungen, Bestückungsdruck und Courtyard. Das gilt für eingebaute, eigene und KiCad-Footprints. Neuer Befehl `library_footprint_preview`.
- Texte in vier Sprachen.

**Geprüft:**
- vitest (156): Einpassen und Umfang der Vorschau.
- `e2e/kicad.mjs` 11/11. Beide Vorschauen zeichnen sichtbar, mehr als 200 Bildpunkte weichen vom Hintergrund ab.
- `e2e/schematic.mjs` 24/24, `e2e/parts.mjs` 8/8.

**Nicht umgesetzt:** Eine Vorschau beim Durchblättern der Footprint-Liste. Die Auswahlliste des Systems meldet nicht, auf welchem Eintrag die Maus steht; gezeigt wird der gewählte Footprint.

## 20.11.2026: Bibliothek nach aktiven, passiven, elektromechanischen Bauteilen und Entwicklungskits

**Gewünscht:** Die eigene Bauteilbibliothek nach aktiven, passiven und elektromechanischen Bauteilen sowie Entwicklungskits unterscheiden und mit der Übersicht von Conrad (Ratgeber „Elektronik-Bauteile“) abgleichen, fehlende Bauteile ergänzen.

**Abgleich:** Conrad gliedert in aktive, passive und elektromechanische Bauelemente, Entwicklungskits, Automatisierung sowie Kabel und Leitungen. Für eine Leiterplatten-CAD gelten die ersten vier. Automatisierung (SPS, Schütze, Frequenzumrichter) und Kabel sind keine Bauteile auf der Platine und wurden nicht aufgenommen. Die Seite war nur im Browser lesbar, der automatische Abruf wurde mit 403 abgelehnt.

**Ergänzt (27 Bauteile, eigene Zeichnungen):**
- Passiv: Trimmer, Heißleiter (NTC), Varistor, Ferritperle.
- Aktiv:
  - Thyristor (BT151-Belegung), Triac (BT136), Diac.
  - Fotodiode, Brückengleichrichter, Quarz.
  - ULN2003, 74HC595, CD4060, LM324, LM386 und LM393 (Komparator), die die Seite als Beispiele nennt.
- Elektromechanik: Taster, Schalter, Umschalter, Reedkontakt, Sicherung, Summer, Lautsprecher, Gleichstrommotor.
- Neue Gruppe Entwicklungskits:
  - Arduino Nano (2 × 15, 15,24 mm).
  - Raspberry Pi Pico (2 × 20, 17,78 mm).
  - 40-polige GPIO-Leiste des Raspberry Pi.
  - Dazu die Footprints `module:arduino_nano`, `module:rpi_pico` und `header:2x20` mit 3D-Körper.
- Neue Kategorien: Thyristoren, Quarze, Komparatoren, Treiber, Schalter, Sicherungen, Summer und Lautsprecher, Motoren, Entwicklungsboards. Namen in vier Sprachen.

**Ohne Standard-Footprint:** Taster, Schalter, Reedkontakt, Summer, Brückengleichrichter und Quarz. Ihre Gehäuse sind zu verschieden. Passende Footprints gibt es in den KiCad-Bibliotheken.

**Geprüft:**
- Neue Tests für die Pinbelegungen (ULN2003, 74HC595, CD4060, LM324/386/393, Thyristor, Triac, Nano, Pico, GPIO), für die Vollständigkeit der Gruppen und für die Reihenabstände der Boards. Sie schlugen vorher fehl.
- Die bestehenden Tests für Raster, Überlappung, Pads je Pin und Pad-Abstand bestehen. `cargo test --workspace` ohne Fehler, vitest 154.

**Nicht umgesetzt:** Arduino Uno als Shield-Footprint, weil seine Leisten nicht im 2,54-mm-Raster liegen und ich die genauen Maße nicht sicher belegen kann. Außerdem SPS-, Automatisierungs- und Kabelkomponenten.

## 18.11.2026: Viele KiCad-Teile ohne Footprint

**Gemeldet beim Praxistest:** Viele Bauteile aus der KiCad-Bibliothek bekommen keinen Footprint.

**Ursache:**
- TronicCAD übernahm nur den festen Footprint eines KiCad-Symbols. Gerade die gängigen Teile in KiCad 10 nennen keinen, etwa R, C, L, LED, Logikbausteine, Steckverbinder und viele ICs. Sie geben nur Filtermuster der passenden Footprints an, zum Beispiel `R_*` oder `DIP*W7.62mm* SO14*`. Die las TronicCAD nicht.
- 35 feste Footprints verweisen auf Dateien, die es in KiCad 10 nicht mehr gibt.
- Ein vorhandener Index wurde nach einem Update nicht neu aufgebaut, nur beim Hinzufügen der Quelle oder über „Neu einlesen“. Neue Angaben wie diese Filter fehlten darin also. Das galt schon für die Indexversion 2 vom 15.11.

**Korrektur:**
- Der Index merkt sich die Filter und Pin-Nummern jedes Symbols und die Pad-Nummern jedes Footprints. Die Indexversion steigt auf 3.
- Beim Programmstart werden veraltete Indizes im Hintergrund neu aufgebaut.
- Beim Platzieren gilt der feste Footprint, wenn es ihn gibt. Sonst wählt TronicCAD unter den Footprints mit genau einem Pad je Pin-Nummer, nach der Reihenfolge der Filter, die schlichte Grundform: bei Chip-Bauteilen 0805 wie bei den eingebauten Teilen, bei Steckverbindern die stehende 2,54-mm-Stiftleiste, sonst ohne LongPads, Socket oder HandSolder.
- In den Eigenschaften steht eine Gruppe „Passend laut Bibliothek“ mit allen passenden Footprints. Footprints, deren Pads abweichen, sind markiert. Texte in vier Sprachen.

**Geprüft:**
- Der neue Index-Test (R, Opamp, verschwundener Footprint, 7400, Steckverbinder, geschirmter Steckverbinder) schlug vor der Korrektur fehl: R bekam keinen Footprint. Jetzt besteht er.
- Gegen die echte KiCad-10-Bibliothek: Vorher bekamen 18.125 von 22.704 nutzbaren Symbolen einen vorhandenen Footprint, jetzt 20.660. Device:R, C und LED bekommen die 0805-Footprints.
- `e2e/kicad.mjs` mit einem Test-Kondensator, der nur Filter nennt: Er bekommt seinen Footprint, die Eigenschaften bieten die Auswahl an, und der Footprint kommt auf die Leiterplatte.
- `cargo test -p tronic-kicad`, clippy, `tsc`, vitest (Sprachen).

**Nicht umgesetzt:** siehe Known Issues. Bereits platzierte Teile werden nicht nachträglich zugeordnet. Pad-Nummern, die nicht zu den Pin-Nummern passen, werden nicht umgeschlüsselt.

## 15.11.2026: Keine Vorschau beim Platzieren von KiCad-Teilen

**Gemeldet beim Praxistest:** Nach der Auswahl eines KiCad-Teils hängt es nicht an der Maus und wird erst nach dem ersten Klick im Schaltplan sichtbar.

**Ursache:** Die Vorschau nahm die Form eines Teils aus dem Projekt oder aus der eingebauten Bibliothek. Ein Teil aus einer Bibliotheksquelle kommt erst beim Platzieren ins Projekt, vorher kannte die Oberfläche seine Form nicht.

**Korrektur:** Neuer Befehl `library_source_symbol`, der die Form eines Quellteils nur liest. Der Schaltplan holt sie bei der Auswahl einmal und zeigt die Vorschau.

**Geprüft:** `e2e/kicad.mjs` vergleicht die Zeichenfläche an zwei Mauspositionen. Ohne Korrektur änderte sich nichts („0 values changed“), mit Korrektur besteht der Test (10/10). `e2e/schematic.mjs` (24/24), `tsc`, clippy.

## 15.11.2026: KiCad-Teile im Schaltplan nicht auffindbar

**Gemeldet beim Praxistest:** Die KiCad-Bibliothek wird eingelesen, aber bei der Auswahl im Schaltplan stehen nur die eingebauten Teile.

**Ursache:** Teile aus Bibliotheksquellen erscheinen nur als Suchtreffer, ab zwei Zeichen. Bei über 22.000 Teilen ist eine vollständige Liste nicht sinnvoll. Die Bibliothek zeigte aber nirgends, dass es diese Teile gibt und wie man sie erreicht.

**Korrektur:** Ohne Suche nennt ein Hinweis oben in der Bibliothek die Anzahl der Teile und ihre Quellen und erklärt, dass sie beim Suchen erscheinen. Findet eine Suche in den Quellen nichts, sagt die Bibliothek das ausdrücklich. Texte in vier Sprachen.

**Geprüft:** `e2e/kicad.mjs` schlug mit den neuen Erwartungen vor der Änderung fehl und besteht jetzt (10/10). Außerdem `tsc` und vitest (154).

**Nicht umgesetzt:** Durchblättern nach Bibliotheken, siehe Known Issues.

## 15.11.2026: Footprints ohne Pads galten als unlesbar

**Gemeldet beim Praxistest:** Nach dem Einlesen der KiCad-10-Bibliothek meldeten die Einstellungen „238 Dateien nicht lesbar“.

**Ursache:** Alle 238 Dateien waren lesbar. Es sind Footprints ohne Pads, die KiCad als reine Zeichnungen mitliefert: 209 Logos und Zeichen aus `Symbol.pretty`, 19 Maßstäbe, 7 Kühlkörper-Umrisse, 2 Nutzentrenner und ein Batteriekörper. TronicCAD kann solche Footprints noch nicht verwenden. Der Index trug das aber als Lesefehler ein, statt sie wie Symbole ohne Pins als „nicht nutzbar“ zu zählen.

**Korrektur:** Der Index führt sie als Footprint mit Grund („no pads“). Suche und Zuordnung übergehen sie. Die Einstellungen zeigen „X von Y Footprints nutzbar“ und erklären, welche Teile nicht nutzbar sind. Als unlesbar zählen nur noch Dateien, die sich wirklich nicht lesen lassen. Die Indexversion steigt auf 2, damit vorhandene Indizes neu entstehen.

**Geprüft:**
- Der Index-Test mit einem Logo ohne Pads schlug vor der Korrektur fehl und besteht jetzt.
- `e2e/kicad.mjs` (10/10) mit einem Logo in der Testbibliothek.
- Gegen die echte KiCad-10-Bibliothek: 0 unlesbare Dateien, 15.234 von 15.472 Footprints nutzbar.

**Nicht umgesetzt:** Footprints ohne Pads auf der Leiterplatte, siehe Known Issues.

## 15.11.2026: Gleichzeitige Synchronisierung in einer Anwendung

Anlass war ein CI-Lauf, in dem Gerät A „zusammengeführt: von hier, von dort“ meldete, obwohl es seit dem letzten Abgleich nichts geändert hatte.

**Ursache, ein Fehler der Anwendung:** Jedes Speichern startet sofort einen automatischen Lauf. Wer speichert und gleich „Jetzt synchronisieren“ wählt, startet einen zweiten. Beide lasen die Verknüpfungen des Projekts am Anfang und schrieben sie am Ende ganz zurück, der automatische auch dann, wenn er nichts abglich. Endete er nach dem manuellen, setzte er dessen Ergebnis zurück. Das Projekt vergaß seinen letzten Abgleich und hielt beim nächsten Mal die eigene Datei für geändert. Folge war ein Konflikt oder ein unnötiges Zusammenführen. Daten gingen dabei nicht verloren, weil im Speicher nie etwas überschrieben wird. Dieselbe Lücke hatten Versionen lesen, Konflikt lösen, Verbinden und Trennen.

**Korrektur:** Alle sechs Stellen laufen über `with_links` in `src-tauri/src/cloud.rs`, und immer nur einer zugleich. Der Test `link_changes_at_the_same_time_are_not_lost` lässt zwei Läufe überlappen. Vor der Korrektur ging die Änderung des einen verloren, danach bleiben beide.

**Geprüft:** Rust-Tests der Anwendung (15), `e2e/cloud.mjs` (16/16) lokal. Der Team-Test braucht eine Datenbank und lief nur in der CI.

**Nicht geprüft:** Zwei Geräte, die im selben Augenblick auf denselben Speicher schreiben. Die Spezifikation sieht dafür zwei Stände ohne Nachfolger vor, die als Konflikt gemeldet werden. Das deckt der Zufallstest in `tronic-storage` ab, nicht die laufende Anwendung.

## 15.11.2026: Tests unter macOS und Linux, Update einer Installation

**Ergebnis:**
- **Linux:** Die CI baut das Debian-Paket und bedient die Anwendung mit `e2e/linux.mjs` über WebDriver (`tauri-driver` mit `WebKitWebDriver`) in einem virtuellen Bildschirm: Start, vier Sprachen ohne Überlauf, Projekt über den Dialog anlegen, Schaltplan, Leiterplatte und 3D-Ansicht öffnen, Archivieren und Wiederherstellen. Danach wird das Paket installiert, gestartet und entfernt.
- **macOS:** Die CI baut das App-Bundle. `e2e/macos.mjs` prüft, dass das Programm 20 Sekunden ohne Absturz läuft und seinen Datenordner anlegt, und hält ein Bildschirmfoto fest. Bedienen lässt es sich nicht, weil WKWebView keine Fernsteuerung bietet.
- **Update einer Installation (Windows):** `e2e/upgrade.mjs` installiert einen älteren Installer, startet das Programm und führt einen neueren Installer still darüber aus, während das alte Programm läuft. Geprüft wird: gleiche Stelle, neue Programmdatei, neue Version in der Liste der Programme und vom Programm selbst gemeldet, nur ein Eintrag, Benutzerdaten bleiben, sauberes Deinstallieren. In der CI entsteht der neuere Installer, indem die Version um eins erhöht wird.
- **Eine Version überall:** `scripts/set_version.mjs` setzt sie in allen Dateien, `scripts/check_versions.mjs` prüft das in `quality.mjs` und der CI.

**Während der Entwicklung gefundene Fehler:**

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Das Programm meldete die Version des Rust-Workspace, Installer und Windows die aus `tauri.conf.json`. Bei Abweichung zeigte Windows eine andere Version als installiert | Update-Test | Eine Version in allen Dateien, Prüfung in der CI |
| Unter Ubuntu 26.04 heißt das WebDriver-Paket `webkitgtk-webdriver` | CI | Beide Namen versucht |
| Der Linux-Test beantwortete Dateidialoge über `invoke`, das Tauri sperrt | CI | Wie unter Windows die Anfrage darunter beantworten |

**Nicht umgesetzt:** Bedientest unter macOS, verteilbares macOS-Paket, Signaturen, die übrigen Windows-Bedientests unter Linux.

## 15.11.2026: Projektarchiv

Anforderung G1 „Projektarchivierung“ ist umgesetzt. Spezifikation: `docs/specs/project-archive.md`.

**Ergebnis:**
- **Datei → Projekt archivieren …** schreibt eine ZIP-Datei. Darin liegen das Projekt, wie es im Editor steht, alle lokalen Datenblätter und 3D-Modelldateien, auf die es verweist, und ein Verzeichnis mit SHA-256-Prüfsummen. Fehlende Dateien nennt der Bericht danach.
- **Datei → Archiv wiederherstellen …** prüft jede Datei und entpackt in einen eigenen Ordner im Projektordner. Die Verweise zeigen danach auf die entpackten Dateien, dann wird das Projekt geöffnet.

**Entscheidungen:**
- **ZIP statt eigenem Format,** damit sich ein Archiv auch ohne TronicCAD öffnen lässt. Lesen und Schreiben sind selbst geschrieben (`tronic-project/src/zip.rs`), auf Grundlage von `flate2` und `crc32fast`. Beide waren schon über andere Abhängigkeiten im Produkt (MIT oder Apache-2.0), es kommt also keine neue fremde Komponente hinzu. Ohne ZIP64 ist ein Archiv auf 2 GiB begrenzt.
- **Misstrauen beim Wiederherstellen:**
  - Nur einfache relative Pfade an festen Stellen; `..`, Laufwerke, absolute Pfade und Gerätenamen wie `CON` werden abgelehnt.
  - Nur die Einträge, die das Verzeichnis nennt, mit genau der angegebenen Größe und Prüfsumme. Entpackt wird nie mehr als die angegebene Größe.
  - Erst in einen temporären Ordner, dann umbenennen: Ein Fehler hinterlässt nichts, ein vorhandener Ordner wird nie überschrieben.
- **Archivieren speichert nicht.** Das Archiv enthält auch ungespeicherte Änderungen, die Projektdatei bleibt unverändert.

**Geprüft:**
- **Unit-Tests (7):**
  - Hin und zurück mit Datenblatt und 3D-Verweis.
  - Fehlende Dateien und Webadressen.
  - Ablehnung von sechs Arten unsicherer Pfade, fremder Einträge, geänderter oder fehlender Dateien und von Einträgen, die mehr liefern als angegeben.
  - Python liest das Archiv mit seiner eigenen ZIP-Bibliothek fehlerfrei.
- **E2E-Test `e2e/archive.mjs` (4/4):** Archivieren und Wiederherstellen über das Menü, Bericht in vier Sprachen ohne Überlauf, Ablehnung eines zweiten Wiederherstellens an dieselbe Stelle und eines beschädigten Archivs.

**Nicht umgesetzt:** Archive über 2 GiB (ZIP64), Verschlüsselung, regelmäßiges automatisches Archivieren.

## 15.11.2026: Erster CI-Lauf nach der Abrechnung, Fehler beim Modulwechsel

Der erste volle CI-Lauf auf `main` nach dem Abrechnungsproblem bestand Rust unter Linux, Windows und macOS, Oberfläche sowie Sicherheit und Lizenzen. Der End-to-End-Test des Autorouters scheiterte unter Windows.

**Ursache, ein Fehler der Anwendung:** Beim Verlassen eines Editors mit ungespeicherten Änderungen speichert TronicCAD zuerst und wechselt danach. Während des Speicherns galt der Editor noch als aktuelles Modul. Ein Klick zurück auf den Editor wurde deshalb als „schon da“ übergangen, und nach dem Speichern wechselte die Anwendung trotzdem zum zuerst gewählten Modul. Ein weiterer Klick auf ein drittes Modul hätte ein zweites Speichern gestartet. Auf dem langsamen CI-Rechner dauerte das Speichern lange genug, dass der Test das traf; lokal war es zu schnell.

**Korrektur:** Während das Speichern läuft, ändert ein weiterer Klick nur das Ziel. Es gilt der letzte Klick, und es wird nur einmal gespeichert. Die Logik liegt jetzt in `src/moduleSwitch.ts`. Zwei Tests in `moduleSwitch.test.ts` schlugen vor der Korrektur fehl und bestehen jetzt.

**CI:** Die End-to-End-Tests `easyeda.mjs` und `datasheet.mjs` liefen bisher nur lokal. Sie laufen jetzt auch im Windows-Job.

**Folge für die Tests:** Mehrere End-to-End-Tests verließen einen Editor und klickten sofort wieder auf ihn, damit er neu lädt. Mit der Korrektur bleibt die Anwendung dann richtigerweise im Editor, ohne neu zu laden. Im CI fiel das beim 3D-Test auf („a bottom track must show from below“). Diese Tests warten jetzt über `openProjectPage` in `e2e/lib.mjs`, bis die Projektseite wirklich angezeigt wird.

**Geprüft (lokal):** 154 Oberflächentests sowie die End-to-End-Tests Autorouter (12/12), EasyEDA (6/6), Datenblatt (7/7) und Leiterplatte (24/24), 3D und Simulation (30/30). Ob der Autorouter-Test in der CI jetzt besteht, zeigt erst der nächste CI-Lauf.

## 15.11.2026: EasyEDA-Schaltpläne importieren und mit der Leiterplatte verbinden

Mit einem Schaltplan-Export aus EasyEDA Standard als zweitem Beispiel kommt zum Leiterplatten-Import der Schaltplan. Spezifikation: `docs/specs/easyeda-import.md`.

**Ergebnis:** Das Menü heißt jetzt **Datei → EasyEDA-Projekt importieren …**. Im Dateidialog wählt man den Schaltplan, die Leiterplatte oder beide zusammen.
- **Aus dem Schaltplan** kommen alle Blätter, die Bauteile mit den Symbolen aus der Datei, Leitungen, Verbindungspunkte, Nicht-verbunden-Markierungen und Netzlabels. Netzsymbole wie GND und VCC werden Versorgungsanschlüsse.
- **Mit beiden Dateien** bekommen die Bauteile die Footprints der Leiterplatte und die Leiterplatte die Netznamen des Schaltplans, wie beim KiCad-Import.

Was anders dargestellt oder weggelassen wird, zählt der Bericht nach dem Import in vier Sprachen auf. Keine neue fremde Abhängigkeit.

**Entscheidungen:**
- **Pins genau an ihrer Stelle:** Wie die Footprints werden die Symbole in die eigene Lage des Bauteils zurückgerechnet. Pins haben dabei keine Toleranz, weil ein Pin seine Leitung sonst verfehlt.
- **Anschlusspunkt eines Pins:** Er steht in der zweiten Feldgruppe des Pins. Die erste enthält auch eine Position, die EasyEDA nicht nachführt. Bemerkt wurde das am echten Export: Bei R1 lagen beide Pins zuerst auf einem Punkt.
- **Gespiegelte Bauteile:** EasyEDA speichert keine Spiegelung, sondern ein gespiegeltes Bauteil gespiegelt. Ist ein Symbol eine gedrehte oder gespiegelte Kopie eines schon übernommenen, teilen beide das Symbol, und das Bauteil bekommt Drehung und Spiegelung. Im echten Export sank die Zahl der Symbole dadurch von 25 auf 18. Übrig bleibt eine echte Variante: Zwei verschiedene Kondensatorsymbole heißen beide „Capacitor“.
- **Netzlabels und Netzsymbole verbinden über alle Blätter,** wie in EasyEDA. Sie werden deshalb globale Labels und Versorgungsanschlüsse.
- **Gemeinsamer Abgleich:** Die Funktionen, die Footprints und Netznamen zwischen Schaltplan und Leiterplatte abgleichen, lagen im KiCad-Modul. Sie liegen jetzt in `tronic-pcb` (`adopt.rs`) und werden von beiden Importen genutzt.

**Während der Entwicklung gefundener Fehler im Abgleich, auch für KiCad:** Ein offener Pin, dessen Pad auf der Leiterplatte kein Netz hat, wurde als „anderes Netz“ gezählt. KiCad gibt solchen Pads ein eigenes Netz, EasyEDA lässt es leer. Beim echten Export meldete der Bericht deshalb zwei falsche Abweichungen (SW1.3, P3.3). Ein Test schlägt ohne die Korrektur fehl und besteht mit ihr.

**Geprüft:**
- **Unit-Tests mit eigenen Beispieldateien:** ein Schaltplan mit zwei Blättern, passend zur Beispiel-Leiterplatte.
  - Der gleiche Widerstand bei 0°, 90° und gespiegelt ergibt ein Symbol.
  - Jeder Pin liegt genau an seiner Stelle.
  - Labels und GND-Symbole verbinden über beide Blätter.
  - Verbunden mit der Leiterplatte weicht nur das Befestigungsloch ab, das allein auf der Leiterplatte ist.
  - Eine Footprint-Datei und zwei Leiterplatten werden abgelehnt.
- **Echter Export** (DC 5V/3V3 Two-Channel, 1 Blatt, 32 Bauteile, 24 Netzsymbole, 162 Pins):
  - Alle 162 Pins liegen genau an ihrer EasyEDA-Stelle.
  - Verbunden mit der Leiterplatte stimmen alle Netze überein. Abweichungen bleiben nur bei den vier Befestigungslöchern H1 bis H4, die es nur auf der Leiterplatte gibt.
- **E2E-Test `e2e/easyeda.mjs`:**
  - Leiterplatte allein, Schaltplan mit Leiterplatte, beides über das Menü, Bericht in vier Sprachen ohne Überlauf.
  - Ablehnung einer Footprint-Datei und zweier Leiterplatten.
  - Liegen echte Exporte vor, werden Schaltplan und Leiterplatte zusammen importiert.

**Nicht erledigt:**
- Dateien aus EasyEDA Pro.
- Symbole und Footprints in die eigene Bibliothek übernehmen.
- Bauteile mit mehreren Einheiten (`U1.1`, `U1.2`) bleiben getrennte Bauteile; im Beispiel kommen keine vor.
- Erprobt ist der Schaltplan-Import an einem einzigen echten Export mit einem Blatt.

## 15.11.2026: EasyEDA-Leiterplatten importieren

Mit einem Leiterplatten-Export aus EasyEDA Standard als Beispiel ist der Leiterplatten-Import aus der verschobenen EasyEDA-Etappe vorgezogen. Spezifikation: `docs/specs/easyeda-import.md`.

**Ergebnis:** **Datei → EasyEDA-Leiterplatte importieren …** macht aus dem JSON-Export ein neues Projekt. Übernommen werden:
- die Bauteile mit den Footprints aus der Datei, an ihrer Stelle und auf ihrer Seite;
- Leiterbahnen, Durchkontaktierungen, Kupferflächen und Befestigungslöcher;
- der Umriss mit Bögen;
- die Netze an den Pads und die Entwurfsregeln.

Was TronicCAD anders darstellt oder weglässt, zählt der Bericht nach dem Import in vier Sprachen auf. Neues Modul: `crates/tronic-easyeda`, ohne neue fremde Abhängigkeit.

**Entscheidungen:**
- **Keine fremde Datei im Repository:** Der Export des Benutzers ist eine Kopie eines fremden Projekts (Eintrag „cloneFrom“, Footprints aus der JLC-Bibliothek), seine Rechte sind ungeklärt. Er bleibt im Ordner `EasyEDA/`, den Git nicht erfasst. Ein Test liest ihn von dort; für das Repository gibt es eine selbst geschriebene Beispieldatei.
- **Footprints zurückrechnen:** EasyEDA speichert die Pads eines Bauteils an ihrer Stelle auf der Platine. Der Import rechnet sie mit TronicCADs eigener Platzierung zurück, so dass jedes Pad nach dem Platzieren genau an seiner EasyEDA-Stelle liegt.
- **Drehrichtung:** EasyEDA dreht gegen den Uhrzeigersinn, TronicCAD mit ihm. Bemerkt wurde das am echten Export: Gleiche 0603-Bauteile bei 0° und 90° ergaben zuerst um eine halbe Drehung verschiedene Footprints.
- **Gleiche Footprints:** Die Datei rundet Positionen auf 0,254 µm. Kopien, die höchstens 2 µm abweichen, gelten als derselbe Footprint. Die verbleibenden Varianten sind echte Unterschiede: Im Export hat P2 kleinere Pads und C9 zwei zusätzliche Drucklinien.
- **Kupfer ohne Netz:** Es bekommt das Netz, das es berührt. Berührt es keines oder mehrere, wird es weggelassen und gezählt.
- **Kein Schaltplan:** Das Projekt hat keinen Schaltplan. Der Leiterplatteneditor zeigt deshalb statt „Bitte aktualisieren“ den Hinweis, dass „Aus Schaltplan aktualisieren“ alle Bauteile entfernen würde.

**Während der Entwicklung gefundener Fehler, auch für KiCad-Leiterplatten:** Die Kupferanalyse verband eine Kupferfläche nur mit dem, dessen Mitte in ihr lag. Eine Leiterbahn, die in einer Fläche endet, deren Mitte aber außerhalb liegt, galt als offen, obwohl das Kupfer sich berührt. Beim EasyEDA-Export zeigte sich das als offene GND-Verbindung. Jetzt verbindet eine Fläche alles ihres Netzes, was sie berührt. Ein Test schlägt ohne die Korrektur fehl und besteht mit ihr.

**Geprüft:**
- **Unit-Tests mit der eigenen Beispieldatei:**
  - Der gleiche Widerstand bei 0°, 90° und auf der Unterseite ergibt einen Footprint.
  - Jedes Pad liegt an seiner Stelle.
  - Kupfer, Umriss, Regeln, Notizen und Ablehnung anderer Dokumente werden geprüft.
- **Echter Export** (DC 5V/3V3 Two-Channel, 36 Bauteile, 168 Pads, 458 Leiterbahnstücke, 300 Durchkontaktierungen):
  - Alle 168 Pads liegen höchstens 3 µm von ihrer EasyEDA-Stelle entfernt und tragen ihr Netz.
  - Offen bleiben nur Verbindungen, die auch im Entwurf offen sind: die Kühlfahnen zweier SOT-223, die das Bauteil innen mit Pin 2 verbindet, und ein Feld von Durchkontaktierungen, dessen „Netz“ eine Notiz ist.
- **E2E-Test `e2e/easyeda.mjs`:**
  - Import über das Menü, mit Bericht in vier Sprachen ohne Überlauf.
  - Leiterplatte mit Hinweis, Ablehnung eines Schaltplan-Exports.
  - Liegt ein echter Export vor, wird auch er importiert.

**Nicht erledigt:**
- Schaltpläne aus EasyEDA, weil ein Schaltplan-Export als Beispiel fehlt.
- Dateien aus EasyEDA Pro.
- Footprints in die eigene Bibliothek übernehmen.
- Langlöcher werden als runde Bohrung übernommen.
- Kupferstücke (Solid Regions) füllt TronicCAD mit Abstand zu fremden Netzen statt vollständig.

## 15.11.2026: Etappe D, gefundene Schwächen behoben

Die drei Schwächen aus der Erprobung (Abschnitt darunter) sind behoben.

1. **Seiten-Vorwahl:**
   - Seiten werden nach Pins und Gehäuse eingeordnet; das Wort „package“ allein reicht nicht mehr.
   - Inhaltsverzeichnis, Revisionsgeschichte, Bestell-, Gurt-, Material- und Schablonenseiten zählen nicht.
   - Das Gehäuse jeder Zeichnung wird erkannt. Zeigt ein Datenblatt mehrere Gehäuse, bleiben die Zeichnungen abgewählt, und der Dialog nennt sie.
   - Beim LM358 sind jetzt die Seiten 1 und 3 vorgewählt (5 279 Zeichen, vorher 37 Seiten mit 69 499 Zeichen), und der Dialog nennt TSSOP, VSSOP, CDIP, SOT-23 und SOIC.
2. **Kürzungswarnung:**
   - Der Datenblatt-Ablauf warnt wie der KI-Assistent, wenn der Server die Anfrage vermutlich gekürzt hat, und nennt den Kontext des Modells.
   - Dabei zeigte sich ein Fehlalarm in der gemeinsamen Erkennung: Jede Anfrage über dem halben Kontext galt als gekürzt. Gemessen mit Ollama 0.40.16 bei 4096 Token kommt eine gekürzte Anfrage als etwa 2 050 Token an. Vollständig gelesene Anfragen hatten 2 980 und 3 781 Token.
   - Die Erkennung meldet jetzt nur eine Zahl nahe dem halben oder dem vollen Kontext, oder viel zu wenige Token für den Text. Die Messwerte stehen als Testfälle in `a_cut_request_is_noticed`.
3. **Prüfung des Vorschlags:** Ein Vorschlag ohne Pins und Bohrungen bei einem SMD-Gehäuse (SOIC, QFN, SOT …) stehen jetzt unter „Nicht übernommen“.

**Erneut mit dem echten Modell geprüft** (`qwen2.5:7b`, Ollama-Vorgabe 4096):
- Die alte Vorwahl in der neuen Fassung, also 4 Seiten vor dem Ausschluss von Inhaltsverzeichnis und Revisionsgeschichte: 2 Läufe ohne Vorschlag. Beide meldeten jetzt sichtbar „womöglich abgeschnitten … 4096 Tokens“.
- Mit den Seiten 1, 3, 63 und 64 (2 Läufe): Ein Lauf wurde wegen der Bohrungen bei SOIC-8 markiert. Die Pinbelegung war in beiden Läufen falsch.
- Die neue Vorwahl, Seiten 1 und 3: ein Vorschlag aus 2 980 Token, die Pins 1/2 und 5/6 vertauscht.
- **Am Modell ändert das nichts:** Ein 7b-Modell liest die Pinbelegung weiter unzuverlässig. Die Änderungen machen Fehler sichtbarer und geben dem Modell die richtigen Seiten; richtig lesen muss es selbst.

**Tests:** Unit-Tests für Seiteneinordnung, Gehäuseerkennung, die neuen Prüfungen und die Kürzungserkennung mit den Messwerten. Der E2E-Test `e2e/datasheet.mjs` hat zwei neue Prüfungen: Die Seitenmarkierung „Pins“ ist sichtbar, und die Kürzungswarnung erscheint mit dem gemeldeten Kontext. Er läuft lokal mit 7 von 7 Schritten.

## 15.11.2026: Etappe D mit einem echten lokalen Modell erprobt

**Aufbau:**
- Ollama 0.40.16 mit `qwen2.5:7b` (Q4_K_M) auf einer RTX 4060.
- Echtes Datenblatt: TI LM358, SLOS068AB, 68 Seiten.
- Gefahren wurde die echte Anwendung (Debug-Build) über ihre Backend-Befehle; ein Lauf ging ganz durch die Oberfläche.
- Verglichen wurde mit dem SOIC-8-Gehäuse (D0008A).
- Sollwerte:
  - Pins: 1 OUT1, 2 IN1−, 3 IN1+, 4 V−, 5 IN2+, 6 IN2−, 7 OUT2, 8 V+.
  - Lötflächen: Raster 1,27, Reihenabstand 5,4, Pad 1,55 × 0,6, ohne Bohrung.
  - Körper: 3,9 × 4,9 × 1,75 mm.

**Ergebnisse:**

| Lauf | Seiten | Kontext | Ergebnis |
|---|---|---|---|
| 1.5b | Vorwahl: 37 Seiten, 69 499 Zeichen | 4096 (Vorgabe) | Kein Vorschlag, nur eine Zusammenfassung der Gehäuseseiten |
| A, 7b | Vorwahl wie oben | 4096 | Kein Vorschlag, Zusammenfassung der letzten Seiten |
| B, 7b | 1, 3, 63, 64 (6 995 Zeichen) | 4096 | Vorschlag; Pins 1/2 und 5/6 vertauscht; Footprint mit Bohrung, Reihenabstand 6,02 |
| C, 7b | Vorwahl wie oben | 32 768 | Kein Vorschlag: eigenes Format erfunden, Pinbelegung frei erfunden |
| D1–D3, 7b | 1, 3, 63, 64 | 32 768 | Pins in 1 von 3 Läufen richtig; Footprint in keinem Lauf richtig (Reihenabstand 6,19 / 5,8 / 3,81; zweimal mit Bohrung); Körper zweimal vom SO-Gehäuse (6,2 × 7,8) |
| UI, 7b | 1, 3, 63, 64 | 32 768 | Designer gefüllt, Pins 1/2 vertauscht; die Vorschau zeigte „Die Pads 1 und 2 überlappen sich“ |

**Was das zeigt:**
- **Der Ablauf selbst funktioniert mit einem echten Modell:** Ein Vorschlag kam nach 8 bis 16 Sekunden, mit großem Kontext und 37 Seiten nach 66 Sekunden. Nichts wurde ohne Bestätigung gespeichert. Antworten im falschen Format hat das Programm richtig abgelehnt.
- **Das PDF-Lesen ist nicht der Engpass:** Pintabelle und Lötflächenmaße kamen lesbar im Text an. Die Fehler macht das Modell.
- **Ein 7b-Modell ist für diese Aufgabe nicht verlässlich:** In allen Läufen waren entweder die Pinbelegung oder die Maße falsch. Das Modell meldete dabei fast nie die falschen Werte als unsicher. Die Bestätigungspflicht ist deshalb nötig. Größere Modelle sind nicht erprobt.
- **Schwäche 1, stille Kürzung:** Ollama arbeitet hier mit einem Kontext von 4096 Token und schneidet die Anfrage ohne Meldung ab. Dabei geht der Auftrag verloren, und das Modell fasst nur noch zusammen. Der Nutzer sieht dann nur „kein Vorschlag“, ohne Grund.
- **Schwäche 2, Seiten-Vorwahl:** Vorgewählt waren 37 von 68 Seiten, weil fast jede Gehäuse- und Verpackungsseite „package“ erwähnt. Mit dieser Vorwahl kam in keinem Lauf ein brauchbarer Vorschlag.
- **Schwäche 3, Prüfung des Vorschlags:**
  - Ein Vorschlag ganz ohne Pins wird nicht als Problem gemeldet.
  - Eine Bohrung bei einem SMD-Gehäuse wie SOIC wird nicht angemerkt.
  - Überlappende Pads meldet die bestehende Designer-Prüfung.

## 14.11.2026: Etappe D (Bauteil aus dem Datenblatt per KI)

## 14.11.2026: Etappe D (Bauteil aus dem Datenblatt per KI)

Im Bauteil-Designer gibt es **Aus Datenblatt vorschlagen (KI) …** (Punkt 15). Der Ablauf:

1. Sie wählen ein PDF. Der Text wird auf diesem Rechner gelesen (`pdf-extract`, MIT).
2. Sie wählen die Seiten, die an das Modell gehen. Vorgewählt sind die erste Seite und Seiten zu Pins und Gehäuse.
3. Sie sehen genau, was gesendet würde. Ein externer Anbieter bekommt es nur mit der Zustimmung für diese eine Anfrage. Eine Dauerfreigabe für das Projekt gilt hier nicht, das prüft das Backend.
4. Die Antwort füllt das Formular als **ungeprüften Vorschlag**: Name, Präfix, Pinliste, Footprint als Vorlage oder Pads, Gehäusemaße. Dazu kommen die Unsicherheiten des Modells, die nicht übernommenen Angaben und die ganze Antwort.
5. Gespeichert wird erst nach der Bestätigung, alle Werte mit dem Datenblatt verglichen zu haben. Das Bauteil vermerkt in seiner Herkunft, dass es aus einem KI-Vorschlag stammt und geprüft wurde.

Es gelten die Entscheidungen von Etappe C: Zustimmung im Einzelfall, Ergebnis nur als Vorschlag.

**Geprüft:**
- **Unit-Tests:** Ein selbst erzeugtes Test-PDF (erfundenes Bauteil, kein fremdes Datenblatt) wird Seite für Seite gelesen. Die Anfrage enthält nur die gewählten Seiten. Antworten mit Vorlage, mit Pads und mit Fehlern werden Feld für Feld ausgewertet.
- **E2E-Test** `e2e/datasheet.mjs` gegen einen aufzeichnenden Server auf diesem Rechner:
  - Nur die gewählte Seite geht hinaus, ohne Dateiname.
  - Der Vorschlag füllt den Designer.
  - Ohne Bestätigung wird nichts gespeichert.
  - Ein externer Anbieter bekommt ohne Einzel-Zustimmung keine Verbindung, auch nicht über die Backend-Befehle direkt.

**Nicht geprüft:** ein echtes Modell und ein echtes Datenblatt. Wie gut ein Modell Pinbelegung und Lötflächen aus einem Datenblatt liest, ist unbekannt. (Nachgeholt am 15.11.2026, siehe oben.)

**Grenzen:**
- Eingescannte PDF ohne Text werden abgelehnt, eine Texterkennung gibt es nicht.
- Tabellen verlieren beim Lesen ihre Spalten, Zeichnungen fehlen ganz.
- Höchstens 120 000 Zeichen je Anfrage.

## 14.11.2026: Etappe C, Lücken im Schaltplan-Import geschlossen

Der Vergleich der Leiterplatten in Teil 3b hatte gezeigt, dass der Schaltplan-Import in sechs Beispielprojekten einige Netze anders verbindet als KiCad. Jetzt wurden alle 16 Beispielprojekte von KiCad 10 mit KiCads eigener Netzliste verglichen (`kicad-cli sch export netlist`, verglichen werden die verbundenen Pins):

| Beispielprojekt von KiCad | Netze gleich vorher | Netze gleich jetzt | Leiterplatte nach Übernahme der Schaltplan-Netze |
|---|---|---|---|
| ecc83-pp, ecc83-pp_v2, pic_programmer, complex_hierarchy, interf_u, StickHub, tinytapeout-demo, multichannel_mixer | alle | alle | alle |
| video | 305 von 371 | 371 von 371 | 371 von 371 |
| CM5_MINIMA_3 | 45 von 95 | 95 von 95 | 95 von 95 |
| One-Air-Max | 119 von 120 | 120 von 120 | 119 von 120 |
| sonde xilinx | 16 von 26 | 26 von 26 | 26 von 26 |
| kit-dev-coldfire-xilinx_5213 | 201 von 209 | 209 von 209 | 207 von 207 |
| jetson-agx-thor-baseboard | 617 von 893 | 893 von 893 | 881 von 881 |
| vme-wren | 522 von 1 307 | 1 307 von 1 307 | 1 307 von 1 307 |
| RoyalBlue54L-Feather | 39 von 68 | 68 von 68 | 68 von 68 |

Zusammen stimmen jetzt 3 533 Netze. Die letzte Spalte vergleicht wie in Teil 3b mit KiCads IPC-D-356-Export der Leiterplatte. Bei One-Air-Max legt KiCads eigene Beispielplatine Pad 6 von I2C3 nicht an, der Schaltplan aber an GND. Der Import folgt dem Schaltplan.

**Gefunden und behoben**, nach Wirkung:

1. **Kurzschluss zwischen Versorgungen:** Ein Versorgungssymbol aus der Bibliothek „+1V8“, im Plan auf „+12V“ gestellt, bekam zusätzlich ein Label mit dem Namen seines unsichtbaren Pins und verband so +1V8 mit +12V. Versorgungssymbole benennen ihr Netz jetzt allein über ihren Wert.
2. **Kurzschluss durch schräge Leitungen:** Schräge Leitungen bekamen eine Ecke, die auf dem Ende einer anderen Leitung liegen konnte (zwei gekreuzte Brücken). Jetzt wird erst geführt, wenn alles andere auf dem Blatt steht, als L oder Z, das nichts Fremdes berührt.
3. **Abgewandelte Symbolkopien** (`lib_name`) wurden nicht gefunden, die Bauteile fehlten (in vme-wren 248). Bauteile mit mehreren Einheiten aus verschiedenen Kopien bekamen die Pinlage der ersten Kopie.
4. **Gleiche Pinnummer mehrmals** in einem Symbol: Das Symbol wurde verworfen. Jetzt bleibt der erste Pin, die übrigen Stellen hängen über Labels am selben Netz.
5. **Gruppenbusse** (`ETH{ETH}`, `{SDA SCL}`, Aliasse mit Bereichen wie `DQ[31..0]`, Namen mit Textauszeichnung wie `I2C_{SYS}{I2C}`) verbanden ihre Signale nicht über Unterpläne hinweg.
6. **Vektorbusse, die den Namen wechseln** (`USERIO_A.IO[8..15]` am Port `F_PP_OUT[0..7]`): KiCad ordnet nach der Stelle im Bereich zu. TronicCAD verband stattdessen gleichnamige Ports eines Blatts miteinander.
7. **Lokales Label mit dem Namen eines Versorgungsnetzes** auf demselben Blatt war nicht mit diesem verbunden.
8. **Bauteile „nicht auf der Platine“** bekamen einen Footprint und wären bei „Aus Schaltplan aktualisieren“ auf die Platine gekommen. Jetzt bleiben sie ohne Footprint.

TronicCAD kennt keine Gruppenbusse und keine Zuordnung nach Stelle. Wo der Import dafür Verbindungen braucht, setzt er Labelpaare rechts neben den Plan; der Bericht zählt sie. Das Dateiformat von TronicCAD bleibt unverändert.

**Geprüft:** Ein neues Testprojekt im KiCad-Format (`crates/tronic-kicad/tests/fixtures/buses`) enthält jeden dieser Fälle. Seine erwarteten Verbindungen stammen aus KiCads eigener Netzliste dieser Dateien, der Test läuft ohne KiCad. Wo KiCad installiert ist, vergleichen Tests alle 16 Schaltpläne und alle 16 Leiterplatten. Die zwei größten Projekte laufen dabei als eigener Schritt der Qualitätsprüfung im optimierten Build, im Debug-Build bräuchten sie rund zehn Minuten.

**Grenzen:** Kommt eine Pinnummer in einem Symbol mehrfach vor, führt KiCad die Stellen in getrennten Netzen, obwohl sie ein Pad sind. TronicCAD verbindet sie, wie es das Kupfer tun wird. Pins von Bauteilen „nicht auf der Platine“ stehen in der Netzliste von TronicCAD, in der von KiCad nicht.

## 14.11.2026: Etappe C, Teil 3b (KiCad-Leiterplatten importieren)

Liegt neben dem importierten Schaltplan eine `.kicad_pcb`, kommt sie mit ins Projekt. Statt `.kicad_sch` lässt sich auch die `.kicad_pro` wählen. Die Footprints stammen aus der Leiterplatten-Datei selbst, eine KiCad-Bibliothek ist dafür nicht nötig. Übernommen werden Bauteile mit Lage, Drehung und Seite, Leiterbahnen, Durchkontaktierungen, Kupferflächen, der Umriss, die Plattendicke und die Entwurfsregeln aus der `.kicad_pro`. Die Netze erhalten die Namen des Schaltplans, zugeordnet über die Pads.

**Geprüft gegen KiCads eigenen IPC-D-356-Export** (`kicad-cli pcb export ipcd356`, KiCad 10.0.8). Er nennt jedes Pad mit Position und Netz. Verglichen wurden die Position jedes Pads (auf 2,54 µm genau, die Auflösung des Exports) und die Gruppen von Pads mit gemeinsamem Netz:

| Beispielplatine von KiCad | Pads an KiCads Stelle | Netze wie gelesen | Netze nach Übernahme aus dem Schaltplan |
|---|---|---|---|
| ecc83 | 33 von 33 | 9 von 9 | 9 von 9 |
| pic_programmer | 238 von 238 | 34 von 34 | 34 von 34 |
| complex_hierarchy | 165 von 165 | 50 von 50 | 50 von 50 |
| interf_u | 379 von 379 | 110 von 110 | 110 von 110 |
| video | 2 094 von 2 094 | 371 von 371 | 305 von 371 |
| StickHub | 273 von 273 | 45 von 45 | 45 von 45 |
| tinytapeout-demo | 750 von 750 | 108 von 108 | 108 von 108 |
| multichannel_mixer | 327 von 327 | 79 von 79 | 79 von 79 |
| CM5_MINIMA_3 | 617 von 617 | 95 von 95 | 51 von 95 |
| One-Air-Max | 650 von 650 | 120 von 120 | 118 von 120 |
| sonde xilinx | 108 von 108 | 26 von 26 | 18 von 26 |
| kit-dev-coldfire-xilinx_5213 | 819 von 819 | 207 von 207 | 199 von 207 |
| jetson-agx-thor-baseboard | 4 767 von 4 767 | 881 von 881 | 607 von 881 |
| vme-wren | 6 875 von 6 875 | 1 307 von 1 307 | 690 von 1 307 |

Die Leiterplatte selbst wird bei allen 14 Beispielen exakt gelesen. Die Abweichungen in der letzten Spalte stammen aus dem Schaltplan-Import: Er verbindet in diesen Projekten einige Netze anders als KiCad (Busse unterschiedlicher Breite, Mehrfach-Einheiten, ein lokales Label gleichen Namens wie ein Versorgungsnetz). Der Importbericht nennt in solchen Fällen die Zahl der betroffenen Pads. Die ersten acht Vergleiche laufen als Test, wo KiCad installiert ist; eine selbst geschriebene Testplatine im KiCad-Format prüft gedrehte und gespiegelte Bauteile, Steckkontakte auf beiden Seiten, Bögen, Ausschnitte und Regeln auch ohne KiCad. Der Import dauert je nach Größe 6 ms bis 1,7 s.

**Unterwegs gefunden und behoben:** KiCad speichert Bauteile auf der Unterseite oben-unten gespiegelt, TronicCAD spiegelt links-rechts; die Umrechnung legt jedes Pad aus KiCads Lage zurück, sodass es exakt dort landet. Pads vom Typ `connect` (Steckkontakte ohne Lotpaste) wurden bisher auch beim Bibliotheksimport übersprungen.

**Auch für TronicCAD selbst:** Ein Pad kann jetzt auf der Gegenseite seines Bauteils liegen (etwa die Rückseite einer Steckkarte) und ohne Lotpaste sein; die Fertigungsdaten berücksichtigen beides. Bestehende Projektdateien bleiben unverändert.

**Grenzen:** TronicCAD kennt nur einen äußeren Umriss, Ausschnitte werden weggelassen. Gebogene Leiterbahnen werden in gerade Stücke von etwa 10° zerlegt. Teardrops, Sperrflächen, Texte und Bemaßungen fehlen. Mehr als acht Kupferlagen gibt es nicht; was auf weiteren Innenlagen liegt, entfällt. Blind- und Microvias werden durchgehend. Bauteile in schrägem Winkel liegen mit ihren Pads richtig, die Form der Pads folgt dem nächsten rechten Winkel. Bauteile, die nur auf der Leiterplatte stehen, entfernt ein späteres „Aus Schaltplan aktualisieren“; der Bericht warnt davor.


## 14.11.2026: Etappe C, Teil 3a (KiCad-Schaltpläne importieren)

Datei > KiCad-Projekt importieren macht aus einem `.kicad_sch` mit Unterplänen ein neues Projekt. Symbole kommen aus den im Schaltplan mitgelieferten `lib_symbols`. Unterpläne, die mehrfach verwendet werden, werden je Verwendung ein eigenes Blatt mit deren Referenzen.

**Geprüft gegen KiCads eigene Netzliste** (`kicad-cli sch export netlist`, KiCad 10.0.8), verglichen werden die verbundenen Pins, nicht die Netznamen:

| Beispielprojekt von KiCad | Netze gleich |
|---|---|
| ecc83 | 9 von 9 |
| pic_programmer | 34 von 34 |
| complex_hierarchy | 50 von 50 |
| interf_u | 110 von 110 |
| video | 305 von 371 |

Bei `video` verbindet KiCad über einen Bus zwischen Ports unterschiedlicher Breite (`DPC[0..31]` und `DPC[0..7]`) auch Signale, deren Namen nicht zusammenpassen. Diese Regel ist nicht nachgebaut. Die ersten vier Vergleiche laufen als Test, wo KiCad installiert ist; ein selbst geschriebener Testschaltplan im KiCad-Format prüft Drehung, Spiegelung, Labels und Versorgung auch ohne KiCad.

**Unterwegs gefunden und behoben:** Gespiegelte und gedrehte Symbole hatten die falsche Drehrichtung (KiCad spiegelt nach dem Drehen). `PWR_FLAG` hätte als Versorgungsanschluss alle markierten Netze verbunden. Namen mit `{slash}` und anderen Ersatzwörtern passten nicht zusammen. Labels mitten auf einer Leitung waren nicht angebunden.

**Auch für TronicCAD selbst:** Busse lassen sich jetzt über hierarchische Ports führen (`D[0..7]` verbindet D0 bis D7 beider Blätter). KiCad-Versorgungssymbole sind als Versorgungsanschlüsse aus den Bibliotheksquellen nutzbar.

**Grenzen:** Bauteile mit mehreren Einheiten stehen rechts neben dem Plan und sind über Labels mit den Stellen der Einheiten verbunden. Unsichtbare Versorgungspins hängen über globale Labels an ihrem Netz. Buseinträge, Texte und Zeichnungen werden weggelassen. Die Leiterplatte folgt im nächsten Schritt.

## 14.11.2026: Etappe C, Teil 1 (KiCad-Bibliotheken)

| Punkt | Umsetzung |
|---|---|
| 4 / 4.1 KiCad als getrennte Datenquelle | Neues Crate `tronic-kicad`: Leser für KiCad-S-Ausdrücke, Umrechnung von `.kicad_sym`-Symbolen und `.kicad_mod`-Footprints. Ordner werden unter Einstellungen > Bibliotheken als Quellen geführt, eine KiCad-Installation wird erkannt. Suchindex im Datenordner, nur geänderte Dateien werden neu gelesen |
| 4.2 Originale unverändert | Die KiCad-Dateien werden nur gelesen. Ins Projekt kommt eine umgerechnete Kopie |
| 4.3 Eigene Bibliothek | Seit Etappe B, Teil 2 |
| 4.4 Änderungen dokumentieren | Jedes übernommene Teil trägt in `provenance.changes` die Abweichungen vom Original, in der Oberfläche unter „Änderungen gegenüber dem Original“ |
| 4.5 Lizenzinformationen | Herkunft und Lizenz reisen mit jedem Teil im Projekt. Für KiCad-Bibliotheken „CC-BY-SA-4.0 with KiCad library exception“ |
| 4.6 Menüpunkt | Hilfe > Lizenzen und Open-Source-Komponenten, mit einem neuen Abschnitt für die Bauteilbibliotheken |

**Messung gegen die installierte KiCad-10.0-Bibliothek** (`cargo run --release -p tronic-kicad --example survey`): 22 911 Symbole, davon 22 551 nutzbar (98 %); übersprungen 178 Versorgungssymbole, 217 Symbole ohne Pins, 50 mit doppelter Pinnummer. 15 145 Footprints, 327 Dateien ohne Pads (Maßstäbe, Logos). Erster Index 7 bis 13 s, Aktualisierung 0,5 s, Index etwa 9 MB.

**Grenzen:** Versorgungssymbole werden nicht übernommen. Symbole mit mehreren Einheiten (etwa 74xx) liegen als ein Symbol mit nebeneinander gezeichneten Einheiten vor. Pads mit abgerundeten Ecken, eigener Form oder schräger Drehung werden angenähert, Langlöcher als runde Bohrung. KiCad-3D-Modelle werden nicht geladen. Ein Tausch auf KiCad-Footprints wird in „Bauform tauschen“ noch nicht angeboten. Der Projektimport (Punkt 5) folgt. EasyEDA ist auf eine nächste Version verschoben.

**Nicht mitgeliefert:** TronicCAD enthält keine KiCad-Bibliotheken. Den Wortlaut ihrer Lizenz enthält auch die KiCad-Installation nicht. TronicCAD nennt Bezeichnung und Fundstelle, siehe die Prüfliste in [docs/LEGAL_REVIEW.md](../docs/LEGAL_REVIEW.md).

## 14.11.2026: Etappe B, Teil 2 (Bauteil-Designer)

| Punkt | Umsetzung |
|---|---|
| 10 Bauteil-Designer | Unter Werkzeuge > Bauteil-Designer: Symbol aus Name, Präfix und Pinliste, Footprint aus Vorlage (Chip, zweireihig SOIC/SOP/DIP, vierseitig QFP/QFN, Stiftleiste) mit bearbeitbarer Pad-Tabelle und Vorschau von oben. Überlappende Pads, doppelte Nummern, zu große Bohrungen und Pins ohne Pad werden abgelehnt, Pads unter 0,2 mm Abstand gemeldet |
| 11 3D-Modelle | Ein Modell aus FreeCAD, Blender oder anderen Programmen (STEP, STL, OBJ, WRL) mit Maßstab und Höhenversatz am eigenen Bauteil. Ohne Modell zeigt die 3D-Ansicht den Körper aus dem Designer |
| 4.3 (vorgezogen) | Eigene Bauteile liegen in einer eigenen Bibliothek `own-library.troniclib` im Datenordner und stehen in allen Projekten bereit. Das Bibliotheksformat nimmt jetzt auch Footprints auf, alte Dateien bleiben lesbar |

**Grenzen:** Kein freies Zeichnen von Symbolen oder Pads mit der Maus, das Symbol ist ein Rechteck mit Pins links und rechts. Ändert man ein eigenes Bauteil, behält eine schon abgeglichene Platine die alte Footprint-Fassung, weil das Projekt seine Kopie hat.

## 14.11.2026: Etappe B, Teil 1 (Bauteile)

| Punkt | Umsetzung |
|---|---|
| 9 Bauformen und Gliederung | Bibliothek in passive, aktive, elektromechanische und sonstige Bauelemente gegliedert. Neue Footprints Chip 0402 und 0201, axial 0207 (Widerstand, Spule), DO-41 (Diode), Elko 5 mm, Keramik-Scheibenkondensator, LED 3 mm, alle mit 3D-Körper. „Bauform beim Platzieren“ wählt für Widerstände, Kondensatoren, Spulen, Dioden und LEDs SMD 1206 bis 0201 oder THT, in einem Rückgängig-Schritt. Footprint-Listen nach SMD, THT und mechanisch gruppiert |
| 12 Datenblatt | Pro Bauteil eine Webadresse oder ein vollständiger Dateipfad, aus den Eigenschaften zu öffnen. Andere Links (`file:`, `javascript:`, relative Pfade) werden beim Speichern und beim Öffnen abgelehnt |
| 14 Footprint tauschen | Auf der Leiterplatte unter „Bauform tauschen“: nur Footprints mit einem Pad für jeden Pin und gleich vielen Pads. Platz, Drehung und Netze bleiben, die Wahl steht im Schaltplan |
| 13 Realistischere Darstellung | „Realistische Ansicht“ der Leiterplatte: grüner Lötstopplack, goldene Pads, weißer Bestückungsdruck, Bauteile von oben in ihren Farben. Chip-Bauteile haben jetzt Metallkappen, auch in 3D |

**Gefunden und behoben:**
- Ein schneller Klick nach der Wahl eines Bauteils platzierte nichts, weil die Bauform noch beim Backend erfragt wurde. Gefunden durch den neuen End-to-End-Test.
- „Bauform tauschen“ zeigte eine falsche Auswahl. Gefunden beim Ansehen des Bildschirmfotos.
- Die eingebaute Bibliothek trug noch die Lizenzangabe „TronicCAD proprietary“ aus der Zeit vor der Umstellung. Jetzt Apache-2.0. Bereits gespeicherte Projekte enthalten ihre Symbole samt alter Angabe, bis die Bibliothek neu übernommen wird.

**Grenzen:** Die Abmessungen der neuen Footprints sind typische Werte und nicht gegen Herstellerzeichnungen geprüft (`reviewed: false`). Ein Tausch des Footprints lässt vorhandene Leiterbahnen liegen, die DRC zeigt, was nicht mehr passt. Rückgängig wirkt getrennt im Schaltplan und auf der Platine.

## 14.11.2026: Änderungswünsche, Etappe A (Bedienung)

Die Liste des Auftraggebers mit 15 Punkten ist in vier Etappen aufgeteilt, siehe [ROADMAP.md](../ROADMAP.md). Etappe A ist umgesetzt:

| Punkt | Umsetzung |
|---|---|
| 1 Fehler beim Schließen von Umriss und Kupferfläche | Ein Doppelklick fügte die letzte Ecke doppelt ein, ein Klick auf den Startpunkt wiederholte ihn. Die Kante der Länge null galt als Kreuzung. Doppelte Punkte werden entfernt, ein Klick auf den Startpunkt schließt (eigener PR) |
| 2 Umriss als Rechteck, Maße in mm | Werkzeug „Rechteck aufziehen“, Dialog „Umriss nach Maß“ mit Breite, Höhe und Lage in mm, Länge der aktuellen Kante am Mauszeiger, Bemaßung von Breite und Höhe an der Platine |
| 3 Speichern beim Wechsel | Beim Verlassen von Schaltplan, Leiterplatte, 3D-Ansicht oder KI-Assistent mit ungespeicherten Änderungen: automatisch speichern (Vorgabe), nachfragen oder nichts tun, einstellbar |
| 6 Menüleiste | Datei, Bearbeiten, Werkzeuge, Hilfe. Unter Hilfe: Handbuch (F1), Tastenkürzel, Einstellungen, Updates, Lizenzen, Support, Über TronicCAD. „Updates“ ist aus der linken Leiste entfernt |
| 7 Einstellungsseite | Sprache, Erscheinungsbild (dunkel, hell, wie das System), Standardordner für Projekte, eigener Projektordner, Verhalten beim Wechsel, Updates |
| 8 Projektordner | Ein neues Projekt liegt standardmäßig in `<Ordner>/<Name>/<Name>.tronic`. Unzulässige Zeichen im Namen werden ersetzt, reservierte Namen wie `CON` abgelehnt, ein belegter Ordner wird nicht benutzt |

**Grenzen:** Das helle Erscheinungsbild gilt für Menüs, Leisten und Dialoge. Die Zeichenflächen von Schaltplan, Leiterplatte und 3D bleiben dunkel. Der Umriss nach Maß ist ein Rechteck, abgerundete Ecken gibt es noch nicht.

**Zusätzlich:** Übersicht der Tastenkürzel und Dialog „Über TronicCAD“.

## 09.11.2026: Umstellung auf freie Software

TronicCAD steht jetzt unter Apache-2.0, ohne Editionen, Aktivierung und Bezahlsystem, siehe [ADR 0004](../docs/adr/0004-open-source.md). Editionen, Lizenzdienst und Paddle-Anbindung sind entfernt. Neu sind Erweiterungen ([Anleitung](../docs/EXTENSIONS.md)) und die Anzeige aller Fremdkomponenten in der Anwendung. Das Repository bleibt privat, bis der Auftraggeber anders entscheidet.

## 05.11.2026: Phase 10, Veröffentlichung

Windows-Installer, Debian-Paket, Handbuch, Support-Ablauf, Website und die Bewertung der 16 Kriterien in [docs/RELEASE_READINESS.md](../docs/RELEASE_READINESS.md). **Nicht abgenommen, keine Freigabe erteilt.**

| Entscheidung | Grund |
|---|---|
| Installer für den angemeldeten Benutzer | Nur so kann das Update-System das Programm ohne Administratorrechte ersetzen |
| Handbuch in der Anwendung | Funktioniert ohne Verbindung, und die Website liest dieselbe Datei |
| Website aus denselben Dateien wie die Anwendung | Editionen und Handbuch können nicht auseinanderlaufen |
| Keine Preise, kein Download, Suchmaschinen ausgesperrt | Es gibt nichts zu kaufen, und ohne Impressum darf die Seite nicht öffentlich sein |
| Keine Vertragstexte | Ohne Verkäufer und Prüfung gäben sie falsche Sicherheit |
| AppImage aus den Standardzielen entfernt | Es enthält WebKitGTK unter LGPL, ungeklärt |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| **Datenverlust möglich:** Ein erneutes Hochladen einer schon gespeicherten Fassung konnte bei einem Abbruch die einzige gute Kopie durch eine halbe ersetzen. Trat nur selten auf, ein Zufallstest fand es in der ersten CI unter Linux | CI, danach 20 000 Durchläufe, die eine erste Korrektur als unzureichend zeigten | Eine vorhandene Kopie wird nur noch ersetzt, wenn sie mehrfach gelesen falsch ist. Danach 24 000 Durchläufe ohne Verlust |
| Das Bildschirmfoto unter Linux war schwarz, obwohl der Prozess lief und die Prüfung bestand. Das Fenster öffnete sich über Wayland statt auf dem virtuellen Bildschirm | Ansehen des Bildes | Eigener Bildschirm erzwungen, einfarbiges Bild gilt als Fehler |
| Eine aktualisierte Installation zeigte in Windows weiter die alte Version | Durchdenken des Zusammenspiels | Eintrag wird nach einem Update gesetzt, Test |
| Das Update-System hätte beim Deinstallieren Dateien hinterlassen | Durchdenken | Eigener Schritt im Installer, Test |
| Das README behauptete, 3D, KI, Cloud und mehr gebe es nicht | Beim Sammeln der Belege | Korrigiert |
| Bildschirmfotos für die Website enthielten einen lokalen Pfad mit Benutzernamen | Ansehen der Bilder | Statusleiste abgeschnitten, Prüfung der fertigen Seiten |
| Britische Schreibweise „Licences“ in der Sprache en-US | Ansehen des Bildes | Korrigiert |

## 05.11.2026: Phase 9, Updates und Sicherheit

Signierte Updates mit Kanälen, Installation mit Sicherung und Rücknahme, Veröffentlichungsablauf, Schlüsselverwaltung, Stückliste für Maschinen, Vorarbeit zum CRA. Spezifikation: [docs/specs/updates.md](../docs/specs/updates.md). **Nicht abgenommen:** Penetrationstest und fachliche CRA-Prüfung können nur extern erfolgen.

| Entscheidung | Grund |
|---|---|
| Eigenes Update-Verfahren statt Tauri-Updater | CVE-2026-95625, Vorgabe in SECURITY.md: Die Signatur muss Version und Kanal abdecken |
| Laufende Nummer und Ablaufzeit im Manifest | Gegen das Einspielen alter Manifeste und das Zurückhalten von Updates |
| Das alte Programm bleibt bis zur Bestätigung des neuen | Nur so kann eine Fassung zurückgenommen werden, die gar nicht startet |
| Automatische Suche an, Installation nur nach Klick | Annex I des CRA nennt automatische Sicherheitsupdates als Voreinstellung, wo anwendbar. Ein Neustart ohne Zutun gefährdet aber laufende Arbeit. Bleibt zur fachlichen Prüfung offen |
| Zwei eingebaute Schlüssel | Ohne vorbereiteten zweiten Schlüssel wäre ein Wechsel unmöglich |
| Keine Daten-Rücknahme | Das Zurückschreiben alter Einstellungen könnte neuere überschreiben. Die Sicherung bleibt im Ordner |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Zwei Release-Builds ergaben verschiedene Programme, die Vorgabe eines reproduzierbaren Ablaufs war nicht erfüllt | Messung | `scripts/release_build.mjs`, festgelegte Rust-Version, danach Byte für Byte gleich |
| Die Stückliste war nur Markdown, der CRA verlangt ein maschinenlesbares Format | Lesen der Verordnung | `sbom.cdx.json` |
| Ein Team-Test schlug zeitweise fehl: Seine Dauerlast öffnete so schnell Verbindungen, dass Windows die Anschlüsse ausgingen | Qualitätsprüfung, unter Last nachgestellt | Last im Test gedrosselt. Der Dienst war nicht betroffen |
| Der Clouddienst antwortete manchmal, bevor er die Anfrage ganz gelesen hatte. Die Verbindung konnte abbrechen und eine gelungene Anfrage als Fehler erscheinen, auch bei echten Nutzern | Team-Tests unter Last, zuvor schon im Lizenzdienst | Kleine Anfragen werden immer ganz gelesen, Test mit großem Inhalt |
| Ein reiner Release-Build mit Cargo hätte die Entwicklungsadresse der Oberfläche enthalten | Durchdenken des Ablaufs | Das Skript baut über Tauri |

### Offene Entscheidungen aus dem CRA

Falls der CRA gilt, sind Sicherheitsupdates für jede verkaufte Hauptversion voraussichtlich mindestens fünf Jahre kostenlos bereitzustellen. Das betrifft ADR 0003, siehe [docs/CRA_ASSESSMENT.md](../docs/CRA_ASSESSMENT.md).

## 04.11.2026: Phase 8, Lizenzen

Editionen, Lizenzdateien, Lizenzdienst, Zahlungsschnittstelle, Verwaltung und Lizenzmodul. Spezifikation: `docs/specs/license.md`, mit ADR 0004 entfernt, in der Git-Geschichte (Commit 14a237e). **Nicht abgenommen:** Paddles Sandbox und die juristische Prüfung stehen aus, beides geht nur mit dem Auftraggeber. Geschäftsentscheidungen des Auftraggebers: [ADR 0003](../docs/adr/0003-commercial-decisions.md).

| Entscheidung | Grund |
|---|---|
| Ed25519, Prüfung ohne Verbindung | Vorgabe: Ein Serverausfall darf nichts stilllegen |
| Eine Tabelle für beide Seiten | Vorgabe: keine mehrfach programmierten Editionsgrenzen |
| Fertigungsdaten bleiben nach Ablauf möglich | ADR 0003: Projekte lassen sich immer exportieren. Die Vorgabe sieht Fertigungsexport erst ab Professional vor, Free bleibt deshalb ohne |
| Testanbieter nutzt dasselbe Lesen und Verarbeiten wie Paddle | So prüft der End-to-End-Test möglichst viel des echten Wegs. Nachgewiesen ist Paddle damit trotzdem nicht |
| Eigene Datenbank für den Dienst | Beim ersten Testlauf kollidierten Tabellen mit dem Clouddienst |
| Keine künstlichen Unterschiede bei „erweiterten“ Funktionen | Lieber fehlt ein Unterschied, als dass Funktionen zum Schein eingeschränkt werden |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Wer die Uhr einmal zu weit vorgestellt hatte, wäre auch mit neuer Lizenzdatei nie wieder freigekommen | Durchdenken des Tests zur Uhr | Eine Antwort des Dienstes setzt die gemerkte Zeit zurück, Schritt im End-to-End-Test |
| Der Testanbieter hätte in einem falsch eingestellten Betrieb Lizenzen verschenkt | Durchsicht der Konfiguration | Start nur mit ausdrücklicher Einstellung |
| Antworten ohne den Anfrageinhalt zu lesen konnten vermutlich die Verbindung unter Windows abbrechen, etwa beim Abmelden. Die Ursache ist abgeleitet, nicht gezielt nachgestellt | Fehlschlag in der Qualitätsprüfung und in einer von sechs Wiederholungen | Inhalt wird immer gelesen. Danach 30 Läufe ohne diesen Fehler |
| Drei Tests schlugen zeitweise fehl: Suche nach Ziffern traf Transaktionsnummern, feste Adresse sammelte Fehlversuche über Läufe, gleichzeitig angelegte Lizenzen hatten keine Reihenfolge | Wiederholte Läufe | Tests korrigiert. Der Dienst war davon nicht betroffen |
| Lizenzmodul mit Cloud-Symbol, deutsche Meldung nach Sprachwechsel, Test-Kennzeichen an Free, Testzeitraum auch nach seiner Nutzung angeboten | Ansehen der Bildschirmfotos | Behoben |

### Nicht erledigt

Paddle-Sandbox, Vertragsbedingungen, laufender Dienst, Konto löschen im Lizenzdienst, einzelne Verwaltungskonten, Mailversand. Vollständig in [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

## 04.11.2026: Phase 7, Team

Teams, Rollen, Bereiche und Sperren, Kommentare, Audit-Protokoll und Selbsthosting. Spezifikation: [docs/specs/team.md](../docs/specs/team.md), Anleitung: [docs/SELF_HOSTING.md](../docs/SELF_HOSTING.md). Ubuntu in WSL wurde mit Zustimmung des Auftraggebers für den Installationstest eingerichtet.

| Entscheidung | Grund |
|---|---|
| Der Server ermittelt geänderte Bereiche aus den Dateien | Nur so halten Sperren und Rollen auch gegen einen veränderten Client |
| Zusammenführen nur bereichsweise | Vorgabe H1. Innerhalb eines Bereichs würde es raten, und falsche elektrische Daten fallen spät auf |
| Abweichungen melden statt verhindern | Dieselbe Regel wie nach jeder Änderung am Schaltplan. Der Abgleich bleibt eine Entscheidung |
| Rollen in einer einzigen Tabelle | Vorgabe: keine mehrfach programmierten Rechte. Der Test schreibt die Tabelle noch einmal aus |
| Audit im selben Datenbankvorgang wie die Änderung | Weder Änderung ohne Eintrag noch Eintrag ohne Änderung |
| Anleitung wird wörtlich ausgeführt | Eine geprüfte Kopie der Befehle würde auseinanderlaufen |
| Zertifikatspeicher des Betriebssystems | Beim Durchdenken des Selbsthostings fiel auf, dass eigene Zertifizierungsstellen sonst scheitern |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Das Löschen eines Kontos hätte Teamprojekte mitgenommen | Durchsicht des Schemas | Projekte wechseln zu einem Administrator, Test |
| Nachladen im Hintergrund löschte Erfolgsmeldungen | End-to-End-Test | Getrennter Weg ohne Löschen |
| Die Anleitung zur Wiederherstellung las die Sicherung als Benutzer `postgres` aus `/root`, was scheitert, nachdem die Datenbank schon gelöscht ist | Wörtliches Ausführen der Anleitung | Sicherung über die Standardeingabe |
| Die Prüfung nach der Wiederherstellung hätte auch mit leerem Objektspeicher bestanden, weil sie nur ein neues Projekt anlegte | Durchsicht des eigenen Prüfprogramms | `check_server --save` und `--compare` vergleichen Versionen und Audit-Protokoll. Gegenprobe mit geleertem Speicher schlägt fehl |
| Für den Docker-Weg fehlte eine Anleitung zum Sichern, und der Neustart prüfte nur die Anmeldung | Durchsicht der Anleitung | Sichern und Wiederherstellen ergänzt, beide Schritte vergleichen ein abgelegtes Objekt |
| Jeder Start ersetzte die Audit-Trigger. Laufende Anfragen anderer Instanzen konnten sich damit verklemmen, und der Start scheiterte | Einmaliger Fehlschlag in der Qualitätsprüfung, Ursache im Protokoll von PostgreSQL | Schema nur bei Änderung anwenden, bei Verklemmung neuer Versuch. Der Test scheitert nachweislich mit dem alten Verhalten |
| Das Prüfskript veränderte Befehle: `wsl.exe` schickte Argumente durch eine weitere Shell, Windows machte aus Zeilenenden CR LF | Erste Läufe | Befehle als Bytes über die Standardeingabe, Ausführung aus einer Datei |

### Nicht erledigt

Mailversand, Sperren in den Editoren, Projektrollen in der Oberfläche, Echtzeit-Zusammenarbeit, unabhängige Sicherheitsprüfung, Betrieb auf echter Hardware. Vollständig in [KNOWN_ISSUES.md](KNOWN_ISSUES.md).

### Nächster Schritt

Phase 8, Kommerzielles System, nach Entscheidung des Auftraggebers. Dafür sind Geschäftsfragen zu klären: Zahlungsdienstleister, Preise, Lizenzbedingungen.

## 04.11.2026: Phase 6, Cloud

Synchronisierung, Sicherung und ein eigener Clouddienst. Spezifikation: [docs/specs/cloud.md](../docs/specs/cloud.md). Rclone und PostgreSQL wurden mit Zustimmung des Auftraggebers als Testwerkzeuge installiert.

| Entscheidung | Grund |
|---|---|
| Unveränderliche Versionen wie bei Git statt bedingter Schreibvorgänge | Läuft auf jedem Speicher, kann nichts überschreiben, und gleichzeitiges Schreiben wird immer sichtbar |
| Kein Löschen in der Speicherschnittstelle | Ein Fehler in der Synchronisierung kann keine Version zerstören. Preis: Der Speicher wächst |
| Clouddienst ohne eigenen Zustand je Instanz | Vorgabe zur horizontalen Erweiterung |
| `tokio-postgres` statt `sqlx` | `sqlx` kollidiert im Abhängigkeitsbaum mit dem SQLite der Desktop-App |
| Keine Ende-zu-Ende-Verschlüsselung in dieser Phase | Schlüsselverlust und Freigaben wären eigene Produktfragen. Offen gekennzeichnet |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| **WebDAV: Große Uploads in fehlende Ordner brachen ab**, der Server schließt die Verbindung vor dem Fallback | Test mit 8 MB gegen echten Server | Ordner werden vorab angelegt |
| Antworten mit fremdem Namensraum-Präfix ergaben leere Einträge | Unit-Test | Schließende Tags werden erkannt |
| Der Dienst las bis zu 600 MB vor der Anmeldeprüfung | Durchsicht | Anmeldung zuerst, JSON auf 64 KB begrenzt, Test |
| Offene WebSocket-Verbindungen überlebten das Abmelden | Durchsicht | Sitzung wird je Ereignis geprüft, Test |
| Passwort-Hashing und große Transfers waren unbegrenzt parallel | Durchsicht | Begrenzt |

### Nicht erledigt

Lastnachweis auf mehreren Rechnern, unabhängige Sicherheitsprüfung, Tests gegen Amazon S3 und Nextcloud, Betriebsmodell. Vollständig in [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Aus Phase 5 weiter offen: ein stärkeres Modell und ein Cloud-KI-Anbieter.

### Nächster Schritt

Phase 7, Team, nach Entscheidung des Auftraggebers.

## 04.11.2026: KI mit echtem Modell

Auf Wunsch des Auftraggebers lief der Assistent vor Phase 6 gegen ein echtes lokales Modell: Ollama, per winget installiert, mit `qwen2.5:1.5b`. Beides gehört nicht zum Produkt.

| Fund | Gefunden durch | Lösung |
|---|---|---|
| **Ollama schneidet große Anfragen ohne Meldung ab**, das Modell antwortet dann aus einem Teil der Daten | Messung nach Hinweis in den Serverdaten | Warnung in der Anwendung. Nicht verhindert, siehe KNOWN_ISSUES.md |
| Das Modell schrieb seine Änderungen in anderer Form, die Anwendung ignorierte sie stillschweigend | Echtes Modell | Mehr Schreibweisen werden gelesen, alle laufen durch dieselben Prüfungen |
| Das Modell nannte einen Wert aus dem Prompt-Beispiel als Wert des Projekts | Echtes Modell | Beispiele im Prompt sind jetzt Platzhalter, per Test belegt |
| Bei einem unlesbaren Block sah der Benutzer nicht, was das Modell schrieb | Echtes Modell | Der Text wird gezeigt |

**Ergebnis:** Technik und Schutzmechanismen halten: Streaming, Speicher- und GPU-Anzeige, unberührte Prüfergebnisse, jede falsche Änderung abgelehnt. **Dieses Modell hat in vier Versuchen keinen brauchbaren Schaltungsvorschlag geliefert, und seine Antworten sind fachlich unbrauchbar.** Die Freigabe eines echten gültigen Vorschlags ist nicht belegt. Der Prompt wurde nicht weiter auf dieses Modell abgestimmt, weil das an einem so kleinen Modell wenig über stärkere aussagt.

Ein Cloud-Anbieter wurde weiterhin nicht angesprochen.

## 04.11.2026: Phase 5, KI

Der Assistent ist ein echtes Modul. Spezifikation: [docs/specs/ai.md](../docs/specs/ai.md).

| Entscheidung | Grund |
|---|---|
| Regelanalyse ohne Modell als Grundfunktion | Funktioniert immer, ohne Netz, und ist nachprüfbar. Ausdrücklich kein Prüfergebnis |
| Kein mitgeliefertes Modell | Modelllizenzen, Größe, freie Wahl. Abweichung, in Roadmap und Architektur vermerkt |
| Lokal oder extern folgt aus der Adresse | Eine Einstellung ließe sich falsch setzen |
| Zustimmung im Backend, festgehaltene Anfrage | Was gezeigt wurde, ist genau das, was gesendet wird. Fehler in der Oberfläche können nichts senden |
| Geschlossene Änderungsliste, Probelauf auf einer Kopie | Prüfergebnisse lassen sich gar nicht ausdrücken, erfundene Bauteile fallen vor der Vorschau auf |
| Keine Weiterleitungen, außen nur https | Daten und Schlüssel können nicht umgelenkt werden |
| Claude über direktes HTTP | Für Rust gibt es kein offizielles SDK |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| **„Anhalten“ schickte die Anfrage erneut ab:** Während des Klicks wurde aus dem Knopf der Senden-Knopf, der Browser löste dann das Formular aus | End-to-End-Test | Eigene Schlüssel für beide Knöpfe, Sperre in der Sendefunktion, Test zählt die Anfragen |
| Nicht ausführbare Änderungen waren wählbar und zugleich als abgelehnt gelistet | End-to-End-Test | Nur funktionierende Änderungen sind wählbar |
| Abhängige Änderungen entfielen beim Abwählen stillschweigend | Prüfung des Codes | Werden ausgelassen und gemeldet |
| Das Gespräch zeigte die kompletten Projektdaten statt der Frage | Screenshot | Getrennter Verlauf für Anzeige und Modell |
| Alle neuen Bauteile eines Vorschlags konnten auf demselben Platz landen | Prüfung des Codes | Platzierung in Reihen, Test |

### Nicht erledigt

Echtes Modell nicht angesprochen, Betrieb ohne Netz nicht mit getrenntem Netzwerk geprüft, Antwortqualität nicht bewertet. Vollständig in [KNOWN_ISSUES.md](KNOWN_ISSUES.md). macOS und Linux weiterhin nie ausgeführt, die CI-Datei nie gelaufen.

### Nächster Schritt

Phase 6, Cloud, nach Entscheidung des Auftraggebers.

## 04.11.2026: Phase 4, 3D und Simulation

Simulation und 3D-Ansicht sind echte Module. Spezifikationen: [simulation.md](../docs/specs/simulation.md), [view3d.md](../docs/specs/view3d.md), Entscheidungen: [ADR 0002](../docs/adr/0002-3d-rendering.md).

| Entscheidung | Grund |
|---|---|
| Eigene Simulations-Engine statt ngspice | Keine offene Lizenzfrage im Produkt. Preis: deutlich weniger Modelltiefe |
| ngspice nur als Gegenprobe auf dem Entwicklerrechner | Unabhängige Prüfung ohne Weitergabe |
| WebGL2 statt wgpu | Auf allen drei Webviews vorhanden, keine neue Abhängigkeit |
| STEP nicht umgesetzt | Kein lizenzrechtlich freigegebener CAD-Kern |
| Kollisionsprüfung im Backend mit Quadern | Unabhängig von der Grafik, exakt für eingebaute Körper, bei Importen auf der sicheren Seite |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| `1N4148` wurde als Zahlenwert gelesen | Referenztest | Ziffern nach dem Vorsatz begrenzt |
| Newton meldete Konvergenz, solange die Spannungsbegrenzung griff, MOSFET und BJT lieferten Unsinn | Vergleich mit ngspice | Konvergenz erst am unbegrenzten Punkt |
| Zener wich ab | Vergleich mit ngspice | Durchbruch bei 1 mA definiert |
| Temperaturspannung galt für 300 K statt 27 °C | Vergleich mit ngspice | Korrigiert |
| Trapezregel schwang an Pulsflanken | Vergleich mit ngspice | Dämpfung mit Rückwärts-Euler |
| Diese Dämpfung verschob Flanken (Abweichung 14 % am MOSFET-Schalter) | Vergleich mit ngspice | Gedämpfte Schritte achtfach unterteilt |
| **Angegebener DC-Wert wurde ignoriert, sobald die Quelle auch einen PULSE hatte** | End-to-End-Test, der Vergleich mit ngspice deckte den Fall nicht ab | Verhalten wie ngspice, drei neue Vergleichsfälle |
| Azimut der Kamera lief bei negativen Winkeln aus dem Bereich | Unit-Test | Modulo korrigiert |
| Modellbeschreibungen kamen auf Englisch aus dem Backend | Screenshot | Code und Parameter statt Text, in vier Sprachen übersetzt |
| Ein Modell gilt für alle Bauteile des Footprints, die Oberfläche sagte das nicht | End-to-End-Test | Hinweis ergänzt |

### Nicht erledigt

STEP, Schrittweitensteuerung, IC-Modelle, Transformationen in WRL. Vollständig in [KNOWN_ISSUES.md](KNOWN_ISSUES.md). macOS und Linux weiterhin nie ausgeführt, die CI-Datei nie gelaufen.

### Nächster Schritt

Phase 5, KI, frühestens nach Entscheidung des Auftraggebers.

## 04.11.2026: Autorouter

Der Router verlegt offene Verbindungen als Vorschlag mit Vorschau. Spezifikation: [docs/specs/autorouter.md](../docs/specs/autorouter.md), Messwerte: [PERFORMANCE.md](PERFORMANCE.md).

| Entscheidung | Grund |
|---|---|
| Der echte DRC prüft jeden Vorschlag zum Schluss | Ein Fehler im Router kann so keine Verletzung auf die Platine bringen |
| Offene Verbindungen werden auf der fertigen Platine gemessen | Der Bericht kann nicht vom Ergebnis abweichen |
| Rechnen außerhalb der Sitzungssperre | Die Oberfläche bleibt bedienbar, automatisches Sichern läuft weiter |

| Während der Entwicklung gefundener Fehler | Gefunden durch | Lösung |
|---|---|---|
| Ein verspätetes Fortschrittsereignis öffnete den Dialog wieder | End-to-End-Test | Ereignisse nach Ende des Routers werden ignoriert |
| Das Vorschlagsbanner lag im Dokument, war aber unsichtbar | Screenshot, nachdem der Test hing | Flex-Layout statt Grid-Regeln, Test prüft jetzt die sichtbare Position |
| Vias wurden im Raster mit falschem Durchmesser eingetragen | Durchsicht | Echter Durchmesser, im selben Schritt behoben |

## 04.11.2026: Phase 3, Leiterplatte

### Ergebnis

Der PCB-Editor mit Abgleich zum Schaltplan, DRC und Fertigungsdaten. Testergebnisse in [QUALITY_REPORT.md](QUALITY_REPORT.md), Messwerte in [PERFORMANCE.md](PERFORMANCE.md).

### Entscheidungen

| Entscheidung | Grund |
|---|---|
| Canvas 2D auch für PCB | Gemessen ausreichend, siehe ADR 0001 |
| Das Backend liefert alle Pads fertig umgerechnet | Oberfläche und Prüfung können nicht auseinanderlaufen |
| Abstände exakt über Kapseln und Rechtecke | Keine Rasterfehler, Grenzwerte sind exakt testbar |
| Kupferflächen werden berechnet, nicht gespeichert | Können nicht veralten, Dateien bleiben klein |
| Autorouter nicht gebaut, nur spezifiziert | Ein schlechter Router wäre eine Scheinfunktion |
| Transistor-Symbole mit SOT-23-Pinnummern | Pin und Pad müssen sich über die Nummer abbilden lassen |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Nicht durchkontaktierte Bohrungen wurden mit der Pad-Größe statt der Bohrung geprüft | DRC-Testfall | Für solche Bohrungen zählt der Bohrdurchmesser |
| Neue Bauteile landeten außerhalb des Rasters, verschobene Teile trafen danach nie das Raster | End-to-End-Test | Platzierung auf vollen Millimetern |

### Nächster Schritt

Eine Testplatine bei einem Fertiger bestellen. Das ist die einzige Prüfung, die Fehler in den Fertigungsdaten wirklich aufdeckt.

## 04.11.2026: Automatisches Sichern

Ungespeicherte Arbeit wird alle 30 Sekunden gesichert und nach einem Absturz angeboten. Spezifikation: [docs/specs/autosave.md](../docs/specs/autosave.md).

| Entscheidung | Grund |
|---|---|
| Sicherungen im lokalen Benutzerprofil statt neben dem Projekt | Funktioniert auch bei schreibgeschütztem oder getrenntem Netzlaufwerk, hinterlässt keine Dateien in Projektordnern |
| Betriebssystem-Sperre je laufender Anwendung | Das System gibt sie bei jedem Prozessende frei. So wird kein Stand einer noch laufenden Anwendung als Absturz angeboten |
| Wiederhergestellte Arbeit gilt als ungespeichert | Die Datei ändert sich erst auf Wunsch, die Konflikterkennung bleibt wirksam |
| Eigener Datenordner für End-to-End-Tests (`TRONICCAD_DATA_DIR`) | Absturz-Tests dürfen keine Dialoge in der echten Installation hinterlassen |

## 04.11.2026: Phase 2, Schaltplan

### Ergebnis

Ein bedienbarer Schaltplan-Editor mit eigener Bibliothek, ERC und Netzliste. Testergebnisse in [QUALITY_REPORT.md](QUALITY_REPORT.md), Messwerte in [PERFORMANCE.md](PERFORMANCE.md).

### Entscheidungen

| Entscheidung | Grund |
|---|---|
| Canvas 2D statt wgpu im Schaltplan | Gemessen ausreichend, überall verfügbar ([ADR 0001](../docs/adr/0001-schematic-rendering.md)) |
| Rückgängig über Zustände mit geteilten Seiten | Einfach und korrekt für jeden Befehl, kostet nur die jeweils geänderte Seite |
| Nur waagerechte und senkrechte Leitungen | Verbindungsregeln bleiben eindeutig und schnell |
| Eine Seite nur einmal als Block | Eindeutige Referenzen ohne Pfadzuordnung, spätere Erweiterung möglich |
| Projekte enthalten Kopien ihrer Symbole | Bleiben ohne Bibliothek lesbar, Bibliotheksänderungen verändern keine alten Pläne |

### Während der Entwicklung gefundene Fehler

| Fehler | Gefunden durch | Lösung |
|---|---|---|
| Beim ersten Öffnen wurde die Ansicht vor der Größenbestimmung der Zeichenfläche berechnet, Klicks landeten daneben | End-to-End-Test | Ansicht erst berechnen, wenn Dokument und Größe bekannt sind |
| Versorgungssymbol und globales Label gleichen Namens bildeten zwei Netze mit einem Namen | Durchsicht beim Schreiben der Regeln | Gemeinsame Namensgruppe, Test ergänzt |
| Zusammenfassen von Leitungen prüfte beim Einschluss eines Stücks den falschen Endpunkt | Durchsicht, abgesichert durch Zufallstest über 200 Schaltungen | Korrekter Punkt geprüft |
| Bauteilnamen der Bibliothek waren nicht übersetzt | Durchsicht der Oberfläche | Übersetzungen und Test für jedes allgemeine Bauteil |

### Nächster Schritt

Vor Phase 3 ist ein Praxistest sinnvoll.

## 04.11.2026: Phase 0 und erster Softwarestand

### Ausgangslage

Leerer Ordner. Vorhanden waren Rust 1.99, Visual Studio 2022 mit MSVC, Windows SDK und WebView2. Installiert wurden Node.js 26 LTS, cargo-deny und cargo-audit.

### Ergebnis

Eine lauffähige Windows-Anwendung, die Projekte anlegt, speichert und öffnet, zwischen vier Sprachen umschaltet und eine Grundoberfläche zeigt. Die geforderten Dokumente, automatischen Prüfungen und die CI-Definition sind angelegt. Testergebnisse stehen in [QUALITY_REPORT.md](QUALITY_REPORT.md).

### Getroffene Entscheidungen

| Entscheidung | Grund |
|---|---|
| Projektdatei als JSON statt SQLite | Vorgabe verlangt Netzlaufwerke und NAS, wo SQLite-Sperren unzuverlässig sein können (ARCHITECTURE.md) |
| Tauri 2 statt 3 | Tauri 3 ist nur als Alpha verfügbar |
| Backend besitzt das Dokument | Kernlogik in Rust, UI austauschbar und testbar |
| ngspice und STEP-Bibliothek noch nicht integriert | Lizenzprüfung ist Voraussetzung |

### Während der Entwicklung gefundene Fehler

| Fehler | Ursache | Lösung | Nachweis |
|---|---|---|---|
| Nach dem Öffnen einer Kopie mit gleicher Projekt-ID zeigte das Formular veraltete Daten und hätte sie beim nächsten Bearbeiten übernommen | Komponente war per Projekt-ID verschlüsselt, Kopien teilen die ID | Eigener Dokumentschlüssel je Öffnen | Test schlug vor der Korrektur fehl und besteht danach |

Der Test gegen fest eingebauten Text wurde zusätzlich mit einem absichtlich eingebauten Fehler geprüft und schlug wie erwartet an.

### Nicht erledigt

Siehe [KNOWN_ISSUES.md](KNOWN_ISSUES.md). Wichtigste Punkte: macOS und Linux ungetestet, CI nie ausgeführt, juristische Prüfung und Markenrecherche offen.

### Nächster Schritt

Phase 2, beginnend mit dem Grafik-Prototyp (Risiko R3) und dem Datenmodell für Schaltpläne.
