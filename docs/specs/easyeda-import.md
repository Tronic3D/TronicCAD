# EasyEDA-Projekte importieren

Stand: 15.11.2026. Teil der auf eine nächste Version verschobenen EasyEDA-Etappe (ROADMAP, Punkt 5). Abgedeckt sind **Schaltpläne und Leiterplatten aus EasyEDA Standard**, einzeln oder zusammen. Symbol- und Footprint-Bibliotheken sowie EasyEDA Pro folgen später.

Code: `crates/tronic-easyeda` (Lesen, Umrechnen, Verbinden), Befehl `project_import_easyeda` in `apps/desktop/src-tauri/src/lib.rs`, Menü **Datei → EasyEDA-Projekt importieren …**.

## Eingabe

Ein Schaltplan, eine Leiterplatte oder beide, in EasyEDA Standard exportiert („Dokument → Exportieren → EasyEDA“, JSON). Im Dateidialog werden beide zusammen gewählt. Erkannt werden sie an der Dokumentart:

- Leiterplatte: `head.docType = "3"`;
- Schaltplan mit einem Blatt: `head.docType = "1"`;
- Schaltplan mit mehreren Blättern: `docType = "5"` mit der Liste `schematics`, je Blatt `dataStr` als Objekt oder als JSON-Text.

Andere Dokumentarten (Symbol `2`, Footprint `4` …), zwei Schaltpläne oder zwei Leiterplatten und Dateien aus EasyEDA Pro werden mit einer eigenen Meldung abgelehnt. Die Dateien werden nur gelesen, jede höchstens 64 MB.

Das Format ist von EasyEDA nicht als Norm veröffentlicht. Die Feldbedeutungen stammen aus der Dokumentation des Formats von EasyEDA („EasyEDA File Format“) und sind an einem echten Export geprüft. Jede Form ist eine Zeile mit `~` getrennten Feldern; ein Bauteil (`LIB`) enthält seine Formen, getrennt durch `#@$`, ein Pin oder ein Netzsymbol seine Feldgruppen, getrennt durch `^^`.

- **Einheit:** 1 = 10 mil = 0,254 mm. Die y-Achse zeigt nach unten, wie in TronicCAD.
- **Ursprung:** `head.x`, `head.y` wird zum Nullpunkt der Platine oder des Blatts.
- **Drehung:** EasyEDA dreht gegen den Uhrzeigersinn, TronicCAD mit ihm.

## Leiterplatte

| EasyEDA | TronicCAD |
|---|---|
| `LIB` mit `PAD` | Bauteil mit Footprint aus der Datei; Referenz und Wert aus den Texten `P` und `N`, Gehäuse aus `package` |
| `PAD` (RECT, ELLIPSE, OVAL) | Pad: Rechteck, rund oder Langloch; Lage 1 oben, 2 unten, 11 durchkontaktiert mit Bohrung, auch als Langloch |
| `PAD` POLYGON | Rechteck um das Polygon, mit Notiz |
| Netz am Pad | Netz des Pads |
| `TRACK` auf Kupfer | Leiterbahn je Strecke |
| `VIA` | Durchkontaktierung |
| `COPPERAREA` | Kupferfläche |
| `SOLIDREGION` und `RECT` auf Kupfer | Kupferfläche mit Notiz: TronicCAD füllt sie mit Abstand zu fremden Netzen, EasyEDA füllt sie vollständig |
| Kupfer ohne Netz | erhält das Netz, das es berührt (Pad, Bahn, Durchkontaktierung); berührt es keines oder mehrere, wird es mit Notiz weggelassen |
| `TRACK`, `ARC`, `CIRCLE` auf Lage 10 | Umriss; die größte geschlossene Form ist die Platine |
| `HOLE` | Befestigungsloch als Bauteil mit nicht durchkontaktierter Bohrung (H1, H2 …) |
| `TRACK` auf Bestückungsdruck im Bauteil | Bestückungsdruck des Footprints |
| `DRCRULE.Default` | Leiterbahnbreite, Abstand, Durchkontaktierung |

Ein Bauteil liegt unten, wenn seine SMD-Pads auf Lage 2 oder sein Bestückungsdruck auf Lage 4 liegen. Seine Pads werden in TronicCAD so zurückgerechnet, dass sie nach dem Platzieren genau dort liegen, wo EasyEDA sie hat. Bauteile mit gleichem Gehäuse und gleicher Form teilen einen Footprint; weicht eine Kopie ab, bekommt sie einen eigenen.

## Schaltplan

| EasyEDA | TronicCAD |
|---|---|
| Blatt (`schematics[i]`) | Blatt der obersten Ebene, mit dem Titel des Blatts |
| `LIB` mit `P` | Bauteil mit Symbol aus der Datei; Referenz und Wert aus den Texten `P` und `N`, Präfix aus `spicePre` |
| `P` (Pin) | Pin: Anschluss aus der zweiten Feldgruppe, Länge und Richtung aus der Pinlinie, Name, Nummer, Art (Eingang, Ausgang, bidirektional, Versorgung, sonst passiv), Sichtbarkeit von Name und Nummer |
| `PL`, `PG`, `R`, `E`, `A`, `PT`, `T` im Bauteil | Linie, Polygon, Rechteck, Kreis (Ellipse als Polygon), Bögen und Pfade als Linienzüge, Text |
| `W` | Leitung je Strecke; schräge Strecken werden zu einem rechten Winkel, mit Notiz |
| `B` | Bus |
| `J` | Verbindungspunkt |
| `O` | Nicht-verbunden-Markierung |
| `N` (Netzlabel) | globales Label: Netzlabels verbinden in EasyEDA über alle Blätter |
| `F` (Netzsymbol, etwa GND, VCC) | Versorgungsanschluss mit eigenem Symbol aus der Zeichnung der Datei; das Netz ist der Wert |
| `F` mit `netPort` | globales Label |

Der Anschlusspunkt eines Pins steht in der zweiten Feldgruppe. Die erste Gruppe enthält ebenfalls eine Position, die EasyEDA nicht nachführt; sie wird nicht benutzt.

Jedes Symbol wird in die eigene Lage des Bauteils zurückgerechnet, so dass jeder Pin nach dem Platzieren genau, ohne Toleranz, an seiner EasyEDA-Stelle liegt; sonst träfe er seine Leitung nicht. EasyEDA speichert keine Spiegelung, sondern ein gespiegeltes Bauteil gespiegelt. Ist ein Symbol eine gedrehte oder gespiegelte Kopie eines schon übernommenen Symbols gleichen Namens, teilen beide das Symbol, und das Bauteil bekommt Drehung und Spiegelung. Pins müssen dafür genau übereinstimmen, Zeichnungen auf 2 µm, eine Linie darf in beiden Richtungen gezeichnet sein. Eine wirklich abweichende Kopie bekommt ein eigenes Symbol mit Notiz.

Weggelassen und gezählt werden: Teile ohne Pins (Zeichnungsrahmen, Logos), Bilder, Texte und Zeichnungen außerhalb von Bauteilen, Buseinträge und unbekannte Formen. Doppelte Pinnummern werden mit `#2` usw. umbenannt. Einheiten eines Bauteils (etwa `U1.1` und `U1.2`) werden die Teile eines Bauteils U1; kommt eine doppelt vor, bleiben sie eigene Bauteile, mit Notiz.

## Schaltplan und Leiterplatte zusammen

Werden beide gewählt, verbindet der Import sie wie beim KiCad-Import (`tronic_pcb::adopt`):

- Die Bauteile des Schaltplans bekommen die Footprints, die sie auf der Leiterplatte haben, zugeordnet über die Referenz. „Aus Schaltplan aktualisieren“ behält sie so.
- Die Leiterplatte bekommt die Netznamen des Schaltplans, zugeordnet über die Pads. Werte kommen aus dem Schaltplan.
- Gezählt werden Bauteile nur auf der Leiterplatte (etwa Befestigungslöcher) und Pads, deren Netz im Schaltplan ein anderes ist. Ein offener Pin, dessen Pad auf der Leiterplatte kein Netz hat, ist kein Unterschied: EasyEDA lässt dieses Netz leer, KiCad benennt es.

Das Projekt heißt nach der Schaltplan-Datei.

## Nur eine Datei

- **Nur die Leiterplatte:** Der Schaltplan bleibt leer, die Netze stehen an den Pads. Der Bericht und der Leiterplatteneditor sagen deutlich: **„Aus Schaltplan aktualisieren“ würde alle Bauteile entfernen.**
- **Nur der Schaltplan:** Die Bauteile haben keine Footprints. Der Bericht rät, Schaltplan und Leiterplatte zusammen zu wählen.

## Was weggelassen wird

Jede Auslassung wird gezählt und nach dem Import angezeigt (Schlüssel `import.notes.*`), neben den oben genannten:

- Texte, Bemaßungen und Zeichnungen außerhalb von Bauteilen;
- Lötstopp- und Pastenöffnungen ohne Pad;
- Innenlagen über acht hinaus;
- Bögen in Leiterbahnen werden in Strecken geteilt;
- Ausschnitte im Umriss;
- 3D-Modelle der Bauteile: Sie erscheinen nur als Footprint.

## Nachweise

- Unit-Tests mit selbst geschriebenen Beispieldateien in `crates/tronic-easyeda/tests/fixtures` (kein fremdes Projekt): eine Leiterplatte, ein passender Schaltplan mit zwei Blättern und eine Footprint-Datei als falsches Dokument.
- Ein Test liest echte Exporte aus einem Ordner, den `TRONICCAD_EASYEDA_DIR` nennt, sonst aus `EasyEDA/` im Repository, den Git nicht erfasst. Er prüft für jedes Pad, dass es an seiner EasyEDA-Stelle liegt und sein Netz trägt, für jeden Pin, dass er genau an seiner Stelle liegt, und dass Schaltplan und Leiterplatte eines Projekts nach dem Verbinden nur bei Bauteilen abweichen, die allein auf der Leiterplatte sind. Die Exporte selbst kommen nicht ins Repository, weil ihre Rechte nicht geklärt sind.
- E2E-Test `e2e/easyeda.mjs`: Import über das Menü, einzeln und zusammen, Hinweise in vier Sprachen, Ablehnung falscher Dateien.
