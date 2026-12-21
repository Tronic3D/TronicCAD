# Bauteile für alle teilen

**Stand 30.11.2026: im Programm umgesetzt; die Prüf- und Freigabeseite der Webseite fehlt noch.** Schnittstelle: [docs/SHARING_API.md](../SHARING_API.md). Code: `crates/tronic-share`, `apps/desktop/src-tauri/src/share.rs`, `apps/desktop/src/settings/ShareSection.tsx`. Teil 3 von Etappe 2 (Auftrag vom 30.11.2026).

## Entscheidungen, die schon stehen (30.11.2026)

- Im Programm gibt es eine Seite zum Teilen und eine dokumentierte Schnittstelle. Die Prüf- und Freigabeseite entsteht später in der PHP-App auf der TronicCAD-Webseite troniccad.de (STRATO), nicht in `services/cloud`.
- Geteilte Bauteile stehen unter **CC BY-SA 4.0**. Die Zustimmung wird beim Hochladen eingeholt.

## Vorschlag

### Was geteilt wird

- Ein Bauteil der eigenen Bibliotheken, als ein Paket:
  - Symbol
  - Footprint, auch mit Körper oder Maßtabelle
  - 3D-Modell, wenn es selbst erstellt ist
- Dazu Metadaten: Name, Hersteller-Teilenummer, Datenblatt-Link (nur der Link, nie die PDF-Datei) und die Quelle der Maße (Seite der Tabelle).
- **Nicht** geteilt werden:
  - importierte 3D-Modelle Dritter (STEP oder WRL aus fremden Bibliotheken), weil ihre Lizenz unklar ist;
  - Datenblatt-Dateien (Urheberrecht des Herstellers);
  - Projektdaten.
- Ist ein Bauteil aus einer KiCad- oder EasyEDA-Quelle übernommen, sperrt das Programm das Teilen und nennt den Grund, denn diese Lizenzen passen nicht ohne Weiteres zu CC BY-SA.

### Umsetzung (30.11.2026)

- Teilen ist ab Werk **ausgeschaltet**; voreingestellt ist der Platzhalter `https://troniccad.de/api/v1/`. Eingeschaltet wird es unter Einstellungen > Teilen, wo auch die Adresse änderbar ist (HTTPS, HTTP nur auf diesem Rechner).
- Teilbar ist ein Bauteil nur, wenn Symbol und Footprint die Herkunft `Own library` tragen (im Designer erstellt). Andere nennt das Programm mit ihrer Herkunft (`share.notOwn`).
- Ein 3D-Modell geht nur mit, wenn der Nutzer bestätigt, es selbst erstellt zu haben; sonst sagt die Vorschau, dass es hier bleibt. Ein lokaler Datenblatt-Pfad wird aus dem Symbol entfernt; ein Web-Link geht mit.
- Senden braucht: Teilen eingeschaltet, Name für die Nennung oder „Anonym“, Haken für CC BY-SA 4.0. Die Kontakt-E-Mail ist freiwillig.
- Nummer und Geheimnis jeder Einreichung liegen in den App-Daten (`share_submissions`); das Geheimnis geht nie an die Oberfläche. Der Stand wird nur auf Knopfdruck abgefragt; zurückziehen lässt sich, was nicht entschieden ist.

### Im Programm (Einstellungen > Teilen)

1. Bauteil wählen. Die Vorschau zeigt genau, was hinausgeht: das Paket als Liste und die Bilder von Symbol, Footprint und 3D.
2. Ein Name für die Nennung (CC BY verlangt sie) und eine freiwillige Kontakt-E-Mail für Rückfragen der Prüfer. Die E-Mail wird nicht veröffentlicht.
3. Haken „Ich stelle dieses Bauteil unter CC BY-SA 4.0 und habe die Rechte daran“; ohne ihn bleibt „Senden“ gesperrt.
4. Senden geht nur nach diesem Klick und nur an die eingestellte Adresse. Voreingestellt ist troniccad.de, änderbar für eigene Server.
5. Status je Einreichung: eingereicht, in Prüfung, angenommen (mit Link), abgelehnt (mit Grund). Der Status wird nur abgefragt, wenn die Seite geöffnet ist.

### Schnittstelle (für die PHP-App)

- `POST /api/v1/parts` mit dem Paket als JSON (`format: "tronic-shared-part"`, Version 1). Antwort: eine Einreichungsnummer und ein geheimes Statuszeichen, das nur auf diesem Rechner gespeichert wird.
- `GET /api/v1/parts/{id}/status` mit dem Statuszeichen.
- Größe höchstens 2 MB; HTTPS ist Pflicht; ohne Konto.
- Die Dokumentation kommt nach `docs/SHARING_API.md`, mit JSON-Schema und Beispielen, damit die PHP-Seite unabhängig gebaut werden kann.
- Prüfung und Freigabe sind Sache der Webseite und kommen später. Bis dahin lässt sich die Schnittstelle mit einem kleinen Testserver im Ende-zu-Ende-Test prüfen.

### Datenschutz

- Gesendet wird nur das gezeigte Paket. Die Seite nennt den Empfänger.
- Ohne Klick auf „Senden“ verlässt nichts den Rechner.
- Eine Einreichung kann im Programm zurückgezogen werden (`DELETE` mit Statuszeichen), solange sie nicht angenommen ist.

## Antworten des Nutzers (30.11.2026)

1. Einen Pfad auf troniccad.de gibt es noch nicht. Die Adresse ist vorerst ein Platzhalter (`https://troniccad.de/api/v1/`), abschaltbar und in den Einstellungen änderbar. Solange die Seite nicht antwortet, sagt das Programm das, statt zu senden.
2. Eine Einreichung geht mit Namen oder anonym. Anonyme Beiträge werden als „TronicCAD-Gemeinschaft“ genannt.
3. Angenommene Bauteile kommen später mit einem Update in die mitgelieferte TronicCAD-Bibliothek. Daraus folgt:
   - Jedes Bauteil trägt seine Herkunft (`provenance`: Quelle „Einreichung“, Nennung, Lizenz CC BY-SA 4.0, Datum der Annahme). Die Nennungen erscheinen in `docs/LIBRARY_PROVENANCE.md` und in der Hilfe.
   - Die mitgelieferte Bibliothek enthält damit Teile unter CC BY-SA 4.0; das wird in `IP_COMPLIANCE.md` festgehalten.
   - Die Übernahme ins Update ist ein eigener Schritt nach der Prüfung auf der Webseite, nicht Teil dieses Teils.
   - **Eingereicht** wird Bauteil für Bauteil.
   - **Ausgeliefert** wird nicht einzeln: Alle angenommenen Teile kommen zusammen als eine Bibliothek mit dem Update. Sie gehen in die mitgelieferte, schreibgeschützte **TronicCAD-Bibliothek**, nicht in eine eigene Gruppe. Lizenz (CC BY-SA 4.0) und Nennung stehen je Bauteil in seiner Herkunft und in der Anzeige des Bauteils.
   (Entscheidungen des Nutzers vom 30.11.2026.)

## Auslieferung angenommener Bauteile (D4)

**Umgesetzt 20.12.2026.** Code: `crates/tronic-share/src/accept.rs`, Werkzeug `tronic-accept`.

- Nach der Annahme auf der Webseite übernimmt `tronic-accept --library <Ordner> --date <JJJJ-MM-TT> <einreichung.json> ...` das Paket einmalig in den Quellordner der TronicCAD-Bibliothek. Von dort kommt es in jedes folgende Setup und in die nächste Fassung des Bibliotheks-Downloads ([library-download.md](library-download.md)); der Download holt nur die Pakete mit dem neuen Teil.
- Das Werkzeug prüft selbst noch einmal und schreibt dann nichts:
  - Format, Version und Lizenz des Pakets (`tronic-shared-part`, 1, `CC-BY-SA-4.0`);
  - Symbol und Footprint mit Herkunft `Own library`;
  - Name für die Nennung höchstens 80 Zeichen ohne Steuerzeichen;
  - kein Symbol- oder Footprintname, den die Bibliothek schon hat (ohne Unterschied von Groß- und Kleinschreibung);
  - ein 3D-Modell nur als STEP, WRL, STL oder OBJ mit gültigem Inhalt.
- Die Herkunft jedes Teils lautet dann „Einreichung Gemeinschaft:<Name>, angenommen <Datum>“, Urheber ist der Name für die Nennung oder „TronicCAD-Gemeinschaft“, Lizenz „CC BY-SA 4.0“. Als geprüft gilt das Teil, weil die Prüfer es gegen das Datenblatt geprüft haben. Die Eigenschaften eines Bauteils zeigen Herkunft, Urheber und Lizenz.
- Alle übernommenen Teile stehen mit Urheber und Datum in `LIZENZEN/EINREICHUNGEN.md` der Bibliothek.
- Die Kontakt-E-Mail wird nirgends gespeichert. Ein lokaler Datenblatt-Pfad fällt weg, ein Web-Link bleibt.
- Noch offen: Die Annahmeseite der Webseite fehlt, angenommen ist noch keine Einreichung. Vor der ersten Übernahme ist die Lizenzfrage in `IP_COMPLIANCE.md` zu klären.
