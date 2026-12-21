# Spezifikation: Leiterplatte (Phase 3)

Umsetzung: `crates/tronic-pcb`, `crates/tronic-drc`, `crates/tronic-fab`, Footprints in `crates/tronic-library`, `apps/desktop/src/pcb`.

## Grundlagen

- Koordinaten sind ganze Nanometer, Y zeigt nach unten.
- Kupferlagen: 1, 2, 4, 6 oder 8. Lage 0 ist oben, die letzte unten. Bei einer Lage gibt es nur die obere.
- Bauteile lassen sich in 90-Grad-Schritten drehen und auf die Unterseite umsetzen. Leiterbahnen dürfen jeden Winkel haben, das Werkzeug legt waagerecht, senkrecht und 45 Grad.
- Vias gehen durch alle Lagen. **Blind- und Buried-Vias gibt es noch nicht.**

**Referenz verschieben:** Die Referenz eines Bauteils (Bestückungsdruck) lässt sich mit dem Auswahlwerkzeug ziehen, damit sie keine Pads oder Leiterbahnen verdeckt (Schritt 0,1 mm, nicht in der realistischen Ansicht). Befehl `MoveReference { id, offset }`; `offset` ist die untere Mitte des Textes vom Ursprung des Bauteils aus, höchstens 50 mm (`pcb.textTooFar`), `null` setzt sie zurück. Die Gerber-Datei des Bestückungsdrucks druckt sie dort. Beim Drehen oder Umsetzen auf die andere Seite kehrt sie über das Bauteil zurück; in den Eigenschaften gibt es **Referenz zurücksetzen**. Der Wert steht auf der Leiterplatte nicht im Bestückungsdruck und wird dort nicht gezeigt.

## Abgleich mit dem Schaltplan

Die Netzliste ist die einzige Quelle für Bauteile und Netze. „Aus Schaltplan aktualisieren“ gleicht ab:

| Fall | Verhalten |
|---|---|
| Neues Bauteil | Wird außerhalb der Platine neben dem Umriss platziert |
| Bauteil entfallen | Footprint wird entfernt, Leiterbahnen bleiben, der DRC meldet ihr Netz |
| Wert geändert | Wird übernommen, Position bleibt |
| Footprint geändert | Wird getauscht, Position bleibt |
| Netz eines Pins geändert | Pad erhält das neue Netz, der DRC zeigt betroffene Leiterbahnen |
| Kein Footprint zugewiesen oder Pin ohne Pad | Wird im Ergebnis gemeldet, das Bauteil fehlt oder der Pin bleibt ohne Netz |

**Eigenschaften im Leiterplatteneditor** (06.12.2026): Ein markiertes Bauteil zeigt dieselben Eigenschaften wie im Schaltplan (Referenz, Wert, Texte zurücksetzen, Datenblatt, Symbol, Pins, Herkunft) und dazu Footprint, Drehung, Seite, X und Y in mm, Drehen, Seite wechseln, Sperre und Bauform tauschen. Geändert wird im Schaltplan, danach wird abgeglichen:
- `pcb_part(reference)` → `{ sheet, component, symbol }` oder `null` für Teile nur der Leiterplatte.
- `pcb_edit_part(reference, edit)` mit `edit` = `{type:"component", reference, value}`, `{type:"footprint", footprint}`, `{type:"datasheet", datasheet}` oder `{type:"reset_text", field}` → `{ view, report }`. Die Prüfungen sind die des Schaltplans.
- Eine neue Referenz bekommt auch das Bauteil auf der Platine (Befehl `RenamePart { from, to }`), es behält Ort, Drehung, Seite und Leiterbahnen. Hat ein anderes Bauteil auf der Platine diese Referenz schon, wird abgelehnt, bevor sich etwas ändert (`pcb.referenceTaken`).
- X und Y verschieben das Bauteil (`Move`), gesperrte Teile nicht.

Footprints ohne nummerierte Pads, etwa Befestigungsbohrungen, gehören nur zur Leiterplatte: Der Abgleich lässt sie stehen, der Vergleich meldet sie nicht. Ein Bauteil kann **gesperrt** sein (`locked`): Verschieben, Drehen, Spiegeln und Löschen werden dann mit `pcb.locked` abgelehnt, bis der Befehl `SetLocked` die Sperre aufhebt. Pins werden über die **Pinnummer** auf Pads abgebildet. Der Abgleich ist idempotent, ein zweiter Lauf ändert nichts. Der Vergleich `compare_with_netlist` zeigt jede Abweichung zwischen Platine und Netzliste.

## Kupfergeometrie

Tracks und runde Pads sind Kapseln (Strecke mit Radius), rechteckige Pads achsparallele Rechtecke, Flächen Polygone. Abstände werden exakt aus dieser Geometrie berechnet. Überlappung gleicher Lage gilt als Verbindung, Vias und durchkontaktierte Pads verbinden alle Lagen.

## Leiterbahnen zeichnen

- **Breite:** Vor dem Zeichnen wird die Breite gewählt, entweder die Leiterbahnbreite der Regeln (vorgegeben) oder eine Breite von 0,1 bis 10 mm. Ist sie schmaler als die Mindestbreite der Regeln, steht ein Hinweis da, und die DRC meldet sie.
- **Strombelastbarkeit:** Neben jeder Breite steht der Strom bei der gewählten Erwärmung von 10 bis 60 °C. Er stammt aus der Tabelle „Leiterbahn-Strombelastbarkeit“ von Multi Circuit Boards (2 Lagen, 35 µm Kupfer, Näherung an IPC-2221), Stand 29.11.2026. Zwischen zwei Zeilen wird mit I ~ b^0,64 gerechnet. Außerhalb der Tabelle gibt es keinen Wert. Andere Kupferdicken und Innenlagen rechnet die Tabelle nicht. Das ist ein Richtwert und kein Nachweis (`apps/desktop/src/pcb/traces.ts`).
- **Ecke:** Zwischen zwei Klicks läuft die Bahn erst gerade und dann
  - unter 45° (wie bisher),
  - unter 90° (erst in x, dann in y),
  - unter 90° mit Bogen. Der Bogen ist ein Viertelkreis aus 8 geraden Stücken, sein Radius ist das Vierfache der Breite, mindestens 1 mm und höchstens der kürzere Schenkel.

  Die Taste / wechselt die Ecke auch beim Zeichnen. Bögen sind gerade Stücke, damit DRC, Gerber und 3D sie ohne eigenen Bogentyp verarbeiten.

## Lagen und Zeichnungen

Neben den Kupferlagen (1, 2, 4, 6 oder 8, umstellbar auch direkt in der Lagenliste) gibt es diese Lagen für Zeichnungen. Jede lässt sich ein- und ausblenden. Wer sie anklickt, zeichnet darauf.

| Lage | Erlaubt | Fertigungsdaten |
|---|---|---|
| Bestückungsdruck oben/unten | Linie, Rechteck, Kreis, Fläche, Text, Grafik (SVG) | Legend-Datei der Seite, Text und Grafik unten gespiegelt |
| Lötstopp oben/unten | Rechteck, Kreis, Fläche (Öffnung) | Soldermask-Datei der Seite, als Öffnung |
| Lotpaste oben/unten | Rechteck, Kreis, Fläche | Paste-Datei der Seite |
| Mechanik | Linie, Rechteck, Kreis, Fläche, Text | eigene Datei `mechanical.gbr` (`OtherDrawing,Mechanical`), nur wenn etwas darauf ist |
| Dokumentation | Linie, Rechteck, Kreis, Fläche, Text | eigene Datei `documentation.gbr` (`OtherDrawing,Documentation`), nur wenn etwas darauf ist |
| Sperrfläche | Rechteck, Kreis, Fläche | keine; wirkt auf alle Kupferlagen |
| Kupfer oben/unten | Text, Grafik (SVG) | Kupferdatei der obersten bzw. untersten Lage, unten gespiegelt; auf Wunsch auch Öffnung in der Lötstoppdatei |

Die Unterseite gibt es erst ab zwei Kupferlagen. Zeichnungen lassen sich auswählen, verschieben, löschen und rückgängig machen wie Bahnen. Drehen und Spiegeln gelten nur für Bauteile.

Das Backend prüft jede Zeichnung (`PcbCommand::AddDrawing`):

- Breite, Radius und Schrifthöhe sind positiv und höchstens 100 mm.
- Linien haben mindestens zwei Punkte. Flächen sind gültige Polygone. Ein Rechteck hat Breite und Höhe.
- Text ist eine Zeile mit 1 bis 200 Zeichen, ohne Steuerzeichen. Er wird auf seinem Punkt zentriert und mit der Strichschrift der Fertigungsdaten geschrieben.
- Lötstopp, Lotpaste und Sperrfläche nehmen nur geschlossene Flächen an (`pcb.needsArea`). Eine Sperrfläche ist immer gefüllt.

Ein Kreis wird für Fertigung, DRC und Flächen als Polygon mit 36 Ecken gerechnet.

**Text-Werkzeug** (Stand 05.12.2026): Knopf „Text“ in der Werkzeugleiste oder Taste T. Er schreibt auf die gewählte Zeichnungslage, sonst auf den Bestückungsdruck oben. Texte lassen sich wie alle Zeichnungen markieren und verschieben.
- **Text bearbeiten** (06.12.2026): Ein Doppelklick mit dem Auswahlwerkzeug auf einen Text öffnet ihn mit Inhalt, Höhe und, im Kupfer, „Lötstopp öffnen“. Befehl `EditText { id, text, height, mask_open }`: dieselben Prüfungen wie beim Platzieren; Ort und Lage bleiben, die Strichbreite wächst und schrumpft mit der Höhe. Ein Rückgängig-Schritt. Kein Text mit dieser id: `pcb.unknownText`.

**Was ein Klick nimmt** (06.12.2026, `apps/desktop/src/pcb/pick.ts`): Kleines geht vor Großem – Vias, Leiterbahnen, dann Linien, Texte und Grafiken, dann Bauteile, dann der **Rand** von Kupferflächen, zuletzt das Innere gefüllter Zeichnungen und Sperrflächen. So lässt sich ein Text auf einer Kupferfläche greifen, ohne vorher das Text-Werkzeug zu wählen. Ist eine Zeichnungslage gewählt, kommen deren Zeichnungen zuerst. Liegen Flächenränder übereinander, kommt die Fläche der aktiven Lage zuerst, dann die kleinste, dann die neueste; so ist jede Fläche erreichbar und löschbar.

**Kupferflächen und Auswahlrechteck** (14.12.2026): Eine Kupferfläche wird nur an ihrem Rand gegriffen (5 Bildpunkte Toleranz, `zoneEdgeAt` in `geometry.ts`). Ein Klick ins Innere trifft nichts und zieht ein Auswahlrechteck auf, statt die Fläche zu verschieben. Das Rechteck nimmt Bauteile, Leiterbahnen, Durchkontaktierungen und Zeichnungen, **Kupferflächen nicht**, damit „alles markieren und löschen“ die Fläche stehen lässt. Unter „n Elemente ausgewählt“ stehen dafür Häkchen je Art mit der Zahl der markierten Elemente; sie erscheinen nach einem Rechteck oder bei mehreren markierten Elementen. Ein abgewähltes Häkchen nimmt diese Art aus der Auswahl, ein gesetztes holt sie aus dem letzten Rechteck dazu und gilt für die nächsten Rechtecke, solange der Editor offen ist. Nach dem Löschen von Leiterbahnen füllt die Fläche deren Platz sofort wieder, weil die Füllung bei jeder Ansicht neu berechnet wird (Test `deleting_tracks_fills_their_place_again_and_undo_takes_it_back`, `e2e/pcb.mjs`).

**Grafiken aus SVG** (Stand 05.12.2026): Bearbeiten → „Grafik einfügen …“, nur im Leiterplatteneditor. Im Dialog werden Datei, Seite (Bestückungsdruck oben oder unten) und Breite (0,5 bis 300 mm, Höhe im Seitenverhältnis) gewählt; danach hängt die Grafik an der Maus und ein Klick setzt sie ab.
- Umwandlung im Backend (`crates/tronic-pcb/src/graphic.rs`, Bibliothek `usvg`): Gefüllte Pfade nach ihrer Füllregel, Linien mit ihrer Strichbreite; alles wird zu einer Fläche vereinigt, Löcher bleiben Löcher. Farben, Bilder und nicht in Pfade umgewandelter Text entfallen. Bilder, auf die die SVG verweist, werden nie geladen.
- Grenzen: Datei höchstens 5 MB, höchstens 200 000 Eckpunkte. Fehler: `pcb.graphic.unreadable`, `.empty`, `.tooLarge`, `.invalidWidth`.
- Gespeichert wird die Grafik wie gesehen von oben als `DrawShape::Graphic` (Flächen mit Löchern). Auf der Unterseite wird sie, wie Text, in Ansicht und Gerber gespiegelt. Im Gerber ist jede Fläche eine Region mit Löchern.
- Das Backend nimmt Grafiken nur gefüllt und nur auf dem Bestückungsdruck oder dem Außenkupfer an (`pcb.invalidGraphic`).

**Text und Grafiken im Kupfer** (Stand 05.12.2026, Entscheidungen vom selben Tag): Auf den Zeichnungslagen „Kupfer oben“ und „Kupfer unten“ (nur Außenlagen, unten ab zwei Lagen) nimmt das Backend nur Text und Grafiken an; Linien und Flächen sind dort Leiterbahnen und Kupferflächen (`pcb.notOnCopper`). Beide haben kein Netz.
- Geometrie (`tronic_pcb::copper::copper_drawings`): Text als Striche der Strichschrift der Fertigungsdaten, Grafik als Flächen mit Löchern; unten gespiegelt wie auf dem Bestückungsdruck. DRC, Zonen, Router und Gerber benutzen dieselbe Geometrie.
- DRC: Jede Berührung mit Kupfer eines Netzes oder eines Pads ist ein Kurzschluss (`short`), zu wenig Abstand ein `clearance`-Fehler, beides einmal je Paar von Elementen. Kupfer, das ganz innerhalb einer Grafik liegt, ist ebenfalls ein Kurzschluss. Randabstand und Sperrflächen gelten wie für Bahnen. Text und Grafiken untereinander dürfen sich berühren.
- Kupferflächen halten den Mindestabstand ein und füllen auch die Löcher einer Grafik nicht. Der Autorouter legt keine Bahn auf der Lage der Zeichnung hinein oder zu nah heran und setzt kein Via hinein.
- Lötstopp: Standard ist bedeckt. Mit dem Häkchen „Lötstopp öffnen“ (Feld `mask_open` der Zeichnung) wird die Lötstoppdatei der Seite genau über der Form geöffnet.
- Eine Platine mit Kupfertext oder -grafik unten lässt sich nicht auf eine Lage umstellen (`pcb.layerInUse`).
- Nicht enthalten: Anzeige in der 3D-Ansicht und im STEP-Export; Kupfer-Zeichnungen auf Innenlagen; ein Netz für Grafiken (etwa ein GND-Logo in der GND-Fläche).

**Ausgeblendete Lagen** (Stand 05.12.2026): Was auf einer ausgeblendeten Lage liegt, wird weder gezeichnet noch durch Klick oder Rahmen markiert. Bauteile gehören zum Bestückungsdruck ihrer Seite: Ist er aus, sind Umriss, Referenz und Gehäuse des Bauteils unsichtbar und nicht markierbar. Pads folgen ihrer Kupferlage, durchkontaktierte Pads und Vias sind sichtbar, solange eine Kupferlage eingeblendet ist. Beim Ausblenden fallen betroffene Elemente aus der Markierung. So lassen sich etwa nur Bahnen markieren und löschen.

**Sperrflächen:** Kupferflächen füllen um sie herum, der Autorouter umgeht sie auf allen Lagen mit dem Mindestabstand (21.12.2026). Die DRC meldet Pads, Bahnen und Vias, die in einer Sperrfläche liegen oder sie schneiden, als Fehler (`keepout`). Reicht der Umriss einer Kupferfläche hinein, gibt es einen Hinweis (`keepout_zone`).

In der Projektdatei stehen die Zeichnungen optional unter `board.drawings`. Eine ältere Programmversion übergeht sie beim Lesen und verliert sie beim Speichern ([project-file-format.md](project-file-format.md)).

3D-Ansicht (06.12.2026): Text, Grafiken und Linien auf Bestückungsdruck und Kupfer erscheinen auf der Platinenoberfläche, Kupfer unter dem Lötstopp grünlich, mit offenem Lötstopp metallisch. Die Schrift ist dort, wie in der 2D-Ansicht, die Bildschirmschrift, nicht die Strichschrift der Fertigungsdaten.

Nicht enthalten: Zeichnungen im STEP-Export, Bemaßungen als eigener Typ (Dokumentation nutzt Linien und Text) und Sperrflächen nur für einzelne Lagen.

## Langlöcher und eigene Öffnungen (21.12.2026)

- **Langloch:** Ein Pad mit `slot` (`size` und `angle` in Tausendstelgrad im Uhrzeigersinn) hat statt der runden Bohrung ein Langloch. `drill` ist immer die Breite. DRC (Restring, Bohrabstand, Rand), Kupferflächen, Autorouter, STEP-Export, 2D-, 3D- und Gerber-Ansicht rechnen mit der ganzen Länge.
- In den Bohrdaten steht ein Langloch als `G85`-Schlitz unter dem Werkzeug seiner Breite. Der Leser für die Gegenprüfung versteht `G85`.
- **Öffnungen:** `openings` eines Footprints öffnen Lotpaste (`paste`) oder Lötstopp (`mask`) ohne Kupfer, je mit Lage, Größe, Form, Winkel und `back` für die andere Seite. Sie gehen genau in der angegebenen Größe in die Paste- und Soldermask-Datei, ohne Zugabe.
- Der Leiterplatteneditor zeichnet Öffnungen als dünne Umrisse, wenn die Lage eingeblendet ist; der Footprinteditor zeigt sie gestrichelt.
- Eine ältere Programmversion übergeht beide Angaben beim Lesen und verliert sie beim Speichern; sie bohrt dann rund mit der Breite.

## Abgleich mit dem Schaltplan

Ein Bauteil der Leiterplatte merkt sich unter `source` die Kennung seines Bauteils im Schaltplan (21.12.2026). „Aus Schaltplan aktualisieren“ sucht zuerst danach, dann nach der Referenz. Ein umbenanntes Bauteil behält deshalb Platz, Seite und Bahnen.

## Kupferflächen

Eine Fläche gehört zu einem Netz und einer Lage. Die Füllung ist berechnet, nicht gespeichert: Flächenumriss, geschnitten mit dem Platinenumriss abzüglich Randabstand, minus allem Kupfer anderer Netze samt Abstand. Inseln ohne Verbindung zum eigenen Netz entfallen. Flächen werden nach Erstellungsreihenfolge gefüllt, spätere weichen früheren aus. **Wärmebrücken gibt es noch nicht**, Pads sind vollflächig angebunden, was das Löten erschweren kann.

## DRC

| Code | Stufe | Anforderung aus J5 |
|---|---|---|
| `short`: Kupfer verschiedener Netze berührt sich | Fehler | Kurzschlüsse |
| `clearance`: Abstand zu klein | Fehler | Leiterbahnabstände, Kupferabstände |
| `track_width`: Breite unter Minimum | Fehler | Leiterbahnbreiten |
| `unconnected`: Netz nicht vollständig verbunden | Fehler | Nicht verbundene Netze |
| `via_drill`, `pad_drill`, `drill_too_large`, `annular_ring`, `hole_spacing` | Fehler | Bohrungen |
| `board_edge`: Kupfer oder Bohrung zu nah am Rand | Fehler | Platinenrand |
| `outline_missing`, `outline_invalid` | Fehler | Platinenrand |
| `outside_board`: Bauteil außerhalb des Umrisses | Fehler | Platinenrand |
| `component_overlap`: Bauteilflächen überlappen | Fehler | Bauteilüberlappungen |
| `invalid_layer`: Kupfer auf nicht vorhandener Lage | Fehler | Fertigungsgrenzen |
| `unknown_net`: Kupfer mit Netz, das kein Pad hat | Warnung | Nicht verbundene Netze |

Die Fertigungsgrenzen sind die Werte in den Designregeln. **Ohne Fertigerprofil sind sie Voreinstellungen und nicht mit einem Fertiger abgestimmt.** Ein Fertigerprofil (`docs/specs/next-version.md`, N2) setzt sie auf die veröffentlichten Grenzen eines Fertigers; maßgeblich bleiben dessen eigene Angaben. Für Vias gibt es eigene Mindestwerte für Bohrung und Restring (`min_via_drill`, `min_via_annular_ring`); fehlen sie, gelten die allgemeinen.

## Fertigungsdaten

| Datei | Format |
|---|---|
| Kupfer je Lage, Lötstopp, Bestückungsdruck, Lotpaste, Umriss | Gerber RS-274X mit X2-Attributen, mm, 4.6 |
| Durchkontaktierte und nicht durchkontaktierte Bohrungen | Excellon, mm |
| Bestückliste und Pick-and-Place | CSV |

Lötstopp: Pads erhalten eine Öffnung mit Maskenrand, Vias bleiben abgedeckt. Ein SMD-Pad kann auf der Gegenseite seines Bauteils liegen (`back`, etwa die Rückseite einer Steckkarte); Lötstopp und Lotpaste folgen dann der Seite des Pads. Pads mit `paste: false` (Steckkontakte) bekommen keine Lotpaste. Flächen mit Löchern werden als dunkle Region mit klarer Region geschrieben, größte Fläche zuerst.

Die Ausgabe startet über die Schaltfläche der Leiterplatte oder **Werkzeuge > Fertigungsdaten exportieren …**. Ein Dialog fragt nach dem Format:

| Format | Ergebnis | Angeboten |
|---|---|---|
| ZIP-Archiv (Voreinstellung) | `<Projekt>-gerber.zip` mit allen Dateien, Deflate | überall |
| tar.gz-Archiv | `<Projekt>-gerber.tar.gz`, POSIX ustar mit gzip | macOS und Linux |
| Einzelne Dateien | jede Datei im gewählten Ordner | überall |

Das zuletzt gewählte Format wird je Rechner gemerkt. ZIP und tar.gz schreibt TronicCAD selbst, ohne zusätzliche Bibliothek.

Ein unabhängiger Parser prüft die Dateien (`scripts/verify_gerber.py`). **Ein Fertiger hat sie noch nicht gesehen.**

## Noch nicht enthalten

Differenzielle Leitungen und Impedanzkontrolle ([docs/specs/high-speed.md](high-speed.md)) sind spezifiziert, aber nicht gebaut. Die Oberfläche bietet sie nicht an. Der Autorouter hat eine eigene Spezifikation ([docs/specs/autorouter.md](autorouter.md)).
