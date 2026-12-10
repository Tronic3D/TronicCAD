# Schnittstelle „Bauteile teilen“ (Version 1)

Diese Schnittstelle nimmt Bauteile entgegen, die Nutzer aus TronicCAD teilen. Sie ist für die PHP-App auf der TronicCAD-Webseite (troniccad.de) gedacht, kann aber von jedem Server angeboten werden. Programmseite: [docs/specs/sharing.md](specs/sharing.md), Client: `crates/tronic-share`.

**Stand 30.11.2026:** Das Programm ist fertig. Die Webseite gibt es noch nicht; voreingestellt ist der Platzhalter `https://troniccad.de/api/v1/`, Teilen ist ab Werk ausgeschaltet.

## Grundregeln

- **Basisadresse** ist das, was der Nutzer einstellt, z. B. `https://troniccad.de/api/v1/`. Alle Pfade unten hängen daran.
- **Transport:**
  - Nur HTTPS. HTTP nimmt das Programm nur für `localhost`, `127.0.0.1` und `[::1]` an (Tests, eigene Server auf demselben Rechner).
  - Weiterleitungen folgt der Client nicht: 3xx gilt als Fehler.
  - Zeitgrenzen: 10 s für den Verbindungsaufbau, 30 s für die Antwort.
- **Kein Konto.** Jede Einreichung bekommt eine Nummer (`id`) und ein Geheimnis (`token`). Das Geheimnis bleibt im Programm und berechtigt zu Statusabfrage und Rückzug.
- **Antworten:**
  - JSON, höchstens 64 KiB.
  - `id` und `token` bestehen nur aus `A–Z a–z 0–9 - _` und sind 1 bis 128 Zeichen lang. Andere Werte weist der Client zurück.
- **Größe einer Einreichung:** höchstens 2 MiB.

## Einreichen

`POST {basis}parts`, `Content-Type: application/json`, Rumpf: ein Paket wie unten.

Antwort bei Erfolg: `201` (jeder 2xx-Status wird angenommen):

```json
{ "id": "p-17", "token": "zufaelliges-geheimnis" }
```

Jeder andere Status gilt als Fehler. Das Programm zeigt dem Nutzer die Nummer des Status (`share.server`).

### Das Paket (`tronic-shared-part`, Version 1)

```json
{
  "format": "tronic-shared-part",
  "version": 1,
  "license": "CC-BY-SA-4.0",
  "attribution": "Erika Muster",
  "contact": "erika@example.org",
  "program": "TronicCAD 0.1.0",
  "symbol": { "id": "own:Sensor", "name": "Sensor", "pins": [ … ], "graphics": [ … ], "part": { … }, "provenance": { "source": "Own library", … } },
  "footprint": { "id": "own:Sensor", "pads": [ … ], "body": [ … ], "courtyard": [ … ], "provenance": { "source": "Own library", … }, "model": null },
  "model": { "name": "sensor.step", "data": "<base64>", "scale": 1.0, "z_offset": 0.0 },
  "datasheet": "https://example.org/sensor.pdf"
}
```

| Feld | Bedeutung |
|---|---|
| `format`, `version` | immer `tronic-shared-part` und `1`; eine spätere Version bekommt eine höhere Zahl |
| `license` | immer `CC-BY-SA-4.0` (SPDX). Der Nutzer hat vor dem Senden zugestimmt. |
| `attribution` | Name für die Nennung; `null` = anonym, genannt als „TronicCAD-Gemeinschaft“ |
| `contact` | E-Mail für Rückfragen der Prüfer oder `null`. **Nicht veröffentlichen.** |
| `program` | Programm und Version, die das Paket gemacht haben |
| `symbol` | Symbol im Format der TronicCAD-Bibliotheken (`SymbolDef`, `docs/specs/libraries.md`). Ein Datenblatt als lokaler Pfad ist entfernt. |
| `footprint` | Footprint (`FootprintDef`) mit Pads, Körpern (auch Formen aus der Maßtabelle, `shape`) und Courtyard; `model` ist immer `null`. Fehlt bei Bauteilen ohne Footprint. |
| `model` | 3D-Modell als Datei (STEP, WRL, STL, OBJ), base64, mit Maßstab und Höhe. Nur dabei, wenn der Nutzer bestätigt hat, es selbst erstellt zu haben. |
| `datasheet` | Datenblatt nur als Web-Link, sonst `null`. Datenblatt-Dateien werden nie gesendet. |

Das Programm sendet nur Bauteile, deren Symbol und Footprint die Herkunft `Own library` tragen, also im Designer selbst erstellt sind. Teile aus KiCad, EasyEDA oder der mitgelieferten Bibliothek sperrt es. Der Server sollte das trotzdem selbst prüfen.

## Stand abfragen

`GET {basis}parts/{id}/status`, Kopf `Authorization: Bearer {token}`.

Antwort `200`, eines von:

```json
{ "status": "submitted" }
{ "status": "in_review" }
{ "status": "accepted", "link": "https://troniccad.de/teile/17" }
{ "status": "rejected", "reason": "Pinbelegung weicht vom Datenblatt ab (Seite 3)." }
{ "status": "withdrawn" }
```

- `link` ist freiwillig. Beginnt er nicht mit `https://`, zeigt das Programm ihn nicht an.
- `reason` ist freiwillig und wird nach 2000 Zeichen abgeschnitten.
- Das Programm fragt nur, wenn der Nutzer die Seite „Teilen“ öffnet und „Stand abfragen“ wählt, und nur für Einreichungen ohne Entscheidung.

## Zurückziehen

`DELETE {basis}parts/{id}`, Kopf `Authorization: Bearer {token}`. Antwort: ein 2xx-Status, Rumpf beliebig.

Das Programm bietet das nur an, solange der Stand `submitted` oder `in_review` ist.

## Nach der Annahme

Angenommene Bauteile werden nicht einzeln verteilt. Sie kommen gesammelt mit einem Update in die mitgelieferte TronicCAD-Bibliothek. Jedes Bauteil behält dort:
- Lizenz CC BY-SA 4.0,
- die Nennung aus `attribution` (oder „TronicCAD-Gemeinschaft“),
- das Datum der Annahme in seiner Herkunft.

Dieser Schritt gehört zur Freigabe auf der Webseite und zum Release-Ablauf (`docs/RELEASE.md`), nicht zur Schnittstelle.

## Fehler des Programms

| Code | Wann |
|---|---|
| `share.badServer` | Adresse ist nicht HTTPS (oder HTTP außerhalb dieses Rechners), enthält Zugangsdaten oder eine Abfrage |
| `share.network`, `share.timeout` | Server nicht erreichbar oder zu langsam |
| `share.server` | Antwort mit Status außerhalb 2xx (`status` als Parameter) |
| `share.badAnswer` | Antwort nicht lesbar oder `id`/`token` unzulässig |
| `share.notOwn`, `share.tooLarge`, `share.badAttribution`, `share.badContact` | Prüfungen vor dem Senden |
| `share.noConsent`, `share.disabled` | Zustimmung fehlt, Teilen ist ausgeschaltet |
