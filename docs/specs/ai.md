# Spezifikation: KI-Assistent

Stand 04.11.2026, Phase 5. Code: `crates/tronic-ai`, `apps/desktop/src-tauri/src/ai.rs`, `apps/desktop/src/ai`.

## Betriebsarten

Der Benutzer wählt selbst. Die Voreinstellung ist „Nur Regeln“: Ohne Einstellung baut die Anwendung keine Verbindung auf.

| Betriebsart | Was passiert | Netz |
|---|---|---|
| Nur Regeln | Feste Regeln im Backend, kein Modell | Keines |
| Lokaler Server | Eigener Server des Benutzers (Ollama, llama.cpp, LM Studio) über die OpenAI-kompatible Schnittstelle | Nur dieser Rechner |
| Anthropic | Messages API, Streaming | Extern, mit Zustimmung |
| Anderer Anbieter | OpenAI-kompatibel oder Anthropic-Protokoll, Adresse frei | Extern, mit Zustimmung, wenn nicht dieser Rechner |

**TronicCAD liefert kein Modell und keine Laufzeit aus.** Modellgrößen und GPU-Nutzung stellt der Benutzer im lokalen Server ein. Das ist eine Entscheidung: Jedes Modell hat eine eigene Lizenz (IP_COMPLIANCE.md), und ein mitgeliefertes Modell würde die Anwendung um Gigabyte vergrößern. Die Oberfläche zeigt, was der Server meldet: verfügbare Modelle, geladene Größe und Anteil auf der GPU (nur Ollama), außerdem freien Arbeitsspeicher und Tokens je Sekunde.

## Wo der Anbieter eingestellt wird

Der Anbieter wird unter **Einstellungen > KI-Anbieter** gewählt und gilt im ganzen Programm: im Assistenten, beim Bauteil aus dem Datenblatt und beim Übersetzen. Das Modul KI zeigt nur Modell und Adresse und führt in die Einstellungen ([settings.md](settings.md)).

## Lokal oder extern

Das entscheidet allein die Adresse, nie eine Einstellung (`classify`):

- **Lokal** sind nur `localhost`, `127.0.0.0/8` und `::1`.
- **Extern** ist alles andere, auch ein Server im eigenen Netz und Namen wie `localhost.example.com`.
- Externe Adressen müssen https verwenden. Benutzername oder Kennwort in der Adresse werden abgelehnt.
- Weiterleitungen werden nicht verfolgt, damit eine Antwort Daten und Schlüssel nicht umlenken kann. Lokaler Verkehr läuft nie über einen Proxy.

## Zustimmung

Die Prüfung liegt im Backend (`ConsentStore`, `ai_send`). Ein Fehler in der Oberfläche kann also nichts senden.

1. `ai_prepare` baut die Anfrage, hält sie fest und gibt sie zurück. Es wurde nichts gesendet.
2. Bei einem externen Anbieter zeigt die Oberfläche genau diesen Inhalt, das Ziel und das Modell.
3. Der Benutzer wählt „Einmal senden“, „Für dieses Projekt erlauben“ oder Abbrechen.
4. `ai_send` sendet nur die festgehaltene Anfrage. Ohne Zustimmung gibt es `ai.consentRequired` und keine Verbindung.

Die Zustimmung für ein Projekt gilt für diesen Anbieter, bis das Projekt geschlossen wird, und wird nie gespeichert. Die Verbindungsprüfung sendet keine Projektdaten und läuft nur auf Knopfdruck.

## Übersetzung fremder Meldungen

Fehlermeldungen anderer Programme und des Anbieters selbst stehen in den Parametern `detail`, `message` oder `reason` einer Fehlermeldung, meist auf Englisch. Ist die Oberfläche nicht englisch, bietet der Fehlerdialog an, sie mit dem eingestellten Anbieter zu übersetzen.

- Die Einstellung `translate_messages` hat die Werte `ask` (Voreinstellung), `yes` und `no`. Sie wird in den App-Daten gespeichert und lässt sich unter **Einstellungen > Allgemein** ändern.
- Der Befehl `ai_translate` prüft die Zustimmung im Backend: Ohne `yes` gibt es `ai.translateNotAllowed` und keine Verbindung.
- Gesendet wird nur der Meldungstext, höchstens 4.000 Zeichen, mit der Bitte um eine Übersetzung. Keine Projektdaten, keine Dateipfade außer solchen, die schon im Meldungstext stehen.
- Übersetzungen werden bis zum Programmende im Speicher gehalten, nicht gespeichert. Das Original lässt sich im Dialog einblenden.

## Was gesendet wird

Nur die Abschnitte, die bei der Anfrage angekreuzt sind: Bauteile und Netze, ERC-Ergebnis, Platinendaten, DRC-Ergebnis, Symbolbibliothek. Dazu der eingegebene Text, eingefügter Datenblatt-Text und der bisherige Gesprächsverlauf. **Nie** Dateipfade, Projektname oder Beschreibung. Bauteilwerte und Netznamen gehen mit, auch wenn sie vertraulich sein könnten. Gesendete Daten lassen sich nach jeder Anfrage ansehen.

Gespräche werden nicht gespeichert.

## API-Schlüssel

Der Schlüssel liegt im Schlüsselspeicher des Betriebssystems (Windows-Anmeldeinformationen, macOS-Schlüsselbund, Linux Secret Service), je Anbieteradresse. Er kommt nie zur Oberfläche zurück, sie erfährt nur, ob einer vorhanden ist. Ist der Speicher nicht verfügbar, gibt es eine Meldung und **keinen** Ersatz im Klartext.

## Abgeschnittene Anfragen

Ollama kürzt zu große Anfragen ohne Meldung (gemessen, siehe reports/KNOWN_ISSUES.md). Das Modell antwortet dann selbstsicher aus einem Teil der Daten. Die Anwendung vergleicht deshalb gesendete Zeichen, gezählte Tokens und den vom Server gemeldeten Kontext und warnt bei Verdacht (`cut_suspected`). Das ist eine Schätzung und verhindert das Abschneiden nicht.

## Änderungen

Ein Modell kann nur Text liefern und darin einen Block `tronic-changes` (auch in anderer Schreibweise, weil kleine Modelle sich nicht an die Form halten) mit Änderungen dieser geschlossenen Liste: `set_value`, `set_reference`, `place`, `connect`, `delete`. Zu den Änderungen:

- Jeder Eintrag wird einzeln gelesen. Unbekannte Typen und Felder werden abgelehnt und mit Grund gezeigt.
- Die Änderungen laufen zuerst auf einer Kopie. Was dort scheitert (erfundenes Bauteil, falscher Pin, unbekanntes Symbol), steht unter „Nicht angenommen“ und ist nicht wählbar.
- Die Vorschau listet jede Änderung mit Häkchen und nennt den echten ERC vorher und nachher.
- Erst „Übernehmen“ ändert das Projekt, als **ein** Rückgängig-Schritt.
- Hat sich der Schaltplan seit dem Vorschlag geändert, wird abgelehnt (`ai.stale`).
- Hängt eine gewählte Änderung von einer abgewählten ab, wird sie ausgelassen und gemeldet.

Änderungen an der Leiterplatte kann ein Modell nicht vorschlagen, nur beschreiben.

## Prüfergebnisse

ERC, DRC und Simulation laufen ohne KI. Der Typ `Change` kann kein Prüfergebnis ausdrücken, und die Zahlen im Bereich „Von TronicCAD geprüft“ kommen direkt aus den Prüfungen. Behauptet ein Modell „ERC bestanden“, bleibt das sein Text, gekennzeichnet als „Antwort des Modells, ungeprüft“. Das ist die Grenze: Die Anwendung kann die Behauptung nicht verhindern, aber sie kann sie nicht wie ein Ergebnis aussehen lassen.

## Prompt-Injection

Bauteilwerte, Bibliotheken und Datenblätter können Text enthalten, der sich an das Modell richtet. Der Systemprompt kennzeichnet sie als Material. **Das ist kein sicherer Schutz.** Sicher ist nur die Begrenzung des Schadens: Ein Modell kann weder senden noch etwas ändern, seine Vorschläge laufen durch dieselbe Freigabe. Antworten werden als reiner Text dargestellt, nie als HTML.

## Funktionen aus dem Auftrag

| Funktion | Umsetzung |
|---|---|
| Schaltung aus Text | Aufgabe mit Symbolbibliothek, Ergebnis als Änderungen |
| Schaltplan analysieren | Regelanalyse ohne Modell, Modell als Aufgabe |
| Bauteile empfehlen, Verbesserungen, Fehler erläutern, Pinbelegung erklären | Aufgabe an das Modell |
| Datenblätter auswerten | Im Assistenten eingefügter Text; im Symboleditor ein PDF als Vorschlag für Symbol und Footprint (Abschnitt unten) |
| PCB-Layout, Fertigungsprobleme | Einfache Regeln ohne Modell, Modell sieht nur zusammengefasste Daten (Regeln, Zahlen, Lage der Bauteile), keine Leiterbahngeometrie |
| Dokumentation | Aufgabe an das Modell, Antwort als Datei speicherbar |

Die Qualität dieser Antworten hängt vom Modell ab und ist **nicht** bewertet.

## Bauteil aus dem Datenblatt (Etappe D)

Code: `crates/tronic-ai/src/datasheet.rs`, `apps/desktop/src-tauri/src/datasheet.rs` (Befehle `part_datasheet_*`), `apps/desktop/src/designer/DatasheetAssistant.tsx`.

Im Symboleditor wählt der Benutzer ein PDF-Datenblatt. Das Ergebnis ist ein **Vorschlag** im Symboleditor (Symbol, Pins und ein Footprint, der mit dem Symbol gespeichert wird), nie ein gespeichertes Bauteil.

1. **Lesen auf diesem Rechner.** `part_datasheet_open` liest den Text Seite für Seite (`pdf-extract`, MIT). Höchstens 40 MB und 400 Seiten; ein beschädigtes PDF wird nach 60 s aufgegeben, ohne die Anwendung anzuhalten. Eingescannte PDF ohne Text werden abgelehnt, eine Texterkennung gibt es nicht.
2. **Seiten wählen.** `page_topic` ordnet jede Seite ein: Pins (Pinbelegung, Pinfunktionen) oder Gehäuse (Gehäusezeichnung, Lötflächenbild). Einzelne Wörter wie „package“ reichen dafür nicht, weil in langen Datenblättern fast jede Bestell- und Verpackungsseite sie enthält. Inhaltsverzeichnis, Revisionsgeschichte, Bestell-, Gurt- und Schablonenseiten zählen nicht dazu. `package_family` nennt das Gehäuse einer Zeichnung (zum Beispiel SOIC).
   - Vorgewählt sind die erste Seite, die Pinseiten und die Gehäuseseiten, wenn das Datenblatt nur ein Gehäuse zeigt.
   - Bei mehreren Gehäusen bleiben die Zeichnungen abgewählt, und die Oberfläche nennt die Gehäuse. Gibt man einem Modell alle Zeichnungen, vertauscht es die Maße (gemessen, siehe reports/DEVELOPMENT_REPORT.md).
   - Höchstens 120 000 Zeichen je Anfrage; mehr wird abgelehnt, nicht gekürzt.
3. **Ansehen und zustimmen.** `part_datasheet_prepare` baut die Anfrage und hält sie fest. Bei einem lokalen Server wird sie gesendet. Bei einem externen Anbieter zeigt die Oberfläche genau diesen Inhalt; `part_datasheet_send` sendet nur mit der Zustimmung **für diese eine Anfrage**. Eine Zustimmung für das Projekt gilt hier nicht, das prüft das Backend. Gesendet werden nur die Texte der gewählten Seiten und die Anweisung, nie Dateiname oder Pfad.
4. **Antwort lesen.** Das Modell antwortet mit einem Block `tronic-part` (Name, Präfix, Pins mit Art, Footprint als Vorlage oder Pad-Liste in Millimetern, Gehäusemaße, unsichere Punkte). `read_proposal` übernimmt jedes Feld einzeln; was fehlt oder ungültig ist, steht unter „Nicht übernommen“. Dort stehen auch ein Vorschlag ohne Pins und Bohrungen bei einem SMD-Gehäuse (`surface_mount`), ein häufiges Zeichen dafür, dass das Modell Gehäuse verwechselt hat. Wie im KI-Assistenten warnt die Oberfläche, wenn der Server die Anfrage vermutlich gekürzt hat (`cut_suspected`, siehe oben). Eine Vorlage läuft durch dieselbe Funktion wie früher im Designer (`template_pads`).
5. **Prüfen und speichern.** Das Formular zeigt den Vorschlag mit dem Hinweis „ungeprüft“, den Notizen des Modells und dessen ganzer Antwort. Speichern geht erst nach der Bestätigung „Ich habe alle Werte mit dem Datenblatt verglichen“ und läuft durch die Prüfungen des Designers (Überlappung, Pin ohne Pad). Das Bauteil vermerkt in seiner Herkunft, dass es aus einem KI-Vorschlag stammt und vom Benutzer geprüft wurde.

**Grenzen:** Die Qualität hängt vom Modell ab. Erprobt ist nur `qwen2.5:7b`: Es las Pinbelegung oder Lötflächen in jedem Lauf falsch. Größere Modelle sind nicht erprobt. Tabellen kommen als Zeilen an, aber ohne Spaltenköpfe, und Zeichnungen fehlen ganz; Maße aus Zeichnungen kennt ein Modell deshalb nur aus dem Text, der in ihnen steht. Ein Modell kann Pins vertauschen oder Maße erfinden: Das verhindert die Anwendung nicht, sie macht es nur sichtbar und lässt nichts ungeprüft speichern. Die Prompt-Injection-Regel oben gilt auch hier: Text im Datenblatt ist Material, und der Schaden ist auf einen Vorschlag im Formular begrenzt.

## Pinbelegung aus den Bildern des Datenblatts

Code: `crates/tronic-ai/src/pinout.rs`, Befehl `part_datasheet_pinouts`, `apps/desktop/src/designer/ImportReview.tsx`, `apps/desktop/src/designer/review.ts`, `apps/desktop/src/designer/pinouts.ts`.

Viele Datenblätter zeichnen die Pinbelegung jedes Gehäuses als Vektorgrafik mit echtem Text. TronicCAD liest sie **auf diesem Rechner und ohne Modell**:

1. **Zeichen mit Position:** Jedes Zeichen der Pinseiten wird mit Ort, Richtung und Größe gelesen (`pdf-extract`, Ausgabeschnittstelle). Daraus entstehen Wörter, auch gedrehte. Stücke, die das PDF für die Unterschneidung trennt (`A` + `VCC`), werden wieder zusammengefügt. Echte Leerzeichen und zwei Zahlen hintereinander trennen.
2. **Gruppierung:** Die Pinnummern eines Bildes liegen nah beieinander. Ein Bild zählt nur, wenn seine Nummern genau 1 bis N sind, jede einmal. Liegen die beiden Reihen eines schmalen DIP weiter auseinander, werden zwei Hälften, die nur zusammen 1 bis N ergeben, vereinigt. Eine Zahl vor einem Gehäusenamen oder „Top View“ ist ein Titel und kein Pin.
3. **Bauform:**
   - Zwei schmale Spalten oder Zeilen von Nummern ergeben ein zweireihiges Gehäuse, Nummern auf vier Seiten ein vierseitiges.
   - Der Gehäusename ist das Wort aus PDIP, SOIC, TQFP, QFN, MLF und ähnlichen, das dem Bild am nächsten liegt.
   - Hat ein vierseitiges Bild keinen Namen und die Seite einen Hinweis auf ein Bodenpad („Bottom pad“, „exposed pad“, „thermal pad“), ist es ein QFN. Das gilt auch, wenn die Seite so viele solche Hinweise hat wie unbenannte vierseitige Bilder.
4. **Namen:** Zu jeder Nummer gehört das nächste Wort nach außen auf ihrer Linie, also der Name am Gehäuse, etwa `PD3`. Die Klammer dahinter liefert die weiteren Funktionen, etwa `PCINT19`, `OC2B` und `INT1`. Fehlt bei einer Nummer der Name, wird das Bild nicht genommen.
5. **Bezeichnung:** Als Bauteilbezeichnung gilt die Zeile, die oben auf den meisten Seiten steht, zum Beispiel `ATmega48A/PA/88A/PA/168A/PA/328/P`. Schlägt ein Modell einen Namen vor, hat dieser Vorrang.

Gelesen werden die Seiten, die `page_topic` als Pinseiten erkennt, sonst die ersten 40. Eingescannte Bilder ohne Text ergeben nichts, dann sagt die Oberfläche das.

**Im Designer** gibt es dafür zwei Wege:

- „Pinbelegung aus Datenblatt lesen (ohne KI)“ braucht keinen Anbieter.
- „Aus Datenblatt vorschlagen (KI)“ liest die Bilder parallel. Nach der Antwort des Modells erscheint dieselbe Auswahl.

Während des Lesens zeigt der Designer einen Fortschritt: erst „Datenblatt wird gelesen …“ für den Text aller Seiten, dann „Pinbilder suchen: Seite x von y“ (Ereignis `datasheet-progress` mit `stage`, `done`, `total`).

Danach erscheint die **Prüfliste**; nichts wird sofort übernommen.

- Jedes Bauteil steht untereinander mit kleinem Symbol, Footprint und 3D-Schaubild, dazu Seite, Gehäuse und die Pins.
- Findet sich zum Gehäuse eine Maßtabelle, zeigt der Eintrag sie zum Ändern; Footprint und 3D-Modell entstehen dann aus den Maßen (Pads nach IPC-7351B, Körper nach Herstellerangabe, drehbares 3D-Bild), siehe [package-dimensions.md](package-dimensions.md). Fehlende oder ungeordnete Maße sperren das Abhaken. Ohne Tabelle gilt die Vorlage, und der Körper liegt über den Pads mit typischer Höhe.
- Gehäuse mit derselben Footprint-Vorlage und derselben Pinbelegung in derselben Reihenfolge werden zu **einem** Eintrag zusammengefasst; der Eintrag nennt alle Gehäusenamen.
- Der Name ist änderbar. **Im Designer bearbeiten** lädt den Eintrag in das Formular und nimmt ihn aus der Liste; gespeichert wird er dort wie jedes andere Bauteil.
- Erst Einträge mit Haken **Geprüft** gehen mit **Geprüfte in die Bibliothek übernehmen** in die gewählte Bibliothek. Ein Eintrag ohne passende Vorlage lässt sich nicht abhaken.
- Übernommene, entfernte und ins Formular geladene Einträge verschwinden sofort aus der Liste; sie zeigt nur, was noch zu prüfen ist. Ist nichts mehr übrig, schließt sie sich.
- Die übrigen Einträge bleiben auf diesem Rechner erhalten, auch wenn der Designer geschlossen wird. Einträge, die eine ältere Version als „in der Bibliothek“ gespeichert hat, werden beim Öffnen ausgelassen.
- Ein Bauteil gleichen Namens wird nicht ersetzt, sondern genannt.

Die Pinart wird aus dem Namen geraten: Versorgung (VCC, AVCC, GND), nicht verbunden (NC), sonst bidirektional. Prüfen Sie sie.

Nachweise: eine selbst geschriebene Testseite mit DIP-8 und QFN-16 (`tests/fixtures/make_pinout_pdf.py`, Test `a_real_pdf_page_with_two_drawings_is_read`). Dazu ein lokaler Test gegen das Datenblatt ATmega48A/…/328P von Microchip (DS40002061B, Seite 12) mit allen vier Gehäusen PDIP-28, TQFP-32, VQFN-32 und VQFN-28 (`the_example_datasheet_gives_its_four_packages`, `TRONICCAD_PINOUT_PDF`). Es liegt aus Urheberrechtsgründen nicht im Repository. Im End-to-End-Test `datasheet.mjs` erscheinen beide Gehäuse der Testseite in der Prüfliste, nichts wird vor dem Abhaken gespeichert, danach werden beide übernommen.

## Regelanalyse

Vorwiderstand und Strom von LEDs, Abblockkondensatoren, Basiswiderstand, Rückkopplung am Operationsverstärker, Spannungsteiler, RC-Grenzfrequenz, Umriss, offene Verbindungen, knappe Fertigungswerte, Befestigungslöcher. Es sind Hinweise, keine Prüfergebnisse: Annahmen stehen im Text (zum Beispiel 2 V Flussspannung), und Fehlalarme sind möglich.

## Claude-Anbindung

Rust hat kein offizielles SDK, daher direktes HTTP auf `/v1/messages` mit `anthropic-version: 2026-10-21`, Streaming und voreingestelltem Modell `claude-opus-5-5`. `stop_reason` `refusal` und `max_tokens` werden angezeigt. Für aktuelle Modelle direkt bei Anthropic ist `fallbacks: "default"` mit dem Beta-Header `server-side-fallback-2026-07-01` eingeschaltet: Lehnt ein Sicherheitsfilter ab, kann der Anbieter die Anfrage auf einem anderen Modell beantworten, was auf dieselben Kosten und Daten geht.

## Nachweise

- `crates/tronic-ai/tests/behaviour.rs`: echter HTTP-Server auf diesem Rechner, Protokolle, Fehler, Weiterleitung, Abbruch, Regeln, Vorschläge. Eine aus Änderungen gebaute Schaltung rechnet der Simulator nach.
- `crates/tronic-ai/src/datasheet.rs`: Lesen eines selbst erzeugten Test-PDF, Anfrage nur mit den gewählten Seiten, Auswertung von Antworten mit Vorlage, Pads und Fehlern.
- `apps/desktop/e2e/datasheet.mjs`: echte Anwendung gegen einen aufzeichnenden Server. Nur die gewählten Seiten gehen hinaus, kein Dateiname; der Vorschlag füllt den Designer; Speichern erst nach Bestätigung; ein externer Anbieter bekommt ohne Einzel-Zustimmung nichts, auch unter Umgehung der Oberfläche.
- `apps/desktop/e2e/ai.mjs`: echte Anwendung gegen einen aufzeichnenden Server. Gezeigte gleich gesendete Daten, Schlüssel im Windows-Speicher und in keiner Datei, keine Verbindung ohne Zustimmung auch unter Umgehung der Oberfläche.
- `crates/tronic-ai/examples/local_check.rs`: Prüfprogramm gegen einen echten lokalen Server.

- `apps/desktop/e2e/ai-real.mjs`: die echte Anwendung gegen einen echten Server. Nicht Teil der Qualitätsprüfung, weil Antworten von Lauf zu Lauf abweichen. Prüft das Verhalten der Anwendung und schreibt die Antworten zum Lesen in einen Bericht.

**Erprobt** ist nur ein sehr kleines Modell über Ollama. **Nicht geprüft:** ein stärkeres Modell, ein Cloud-Anbieter und ein von einem echten Modell erzeugter gültiger Vorschlag, siehe reports/KNOWN_ISSUES.md.
