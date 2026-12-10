# Preise und Verfügbarkeit (N5)

Werkzeuge › „Stückliste und Preise …“ zeigt die Stückliste aus dem Schaltplan und fragt Händler nach Preis, Lagerbestand und Lieferzeit je Herstellerteilenummer. Code: `crates/tronic-prices`, Befehle in `apps/desktop/src-tauri/src/prices.rs`, Dialog in `apps/desktop/src/prices`.

## Stückliste

Jedes Bauteil jedes Blatts zählt einmal; Versorgungssymbole fehlen, wie in der Netzliste. Bauteile mit derselben Teilenummer (ohne Rücksicht auf Groß- und Kleinschreibung und Leerzeichen) bilden eine Zeile, Bauteile ohne Teilenummer werden nach Wert und Footprint gruppiert. Die Teilenummer eines Bauteils (`Component.part_number`, neu, optional) geht vor der des Symbols. Im Dialog gesetzt, gilt sie für alle Bauteile der Zeile (Befehl `SetPartNumber`, rückgängig zu machen).

Die Kosten einer Zeile sind die günstigste Bestellung beim jeweiligen Händler: mindestens die Mindestmenge, ein Vielfaches der Verpackungseinheit, und wenn eine höhere Preisstufe insgesamt billiger ist, diese. Summen gelten je Händler, getrennt ausgewiesen; Händler werden nicht vermischt (Digi-Key verlangt das).

## Datenschutz und Zustimmung

- Hinaus gehen nur Teilenummern und Mengen. Projektname, Benutzer, Netze und Schaltplan nie. Ein Test prüft die ausgehende Anfrage.
- Vor der ersten Abfrage eines Anbieters zeigt TronicCAD die Liste dessen, was gesendet wird, und fragt. Die Zustimmung gilt je Anbieter und wird in `prices.json` im Datenordner vermerkt. Zurückziehen löscht die gespeicherten Antworten dieses Anbieters (TME verlangt das beim Ende des Zugangs).
- Schlüssel liegen im Schlüsselspeicher des Betriebssystems (`prices:<anbieter>:<feld>`), nie in Dateien.
- Antworten werden mit Abrufzeit gespeichert und einen Tag lang wiederverwendet. Die Anzeige nennt das Alter jedes Preises.
- Ohne Zustimmung, ohne Schlüssel oder ohne Netz zeigt der Dialog die Stückliste ohne Preise.

## Anbieter

Jeder Benutzer legt seinen eigenen Zugang beim Händler an. Geprüft wurden die Bedingungen am 21.11.2026:

| Anbieter | Schnittstelle | Bedingungen, soweit für TronicCAD wichtig | Grenzen |
|---|---|---|---|
| Mouser | Search API V1, `POST /api/v1/search/partnumber?apiKey=…`, bis 10 Nummern je Anfrage | Lizenz, Daten „solely on your Application“ anzuzeigen; kein Anschein einer Partnerschaft | 30 je Minute, 1000 je Tag |
| Digi-Key | Product Information v4, Token aus Client-ID und Secret (`/v1/oauth2/token`), dann `GET /products/v4/search/{teil}/productdetails` je Teil; mit diesem Token verlangt Digi-Key die Account-ID | Zulässig in „your internal software application“ zum Einkauf bei Digi-Key; Digi-Key deutlich als Quelle nennen; nicht ununterscheidbar mit anderen Daten mischen; keine eigene Datenbank daraus | 120 je Minute, 1000 je Tag |
| TME | API v2, Token aus Token und Secret (`/auth/token`, Basic), dann `GET /products?mpns[]=…` und `GET /products/data`, bis 50 je Anfrage | Anzeige mit „powered by TME.eu“ und „Data no guarantee of data accuracy“ (8.7); gespeicherte Daten löschen, wenn der Zugang endet (8.10) | nicht angegeben |
| Eigene Quelle | siehe unten | nach Vereinbarung des Betreibers | – |

Offen: Die Digi-Key-Dokumentation widerspricht sich, ob der Zugang mit Client-ID und Secret für Produktdaten erlaubt ist („The authorization code grant flow is the only permitted way“ gegenüber einem eigenen Abschnitt zu diesem Zugang). TronicCAD nutzt ihn; vor einer Veröffentlichung sollte Digi-Key das schriftlich bestätigen. Die Bedingungen von Mouser stammen aus einer Websuche, weil mouser.com automatische Abrufe sperrt.

**Gegen die echten Händler ist nichts geprüft.** Die Adapter folgen den veröffentlichten Formaten (Mouser Swagger V1, Digi-Key Swagger ProductDetails, TME openapi.json) und sind gegen einen nachgebildeten Server getestet.

## Eigene Quelle: TronicCADs Preisschnittstelle, Format 1

Anfrage: `POST <adresse>`, `Content-Type: application/json`, mit Schlüssel zusätzlich `Authorization: Bearer <schlüssel>`.

```json
{"format": 1, "parts": [{"part_number": "NE555P", "quantity": 10}]}
```

Antwort, Status 200:

```json
{"parts": [{"part_number": "NE555P", "offers": [{
  "part_number": "NE555P", "manufacturer": "Texas Instruments", "sku": "A-1",
  "stock": 250, "lead_time": "6 weeks", "currency": "EUR",
  "breaks": [{"quantity": 1, "unit_price": 0.45}, {"quantity": 100, "unit_price": 0.30}],
  "minimum": 1, "multiple": 1, "url": "https://…"
}]}]}
```

Ein Teil ohne Angebote oder ohne Eintrag gilt als nicht im Angebot. Status 401/403 heißt Schlüssel abgelehnt, 429 zu viele Anfragen. Weiterleitungen folgt TronicCAD nicht.

## Abnahme

- Test mit nachgebildetem Server (`crates/tronic-prices/tests/providers.rs`): ohne Zustimmung keine Anfrage; nach dem Zurückziehen keine weitere und die Antworten gelöscht; Zeitüberschreitung, Fehlerstatus, Abfragegrenze, unlesbare Antwort und nicht erreichbarer Server ergeben eigene, übersetzte Meldungen.
- Test: Die ausgehende Anfrage enthält nur Teilenummern und Mengen (Mouser, eigene Quelle; im Tauri-Teil `queries`).
- Gegen echte Händler: nicht geprüft, siehe oben.
