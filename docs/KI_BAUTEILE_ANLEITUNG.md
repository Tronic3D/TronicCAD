# KiCad-Bibliotheken für TronicCAD umwandeln: Wandler starten, Format und Regeln

Stand 18.12.2026, gilt für TronicCAD ab 0.4.0 (Bibliotheksformat 1). Neu gegenüber der Fassung vom 14.12.2026: abgerundete, trapezförmige, schräge und zusammengesetzte Pads, mehrere Pads gleicher Nummer, mehrteilige Symbole (Teile A, B …) und De-Morgan-Darstellung.

Der Wandler ist fertig. Eine KI brauchen Sie dafür nicht mehr. Abschnitt 1 sagt, wie Sie ihn starten; die Abschnitte 2 bis 10 beschreiben Format und Regeln zum Nachschlagen oder für eigene Werkzeuge.

Quellen (nur diese drei):

| Inhalt | Adresse |
|---|---|
| Symbole | https://gitlab.com/kicad/libraries/kicad-symbols |
| Footprints | https://gitlab.com/kicad/libraries/kicad-footprints |
| 3D-Modelle | https://gitlab.com/kicad/libraries/kicad-packages3d/-/tags |

## 1. Wandler starten

Der Wandler liegt im Repository unter `scripts/bibliothek/`:

| Datei | Zweck |
|---|---|
| `kicad_nach_tronic.py` | lädt die drei Archive und schreibt den Bibliotheksordner |
| `pruefen.py` | prüft den fertigen Ordner und vergleicht ihn mit den Originalen |
| `test_wandler.py` | Tests mit Musterteilen |

Nötig sind Python ab 3.10 (keine Zusatzpakete), eine Internetverbindung und rund 20 GB freier Platz. In PowerShell im Ordner des Wandlers:

1. Umwandeln:

```powershell
python -B kicad_nach_tronic.py --tag 9.0.9 --ziel Basisbibliothek --arbeitsordner Archive
```

2. Prüfen. Der zweite Pfad ist der entpackte Ordner mit den 3D-Modellen:

```powershell
python -B pruefen.py Basisbibliothek Archive/9.0.9/step
```

- **Zielordner:** neu oder leer, oder von diesem Wandler angelegt. Einen fremden Ordner mit Inhalt lehnt er ab. Ein erneuter Lauf ersetzt die Dateien im Ziel, eigene Ergänzungen dort gehen verloren.
- **Version:** Bei `9.0.9` bleiben, solange die ausgelieferte Bibliothek daraus stammt. Eine andere Version kann Bauteile umbenennen, die Projekte schon verwenden. Ohne `--tag` nimmt der Wandler die neueste Version, die es für alle drei Archive gibt.
- **Archive:** Beim ersten Lauf lädt er sie (die 3D-Modelle allein rund 660 MB), danach verwendet er sie wieder.
- `--ohne-3d` lässt die Modelle weg.
- Ein Bauteil, das sich nicht umwandeln lässt, wird ausgelassen und protokolliert; der Lauf geht weiter. Das Protokoll liegt in `Basisbibliothek-Protokoll` (Abschnitt 8.6).
- Die Tests laufen mit `python -B -m unittest`.

In TronicCAD den Ordner unter **Einstellungen > Bibliotheken > Ordner hinzufügen …** eintragen. Prüfen Sie Stichproben (Symbol, Pinbelegung, Pads, 3D-Lage), bevor Sie die Bibliothek für echte Platinen nutzen.

Zusätzlich liest ein Werkzeug des Repositorys den Ordner genau so ein wie TronicCAD und nennt jede Datei, die das Programm ablehnt:

```powershell
cargo run --release -p tronic-project --example check_library -- <Bibliotheksordner>
```

## 2. Quellen, Lizenz und Version

### 2.1 Lizenz: CC BY-SA 4.0 mit Namensnennung

Die KiCad-Bibliotheken stehen unter **CC BY-SA 4.0** (mit einer Ausnahme für Platinen, die sie verwenden). Die umgewandelte Bibliothek ist eine Bearbeitung und muss deshalb:

- unter **CC BY-SA 4.0** stehen: `"license": "CC BY-SA 4.0"` in `tronic-library.json` und in jedem `provenance`,
- die Urheber nennen: `"author": "KiCad Libraries Team"` in jedem `provenance`,
- die Herkunft je Bauteil nennen: `"source": "KiCad-Bibliothek <Bibliothek>:<Name>, Tag <Version>, umgewandelt"`,
- die Lizenztexte mitliefern: Kopiere die Datei `LICENSE.md` (bzw. `LICENSE`) aus jedem der drei Archive nach `<Ziel>/LIZENZEN/` (als `symbols-LICENSE.md`, `footprints-LICENSE.md`, `3dmodels-LICENSE.md`) und schreibe dort eine `HERKUNFT.md`: Quelle (die drei Adressen), Tag, Datum der Umwandlung, Hinweis „umgewandelt in das TronicCAD-Format; Änderungen siehe Protokoll“.
- `"reviewed": false` in jedem `provenance` (die Teile sind nicht von Hand geprüft).

Übernimm **keine** Inhalte aus anderen Quellen als den drei Archiven.

### 2.2 Version (Tag) und Download

- Alle drei Bibliotheken in **demselben Tag** laden (z. B. `9.0.9`). Die Tags stehen auf `https://gitlab.com/kicad/libraries/<Projekt>/-/tags`; per Schnittstelle: `https://gitlab.com/api/v4/projects/kicad%2Flibraries%2F<Projekt>/repository/tags?per_page=100` (JSON, Feld `name`). Nimm nur Tags der Form `Zahl.Zahl.Zahl`; ohne `--tag` das höchste, das in allen drei Projekten vorkommt.
- Archiv je Projekt: `https://gitlab.com/kicad/libraries/<Projekt>/-/archive/<Tag>/<Projekt>-<Tag>.tar.gz` mit `<Projekt>` = `kicad-symbols`, `kicad-footprints`, `kicad-packages3d`.
- Für die 3D-Modelle braucht es die `.step`-Dateien (`.wrl` nicht). Das 3D-Archiv ist groß (Tag 9.0.9: rund 660 MB gepackt): beim Entpacken nur `*.step`, `*.stp` und die Lizenzdatei herausnehmen (nicht alles auf die Platte entpacken).
- Lade mit `urllib.request`, mit eigenem User-Agent `TronicCAD-Bibliothekswandler`, in eine `.part`-Datei, die erst nach vollständigem Download umbenannt wird. Bei Abbruch: bis zu dreimal neu versuchen.
- Entpacken nur mit Prüfung, dass kein Pfad aus dem Arbeitsordner hinausführt (`..`, absolute Pfade, Links verwerfen).

## 3. Ordnerstruktur und Dateiendungen

```
<Ziel>/
  tronic-library.json              Kennung der Bibliothek
  symbols/<Name>.tronicsym          ein Symbol je Datei (JSON)
  footprints/<Name>.tronicfp        ein Footprint je Datei (JSON)
  3dmodels/<Name>.step              3D-Modell (STEP, unverändert aus dem 3D-Archiv)
  datasheets/                       leer
  LIZENZEN/                         Lizenztexte und HERKUNFT.md (Abschnitt 2.1)
<Ziel>-Protokoll/                   neben dem Ziel, nicht darin (Abschnitt 8.6)
```

- Alle vier Unterordner `symbols`, `footprints`, `3dmodels`, `datasheets` müssen da sein, auch wenn einer leer bleibt.
- Alle JSON-Dateien in UTF-8, ohne Kommentare, ohne BOM.
- Der Dateiname ist der Bauteilname (Abschnitt 8.1). Zeichen, die unter Windows verboten sind (`\ / : * ? " < > |`), werden im **Dateinamen** ersetzt durch `_`; im `name` bleiben sie.
- Alles kommt in **einen** Bibliotheksordner. So muss in TronicCAD nur ein Ordner eingetragen werden.

`tronic-library.json`:

```json
{
  "format": "troniclibraryfolder",
  "format_version": 1,
  "name": "Basisbibliothek 9.0.9",
  "description": "Symbole, Footprints und 3D-Modelle, umgewandelt aus den KiCad-Bibliotheken 9.0.9 (CC BY-SA 4.0, KiCad Libraries Team)",
  "license": "CC BY-SA 4.0"
}
```

## 4. Einheiten und Koordinaten

- **Alle Längen sind ganze Zahlen in Nanometern.** 1 mm = 1 000 000. KiCad rechnet in Millimetern: Wert × 1 000 000, dann auf eine ganze Zahl runden. Keine Kommazahlen, keine Strings.
- **Y zeigt nach unten**, in Symbol und Footprint. Ein Punkt über dem Ursprung hat ein negatives Y.
  - KiCad-**Symbole** haben Y nach **oben**: Y jedes Punktes umkehren (`y_tronic = −y_kicad`).
  - KiCad-**Footprints** haben schon Y nach unten: Y bleibt.
- Der Ursprung bleibt der KiCad-Ursprung.
- Winkel in Grad, ganze Zahlen. Ausnahme: der Winkel eines Pads steht in **Tausendstel Grad**.
- Das 3D-Modell ist in **Millimetern**, mit demselben Ursprung wie der Footprint, **Z = 0 auf der Platinenoberseite**, Z nach oben. **Im Modell zeigt Y nach oben** (vom Betrachter weg), umgekehrt zum Footprint: Ein Pad bei Footprint-Y = +2 mm liegt im Modell bei y = −2 mm. KiCad-Modelle haben schon diese Lage.

## 5. Symbol (`symbols/<Name>.tronicsym`)

Bei der Umwandlung kommen alle Werte aus der KiCad-Datei (Regeln in Abschnitt 8). Die Regeln unter dem Beispiel sind die Grenzen, die TronicCAD beim Einlesen prüft.

```json
{
  "format": "tronicsymbol",
  "format_version": 1,
  "symbol": {
    "id": "own:LM7805-Beispiel",
    "name": "LM7805-Beispiel",
    "category": "custom",
    "kind": "part",
    "reference_prefix": "U",
    "default_value": "LM7805",
    "description": "Festspannungsregler 5 V, 1 A",
    "graphics": [
      { "type": "rect", "a": { "x": -5080000, "y": -2540000 }, "b": { "x": 5080000, "y": 5080000 } }
    ],
    "pins": [
      { "number": "1", "name": "IN",  "kind": "power_in",  "at": { "x": -10160000, "y": 0 },        "direction": "right", "length": 5080000, "hide_name": false, "hide_number": false },
      { "number": "2", "name": "GND", "kind": "power_in",  "at": { "x": 0,         "y": 10160000 }, "direction": "up",    "length": 5080000, "hide_name": false, "hide_number": false },
      { "number": "3", "name": "OUT", "kind": "power_out", "at": { "x": 10160000,  "y": 0 },        "direction": "left",  "length": 5080000, "hide_name": false, "hide_number": false }
    ],
    "part": {
      "footprint": "own:LM7805-Beispiel",
      "model_3d": null,
      "manufacturer": "Beispiel-Hersteller",
      "part_number": "LM7805",
      "datasheet": "https://example.com/lm7805.pdf",
      "keywords": "regulator linear 5V",
      "footprint_filters": ["TO?220*"],
      "limits": []
    },
    "provenance": {
      "source": "KiCad-Bibliothek Regulator_Linear:LM7805_TO220, Tag 9.0.9, umgewandelt",
      "author": "KiCad Libraries Team",
      "license": "CC BY-SA 4.0",
      "reviewed": false
    }
  }
}
```

Regeln:

- `id` ist immer `"own:"` + `name`. `name` höchstens 80 Zeichen. Der Name darf in keiner anderen Bibliothek des Nutzers schon vorkommen.
- `reference_prefix`: Kennbuchstabe nach IEC 81346 bzw. üblich: `R` Widerstand, `C` Kondensator, `L` Spule, `D` Diode, `Q` Transistor, `U` IC, `J` Steckverbinder, `SW` Schalter, `Y` Quarz, `F` Sicherung, `K` Relais.
- `kind`: `"part"` für Bauteile. (`"supply_port"` nur für Versorgungssymbole wie GND, die kein Footprint haben.)
- **Pins:**
  - `at` ist der **Anschlusspunkt** (das äußere Ende, an dem die Leitung angeschlossen wird). `direction` zeigt vom Anschlusspunkt **in das Symbol hinein**: `left`, `right`, `up`, `down`.
  - `at` und `length` genau wie in KiCad (nur in Nanometer umgerechnet). **Nicht** auf ein Raster runden und keine Länge vorschreiben: sonst verschieben sich die Anschlusspunkte gegenüber dem Original.
  - `number`: eindeutig, höchstens 16 Zeichen, genau wie in der KiCad-Datei (`"1"`, `"A3"`, …). `name` höchstens 40 Zeichen.
  - `kind`: `input`, `output`, `bidirectional`, `tri_state`, `passive`, `power_in`, `power_out`, `open_collector`, `open_emitter`, `not_connected`. Für Widerstände, Kondensatoren und Steckverbinder `passive`.
  - optional `style`: `inverted`, `clock`, `inverted_clock`, `input_low`, `output_low`, `falling_edge`, `non_logic`.
  - Mindestens 1 Pin. Ein Pin pro Gehäuseanschluss; mehrere gleichnamige Anschlüsse (z. B. drei GND-Pins) bekommen je einen eigenen Pin.
- **Grafik** (`graphics`), alle Formen wie in KiCad:
  - `{ "type": "rect", "a": P, "b": P }`
  - `{ "type": "line", "points": [P, P, …] }` (2 bis 200 Punkte)
  - `{ "type": "polygon", "points": [P, …], "filled": true }`
  - `{ "type": "circle", "center": P, "radius": n, "filled": false }`
  - `{ "type": "arc", "center": P, "radius": n, "start_deg": 0, "end_deg": 180 }`
  - `{ "type": "text", "at": P, "text": "…", "size": 1270000 }` (1 bis 100 Zeichen)
- `keywords` (optional): Suchwörter, höchstens 200 Zeichen, ohne Zeilenumbruch. `footprint_filters` (optional): höchstens 16 Muster mit `*` und `?`, je höchstens 64 Zeichen, ohne Leerzeichen.
- `part.footprint` ist die `id` des Footprints dieses Bauteils (gleich der Symbol-`id`). `datasheet` nur als `https://`-Adresse oder weglassen (`null`).
- Jede Pinnummer darf in `pins` nur einmal vorkommen, sonst ist die Datei „nicht lesbar“.

### 5.1 Mehrteilige Symbole und De-Morgan-Darstellung

`graphics` und `pins` enthalten immer das **ganze** Symbol, bei mehreren Teilen nebeneinander. Das lesen auch ältere Programme. Dazu kommt das optionale Feld `units` mit den Teilen einzeln:

```json
"units": [
  { "name": "A", "swap_group": 1, "graphics": [ … ], "pins": [ … ],
    "alternate": { "graphics": [ … ], "pins": [ … ] } },
  { "name": "B", "swap_group": 1, "graphics": [ … ], "pins": [ … ] },
  { "name": "C", "graphics": [ … ], "pins": [ … ] }
]
```

- `name`: 1 bis 16 Zeichen, je Symbol eindeutig. Er steht später hinter der Bauteilnummer (U1A, U1B).
- `graphics` und `pins` wie beim Symbol, jedes Teil um **seinen eigenen Ursprung**. Mindestens ein Pin je Teil, keine Pinnummer doppelt innerhalb eines Teils.
- Alle Teile zusammen haben **genau die Pins des Symbols**. Zwei Teile dürfen sich einen Pin teilen (z. B. eine gemeinsame Versorgung).
- Versorgungspins, die in KiCad ein eigenes Teil sind, bleiben ein eigenes Teil.
- `swap_group` (optional): Teile mit derselben Zahl sind gleich und dürfen getauscht werden. Fehlt die Angabe, ist das Teil nicht tauschbar.
- `alternate` (optional): die zweite Darstellung (De Morgan) mit denselben Pinnummern.
- Ein Symbol mit nur einem Teil und ohne zweite Darstellung hat kein `units`.

**Stand im Programm:** TronicCAD liest und prüft `units` und behält sie. Das Setzen einzelner Teile im Schaltplan ist geplant (Etappe C1); bis dahin erscheint das ganze Symbol.

## 6. Footprint (`footprints/<Name>.tronicfp`)

Auch hier kommen die Werte aus der KiCad-Datei (Abschnitt 8); die Regeln sind die Grenzen, die TronicCAD prüft.

```json
{
  "format": "tronicfootprint",
  "format_version": 1,
  "footprint": {
    "id": "own:LM7805-Beispiel",
    "name": "LM7805-Beispiel",
    "pads": [
      { "number": "1", "at": { "x": -2540000, "y": 0 }, "size": { "x": 1800000, "y": 1800000 }, "shape": "rect",  "drill": 1100000, "plated": true },
      { "number": "2", "at": { "x": 0,        "y": 0 }, "size": { "x": 1800000, "y": 1800000 }, "shape": "round", "drill": 1100000, "plated": true },
      { "number": "3", "at": { "x": 2540000,  "y": 0 }, "size": { "x": 1800000, "y": 1800000 }, "shape": "round", "drill": 1100000, "plated": true }
    ],
    "silk": [],
    "courtyard": [ { "x": -5500000, "y": -3000000 }, { "x": 5500000, "y": 2000000 } ],
    "provenance": {
      "source": "KiCad-Bibliothek Package_TO_SOT_THT:TO-220-3_Vertical, Tag 9.0.9, umgewandelt",
      "author": "KiCad Libraries Team",
      "license": "CC BY-SA 4.0",
      "reviewed": false
    },
    "body": [],
    "graphics": [
      { "layer": "silk",      "width": 120000, "shape": { "type": "rect", "a": { "x": -5200000, "y": -2700000 }, "b": { "x": 5200000, "y": 1700000 }, "filled": false } },
      { "layer": "fab",       "width": 100000, "shape": { "type": "rect", "a": { "x": -5000000, "y": -2500000 }, "b": { "x": 5000000, "y": 1500000 }, "filled": false } },
      { "layer": "courtyard", "width": 50000,  "shape": { "type": "rect", "a": { "x": -5500000, "y": -3000000 }, "b": { "x": 5500000, "y": 2000000 }, "filled": false } }
    ]
  },
  "model": { "file": "TO-220-3_Vertical.step", "scale": 1.0, "z_offset": 0.0, "offset": [0.0, 0.0, 0.0] }
}
```

Regeln:

- `id` und `name` wie beim Symbol. **Zu jeder Pinnummer des Symbols gibt es ein Pad mit derselben Nummer.** Pads ohne Nummer (`""`) sind Befestigungslöcher.
- **Pads:**
  - `at` ist die Padmitte, bei einem Pad mit Bohrung die Mitte der Bohrung.
  - `size`: Breite und Höhe; bei `round` ist `x` der Durchmesser und `y` gleich `x`.
  - `shape`: `rect`, `round` oder `oblong` (Langloch-Form mit runden Enden).
  - `drill`: Bohrdurchmesser für bedrahtete Pads; `null` für SMD-Pads. `plated`: nur bei Bohrung von Bedeutung: `true` (durchkontaktiert) oder `false` (Befestigungsloch ohne Kupferhülse). SMD-Pads sind immer Kupfer; dort `true` schreiben (ein `false` wird ignoriert).
  - optional bei SMD: `"back": true` für ein Pad auf der Rückseite, `"paste": false` ohne Lotpaste.
  - Lage und Größe wie in KiCad. Große Footprints (viele Pads, weit vom Ursprung) bleiben erhalten.
  - **Mehrere Pads gleicher Nummer** sind erlaubt und gehören zum selben Anschluss (z. B. die Wärmefläche eines QFN und ihre Durchkontaktierungen). Berühren sie sich nicht, verlangt TronicCAD eine Verbindung auf der Platine.
- **Form der Pads** (alles optional; weglassen, wenn 0):
  - `corner`: Eckenradius eines `rect`-Pads in Nanometern, höchstens die halbe kürzere Seite.
  - `taper_x`: wie viel breiter die untere Kante als die obere ist. `taper_y`: wie viel höher die rechte Kante als die linke ist. `size` ist die Mitte dazwischen. Nur bei `rect`, betragsmäßig kleiner als die doppelte Seite.
  - `angle`: Drehung um `at` **im Uhrzeigersinn**, in Tausendstel Grad, höchstens ±45000. Ganze Vierteldrehungen stecken in `size` (Seiten getauscht).
  - `extra`: weitere Kupferflächen eines zusammengesetzten Pads, eine Liste von Vielecken `[[P, P, P, …], …]` relativ zu `at`. Sie drehen sich **nicht** mit `angle`; die Punkte sind schon gedreht. Das Kupfer des Pads ist die Grundform zusammen mit allen Flächen. Höchstens 64 Flächen mit je 3 bis 500 Punkten. Ein Vieleck darf sich nicht kreuzen oder berühren, sonst ist die Datei „nicht lesbar“.

  ```json
  { "number": "1", "at": { "x": 0, "y": 0 }, "size": { "x": 600000, "y": 250000 }, "shape": "rect",
    "corner": 62500, "angle": 30000, "drill": null, "plated": true,
    "extra": [ [ { "x": 0, "y": -100000 }, { "x": 900000, "y": -100000 }, { "x": 900000, "y": 100000 }, { "x": 0, "y": 100000 } ] ] }
  ```

- **Angaben für später.** Der Wandler schreibt sie schon mit, TronicCAD wertet sie **noch nicht** aus (geplant):
  - `slot` an einem Pad mit Langloch: `{ "size": { "x": …, "y": … }, "angle": … }`, der Winkel wie beim Pad. `drill` enthält die kleinere Breite. TronicCAD ab 0.4.0 bohrt das Langloch, ältere Programme bohren rund mit `drill`.
  - `openings` im Footprint: Öffnungen in Lotpaste oder Lötstopp ohne Kupfer, je `{ "layer": "paste" | "mask", "at", "size", "shape", … }` mit den Formangaben eines Pads und `"back": true` für die Rückseite.
- **Zeichnung** (`graphics`), Lagen:
  - `silk`: Bestückungsdruck.
  - `fab`: Gehäuseumriss in Nennmaßen, wird nicht gedruckt.
  - `courtyard`: Platzbedarf.
  - Formen wie beim Symbol, aber `text` hat `height` statt `size`, und `rect`, `circle`, `polygon` haben `filled`. `arc` zählt von `start_deg` nach `end_deg` mit wachsendem Winkel.
- `courtyard` (das Feld, nicht die Lage): zwei Ecken des Courtyard-Rechtecks, gleich dem Rechteck auf der Lage `courtyard`. `silk` bleibt `[]`, wenn es `graphics` gibt; TronicCAD erzeugt den Druck dann aus `graphics`.
- `body`: `[]` lassen, wenn ein 3D-Modell mitkommt.
- `model` steht **außerhalb** von `footprint`: `file` ist nur der Dateiname in `3dmodels` (ohne Pfad, ohne `../`), `scale` = 1.0 bei Millimetern (0.001 bei Mikrometern, 25.4 bei Zoll), `z_offset` hebt das Modell in mm an, `offset` verschiebt es in mm (x, y, z in den Achsen des Modells, wie `offset` in KiCad; weglassen oder `[0, 0, 0]`, wenn KiCad keinen nennt), `rotate` dreht es in Grad wie `rotate` in KiCad (weglassen, wenn 0). Ohne Modell fehlt `model`.

## 7. 3D-Modell (`3dmodels/<Name>.step`)

- Die **STEP-Datei aus dem 3D-Archiv unverändert kopieren** (gleicher Dateiname, ohne Ordner). Sie ist in Millimetern und liegt so, wie KiCad sie mit Versatz 0 über den Footprint setzt: Z = 0 auf der Platine, Y nach oben (Abschnitt 4).
- Nennen mehrere Footprints dasselbe Modell, wird es nur einmal kopiert; alle verweisen darauf.
- Im Footprint: `"model": { "file": "<Modell>.step", "scale": 1.0, "z_offset": 0.0, "offset": [x, y, z] }` mit `offset` aus KiCad, dazu `"rotate": [x, y, z]`, wenn KiCad das Modell dreht (Abschnitt 8.4).
- Größer als 256 MB: auslassen, protokollieren (`modelTooLarge`).

## 8. Umwandlungsregeln

### 8.1 Namen und Kennungen

- Symbolname = KiCad-Symbolname, Footprintname = KiCad-Footprintname (Dateiname ohne `.kicad_mod`).
- `id` = `"own:" + name`. (Liefert TronicCAD die Bibliothek als Basisbibliothek mit, vergibt es beim Lesen selbst eigene Kennungen `lib:<Name>`; in den Dateien bleibt `own:`.)
- Kommt ein Name schon vor (aus einer früher gelesenen Bibliothek), bekommt der spätere `name + "__" + Bibliotheksname` (z. B. `LED__Device`). Bibliotheken in alphabetischer Reihenfolge lesen, damit das Ergebnis bei jedem Lauf gleich ist.
- Länger als 80 Zeichen: auf 71 Zeichen kürzen, dann `_` und die ersten 8 Hex-Zeichen von SHA-1 über `<Bibliothek>:<Originalname>` anhängen.
- Schreibe `<Ziel>-Protokoll/zuordnung.csv` (UTF-8, Semikolon): `Art;KiCad-Bibliothek;KiCad-Name;TronicCAD-id`.

### 8.2 Symbole (`*.kicad_sym`)

Lies jede Datei mit einem eigenen S-Ausdruck-Parser (Klammern, Atome, Strings in `"…"` mit `\"` und `\\`). Formate KiCad 6 bis 9 (`(kicad_symbol_lib (version …) …)`).

- **`extends`:** Ein Symbol mit `(extends "Basis")` übernimmt Grafik und Pins von `Basis` aus derselben Datei; eigene Eigenschaften (`Value`, `Description`, `Footprint`, `ki_keywords`, `ki_fp_filters`, `Datasheet`) ersetzen die der Basis.
- **Einheiten:** Untersymbole heißen `<Name>_<Einheit>_<Stil>`. Einheit 0 gilt für alle Einheiten. Stil 0 gilt für beide Darstellungen, Stil 2 ist die De-Morgan-Darstellung. Für `graphics` und `pins` des ganzen Symbols zählt nur Stil 0 und 1. Bei mehreren Einheiten (z. B. vier Gatter eines 74xx): die Einheiten von links nach rechts **nebeneinander** setzen, jede um ihre Breite plus 5,08 mm nach rechts verschoben, der Versatz auf ein Vielfaches von 1,27 mm gerundet (alle Teile einer Einheit um denselben Betrag, sodass die Anschlüsse zueinander stimmen); protokollieren: `unitsSideBySide`. Gemeinsame Teile (Einheit 0) bleiben an ihrer Stelle.
- **`units`** (Abschnitt 5.1): je Einheit ein Teil mit den Namen `A`, `B`, … `Z`, `AA`, ohne Versatz. Pins und Grafik der Einheit 0 kommen in **jedes** Teil. Eine Einheit ohne Pins wird kein Teil (`unitNoPins`), ihre Grafik bleibt im ganzen Symbol. Stil 2 wird `alternate`; hat er andere Pinnummern, entfällt er (`deMorganPins`). `swap_group` bekommen Teile mit gleicher Anzahl, Art, Benennung und Lage der Pins, außer die Eigenschaft `ki_locked` ist gesetzt. Haben die Teile zusammen nicht genau die Pins des Symbols, entfällt `units` (`unitPins`).
- **Pins:** `(pin <Art> <Stil> (at x y Winkel) (length l) (name "…") (number "…"))`.
  - `at` = Anschlusspunkt, Y umkehren.
  - Richtung aus dem Winkel: 0 → `right`, 90 → `up`, 180 → `left`, 270 → `down`. Andere Winkel: Symbol auslassen, protokollieren.
  - Art: `input`, `output`, `bidirectional`, `tri_state`, `power_in`, `power_out`, `open_collector`, `open_emitter` gleich; `no_connect` → `not_connected`; `passive`, `unspecified`, `free` → `passive`.
  - Stil: `inverted`, `clock`, `inverted_clock`, `input_low`, `output_low`, `falling_edge`, `non_logic` gleich; `line` und alles andere: `style` weglassen.
  - Name `~` → leerer Name. `(pin_names hide)` bzw. `(pin_names (hide yes))` → `hide_name: true` für alle Pins, `(pin_numbers hide)` entsprechend `hide_number`.
  - Länge: wie in KiCad, unverändert.
  - Zwei Pins mit derselben Nummer: den ersten behalten, die weiteren weglassen, protokollieren (`pinTwice`).
- **Grafik** (Y umkehren):
  - `rectangle (start)(end)` → `rect`.
  - `polyline (pts (xy …)…)` → `line`; mit Füllung (`(fill (type outline|color))`) und mindestens 3 Punkten → `polygon` mit `filled: true`. `background` tönt im Original nur den Grundkörper (Verstärker, Gatter) und bleibt ein Umriss, also `line`.
  - `circle (center)(radius)` → `circle`, `filled` wie oben.
  - `arc (start)(mid)(end)` → `arc`: Mittelpunkt und Radius aus den drei Punkten (Kreis durch drei Punkte). Winkel = `atan2(y − cy, x − cx)` in TronicCAD-Koordinaten (nach dem Umkehren von Y), in Grad gerundet. Der Bogen läuft von `start_deg` zu `end_deg` mit **wachsendem** Winkel: liegt `mid` auf diesem Weg zwischen Start und Ende, gilt (Start, Ende), sonst (Ende, Start).
  - `bezier` → `line` durch die Kontrollpunkte, protokollieren (`bezier`).
  - `text "…" (at …) (effects (font (size h …)))` → `text` mit `size` = h.
  - Alle Formen übernehmen, auch weit vom Ursprung entfernte (große Steckverbinder, Prozessoren).
- **Eigenschaften:**
  - `Reference` → `reference_prefix` ohne `?`, `#` am Anfang bleibt (z. B. `#PWR`); leer → `U`.
  - `Value` → `default_value` (leer → Name). `Description` (ältere Dateien: `ki_description`) → `description`.
  - `Datasheet` → `part.datasheet` nur, wenn es mit `https://` beginnt; sonst `null`.
  - `ki_keywords` → `part.keywords` (auf 200 Zeichen kürzen, Zeilenumbrüche durch Leerzeichen ersetzen).
  - `ki_fp_filters` → `part.footprint_filters` (an Leerzeichen trennen, höchstens 16, je höchstens 64 Zeichen).
  - `Footprint` (`Bibliothek:Name`) → `part.footprint` = TronicCAD-`id` dieses Footprints laut `zuordnung.csv`; gibt es ihn nicht oder ist das Feld leer: `null`.
  - `part.model_3d`: `null`. `manufacturer`, `part_number`: leer. `limits`: `[]`.
- **Versorgungssymbole** (`(power)` im Symbol): `kind: "supply_port"`, `part.footprint: null`.
- `category`: `"custom"`.
- Ein Symbol ohne Pins (z. B. reine Grafik, Logos): auslassen, protokollieren.

### 8.3 Footprints (`*.pretty/*.kicad_mod`)

Formate KiCad 6 bis 9 (`(footprint "Name" …)`, ältere Dateien `(module …)`).

- **Pads** `(pad "<Nr>" <Typ> <Form> (at x y [Winkel]) (size w h) [(drill …)] (layers …))`:
  - **Pads ohne Kupfer sind keine Pads:** Nennt `layers` keine Kupferlage (`F.Cu`, `B.Cu`, `*.Cu` …) und ist der Typ nicht `np_thru_hole`, ist es nur eine Öffnung in Lotpaste oder Lötstopp (z. B. die geteilte Paste unter dem Wärmepad eines QFN). Sie kommt nach `openings` (Abschnitt 6), **nicht** nach `pads`, protokollieren (`padNoCopper`). Als Kupfer-Pad würde sie Kurzschlüsse und falsche Fertigungsdaten erzeugen.
  - Typ `smd` und `connect`: `drill: null`. `connect` (ohne Paste und Lötstopp) → zusätzlich `paste: false`.
  - Typ `thru_hole`: `drill` = Bohrdurchmesser, `plated: true`. `(drill oval a b)`: Langloch → kleinerer Wert als `drill`, die genauen Maße in `slot`, protokollieren (`slot`).
  - Typ `np_thru_hole`: `plated: false`, Nummer `""`.
  - Form: `rect` → `rect`, `circle` → `round` (`size.y = size.x`), `oval` → `oblong`.
  - `roundrect` → `rect` mit `corner` = kürzere Seite × `roundrect_rratio` (fehlt: 0,25). Mit `chamfer`: die genaue Form mit den abgeschrägten Ecken kommt als Fläche nach `extra`, die Grundform ist ein kleineres Rechteck darin.
  - `trapezoid` → `rect` mit `taper_x` = 2 × dy und `taper_y` = −2 × dx aus `(rect_delta dx dy)`, so wie die Zahlen in der Datei stehen; fehlt die Angabe, ist es ein Rechteck.
  - `custom` → Grundform ist der Anker (`(options (anchor rect|circle))`), jede Teilform aus `primitives` wird zu Flächen in `extra`: Linien und Bögen mit ihrer Strichbreite und runden Enden, Kreise gefüllt oder als Ring, Rechtecke und Vielecke mit nach außen gerückter Kante (halbe Strichbreite). Flächen, die sich selbst berühren (Rahmen mit Naht), werden in Dreiecke zerlegt. Was sich selbst kreuzt, entfällt, protokollieren (`customPad`).
  - Winkel: KiCad zählt **gegen** den Uhrzeigersinn, TronicCAD im Uhrzeigersinn. Ganze Vierteldrehungen tauschen die Seiten, der Rest (höchstens 45°) steht in `angle`. Die Flächen in `extra` werden vorher gedreht.
  - Versatz `(drill (offset x y))`: Er dreht sich mit dem Pad. Bei SMD-Pads verschiebt er `at`. Bei Pads mit Bohrung bleibt `at` auf der Bohrung: Grundform ist ein Kreis um die Bohrung, der in die Fläche passt, die versetzte Fläche steht in `extra`.
  - SMD-Pad nur auf `B.Cu` (ohne `F.Cu`): `"back": true`. Ohne `F.Paste`/`B.Paste` in `layers`: `"paste": false`.
  - Pads mit gleicher Nummer **alle** übernehmen. Nur eine zweite Bohrung gleicher Nummer an genau derselben Stelle entfällt, protokollieren (`padTwice`).
  - Footprint ohne Pads (reine Zeichnung, Logos): auslassen, protokollieren. Alle anderen bleiben erhalten, auch mit sehr vielen Pads.
- **Grafik:** `fp_line`, `fp_rect`, `fp_circle (center)(end)` (Radius = Abstand), `fp_arc (start)(mid)(end)` (wie bei Symbolen, ohne Y umzukehren), `fp_poly` (→ `polygon`, `filled` aus `(fill solid|yes)`), `fp_text`/`text` (nur sichtbarer, fester Text, keine `${…}`-Platzhalter, kein `reference`/`value`).
  - Lagen: `F.SilkS` → `silk`, `F.Fab` → `fab`, `F.CrtYd` → `courtyard`. Andere Lagen (Rückseite, `Dwgs.User`, `Cmts.User`, …) weglassen.
  - `width` aus `(stroke (width …))` bzw. `(width …)`; fehlt sie: 0,12 mm.
- **`courtyard`-Feld:** kleinstes Rechteck um alle Formen der Lage `courtyard`; fehlen solche, um alle Pads plus 0,25 mm.
- `silk: []`, `body: []`.

### 8.4 Zuordnung Footprint → 3D-Modell

- Der Footprint nennt sein Modell mit `(model "<Pfad>" (offset (xyz …)) (scale (xyz …)) (rotate (xyz …)))`. Das erste Modell ohne `hide` zählt.
- `<Pfad>` beginnt meist mit `${KICAD9_3DMODEL_DIR}/` (oder `KICAD6`…`KICAD10`, `KISYS3DMOD`): dieser Teil steht für das Wurzelverzeichnis des 3D-Archivs. Gesucht wird die `.step`-Datei; nennt der Pfad `.wrl`, nimm die `.step` (sonst `.stp`) gleichen Namens.
- Fehlt die Datei: Footprint ohne `model`, protokollieren (`modelMissing`).
- `offset` (mm) → `model.offset` unverändert übernehmen. `rotate` (Grad) → `model.rotate` unverändert übernehmen (weglassen, wenn alle drei 0 sind); TronicCAD dreht wie KiCad um X, dann Y, dann Z, vor dem Versatz. `scale` muss in allen drei Achsen gleich sein → `model.scale`.
- Ungleiche `scale`-Werte: Footprint ohne `model`, protokollieren (`modelScaled`).

### 8.5 Keine Umrechnung der Modelle

Die Modelle werden nicht umgerechnet und nicht in ein anderes Format gewandelt; TronicCAD liest STEP selbst. Die Abschnitte über WRL und STL aus früheren Fassungen dieser Anleitung entfallen. `--ohne-3d` überspringt das Kopieren (Footprints dann ohne `model`).

### 8.6 Protokoll

Schreibe nach `<Ziel>-Protokoll/`:

- `zuordnung.csv` (Abschnitt 8.1),
- `aenderungen.csv`: `Art;KiCad-Bibliothek;KiCad-Name;Kennung;Erklärung` für jede Abweichung (Kennungen wie oben: `unitsSideBySide`, `unitNoPins`, `unitPins`, `deMorganPins`, `bezier`, `pinTwice`, `customPad`, `padTwice`, `slot`, `modelMissing`, `modelScaled`, `modelTooLarge`, `padNoCopper`, …),
- `ausgelassen.csv`: gleiche Spalten für jedes nicht umgewandelte Teil mit Grund,
- `zusammenfassung.txt`: Tag, Datum, Anzahl Symbole/Footprints/Modelle umgewandelt und ausgelassen, Laufzeit.

## 9. Prüfliste für die umgewandelte Bibliothek

- [ ] Lädt alle drei Bibliotheken im selben Tag; Lizenztexte und `HERKUNFT.md` liegen in `LIZENZEN/`.
- [ ] Ordner und Dateiendungen genau wie in Abschnitt 3; `tronic-library.json` vorhanden.
- [ ] Jede Datei hat `format` und `format_version: 1`; `provenance` mit Quelle, `"KiCad Libraries Team"`, `"CC BY-SA 4.0"`, `reviewed: false`.
- [ ] Alle Längen ganze Nanometer; Symbol-Y umgekehrt, Footprint-Y unverändert.
- [ ] Keine Pinnummer doppelt; mehrere Pads gleicher Nummer sind alle da.
- [ ] Abgerundete, trapezförmige, schräge und zusammengesetzte Pads decken dieselbe Fläche wie in KiCad.
- [ ] Mehrteilige Symbole haben `units` mit zusammen genau den Pins des Symbols.
- [ ] `part.footprint` zeigt nur auf Footprints, die es im Ziel gibt.
- [ ] `model.file` heißt wie die Datei in `3dmodels` (`.step`, unverändert kopiert); `offset` und `rotate` wie in KiCad; Beine über den Pads.
- [ ] Keine Öffnung ohne Kupferlage (nur Paste oder Lötstopp) unter `pads`.
- [ ] Pins mit Lage und Länge wie in KiCad (kein Raster, keine feste Länge); keine Teile wegen ihrer Größe ausgelassen.
- [ ] Ein fehlerhaftes Teil bricht den Lauf nicht ab; es steht in `ausgelassen.csv`.
- [ ] Zwei Läufe mit demselben Tag ergeben dieselben Dateien.
- [ ] Mitgelieferte Tests laufen durch.

## 10. Was TronicCAD beim Einlesen prüft

Eine Datei, die gegen diese Regeln verstößt, zeigt TronicCAD unter **Einstellungen > Bibliotheken** als „nicht lesbar“ mit Grund; die anderen Bauteile werden trotzdem gelesen. Häufige Gründe: fehlendes `format`, Kommazahlen statt ganzer Nanometer, doppelte Pinnummern, Teile eines Symbols mit fehlenden oder fremden Pins, Pad-Flächen, die sich selbst kreuzen, Eckenradius größer als die halbe Seite, Symbol ohne Pins, Footprint ohne Pads, Modellname mit Pfad, unbrauchbare Suchwörter oder Footprint-Filter.

Alternative ohne Ordner: Bauteile lassen sich auch als eine Datei `.troniclib` liefern (`{"format": "troniclibrary", "format_version": 1, "symbols": [...], "footprints": [...]}`, Symbole und Footprints wie oben, aber ohne die Hülle `format`/`symbol` bzw. `format`/`footprint`/`model`). Sie wird im **Symboleditor** mit **Importieren …** übernommen. Für die ganze Bibliothek mit 3D-Modellen ist der Ordner gedacht.
