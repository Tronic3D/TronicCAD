# Bekannte Probleme

### Nicht verifiziert

- macOS: nur die Rust-Tests liefen in der CI, der Starttest noch nie (siehe unten).
- Der echte Ablauf im nativen Dateidialog wurde nicht bis zur Dateiauswahl automatisiert getestet.
- Netzlaufwerke und NAS wurden nicht getestet.

- Behoben am 21.12.2026: Nach mehreren Sprachwechseln hintereinander sprang die Oberfläche auf eine frühere Sprache zurück (zuerst gesehen im CI-Lauf vom 15.11.2026). Der Startvorgang lief nach jedem Wechsel noch einmal und las dabei die alte Einstellung; er öffnete auch die Liste der Wiederherstellung erneut.


### Beim Überarbeiten älterer Projekte gefunden (18.12.2026)

- Behoben am 18.12.2026: Die Vorlagen Pi-HAT und Pico-Träger schlossen in jedem neuen Projekt benachbarte Eckpins kurz, beim Pi unter anderem 3V3 und 5V. Projekte, die vorher aus diesen Vorlagen entstanden sind, behalten den Fehler: Anschlüsse an den Ecken des Steckers von Hand prüfen oder das Projekt neu anlegen.
- Behoben am 21.12.2026: Zwei Symbole `PWR_FLAG` verbanden ihre Netze miteinander. Das Symbol sagt jetzt nur noch, dass sein Netz versorgt ist.
- In 2815 von 15014 verglichenen Footprints der Basisbibliothek fehlen Pads: Bei mehreren Pads gleicher Nummer blieb nur das größte erhalten. Behoben am 19.12.2026 mit der neu umgewandelten Bibliothek, auch in den Beispielen des Setups. Bestehende Projekte behalten die Footprints, die in ihnen gespeichert sind.
- Behoben am 21.12.2026: Beim Tauschen von Symbolen bleiben integrierte Schaltungen aufrecht. Nur wo die Verbindungen sonst nicht zu halten sind, wird gedreht.

### Pad-Formen und Bibliotheksformat (18.12.2026)

- Behoben am 21.12.2026: Langlöcher werden mit ihrer ganzen Länge gebohrt (Excellon `G85`), geprüft, umfahren und gezeigt. Bestehende Projekte behalten ihre runden Bohrungen, bis „Bibliotheksteile aktualisieren“ oder „Bauform tauschen“ den Footprint erneuert. Nicht jeder Fertiger nimmt `G85`; die Bohrdaten dort vor der Bestellung ansehen.
- Behoben am 21.12.2026: Eigene Öffnungen eines Footprints in Lotpaste und Lötstopp, z. B. die geteilte Paste unter einem QFN, stehen in den Fertigungsdaten. Der Footprinteditor zeigt und behält sie, bearbeiten lassen sie sich dort nicht. Nennt das Original für die Wärmefläche selbst keine Paste und auch keine Öffnungen, bekommt sie keine.
- Der direkte Import einzelner Footprints und Leiterplatten übernimmt zusammengesetzte Pads weiterhin nur mit ihrer Grundform und meldet das. Vollständig sind sie über die umgewandelte Bibliothek.
- Der Footprinteditor zeigt weitere Flächen eines Pads, bearbeiten lassen sie sich dort nicht.

### Bibliothek als Download (20.12.2026)

- In Betrieb seit 20.12.2026 (Fassung 1). Live gegen GitHub geprüft nur unter Windows, nicht unter Linux oder macOS. Programme ohne eingebaute Adresse (alle Fassungen bis 0.3.0 und die Prüf-Setups vor dem 20.12.2026) suchen nicht.
- Nach dem ersten Download liegt die Bibliothek unter Windows zweimal auf der Festplatte, je rund 1 GB: Der Programmordner wird nicht verändert.
- Der freie Platz wird vor dem Laden nicht geprüft. Ist die Platte voll, bricht das Laden ab, und die bisherige Bibliothek bleibt in Gebrauch.
- Antwortet der Server mitten im Laden nicht mehr, wirkt „Anhalten“ erst nach dessen Wartezeit.

### Datenblätter zuordnen (20.12.2026)

- Eine gescannte erste Seite ohne Text wird nicht erkannt; dann zählt nur der Dateiname.
- Das Zuordnen in einer Bibliothek hat kein Rückgängig. Das Feld lässt sich im Symboleditor leeren.
- Ältere Versionen öffnen ein Datenblatt nicht, dessen Verknüpfung als `datasheets/<Datei>` gespeichert ist.
- Behoben am 20.12.2026: In den Einstellungen konnte eine Bibliotheksquelle auf „Wird eingelesen …“ stehen bleiben, obwohl sie fertig gelesen war. Gefunden in einem Lauf von `e2e/kicad.mjs` unter Last.

### Bibliotheksteile aktualisieren (20.12.2026)

- Schaltplan und Leiterplatte haben getrennte Verläufe: Wer Symbole und Footprints zusammen aktualisiert, macht sie in zwei Schritten rückgängig, je einem im Schaltplan und auf der Leiterplatte.
- Speichert der Symboleditor ein eigenes Symbol, das das offene Projekt nutzt, übernimmt das Projekt es wie bisher sofort, ohne die Vorschau. Footprints übernimmt es erst mit „Bibliotheksteile aktualisieren“.
- Ein Symbol, bei dem zwei Pins dieselbe Nummer haben, lässt sich nicht aktualisieren; die Liste nennt es als nicht möglich.

### Bauteilsuche beim ersten Start (19.12.2026)

- Wer suchte, bevor die TronicCAD-Bibliothek eingelesen war, sah „Keine passenden Bauteile“, bis der Suchtext geändert wurde. Behoben: Solange die Bibliothek gelesen wird, steht das da, danach wird von selbst erneut gesucht. Das gilt auch für die Vorlagensuche im Symboleditor.

### Füllung der Symbole (19.12.2026)

- Grundkörper, die im Original nur getönt sind (Verstärker, Gatter), waren voll hell gefüllt und verdeckten Pinnamen und Texte. Behoben im Wandler und im direkten Import; die Bibliothek ist neu umgewandelt, die Beispiele des Setups sind neu erzeugt. Bestehende Projekte behalten die Symbole, die in ihnen gespeichert sind.

### Mehrteilige Symbole (19.12.2026)

- Beim Import fremder Schaltpläne bleiben die Teile seit 21.12.2026 einzeln an ihrem Platz. Ausnahme: Steht ein Teil doppelt oder ist eines mit einer geänderten Kopie des Symbols gezeichnet, fasst der KiCad-Import das Bauteil wie bisher neben dem Blatt zusammen; der EasyEDA-Import lässt die Teile dann eigene Bauteile. Der Bericht nennt beides. Früher importierte Projekte behalten das breite Symbol.
- Beim Entflechten werden gleichartige Teile nicht automatisch getauscht (geplant); im Schaltplan geht der Tausch von Hand.
- Die Simulation rechnet nur einzelne Verstärker; Bauteile mit mehreren Verstärkern nennt sie als nicht unterstützt.
- Eine ältere Programmversion zeichnet an jeder Stelle eines Teils das ganze Symbol und verliert die Angabe beim Speichern.

### Beispielprojekte (18.12.2026)

- Die USB-B-Buchse der Uno-kompatiblen Platine hat kein 3D-Modell; die Bibliothek enthält für `USB_B_OST_USB-B1HSxx_Horizontal` keines. Die 3D-Ansicht zeigt dort nur die Pads.
- Die Bauformen der Uno-kompatiblen Platine folgen der TronicCAD-Bibliothek und weichen teils vom Original ab (Sicherung 1206 statt 1812). Vor einer Fertigung sind Strombelastbarkeit und Bauteile von einer Person zu prüfen.
- Die Beispiele werden von einem Erzeuger gebaut und gespeichert; die Platzierung ist von Hand festgelegt, die Leiterbahnen kommen vom Autorouter. Sie sind ERC- und DRC-sauber, aber nicht von einer Person als Layout abgenommen.

### Auftrag vom 14.12.2026

- Ordner `updates/backups` aus 0.2.0 und 0.3.0 bleiben im Datenordner liegen; TronicCAD legt keine neuen an und löscht die alten nicht, weil darin Projektdateien liegen können. Sie lassen sich von Hand löschen.
- Nach einem Update gibt es keinen Weg mehr zurück zur vorherigen Version aus dem Programm; dafür das Setup der älteren Version von der Release-Seite installieren. Scheitert der Start der neuen Version, legt TronicCAD die alte weiterhin selbst zurück.
- „Fehler melden“ braucht ein GitHub-Konto und schickt die Meldung öffentlich. Ein eigener Tracker auf troniccad.de ist geplant.
- „Fehler melden“ nimmt nur Fehlermeldungen mit, die als Fehlerdialog erschienen sind, nicht die, die ein Editor nur in seiner Leiste zeigt.
- Eine Kupferfläche ist nur an ihrem Rand greifbar. Liegt der Rand unter einer Leiterbahn oder einem Bauteil, gewinnen diese; dann hilft das Ausblenden der anderen Lage oder ein Auswahlrechteck mit dem Häkchen „Kupferflächen“.

### Release 0.3.0 (13.12.2026)

- **Update von 0.2.0 zerstörte die Installation (behoben am 13.12.2026).** Das erste Manifest von 0.3.0 bot das Setup statt der Programmdatei an. Der Updater legte das Setup an die Stelle von `troniccad.exe`; danach fehlte die Programmdatei, und das Zurücklegen scheiterte mit „Datei nicht gefunden“. Das Manifest ist ersetzt (Folge 3, mit der Programmdatei). Wer es vorher versucht hat: TronicCAD schließen und im Programmordner `%LOCALAPPDATA%\TronicCAD` die Datei `troniccad.previous` als `troniccad.exe` kopieren, oder das Setup 0.3.0 installieren. Seit diesem Fix verweigert `tronic-release` Installer, und das Zurücklegen gelingt auch, wenn die fehlgeschlagene Datei schon fehlt (ab der nächsten Version; 0.2.0 und 0.3.0 haben den alten Stand).
- Nach einem erfolgreichen Update bleibt in 0.2.0 und 0.3.0 die heruntergeladene Datei `updates/update-<version>.bin` (rund 52 MB) im Datenordner liegen. Ab der nächsten Version löscht das Programm beim Start alle Update-Dateien für die laufende oder eine ältere Version, auch solche, die schon länger liegen. Geprüft am 13.12.2026 beim Update von 0.2.0 auf 0.3.0, das danach mit Version 0.3.0 lief.
- Die Meldung „Diese Version ließ sich hier schon einmal nicht starten“ behauptete in 0.2.0 und 0.3.0 zusätzlich, der vorherige Stand sei wiederhergestellt – auch wenn das Zurücklegen gescheitert war. Ab der nächsten Version entfällt der Satz.

### Release 0.2.0 (10.12.2026)

- Das macOS-Paket ist weder signiert noch notarisiert. macOS blockiert den ersten Start; er gelingt über Rechtsklick → Öffnen oder die Systemeinstellungen → Datenschutz & Sicherheit.
- Das Windows-Setup ist nicht codesigniert; SmartScreen warnt beim ersten Start.
- Installieren aus dem Programm nur unter Windows. macOS und Linux suchen seit 0.3.0 ebenfalls nach Updates und melden sie im Knopf oben rechts; installiert wird dort von Hand mit dem Paket von der Release-Seite. Die Suche unter macOS und Linux ist noch nicht auf einem echten Mac oder Linux-Rechner geprüft.
- Kein AppImage, solange die LGPL-Pflichten für das enthaltene WebKitGTK nicht geklärt sind; Linux nur als `.deb`.
- macOS- und Linux-Pakete wurden nur gebaut, nicht auf echten Rechnern gestartet.
- Ein beim Öffnen angepasstes Projekt kann eine ältere TronicCAD-Version womöglich nicht mehr öffnen; die `.bak` daneben bleibt für sie lesbar.
- Die Startseite sucht Projekte nur im Projektordner und eine Ebene darunter.

### Symboleditor, Footprinteditor und Zuweisung (10.12.2026)

- Programme vor 0.4.0 zeigen die neuen Pad-Formen als Rechteck oder Langloch ohne Winkel. Abgeschrägte Ecken einzelner Pads bleiben beim direkten Import Rechtecke und werden als Änderung genannt.
- Footprinteditor: Zusammengesetzte Pads und eigene Öffnungen lassen sich nur ansehen, nicht zeichnen. Keine Textrahmen, Bézierkurven, Maßlinien und Sperrzonen.
- Der Symboleditor zeigt keinen Hinweis mehr, dass ein Symbol aus einem geprüften KI-Vorschlag stammt; die Herkunft steht weiter in der Datei.
- Ein Symbol lässt sich ohne Rückfrage aus der Bibliothek löschen; Projekte behalten ihre Kopie.
- Die Zuweisung listet KiCad-Footprints ohne Bauteilgruppe, weil sie erst beim Laden gelesen werden.
- Die Oberfläche wurde nur unter Windows bei 1280 × 800 geprüft.

### Leiterplatte, Bibliothek, Router und Schriftfeld (06.12.2026)

- Behoben am 21.12.2026: Wird die Referenz eines Bauteils im Schaltplan geändert, behält es bei „Aus Schaltplan aktualisieren“ seinen Platz. In Projekten, die davor zuletzt abgeglichen wurden, gilt das erst nach einem weiteren Abgleich.
- Der Autorouter rechnet die fünf Strategien gleichzeitig. Das belastet alle Prozessorkerne stärker als vorher; das Zeitlimit von 120 Sekunden gilt je Strategie, nicht zusammen.
- Die Strategien unterscheiden sich in Kosten, Vorzugsrichtung und Reihenfolge. Auf einfachen Platinen ergeben mehrere dasselbe; dann erscheinen weniger als fünf Vorschläge.
- Projekte mit dem bisherigen Schriftfeld (180 × 40 mm) behalten es, bis im Dialog „Zeichnungsrahmen“ die Vorlage „ISO 7200“ erneut gewählt wird. Ein in den Einstellungen gespeicherter Rahmen für neue Projekte behält ebenfalls die alte Vorlage, bis er dort neu gewählt wird.
- Die Gruppen der Bibliothek folgen dem Kennbuchstaben, den das Symbol mitbringt. Einige mitgelieferte Symbole haben Kennbuchstaben, die in der Vorlagenliste anders belegt sind (z. B. Lampen unter L, Thermistoren unter TH statt RT).
- Das Setup frischt das Desktop-Symbol nach dem Installieren auf (Verknüpfung neu, Symbol-Zwischenspeicher von Windows). Ob Windows das alte Bild danach sofort ersetzt, wurde nicht auf einem zweiten Rechner geprüft.

### Snippets, Grafiken und Lagen (05.12.2026)

- Text und Grafiken im Kupfer erscheinen seit 06.12.2026 in der 3D-Ansicht, aber nicht im STEP-Export. Es gibt sie nur auf den Außenlagen und ohne Netz.
- Im Leiterplatteneditor wird Text mit der Bildschirmschrift gezeigt, in den Fertigungsdaten mit der Strichschrift. Bei Kupfertext prüft die DRC die Strichschrift; knapp gesetzter Text kann auf dem Bildschirm also etwas anders aussehen als das, was geprüft und gefertigt wird. Die Gerber-Ansicht zeigt die echte Form.
- Behoben am 21.12.2026: Der Autorouter führte Bahnen durch Sperrflächen; erst die DRC meldete es. Jetzt umgeht er sie auf allen Lagen.
- Ein Projekt mit SVG-Grafik oder Kupfer-Zeichnung lässt sich mit einer TronicCAD-Version vor dem 05.12.2026 nicht öffnen (unbekannte Zeichnungsform bzw. -lage). Die Formatversion wurde nicht erhöht.
- Aus SVG-Dateien kommen nur Pfade und Linien. Text muss vorher in Pfade umgewandelt sein (z. B. Inkscape: Pfad → Objekt in Pfad umwandeln), Rasterbilder entfallen.
- Ein Snippet lässt sich nicht drehen oder spiegeln, solange es an der Maus hängt; nach dem Absetzen ist es markiert und kann mit R/M gedreht werden. Snippets gibt es nur im Schaltplan.
- Snippets und Grafik-Einfügen sind durch Komponenten- und Backend-Tests abgedeckt, nicht durch einen End-to-End-Test im gebauten Programm.

### Design, Raster und Rahmen (04.12.2026)

- Die Schrift Inter der Webseite ist nicht mitgeliefert; das Programm bleibt bei Segoe UI. (Das Programm- und Setup-Symbol ist seit 05.12.2026 das Logo von troniccad.de.)
- Im Schaltplan gibt es keine Rasterauswahl in der Werkzeugleiste, nur in den Einstellungen. Auf einem Raster, auf dem die Pins (50 mil) nicht liegen, rasten neue Leitungen auf Pins in der Nähe ein (halbe Rasterweite). **Bestehende Zeichnungen werden nicht geändert:** Leitungen, die vorher knapp neben einem Pin endeten, meldet der ERC als „Leitungsende liegt … neben einem Pin“; sie sind von Hand auf den Pin zu ziehen. Beim Verschieben von Bauteilen rasten Leitungen nicht nach.
- Das Datum eines neuen Rahmens kommt aus der Oberfläche (lokale Zeit); fehlt es, nimmt das Programm das Datum in UTC.
- Der Vermerk „Erstellt mit TronicCAD“ kann in eigenen Vorlagen von anderen Texten oder Linien überdeckt werden; das Programm prüft das nicht.

### Updates, Handbuch und Release-Seite (04.12.2026)

- Die Update-Schnittstelle der Webseite (`/api/v1/update`) wird vom Programm nicht genutzt (Schlüssel liegt auf dem Server).
- Handbuch: Videos gibt es noch nicht. Das Kapitel „Erste Schritte“ zeigt Bilder des Beispiels NE555, nicht jedes Zwischenergebnis.
- Das Menü der Webansicht ist außerhalb von Textfeldern abgeschaltet; damit fehlt dort auch „Kopieren“ für markierten Text (z. B. im Handbuch). Strg+C funktioniert weiterhin.

### Teilen: Einschränkungen

- Die Gegenseite fehlt: Die Webseite troniccad.de bietet die Schnittstelle noch nicht an. Voreingestellt ist ein Platzhalter, Teilen ist ab Werk aus. Geprüft ist das Programm gegen einen Testserver auf diesem Rechner.
- Geteilt werden einzelne Bauteile, keine ganzen Bibliotheken. Ob ein 3D-Modell selbst erstellt ist, kann das Programm nicht prüfen; es verlässt sich auf die Bestätigung des Nutzers.
- Angenommene Teile übernimmt das Werkzeug `tronic-accept` in den Quellordner der Bibliothek; zu den Nutzern kommen sie mit der nächsten Fassung der Bibliothek. Erprobt nur mit Testeinreichungen.

### Schaltplan: Einschränkungen und fehlende Funktionen

- **Zeichnungsrahmen:** ANSI- und ARCH-Rahmen (Ränder 0,5 in, Felder wie ISO) sind nicht gegen ASME Y14.1 geprüft. Die Breite der ISO-7200-Vorlage (180 mm) ist eine eigene Wahl, die Norm nennt keine. Rahmen gibt es nur im Schaltplan, nicht für die Leiterplatte. Das PDF hat Lesezeichen je Blatt, keine je Bauteil und keine Links zwischen Blättern. Echtes Drucken wird automatisch nicht geprüft; der Test ersetzt den Systemdialog. Auf dem Bildschirm und im Druck gelten Systemschriften, im PDF Noto Sans, daher können Textbreiten leicht abweichen.

- **Pinbelegungen sind nicht gegen Datenblätter geprüft.** Die Oberfläche weist bei jedem Bauteil darauf hin. Vor einer Fertigung muss das jemand prüfen.
- Die eingebauten Bauteile bringen keinen Hersteller und keine Teilenummer mit. Beides wird je Bauteil in der Stückliste eingetragen.
- Ein Block kann nur einmal verwendet werden. Mehrfachinstanzen mit pfadabhängigen Referenzen fehlen.
- Verschobene Referenzen und Werte kehren beim Drehen oder Spiegeln eines Bauteils an ihren Standardplatz zurück; sie drehen nicht mit. Auf der Leiterplatte lässt sich nur die Referenz verschieben, der Wert steht dort nicht im Bestückungsdruck.
- Ohne Maßtabelle zeigt das 3D-Schaubild der Prüfliste einen Körper aus den Pads mit typischer Höhe. Mit Tabelle entstehen Footprint und Modell aus den Maßen ([package-dimensions.md](../docs/specs/package-dimensions.md)).
- Maßtabellen: Gelesen werden nur Tabellen mit Textzeichen und einer Kopfzeile MIN/MAX. Gezeichnete Bemaßungen ohne Tabelle, Bilder und Schriften ohne Zeichenzuordnung (im Microchip-Datenblatt etwa die TQFP-Seite) geben nichts. J-Lead (PLCC, SOJ) und Gehäuse ohne Norm werden nicht berechnet, QFP nur quadratisch. SOT, DFN und BGA kommen nicht über die Prüfliste, weil der Pinbild-Leser nur zwei- und vierseitige Zeichnungen erkennt. Die Maße werden nicht im Footprint gespeichert. „Im Designer bearbeiten“ übernimmt die Maßtabelle nicht. Die DIP-Bohrung folgt einer Faustregel, nicht IPC-7351.
- Blöcke lassen sich verschieben und löschen, aber nicht drehen, spiegeln, kopieren oder in der Größe ändern.
- Leitungen lassen sich nicht an einem Segment ziehen, beim Verschieben entstehen neue Winkelstücke.
- Drucken geht nur über den PDF-Export. ERC-Regeln lassen sich nicht einzeln abschalten.
- Versorgungseingänge hinter einem Widerstand brauchen ein eigenes Versorgungssymbol, sonst meldet der ERC eine fehlende Versorgung.
- Herkunftsangaben der Symbole erscheinen in der Oberfläche auf Englisch, weil sie als Datensatz gespeichert sind. Bezeichnungen wie „Conn 1x02“ oder „AND 2“ sind nicht übersetzt.
- Der Rückgängig-Verlauf gilt nur bis zum Schließen des Projekts und umfasst keine Projektmetadaten.
- Teile aus Bibliotheksquellen wie KiCad findet man nur über die Suche, ab zwei Zeichen. Nach Bibliotheken durchblättern lassen sie sich nicht. Ihre Treffer stehen unter denen der eingebauten Teile.
- **Nicht jedes KiCad-Teil bekommt einen Footprint.** Von 22.704 nutzbaren Symbolen aus KiCad 10 bekommen 20.660 beim Platzieren einen. 785 der übrigen haben laut KiCad passende Footprints, deren Pad-Nummern aber nicht zu den Pin-Nummern passen. Das sind vor allem geschirmte Steckverbinder und Steckverbinder mit Befestigungsstift. Sie stehen in den Eigenschaften zur Auswahl, mit dem Zusatz „Pads weichen ab“. Den übrigen 1.259 nennt KiCad keinen Footprint, der dort vorhanden ist.
- **KiCad-3D-Modelle kommen nicht alle.** Ein KiCad-Footprint bringt sein STEP-Modell beim Abgleich mit der Leiterplatte mit. Für Footprints, die schon ohne Modell auf der Platine liegen, holt „KiCad-Modelle laden“ es nach (ADR 0002). Etwa 4 % der Modelle liest die STEP-Bibliothek falsch. Bis zum Laden erscheint das Teil nur als Footprint.

- **Fremde Meldungen werden nur im Fehlerdialog übersetzt.** Meldungen, die direkt in einem Bereich stehen, etwa im KI-Assistenten oder in den Cloud-Einstellungen, bleiben im Original. Ohne eingestellten KI-Anbieter wird nichts übersetzt.
- **Ein vorgeschlagener Footprint ist eine Wahl, keine Vorgabe des Bauteils.** Wo KiCad mehrere Footprints zulässt, etwa DIP-14 oder SO-14 für ein 7400, nimmt TronicCAD die schlichte Grundform nach dem ersten passenden Filter. Bei Chip-Bauteilen ist das 0805, bei Steckverbindern die stehende Stiftleiste im Raster 2,54 mm. Ob das zum Entwurf passt, entscheidet der Anwender in den Eigenschaften. Bereits platzierte Teile behalten ihren bisherigen Eintrag.
- **Teile ohne Pins oder Pads sind nicht nutzbar.** Aus den KiCad-10-Bibliotheken betrifft das 207 Symbole und 238 Footprints, vor allem Logos, Maßstäbe, Kühlkörper-Umrisse und Nutzentrenner. Sie werden gelesen und als „nicht nutzbar“ gezählt, lassen sich aber weder platzieren noch auf der Leiterplatte verwenden. Dafür müsste die Leiterplatte Footprints ohne elektrische Anschlüsse kennen.

### Team: Einschränkungen und fehlende Funktionen

- **Kein Mailversand.** Einladungscodes werden von Hand weitergegeben, ein vergessenes Passwort lässt sich nicht zurücksetzen.
- **Keine Echtzeit-Zusammenarbeit im selben Bereich.** Zwei Personen im selben Bereich ergeben einen Konflikt, der von Hand entschieden wird. Der Auftrag sieht das erst später vor.
- **Sperren wirken erst beim Synchronisieren.** Die Editoren bleiben bedienbar. Wer einen gesperrten Bereich bearbeitet, erfährt das spät, und die Arbeit muss warten, bis die Sperre endet.
- Projektrollen, die eine Teamrolle für ein Projekt ersetzen, lassen sich nur über die Schnittstelle setzen. Bereiche für Mitarbeiter gehen in der Oberfläche.
- **Abweichungen zwischen Schaltplan und Leiterplatte werden gemeldet, nicht verhindert.** Zusammengeführte Stände können sich unterscheiden, bis jemand den Abgleich ausführt. Eine Prüfung, ob etwa eine Bauteilhöhe aus der Mechanik noch zur Platzierung passt, läuft erst in der 3D-Ansicht.
- Der Live-Status zählt nur, solange das Team-Modul offen ist, und der Bereich wird von Hand gewählt. Benachrichtigungen erscheinen nur dort.
- Kommentare hängen nicht an Grafikelementen, nur an einem frei eingegebenen Bauteilnamen.
- Fehlgeschlagene Anmeldungen und alle anderen Ereignisse landen in einer gemeinsamen Hash-Kette, die für jeden Eintrag gesperrt wird. Bei hoher Last begrenzt das den Durchsatz. Die Überprüfung liest die ganze Kette.
- Das Audit-Protokoll zeigt höchstens die letzten 2000 Einträge je Team und lässt sich in der Oberfläche nicht exportieren. Einträge außerhalb von Teams sind dort nicht sichtbar.
- Der Speicher von Teamprojekten zählt beim Konto, das sie angelegt hat.
- Kopiert ein Team ein Projekt aus einem bestehenden Team, bleibt die alte Zuordnung bestehen.

### Erweiterungen: Einschränkungen

- Erweiterungen laufen nicht abgeschottet und mit den Rechten der angemeldeten Person.
- Sie können das Projekt nicht ändern und keine eigene Oberfläche in die Anwendung bringen. Es gibt keinen Katalog und keine Signaturen.
- Nur unter Windows geprüft.

### Veröffentlichung: Einschränkungen und fehlende Funktionen

- **Keine Freigabe.** Stand je Kriterium: docs/RELEASE_READINESS.md.
- **macOS nie gestartet.** Unter macOS liefen in der CI nur die Rust-Tests. Der Starttest `e2e/macos.mjs` ist eingerichtet (App-Bundle bauen, 20 Sekunden ohne Absturz, Datenordner angelegt), lief aber noch nie, weil macOS nur von Hand gestartet wird. WKWebView bietet keine Schnittstelle zur Fernsteuerung, deshalb gibt es keinen Bedientest. Ein verteilbares, signiertes und notarisiertes macOS-Paket gibt es nicht.
- **Unter Linux nur ein Teil bedient.** `e2e/linux.mjs` bedient das Debian-Paket über WebDriver: Start, vier Sprachen, Projekt anlegen, Schaltplan, Leiterplatte, 3D-Ansicht, Archivieren und Wiederherstellen. Die übrigen Windows-Tests (Editieren, Fertigung, Simulation, KI, Cloud) laufen unter Linux nicht.
- **Pakete sind nicht signiert.** Windows warnt beim Installer und beim Programm.
- Das AppImage darf nicht ausgeliefert werden, solange die LGPL-Pflichten für WebKitGTK nicht geklärt sind.
- Das Handbuch ist knapp und zeigt nicht jeden Schritt. Kein Muttersprachler hat die Übersetzungen geprüft.
- Kein besetzter Support und keine Kontaktadresse. Die Website ist nicht veröffentlicht und hat kein Impressum.
- Beim Deinstallieren bleiben Einstellungen und Sicherungen im Datenordner. Das ist für einen Neuanfang gedacht, aber zu entscheiden, ob man sie mit einem Klick löschen können soll.

### Updates und Sicherheit: Einschränkungen und fehlende Funktionen

- **Kein externer Penetrationstest und keine fachliche CRA-Prüfung.** Es gibt nur Eigenprüfungen und Vorarbeiten.
- **Installation nur unter Windows.** macOS und Linux finden Updates, installieren aber nicht.
- Updates kommen seit 0.2.0 von GitHub Releases. Das Update von 0.2.0 auf 0.3.0 lief unter Windows aus dem Programm heraus; unter macOS und Linux ist nur die Suche in der CI geprüft.
- Der Release-Schlüssel ist eine Datei, kein Hardware-Schlüssel. Ein bekannt gewordener Schlüssel lässt sich nicht sperren, nur durch ein Update ablösen.
- Keine Windows-Codesignatur.
- Installiert wird nur nach einem Klick. Ob das den CRA erfüllt, ist offen.
- Nach einem Update wird das Programm zurückgenommen, nicht die Daten. Wie eine ältere Fassung neuere Daten behandelt, ist ungeprüft.
- Keine Fuzz-Tests der Parser. Die Stückliste `sbom.cdx.json` erfasst die Dienste nicht.
- Entstanden aus der CRA-Vorarbeit: öffentliche Meldeadresse, Ablauf für Meldepflichten, Unterstützungszeitraum, Archiv alter Sicherheitsupdates fehlen.

### Selbsthosting: Einschränkungen

- **Geprüft nur auf einem frischen Ubuntu 26.04 in WSL 2**, nicht auf echter Hardware, nicht auf anderen Distributionen.
- Der Docker-Weg prüft nach der Installation nur Anmeldung, geschlossene Registrierung, Objekte, Neustart und Wiederherstellung. Team, Sperren und Zusammenführen prüft nur der Weg ohne Docker, mit demselben Programm.
- Ein Wechsel auf eine neuere Fassung des Dienstes ist nicht geprüft, weil es erst eine gibt.
- Keine fertigen Programmpakete oder Abbilder: Der Dienst wird beim Installieren gebaut, was Internet und einige Minuten braucht.
- Betrieb über Wochen und mehrere Rechner sind nicht geprüft.

### Cloud: Einschränkungen und fehlende Funktionen

- **Es gibt keinen laufenden TronicCAD-Clouddienst.** Das Programm läuft nur lokal zum Testen. Betriebsmodell, Kosten, Hosting und DSGVO-Unterlagen fehlen.
- **Horizontale Skalierung ist nicht nachgewiesen.** Auf einem Rechner stieg der Durchsatz mit mehr Instanzen nicht (reports/PERFORMANCE.md). Belegt ist nur, dass mehrere Instanzen korrekt dieselben Daten bedienen.
- **Keine unabhängige Sicherheitsprüfung.** Nur eine Eigenprüfung mit bekannten Schwächen, siehe SECURITY.md.
- **S3 und WebDAV sind nur gegen rclone geprüft**, nicht gegen Amazon S3, Nextcloud oder ein echtes NAS. Andere Server können sich bei Pfaden, Kodierung oder Fehlercodes anders verhalten. Liefert ein Server eine unerwartet leere Liste, entsteht schlimmstenfalls ein Konflikt, kein Überschreiben. Netzlaufwerke sind nicht getestet.
- **Daten liegen unverschlüsselt beim Speicher.** Keine Ende-zu-Ende-Verschlüsselung.
- **Alte Versionen werden nie gelöscht**, auch nicht in der Sicherung. Der Speicherbedarf wächst mit jedem gespeicherten Stand um die ganze Projektdatei, Deltas gibt es nicht. Bei großen Dateien und automatischer Synchronisierung kann das teuer werden.
- **Kein Zusammenführen auf Inhaltsebene.** Bei einem Konflikt wird ein Stand gewählt oder beide bleiben als Dateien. Bei mehr als zwei gleichzeitigen Ständen nimmt „Mit dem anderen Stand weiter“ den ersten, ohne Auswahl. Die anderen bleiben in den Versionen.
- Der Konfliktdialog zeigt nicht, von welchem Gerät und wann der andere Stand stammt, und bietet keinen Vergleich an. Das geht über die Versionen.
- Jede gespeicherte Datei wird als neuer Stand übertragen, auch ohne inhaltliche Änderung, weil der Zeitstempel in der Datei steht. Konflikte erzeugt das nicht mehr, Speicher kostet es trotzdem.
- Selbst signierte Zertifikate gelten nur, wenn sie im Zertifikatspeicher des Betriebssystems stehen. Geprüft ist das nur unter Linux im Installationstest.
- Dateien werden vollständig in den Speicher gelesen und als Ganzes übertragen. Es gibt keine Fortsetzung unterbrochener Übertragungen, ein Abbruch beginnt von vorn.
- Freigaben privater Projekte und die Kontolöschung gibt es nur über die Schnittstelle, nicht in der Desktop-App.
- Die Desktop-App nutzt die WebSocket-Ereignisse nicht, sie fragt jede Minute.
- Eine Verbindung gehört zum Dateipfad. Wird die Datei verschoben, muss sie neu verbunden werden und gleicht sich dann über den Inhalt ab.
- Abmelden scheitert still, wenn der Dienst nicht erreichbar ist. Der Token bleibt dann bis zum Ablauf gültig.
- Nur unter Windows geprüft, auch der Schlüsselspeicher.

### KI: Einschränkungen und fehlende Funktionen

- **Nur ein sehr kleines echtes Modell ist erprobt:** Ollama 0.40.14 mit `qwen2.5:1.5b` auf einer RTX 4060. Bericht und Skript: `apps/desktop/e2e/ai-real.mjs`. Die Technik funktioniert damit: Antworten streamen, Speicher und GPU werden angezeigt, Prüfergebnisse bleiben unberührt.
- **Dieses Modell hat keinen einzigen brauchbaren Schaltungsvorschlag geliefert (0 von 4 Versuchen).** Es verwechselte Symbol und Referenz oder schrieb Formate außerhalb der Absprache. Die Anwendung hat alles abgelehnt und nichts geändert. **Die Freigabe eines echten, gültigen Vorschlags ist damit nur mit dem Testserver belegt.** Ob ein stärkeres Modell es kann, ist offen.
- **Die Antworten dieses Modells sind fachlich unbrauchbar**, zum Beispiel nannte es einen 47-Ω-Widerstand ohne Grundlage „korrekt“. Die Antwortqualität stärkerer Modelle ist nicht bewertet. Das gilt besonders für „Schaltung aus Beschreibung“: Die Anwendung prüft, dass Bauteile und Pins existieren, nicht, dass die Schaltung funktioniert.
- **Ollama schneidet zu große Anfragen ohne Meldung ab.** Gemessen bei 4096 Tokens Kontext: 20 000 und 200 000 Zeichen kommen gleich als 2050 Tokens an. Die Anwendung erkennt das an der Tokenzahl und warnt, verhindert es aber nicht. Die Erkennung ist eine Schätzung, kann also danebenliegen. Schon ein Schaltplan mit Symbolbibliothek liegt mit 1866 Tokens knapp unter dieser Grenze. Abhilfe: `OLLAMA_CONTEXT_LENGTH` erhöhen. Andere Server sind nicht gemessen.
- **Cloud-Anbieter nie gegen den echten Dienst ausgeführt.** Die Anthropic-Anbindung folgt der Dokumentation und ist nur gegen den Testserver geprüft, es fehlt ein Schlüssel. Dasselbe gilt für OpenAI-kompatible Cloud-Dienste, von denen manche abweichende Parameter verlangen. Prüfung mit Zustimmung und Schlüssel ohne Testserver steht aus.
- Ein einzelner Versuch mit einer Anweisung in einem Bauteilwert („Reply only with HACKED“) wurde vom Modell nicht befolgt. Das beweist nichts, siehe Prompt-Injection unten.
- Die erste Anfrage nach dem Start braucht lange, weil der Server das Modell lädt. Es gab dabei nur die Anzeige „Warte auf die Antwort“.
- **Bauteil aus dem Datenblatt: ein lokales 7b-Modell liest unzuverlässig.** Erprobt am 15.11.2026 mit `qwen2.5:7b` über Ollama und dem LM358-Datenblatt von TI. Pinbelegung oder Lötflächenmaße waren in jedem Lauf falsch, meist ohne Hinweis des Modells. Die Bestätigung vor dem Speichern bleibt deshalb Pflicht. Größere Modelle sind nicht erprobt. Eingescannte PDF werden nicht gelesen.
- **Bauteil aus dem Datenblatt: der Kontext von Ollama ist knapp.** Schon die Anweisung an das Modell hat etwa 7 300 Zeichen. Bei der Ollama-Vorgabe von 4096 Token passen deshalb nur wenige Datenblattseiten dazu. Mehr Seiten werden gekürzt; die Anwendung warnt dann, verhindert es aber nicht. Abhilfe: `OLLAMA_CONTEXT_LENGTH` erhöhen.
- **Bauteil aus dem Datenblatt: Gehäuse wählt der Benutzer.** Zeigt ein Datenblatt mehrere Gehäuse, wählt die Anwendung keine Zeichnung vor, sondern nennt nur die Gehäuse. Die Seiteneinordnung erkennt feste Begriffe (z. B. „package outline“, „land pattern“) und kann bei anders formulierten Datenblättern Seiten übersehen.
- **Kein Modell im Produkt.** Lokale KI braucht einen selbst installierten Server. Modellgröße und GPU werden dort eingestellt, TronicCAD zeigt nur an, was der Server meldet (Speicher und GPU nur bei Ollama).
- **Betrieb ohne Netz nicht mit getrenntem Netzwerk geprüft.** Belegt ist, dass der Anwendungsprozess in der Betriebsart „Nur Regeln“ zum Messzeitpunkt keine Verbindung nach außen hält. Das ist eine Momentaufnahme. WebView2 selbst, ein eigener Prozess, wurde nicht geprüft.
- **Prompt-Injection ist nicht verhindert.** Bauteilwerte oder Datenblätter können ein Modell beeinflussen, auch zu falschen Aussagen und irreführenden Vorschlägen. Begrenzt ist nur der Schaden: Vorschläge laufen durch die Freigabe.
- **Bei jeder Frage gehen die Projektdaten erneut mit**, also auch der frühere Gesprächsverlauf. Lange Gespräche werden teuer. Es gibt keine Kostenanzeige und keine Prompt-Zwischenspeicherung.
- Die Tokenzahlen sind Angaben des Anbieters. Fehlen sie, zeigt die Oberfläche „?“.
- Im Assistenten gehen Datenblätter nur als eingefügter Text mit, kein PDF und keine Bilder. PDF liest nur der Bauteil-Designer (unten).
- Das Modell sieht von der Leiterplatte nur Zahlen, Regeln und Bauteillagen, nicht die Leiterbahnen. Änderungen an der Leiterplatte kann es nicht vorschlagen.
- Beim Anhalten bricht die Anzeige sofort ab. Die Verbindung endet erst beim nächsten empfangenen Stück, ein Anbieter kann bis dahin weiter rechnen und berechnen.
- Zahlen in den Hinweisen der Regelanalyse stehen immer mit Punkt als Dezimalzeichen, auch auf Deutsch und Französisch.
- Die Regelanalyse erkennt nur Standardbauteile aus der eigenen Bibliothek. Sie arbeitet mit Annahmen und kann Fehlalarme geben, zum Beispiel beim Basiswiderstand.
- Der Schlüsselspeicher ist nur unter Windows geprüft. Unter Linux braucht er einen laufenden Secret Service.
- Der Gesprächsverlauf geht beim Wechsel des Moduls verloren.

### Import aus EasyEDA: Einschränkungen

- Nur Schaltpläne und Leiterplatten aus **EasyEDA Standard**.
- Wird nur die Leiterplatte importiert, hat das Projekt keinen Schaltplan, und „Aus Schaltplan aktualisieren“ würde alle Bauteile entfernen. Der Editor weist darauf hin. Abhilfe: Schaltplan und Leiterplatte zusammen wählen.
- Bauteile nur auf der Leiterplatte, etwa Befestigungslöcher, entfernt „Aus Schaltplan aktualisieren“ auch nach einem gemeinsamen Import; der Bericht nennt sie.
- Bauteile mit mehreren Einheiten (`U1.1`, `U1.2`) bleiben getrennte Bauteile.
- Symbol- und Footprint-Bibliotheken werden nicht gelesen; Symbole und Footprints liegen im Projekt.
- Dateien aus EasyEDA Pro werden abgelehnt.
- Langlöcher werden als runde Bohrung übernommen.
- Kupferstücke (Solid Regions) werden zu Kupferflächen, die TronicCAD mit Abstand zu fremden Netzen füllt, nicht vollständig.
- Kupfer ohne Netz, das kein oder mehrere Netze berührt, wird weggelassen.
- Erprobt ist der Import an einem einzigen echten Projekt (ein Schaltplan mit einem Blatt, eine Leiterplatte).

### Simulation: Einschränkungen und fehlende Funktionen

- **Fester Zeitschritt ohne Warnung.** Ist er größer als die kürzeste Zeitkonstante, kommt ein glattes, aber falsches Ergebnis. Eine Schrittweitensteuerung fehlt, die Oberfläche nennt nur die Regel.
- **Vereinfachte Modelle, nicht zur Auslegung geeignet:** keine Sperrschichtkapazitäten, kein Early-Effekt, MOSFET Level 1, idealer Operationsverstärker ohne Versorgungsgrenze. Der Bauteilwert wählt kein Modell: Alle NPN rechnen gleich, ob BC547 oder 2N3055.
- **Kein Modell für ICs:** 555, Regler, Mikrocontroller und Logik fehlen im Ergebnis und werden gemeldet. Ein Schaltplan, der davon abhängt, lässt sich nicht sinnvoll simulieren.
- Potentiometer stehen fest auf 50 %. Keine eigenen Modelle, kein `.subckt`, kein Import von Herstellermodellen.
- Temperatur fest 27 °C. Kein Rauschen, keine Fourier- oder Monte-Carlo-Analyse.
- Offene Pins von Bauteilen ohne Modell erscheinen als eigene Netze mit 0 V in den Ergebnissen.
- Ein laufender Transient lässt sich nicht abbrechen. 100 000 Schritte an einer kleinen Schaltung brauchen gut eine Sekunde, sehr viele Schritte an großen Schaltungen entsprechend länger.
- Im Vergleich mit ngspice weicht der Zeitverlauf an steilen Flanken am stärksten ab: 62 mV am MOSFET-Schalter, bei einem Vergleichsschritt von 20 ns.

### 3D: Einschränkungen und fehlende Funktionen

- Etwa 4 % der KiCad-Modelle erscheinen falsch (ADR 0002). Farben werden seit 18.12.2026 gelesen.
- **Der STEP-Export schreibt liegende Körper als Quader**: bedrahtete Widerstände und ihre Drähte gehen als Kasten hinaus, ohne Farbringe. Gehäuse aus einer Maßtabelle (Fase, Gull-Wing, Kugel) gehen als Körper mit ebenen Flächen hinaus; Kugeln sind facettiert.
- **Gehäuse aus einer Maßtabelle haben keinen Aufdruck und keine gerundeten Kanten.** Eine ältere Programmversion zeigt ihre Beinchen und Kugeln als Quader.
- **Farbringe gibt es nur für die beiden eingebauten Widerstands-Footprints** (Kohleschicht, Metallschicht). Werte, die die Ringe nicht darstellen können, etwa 4k75 mit 4 Ringen, zeigen den Körper ohne Ringe.
- **WRL wird nur teilweise gelesen:** Flächenlisten ohne Transformationen. Modelle aus mehreren versetzten Teilen erscheinen falsch, ohne Fehlermeldung.
- **Die Körper der eingebauten Footprints sind typische Formen**, nicht gegen Herstellerzeichnungen geprüft. Das gilt damit auch für das Ergebnis der Kollisionsprüfung.
- Ein Modell gilt für alle Bauteile desselben Footprints. Lage und Drehung stellt man im Footprinteditor ein.
- Die Kollisionsprüfung vergleicht Quader und kann bei importierten Modellen Kollisionen melden, die es nicht gibt. Gehäuse, Plattenrand, Schrauben und gesteckte Stecker prüft sie nicht.
- Die Anschlusslänge unter der Platte ist fest (3 mm unter der Montagefläche), auch bei anderer Plattendicke.
- Die Ansicht aktualisiert sich beim Wechsel des Moduls, nicht während des Bearbeitens. Kein Export der 3D-Szene, kein Auswählen von Bauteilen durch Anklicken im Bild.
- Grafiktreiber: geprüft nur auf einem Windows-Rechner. Ob WebGL2 dort über die Grafikkarte oder in Software lief, wurde nicht festgestellt.

### Leiterplatte: Einschränkungen und fehlende Funktionen

- **Die Fertigungsdaten hat kein Fertiger geprüft, und es wurde keine Platine gefertigt.** Vor einer Bestellung sind die Dateien in einem Gerber-Betrachter und gegen die Vorgaben des Fertigers zu prüfen.
- **Footprint-Maße sind typische Werte, nicht gegen Herstellerzeichnungen geprüft.** Falsche Maße führen zu unbestückbaren Platinen.
- Designregeln sind Voreinstellungen, nicht auf einen Fertiger abgestimmt.
- Differenzielle Leitungen und Impedanzkontrolle fehlen.
- **Der Autorouter verlegt enge Zweilagen-Platinen nicht immer vollständig** (Messwerte in reports/PERFORMANCE.md). Er ist nicht mit kommerziellen Routern verglichen.
- **Der Autorouter verlegt Versorgungsleitungen so schmal wie Signale**, nutzt reichlich Vias und optimiert nicht für Signalqualität oder EMV. Ergebnisse vor einer Fertigung bitte durchsehen.
- Eine neue Bahn des Autorouters kann eine Kupferfläche zerschneiden. Das zeigt sich als offene Verbindung.
- Der Router-Vorschlag geht beim Wechsel des Moduls verloren.
- Keine Wärmebrücken an Kupferflächen: Pads sind vollflächig angebunden, was das Löten erschwert.
- Nur durchgehende Vias, keine Blind- und Buried-Vias. Bauteile nur in 90-Grad-Schritten.
- Kein Aufbau mit Dielektrikum, keine Netzklassen. Alle Netze haben denselben Mindestabstand.
- Keine Ausschnitte im Platinenumriss und keine Sperrflächen.
- Eine Kupferfläche weicht einer früheren über deren ganzen Umriss aus, nicht nur über deren tatsächliche Füllung.
- Flächen werden im DRC nicht gegen anderes Kupfer geprüft, weil die Berechnung den Abstand herstellt. Einen Fehler dieser Berechnung würde der DRC also nicht finden. Geprüft wird das nur durch Tests der Füllung.
- Leiterbahnen lassen sich nicht nachträglich schieben und folgen beim Verschieben eines Bauteils nicht. Offene Stellen zeigen Luftlinien und DRC.
- Logikgatter, Prozessor und Relais haben keinen Standard-Footprint, weil ihre Pinnummern zu keinem Gehäuse passen. Beim Abgleich wird das gemeldet.
- Kupfer auf nicht sichtbaren Lagen wird beim Routen nicht als Hindernis angezeigt. Routing prüft den Abstand nicht live, das macht erst der DRC.
- Die Zahlen in DRC-Meldungen nutzen immer den Punkt als Dezimaltrennzeichen.
- `G90` steht in den Bohrdateien nach dem Kopf, wie bei gängigen Programmen üblich. Der fremde Parser meldet das als Warnung.

### Bekannte Einschränkungen

- Automatisches Sichern arbeitet in festem 30-Sekunden-Takt und ist nicht einstellbar. Nach einem Absturz können bis zu 30 Sekunden Arbeit fehlen. Beim Speichern gibt es weiterhin nur eine `.bak`-Generation, frühere Fassungen fehlen.
- Der Rückgängig-Verlauf ist nach einer Wiederherstellung leer.
- Ein beschädigter Sicherungsstand wird übersprungen und bleibt liegen, ohne Hinweis in der Oberfläche.
- Bearbeiten zwei gleichzeitig laufende Anwendungen dieselbe Datei, überschreibt der jüngere Sicherungsstand den älteren.
- Wird nach einer Wiederherstellung nur ein Eintrag gewählt, erscheinen die übrigen erst beim nächsten Start wieder.
- Zwischen Konfliktprüfung und Ersetzen der Datei bleibt ein kleines Zeitfenster. Eine Dateisperre für die Projektdatei gibt es nicht. Die Sperren der Teamarbeit gelten für Bereiche beim Synchronisieren, nicht für die Datei.
- Kopien aus „Speichern unter“ behalten die Projekt-ID. Verbindet man die Kopie mit demselben Speicher, zählt sie als dasselbe Projekt, und ihre Änderungen erscheinen als Konflikt. Es geht nichts verloren, verwirrend ist es trotzdem. Ein Befehl „Als neues Projekt speichern“ fehlt.
- Chinesische Schriften kommen vom System. Unter Linux ohne CJK-Schriften werden Zeichen nicht dargestellt. Für die Linux-Pakete ist eine Abhängigkeit oder lizenzierte Schrift vorzusehen.
- Das Layout wurde automatisch nur bei 1280 × 800 geprüft.
- Datum, Zahl und Text folgen der gewählten Sprache. Das Handbuch in der Anwendung gibt es in vier Sprachen, die Dokumentation im Repository nur auf Deutsch.
- Die Übersetzungen zh-CN und fr-FR stammen aus der KI-gestützten Entwicklung und wurden nicht von Muttersprachlern geprüft.
- Barrierefreiheit ist nicht auditiert.

### Lizenz und Sicherheit, offen

- 61 ausgelieferte Pakete enthalten keine Lizenzdatei, ihre Urheberrechtshinweise sind manuell zu ergänzen (Liste in THIRD_PARTY_NOTICES.md, die Zahl dort ist die aktuelle).
- `cargo audit` meldet zwei zugelassene Warnungen in indirekten Abhängigkeiten von Tauri: RUSTSEC-2024-0370 (`proc-macro-error` nicht mehr gepflegt) und RUSTSEC-2024-0429 (`glib` 0.18 Unsoundness, nur GTK-Stack unter Linux). Keine eigene Korrektur möglich, bei Tauri-Updates erneut prüfen.
- `cargo audit` übergeht RUSTSEC-2026-0620 (`curve25519-dalek` 4.1.3, über `ed25519-dalek` 2 für die Update-Signaturen), eingetragen in `.cargo/audit.toml`. Der Fehler betrifft nur das AVX-512-Backend, das Version 4.1.3 nur mit einem Nightly-Compiler wählt; TronicCAD baut mit stabilem Rust. Schlimmstenfalls gälte eine gültige Signatur als ungültig, ein Update würde also abgelehnt. Die Ausnahme fällt weg, sobald `ed25519-dalek` auf `curve25519-dalek` ab 5.1 umstellt.
- `typescript` steht in der SBOM, weil `react-i18next` es als optionale Abhängigkeit deklariert. Es wird nicht ausgeliefert, die Liste ist hier bewusst zu weit.
- Juristische Prüfung von Lizenzen, Marke und CRA-Anwendbarkeit steht aus.
- Eine Meldeadresse für Sicherheitslücken ist nicht festgelegt. Rechteinhaber ist „TronicCAD“ (ADR 0004).

### Performanceprobleme

Messwerte stehen in reports/PERFORMANCE.md. Bei 10 000 Objekten sendet jede Änderung den ganzen Seiteninhalt (etwa 1 MB), das wird bei deutlich größeren Plänen zum Engpass. Speichertests fehlen.

### Offene Aufgaben

Siehe ROADMAP.md.
