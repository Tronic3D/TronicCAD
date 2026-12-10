# Architektur

Dieses Dokument beschreibt Zielbild und Ist-Stand. **Vorhanden** sind nur die im Abschnitt „Module“ so markierten Teile.

## Leitlinien

1. **Der Kern kennt weder Oberfläche noch Speicherort.** Die CAD-Logik liegt in Rust-Crates ohne Abhängigkeit zu Tauri, Netzwerk oder konkreten Anbietern.
2. **Abhängigkeiten zeigen nach innen.** Adapter (Dateisystem, Cloud, KI-Anbieter, Simulator) hängen vom Kern ab, nie umgekehrt.
3. **Die Oberfläche hält keine Fachwahrheit.** Das Rust-Backend besitzt das Dokument, die UI sendet Befehle und zeigt den Zustand an.
4. **Text nur in der Oberfläche.** Das Backend liefert stabile Fehlercodes mit Parametern, übersetzt wird in der UI.
5. **Jede Funktion existiert einmal.** Gleiche Aufgaben nutzen denselben Code. Editionen gibt es nicht ([ADR 0004](docs/adr/0004-open-source.md)).

## Module

| Nr. | Modul | Umsetzung | Status |
|---|---|---|---|
| 1 | Desktop-Anwendung | `apps/desktop` | **Vorhanden (Grundfunktion)** |
| 2 | CAD-Kern | `tronic-core` | **Vorhanden (nur Projektmetadaten)** |
| 3 | Schaltplaneditor | `tronic-schematic`, `apps/desktop/src/schematic` | **Vorhanden** |
| 4 | PCB-Editor | `tronic-pcb`, `tronic-fab`, `tronic-router`, `apps/desktop/src/pcb` | **Vorhanden** |
| 5 | Bauteilbibliothek | `tronic-library`, `tronic-project` (Bibliotheksordner) | **Vorhanden (Symbole, Footprints, einfache 3D-Körper, Bibliotheksordner nach [libraries.md](docs/specs/libraries.md); Symboleditor, Footprinteditor und Footprint-Zuweisung nach [symbol-footprint-editors.md](docs/specs/symbol-footprint-editors.md), Befehle in `src-tauri/src/editors.rs`)** |
| 6 | 3D-Engine | `tronic-3d`, `apps/desktop/src/view3d` | **Vorhanden** |
| 7 | Simulation | `tronic-sim`, `apps/desktop/src/simulation` | **Vorhanden (vereinfachte Modelle)** |
| 8 | KI-System | `tronic-ai`, `apps/desktop/src/ai` | **Vorhanden (ohne eigenes Modell)** |
| 9 | ERC | `tronic-erc` | **Vorhanden** |
| 10 | DRC | `tronic-drc` | **Vorhanden** |
| 10b | Gerber-Ansicht | `tronic-gerber`, `apps/desktop/src/gerber` | **Vorhanden** (eigener Leser für Gerber X2 und Excellon) |
| 10a | Prüfliste „bestellbereit“ | `tronic-readiness`, `apps/desktop/src/readiness` | **Vorhanden** (fasst ERC, DRC und Abgleich zusammen) |
| 10e | Preise und Verfügbarkeit | `tronic-prices`, `apps/desktop/src/prices` | **Vorhanden** (Mouser, Digi-Key, TME, eigene Quellen; gegen echte Händler nicht geprüft) |
| 10d | STEP | `tronic-step`, `tronic-stepread` | **Vorhanden** (Export: Platine mit Bohrungen, Bauteile als Quader und Zylinder. Lesen von STEP-Modellen über truck-stepio, ohne Farben, ADR 0002) |
| 10c | Fertigerprofile | `tronic-profiles`, `apps/desktop/src/profiles` | **Vorhanden** (JLCPCB, PCBWay, AISLER; Werte noch nicht von einer Person geprüft) |
| 11 | Projektverwaltung | `tronic-project`, `tronic-appdata` | **Vorhanden (lokal)** |
| 12 | Cloudsystem | `services/cloud`, `tronic-storage`, `apps/desktop/src/cloud` | **Vorhanden, kein laufender Dienst** |
| 13 | Teamverwaltung | `services/cloud`, `apps/desktop/src/team` | **Vorhanden** |
| 14 | Erweiterungen | `tronic-extensions`, `apps/desktop/src/extensions` | **Vorhanden**, [Anleitung](docs/EXTENSIONS.md) |
| 15 | Updateverwaltung | `tronic-update`, `apps/desktop/src/update` | **Vorhanden**, kein laufender Server, Installation nur Windows |
| 16 | Import fremder Formate | `tronic-kicad`, `tronic-easyeda` | **Vorhanden** (KiCad: Bibliotheken, Schaltplan, Leiterplatte; EasyEDA Standard: Schaltplan und Leiterplatte) |
| 17 | Sicherheit und Qualität | `deny.toml`, `scripts/`, CI | **Vorhanden (Grundstufe)** |

```mermaid
flowchart TD
  UI[React-Oberfläche] -->|Tauri-Befehle| CMD[Befehlsschicht]
  CMD --> PRJ[tronic-project]
  CMD --> APP[tronic-appdata]
  PRJ --> CORE[tronic-core]
  CMD --> SCH[tronic-schematic]
  CMD --> LIB[tronic-library]
  CMD --> ERC[tronic-erc]
  PRJ --> SCH
  LIB --> SCH
  ERC --> SCH
  CMD --> PCB[tronic-pcb]
  CMD --> DRC[tronic-drc]
  CMD --> FAB[tronic-fab]
  PRJ --> PCB
  LIB --> PCB
  DRC --> PCB
  FAB --> PCB
  CMD --> RDY[tronic-readiness]
  CMD --> PRF[tronic-profiles]
  CMD --> STP[tronic-step]
  CMD --> PRC[tronic-prices]
  RDY --> ERC
  RDY --> DRC
  CMD --> GBR[tronic-gerber]
  GBR --> PCB
  PCB --> SCH
  CMD --> STO[tronic-storage]
  STO --> S3[Ordner / S3 / WebDAV / TronicCAD-Cloud]
  CMD --> AI[KI-Provider-Schnittstelle]
```

## Schnittstellen

| Grenze | Art | Dokumentation |
|---|---|---|
| UI ↔ Backend | Tauri-Befehle, JSON | `apps/desktop/src/api/backend.ts` ist die einzige Stelle in der UI |
| Fehler | `{ code, params }` | `apps/desktop/src-tauri/src/error.rs`; ein Test prüft, dass jeder Code übersetzt ist |
| Projektdatei | Versioniertes Format | [docs/specs/project-file-format.md](docs/specs/project-file-format.md) |
| Crates | Öffentliche Rust-API | Rustdoc |

## Technologieentscheidungen

| Bereich | Entscheidung | Begründung |
|---|---|---|
| Kern | Rust | Vorgabe; Speichersicherheit, Leistung. `unsafe` ist im Workspace verboten, Ausnahmen brauchen eine Begründung |
| Desktop | Tauri 2.x (stabil) | Vorgabe. Tauri 3 ist auf crates.io nur Alpha und wird nicht eingesetzt |
| UI | React, TypeScript strict | Vorgabe |
| Übersetzung | i18next | Ausgereift, MIT, Plural- und Parameterunterstützung |
| Projektdatei | JSON mit Prüfsumme | Siehe unten |
| Lokale App-Daten | SQLite (rusqlite, gebündelt) | Vorgabe; nur Einstellungen und Listen |
| Cloud-DB | PostgreSQL über `tokio-postgres` | Vorgabe. `sqlx` kollidiert im Abhängigkeitsbaum mit dem SQLite der Desktop-App |
| Backend-Protokoll | REST und WebSockets mit axum, TLS am vorgeschalteten Proxy | Vorgabe |
| Zusammenarbeit | Bereiche und Sperren, Prüfung am Inhalt auf dem Server | Vorgabe H1: zunächst Bereiche und Sperren. Eine Echtzeit-Zusammenführung ist später möglich, ohne dieses Modell aufzugeben |
| Zertifikate | Zertifikatspeicher des Betriebssystems | Eigene Zertifizierungsstellen von Unternehmen funktionieren damit beim Selbsthosting |
| Synchronisierung | Unveränderliche Versionen wie bei Git, ohne Sperren | Funktioniert auf jedem Speicher, der Objekte hält, und kann nichts überschreiben |
| Schaltplan-Grafik | Canvas 2D | **Abweichung von wgpu**, begründet und gemessen in [ADR 0001](docs/adr/0001-schematic-rendering.md) |
| PCB-Grafik | Canvas 2D | Gemessen ausreichend, siehe [PERFORMANCE](reports/PERFORMANCE.md). **Abweichung von wgpu**, dasselbe ADR |
| 3D-Grafik | WebGL2, eigener Renderer | **Abweichung von wgpu**, begründet in [ADR 0002](docs/adr/0002-3d-rendering.md) |
| Flächenberechnung | `i_overlay` | Polygon-Booleans, MIT oder Apache-2.0, reine Rust-Bibliothek |
| Simulation | Eigene Engine in Rust | **Abweichung von ngspice**, keine Lizenzabhängigkeit, geringerer Umfang, [ADR 0002](docs/adr/0002-3d-rendering.md) |
| KI-Anbindung | HTTP mit `ureq`, Schlüssel mit `keyring` | Kein offizielles Rust-SDK, wenige Abhängigkeiten, beide Protokolle gleich behandelt |
| Lokale KI | Server des Benutzers, kein mitgeliefertes Modell | Modelllizenzen, Größe, freie Wahl. Abweichung von „Lokale Modelle“ im Produkt, siehe [Spezifikation](docs/specs/ai.md) |
| STEP | Schreiben mit eigenem Code (`tronic-step`), Lesen mit `truck-stepio` (Apache-2.0) | Gemessen und freigegeben am 20.11.2026, [ADR 0002](docs/adr/0002-3d-rendering.md). OCCT (LGPL) wird nicht eingesetzt |

### Warum die Projektdatei kein SQLite ist

Die Vorgabe nennt SQLite für lokale Daten und zugleich Netzlaufwerke und NAS als Speicherorte. Die SQLite-Dokumentation warnt vor Datenbanken auf Netzwerkdateisystemen, weil dort das Sperren unzuverlässig sein kann. Deshalb gilt:

- **Projektdatei:** eine Datei, atomar per Umbenennen ersetzt, Konflikte per Inhalts-Hash erkannt. Das funktioniert auf lokalen Platten, externen Laufwerken und Netzlaufwerken gleich.
- **SQLite:** nur für lokale, wiederherstellbare Daten im Benutzerprofil.

Ob sehr große Leiterplatten ein Containerformat brauchen, zum Beispiel mehrere Dateien in einem Archiv, ist **offen**. Gemessen ist bis 10 000 Objekte ([PERFORMANCE](reports/PERFORMANCE.md)). Formatversion und Migration sind dafür vorgesehen.

## Speicher- und KI-Anbieter

Beide sind austauschbare Schnittstellen in eigenen Crates, der CAD-Kern kennt sie nicht. Umgesetzt sind `AiProvider` ([Spezifikation](docs/specs/ai.md)) und `StorageProvider` ([Spezifikation](docs/specs/cloud.md)). KI-Vorschläge sind Änderungsvorschläge aus einer geschlossenen Liste, die erst nach Vorschau und Freigabe laufen. ERC, DRC und Simulation sind von der KI getrennt und können von ihr nicht gesetzt werden.

## Git und CI/CD

- `main` ist immer lauffähig, Arbeit passiert auf `feature/*`, `fix/*`, zusammengeführt nach grüner CI. Siehe [CONTRIBUTING.md](CONTRIBUTING.md).
- CI-Definition: [.github/workflows/ci.yml](.github/workflows/ci.yml). Sie ist auf möglichst wenige Actions-Minuten ausgelegt, weil das private Repository sie bezahlt; Windows zählt doppelt, macOS zehnfach. Jeder Pull Request, der Code ändert, prüft nur unter Linux: Rust, UI-Tests, Sicherheit und Lizenzen. Reine Dokumentation (`*.md`, `docs/`, `reports/`, `.gitignore`) startet keine CI. Nach dem Zusammenführen läuft nichts mehr auf `main`, der Pull Request hat den zusammengeführten Stand schon geprüft. Rust-Build und Prüfwerkzeuge liegen im Cache. Das Label `volle-ci` ergänzt Rust und End-to-End unter Windows sowie End-to-End unter Linux, ohne Linux zu wiederholen. Es wird nur gesetzt, wenn ein Pull Request etwas Plattformabhängiges ändert (Installer, Updates, Dateisystem, Tauri-Schicht) oder vor einer Beta oder einem Release. Sonst gilt der lokale Lauf von `node scripts/quality.mjs` unter Windows, und der Pull Request nennt sein Ergebnis. macOS läuft nur beim Start von Hand mit der Option `macos`, vor einem Release.
- Release-Prozess: [docs/RELEASE.md](docs/RELEASE.md). Signaturschlüssel liegen außerhalb des Repositories.
